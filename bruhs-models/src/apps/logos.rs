//! Each connector's brand mark for Settings, Plugins and Inbox (`assets/app-logos/`,
//! Simple Icons, CC0): one path drawn in a 24px box.

macro_rules! logo {
    ($id:literal) => {
        include_str!(concat!("../../assets/app-logos/", $id, ".svg"))
    };
}

/// The mark's SVG, for a connector id.
#[must_use]
pub fn app_logo_svg(id: &str) -> Option<&'static str> {
    Some(match id {
        "github" => logo!("github"),
        "notion" => logo!("notion"),
        "linear" => logo!("linear"),
        "airtable" => logo!("airtable"),
        "todoist" => logo!("todoist"),
        "trello" => logo!("trello"),
        "clickup" => logo!("clickup"),
        "hubspot" => logo!("hubspot"),
        "jira" => logo!("jira"),
        "shopify" => logo!("shopify"),
        "stripe" => logo!("stripe"),
        "cloudflare" => logo!("cloudflare"),
        "slack" => logo!("slack"),
        "figma" => logo!("figma"),
        "google-calendar" => logo!("google-calendar"),
        // Settings, Inbox's Google accounts.
        "google" => logo!("google"),
        _ => return None,
    })
}

/// The mark's own color. `None` for a mark that is black or near it, which
/// takes the text color so it reads on the dark surface.
#[must_use]
pub fn app_logo_rgb(id: &str) -> Option<u32> {
    Some(match id {
        "linear" => 0x005E_6AD2,
        "airtable" => 0x0018_BFFF,
        "todoist" => 0x00E4_4332,
        "trello" | "jira" => 0x0026_84FF,
        "clickup" => 0x007B_68EE,
        "hubspot" => 0x00FF_7A59,
        "shopify" => 0x007A_B55C,
        "stripe" => 0x0063_5BFF,
        "cloudflare" => 0x00F3_8020,
        "figma" => 0x00F2_4E1E,
        "google-calendar" | "google" => 0x0042_85F4,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::CONNECTORS;

    #[test]
    fn every_app_has_a_logo() {
        for app in &CONNECTORS {
            let svg = app_logo_svg(app.id).unwrap_or_else(|| panic!("{} has no logo", app.id));
            assert!(svg.starts_with("<svg"), "{}", app.id);
        }
        assert!(app_logo_svg("google").is_some_and(|svg| svg.starts_with("<svg")));
        assert_eq!(app_logo_svg("nope"), None);
    }
}
