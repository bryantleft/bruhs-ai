use super::{ClientResult, Failure};
use bruhs_models::Uuid;
use serde::{Deserialize, Serialize};
use std::fmt;
use url::{form_urlencoded, Url};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Authority {
    Desktop,
    Tasks,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Host {
    pub id: Uuid,
    pub name: String,
    pub origin: String,
    pub authority: Authority,
    pub token: String,
    pub expires_at_ms: Option<i64>,
}
impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host")
            .field("id", &self.id)
            .field("authority", &self.authority)
            .field("token", &"[redacted]")
            .finish_non_exhaustive()
    }
}

pub struct Pairing {
    pub origin: String,
    pub secret: String,
}
impl fmt::Debug for Pairing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pairing")
            .field("secret", &"[redacted]")
            .finish_non_exhaustive()
    }
}

pub fn origin_of(value: &str, development: bool) -> ClientResult<String> {
    let url = Url::parse(value.trim())
        .map_err(|_| Failure::invalid("Enter a complete HTTPS host address."))?;
    let loopback = development
        && url.scheme() == "http"
        && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (url.scheme() != "https" && !loopback)
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err(Failure::invalid(
            "Use a trusted HTTPS host address without a path, credentials, query or fragment.",
        ));
    }
    Ok(url.origin().ascii_serialization())
}

pub fn parse_pairing(value: &str, development: bool) -> ClientResult<Pairing> {
    let parse =
        |v: &str| Url::parse(v).map_err(|_| Failure::invalid("This is not a valid pairing link."));
    let mut url = parse(value.trim())?;
    if url.scheme() == "bruhs" {
        let mut params = url.query_pairs();
        let target = params.next().filter(|(k, v)| k == "url" && !v.is_empty());
        let target = target
            .filter(|_| {
                params.next().is_none()
                    && url.host_str() == Some("pair")
                    && url.port().is_none()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.fragment().is_none()
                    && matches!(url.path(), "" | "/")
            })
            .ok_or_else(|| {
                Failure::invalid(
                    "This Bruhs app link does not contain one unambiguous pairing address.",
                )
            })?;
        url = parse(&target.1)?;
    }
    let mut params = form_urlencoded::parse(url.fragment().unwrap_or_default().as_bytes());
    let secret = params
        .next()
        .filter(|(k, v)| {
            k == "pair"
                && (32..=512).contains(&v.len())
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
        .filter(|_| params.next().is_none())
        .ok_or_else(|| {
            Failure::invalid("Use the complete one-use pairing link shown on your computer.")
        })?
        .1
        .into_owned();
    url.set_fragment(None);
    Ok(Pairing {
        origin: origin_of(url.as_str(), development)?,
        secret,
    })
}

impl Host {
    pub fn validate(&self, development: bool) -> ClientResult<()> {
        if origin_of(&self.origin, development).ok().as_ref() != Some(&self.origin) {
            return Err(Failure::invalid(
                "This saved host has an invalid origin. Remove it and pair again.",
            ));
        }
        if self.token.is_empty()
            || self
                .token
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(Failure::invalid(
                "The host credential is malformed. Pair again.",
            ));
        }
        if self.name.is_empty() {
            return Err(Failure::invalid("Enter a host name."));
        }
        Ok(())
    }
    pub fn request_url(&self, path: &str) -> ClientResult<Url> {
        let url = Url::parse(&self.origin)
            .and_then(|base| base.join(path))
            .map_err(|_| Failure::invalid("The host request address is invalid."))?;
        let allowed = match self.authority {
            Authority::Desktop => url.path().starts_with("/api/mobile/"),
            Authority::Tasks => matches!(
                url.path(),
                "/api/tasks" | "/api/commands" | "/api/proposals" | "/api/changes"
            ),
        };
        if !path.starts_with("/api/")
            || url.origin().ascii_serialization() != self.origin
            || !allowed
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            return Err(Failure::invalid(
                "This request is outside the paired host and authority.",
            ));
        }
        Ok(url)
    }
    pub fn draft_key(&self, item: &str) -> String {
        let family = match self.authority {
            Authority::Desktop => "desktop",
            Authority::Tasks => "tasks",
        };
        format!("{}:{family}:{item}", self.id)
    }
    pub fn same_scope(&self, other: &Self) -> bool {
        self.id == other.id
            && self.origin == other.origin
            && self.authority == other.authority
            && self.token == other.token
    }
}
