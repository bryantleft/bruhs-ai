//! Shared command-palette action catalog, filtering, grouping, and selection
//! navigation used by both `bruhs-web` and `bruhs-desktop`.

use crate::logic::app_link::THREAD_LINK_PREFIX;

/// Every command the ⌘K palette can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteActionId {
    NavToday,
    NavChat,
    NavInbox,
    NavKnowledge,
    NavTasks,
    NavCalendar,
    NavLife,
    NavAutomations,
    NavWorkbench,
    NavUsage,
    NavWhiteboards,
    NewWhiteboard,
    NavMeetings,
    NavPeople,
    NavSearch,
    NavTerminal,
    OpenProject,
    NewThread,
    ImportThread,
    MoveIn,
    PinThread,
    SettleThread,
    CopyThreadLink,
    CopyPromptLink,
    CopyPromptLinkWithContext,
    CopyResumeCommand,
    CopyThreadMarkdown,
    ContinueInWorkbench,
    CopyPullLink,
    CopyPullNumber,
    NewTask,
    PlanDay,
    SmartScheduling,
    NewDocument,
    ImportConversation,
    NewWebClip,
    Capture,
    NewMeetingNote,
    ToggleSidebar,
    ToggleDiff,
    TogglePanel,
    ToggleTasks,
    ToggleTerminal,
    NewTerminal,
    OpenSystemTerminal,
    LocalServers,
    TogglePreview,
    ToggleFiles,
    StashPrompt,
    OpenInEditor,
    ModelSelect,
    FocusNextArea,
    FocusPreviousArea,
    Settings,
    ReportBug,
}

