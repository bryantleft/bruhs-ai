//! Request matchers: method, path, headers, query parameters and bodies.

use crate::{Match, Request};
use http::{HeaderName, HeaderValue, Method};
use serde::Serialize;
use serde_json::Value;
use std::str::FromStr;
use url::Url;

/// Every request.
#[derive(Debug)]
pub struct AnyMatcher;

pub fn any() -> AnyMatcher {
    AnyMatcher
}

impl Match for AnyMatcher {
    fn matches(&self, _request: &Request) -> bool {
        true
    }
}

/// The method, compared after upper-casing the given name.
#[derive(Debug)]
pub struct MethodExactMatcher(Method);

pub fn method<T: AsRef<str>>(method: T) -> MethodExactMatcher {
    MethodExactMatcher(
        Method::from_str(&method.as_ref().to_ascii_uppercase())
            .expect("Failed to convert to HTTP method."),
    )
}

impl Match for MethodExactMatcher {
    fn matches(&self, request: &Request) -> bool {
        request.method == self.0
    }
}

/// The exact URL path (a leading `/` is added if missing). A path with a
/// query or a host is a mistake and panics.
#[derive(Debug)]
pub struct PathExactMatcher(String);

pub fn path<T: Into<String>>(path: T) -> PathExactMatcher {
    let path = path.into();
    assert!(
        !path.contains('?'),
        "Wiremock can't match the path `{path}` because it contains a `?`. You must use `wiremock::matchers::query_param` to match on query parameters (the part of the path after the `?`)."
    );
    if let Some(url) = Url::parse(&path)
        .ok()
        .filter(|url| url.host_str().is_some())
    {
        panic!(
            "Wiremock can't match the path `{}` because it contains the host `{}`. You don't have to specify the host - wiremock knows it. Try replacing your path with `path(\"{}\")`",
            path,
            url.host_str().unwrap_or_default(),
            url.path()
        );
    }
    if path.starts_with('/') {
        PathExactMatcher(path)
    } else {
        PathExactMatcher(format!("/{path}"))
    }
}

impl Match for PathExactMatcher {
    fn matches(&self, request: &Request) -> bool {
        request.url.path() == self.0
    }
}

/// A header's values, in order: the request's values are split at commas
/// and trimmed, then must equal the given list exactly.
#[derive(Debug)]
pub struct HeaderExactMatcher(HeaderName, Vec<HeaderValue>);

pub fn header<K, V>(key: K, value: V) -> HeaderExactMatcher
where
    K: TryInto<HeaderName>,
    <K as TryInto<HeaderName>>::Error: std::fmt::Debug,
    V: TryInto<HeaderValue>,
    <V as TryInto<HeaderValue>>::Error: std::fmt::Debug,
{
    headers(key, vec![value])
}

pub fn headers<K, V>(key: K, values: Vec<V>) -> HeaderExactMatcher
where
    K: TryInto<HeaderName>,
    <K as TryInto<HeaderName>>::Error: std::fmt::Debug,
    V: TryInto<HeaderValue>,
    <V as TryInto<HeaderValue>>::Error: std::fmt::Debug,
{
    HeaderExactMatcher(
        key.try_into().expect("Failed to convert to header name."),
        values
            .into_iter()
            .map(|value| {
                value
                    .try_into()
                    .expect("Failed to convert to header value.")
            })
            .collect(),
    )
}

impl Match for HeaderExactMatcher {
    fn matches(&self, request: &Request) -> bool {
        let values: Vec<HeaderValue> = request
            .headers
            .get_all(&self.0)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| {
                value
                    .split(',')
                    .map(str::trim)
                    .filter_map(|part| HeaderValue::from_str(part).ok())
            })
            .collect();
        values == self.1
    }
}

/// A decoded query pair `key=value` is present.
#[derive(Debug)]
pub struct QueryParamExactMatcher(String, String);

pub fn query_param<K: Into<String>, V: Into<String>>(key: K, value: V) -> QueryParamExactMatcher {
    QueryParamExactMatcher(key.into(), value.into())
}

impl Match for QueryParamExactMatcher {
    fn matches(&self, request: &Request) -> bool {
        request
            .url
            .query_pairs()
            .any(|(key, value)| key == self.0.as_str() && value == self.1.as_str())
    }
}

/// No query pair has this key.
#[derive(Debug)]
pub struct QueryParamIsMissingMatcher(String);

pub fn query_param_is_missing<K: Into<String>>(key: K) -> QueryParamIsMissingMatcher {
    QueryParamIsMissingMatcher(key.into())
}

impl Match for QueryParamIsMissingMatcher {
    fn matches(&self, request: &Request) -> bool {
        !request.url.query_pairs().any(|(key, _)| key == self.0)
    }
}

/// The body: exact bytes, or JSON equal to the given value.
#[derive(Debug)]
pub struct BodyExactMatcher(Body);

#[derive(Debug)]
enum Body {
    Bytes(Vec<u8>),
    Json(Value),
}

pub fn body_string<T: Into<String>>(body: T) -> BodyExactMatcher {
    BodyExactMatcher(Body::Bytes(body.into().into_bytes()))
}

pub fn body_json<T: Serialize>(body: T) -> BodyExactMatcher {
    let bytes = serde_json::to_vec(&body).expect("Failed to serialize JSON body");
    BodyExactMatcher(Body::Json(
        serde_json::from_slice(&bytes).expect("Failed to parse JSON string"),
    ))
}

impl Match for BodyExactMatcher {
    fn matches(&self, request: &Request) -> bool {
        match &self.0 {
            Body::Bytes(bytes) => request.body == *bytes,
            Body::Json(json) => {
                serde_json::from_slice::<Value>(&request.body).is_ok_and(|body| body == *json)
            }
        }
    }
}

/// The body is JSON that contains the given value: its object keys with
/// matching values, its arrays' leading elements, its other values equal.
#[derive(Debug)]
pub struct BodyPartialJsonMatcher(Value);

pub fn body_partial_json<T: Serialize>(body: T) -> BodyPartialJsonMatcher {
    BodyPartialJsonMatcher(serde_json::to_value(body).expect("Can't serialize to JSON"))
}

impl Match for BodyPartialJsonMatcher {
    fn matches(&self, request: &Request) -> bool {
        serde_json::from_slice::<Value>(&request.body).is_ok_and(|body| includes(&body, &self.0))
    }
}

/// Whether `actual` includes `expected` (assert-json-diff's inclusive
/// mode with exact numbers).
fn includes(actual: &Value, expected: &Value) -> bool {
    match (actual, expected) {
        (Value::Array(actual), Value::Array(expected)) => {
            expected.len() <= actual.len()
                && actual.iter().zip(expected).all(|(a, e)| includes(a, e))
        }
        (Value::Object(actual), Value::Object(expected)) => expected
            .iter()
            .all(|(key, e)| actual.get(key).is_some_and(|a| includes(a, e))),
        (Value::Array(_) | Value::Object(_), _) => false,
        _ => actual == expected,
    }
}
