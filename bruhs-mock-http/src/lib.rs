//! A local HTTP server for tests. Mount [`Mock`]s on a [`MockServer`]: each
//! request goes to the first mock (by priority, then mount order) whose
//! matchers all accept it, and gets that mock's [`ResponseTemplate`];
//! anything else gets an empty 404. Every request is recorded, and each
//! mock's expected number of matches is checked when the server (or a
//! scoped mock's guard) is dropped, panicking with the mismatches and the
//! requests the server saw.
//!
//! This is the part of wiremock 0.6 that bruhs' tests used, with the same
//! names, matching, priority, expectation and panic behaviour, so a test
//! reads the same with either. Differences, all deliberate:
//!
//! - [`MockServer::start`] starts a fresh server instead of reusing one
//!   from a process-wide pool (wiremock resets a pooled server between
//!   tests, so tests see the same thing, minus the shared port).
//! - A scoped mock's guard keeps pointing at its own mock after mocks with
//!   other priorities are mounted (wiremock's could end up checking another).
//! - A failure report of a large non-UTF-8 body does not panic while
//!   printing it.
//!
//! `bench/native-parity` runs the same scenarios through both.

use std::fmt::{self, Write as _};
use std::net::SocketAddr;
use std::ops::{Range, RangeFrom, RangeFull, RangeInclusive, RangeTo, RangeToInclusive};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub mod matchers;
mod request;
mod response;
mod server;

pub use request::Request;
pub use response::ResponseTemplate;

/// Decides whether a request is one a mock handles.
pub trait Match: Send + Sync {
    fn matches(&self, request: &Request) -> bool;
}

impl<F> Match for F
where
    F: Fn(&Request) -> bool + Send + Sync,
{
    fn matches(&self, request: &Request) -> bool {
        self(request)
    }
}

/// Builds the response for a matched request.
pub trait Respond: Send + Sync {
    fn respond(&self, request: &Request) -> ResponseTemplate;
}

impl Respond for ResponseTemplate {
    fn respond(&self, _request: &Request) -> ResponseTemplate {
        self.clone()
    }
}

impl<F> Respond for F
where
    F: Fn(&Request) -> ResponseTemplate + Send + Sync,
{
    fn respond(&self, request: &Request) -> ResponseTemplate {
        self(request)
    }
}

/// Matchers waiting for a responder: `Mock::given(..).and(..).respond_with(..)`.
pub struct MockBuilder {
    matchers: Vec<Box<dyn Match>>,
}

impl fmt::Debug for MockBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockBuilder")
            .field("matchers", &self.matchers.len())
            .finish()
    }
}

impl MockBuilder {
    /// Also requires `matcher`.
    pub fn and<M: Match + 'static>(mut self, matcher: M) -> Self {
        self.matchers.push(Box::new(matcher));
        self
    }

    pub fn respond_with<R: Respond + 'static>(self, responder: R) -> Mock {
        Mock {
            matchers: self.matchers,
            responder: Box::new(responder),
            max_matches: None,
            priority: 5,
            name: None,
            expectation: Times(TimesKind::Any),
        }
    }
}

/// A rule: which requests it answers, how, how often it may, and how often
/// it must have by the time it is checked.
#[must_use = "`Mock`s have to be mounted or registered with a `MockServer` to become effective"]
pub struct Mock {
    matchers: Vec<Box<dyn Match>>,
    responder: Box<dyn Respond>,
    max_matches: Option<u64>,
    priority: u8,
    name: Option<String>,
    expectation: Times,
}