/// One row in the command palette: typed `action`, stable selector `id`,
/// `group` heading, `label`, and right-side `hint`.
#[derive(Debug, PartialEq, Eq)]
pub struct PaletteAction {
    pub action: PaletteActionId,
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

pub const PALETTE_ACTIONS: &[PaletteAction] = &[
    PaletteAction {
        action: PaletteActionId::NavToday,
        id: "nav-today",
        group: "Navigate",
        label: "Today",
        hint: "plan & focus",
    },
    PaletteAction {
        action: PaletteActionId::NavChat,
        id: "nav-chat",
        group: "Navigate",
        label: "Threads",
        hint: "conversations",
    },
    PaletteAction {
        action: PaletteActionId::NavInbox,
        id: "nav-inbox",
        group: "Navigate",
        label: "Inbox",
        hint: "messages and replies",
    },
    PaletteAction {
        action: PaletteActionId::NavKnowledge,
        id: "nav-knowledge",
        group: "Navigate",
        label: "Knowledge",
        hint: "documents & sources",
    },
    PaletteAction {
        action: PaletteActionId::NavTasks,
        id: "nav-tasks",
        group: "Navigate",
        label: "Tasks",
        hint: "projects & issues",
    },
    PaletteAction {
        action: PaletteActionId::NavCalendar,
        id: "nav-calendar",
        group: "Navigate",
        label: "Calendar",
        hint: "schedule & events",
    },
    PaletteAction {
        action: PaletteActionId::NavLife,
        id: "nav-life",
        group: "Navigate",
        label: "Life",
        hint: "finance, health & habits",
    },
    PaletteAction {
        action: PaletteActionId::NavAutomations,
        id: "nav-automations",
        group: "Navigate",
        label: "Agent workflows",
        hint: "permissions, jobs & audit",
    },
    PaletteAction {
        action: PaletteActionId::NavMeetings,
        id: "nav-meetings",
        group: "Navigate",
        label: "Meetings",
        hint: "recorded conversations",
    },
    PaletteAction {
        action: PaletteActionId::NavWorkbench,
        id: "nav-workbench",
        group: "Navigate",
        label: "Workbench",
        hint: "agents, delivery, verification, usage and providers",
    },
    PaletteAction {
        action: PaletteActionId::NavUsage,
        id: "open-usage",
        group: "Navigate",
        label: "Usage",
        hint: "provider limits, tokens, and cost",
    },
    PaletteAction {
        action: PaletteActionId::NavWhiteboards,
        id: "nav-whiteboards",
        group: "Navigate",
        label: "Whiteboards",
        hint: "local diagrams for this project",
    },
    PaletteAction {
        action: PaletteActionId::NewWhiteboard,
        id: "new-whiteboard",
        group: "Create",
        label: "New whiteboard",
        hint: "draw and link a project diagram",
    },
    PaletteAction {
        action: PaletteActionId::NavPeople,
        id: "nav-people",
        group: "Navigate",
        label: "People",
        hint: "meeting profiles",
    },
    PaletteAction {
        action: PaletteActionId::NavSearch,
        id: "nav-search",
        group: "Navigate",
        label: "Search",
        hint: "everything, instantly",
    },
    PaletteAction {
        action: PaletteActionId::NavTerminal,
        id: "nav-terminal",
        group: "Navigate",
        label: "Terminal",
        hint: "shells, no thread needed",
    },
    PaletteAction {
        action: PaletteActionId::OpenProject,
        id: "open-project",
        group: "Agent",
        label: "Choose project folder",
        hint: "attach a folder to this thread",
    },
    PaletteAction {
        action: PaletteActionId::NewThread,
        id: "new-thread",
        group: "Agent",
        label: "New thread",
        hint: "⌘⇧O",
    },
    PaletteAction {
        action: PaletteActionId::ImportThread,
        id: "import-thread",
        group: "Agent",
        label: "Import thread...",
        hint: "Claude Code, Codex, Cursor",
    },
    PaletteAction {
        action: PaletteActionId::MoveIn,
        id: "move-in",
        group: "Agent",
        label: crate::imports::MOVE_IN_COMMAND,
        hint: crate::imports::MOVE_IN_COMMAND_HINT,
    },
    PaletteAction {
        action: PaletteActionId::PinThread,
        id: "pin-thread",
        group: "Actions",
        label: "Pin / unpin thread",
        hint: "⌘⇧P",
    },
    PaletteAction {
        action: PaletteActionId::SettleThread,
        id: "settle-thread",
        group: "Actions",
        label: "Settle / unsettle thread",
        hint: "⌘⇧S",
    },
    PaletteAction {
        action: PaletteActionId::CopyThreadLink,
        id: "copy-thread-link",
        group: "Actions",
        label: "Copy thread link",
        hint: "⌘⇧C",
    },
    PaletteAction {
        action: PaletteActionId::CopyPromptLink,
        id: "copy-prompt-link",
        group: "Actions",
        label: "Copy prompt link",
        hint: "Share the composer draft",
    },
    PaletteAction {
        action: PaletteActionId::CopyResumeCommand,
        id: "copy-resume-command",
        group: "Actions",
        label: "Copy resume command",
        hint: "Claude Code / Codex",
    },
    PaletteAction {
        action: PaletteActionId::CopyThreadMarkdown,
        id: "copy-thread-markdown",
        group: "Actions",
        label: "Copy thread as Markdown",
        hint: "for Cursor and others",
    },
    PaletteAction {
        action: PaletteActionId::ContinueInWorkbench,
        id: "continue-in-workbench",
        group: "Actions",
        label: "Continue in workbench",
        hint: "local task with this conversation",
    },
    PaletteAction {
        action: PaletteActionId::CopyPullLink,
        id: "copy-pull-link",
        group: "Actions",
        label: "Copy pull request link",
        hint: "open pull request",
    },
    PaletteAction {
        action: PaletteActionId::CopyPullNumber,
        id: "copy-pull-number",
        group: "Actions",
        label: "Copy pull request number",
        hint: "# and the number",
    },
    PaletteAction {
        action: PaletteActionId::NewTask,
        id: "new-task",
        group: "Tasks",
        label: "New task",
        hint: "create",
    },
    PaletteAction {
        action: PaletteActionId::PlanDay,
        id: "plan-day",
        group: "Planning",
        label: "Plan my day",
        hint: "review focus blocks",
    },
    PaletteAction {
        action: PaletteActionId::SmartScheduling,
        id: "smart-scheduling",
        group: "Planning",
        label: "Smart scheduling",
        hint: "availability, links & conflicts",
    },
    PaletteAction {
        action: PaletteActionId::NewDocument,
        id: "new-document",
        group: "Knowledge",
        label: "New document",
        hint: "Markdown note",
    },
    PaletteAction {
        action: PaletteActionId::ImportConversation,
        id: "import-conversation",
        group: "Inbox",
        label: "Import conversation",
        hint: "email, Slack, Discord, iMessage, X",
    },
    PaletteAction {
        action: PaletteActionId::NewWebClip,
        id: "new-web-clip",
        group: "Knowledge",
        label: "Save web clip",
        hint: "source & excerpt",
    },
    PaletteAction {
        action: PaletteActionId::Capture,
        id: "capture",
        group: "Actions",
        label: "Capture anything",
        hint: "⌘⇧Space",
    },
    PaletteAction {
        action: PaletteActionId::NewMeetingNote,
        id: "new-meeting-note",
        group: "Meetings",
        label: "New meeting note",
        hint: "local text",
    },
    // ⌘B is context-aware: toggles the chat sidebar in Chat view, the
    // project sidebar in Tasks view. One shortcut, one mental model.
    PaletteAction {
        action: PaletteActionId::ToggleSidebar,
        id: "toggle-sidebar",
        group: "View",
        label: "Toggle sidebar",
        hint: "⌘B",
    },
    PaletteAction {
        action: PaletteActionId::ToggleDiff,
        id: "toggle-diff",
        group: "View",
        label: "Toggle diff panel",
        hint: "⌘D",
    },
    PaletteAction {
        action: PaletteActionId::TogglePanel,
        id: "toggle-panel",
        group: "View",
        label: "Toggle right panel",
        hint: "⌘⌥B",
    },
    PaletteAction {
        action: PaletteActionId::ToggleTasks,
        id: "toggle-tasks",
        group: "View",
        label: "Toggle tasks panel",
        hint: "⌘⇧T",
    },
    PaletteAction {
        action: PaletteActionId::ToggleTerminal,
        id: "toggle-terminal",
        group: "View",
        label: "Toggle terminal",
        hint: "⌘J",
    },
    PaletteAction {
        action: PaletteActionId::NewTerminal,
        id: "new-terminal",
        group: "View",
        label: "New terminal",
        hint: "project or home",
    },
    PaletteAction {
        action: PaletteActionId::OpenSystemTerminal,
        id: "open-terminal",
        group: "View",
        label: "Open in system Terminal",
        hint: "app",
    },
    PaletteAction {
        action: PaletteActionId::LocalServers,
        id: "local-servers",
        group: "View",
        label: "Open a local server…",
        hint: "servers",
    },
    PaletteAction {
        action: PaletteActionId::TogglePreview,
        id: "toggle-preview",
        group: "View",
        label: "Toggle preview",
        hint: "⌘⇧J",
    },
    PaletteAction {
        action: PaletteActionId::ToggleFiles,
        id: "toggle-files",
        group: "View",
        label: "Toggle files panel",
        hint: "project tree",
    },
    PaletteAction {
        action: PaletteActionId::StashPrompt,
        id: "stash-prompt",
        group: "Actions",
        label: "Stash prompt",
        hint: "⌘S",
    },
    PaletteAction {
        action: PaletteActionId::OpenInEditor,
        id: "open-in-editor",
        group: "Actions",
        label: "Open project in editor",
        hint: "⌘⌥O",
    },
    PaletteAction {
        action: PaletteActionId::ModelSelect,
        id: "model-picker",
        group: "Actions",
        label: "Model",
        hint: "switch provider",
    },
    PaletteAction {
        action: PaletteActionId::CopyPromptLinkWithContext,
        id: "copy-prompt-link-with-context",
        group: "Actions",
        label: "Copy prompt link with repo and model",
        hint: "",
    },
    PaletteAction {
        action: PaletteActionId::Settings,
        id: "settings",
        group: "Actions",
        label: "Settings",
        hint: "preferences",
    },
    PaletteAction {
        action: PaletteActionId::ReportBug,
        id: "report-bug",
        group: "Actions",
        label: "Report a bug",
        hint: "opens browser",
    },
    PaletteAction {
        action: PaletteActionId::FocusNextArea,
        id: "workspace.focusNext",
        group: "Actions",
        label: "Focus next workspace area",
        hint: "F6",
    },
    PaletteAction {
        action: PaletteActionId::FocusPreviousArea,
        id: "workspace.focusPrevious",
        group: "Actions",
        label: "Focus previous workspace area",
        hint: "Shift+F6",
    },
];

/// Whether `action` matches a pre-lowercased raw query substring.
#[must_use]
pub fn action_matches_query(action: &PaletteAction, lower_query: &str) -> bool {
    lower_query.is_empty()
        || action.label.to_lowercase().contains(lower_query)
        || action.group.to_lowercase().contains(lower_query)
        || action.hint.to_lowercase().contains(lower_query)
}

/// Filter [`PALETTE_ACTIONS`] by a raw query (lowercased internally).
#[must_use]
pub fn filtered_actions(query: &str) -> Vec<&'static PaletteAction> {
    let lower = query.to_lowercase();
    PALETTE_ACTIONS
        .iter()
        .filter(|action| action_matches_query(action, &lower))
        .collect()
}

