use crate::Uuid;
use serde::{Deserialize, Serialize};

use crate::models::attendee::EventSource;

/// One calendar that the user has access to. Multiple calendars can
/// coexist — the implicit "Local" calendar (no record persisted) plus
/// any number of Google calendars after the user connects.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Calendar {
    pub id: String,
    pub source: EventSource,
    /// Provider-side calendar id. For Google: `"primary"` or
    /// `"...@group.calendar.google.com"`. `None` for source=Local.
    pub provider_id: Option<String>,
    pub name: String,
    /// Bruhs color token (`"persimmon"`, `"blueberry"`, …) when known.
    /// Google's hex colors are mapped to the nearest token at sync time.
    pub color: Option<String>,
    pub sync_enabled: bool,
    /// True for the user's primary calendar (Google's `"primary"`).
    pub primary: bool,
    pub last_synced_at: Option<i64>,
    /// The Google Calendar account this calendar is read through; `None`
    /// reads as [`crate::LEGACY_GOOGLE_ACCOUNT`] (what older builds saved).
    /// Two accounts can both have a `"primary"` calendar; the local `id`
    /// keeps them apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl Calendar {
    /// Build a fresh Google-sourced Calendar record. The local UUID is
    /// generated; provider_id is the Google calendar id.
    pub fn new_google(
        provider_id: impl Into<String>,
        name: impl Into<String>,
        primary: bool,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            source: EventSource::Google,
            provider_id: Some(provider_id.into()),
            name: name.into(),
            color: None,
            sync_enabled: primary, // primary defaults on; others opt-in
            primary,
            last_synced_at: None,
            account: None,
        }
    }
}

/// The Bruhs color token nearest a provider's `#rrggbb` calendar color, by
/// hue; `None` for a grey (or unreadable) color, which draws neutral.
pub fn calendar_color_token(hex: &str) -> Option<&'static str> {
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let channel = |at: usize| {
        u8::from_str_radix(&digits[at..at + 2], 16)
            .ok()
            .map(|value| f64::from(value) / 255.0)
    };
    let (r, g, b) = (channel(0)?, channel(2)?, channel(4)?);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let lightness = (max + min) / 2.0;
    let saturation = if delta == 0.0 {
        0.0
    } else {
        delta / (1.0 - (2.0 * lightness - 1.0).abs())
    };
    if saturation < 0.15 {
        return None;
    }
    let hue = if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    Some(match hue {
        h if h < 12.0 => "lychee",
        h if h < 40.0 => "persimmon",
        h if h < 70.0 => "durian",
        h if h < 170.0 => "pandan",
        h if h < 250.0 => "blueberry",
        h if h < 290.0 => "mangosteen",
        h if h < 345.0 => "dragonfruit",
        _ => "lychee",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_colors_map_to_the_nearest_token() {
        // Google's event-color palette, by name.
        for (hex, token) in [
            ("#d50000", Some("lychee")),     // Tomato
            ("#e67c73", Some("lychee")),     // Flamingo
            ("#f4511e", Some("persimmon")),  // Tangerine
            ("#f6bf26", Some("durian")),     // Banana
            ("#33b679", Some("pandan")),     // Sage
            ("#0b8043", Some("pandan")),     // Basil
            ("#039be5", Some("blueberry")),  // Peacock
            ("#3f51b5", Some("blueberry")),  // Blueberry
            ("#7986cb", Some("blueberry")),  // Lavender
            ("#8e24aa", Some("mangosteen")), // Grape
            ("#f691b2", Some("dragonfruit")),
            ("#616161", None), // Graphite
            ("#c2c2c2", None),
            ("9fe1e7", Some("blueberry")),
            ("#12345", None),
            ("#zzzzzz", None),
        ] {
            assert_eq!(calendar_color_token(hex), token, "{hex}");
        }
    }

    #[test]
    fn new_google_sets_sensible_defaults() {
        let c = Calendar::new_google("primary", "Bryant", true);
        assert_eq!(c.source, EventSource::Google);
        assert_eq!(c.provider_id.as_deref(), Some("primary"));
        assert_eq!(c.name, "Bryant");
        assert!(c.primary);
        assert!(c.sync_enabled, "primary calendar defaults to sync_enabled");
        assert!(c.last_synced_at.is_none());
    }

    #[test]
    fn new_google_non_primary_is_opt_in() {
        let c = Calendar::new_google("xyz@group.calendar.google.com", "Team", false);
        assert!(!c.primary);
        assert!(!c.sync_enabled);
    }

    #[test]
    fn calendar_serde_roundtrip() {
        let c = Calendar {
            id: "cal-1".into(),
            source: EventSource::Google,
            provider_id: Some("primary".into()),
            name: "Bryant".into(),
            color: Some("persimmon".into()),
            sync_enabled: true,
            primary: true,
            last_synced_at: Some(1_700_000_000_000),
            account: Some("0123456789abcdef".into()),
        };
        let json = serde_json::to_string(&c).unwrap();
        let back: Calendar = serde_json::from_str(&json).unwrap();
        assert_eq!(c, back);
    }

    /// A calendar saved by an older build has no account: it reads as the
    /// legacy account's, and writes back without the field.
    #[test]
    fn a_calendar_without_an_account_is_the_legacy_accounts() {
        let old = r#"{"id":"cal-1","source":"google","provider_id":"primary","name":"Me","color":null,"sync_enabled":true,"primary":true,"last_synced_at":null}"#;
        let c: Calendar = serde_json::from_str(old).unwrap();
        assert_eq!(c.account, None);
        assert_eq!(
            crate::google_account(c.account.as_deref()),
            crate::LEGACY_GOOGLE_ACCOUNT
        );
        assert!(!serde_json::to_string(&c).unwrap().contains("account"));
    }
}