impl Mock {
    pub fn given<M: Match + 'static>(matcher: M) -> MockBuilder {
        MockBuilder {
            matchers: vec![Box::new(matcher)],
        }
    }

    /// Answers at most `n` requests, then lets later mocks answer.
    pub fn up_to_n_times(mut self, n: u64) -> Mock {
        assert!(n > 0, "n must be strictly greater than 0!");
        self.max_matches = Some(n);
        self
    }

    /// Lower numbers are tried first; the default is 5. Ties go to the mock
    /// mounted first.
    pub fn with_priority(mut self, priority: u8) -> Mock {
        assert!(priority > 0, "priority must be strictly greater than 0!");
        self.priority = priority;
        self
    }

    /// How many requests it must have matched when checked: a count or a
    /// range.
    pub fn expect<T: Into<Times>>(mut self, times: T) -> Self {
        self.expectation = times.into();
        self
    }

    /// The name failure reports use instead of `Mock #n`.
    pub fn named<T: Into<String>>(mut self, name: T) -> Self {
        self.name = Some(name.into());
        self
    }

    pub async fn mount(self, server: &MockServer) {
        server.register(self).await;
    }

    /// Mounts it until the returned guard drops, which checks it.
    pub async fn mount_as_scoped(self, server: &MockServer) -> MockGuard {
        server.register_as_scoped(self).await
    }
}

/// An expected number of matches.
#[derive(Clone, Debug)]
pub struct Times(TimesKind);

#[derive(Clone, Debug)]
enum TimesKind {
    Exactly(u64),
    Any,
    Range(Range<u64>),
    From(RangeFrom<u64>),
    To(RangeTo<u64>),
    ToInclusive(RangeToInclusive<u64>),
    Inclusive(RangeInclusive<u64>),
}

impl Times {
    fn contains(&self, n: u64) -> bool {
        match &self.0 {
            TimesKind::Exactly(e) => *e == n,
            TimesKind::Any => true,
            TimesKind::Range(r) => r.contains(&n),
            TimesKind::From(r) => r.contains(&n),
            TimesKind::To(r) => r.contains(&n),
            TimesKind::ToInclusive(r) => r.contains(&n),
            TimesKind::Inclusive(r) => r.contains(&n),
        }
    }
}

impl fmt::Display for Times {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            TimesKind::Exactly(e) => write!(f, "== {e}"),
            TimesKind::Any => write!(f, "0 <= x"),
            TimesKind::Range(r) => write!(f, "{} <= x < {}", r.start, r.end),
            TimesKind::From(r) => write!(f, "{} <= x", r.start),
            TimesKind::To(r) => write!(f, "0 <= x < {}", r.end),
            TimesKind::ToInclusive(r) => write!(f, "0 <= x <= {}", r.end),
            TimesKind::Inclusive(r) => write!(f, "{} <= x <= {}", r.start(), r.end()),
        }
    }
}

impl From<u64> for Times {
    fn from(n: u64) -> Self {
        Times(TimesKind::Exactly(n))
    }
}

impl From<RangeFull> for Times {
    fn from(_: RangeFull) -> Self {
        Times(TimesKind::Any)
    }
}

impl From<Range<u64>> for Times {
    fn from(r: Range<u64>) -> Self {
        Times(TimesKind::Range(r))
    }
}

impl From<RangeFrom<u64>> for Times {
    fn from(r: RangeFrom<u64>) -> Self {
        Times(TimesKind::From(r))
    }
}

impl From<RangeTo<u64>> for Times {
    fn from(r: RangeTo<u64>) -> Self {
        Times(TimesKind::To(r))
    }
}

impl From<RangeToInclusive<u64>> for Times {
    fn from(r: RangeToInclusive<u64>) -> Self {
        Times(TimesKind::ToInclusive(r))
    }
}

impl From<RangeInclusive<u64>> for Times {
    fn from(r: RangeInclusive<u64>) -> Self {
        Times(TimesKind::Inclusive(r))
    }
}

/// A mounted mock and what it has matched.
struct Mounted {
    mock: Mock,
    matched: Vec<Request>,
    /// How many mocks were mounted before it (since the last reset): the
    /// `n` of `Mock #n` in reports, and its guard's handle.
    position: usize,
    /// False once its scope guard dropped satisfied.
    active: bool,
}