/// Stable-sort `actions` by first-seen group order in [`PALETTE_ACTIONS`] so
/// keyboard indices always match the rendered group headings.
pub fn group_actions_in_catalog_order(actions: &mut [&'static PaletteAction]) {
    actions.sort_by_key(|action| {
        PALETTE_ACTIONS
            .iter()
            .position(|candidate| candidate.group == action.group)
    });
}

/// Filter [`PALETTE_ACTIONS`] and group them in catalog first-seen group order.
#[must_use]
pub fn grouped_actions(query: &str) -> Vec<&'static PaletteAction> {
    let mut actions = filtered_actions(query);
    group_actions_in_catalog_order(&mut actions);
    actions
}

/// Clamp a selected row index into `0..count` (or `0` when empty).
#[must_use]
pub fn clamp_selected_index(index: usize, count: usize) -> usize {
    if count == 0 {
        0
    } else {
        index.min(count - 1)
    }
}

/// Wrap-around up/down selection navigation across `count` items.
/// Returns `None` for keys other than up/down arrows.
#[must_use]
pub fn move_selected_index(index: usize, count: usize, key: &str) -> Option<usize> {
    if !matches!(
        key,
        "down" | "arrowdown" | "ArrowDown" | "up" | "arrowup" | "ArrowUp"
    ) {
        return None;
    }
    if count == 0 {
        return Some(0);
    }
    let index = clamp_selected_index(index, count);
    match key {
        "down" | "arrowdown" | "ArrowDown" => Some((index + 1) % count),
        "up" | "arrowup" | "ArrowUp" => Some(if index == 0 { count - 1 } else { index - 1 }),
        _ => None,
    }
}

