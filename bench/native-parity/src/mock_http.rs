//! wiremock 0.6.5 against `bruhs-mock-http`: the same generated scenarios
//! (mocks with every matcher, responder, priority, `up_to_n_times`,
//! `expect`, `named`, scoped mounts, resets and requests sent over real
//! HTTP) run through both; each produces a transcript of responses,
//! recorded requests, `verify` results and drop panics, compared after
//! replacing the server's port.

use crate::common::{Rng, Tally};
use serde_json::{json, Value};
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::time::Duration;

#[derive(Clone, Debug)]
enum MatcherSpec {
    Method(&'static str),
    Path(&'static str),
    Header(&'static str),
    Headers(Vec<&'static str>),
    Query(&'static str),
    QueryMissing,
    BodyJson(Value),
    BodyPartial(Value),
    BodyString(&'static str),
    Any,
}

#[derive(Clone, Debug)]
enum Op {
    String(&'static str),
    Json(Value),
    Bytes(Vec<u8>),
    Raw(Vec<u8>, &'static str),
    Insert(&'static str, &'static str),
    Append(&'static str, &'static str),
    Delay(u64),
}

#[derive(Clone, Debug)]
enum Expect {
    Exactly(u64),
    From(u64),
    Range(u64, u64),
    Inclusive(u64, u64),
    To(u64),
    ToInclusive(u64),
    Full,
}

#[derive(Clone, Debug)]
struct MockSpec {
    matchers: Vec<MatcherSpec>,
    echo: bool,
    status: u16,
    ops: Vec<Op>,
    priority: Option<u8>,
    up_to: Option<u64>,
    expect: Option<Expect>,
    name: Option<&'static str>,
    scoped: bool,
}

#[derive(Clone, Debug)]
struct RequestSpec {
    method: &'static str,
    target: String,
    headers: Vec<(&'static str, &'static str)>,
    body: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
enum Step {
    Mount(MockSpec),
    Send(RequestSpec),
    Reset,
    DropGuard,
    GuardRequests,
}

const JSONS: &[fn() -> Value] = &[
    || json!({"a": 1}),
    || json!({"a": 1.0}),
    || json!({"a": 1, "b": [1, 2, 3]}),
    || json!({"b": [1, 2]}),
    || json!({"b": [1, 2, 3, 4]}),
    || json!({"a": {"x": null, "y": "s"}}),
    || json!({"a": {"x": null}}),
    || json!([1, {"k": true}]),
    || json!([1]),
    || json!("text"),
    || json!(null),
    || json!({}),
];

fn json_value(gen: &mut Rng) -> Value {
    gen.pick(JSONS)()
}

fn matcher(gen: &mut Rng) -> MatcherSpec {
    match gen.below(10) {
        0 => MatcherSpec::Method(gen.pick(&["GET", "post", "PUT", "DELETE"])),
        1 => MatcherSpec::Path(gen.pick(&["/a", "/b", "/a/b", "c", "/"])),
        2 => MatcherSpec::Header(gen.pick(&["1", "2", "1, 2"])),
        3 => MatcherSpec::Headers(gen.pick(&[vec!["1", "2"], vec!["2", "1"], vec!["1"]]).clone()),
        4 => MatcherSpec::Query(gen.pick(&["1", "a b", ""])),
        5 => MatcherSpec::QueryMissing,
        6 => MatcherSpec::BodyJson(json_value(gen)),
        7 => MatcherSpec::BodyPartial(json_value(gen)),
        8 => MatcherSpec::BodyString(gen.pick(&["hello", "", "{\"a\":1}"])),
        _ => MatcherSpec::Any,
    }
}

fn mock(gen: &mut Rng) -> MockSpec {
    let ops = (0..gen.below(4))
        .map(|_| match gen.below(7) {
            0 => Op::String(gen.pick(&["body", "", "é"])),
            1 => Op::Json(json_value(gen)),
            2 => {
                let len = gen_len(gen);
                Op::Bytes(gen.bytes(len))
            }
            3 => Op::Raw(b"raw".to_vec(), gen.pick(&["text/x", "application/thing"])),
            4 => Op::Insert(gen.pick(&["x-r", "content-type", "retry-after"]), gen.pick(&["1", "a/b"])),
            5 => Op::Append(gen.pick(&["x-r", "content-type"]), gen.pick(&["2", "c/d"])),
            _ => Op::Delay(gen.below(3) as u64 * 5),
        })
        .collect();
    MockSpec {
        matchers: (0..1 + gen.below(3)).map(|_| matcher(gen)).collect(),
        echo: gen.chance(20),
        status: *gen.pick(&[200, 201, 204, 302, 404, 429, 500, 503]),
        ops,
        priority: gen.chance(40).then(|| 1 + gen.below(10) as u8),
        up_to: gen.chance(30).then(|| 1 + gen.below(3) as u64),
        expect: gen.chance(50).then(|| match gen.below(7) {
            0 => Expect::From(gen.below(3) as u64),
            1 => Expect::Range(gen.below(2) as u64, 2 + gen.below(2) as u64),
            2 => Expect::Inclusive(gen.below(2) as u64, 1 + gen.below(2) as u64),
            3 => Expect::To(1 + gen.below(3) as u64),
            4 => Expect::ToInclusive(gen.below(3) as u64),
            5 => Expect::Full,
            _ => Expect::Exactly(gen.below(4) as u64),
        }),
        name: gen.chance(20).then(|| *gen.pick(&["named mock", "other"])),
        scoped: gen.chance(15),
    }
}

fn gen_len(gen: &mut Rng) -> usize {
    gen.below(8)
}

fn request(gen: &mut Rng) -> RequestSpec {
    let path = *gen.pick(&["/a", "/b", "/a/b", "/c", "/", "/a%20b"]);
    let query = *gen.pick(&["", "", "?q=1", "?q=a%20b", "?q=a+b", "?q=", "?q=1&q=2", "?r=1"]);
    let headers = (0..gen.below(3))
        .map(|_| (*gen.pick(&["x-k", "x-k", "x-other"]), *gen.pick(&["1", "2", "1, 2", " 1 ,2 "])))
        .collect();
    let body = match gen.below(5) {
        0 => None,
        1 => Some(b"hello".to_vec()),
        2 => Some(serde_json::to_vec(&json_value(gen)).unwrap()),
        3 => Some(br#"{"a": 1, "b": [1, 2, 3], "extra": true}"#.to_vec()),
        _ => {
            let len = gen_len(gen);
            Some(gen.bytes(len))
        }
    };
    RequestSpec {
        method: gen.pick(&["GET", "POST", "PUT", "DELETE", "PATCH"]),
        target: format!("{path}{query}"),
        headers,
        body,
    }
}

/// A request built to satisfy `spec`'s matchers (the last one wins where
/// two disagree).
fn satisfying(gen: &mut Rng, spec: &MockSpec) -> RequestSpec {
    let mut request = request(gen);
    let mut path = "/a".to_string();
    let mut query = String::new();
    request.headers.retain(|(name, _)| *name != "x-k");
    for matcher in &spec.matchers {
        match matcher {
            MatcherSpec::Method(name) => {
                request.method = if name.eq_ignore_ascii_case("post") { "POST" } else { name }
            }
            MatcherSpec::Path(p) => path = if p.starts_with('/') { p.to_string() } else { format!("/{p}") },
            MatcherSpec::Header(value) => request.headers.push(("x-k", value)),
            MatcherSpec::Headers(values) => {
                for value in values {
                    request.headers.push(("x-k", value));
                }
            }
            MatcherSpec::Query(value) => query = format!("?q={}", value.replace(' ', "%20")),
            MatcherSpec::QueryMissing => query.clear(),
            MatcherSpec::BodyJson(value) => request.body = Some(serde_json::to_vec(value).unwrap()),
            MatcherSpec::BodyPartial(value) => {
                let mut value = value.clone();
                if let (Some(object), true) = (value.as_object_mut(), gen.chance(50)) {
                    object.insert("extra".into(), json!([1, 2]));
                }
                request.body = Some(serde_json::to_vec(&value).unwrap())
            }
            MatcherSpec::BodyString(text) => request.body = Some(text.as_bytes().to_vec()),
            MatcherSpec::Any => {}
        }
    }
    request.target = format!("{path}{query}");
    request
}

fn scenario(gen: &mut Rng) -> Vec<Step> {
    let mut mounted: Vec<MockSpec> = (0..1 + gen.below(5)).map(|_| mock(gen)).collect();
    let mut steps: Vec<Step> = mounted.iter().cloned().map(Step::Mount).collect();
    for _ in 0..gen.below(10) {
        steps.push(match gen.below(12) {
            0 if gen.chance(30) => Step::Reset,
            1 => {
                let spec = mock(gen);
                mounted.push(spec.clone());
                Step::Mount(spec)
            }
            2 => Step::DropGuard,
            3 => Step::GuardRequests,
            4..=7 if !mounted.is_empty() => {
                let spec = mounted[gen.below(mounted.len())].clone();
                Step::Send(satisfying(gen, &spec))
            }
            _ => Step::Send(request(gen)),
        });
    }
    steps
}

/// A panic's message, or "ok".
async fn outcome(future: impl Future<Output = ()>) -> String {
    use futures_util::FutureExt as _;
    match AssertUnwindSafe(future).catch_unwind().await {
        Ok(()) => "ok".into(),
        Err(payload) => panic_text(payload),
    }
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_default()
}

fn dropped<T>(value: T) -> String {
    match std::panic::catch_unwind(AssertUnwindSafe(|| drop(value))) {
        Ok(()) => "ok".into(),
        Err(payload) => panic_text(payload),
    }
}

async fn send(client: &reqwest::Client, uri: &str, spec: &RequestSpec) -> String {
    let method = reqwest::Method::from_bytes(spec.method.as_bytes()).unwrap();
    let mut builder = client.request(method, format!("{uri}{}", spec.target));
    for (name, value) in &spec.headers {
        builder = builder.header(*name, *value);
    }
    if let Some(body) = &spec.body {
        builder = builder.body(body.clone());
    }
    let response = builder.send().await.unwrap();
    let mut headers: Vec<String> = response
        .headers()
        .iter()
        .filter(|(name, _)| *name != "date")
        .map(|(name, value)| format!("{name}: {value:?}"))
        .collect();
    headers.sort();
    let status = response.status();
    let body = response.bytes().await.unwrap();
    format!("{status} {headers:?} {body:?}")
}

macro_rules! driver {
    ($module:ident, $krate:ident) => {
        mod $module {
            use super::*;
            use $krate::matchers as m;
            use $krate::{Mock, MockBuilder, MockServer, Request, ResponseTemplate};

            fn given(builder: Option<MockBuilder>, spec: &MatcherSpec) -> MockBuilder {
                macro_rules! with {
                    ($matcher:expr) => {
                        match builder {
                            None => Mock::given($matcher),
                            Some(builder) => builder.and($matcher),
                        }
                    };
                }
                match spec {
                    MatcherSpec::Method(name) => with!(m::method(*name)),
                    MatcherSpec::Path(path) => with!(m::path(*path)),
                    MatcherSpec::Header(value) => with!(m::header("x-k", *value)),
                    MatcherSpec::Headers(values) => with!(m::headers("x-k", values.clone())),
                    MatcherSpec::Query(value) => with!(m::query_param("q", *value)),
                    MatcherSpec::QueryMissing => with!(m::query_param_is_missing("q")),
                    MatcherSpec::BodyJson(value) => with!(m::body_json(value.clone())),
                    MatcherSpec::BodyPartial(value) => with!(m::body_partial_json(value.clone())),
                    MatcherSpec::BodyString(text) => with!(m::body_string(*text)),
                    MatcherSpec::Any => with!(m::any()),
                }
            }

            fn template(spec: &MockSpec) -> ResponseTemplate {
                let mut template = ResponseTemplate::new(spec.status);
                for op in &spec.ops {
                    template = match op {
                        Op::String(text) => template.set_body_string(*text),
                        Op::Json(value) => template.set_body_json(value),
                        Op::Bytes(bytes) => template.set_body_bytes(bytes.clone()),
                        Op::Raw(bytes, mime) => template.set_body_raw(bytes.clone(), mime),
                        Op::Insert(name, value) => template.insert_header(*name, *value),
                        Op::Append(name, value) => template.append_header(*name, *value),
                        Op::Delay(ms) => template.set_delay(Duration::from_millis(*ms)),
                    };
                }
                template
            }

            fn build(spec: &MockSpec) -> Mock {
                let mut builder = None;
                for matcher in &spec.matchers {
                    builder = Some(given(builder, matcher));
                }
                let builder = builder.unwrap();
                let mut mock = if spec.echo {
                    let base = template(spec);
                    builder.respond_with(move |request: &Request| {
                        base.clone().set_body_string(format!(
                            "{} {} {:?}",
                            request.method, request.url, request.body
                        ))
                    })
                } else {
                    builder.respond_with(template(spec))
                };
                if let Some(priority) = spec.priority {
                    mock = mock.with_priority(priority);
                }
                if let Some(n) = spec.up_to {
                    mock = mock.up_to_n_times(n);
                }
                if let Some(name) = spec.name {
                    mock = mock.named(name);
                }
                if let Some(expect) = &spec.expect {
                    mock = match expect {
                        Expect::Exactly(n) => mock.expect(*n),
                        Expect::From(n) => mock.expect(*n..),
                        Expect::Range(a, b) => mock.expect(*a..*b),
                        Expect::Inclusive(a, b) => mock.expect(*a..=*b),
                        Expect::To(n) => mock.expect(..*n),
                        Expect::ToInclusive(n) => mock.expect(..=*n),
                        Expect::Full => mock.expect(..),
                    };
                }
                mock
            }

            fn describe(request: &Request) -> String {
                let mut headers: Vec<String> = request
                    .headers
                    .iter()
                    .map(|(name, value)| format!("{name}: {value:?}"))
                    .collect();
                headers.sort();
                format!(
                    "{} {} {headers:?} {:?}",
                    request.method, request.url, request.body
                )
            }

            pub async fn run(steps: &[Step], client: &reqwest::Client, builder: bool) -> Vec<String> {
                let server = if builder {
                    MockServer::builder().start().await
                } else {
                    MockServer::start().await
                };
                let mut log = Vec::new();
                let mut guards = Vec::new();
                for step in steps {
                    match step {
                        Step::Mount(spec) if spec.scoped => {
                            guards.push(build(spec).mount_as_scoped(&server).await)
                        }
                        Step::Mount(spec) => build(spec).mount(&server).await,
                        Step::Send(spec) => log.push(send(client, &server.uri(), spec).await),
                        Step::Reset => server.reset().await,
                        Step::DropGuard => {
                            if let Some(guard) = guards.pop() {
                                log.push(format!("guard drop: {}", dropped(guard)));
                            }
                        }
                        Step::GuardRequests => {
                            if let Some(guard) = guards.last() {
                                let mut seen = Vec::new();
                                let result = outcome(async {
                                    seen = guard.received_requests().await;
                                })
                                .await;
                                log.push(format!(
                                    "guard requests: {result} {:?}",
                                    seen.iter().map(describe).collect::<Vec<_>>()
                                ));
                            }
                        }
                    }
                }
                let received = server.received_requests().await.unwrap();
                log.push(format!("received: {:?}", received.iter().map(describe).collect::<Vec<_>>()));
                log.push(format!("verify: {}", outcome(server.verify()).await));
                while let Some(guard) = guards.pop() {
                    log.push(format!("final guard drop: {}", dropped(guard)));
                }
                let port = server.address().port().to_string();
                log.push(format!("server drop: {}", dropped(server)));
                log.into_iter().map(|line| line.replace(&port, "PORT")).collect()
            }
        }
    };
}

/// wiremock sorts its mocks by priority in place on every request, but a
/// scoped mock's guard remembers the index it was mounted at, so after a
/// sort it can check (and unmount) another mock. Ours keeps the guard on
/// its own mock. Replays wiremock's bookkeeping and returns the ordinal of
/// the first guard event that hits another mock, if any.
fn first_misplaced_guard(steps: &[Step]) -> Option<usize> {
    struct Guard {
        index: usize,
        id: usize,
        generation: usize,
    }
    let mut mocks: Vec<(u8, usize)> = Vec::new();
    let mut guards: Vec<Guard> = Vec::new();
    let (mut generation, mut next_id, mut event) = (0, 0, 0);
    let misplaced = |mocks: &[(u8, usize)], guard: &Guard, generation: usize| {
        guard.generation == generation && mocks[guard.index].1 != guard.id
    };
    for step in steps {
        match step {
            Step::Mount(spec) => {
                mocks.push((spec.priority.unwrap_or(5), next_id));
                if spec.scoped {
                    guards.push(Guard {
                        index: mocks.len() - 1,
                        id: next_id,
                        generation,
                    });
                }
                next_id += 1;
            }
            Step::Send(_) => mocks.sort_by_key(|m| m.0),
            Step::Reset => {
                mocks.clear();
                generation += 1;
            }
            Step::DropGuard | Step::GuardRequests => {
                let guard = guards.pop();
                if let Some(guard) = guard {
                    if misplaced(&mocks, &guard, generation) {
                        return Some(event);
                    }
                    event += 1;
                    if matches!(step, Step::GuardRequests) {
                        guards.push(guard);
                    }
                }
            }
        }
    }
    while let Some(guard) = guards.pop() {
        if misplaced(&mocks, &guard, generation) {
            return Some(event);
        }
        event += 1;
    }
    None
}

/// The transcript up to its `n`th guard event.
fn before_guard_event(lines: &[String], n: usize) -> Vec<String> {
    let mut seen = 0;
    let mut out = Vec::new();
    for line in lines {
        if line.starts_with("guard ") || line.starts_with("final guard ") {
            if seen == n {
                break;
            }
            seen += 1;
        }
        out.push(line.clone());
    }
    out
}

driver!(theirs, wiremock);
driver!(ours, bruhs_mock_http);

pub fn run() -> Vec<Tally> {
    let mut scenarios = Tally::new("generated scenarios: full transcripts");
    let mut panics = Tally::new("scenarios ending in an expectation panic");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let client = reqwest::Client::new();
    let mut gen = Rng(0x0e0c_4b55);
    // Expected panics would flood stderr.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let (mut requests, mut matched_404, mut misplaced) = (0, 0, 0);
    runtime.block_on(async {
        for round in 0..5_000 {
            let steps = scenario(&mut gen);
            let builder = round % 2 == 0;
            let a = theirs::run(&steps, &client, builder).await;
            let b = ours::run(&steps, &client, builder).await;
            requests += steps.iter().filter(|s| matches!(s, Step::Send(_))).count();
            matched_404 += a.iter().filter(|l| l.starts_with("404")).count();
            let failed = a.iter().any(|l| l.contains("Verification"));
            let (a, b, same) = match first_misplaced_guard(&steps) {
                None => {
                    let same = a == b;
                    (a, b, same)
                }
                Some(n) => {
                    // Everything before wiremock's guard went astray must
                    // still agree; from there on wiremock is checking (and
                    // may unmount) the wrong mock.
                    misplaced += 1;
                    let (a, b) = (before_guard_event(&a, n), before_guard_event(&b, n));
                    let same = a == b;
                    (a, b, same)
                }
            };
            let describe = || {
                let diff = a
                    .iter()
                    .zip(&b)
                    .find(|(x, y)| x != y)
                    .map(|(x, y)| format!("original {x:?}\n  ours {y:?}"))
                    .unwrap_or_else(|| format!("lengths {} vs {}", a.len(), b.len()));
                format!("{steps:?}\n  {diff}")
            };
            if failed {
                panics.check(same, describe);
            } else {
                scenarios.check(same, describe);
            }
        }
    });
    std::panic::set_hook(hook);
    scenarios
        .notes
        .push(format!("{requests} requests sent; {matched_404} answered 404 by the original"));
    scenarios.notes.push(format!(
        "known difference: in {misplaced} scenarios wiremock's scoped-mock guard pointed at another mock after a priority sort; compared up to that point"
    ));
    vec![scenarios, panics]
}
