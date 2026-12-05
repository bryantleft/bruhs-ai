//! A request as the mock server received it.

use http::{HeaderMap, Method};
use http_body_util::BodyExt as _;
use serde::de::DeserializeOwned;
use std::fmt;
use url::Url;

/// Body bytes shown per request in failure reports, unless
/// `WIREMOCK_BODY_PRINT_LIMIT` says otherwise.
pub(crate) const BODY_PRINT_LIMIT: usize = 10_000;

/// A received request. Origin-form targets get the host `localhost`, as in
/// wiremock (`http://localhost/path?query`).
#[derive(Debug, Clone)]
pub struct Request {
    pub url: Url,
    pub method: Method,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Request {
    pub fn body_json<T: DeserializeOwned>(&self) -> Result<T, serde_json::Error> {
        serde_json::from_slice(&self.body)
    }

    pub(crate) async fn from_hyper(request: hyper::Request<hyper::body::Incoming>) -> Request {
        let (parts, body) = request.into_parts();
        let url = match parts.uri.authority() {
            Some(_) => parts.uri.to_string(),
            None => format!("http://localhost{}", parts.uri),
        }
        .parse()
        .expect("Failed to parse the request URL.");
        let body = body
            .collect()
            .await
            .expect("Failed to read request body.")
            .to_bytes();
        Request {
            url,
            method: parts.method,
            headers: parts.headers,
            body: body.to_vec(),
        }
    }

    /// The method and URL, each header, then the body (cut after `limit`
    /// bytes, at a character boundary).
    pub(crate) fn print_with_limit(
        &self,
        mut out: impl fmt::Write,
        limit: Option<usize>,
    ) -> fmt::Result {
        writeln!(out, "{} {}", self.method, self.url)?;
        for name in self.headers.keys() {
            let values: Vec<_> = self
                .headers
                .get_all(name)
                .iter()
                .map(|value| String::from_utf8_lossy(value.as_bytes()))
                .collect();
            writeln!(out, "{}: {}", name, values.join(","))?;
        }
        let binary = |out: &mut dyn fmt::Write| {
            writeln!(
                out,
                "Body is likely binary (invalid utf-8) size is {} bytes",
                self.body.len()
            )
        };
        match limit {
            Some(limit) if self.body.len() > limit => {
                // The first cut at or just past the limit that is valid
                // UTF-8 (a character is at most 4 bytes).
                let cut = (limit..(limit + 4).min(self.body.len() + 1))
                    .find_map(|end| std::str::from_utf8(self.body.get(..end)?).ok());
                match cut {
                    Some(text) => {
                        writeln!(out, "{text}")?;
                        if text.len() < self.body.len() {
                            writeln!(
                                out,
                                "We truncated the body because it was too large: {} bytes (limit: {} bytes)",
                                self.body.len(),
                                limit
                            )?;
                            writeln!(
                                out,
                                "Increase this limit by setting `WIREMOCK_BODY_PRINT_LIMIT`"
                            )?;
                        }
                        Ok(())
                    }
                    None => binary(&mut out),
                }
            }
            _ => match std::str::from_utf8(&self.body) {
                Ok(text) => writeln!(out, "{text}"),
                Err(_) => binary(&mut out),
            },
        }
    }
}