/// The id inside a pasted `bruhs://thread/<id>` reference.
#[must_use]
pub fn thread_link_id(query: &str) -> Option<&str> {
    let rest = query.trim().strip_prefix(THREAD_LINK_PREFIX)?;
    let id = rest.trim_end_matches('/');
    (!id.is_empty()).then_some(id)
}

/// Every whitespace-separated word of `query` appears in `haystack`
/// (case-insensitive). An empty query matches everything.
#[must_use]
pub fn text_matches_query(haystack: &str, query: &str) -> bool {
    let hay = haystack.to_lowercase();
    query
        .split_whitespace()
        .all(|word| hay.contains(&word.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_ids_are_unique_and_grouping_is_contiguous() {
        let mut ids = HashSet::new();
        for action in PALETTE_ACTIONS {
            assert!(ids.insert(action.id), "duplicate id {}", action.id);
        }

        let grouped = grouped_actions("");
        assert_eq!(grouped.len(), PALETTE_ACTIONS.len());
        let mut seen = HashSet::new();
        let mut prev = None;
        for action in grouped {
            if prev != Some(action.group) {
                assert!(seen.insert(action.group), "group must be contiguous");
                prev = Some(action.group);
            }
        }
    }

    #[test]
    fn selection_navigation_clamps_and_wraps() {
        assert_eq!(clamp_selected_index(0, 0), 0);
        assert_eq!(clamp_selected_index(12, 7), 6);
        assert_eq!(move_selected_index(0, 7, "ArrowDown"), Some(1));
        assert_eq!(move_selected_index(6, 7, "down"), Some(0));
        assert_eq!(move_selected_index(0, 7, "ArrowUp"), Some(6));
        assert_eq!(move_selected_index(9, 7, "up"), Some(5));
        assert_eq!(move_selected_index(0, 0, "ArrowDown"), Some(0));
        assert_eq!(move_selected_index(0, 7, "Enter"), None);
    }

    #[test]
    fn thread_link_and_word_matching() {
        assert_eq!(thread_link_id("  bruhs://thread/abc123/ "), Some("abc123"));
        assert_eq!(thread_link_id("bruhs://thread/"), None);
        assert_eq!(thread_link_id("https://example.com"), None);
        assert!(text_matches_query("Hello World Project", "proj hello"));
        assert!(!text_matches_query("Hello World", "proj"));
        assert!(text_matches_query("Anything", "   "));
    }
}
