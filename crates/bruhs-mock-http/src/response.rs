//! What a mock answers.

use http::{HeaderMap, HeaderName, HeaderValue, Response, StatusCode};
use http_body_util::Full;
use hyper::body::Bytes;
use serde::Serialize;
use std::time::Duration;

/// A response to send: status, headers, body and an optional delay.
/// Setting a body through `set_body_json`, `set_body_string` or
/// `set_body_raw` also sets `content-type` (over any inserted one);
/// `set_body_bytes` leaves it alone.
#[derive(Clone, Debug)]
pub struct ResponseTemplate {
    mime: String,
    status: StatusCode,
    headers: HeaderMap,
    body: Option<Vec<u8>>,
    delay: Option<Duration>,
}

impl ResponseTemplate {
    pub fn new<S>(status: S) -> Self
    where
        S: TryInto<StatusCode>,
        <S as TryInto<StatusCode>>::Error: std::fmt::Debug,
    {
        Self {
            mime: String::new(),
            status: status
                .try_into()
                .expect("Failed to convert into status code."),
            headers: HeaderMap::new(),
            body: None,
            delay: None,
        }
    }

    /// Adds a header value, keeping earlier values of the same header.
    pub fn append_header<K, V>(mut self, key: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        <K as TryInto<HeaderName>>::Error: std::fmt::Debug,
        V: TryInto<HeaderValue>,
        <V as TryInto<HeaderValue>>::Error: std::fmt::Debug,
    {
        let (key, value) = header(key, value);
        self.headers.append(key, value);
        self
    }

    /// Sets a header, replacing earlier values of it.
    pub fn insert_header<K, V>(mut self, key: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        <K as TryInto<HeaderName>>::Error: std::fmt::Debug,
        V: TryInto<HeaderValue>,
        <V as TryInto<HeaderValue>>::Error: std::fmt::Debug,
    {
        let (key, value) = header(key, value);
        self.headers.insert(key, value);
        self
    }

    pub fn set_body_bytes<B>(mut self, body: B) -> Self
    where
        B: TryInto<Vec<u8>>,
        <B as TryInto<Vec<u8>>>::Error: std::fmt::Debug,
    {
        self.body = Some(body.try_into().expect("Failed to convert into body."));
        self
    }

    pub fn set_body_json<B: Serialize>(mut self, body: B) -> Self {
        self.body = Some(serde_json::to_vec(&body).expect("Failed to convert into body."));
        self.mime = "application/json".to_string();
        self
    }

    pub fn set_body_string<T>(mut self, body: T) -> Self
    where
        T: TryInto<String>,
        <T as TryInto<String>>::Error: std::fmt::Debug,
    {
        let body: String = body.try_into().expect("Failed to convert into body.");
        self.body = Some(body.into_bytes());
        self.mime = "text/plain".to_string();
        self
    }

    pub fn set_body_raw<B>(mut self, body: B, mime: &str) -> Self
    where
        B: TryInto<Vec<u8>>,
        <B as TryInto<Vec<u8>>>::Error: std::fmt::Debug,
    {
        self.body = Some(body.try_into().expect("Failed to convert into body."));
        self.mime = mime.to_string();
        self
    }

    /// Waits this long (on the server's own clock) before answering.
    pub fn set_delay(mut self, delay: Duration) -> Self {
        self.delay = Some(delay);
        self
    }

    pub(crate) fn delay(&self) -> Option<Duration> {
        self.delay
    }

    pub(crate) fn response(&self) -> Response<Full<Bytes>> {
        let mut headers = self.headers.clone();
        if !self.mime.is_empty() {
            headers.insert(
                http::header::CONTENT_TYPE,
                self.mime
                    .parse()
                    .expect("Failed to convert into a mime type."),
            );
        }
        let mut response = Response::new(Full::from(self.body.clone().unwrap_or_default()));
        *response.status_mut() = self.status;
        *response.headers_mut() = headers;
        response
    }
}

fn header<K, V>(key: K, value: V) -> (HeaderName, HeaderValue)
where
    K: TryInto<HeaderName>,
    <K as TryInto<HeaderName>>::Error: std::fmt::Debug,
    V: TryInto<HeaderValue>,
    <V as TryInto<HeaderValue>>::Error: std::fmt::Debug,
{
    (
        key.try_into().expect("Failed to convert into header name."),
        value
            .try_into()
            .expect("Failed to convert into header value."),
    )
}
