//! Models reported by an agent runtime and how they populate the picker.
//!
//! The runtime CLI is the source of truth for which models an account can run
//! (Cursor's `--list-models`), so the pickers list them instead of a copy that
//! would drift. Each one is a `runtime/model` selection, which routes exactly
//! like a typed custom model.

use serde::{Deserialize, Serialize};

use crate::agent::{custom_model_selection, AgentProvider, ModelId, ModelInfo, MODEL_CATALOG};

/// Runtimes whose CLI can list the account's models.
pub const DISCOVERABLE_PROVIDERS: [AgentProvider; 2] =
    [AgentProvider::Cursor, AgentProvider::Antigravity];

/// One selectable model, owned so a runtime's reported models can sit beside
/// the static catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelChoice {
    /// The selection a thread stores (`cursor/gpt-5`).
    pub id: String,
    /// Name shown in pickers.
    pub label: String,
    pub provider: AgentProvider,
}

impl From<&ModelInfo> for ModelChoice {
    fn from(model: &ModelInfo) -> Self {
        Self {
            id: model.id.to_string(),
            label: model.label.to_string(),
            provider: model.provider,
        }
    }
}

/// `GET /api/agent/models/{provider}`: the account's models, or why they could
/// not be listed. An error never hides the catalog's default entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeModels {
    #[serde(default)]
    pub models: Vec<ModelChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The catalog in display order, with each runtime's `discovered` models placed
/// after that runtime's catalog entries. Duplicates of a catalog id, repeats,
/// and models filed under another runtime's prefix are dropped.
pub fn picker_models(discovered: &[ModelChoice]) -> Vec<ModelChoice> {
    let mut models: Vec<ModelChoice> = MODEL_CATALOG.iter().map(ModelChoice::from).collect();
    for model in discovered {
        let routed = custom_model_selection(&model.id)
            .is_some_and(|selection| selection.provider() == model.provider);
        if !routed || models.iter().any(|existing| existing.id == model.id) {
            continue;
        }
        let at = models
            .iter()
            .rposition(|existing| existing.provider == model.provider)
            .map_or(models.len(), |index| index + 1);
        models.insert(at, model.clone());
    }
    models
}

/// One runtime's listing, as each surface keeps it.
pub type Listing = (AgentProvider, RuntimeModels);

/// Native choices come from the CLI. External
/// models extend their runtime's default entry.
pub fn listed_models(listings: &[Listing]) -> Vec<ModelChoice> {
    let mut models = Vec::new();
    for provider in [AgentProvider::Codex, AgentProvider::Claude] {
        if let Some((_, listing)) = listings.iter().find(|(listed, _)| *listed == provider) {
            models.extend(
                listing
                    .models
                    .iter()
                    .filter(|model| {
                        model.provider == provider
                            && model
                                .id
                                .parse::<ModelId>()
                                .is_ok_and(|id| id.provider() == provider)
                    })
                    .cloned(),
            );
        }
    }
    let external: Vec<_> = listings
        .iter()
        .filter(|(provider, _)| provider.is_external())
        .flat_map(|(_, listing)| listing.models.iter().cloned())
        .collect();
    models.extend(picker_models(&external));
    models
}

/// Why `provider` could not list the account's models, as a picker footer line.
/// Models kept from an earlier listing are still offered, so the line says so.
pub fn listing_error_line(listings: &[Listing], provider: AgentProvider) -> Option<String> {
    let (_, listing) = listings.iter().find(|(listed, _)| *listed == provider)?;
    let error = listing.error.as_deref()?;
    Some(if listing.models.is_empty() {
        format!("{} models unavailable: {error}", provider.label())
    } else {
        format!("{} models may be out of date: {error}", provider.label())
    })
}

/// Replace `provider`'s listing. Returns whether anything changed.
pub fn replace_listing(
    listings: &mut Vec<Listing>,
    provider: AgentProvider,
    listing: RuntimeModels,
) -> bool {
    if listings
        .iter()
        .any(|(listed, previous)| *listed == provider && *previous == listing)
    {
        return false;
    }
    listings.retain(|(listed, _)| *listed != provider);
    listings.push((provider, listing));
    true
}

/// The model the picker highlight at `index` is on: a row's id, or the custom
/// row's after the rows.
pub fn highlighted_id<'a>(
    rows: &'a [ModelChoice],
    custom: Option<&'a str>,
    index: usize,
) -> Option<&'a str> {
    rows.get(index)
        .map(|row| row.id.as_str())
        .or_else(|| (index == rows.len()).then_some(custom).flatten())
}