impl Mounted {
    fn matches(&mut self, request: &Request) -> bool {
        let matched_count = u64::try_from(self.matched.len()).unwrap_or(u64::MAX);
        if Some(matched_count) == self.mock.max_matches {
            return false;
        }
        let matched = self.mock.matchers.iter().all(|m| m.matches(request));
        if matched {
            self.matched.push(request.clone());
        }
        matched
    }

    /// `None` when its expectation holds, else the report line.
    fn failure(&self) -> Option<String> {
        let count = u64::try_from(self.matched.len()).unwrap_or(u64::MAX);
        if self.mock.expectation.contains(count) {
            return None;
        }
        let who = match &self.mock.name {
            Some(name) => name.clone(),
            None => format!("Mock #{}", self.position),
        };
        Some(format!(
            "{who}.\n\tExpected range of matching incoming requests: {}\n\tNumber of matched incoming requests: {count}",
            self.mock.expectation
        ))
    }
}

/// The server's mocks and recorded requests.
struct State {
    mocks: Vec<Mounted>,
    /// Bumped by every reset, so a guard can tell its mock is gone.
    generation: u64,
    received: Option<Vec<Request>>,
    print_limit: Option<usize>,
}

const GONE: &str = "The mock you are trying to access is no longer active. It has been deleted from the active set via `reset` - you should not hold on to a `MockId` after you call `reset`!.";

impl State {
    /// Records the request and finds its response and delay.
    fn handle(&mut self, request: Request) -> ResponseTemplate {
        if let Some(received) = &mut self.received {
            received.push(request.clone());
        }
        // Sorted in place and stably, as wiremock does: equal priorities
        // keep mount order, and failure reports list mocks in this order.
        self.mocks.sort_by_key(|m| m.mock.priority);
        for mounted in &mut self.mocks {
            if mounted.active && mounted.matches(&request) {
                return mounted.mock.responder.respond(&request);
            }
        }
        ResponseTemplate::new(404)
    }

    fn register(&mut self, mock: Mock) -> usize {
        let position = self.mocks.len();
        self.mocks.push(Mounted {
            mock,
            matched: Vec::new(),
            position,
            active: true,
        });
        position
    }

    /// The requests list that ends a failure report.
    fn received_report(&self) -> String {
        match &self.received {
            None => "Enable request recording on the mock server to get the list of incoming requests as part of the panic message.".into(),
            Some(received) if received.is_empty() => "The server did not receive any request.".into(),
            Some(received) => {
                let mut message = "Received requests:\n".to_string();
                for (index, request) in received.iter().enumerate() {
                    let _ = write!(message, "- Request #{}\n\t", index + 1);
                    let _ = request.print_with_limit(&mut message, self.print_limit);
                }
                message
            }
        }
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    // A responder that panicked mid-request must not hide the report.
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Requests and expectation failures for one server; see the crate docs.
pub struct MockServer {
    state: Arc<Mutex<State>>,
    address: SocketAddr,
    _shutdown: tokio::sync::watch::Sender<()>,
}

impl fmt::Debug for MockServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MockServer {{ address: {} }}", self.address)
    }
}

/// Starts a [`MockServer`]: `MockServer::builder().start().await`.
#[derive(Debug, Default)]
pub struct MockServerBuilder {
    _private: (),
}

impl MockServerBuilder {
    /// Binds 127.0.0.1 on a free port and starts serving on its own thread
    /// (so a test's paused clock does not hold responses back).
    pub async fn start(self) -> MockServer {
        // Like wiremock: WIREMOCK_BODY_PRINT_LIMIT bytes of each body in
        // failure reports, default 10,000.
        let print_limit = std::env::var("WIREMOCK_BODY_PRINT_LIMIT")
            .ok()
            .and_then(|limit| limit.parse().ok())
            .unwrap_or(request::BODY_PRINT_LIMIT);
        let state = Arc::new(Mutex::new(State {
            mocks: Vec::new(),
            generation: 0,
            received: Some(Vec::new()),
            print_limit: Some(print_limit),
        }));
        let listener = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("Failed to bind an OS port for a mock server.");
        let address = listener
            .local_addr()
            .expect("Failed to get server address.");
        let (shutdown, stopped) = tokio::sync::watch::channel(());
        server::spawn(listener, Arc::clone(&state), stopped);
        MockServer {
            state,
            address,
            _shutdown: shutdown,
        }
    }
}

impl MockServer {
    pub fn builder() -> MockServerBuilder {
        MockServerBuilder::default()
    }

    pub async fn start() -> Self {
        Self::builder().start().await
    }

    pub async fn register(&self, mock: Mock) {
        lock(&self.state).register(mock);
    }

    pub async fn register_as_scoped(&self, mock: Mock) -> MockGuard {
        let mut state = lock(&self.state);
        let position = state.register(mock);
        MockGuard {
            position,
            generation: state.generation,
            state: Arc::clone(&self.state),
        }
    }

    /// Unmounts every mock and forgets every request.
    pub async fn reset(&self) {
        let mut state = lock(&self.state);
        state.mocks.clear();
        state.generation += 1;
        if let Some(received) = &mut state.received {
            received.clear();
        }
    }

    /// Panics, listing the mocks whose expectations do not hold and the
    /// requests received, unless every mounted mock's do (or the thread is
    /// already panicking).
    pub async fn verify(&self) {
        self.check();
    }

    fn check(&self) {
        let message = {
            let state = lock(&self.state);
            let failures: String = state
                .mocks
                .iter()
                .filter(|m| m.active)
                .filter_map(Mounted::failure)
                .fold(String::new(), |mut out, failure| {
                    let _ = writeln!(out, "- {failure}");
                    out
                });
            if failures.is_empty() {
                return;
            }
            let received = state.received_report();
            drop(state);
            format!("Verifications failed:\n{failures}\n{received}")
        };
        if !std::thread::panicking() {
            panic!("{message}");
        }
    }

    /// `http://127.0.0.1:<port>`.
    pub fn uri(&self) -> String {
        format!("http://{}", self.address)
    }

    pub fn address(&self) -> &SocketAddr {
        &self.address
    }

    /// Every request since the start or the last reset, in arrival order.
    pub async fn received_requests(&self) -> Option<Vec<Request>> {
        lock(&self.state).received.clone()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.check();
    }
}

/// Keeps a scoped mock mounted; dropping it checks the mock's expectation
/// (panicking if it does not hold) and unmounts it.
#[must_use = "All *_scoped methods return a `MockGuard`.
This guard MUST be bound to a variable (e.g. _mock_guard), \
otherwise the mock will immediately be unmounted (and its expectations checked).
Check `wiremock`'s documentation on scoped mocks for more details."]
pub struct MockGuard {
    position: usize,
    generation: u64,
    state: Arc<Mutex<State>>,
}

impl MockGuard {
    /// The requests this mock matched.
    pub async fn received_requests(&self) -> Vec<Request> {
        let state = lock(&self.state);
        assert!(state.generation == self.generation, "{GONE}");
        state
            .mocks
            .iter()
            .find(|m| m.position == self.position)
            .map(|m| m.matched.clone())
            .unwrap_or_default()
    }
}

impl Drop for MockGuard {
    fn drop(&mut self) {
        let message = {
            let mut state = lock(&self.state);
            if state.generation != self.generation {
                if std::thread::panicking() {
                    return;
                }
                drop(state);
                panic!("{GONE}");
            }
            let position = self.position;
            let mine = state.mocks.iter_mut().find(|m| m.position == position);
            let failure = mine.as_deref().and_then(Mounted::failure);
            let Some(failure) = failure else {
                if let Some(mounted) = mine {
                    mounted.active = false;
                }
                return;
            };
            let received = state.received_report();
            drop(state);
            format!("Verification failed for a scoped mock:\n- {failure}\n\n{received}")
        };
        if !std::thread::panicking() {
            panic!("{message}");
        }
    }
}