/// Where the highlight goes after the rows change under it: onto the row that
/// now shows `previous` (the model it was on), else the custom row when that
/// offers `previous`, else `fallback` kept within the rows. Arriving rows never
/// move the highlight to another model.
pub fn reanchor_highlight(
    previous: Option<&str>,
    rows: &[ModelChoice],
    custom: Option<&str>,
    fallback: usize,
) -> usize {
    if let Some(previous) = previous {
        if let Some(index) = rows.iter().position(|row| row.id == previous) {
            return index;
        }
        if custom == Some(previous) {
            return rows.len();
        }
    }
    let count = rows.len() + usize::from(custom.is_some());
    fallback.min(count.saturating_sub(1))
}

/// Parse `cursor-agent --list-models` output:
///
/// ```text
/// Available models
///
/// auto - Auto (current, default)
/// gpt-5 - GPT-5
///
/// Tip: use --model <id> …
/// ```
///
/// Only lines between the header and the `Tip:` footer are read, and each must
/// be `id`, optionally followed by `- label` and `(current, default)` markers.
/// ANSI escapes are ignored and invalid model ids are skipped. `None` means the
/// output is not a listing (no header), so the caller can report it rather
/// than show an empty list; Cursor's "No models available" reply is `Some([])`.
pub fn parse_cursor_models(output: &str) -> Option<Vec<ModelChoice>> {
    let provider = AgentProvider::Cursor;
    let text = strip_ansi(output);
    let mut lines = text.lines().map(str::trim);
    if text
        .lines()
        .any(|line| line.trim().starts_with("No models available"))
    {
        return Some(Vec::new());
    }
    lines.find(|line| {
        line.trim_end_matches(':')
            .eq_ignore_ascii_case("Available models")
    })?;
    let mut models: Vec<ModelChoice> = Vec::new();
    for line in lines {
        if line.starts_with("Tip:") {
            break;
        }
        if line.is_empty() {
            continue;
        }
        let (id, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = strip_markers(rest.trim());
        let label = match rest.strip_prefix('-') {
            Some(label) => label.trim(),
            None if rest.is_empty() => "",
            None => continue,
        };
        let Some(selection) = custom_model_selection(&format!("{}{id}", provider.model_prefix()))
        else {
            continue;
        };
        let id = selection.into_inner();
        if models.iter().any(|model| model.id == id) {
            continue;
        }
        models.push(ModelChoice {
            label: if label.is_empty() {
                id[provider.model_prefix().len()..].to_string()
            } else {
                label.to_string()
            },
            id,
            provider,
        });
    }
    Some(models)
}

/// Parse models advertised by an ACP `session/new` result (`configOptions` model
/// selector or `models.availableModels`) under `provider`'s prefix.
pub fn parse_acp_models(session: &serde_json::Value, provider: AgentProvider) -> Vec<ModelChoice> {
    let mut models: Vec<ModelChoice> = Vec::new();
    let mut push = |raw_id: &str, raw_label: Option<&str>| {
        let raw_id = raw_id.trim();
        if raw_id.is_empty() || raw_id == "default" {
            return;
        }
        let prefixed = format!("{}{raw_id}", provider.model_prefix());
        let Some(selection) = custom_model_selection(&prefixed) else {
            return;
        };
        let id = selection.into_inner();
        if models.iter().any(|existing| existing.id == id) {
            return;
        }
        let label = raw_label
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .map_or_else(
                || id[provider.model_prefix().len()..].to_string(),
                str::to_string,
            );
        models.push(ModelChoice {
            id,
            label,
            provider,
        });
    };

    if let Some(options) = session["configOptions"].as_array() {
        for option in options {
            let is_model = option["id"].as_str() == Some("model")
                || option["category"].as_str() == Some("model");
            if !is_model {
                continue;
            }
            for entry in option["options"].as_array().into_iter().flatten() {
                if let Some(group) = entry["options"].as_array() {
                    for choice in group {
                        if let Some(value) = choice["value"].as_str() {
                            push(value, choice["name"].as_str().or(choice["label"].as_str()));
                        }
                    }
                } else if let Some(value) = entry["value"].as_str() {
                    push(value, entry["name"].as_str().or(entry["label"].as_str()));
                }
            }
        }
    }

    if let Some(available) = session["models"]["availableModels"].as_array() {
        for entry in available {
            let raw_id = entry["modelId"]
                .as_str()
                .or_else(|| entry["id"].as_str())
                .unwrap_or_default();
            let raw_label = entry["name"]
                .as_str()
                .or_else(|| entry["displayName"].as_str());
            push(raw_id, raw_label);
        }
    }

    models
}

/// Parse models from Antigravity's `v1internal:fetchAvailableModels` response.
/// Gemini models sort first, followed by third-party models offered by the account.
pub fn parse_antigravity_models(data: &serde_json::Value) -> Vec<ModelChoice> {
    let Some(map) = data["models"].as_object() else {
        return Vec::new();
    };
    let mut entries: Vec<(u8, String, String)> = Vec::new();
    for (raw_id, model) in map {
        if model["disabled"] == true || model["hidden"] == true || model["isInternal"] == true {
            continue;
        }
        let Some(selection) = custom_model_selection(&format!(
            "{}{}",
            AgentProvider::Antigravity.model_prefix(),
            raw_id.trim()
        )) else {
            continue;
        };
        let id = selection.into_inner();
        let label = model["displayName"]
            .as_str()
            .or_else(|| model["name"].as_str())
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .map_or_else(|| raw_id.trim().to_string(), str::to_string);
        let provider = model["modelProvider"].as_str();
        let rank = if raw_id.starts_with("gemini-") || provider == Some("MODEL_PROVIDER_GOOGLE") {
            0
        } else {
            1
        };
        entries.push((rank, id, label));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    entries
        .into_iter()
        .map(|(_, id, label)| ModelChoice {
            id,
            label,
            provider: AgentProvider::Antigravity,
        })
        .collect()
}

/// `rest` without a trailing `(current)`, `(default)` or `(current, default)`.
fn strip_markers(rest: &str) -> &str {
    let Some(open) = rest
        .rfind('(')
        .filter(|&open| rest.ends_with(')') && (open == 0 || rest[..open].ends_with(' ')))
    else {
        return rest;
    };
    let markers = &rest[open + 1..rest.len() - 1];
    let only_markers = markers
        .split(',')
        .all(|marker| matches!(marker.trim(), "current" | "default"));
    if only_markers {
        rest[..open].trim_end()
    } else {
        rest
    }
}

/// `text` without terminal escape sequences: CSI (`ESC [ … final byte`), OSC
/// (`ESC ] … BEL` or `ESC ] … ESC \`, as in hyperlinks) and two-byte escapes.
/// Remove terminal formatting before interpreting CLI metadata.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// A short, readable reason the runtime's models are unavailable, from a failed
/// `--list-models` run's stderr.
pub fn cursor_list_error(stderr: &str) -> String {
    let text = strip_ansi(stderr);
    if text.contains("unknown option") {
        return "This Cursor CLI cannot list models. Run `cursor-agent update`.".to_string();
    }
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("Cursor could not list models.");
    let line = line.strip_prefix("Error:").map_or(line, str::trim);
    let mut message: String = line.chars().take(200).collect();
    if message.len() < line.len() {
        message.push('…');
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cursor(id: &str, label: &str) -> ModelChoice {
        ModelChoice {
            id: format!("cursor/{id}"),
            label: label.to_string(),
            provider: AgentProvider::Cursor,
        }
    }

    #[test]
    fn parses_the_cli_listing_with_colour_and_markers() {
        let output = "\u{1b}[2mAvailable models\u{1b}[22m\n\n\
            \u{1b}[32mauto\u{1b}[39m \u{1b}[2m- Auto\u{1b}[22m\u{1b}[2m (current, default)\u{1b}[22m\n\
            \u{1b}[36mgpt-5\u{1b}[39m \u{1b}[2m- GPT-5\u{1b}[22m\n\
            claude-opus-4-8 - Claude 4.8 Opus (Thinking)\n\
            composer-2\n\n\
            \u{1b}[2mTip: use \u{1b}[36m--model <id>\u{1b}[39m to switch.\u{1b}[22m\n";
        assert_eq!(
            parse_cursor_models(output),
            Some(vec![
                cursor("auto", "Auto"),
                cursor("gpt-5", "GPT-5"),
                cursor("claude-opus-4-8", "Claude 4.8 Opus (Thinking)"),
                cursor("composer-2", "composer-2"),
            ])
        );
    }

    #[test]
    fn reads_only_listing_lines_between_the_header_and_footer() {
        let output = "Loading models…\nAvailable models:\n\n\
            auto (current)\n\
            Fetching more\n\
            \u{1b}]8;;https://cursor.com\u{7}gpt-5\u{1b}]8;;\u{1b}\\ - GPT-5\n\n\
            Tip: use --model <id>\n\
            after - Not a model\n";
        assert_eq!(
            parse_cursor_models(output),
            Some(vec![cursor("auto", "auto"), cursor("gpt-5", "GPT-5")])
        );
        assert_eq!(parse_cursor_models("Loading models…\nauto - Auto\n"), None);
        assert_eq!(parse_cursor_models(""), None);
    }

    #[test]
    fn skips_invalid_ids_repeats_and_the_empty_listing() {
        assert_eq!(
            parse_cursor_models("No models available for this account."),
            Some(Vec::new())
        );
        let output = "Available models\n-flag - Not a model\ngpt-5 - GPT-5\ngpt-5 - GPT-5 again\n";
        assert_eq!(
            parse_cursor_models(output),
            Some(vec![cursor("gpt-5", "GPT-5")])
        );
    }

    #[test]
    fn discovered_models_follow_their_runtimes_catalog_entry() {
        let models = picker_models(&[
            cursor("gpt-5", "GPT-5"),
            cursor("default", "Duplicate of the catalog"),
            cursor("gpt-5", "Repeat"),
            cursor("auto", "Auto"),
            ModelChoice {
                id: "opencode/x".into(),
                label: "Filed under the wrong runtime".into(),
                provider: AgentProvider::Cursor,
            },
        ]);
        assert_eq!(models.len(), MODEL_CATALOG.len() + 2);
        let default = models
            .iter()
            .position(|model| model.id == "cursor/default")
            .unwrap();
        assert_eq!(models[default + 1], cursor("gpt-5", "GPT-5"));
        assert_eq!(models[default + 2], cursor("auto", "Auto"));
        assert_eq!(models[default + 3].provider, AgentProvider::Antigravity);
        assert_eq!(picker_models(&[]).len(), MODEL_CATALOG.len());
    }

    #[test]
    fn native_choices_only_appear_when_reported() {
        let codex = ModelChoice {
            id: "codex/new-model".into(),
            label: "New Codex model".into(),
            provider: AgentProvider::Codex,
        };
        let models = listed_models(&[
            (AgentProvider::Claude, RuntimeModels::default()),
            (
                AgentProvider::Codex,
                RuntimeModels {
                    models: vec![codex.clone()],
                    error: None,
                },
            ),
        ]);
        assert_eq!(models.first(), Some(&codex));
        assert_eq!(
            models
                .iter()
                .filter(|m| m.provider == AgentProvider::Codex)
                .count(),
            1
        );
        assert!(models
            .iter()
            .filter(|model| model.provider == AgentProvider::Claude)
            .map(|model| model.id.as_str())
            .eq(MODEL_CATALOG
                .iter()
                .filter(|model| model.provider == AgentProvider::Claude)
                .map(|model| model.id)));
    }

    #[test]
    fn listings_replace_per_runtime_and_explain_failures() {
        let mut listings = Vec::new();
        let listed = RuntimeModels {
            models: vec![cursor("gpt-5", "GPT-5")],
            error: None,
        };
        assert!(replace_listing(
            &mut listings,
            AgentProvider::Cursor,
            listed.clone()
        ));
        assert!(!replace_listing(
            &mut listings,
            AgentProvider::Cursor,
            listed
        ));
        assert_eq!(listed_models(&listings).len(), MODEL_CATALOG.len() + 1);
        assert_eq!(listing_error_line(&listings, AgentProvider::Cursor), None);
        let failed = RuntimeModels {
            models: Vec::new(),
            error: Some("Run `cursor-agent update`.".into()),
        };
        assert!(replace_listing(
            &mut listings,
            AgentProvider::Cursor,
            failed
        ));
        assert_eq!(listings.len(), 1);
        assert_eq!(
            listing_error_line(&listings, AgentProvider::Cursor).as_deref(),
            Some("Cursor models unavailable: Run `cursor-agent update`.")
        );
        assert_eq!(listing_error_line(&listings, AgentProvider::Claude), None);
        let stale = RuntimeModels {
            models: vec![cursor("gpt-5", "GPT-5")],
            error: Some("timed out".into()),
        };
        replace_listing(&mut listings, AgentProvider::Cursor, stale);
        assert_eq!(
            listing_error_line(&listings, AgentProvider::Cursor).as_deref(),
            Some("Cursor models may be out of date: timed out")
        );
    }

    #[test]
    fn arriving_rows_keep_the_highlight_on_its_model() {
        let before = picker_models(&[]);
        let after = picker_models(&[cursor("gpt-5", "GPT-5"), cursor("auto", "Auto")]);
        // A catalog row after the Cursor group keeps its model, not its index.
        let grok = before.iter().position(|m| m.id == "grok/default").unwrap();
        let previous = highlighted_id(&before, None, grok);
        let moved = reanchor_highlight(previous, &after, None, grok);
        assert_eq!(after[moved].id, "grok/default");
        assert_eq!(moved, grok + 2);
        // The custom row's model becoming a listed row keeps the highlight.
        let previous = highlighted_id(&before, Some("cursor/gpt-5"), before.len());
        assert_eq!(previous, Some("cursor/gpt-5"));
        let moved = reanchor_highlight(previous, &after, None, before.len());
        assert_eq!(after[moved].id, "cursor/gpt-5");
        // A model that disappears clamps the highlight into the rows.
        let short = vec![cursor("gpt-5", "GPT-5")];
        assert_eq!(reanchor_highlight(Some("gone"), &short, None, 9), 0);
        assert_eq!(reanchor_highlight(None, &[], None, 3), 0);
        assert_eq!(highlighted_id(&short, None, 4), None);
    }

    #[test]
    fn list_errors_are_short_and_name_the_fix() {
        assert_eq!(
            cursor_list_error("error: unknown option '--list-models'\n"),
            "This Cursor CLI cannot list models. Run `cursor-agent update`."
        );
        assert_eq!(
            cursor_list_error(
                "Error: Authentication required. Run 'agent login', pass --api-key/--auth-token, or set CURSOR_API_KEY/CURSOR_AUTH_TOKEN.\n"
            ),
            "Authentication required. Run 'agent login', pass --api-key/--auth-token, or set CURSOR_API_KEY/CURSOR_AUTH_TOKEN."
        );
        assert_eq!(cursor_list_error(""), "Cursor could not list models.");
        assert!(cursor_list_error(&"x".repeat(500)).ends_with('…'));
    }

    #[test]
    fn wire_form_omits_a_missing_error() {
        let json = serde_json::to_string(&RuntimeModels {
            models: vec![cursor("gpt-5", "GPT-5")],
            error: None,
        })
        .unwrap();
        assert_eq!(
            json,
            r#"{"models":[{"id":"cursor/gpt-5","label":"GPT-5","provider":"cursor"}]}"#
        );
        assert_eq!(
            serde_json::from_str::<RuntimeModels>("{}").unwrap(),
            RuntimeModels::default()
        );
    }

    #[test]
    fn parses_antigravity_acp_and_api_model_listings() {
        let session = serde_json::json!({
            "configOptions": [
                {"id": "mode", "options": [{"value": "plan", "name": "Plan"}]},
                {
                    "id": "model",
                    "type": "select",
                    "options": [
                        {"value": "gemini-4-neon", "name": "Gemini 4 Neon"},
                        {"group": "Gemini", "options": [
                            {"value": "gemini-4-argon", "name": "Gemini 4 Argon"},
                            {"value": "gemini-4-neon", "name": "Duplicate"}
                        ]}
                    ]
                }
            ],
            "models": {
                "availableModels": [
                    {"modelId": "gemini-3.8-flash", "name": "Gemini 3.8 Flash"},
                    {"modelId": "default", "name": "Default"}
                ]
            }
        });
        let parsed = parse_acp_models(&session, AgentProvider::Antigravity);
        assert_eq!(
            parsed
                .iter()
                .map(|m| (m.id.as_str(), m.label.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("antigravity/gemini-4-neon", "Gemini 4 Neon"),
                ("antigravity/gemini-4-argon", "Gemini 4 Argon"),
                ("antigravity/gemini-3.8-flash", "Gemini 3.8 Flash"),
            ]
        );

        let api = serde_json::json!({
            "models": {
                "claude-sonnet-5": {"displayName": "Claude Sonnet 5", "modelProvider": "MODEL_PROVIDER_ANTHROPIC"},
                "gemini-4-neon": {"displayName": "Gemini 4 Neon", "modelProvider": "MODEL_PROVIDER_GOOGLE"},
                "gemini-4-argon": {"modelProvider": "MODEL_PROVIDER_GOOGLE"},
                "hidden-model": {"displayName": "Hidden", "hidden": true}
            }
        });
        let from_api = parse_antigravity_models(&api);
        assert_eq!(
            from_api
                .iter()
                .map(|m| (m.id.as_str(), m.label.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("antigravity/gemini-4-argon", "gemini-4-argon"),
                ("antigravity/gemini-4-neon", "Gemini 4 Neon"),
                ("antigravity/claude-sonnet-5", "Claude Sonnet 5"),
            ]
        );
    }
}
