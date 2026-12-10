mod settings_workflows;
mod thread_branch_picker;
mod thread_details_scripts;
mod thread_resource_flow;
use super::threads_ui::{
    step_thread_index, thread_link, thread_selection_after_delete, THREAD_TITLE_GENERAL,
};
use super::Overlay;
use super::TaskGlyph;
use super::{
    calendar_anchor_after_event_dialog_open, canonical_project_location,
    click_task_detail_status_chip_like_web, default_event_start,
    desktop_model_provider_groups_like_web, desktop_state_backup_path, event_color,
    event_form_times_from_inputs, event_timegrid_surface_color, event_timegrid_text_color,
    focused_input_should_receive_plain_shortcut, format_desktop_due_date,
    format_event_form_datetime, format_full_date, format_month_year, format_week_range,
    home_dir_path, initial_active_thread_id_after_start, initial_active_view_after_start,
    initial_calendar_anchor_after_start, initial_calendar_mode_after_start,
    initial_permission_mode_from_persisted, initial_selected_calendar_event_after_start,
    initial_selected_project_after_start, initial_selected_work_item_after_start,
    initial_sidebar_visible_after_start, is_web_checkbox_activation_key, lay_out_timegrid_events,
    load_desktop_state_from_path, load_desktop_state_with_backup, move_timegrid_event_to,
    move_work_item_to_status, normalize_event_form_times, parse_event_form_datetime,
    permission_mode_after_cycle, project_delete_prompt, project_filter_selection_after_change,
    project_picker_directory_error_like_web, project_task_count, provider_label,
    push_recent_project, read_project_directory, resize_timegrid_event_end_to,
    restored_thread_model_id, restored_thread_permission_mode, right_panel_after_toggle,
    select_task_detail_priority_option_like_web, select_task_detail_project_option_like_web,
    select_task_detail_status_option_like_web, selected_project_name_like_web, showing_surface,
    snap_timegrid_offset_seconds, task_create_selected_work_item_after_submit,
    task_detail_menu_after_native_select_selection, tasks_panel_visibility_after_toggle,
    work_item_due_on, write_desktop_state_atomically, AgentProvider, AppView, ClosePanel,
    DesktopCalendarEvent, DesktopCalendarMode, DesktopPriority, DesktopProject,
    DesktopProjectLocation, DesktopTaskViewMode, DesktopWorkItem, DesktopWorkItemStatus,
    FocusCommandBar, OpenLocalServers, OpenProjectPicker, OpenSettings, PermissionMode,
    PersistedThread, PersistedWorkspaceState, RightPanelSurface, TaskCreateMenu, TaskDetailMenu,
    ToggleDiff, TogglePanel, WorkItemPlanning, Workspace, CALENDAR_ACTION_GROUP_GAP_PX,
    CALENDAR_BODY_FONT_FAMILY, CALENDAR_CONTROL_RADIUS_PX, CALENDAR_DATE_TEXT_SIZE_PX,
    CALENDAR_HEADER_BORDER_OPACITY, CALENDAR_HEADER_TITLE_GROUP_GAP_PX,
    CALENDAR_MONTH_CELL_BORDER_OPACITY, CALENDAR_MONTH_CELL_PADDING_PX,
    CALENDAR_MONTH_TODAY_RADIUS_PX, CALENDAR_MONTH_TODAY_SIZE_PX, CALENDAR_NAV_BUTTON_SIZE_PX,
    CALENDAR_NAV_GROUP_GAP_PX, CALENDAR_NAV_TEXT_SIZE_PX, CALENDAR_NEW_EVENT_LABEL,
    CALENDAR_NEXT_LABEL, CALENDAR_PILL_DOT_RADIUS_PX, CALENDAR_PILL_DOT_SIZE_PX,
    CALENDAR_PILL_TEXT_SIZE_PX, CALENDAR_PREVIOUS_LABEL, CALENDAR_TASK_DUE_LABEL,
    CALENDAR_TIMEGRID_AXIS_WIDTH_PX, CALENDAR_TIMEGRID_COLUMN_BORDER_OPACITY,
    CALENDAR_TIMEGRID_EVENT_BG_OPACITY, CALENDAR_TIMEGRID_EVENT_BORDER_OPACITY,
    CALENDAR_TIMEGRID_EVENT_HOVER_BG_OPACITY, CALENDAR_TIMEGRID_EVENT_INSET_PX,
    CALENDAR_TIMEGRID_EVENT_RADIUS_PX, CALENDAR_TIMEGRID_EVENT_TEXT_SIZE_PX,
    CALENDAR_TIMEGRID_EVENT_X_PADDING_PX, CALENDAR_TIMEGRID_EVENT_Y_PADDING_PX,
    CALENDAR_TIMEGRID_HEADER_BORDER_OPACITY, CALENDAR_TIMEGRID_HEADER_TEXT_SIZE_PX,
    CALENDAR_TIMEGRID_HEADER_X_PADDING_PX, CALENDAR_TIMEGRID_HEADER_Y_PADDING_PX,
    CALENDAR_TIMEGRID_HOUR_LABEL_BORDER_OPACITY, CALENDAR_TIMEGRID_HOUR_SLOT_BORDER_OPACITY,
    CALENDAR_TIMEGRID_HOUR_TEXT_SIZE_PX, CALENDAR_TIMEGRID_HOUR_TOP_PADDING_PX,
    CALENDAR_TIMEGRID_HOUR_X_PADDING_PX, CALENDAR_TIMEGRID_NOW_DOT_OFFSET_PX,
    CALENDAR_TIMEGRID_NOW_DOT_RADIUS_PX, CALENDAR_TIMEGRID_NOW_LINE_HEIGHT_PX,
    CALENDAR_TODAY_TEXT_SIZE_PX, CALENDAR_TODAY_X_PADDING_PX, CALENDAR_WEEKDAY_X_PADDING_PX,
    CALENDAR_WEEKDAY_Y_PADDING_PX, CHAT_NO_ACTIVE_THREAD_LABEL, CHAT_NO_ACTIVE_THREAD_TEXT_SIZE_PX,
    COMMAND_ACTIONS, COMMAND_BAR_ACTION_RADIUS_PX, COMMAND_BAR_ACTION_TEXT_SIZE_PX,
    COMMAND_BAR_ACTION_X_PADDING_PX, COMMAND_BAR_ACTION_Y_PADDING_PX, COMMAND_BAR_BODY_FONT_FAMILY,
    COMMAND_BAR_EMPTY_X_PADDING_PX, COMMAND_BAR_EMPTY_Y_PADDING_PX, COMMAND_BAR_FOOTER_HINT_GAP_PX,
    COMMAND_BAR_FOOTER_TEXT_SIZE_PX, COMMAND_BAR_FOOTER_X_PADDING_PX,
    COMMAND_BAR_FOOTER_Y_PADDING_PX, COMMAND_BAR_GROUP_BOTTOM_PADDING_PX,
    COMMAND_BAR_GROUP_TEXT_SIZE_PX, COMMAND_BAR_GROUP_TOP_PADDING_PX,
    COMMAND_BAR_GROUP_X_PADDING_PX, COMMAND_BAR_INPUT_PLACEHOLDER, COMMAND_BAR_INPUT_TEXT_SIZE_PX,
    COMMAND_BAR_INPUT_X_PADDING_PX, COMMAND_BAR_INPUT_Y_PADDING_PX, COMMAND_BAR_LABEL_FONT_FAMILY,
    COMMAND_BAR_LIST_MAX_HEIGHT_PX, COMMAND_BAR_LIST_X_PADDING_PX, COMMAND_BAR_LIST_Y_PADDING_PX,
    COMMAND_BAR_OVERLAY_OPACITY, DESKTOP_DIALOG_LG_WIDTH_PX, DESKTOP_DIALOG_MD_WIDTH_PX,
    DESKTOP_DIALOG_RADIUS_PX, DESKTOP_HOUR_ROW_PX, DESKTOP_MODAL_FOCUS_END_TAB_INDEX,
    DESKTOP_MODAL_FOCUS_START_TAB_INDEX, DESKTOP_MODAL_FOCUS_TRAP_KEY,
    DESKTOP_MODAL_HEADER_X_PADDING_PX, DESKTOP_MODAL_HEADER_Y_PADDING_PX,
    DESKTOP_MODAL_OVERLAY_OPACITY, DESKTOP_MODAL_TITLE_TEXT_SIZE_PX,
    DESKTOP_TEXT_INPUT_GUARDED_SHORTCUTS, DESKTOP_TIMEGRID_MIN_DISPLAY_PX,
    DESKTOP_TIMEGRID_MIN_DISPLAY_SECONDS, DESKTOP_TIMEGRID_NOW_DOT_PX,
    DESKTOP_TIMEGRID_RESIZE_HANDLE_PX, EVENT_ALL_DAY_CHECK_RADIUS_PX, EVENT_ALL_DAY_CHECK_SIZE_PX,
    EVENT_ALL_DAY_CHECK_TEXT_SIZE_PX, EVENT_ALL_DAY_GAP_PX, EVENT_CANCEL_LABEL,
    EVENT_COLOR_OPTIONS, EVENT_COLOR_OPTION_X_PADDING_PX, EVENT_COLOR_OPTION_Y_PADDING_PX,
    EVENT_CREATE_ACTION_GAP_PX, EVENT_CREATE_BODY_GAP_PX, EVENT_CREATE_BODY_Y_PADDING_PX,
    EVENT_CREATE_DELETE_HOVER_BG_OPACITY, EVENT_CREATE_DELETE_X_PADDING_PX,
    EVENT_CREATE_DELETE_Y_PADDING_PX, EVENT_CREATE_FOOTER_BG_OPACITY, EVENT_CREATE_FOOTER_GAP_PX,
    EVENT_CREATE_FOOTER_Y_PADDING_PX, EVENT_CREATE_HEADER_Y_PADDING_PX,
    EVENT_CREATE_OVERLAY_OPACITY, EVENT_CREATE_SUBMIT_LABEL, EVENT_DATETIME_PLACEHOLDER,
    EVENT_DELETE_LABEL, EVENT_DIALOG_BODY_FONT_FAMILY, EVENT_DIALOG_LABEL_FONT_FAMILY,
    EVENT_DIALOG_TITLE_TEXT_SIZE_PX, EVENT_EDIT_LABEL, EVENT_FORM_LABEL_TEXT_SIZE_PX,
    EVENT_NOTES_PLACEHOLDER, EVENT_NOTES_ROWS, EVENT_SAVE_SUBMIT_LABEL, EVENT_TITLE_PLACEHOLDER,
    FORM_CONTROL_RADIUS_PX, FORM_DIALOG_SECTION_X_PADDING_PX, FORM_FIELD_GAP_PX,
    FORM_FIVE_ROW_TEXTAREA_HEIGHT_PX, FORM_GRID_GAP_PX, FORM_INPUT_HEIGHT_PX,
    FORM_INPUT_TEXT_SIZE_PX, FORM_SELECT_BODY_FONT_FAMILY, FORM_SELECT_BODY_TEXT_SIZE_PX,
    FORM_SELECT_HEIGHT_PX, FORM_SELECT_MENU_MAX_HEIGHT_PX, FORM_SELECT_MENU_Y_PADDING_PX,
    FORM_SELECT_OPTION_GAP_PX, FORM_SELECT_OPTION_X_PADDING_PX, FORM_SELECT_OPTION_Y_PADDING_PX,
    FORM_THREE_ROW_TEXTAREA_HEIGHT_PX, MODEL_CATALOG, PROJECT_DELETE_ACTION_GAP_PX,
    PROJECT_DELETE_BODY_GAP_PX, PROJECT_DELETE_BODY_PADDING_PX, PROJECT_DELETE_CANCEL_LABEL,
    PROJECT_DELETE_CONFIRM_LABEL, PROJECT_DELETE_LABEL, PROJECT_DELETE_PROMPT_TEXT_SIZE_PX,
    PROJECT_SIDEBAR_BODY_FONT_FAMILY, PROJECT_SIDEBAR_BORDER_OPACITY,
    PROJECT_SIDEBAR_CONTENT_X_PADDING_PX, PROJECT_SIDEBAR_CONTENT_Y_PADDING_PX,
    PROJECT_SIDEBAR_DELETE_ICON_SIZE_PX, PROJECT_SIDEBAR_FOOTER_BORDER_OPACITY,
    PROJECT_SIDEBAR_FOOTER_CONTAINER_BOTTOM_PADDING_PX,
    PROJECT_SIDEBAR_FOOTER_CONTAINER_X_PADDING_PX, PROJECT_SIDEBAR_FOOTER_GAP_PX,
    PROJECT_SIDEBAR_FOOTER_HEIGHT_PX, PROJECT_SIDEBAR_FOOTER_HOVER_BORDER_OPACITY,
    PROJECT_SIDEBAR_FOOTER_TEXT_SIZE_PX, PROJECT_SIDEBAR_FOOTER_X_PADDING_PX,
    PROJECT_SIDEBAR_FOOTER_Y_PADDING_PX, PROJECT_SIDEBAR_LABEL_FONT_FAMILY,
    PROJECT_SIDEBAR_ROW_ACTION_PADDING_PX, PROJECT_SIDEBAR_ROW_ACTION_RADIUS_PX,
    PROJECT_SIDEBAR_ROW_GAP_PX, PROJECT_SIDEBAR_ROW_HEIGHT_PX, PROJECT_SIDEBAR_ROW_RADIUS_PX,
    PROJECT_SIDEBAR_ROW_STACK_GAP_PX, PROJECT_SIDEBAR_ROW_TEXT_SIZE_PX,
    PROJECT_SIDEBAR_ROW_X_PADDING_PX, SETTINGS_BODY_GAP_PX, SETTINGS_BODY_X_PADDING_PX,
    SETTINGS_BODY_Y_PADDING_PX, SETTINGS_CLOSE_BUTTON_SIZE_PX, SETTINGS_CLOSE_LABEL,
    SETTINGS_CODE_FONT_FAMILY, SETTINGS_CODE_RADIUS_PX, SETTINGS_CONTROL_RADIUS_PX,
    SETTINGS_META_TEXT_SIZE_PX, SETTINGS_MODEL_LABEL_TEXT_SIZE_PX,
    SETTINGS_MODEL_ROW_MIN_HEIGHT_PX, SETTINGS_ROW_TEXT_GAP_PX, SETTINGS_SECTION_GAP_PX,
    TASKS_ALL_PROJECTS_LABEL, TASKS_HEADER_BODY_FONT_FAMILY, TASKS_HEADER_CONTROL_GAP_PX,
    TASKS_HEADER_CONTROL_RADIUS_PX, TASKS_HEADER_NEW_TASK_LEFT_MARGIN_PX, TASKS_NEW_PROJECT_LABEL,
    TASKS_NEW_TASK_LABEL, TASK_BOARD_BODY_FONT_FAMILY, TASK_BOARD_BODY_GAP_PX,
    TASK_BOARD_BODY_PADDING_PX, TASK_BOARD_COLUMN_ACTIVE_BG_OPACITY,
    TASK_BOARD_COLUMN_COMPLETED_BG_OPACITY, TASK_BOARD_COLUMN_COMPLETED_OPACITY,
    TASK_BOARD_COLUMN_MIN_WIDTH_PX, TASK_BOARD_COLUMN_RADIUS_PX, TASK_BOARD_COUNT_BG_OPACITY,
    TASK_BOARD_COUNT_RADIUS_PX, TASK_BOARD_COUNT_TEXT_SIZE_PX, TASK_BOARD_COUNT_X_PADDING_PX,
    TASK_BOARD_DRAG_OVER_RING_OPACITY, TASK_BOARD_DRAG_OVER_RING_PX, TASK_BOARD_EMPTY_Y_PADDING_PX,
    TASK_BOARD_GAP_PX, TASK_BOARD_HEADER_DOT_RADIUS_PX, TASK_BOARD_HEADER_DOT_SIZE_PX,
    TASK_BOARD_HEADER_GAP_PX, TASK_BOARD_HEADER_TEXT_SIZE_PX, TASK_BOARD_HEADER_X_PADDING_PX,
    TASK_BOARD_HEADER_Y_PADDING_PX, TASK_BOARD_PADDING_PX, TASK_CARD_BG_OPACITY,
    TASK_CARD_BORDER_OPACITY, TASK_CARD_DUE_TEXT_SIZE_PX, TASK_CARD_GAP_PX,
    TASK_CARD_HOVER_BORDER_OPACITY, TASK_CARD_PADDING_PX, TASK_CARD_PRIORITY_MARGIN_TOP_PX,
    TASK_CARD_RADIUS_PX, TASK_CARD_TITLE_TEXT_SIZE_PX, TASK_CARD_TOP_ROW_GAP_PX,
    TASK_CREATE_BODY_GAP_PX, TASK_CREATE_BODY_Y_PADDING_PX, TASK_CREATE_DESCRIPTION_PLACEHOLDER,
    TASK_CREATE_DESCRIPTION_ROWS, TASK_CREATE_DUE_PLACEHOLDER, TASK_CREATE_FOOTER_BG_OPACITY,
    TASK_CREATE_FOOTER_GAP_PX, TASK_CREATE_FOOTER_Y_PADDING_PX, TASK_CREATE_HEADER_Y_PADDING_PX,
    TASK_CREATE_OVERLAY_OPACITY, TASK_CREATE_TITLE_PLACEHOLDER, TASK_DETAIL_BODY_GAP_PX,
    TASK_DETAIL_BODY_Y_PADDING_PX, TASK_DETAIL_CLOSE_LABEL, TASK_DETAIL_DESCRIPTION_PLACEHOLDER,
    TASK_DETAIL_DESCRIPTION_ROWS, TASK_DETAIL_DUE_PLACEHOLDER, TASK_DETAIL_FOOTER_Y_PADDING_PX,
    TASK_DETAIL_HEADER_Y_PADDING_PX, TASK_DETAIL_PANEL_WIDTH_PX,
    TASK_DETAIL_STATUS_CHIP_ACTIVE_BORDER_OPACITY, TASK_DETAIL_STATUS_CHIP_GAP_PX,
    TASK_DETAIL_STATUS_CHIP_RADIUS_PX, TASK_DETAIL_STATUS_CHIP_TEXT_SIZE_PX,
    TASK_DETAIL_STATUS_CHIP_X_PADDING_PX, TASK_DETAIL_STATUS_CHIP_Y_PADDING_PX,
    TASK_DETAIL_TITLE_PLACEHOLDER, TASK_DETAIL_TITLE_TEXT_SIZE_PX, TASK_DIALOG_BODY_FONT_FAMILY,
    TASK_DIALOG_LABEL_FONT_FAMILY, TASK_DIALOG_TITLE_TEXT_SIZE_PX, TASK_DRAG_PREVIEW_BG_OPACITY,
    TASK_DRAG_PREVIEW_BORDER_OPACITY, TASK_DRAG_PREVIEW_RADIUS_PX, TASK_FORM_LABEL_TEXT_SIZE_PX,
    TASK_LIST_BODY_FONT_FAMILY, TASK_LIST_BODY_Y_PADDING_PX, TASK_LIST_DUE_COLUMN_WIDTH_PX,
    TASK_LIST_HEADER_BORDER_OPACITY, TASK_LIST_HEADER_GAP_PX, TASK_LIST_HEADER_HEIGHT_PX,
    TASK_LIST_HEADER_TEXT_SIZE_PX, TASK_LIST_HEADER_X_PADDING_PX,
    TASK_LIST_PRIORITY_COLUMN_WIDTH_PX, TASK_LIST_STATUS_SLOT_WIDTH_PX, TASK_PRIORITY_BAR_GAP_PX,
    TASK_PRIORITY_BAR_HEIGHTS_PX, TASK_PRIORITY_BAR_RADIUS_PX, TASK_PRIORITY_BAR_WIDTH_PX,
    TASK_PRIORITY_EMPTY_OPACITY, TASK_ROW_BODY_FONT_FAMILY, TASK_ROW_DUE_TEXT_SIZE_PX,
    TASK_ROW_GAP_PX, TASK_ROW_RADIUS_PX, TASK_ROW_STATUS_DOT_RADIUS_PX,
    TASK_ROW_STATUS_DOT_SIZE_PX, TASK_ROW_TITLE_TEXT_SIZE_PX, TASK_ROW_X_PADDING_PX,
    TASK_ROW_Y_PADDING_PX, TIMEGRID_DRAG_PREVIEW_BG_OPACITY, TIMEGRID_DRAG_PREVIEW_BORDER_OPACITY,
    TIMEGRID_DRAG_PREVIEW_RADIUS_PX, WEEKDAY_NAMES, WORKSPACE_SIDEBAR_BORDER_OPACITY,
    WORKSPACE_SIDEBAR_TAB_RADIUS_PX, WORKSPACE_SIDE_PANEL_MIN_WIDTH_PX,
    WORKSPACE_SIDE_PANEL_WIDTH_PX,
};
use super::{CloseOverlays, OpenTerminalView, TogglePreview, ToggleTerminal};
use crate::{app_state::DesktopState, assets, theme};
use bruhs_core::registry::TaskUpdate;
use bruhs_core::TaskKind;
use bruhs_models::EpochMs;
use bruhs_time::{Date, DateTime};
use bruhs_ui::zoom::px;
use gpui::{AppContext as _, Entity, Focusable};
use std::{cell::RefCell, fs, rc::Rc};

mod calendar_completion;
mod calendar_redesign;
mod calendar_zones;
mod dialog_focus;
mod inbox_acceptance;
mod inbox_records;
mod inbox_settings;
mod keys;
pub(super) mod launch;
mod meetings_sidebar;
mod parity_rows;
mod today_acceptance;

fn dt(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime {
    Date::new(year, month, day)
        .and_then(|date| date.and_hms(hour, minute, 0))
        .expect("test datetime should be valid")
}

fn event(id: &str, start_at: DateTime, end_at: DateTime) -> DesktopCalendarEvent {
    DesktopCalendarEvent {
        id: id.to_string(),
        title: id.to_string(),
        start_at,
        end_at,
        all_day: false,
        color: None,
        notes: None,
        ..Default::default()
    }
}

#[gpui::test]
fn desktop_settings_modal_focus_should_stay_trapped_like_web_dialog(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    set_model_for_visual_test(
        &workspace,
        cx,
        "claude-sonnet-4-6",
        TestAuthState::Unauthenticated,
    );
    cx.run_until_parked();
    assert_provider_logo_bounds(cx, "desktop-chat-provider-logo-claude");
    assert_rendered_bounds(cx, "desktop-auth-banner");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_settings(&OpenSettings, window, cx);
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, window, cx| {
        assert!(workspace.settings_visible());
        assert!(workspace
            .modal_start_focus_handle
            .contains_focused(window, cx));
    });
    cx.simulate_keystrokes("tab tab tab tab tab shift-tab shift-tab shift-tab");

    workspace.update_in(cx, |workspace, window, cx| {
        assert!(workspace.settings_visible());
        assert!(workspace
            .modal_start_focus_handle
            .contains_focused(window, cx));
    });
}

#[gpui::test]
fn desktop_codex_model_should_not_render_claude_auth_banner_like_web(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        workspace.update(cx, |workspace, cx| {
            workspace.current_model = "gpt-5.5".to_string();
            let chats = workspace
                .threads
                .iter()
                .map(|thread| thread.chat.clone())
                .collect::<Vec<_>>();
            for chat in chats {
                chat.update(cx, |chat, cx| {
                    chat.set_model("gpt-5.5", cx);
                });
            }
            cx.notify();
        });
        bruhs_ui::Root::new(workspace, window, cx)
    });

    assert_provider_logo_bounds(cx, "desktop-chat-provider-logo-codex");
    assert_no_rendered_bounds(cx, "desktop-auth-banner");
}

#[test]
fn persisted_thread_without_card_fields_should_still_load() {
    let legacy = r#"{"id":"t1","title":"Old","project_name":"p","project_path":"/p","updated_at":"now","model_id":"gpt-5.4","permission_mode":"default","messages":[]}"#;
    let thread: PersistedThread = serde_json::from_str(legacy).expect("legacy record loads");
    assert_eq!(thread.updated_at_ms, EpochMs::UNIX_EPOCH);
    assert!(!thread.pinned);
    assert!(!thread.settled);
    assert_eq!(thread.branch, None);
    assert_eq!(thread.worktree_path, None);
    assert_eq!(thread.effort, None);
    assert!(!thread.run_locked);
    let state: PersistedWorkspaceState = serde_json::from_str("{}").expect("empty state loads");
    assert_eq!(state.sidebar_settled_open, None);
    assert_eq!(state.run_choice, "");
    assert_eq!(state.claude_effort, None);
    assert_eq!(state.previous_worktree, None);
    assert_eq!(thread_link("abc"), "bruhs://thread/abc");
}

#[gpui::test]
fn desktop_settings_sections_switch_and_dropdowns_select(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });
    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_settings(&OpenSettings, window, cx);
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-settings-nav-notifications");
    assert_no_rendered_bounds(cx, "desktop-settings-nav-threads");
    click_debug_selector(cx, "desktop-settings-nav-projects");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-settings-row-project-start-folder");
    assert_no_rendered_bounds(cx, "desktop-settings-row-model");
    assert_no_rendered_bounds(cx, "desktop-settings-row-access-mode");

    // A pointer can only select a tab inside the independently scrolling sidebar.
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.settings_nav_scroll.set_offset(gpui::point(
            px(0.),
            -workspace.settings_nav_scroll.max_offset().y,
        ));
        cx.notify();
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-settings-nav-meetings");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-transcription-provider");
    cx.run_until_parked();
    click_debug_selector(
        cx,
        "desktop-transcription-provider-option-open_ai_compatible",
    );
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-settings-row-transcription-server-model");
    assert_no_rendered_bounds(cx, "desktop-settings-row-whisper-model");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .settings_transcription_model_input
            .update(cx, |input, cx| {
                input.replace_all("synthetic-model", window, cx);
            });
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        let prefs = &workspace.meetings_hub.read(cx).prefs;
        assert_eq!(
            prefs.transcription.provider,
            bruhs_models::TranscriptionProvider::OpenAiCompatible
        );
        assert_eq!(prefs.transcription.remote_model, "synthetic-model");
        let body =
            crate::views::meetings_hub::capture_start_body(prefs, "synthetic-recording", 1.0)
                .unwrap();
        assert_eq!(body.transcription, Some(prefs.transcription.clone()));
        let restored: crate::views::meetings_hub::MeetingPrefs =
            serde_json::from_str(&serde_json::to_string(prefs).unwrap()).unwrap();
        assert_eq!(restored, *prefs);
    });
    click_debug_selector(cx, "desktop-transcription-provider");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-transcription-provider-option-local_whisper");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-settings-row-whisper-model");
    assert_no_rendered_bounds(cx, "desktop-settings-row-transcription-server-model");
    assert_rendered_bounds(cx, "desktop-settings-row-live-whisper-model");
    workspace.update_in(cx, |workspace, _window, cx| {
        let prefs = &workspace.meetings_hub.read(cx).prefs;
        assert_eq!(prefs.transcription.remote_model, "synthetic-model");
    });

    workspace.update_in(cx, |workspace, _, cx| {
        workspace
            .settings_nav_scroll
            .set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-settings-nav-keyboard");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-settings-keybinding-row-0");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.settings_scroll.offset().y, px(0.0));
        assert_eq!(workspace.settings_section, super::SettingsSection::Keyboard);
    });
    workspace.update_in(cx, |w, _, cx| {
        w.settings_nav_scroll
            .set_offset(gpui::point(px(0.), px(-10_000.)));
        cx.notify();
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-settings-nav-about");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-settings-about-version");
    // The spy reads the post-jump layout on the following frame (the
    // app requests it; the test harness needs a nudge).
    workspace.update_in(cx, |_workspace, _window, cx| cx.notify());
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.settings_section, super::SettingsSection::About);
    });
}

#[test]
fn settings_section_ids_are_stable() {
    let ids: Vec<&str> = super::SettingsSection::ALL.iter().map(|s| s.id()).collect();
    assert_eq!(
        ids,
        [
            "notifications",
            "appearance",
            "keyboard",
            "voice",
            "updates",
            "browser",
            "devices",
            "scheduled-tasks",
            "projects",
            "source-control",
            "worktrees",
            "inbox",
            "connections",
            "access",
            "vault",
            "apps",
            "meetings",
            "maintenance",
            "backup",
            "diagnostics",
            "labs",
            "about",
            "archived"
        ]
    );
}

#[test]
fn palette_helpers_match_thread_links_queries_and_browser_command() {
    assert_eq!(super::thread_link_id("bruhs://thread/abc-1"), Some("abc-1"));
    assert_eq!(super::thread_link_id("  bruhs://thread/abc/ "), Some("abc"));
    assert_eq!(super::thread_link_id("bruhs://thread/"), None);
    assert_eq!(super::thread_link_id("open project"), None);
    assert!(super::text_matches_query(
        "Fix the Parser bug",
        "parser fix"
    ));
    assert!(!super::text_matches_query("Fix the parser", "lexer"));
    assert!(super::text_matches_query("anything", ""));
    assert_eq!(
        super::browser_open_command("http://localhost:3000").1,
        vec!["http://localhost:3000"]
    );
}

#[gpui::test]
fn desktop_palette_threads_mode_and_thread_links(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });
    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    let (parser_id, other_id) = workspace.update_in(cx, |workspace, window, cx| {
        workspace.new_thread_in_project(
            "proj".to_string(),
            "/tmp/bruhs-desktop-palette-test".to_string(),
            window,
            cx,
        );
        let parser_id = workspace.active_thread_id.clone().expect("thread");
        workspace
            .active_thread()
            .expect("thread")
            .chat
            .update(cx, |chat, _cx| {
                chat.thread_title = "Fix the parser".to_string()
            });
        workspace.new_thread_in_project(
            "proj".to_string(),
            "/tmp/bruhs-desktop-palette-test".to_string(),
            window,
            cx,
        );
        let other_id = workspace.active_thread_id.clone().expect("thread");
        workspace
            .active_thread()
            .expect("thread")
            .chat
            .update(cx, |chat, _cx| {
                chat.thread_title = "Calendar sync".to_string()
            });
        // Like the web, threads show up in the command bar once a query
        // is typed (⌘⇧F opens the transcript Search page instead).
        workspace.focus_command_bar(&FocusCommandBar, window, cx);
        (parser_id, other_id)
    });
    cx.run_until_parked();
    let parser_row = leaked_debug_selector(format!(
        "desktop-command-thread-{}",
        super::element_key(&parser_id)
    ));
    let other_row = leaked_debug_selector(format!(
        "desktop-command-thread-{}",
        super::element_key(&other_id)
    ));
    assert_no_rendered_bounds(cx, parser_row);
    assert_no_rendered_bounds(cx, other_row);

    cx.simulate_input("parser");
    cx.run_until_parked();
    assert_rendered_bounds(cx, parser_row);
    assert_no_rendered_bounds(cx, other_row);
    click_debug_selector(cx, parser_row);
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(
            workspace.active_thread_id.as_deref(),
            Some(parser_id.as_str())
        );
        assert!(!workspace.command_bar_visible());
    });

    // A pasted thread reference resolves to that one thread in any mode.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.focus_command_bar(&FocusCommandBar, window, cx);
        let link = thread_link(&other_id);
        workspace
            .command_input
            .update(cx, |input, cx| input.set_value(link, window, cx));
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, other_row);
    assert_no_rendered_bounds(cx, parser_row);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.execute_first_command(window, cx);
        assert_eq!(
            workspace.active_thread_id.as_deref(),
            Some(other_id.as_str())
        );
    });

    // ⌘⇧J: servers mode shows its chip and empty state under test.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_local_servers(&OpenLocalServers, window, cx);
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-mode");
    assert_rendered_bounds(cx, "desktop-command-empty");
}

#[gpui::test]
fn desktop_terminal_drawer_and_view_should_render_like_web(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });
    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.simulate_resize(gpui::size(px(1100.), px(850.)));
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-terminal-drawer");
    let composer_closed = rendered_bounds(cx, "desktop-composer");

    // ⌘J: the drawer under the chat, with the empty state (no shell is
    // spawned under test).
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.toggle_terminal(&ToggleTerminal, window, cx);
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-terminal-drawer");
    assert_rendered_bounds(cx, "desktop-terminal-empty");
    assert_rendered_bounds(cx, "desktop-terminal-empty-home");
    assert_rendered_bounds(cx, "desktop-terminal-close-drawer");
    let new = rendered_bounds(cx, "desktop-terminal-new");
    let dock = rendered_bounds(cx, "desktop-terminal-move-dock");
    let close = rendered_bounds(cx, "desktop-terminal-close-drawer");
    assert_eq!(new.center().y, dock.center().y);
    assert_eq!(dock.center().y, close.center().y);
    assert_eq!(dock.left() - new.right(), close.left() - dock.right());
    let drawer = rendered_bounds(cx, "desktop-terminal-drawer");
    assert_eq!(
        drawer.size.height,
        px(crate::views::terminal_panel::TERMINAL_DRAWER_HEIGHT_PX)
    );
    let composer_open = rendered_bounds(cx, "desktop-composer");
    let shift = composer_closed.center().y - composer_open.center().y;
    assert!((shift - drawer.size.height / 2.).abs() <= px(2.));
    assert!(composer_open.bottom() < drawer.top());

    click_debug_selector(cx, "desktop-terminal-move-dock");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-terminal-side");
    assert_no_rendered_bounds(cx, "desktop-terminal-drawer");
    click_debug_selector(cx, "desktop-terminal-move-dock");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-terminal-drawer");
    assert_no_rendered_bounds(cx, "desktop-terminal-side");

    // ⌘J again hides it.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.toggle_terminal(&ToggleTerminal, window, cx);
    });
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-terminal-drawer");
    assert_eq!(rendered_bounds(cx, "desktop-composer"), composer_closed);

    // The Terminal view hosts the same panel at full height.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_terminal_view(&OpenTerminalView, window, cx);
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-terminal-page");
    assert_rendered_bounds(cx, "desktop-terminal-page-header");
    // The shared page header is one bar, not a column whose text wrapped
    // a glyph per line and pushed the terminal off the page.
    assert!(
        rendered_bounds(cx, "desktop-terminal-page-header")
            .size
            .height
            < gpui::px(96.0)
    );
    assert_rendered_bounds(cx, "desktop-terminal-empty");
    assert_no_rendered_bounds(cx, "desktop-terminal-close-drawer");

    // A session renders its grid, cursor, tab and status.
    let panel = workspace.update(cx, |workspace, _| workspace.terminal_panel.clone());
    let info = bruhs_core::terminal::TerminalInfo {
        id: "sess-1".into(),
        cwd: Some("/tmp/proj".into()),
        title: "proj".into(),
        project_name: Some("proj".into()),
        cols: 80,
        rows: 24,
        created_at_ms: 1,
    };
    let view = panel.update(cx, |panel, cx| panel.push_detached(info, cx));
    view.update(cx, |view, cx| view.feed(b"hello \x1b[32mgreen\x1b[0m", cx));
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-terminal-empty");
    assert_rendered_bounds(cx, "desktop-terminal-view");
    assert_rendered_bounds(cx, "desktop-terminal-cursor");
    assert_rendered_bounds(cx, "desktop-terminal-status");
    let key = super::element_key("sess-1");
    let tab_selector = leaked_debug_selector(format!("desktop-terminal-tab-{key}"));
    assert_rendered_bounds(cx, tab_selector);
    panel.update(cx, |panel, _| assert_eq!(panel.active_id(), Some("sess-1")));
    view.update(cx, |view, cx| {
        let (rows, cursor) = view.snapshot(cx);
        assert_eq!(rows[0].text, "hello green");
        assert_eq!(cursor.map(|c| (c.row, c.col)), Some((0, 11)));
        assert!(view.selection_text().is_none());
        // The canvas prepaint measured the page and resized the grid
        // away from the 80×24 it was created with.
        assert_ne!(
            view.size(),
            crate::views::terminal_view::TermSize { cols: 80, rows: 24 },
            "grid should follow the rendered bounds"
        );
        assert!(view.size().cols > 2 && view.size().rows > 1);
    });

    // The folder button opens the project picker directly.
    assert_rendered_bounds(cx, "desktop-terminal-new-folder");
    click_debug_selector(cx, "desktop-terminal-new-folder");
    cx.run_until_parked();
    workspace.update(cx, |workspace, _| {
        assert!(workspace.project_picker_visible());
        assert!(workspace.project_picker_for_terminal());
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.close_overlays(&CloseOverlays, window, cx);
        assert!(!workspace.project_picker_for_terminal());
    });
    cx.run_until_parked();

    // Closing the tab from its × brings the empty state back.
    let close_selector = leaked_debug_selector(format!("desktop-terminal-tab-close-{key}"));
    click_debug_selector(cx, close_selector);
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, tab_selector);
    assert_rendered_bounds(cx, "desktop-terminal-empty");
}

#[gpui::test]
fn desktop_preview_surface_should_render_like_web(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });
    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-preview-panel");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.new_thread_in_project("panel-test".into(), "/tmp/panel-test".into(), window, cx);
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-chat-panel-toggle");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-panel-launcher");
    assert_no_rendered_bounds(cx, "desktop-panel-tab-tasks");
    cx.simulate_keystrokes("p");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-panel-tab-preview");
    assert_rendered_bounds(cx, "desktop-preview-panel");
    assert_rendered_bounds(cx, "desktop-preview-empty");
    assert_rendered_bounds(cx, "desktop-preview-servers");
    assert_rendered_bounds(cx, "desktop-preview-go");

    // A scanned server is one click from a page.
    let panel = workspace.update(cx, |workspace, _| workspace.preview_panel.clone());
    panel.update(cx, |panel, cx| {
        panel.set_servers_for_test(
            vec![bruhs_core::preview::LocalServer {
                port: 3000,
                command: "node".into(),
                pid: 1,
            }],
            cx,
        );
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-preview-server-3000");
    click_debug_selector(cx, "desktop-preview-server-3000");
    cx.run_until_parked();
    panel.update(cx, |panel, _| {
        assert_eq!(panel.url(), Some("http://localhost:3000"));
    });
    assert_no_rendered_bounds(cx, "desktop-preview-empty");
    assert_rendered_bounds(cx, "desktop-preview-page");

    // Clear returns to the list; the Diff tab replaces the surface.
    click_debug_selector(cx, "desktop-preview-clear");
    cx.run_until_parked();
    panel.update(cx, |panel, _| assert_eq!(panel.url(), None));
    assert_rendered_bounds(cx, "desktop-preview-empty");
    click_debug_selector(cx, "desktop-panel-add");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-panel-add-option-Diff");
    cx.run_until_parked();
    workspace.update(cx, |workspace, _| {
        assert!(workspace.diff_panel_visible && !workspace.preview_panel_visible);
    });
    assert_no_rendered_bounds(cx, "desktop-preview-panel");

    // Closing the active tool tab returns to the other open tab.
    click_debug_selector(cx, "desktop-panel-tab-diff-close");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-panel-tab-diff");
    assert_rendered_bounds(cx, "desktop-preview-panel");
    click_debug_selector(cx, "desktop-panel-tab-preview-close");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-panel-launcher");
    click_debug_selector(cx, "desktop-panel-close");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-right-panel");
    click_debug_selector(cx, "desktop-chat-panel-toggle");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-panel-launcher");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.toggle_preview(&TogglePreview, window, cx);
        assert!(workspace.preview_panel_visible);
        assert!(!workspace.panel_launcher_visible);
    });
}

#[test]
fn step_thread_index_wraps_both_ways() {
    let order = ["a", "b", "c"];
    assert_eq!(step_thread_index(&order, Some("a"), 1), Some(1));
    assert_eq!(step_thread_index(&order, Some("c"), 1), Some(0));
    assert_eq!(step_thread_index(&order, Some("a"), -1), Some(2));
    assert_eq!(step_thread_index(&order, None, 1), Some(0));
    assert_eq!(step_thread_index(&order, None, -1), Some(2));
    assert_eq!(step_thread_index(&order, Some("zz"), 1), Some(0));
    assert_eq!(step_thread_index(&[], Some("a"), 1), None);
    // Steps longer than the list wrap like `rem_euclid`.
    for delta in -7..=7_isize {
        let len = isize::try_from(order.len()).unwrap();
        assert_eq!(
            step_thread_index(&order, Some("b"), delta),
            usize::try_from((1 + delta).rem_euclid(len)).ok(),
            "delta {delta}"
        );
    }
}

/// Every key bound in `main.rs` shows up in the Settings keymap table.
#[test]
fn desktop_keymap_covers_every_bound_action() {
    fn glyphs(binding: &str) -> String {
        let mut out = String::new();
        let parts: Vec<&str> = binding.split('-').collect();
        let (mods, key) = parts.split_at(parts.len().saturating_sub(1));
        // "cmd-shift-[" splits as ["cmd", "shift", "["]; a lone "-" would not.
        for m in mods {
            out.push_str(match *m {
                "cmd" => "⌘",
                "shift" => "⇧",
                "alt" => "⌥",
                "ctrl" => "⌃",
                other => other,
            });
        }
        let key = key.first().copied().unwrap_or("");
        out.push_str(&match key {
            "escape" => "Esc".to_string(),
            k => k.to_ascii_uppercase(),
        });
        out
    }
    let listed: Vec<&str> = super::DESKTOP_KEYMAP
        .iter()
        .flat_map(|(_, keys)| keys.iter().copied())
        .collect();
    for binding in crate::DESKTOP_GLOBAL_SHORTCUTS {
        let glyph = glyphs(binding);
        let is_digit_jump = glyph.starts_with('⌘')
            && glyph.len() == "⌘1".len()
            && glyph.ends_with(|c: char| c.is_ascii_digit());
        let covered = listed.contains(&glyph.as_str())
            || (is_digit_jump && listed.contains(&"⌘1") && listed.contains(&"⌘9"));
        assert!(
            covered,
            "{binding} ({glyph}) is bound but missing from DESKTOP_KEYMAP"
        );
    }
}

#[test]
fn right_panel_toggle_surface_semantics() {
    // Opening Diff hides Tasks; toggling Diff again closes everything.
    assert_eq!(
        right_panel_after_toggle(true, false, false, RightPanelSurface::Diff),
        (false, true, false)
    );
    assert_eq!(
        right_panel_after_toggle(false, true, false, RightPanelSurface::Diff),
        (false, false, false)
    );
    assert_eq!(
        right_panel_after_toggle(false, true, false, RightPanelSurface::Tasks),
        (true, false, false)
    );
    assert_eq!(
        right_panel_after_toggle(true, false, false, RightPanelSurface::Tasks),
        (false, false, false)
    );
    // Preview behaves like the others: it replaces, then toggles off.
    assert_eq!(
        right_panel_after_toggle(false, true, false, RightPanelSurface::Preview),
        (false, false, true)
    );
    assert_eq!(
        right_panel_after_toggle(false, false, true, RightPanelSurface::Preview),
        (false, false, false)
    );
    // The file tab is not one of the three toggles.
    assert_eq!(
        right_panel_after_toggle(false, true, false, RightPanelSurface::File),
        (false, true, false)
    );
    assert_eq!(
        right_panel_after_toggle(true, true, true, RightPanelSurface::Files),
        (false, false, false)
    );
    assert_eq!(
        showing_surface(true, true, true, true, true),
        RightPanelSurface::File
    );
    assert_eq!(
        showing_surface(false, true, true, true, true),
        RightPanelSurface::Pull
    );
    assert_eq!(
        showing_surface(false, false, true, true, true),
        RightPanelSurface::Files
    );
    assert_eq!(
        showing_surface(false, false, false, false, false),
        RightPanelSurface::Tasks
    );
}

#[gpui::test]
fn desktop_diff_panel_renders_files_and_gaps(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    const RAW: &str = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,3 +1,4 @@\n fn main() {\n-    old();\n+    new();\n+    more();\n }\n@@ -12,2 +13,2 @@ fn x()\n a\n b\n";
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.new_thread_in_project(
            "proj".to_string(),
            "/tmp/bruhs-desktop-diff-test".to_string(),
            window,
            cx,
        );
        workspace.tasks_panel_visible = true;
        workspace.toggle_diff(&ToggleDiff, window, cx);
        assert!(workspace.diff_panel_visible);
        assert!(!workspace.tasks_panel_visible, "one surface at a time");
        assert_eq!(
            workspace.diff_panel.read(cx).project_path(),
            Some("/tmp/bruhs-desktop-diff-test")
        );
        let panel = workspace.diff_panel.clone();
        panel.update(cx, |panel, cx| panel.set_diff_text_for_test(RAW, cx));
        assert_eq!(panel.read(cx).file_count_for_test(), 1);
    });
    cx.run_until_parked();

    let file_key = crate::views::diff_panel::element_key_for_test("src/a.rs");
    assert_rendered_bounds(cx, "desktop-right-panel");
    assert_rendered_bounds(cx, "desktop-panel-tab-diff");
    assert_rendered_bounds(cx, "desktop-diff-panel");
    assert_rendered_bounds(cx, "desktop-diff-stats");
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-diff-file-{file_key}")),
    );
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-diff-open-{file_key}")),
    );
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-diff-gap-{file_key}-1")),
    );
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-diff-body-{file_key}")),
    );

    // Collapse the file: body and gaps go away, header stays.
    click_debug_selector(
        cx,
        leaked_debug_selector(format!("desktop-diff-file-{file_key}")),
    );
    cx.run_until_parked();
    assert_no_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-diff-body-{file_key}")),
    );
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-diff-file-{file_key}")),
    );

    // Per-turn scope: pick a turn from the scope dropdown.
    workspace.update_in(cx, |workspace, _window, cx| {
        let panel = workspace.diff_panel.clone();
        panel.update(cx, |panel, cx| {
            panel.set_turns(
                vec![crate::views::diff_panel::DesktopTurnFiles {
                    label: "Turn: Fix the parser".to_string(),
                    prompt: "Fix the parser".to_string(),
                    files: crate::views::diff_panel::parse_unified(
                        "diff --git a/turn.rs b/turn.rs\n--- a/turn.rs\n+++ b/turn.rs\n@@ -1,1 +1,1 @@\n-old\n+new\n",
                    ),
                }],
                cx,
            );
        });
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-diff-scope");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-diff-scope-list");
    click_debug_selector(cx, "desktop-diff-scope-option-turn-0");
    cx.run_until_parked();
    let turn_key = crate::views::diff_panel::element_key_for_test("turn.rs");
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-diff-file-{turn_key}")),
    );
    assert_no_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-diff-file-{file_key}")),
    );
    workspace.update_in(cx, |workspace, _window, cx| {
        assert_eq!(
            workspace.diff_panel.read(cx).scope_for_test(),
            crate::views::diff_panel::DiffScope::Turn(0)
        );
    });
    click_debug_selector(cx, "desktop-diff-scope");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-diff-scope-option-working-tree");
    cx.run_until_parked();
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-diff-file-{file_key}")),
    );

    // Tabs switch surfaces; × closes the panel; ⌘⌥B brings the last one back.
    click_debug_selector(cx, "desktop-panel-add");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-panel-add-option-Tasks");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.tasks_panel_visible);
        assert!(!workspace.diff_panel_visible);
    });
    assert_rendered_bounds(cx, "desktop-background-tasks-panel");
    click_debug_selector(cx, "desktop-panel-close");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| {
        assert!(!workspace.right_panel_open());
        workspace.toggle_panel(&TogglePanel, window, cx);
        assert!(workspace.tasks_panel_visible, "reopens the last surface");
        workspace.close_panel(&ClosePanel, window, cx);
        assert!(!workspace.right_panel_open());
    });
    assert_no_rendered_bounds(cx, "desktop-right-panel");
}

#[gpui::test]
fn desktop_code_thread_cards_and_settled_fold_should_match_web_sidebar(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    let (fresh_id, settled_id) = workspace.update_in(cx, |workspace, window, cx| {
        workspace.new_thread_in_project(
            "proj".to_string(),
            "/tmp/bruhs-desktop-card-test".to_string(),
            window,
            cx,
        );
        workspace.new_thread_in_project(
            "proj".to_string(),
            "/tmp/bruhs-desktop-card-test".to_string(),
            window,
            cx,
        );
        let ids: Vec<String> = workspace
            .threads
            .iter()
            .filter(|thread| thread.project_name == "proj")
            .map(|thread| thread.id.clone())
            .collect();
        let (settled_id, fresh_id) = (ids[0].clone(), ids[1].clone());
        workspace.idle_settle_days = 1;
        for thread in workspace.threads.iter_mut() {
            if thread.id == settled_id {
                thread.branch = Some("main".to_string());
                // The idle rule puts this thread in Settled without a manual flag.
                thread.updated_at_ms = bruhs_models::EpochMs::UNIX_EPOCH;
            } else if thread.id == fresh_id {
                thread.branch = Some("feature/cards".to_string());
            }
        }
        workspace.sidebar_settled_open = false;
        cx.notify();
        (fresh_id, settled_id)
    });
    cx.run_until_parked();

    let fresh_key = super::element_key(&fresh_id);
    let settled_key = super::element_key(&settled_id);
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-thread-card-project-{fresh_key}")),
    );
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-thread-card-title-{fresh_key}")),
    );
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-thread-card-branch-{fresh_key}")),
    );
    // The settled thread hides behind the fold until it is opened.
    assert_rendered_bounds(cx, "desktop-sidebar-settled-fold");
    assert_no_rendered_bounds(cx, thread_row_debug_selector(&settled_id));
    click_debug_selector(cx, "desktop-sidebar-settled-fold");
    cx.run_until_parked();
    assert_rendered_bounds(cx, thread_row_debug_selector(&settled_id));
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-thread-card-branch-{settled_key}")),
    );
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.sidebar_settled_open);
    });

    // Pinning clears the settled flag: the card leaves the fold and shows its pin.
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.select_thread_by_id(&settled_id, cx);
        workspace.toggle_pin_active(cx);
        workspace.sidebar_settled_open = false;
        let thread = workspace
            .threads
            .iter()
            .find(|thread| thread.id == settled_id)
            .expect("thread exists");
        assert!(thread.pinned);
        assert!(!thread.settled);
        cx.notify();
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, thread_row_debug_selector(&settled_id));
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-thread-pin-{settled_key}")),
    );
    assert_no_rendered_bounds(cx, "desktop-sidebar-settled-fold");

    // Unpin returns the thread to the active shelf.
    workspace.update_in(cx, |workspace, _window, cx| {
        assert_eq!(workspace.toggle_pinned_by_id(&settled_id, cx), Some(false));
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, thread_row_debug_selector(&settled_id));
    assert_no_rendered_bounds(cx, "desktop-sidebar-settled-fold");
}

#[gpui::test]
fn desktop_project_picker_select_current_should_attach_to_current_thread(
    cx: &mut gpui::TestAppContext,
) {
    let Some(home) = home_dir_path().and_then(|path| fs::canonicalize(path).ok()) else {
        return;
    };
    let Ok(cwd) = std::env::current_dir().and_then(fs::canonicalize) else {
        return;
    };
    if !cwd.starts_with(&home) {
        return;
    }

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let project_dir = cwd.join("target").join(format!(
        "desktop-project-picker-current-test-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&project_dir).expect("test project directory should be creatable");
    let project_path = fs::canonicalize(&project_dir)
        .expect("test project directory should be canonicalizable")
        .to_string_lossy()
        .to_string();
    let project_name = project_dir
        .file_name()
        .expect("test project directory should have a name")
        .to_string_lossy()
        .to_string();

    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    let mut initial_thread_count = 0;
    let mut initial_thread_id = None;
    let project_path_for_open = project_path.clone();
    workspace.update_in(cx, |workspace, window, cx| {
        initial_thread_count = workspace.threads.len();
        initial_thread_id = workspace.active_thread_id.clone();
        workspace.open_project_picker(&OpenProjectPicker, window, cx);
        workspace.browse_project_folder(&project_path_for_open, window, cx);
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, window, cx| {
        assert!(workspace.project_picker_visible());
        assert_eq!(workspace.project_picker_current_path, project_path);
        assert_eq!(workspace.project_picker_current_name, project_name);
        assert!(workspace
            .modal_start_focus_handle
            .contains_focused(window, cx));
    });
    assert_rendered_bounds(cx, "desktop-project-picker-dialog");
    assert_rendered_bounds(cx, "desktop-project-select-current");
    assert_rendered_bounds(cx, "desktop-project-picker-native");

    click_debug_selector(cx, "desktop-project-select-current");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(!workspace.project_picker_visible());
        assert_eq!(workspace.threads.len(), initial_thread_count);
        assert_eq!(workspace.active_thread_id, initial_thread_id);

        let active_project = workspace
            .active_project
            .as_ref()
            .expect("selecting current folder should set an active project");
        assert_eq!(active_project.path, project_path);
        assert_eq!(active_project.name, project_name);
        assert_eq!(
            workspace
                .recent_projects
                .first()
                .expect("selected project should be pushed to recents")
                .path,
            project_path
        );

        let active_thread = workspace
            .active_thread()
            .expect("selecting a project should keep the active thread");
        assert_eq!(active_thread.project_name, project_name);
        assert_eq!(active_thread.project_path, project_path);
        let active_chat = active_thread.chat.read(cx);
        assert_eq!(active_chat.project_path, project_path);
        assert!(active_chat.project_scoped);
    });

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_project_picker(&OpenProjectPicker, window, cx);
        workspace.browse_project_folder(&project_path, window, cx);
    });
    cx.run_until_parked();
    cx.simulate_input("new-folder");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        let created = project_dir.join("new-folder");
        assert!(created.is_dir());
        assert!(!workspace.project_picker_visible());
        assert_eq!(workspace.active_thread_id, initial_thread_id);
        assert_eq!(
            workspace.active_project.as_ref().unwrap().path,
            created.to_string_lossy()
        );
    });

    let _ = fs::remove_dir_all(&project_dir);
}

#[gpui::test]
fn desktop_project_picker_directory_clicks_should_match_web_browse_and_select_flow(
    cx: &mut gpui::TestAppContext,
) {
    let Some(home) = home_dir_path().and_then(|path| fs::canonicalize(path).ok()) else {
        return;
    };
    let Ok(cwd) = std::env::current_dir().and_then(fs::canonicalize) else {
        return;
    };
    if !cwd.starts_with(&home) {
        return;
    }

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root_dir = cwd.join("target").join(format!(
        "desktop-project-picker-dir-test-{}-{unique}",
        std::process::id()
    ));
    let child_dir = root_dir.join("alpha-project");
    fs::create_dir_all(&child_dir).expect("test directory tree should be creatable");
    let root_path = fs::canonicalize(&root_dir)
        .expect("test root directory should be canonicalizable")
        .to_string_lossy()
        .to_string();
    let child_path = fs::canonicalize(&child_dir)
        .expect("test child directory should be canonicalizable")
        .to_string_lossy()
        .to_string();

    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    let mut initial_thread_count = 0;
    let mut initial_thread_id = None;
    let root_path_for_open = root_path.clone();
    workspace.update_in(cx, |workspace, window, cx| {
        initial_thread_count = workspace.threads.len();
        initial_thread_id = workspace.active_thread_id.clone();
        workspace.open_project_picker(&OpenProjectPicker, window, cx);
        workspace.browse_project_folder(&root_path_for_open, window, cx);
    });
    cx.run_until_parked();

    let child_selector = project_dir_debug_selector(&child_path);
    assert_rendered_bounds(cx, child_selector);
    click_debug_selector(cx, child_selector);
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.project_picker_visible());
        assert_eq!(workspace.project_picker_current_path, child_path);
        assert!(workspace.active_project.is_none());
        assert_eq!(workspace.threads.len(), initial_thread_count);
    });
    assert_rendered_bounds(cx, "desktop-project-parent");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.browse_project_folder(&root_path, window, cx);
    });
    cx.run_until_parked();

    assert_rendered_bounds(cx, child_selector);
    cx.simulate_input("alp");
    cx.run_until_parked();
    assert_rendered_bounds(cx, child_selector);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| {
        assert!(
            workspace
                .project_picker_path_input
                .focus_handle(cx)
                .is_focused(window),
            "Tab completes the path and leaves the caret in it"
        );
    });
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(workspace.project_picker_current_path, child_path);
        assert!(workspace
            .project_picker_path_input
            .read(cx)
            .value()
            .trim_end_matches(['/', '\\'])
            .ends_with("alpha-project"));
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(!workspace.project_picker_visible());
        assert_eq!(workspace.threads.len(), initial_thread_count);
        assert_eq!(workspace.active_thread_id, initial_thread_id);
        let active_project = workspace
            .active_project
            .as_ref()
            .expect("Enter should select the completed path");
        assert_eq!(active_project.path, child_path);
        assert_eq!(active_project.name, "alpha-project");
        let active_thread = workspace
            .active_thread()
            .expect("selecting a directory should keep the active thread");
        assert_eq!(active_thread.project_name, "alpha-project");
        assert_eq!(active_thread.project_path, child_path);
        assert_eq!(active_thread.chat.read(cx).project_path, child_path);
    });

    let _ = fs::remove_dir_all(&root_dir);
}

#[gpui::test]
fn desktop_task_create_dialog_submit_should_match_web_work_item_fields(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.simulate_resize(gpui::size(gpui::px(1_000.0), gpui::px(1_000.0)));

    let mut initial_item_count = 0;
    workspace.update_in(cx, |workspace, window, cx| {
        initial_item_count = workspace.work_items.len();
        workspace.projects.push(DesktopProject {
            id: "project-1".to_string(),
            name: "Alpha".to_string(),
        });
        workspace.selected_project_id = Some("project-1".to_string());
        workspace.open_task_create(window, cx);
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, window, cx| {
        assert!(workspace.task_create_visible());
        assert_eq!(
            workspace.task_create_project_id.as_deref(),
            Some("project-1")
        );
        assert_eq!(workspace.task_create_status, DesktopWorkItemStatus::Backlog);
        assert_eq!(workspace.task_create_priority, DesktopPriority::None);
        assert!(workspace
            .modal_start_focus_handle
            .contains_focused(window, cx));
    });
    assert_rendered_bounds(cx, "desktop-task-create-dialog");
    assert_rendered_bounds(cx, "desktop-task-create-select-project");
    assert_rendered_bounds(cx, "desktop-task-create-select-status");
    assert_rendered_bounds(cx, "desktop-task-create-select-priority");

    click_debug_selector(cx, "desktop-task-create-submit");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-task-create-title-error");
    workspace.update_in(cx, |workspace, window, cx| {
        assert!(workspace.task_create_visible());
        assert_eq!(workspace.work_items.len(), initial_item_count);
        assert_eq!(
            workspace.task_create_error.as_deref(),
            Some("Title is required.")
        );
        assert!(workspace
            .task_create_title_input
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx));
    });

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.task_create_title_input.update(cx, |input, cx| {
            input.set_value("Ship task parity", window, cx);
        });
        workspace
            .task_create_description_input
            .update(cx, |input, cx| {
                input.set_value("Created through the desktop task dialog", window, cx);
            });
        workspace.task_create_due_input.update(cx, |input, cx| {
            input.set_value("2026-05-06", window, cx);
        });
        cx.notify();
    });
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-task-create-select-status");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(
            workspace.task_create_menu_open(),
            Some(TaskCreateMenu::Status)
        );
    });
    assert_rendered_bounds(cx, "desktop-task-create-status-option-in_progress");
    click_debug_selector(cx, "desktop-task-create-status-option-in_progress");
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-task-create-select-priority");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-task-create-priority-option-high");
    click_debug_selector(cx, "desktop-task-create-priority-option-high");
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-task-create-submit");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(!workspace.task_create_visible());
        assert_eq!(workspace.work_items.len(), initial_item_count + 1);
        let item = workspace
            .work_items
            .last()
            .expect("submitting should append a work item");
        assert_eq!(item.title, "Ship task parity");
        assert_eq!(
            item.description.as_deref(),
            Some("Created through the desktop task dialog")
        );
        assert_eq!(item.due_date.as_deref(), Some("2026-05-06"));
        assert_eq!(item.project_id.as_deref(), Some("project-1"));
        assert_eq!(item.status, DesktopWorkItemStatus::InProgress);
        assert_eq!(item.priority, DesktopPriority::High);
        assert!(workspace.selected_work_item_id.is_none());
    });
}

#[gpui::test]
fn desktop_tasks_header_controls_should_match_web_flow(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Tasks;
        workspace.sidebar_visible = true;
        workspace.projects = vec![
            DesktopProject {
                id: "project-1".to_string(),
                name: "Alpha".to_string(),
            },
            DesktopProject {
                id: "project-2".to_string(),
                name: "Beta".to_string(),
            },
        ];
        workspace.work_items = vec![
            DesktopWorkItem {
                source: None,
                id: "task-alpha".to_string(),
                project_id: Some("project-1".to_string()),
                title: "Alpha task".to_string(),
                description: None,
                status: DesktopWorkItemStatus::Todo,
                priority: DesktopPriority::Medium,
                due_date: None,
                planning: WorkItemPlanning::default(),
                updated_at: EpochMs::UNIX_EPOCH,
            },
            DesktopWorkItem {
                source: None,
                id: "task-beta".to_string(),
                project_id: Some("project-2".to_string()),
                title: "Beta task".to_string(),
                description: None,
                status: DesktopWorkItemStatus::Todo,
                priority: DesktopPriority::Medium,
                due_date: None,
                planning: WorkItemPlanning::default(),
                updated_at: EpochMs::UNIX_EPOCH,
            },
        ];
        workspace.selected_project_id = Some("project-1".to_string());
        workspace.selected_work_item_id = None;
        workspace.task_view_mode = DesktopTaskViewMode::List;
        workspace.dismiss_overlay(|overlay| matches!(overlay, Overlay::TaskCreate { .. }));
        cx.notify();
    });
    cx.run_until_parked();

    let alpha_row = task_row_debug_selector("task-alpha");
    let beta_row = task_row_debug_selector("task-beta");
    let alpha_card = task_card_debug_selector("task-alpha");
    let beta_card = task_card_debug_selector("task-beta");

    assert_rendered_bounds(cx, "desktop-task-view-list");
    assert_rendered_bounds(cx, "desktop-task-view-board");
    assert_rendered_bounds(cx, "desktop-task-open-create");
    assert_rendered_bounds(cx, alpha_row);
    assert_no_rendered_bounds(cx, beta_row);
    assert_no_rendered_bounds(cx, "desktop-task-board");

    click_debug_selector(cx, "desktop-task-view-board");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.task_view_mode, DesktopTaskViewMode::Board);
    });
    assert_rendered_bounds(cx, "desktop-task-board");
    assert_rendered_bounds(cx, alpha_card);
    assert_no_rendered_bounds(cx, beta_card);

    click_debug_selector(cx, "desktop-task-view-list");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.task_view_mode, DesktopTaskViewMode::List);
    });
    assert_rendered_bounds(cx, alpha_row);
    assert_no_rendered_bounds(cx, beta_row);

    click_debug_selector(cx, "desktop-task-open-create");
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-task-create-dialog");
    workspace.update_in(cx, |workspace, window, cx| {
        assert_eq!(workspace.active_view, AppView::Tasks);
        assert!(workspace.task_create_visible());
        assert_eq!(
            workspace.task_create_project_id.as_deref(),
            Some("project-1")
        );
        assert!(workspace.selected_work_item_id.is_none());
        assert!(workspace
            .modal_start_focus_handle
            .contains_focused(window, cx));
    });
}

#[gpui::test]
fn desktop_event_create_dialog_submit_should_match_web_calendar_event_fields(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.simulate_resize(gpui::size(gpui::px(1_000.0), gpui::px(1_000.0)));

    let mut initial_event_count = 0;
    workspace.update_in(cx, |workspace, window, cx| {
        initial_event_count = workspace.calendar_events.len();
        workspace.open_event_create(Some(dt(2026, 5, 6, 9, 15)), window, cx);
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, window, cx| {
        assert!(workspace.event_create_visible());
        assert_eq!(workspace.selected_calendar_event_id, None);
        assert_eq!(workspace.event_create_color, "persimmon");
        assert!(!workspace.event_create_all_day);
        assert_eq!(
            workspace.event_create_start_input.read(cx).value().as_ref(),
            "2026-05-06T09:15"
        );
        assert_eq!(
            workspace.event_create_end_input.read(cx).value().as_ref(),
            "2026-05-06T10:15"
        );
        assert!(workspace
            .modal_start_focus_handle
            .contains_focused(window, cx));
    });
    assert_rendered_bounds(cx, "desktop-event-create-dialog");
    assert_rendered_bounds(cx, "desktop-event-create-all-day");
    assert_rendered_bounds(cx, "desktop-event-color-select");

    click_debug_selector(cx, "desktop-event-create-submit");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-event-create-title-error");
    workspace.update_in(cx, |workspace, window, cx| {
        assert!(workspace.event_create_visible());
        assert_eq!(workspace.calendar_events.len(), initial_event_count);
        assert_eq!(
            workspace.event_create_error.as_deref(),
            Some("Title is required.")
        );
        assert!(workspace
            .event_create_title_input
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx));
    });

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.event_create_title_input.update(cx, |input, cx| {
            input.set_value("Calendar parity check", window, cx);
        });
        workspace.event_create_notes_input.update(cx, |input, cx| {
            input.set_value("Created through the desktop event dialog", window, cx);
        });
        cx.notify();
    });
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-event-create-all-day");
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-event-color-select");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-event-color-option-pandan");
    click_debug_selector(cx, "desktop-event-color-option-pandan");
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-event-create-submit");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(!workspace.event_create_visible());
        assert_eq!(workspace.calendar_events.len(), initial_event_count + 1);
        let event = workspace
            .calendar_events
            .last()
            .expect("submitting should append a calendar event");
        assert_eq!(event.title, "Calendar parity check");
        assert_eq!(event.start_at, dt(2026, 5, 6, 0, 0));
        assert_eq!(event.end_at, dt(2026, 5, 7, 0, 0));
        assert!(event.all_day);
        assert_eq!(event.color.as_deref(), Some("pandan"));
        assert_eq!(
            event.notes.as_deref(),
            Some("Created through the desktop event dialog")
        );
        assert_eq!(workspace.selected_calendar_event_id, None);
    });
}

#[gpui::test]
fn desktop_event_edit_dialog_save_and_delete_should_match_web_flow(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.active_view = AppView::Calendar;
        workspace.calendar_anchor = Date::new(2026, 5, 6).expect("test date should be valid");
        workspace.calendar_events.clear();
        workspace.calendar_events.push(DesktopCalendarEvent {
            id: "event-1".to_string(),
            title: "Original title".to_string(),
            start_at: dt(2026, 5, 6, 9, 0),
            end_at: dt(2026, 5, 6, 10, 0),
            all_day: false,
            color: Some("persimmon".to_string()),
            notes: Some("Original notes".to_string()),
            ..Default::default()
        });
        workspace.open_event_edit("event-1".to_string(), window, cx);
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, window, cx| {
        assert!(workspace.event_create_visible());
        assert_eq!(
            workspace.selected_calendar_event_id.as_deref(),
            Some("event-1")
        );
        assert_eq!(
            workspace.event_create_title_input.read(cx).value().as_ref(),
            "Original title"
        );
        assert_eq!(workspace.event_create_color, "persimmon");
        assert!(workspace
            .modal_start_focus_handle
            .contains_focused(window, cx));
    });
    assert_rendered_bounds(cx, "desktop-event-create-dialog");
    assert_rendered_bounds(cx, "desktop-event-create-delete");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.event_create_title_input.update(cx, |input, cx| {
            input.set_value("Updated event", window, cx);
        });
        workspace.event_create_notes_input.update(cx, |input, cx| {
            input.set_value("Updated notes", window, cx);
        });
        workspace.event_create_start_input.update(cx, |input, cx| {
            input.set_value("2026-05-06T11:00", window, cx);
        });
        workspace.event_create_end_input.update(cx, |input, cx| {
            input.set_value("2026-05-06T12:30", window, cx);
        });
        cx.notify();
    });
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-event-color-select");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-event-color-option-blueberry");
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-event-create-submit");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, window, cx| {
        assert!(!workspace.event_create_visible());
        assert_eq!(workspace.selected_calendar_event_id, None);
        assert_eq!(workspace.calendar_events.len(), 1);
        let event = workspace
            .calendar_events
            .first()
            .expect("event should be updated in place");
        assert_eq!(event.id, "event-1");
        assert_eq!(event.title, "Updated event");
        assert_eq!(event.start_at, dt(2026, 5, 6, 11, 0));
        assert_eq!(event.end_at, dt(2026, 5, 6, 12, 30));
        assert_eq!(event.color.as_deref(), Some("blueberry"));
        assert_eq!(event.notes.as_deref(), Some("Updated notes"));

        workspace.open_event_edit("event-1".to_string(), window, cx);
    });
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-event-create-delete");
    click_debug_selector(cx, "desktop-event-create-delete");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(!workspace.event_create_visible());
        assert_eq!(workspace.selected_calendar_event_id, None);
        assert!(workspace.calendar_events.is_empty());
    });
}

#[gpui::test]
fn desktop_calendar_navigation_and_create_entrypoints_should_match_web_flow(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Calendar;
        workspace.calendar_mode = DesktopCalendarMode::Month;
        workspace.calendar_anchor = Date::new(2026, 5, 6).expect("test date should be valid");
        workspace.calendar_events.clear();
        workspace.selected_calendar_event_id = None;
        workspace.dismiss_overlay(|overlay| matches!(overlay, Overlay::EventCreate { .. }));
        cx.notify();
    });
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-calendar-page");
    assert_rendered_bounds(cx, "desktop-calendar-title");
    assert_rendered_bounds(cx, "desktop-calendar-month");
    assert_rendered_bounds(cx, "desktop-calendar-mode-month");
    assert_rendered_bounds(cx, "desktop-calendar-prev");
    assert_rendered_bounds(cx, "desktop-calendar-today");
    assert_rendered_bounds(cx, "desktop-calendar-next");
    assert_rendered_bounds(cx, "desktop-calendar-new-event");

    click_debug_selector(cx, "desktop-calendar-next");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(
            workspace.calendar_anchor,
            Date::new(2026, 6, 6).expect("test date should be valid")
        );
        assert_eq!(workspace.calendar_title(), "June 2026");
    });

    click_debug_selector(cx, "desktop-calendar-prev");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(
            workspace.calendar_anchor,
            Date::new(2026, 5, 6).expect("test date should be valid")
        );
        assert_eq!(workspace.calendar_title(), "May 2026");
    });

    click_debug_selector(cx, "desktop-calendar-mode-week");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-calendar-timegrid-7");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.calendar_mode, DesktopCalendarMode::Week);
        assert_eq!(workspace.calendar_title(), "May 3 to 9, 2026");
    });

    click_debug_selector(cx, "desktop-calendar-next");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(
            workspace.calendar_anchor,
            Date::new(2026, 5, 13).expect("test date should be valid")
        );
        assert_eq!(workspace.calendar_title(), "May 10 to 16, 2026");
    });

    click_debug_selector(cx, "desktop-calendar-mode-day");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-calendar-timegrid-1");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.calendar_mode, DesktopCalendarMode::Day);
        assert_eq!(workspace.calendar_title(), "May 13, 2026");
    });

    click_debug_selector(cx, "desktop-calendar-prev");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(
            workspace.calendar_anchor,
            Date::new(2026, 5, 12).expect("test date should be valid")
        );
        assert_eq!(workspace.calendar_title(), "May 12, 2026");
    });

    click_debug_selector(cx, "desktop-calendar-today");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.calendar_anchor, super::today_date());
    });

    click_debug_selector(cx, "desktop-calendar-new-event");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(workspace.event_create_visible());
        assert_eq!(workspace.selected_calendar_event_id, None);
        assert!(workspace
            .event_create_start_input
            .read(cx)
            .value()
            .contains('T'));
    });
    assert_rendered_bounds(cx, "desktop-event-create-dialog");
    click_debug_selector(cx, "desktop-event-create-cancel");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.calendar_mode = DesktopCalendarMode::Month;
        workspace.calendar_anchor = Date::new(2026, 5, 6).expect("test date should be valid");
        workspace.dismiss_overlay(|overlay| matches!(overlay, Overlay::EventCreate { .. }));
        cx.notify();
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-calendar-day-2026-05-06");
    click_debug_selector(cx, "desktop-calendar-day-2026-05-06");
    cx.run_until_parked();
    more_options_from_calendar_composer(cx);
    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(workspace.event_create_visible());
        assert_eq!(
            workspace.event_create_start_input.read(cx).value().as_ref(),
            "2026-05-06T09:00"
        );
        assert_eq!(
            workspace.event_create_end_input.read(cx).value().as_ref(),
            "2026-05-06T10:00"
        );
    });
    click_debug_selector(cx, "desktop-event-create-cancel");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.calendar_mode = DesktopCalendarMode::Day;
        workspace.calendar_anchor = Date::new(2026, 5, 12).expect("test date should be valid");
        workspace.dismiss_overlay(|overlay| matches!(overlay, Overlay::EventCreate { .. }));
        cx.notify();
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-calendar-timegrid-hour-2026-05-12-9");
    click_debug_selector(cx, "desktop-calendar-timegrid-hour-2026-05-12-9");
    cx.run_until_parked();
    more_options_from_calendar_composer(cx);
    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(workspace.event_create_visible());
        assert_eq!(
            workspace.event_create_start_input.read(cx).value().as_ref(),
            "2026-05-12T09:00"
        );
        assert_eq!(
            workspace.event_create_end_input.read(cx).value().as_ref(),
            "2026-05-12T10:00"
        );
    });
}

#[gpui::test]
fn desktop_calendar_month_pills_should_match_web_click_flow(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.simulate_resize(gpui::size(gpui::px(1120.0), gpui::px(760.0)));

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Calendar;
        workspace.calendar_mode = DesktopCalendarMode::Month;
        workspace.calendar_anchor = Date::new(2026, 5, 6).expect("test date should be valid");
        workspace.dismiss_overlay(|overlay| matches!(overlay, Overlay::EventCreate { .. }));
        workspace.selected_calendar_event_id = None;
        workspace.selected_work_item_id = None;
        workspace.calendar_events = vec![DesktopCalendarEvent {
            id: "event-1".to_string(),
            title: "Design review".to_string(),
            start_at: dt(2026, 5, 6, 11, 0),
            end_at: dt(2026, 5, 6, 12, 0),
            all_day: false,
            color: Some("blueberry".to_string()),
            notes: None,
            ..Default::default()
        }];
        workspace.work_items = vec![DesktopWorkItem {
            source: None,
            id: "task-1".to_string(),
            project_id: None,
            title: "Ship calendar task marker".to_string(),
            description: None,
            status: DesktopWorkItemStatus::Todo,
            priority: DesktopPriority::Medium,
            due_date: Some("2026-05-06".to_string()),
            planning: WorkItemPlanning::default(),
            updated_at: EpochMs::UNIX_EPOCH,
        }];
        cx.notify();
    });
    cx.run_until_parked();

    let event_pill = calendar_event_pill_debug_selector("event-1");
    let task_pill = calendar_task_pill_debug_selector("task-1");
    assert_rendered_bounds(cx, "desktop-calendar-day-2026-05-06");
    assert_rendered_bounds(cx, event_pill);
    assert_rendered_bounds(cx, task_pill);

    click_debug_selector(cx, event_pill);
    cx.run_until_parked();
    edit_from_calendar_card(cx);
    workspace.update_in(cx, |workspace, _window, cx| {
        assert_eq!(workspace.active_view, AppView::Calendar);
        assert!(workspace.event_create_visible());
        assert_eq!(
            workspace.selected_calendar_event_id.as_deref(),
            Some("event-1")
        );
        assert_eq!(workspace.selected_work_item_id, None);
        assert_eq!(
            workspace.event_create_title_input.read(cx).value().as_ref(),
            "Design review"
        );
    });

    click_debug_selector(cx, "desktop-event-create-cancel");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.selected_calendar_event_id = None;
        workspace.dismiss_overlay(|overlay| matches!(overlay, Overlay::EventCreate { .. }));
        cx.notify();
    });
    cx.run_until_parked();

    click_debug_selector(cx, task_pill);
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| {
        // The due marker opens its task in Tasks, as the web does (CAL-14);
        // selecting it alone left the calendar on screen.
        assert_eq!(workspace.active_view, AppView::Tasks);
        assert!(workspace
            .task_detail_title_input
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx));
        assert!(!workspace.event_create_visible());
        assert_eq!(workspace.selected_calendar_event_id, None);
        assert_eq!(workspace.selected_work_item_id.as_deref(), Some("task-1"));
        assert_eq!(
            workspace.task_detail_title_input.read(cx).value().as_ref(),
            "Ship calendar task marker"
        );
    });
}

#[gpui::test]
fn desktop_calendar_timegrid_event_block_should_match_web_click_flow(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.simulate_resize(gpui::size(gpui::px(1120.0), gpui::px(760.0)));

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Calendar;
        workspace.calendar_mode = DesktopCalendarMode::Day;
        workspace.calendar_anchor = Date::new(2026, 5, 12).expect("test date should be valid");
        workspace.dismiss_overlay(|overlay| matches!(overlay, Overlay::EventCreate { .. }));
        workspace.selected_calendar_event_id = None;
        workspace.calendar_events = vec![DesktopCalendarEvent {
            id: "event-1".to_string(),
            title: "Timegrid review".to_string(),
            start_at: dt(2026, 5, 12, 9, 0),
            end_at: dt(2026, 5, 12, 10, 0),
            all_day: false,
            color: Some("pandan".to_string()),
            notes: Some("Review resize behavior".to_string()),
            ..Default::default()
        }];
        cx.notify();
    });
    cx.run_until_parked();

    let event_block = calendar_timegrid_event_debug_selector("event-1");
    let resize_handle = calendar_timegrid_event_resize_debug_selector("event-1");
    assert_rendered_bounds(cx, "desktop-calendar-timegrid-1");
    assert_rendered_bounds(cx, event_block);
    assert_rendered_bounds(cx, resize_handle);

    click_debug_selector(cx, resize_handle);
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(!workspace.event_create_visible());
        assert_eq!(workspace.selected_calendar_event_id, None);
        assert_eq!(workspace.calendar_events.len(), 1);
    });

    click_debug_selector(cx, event_block);
    cx.run_until_parked();
    edit_from_calendar_card(cx);
    workspace.update_in(cx, |workspace, _window, cx| {
        assert_eq!(workspace.active_view, AppView::Calendar);
        assert!(workspace.event_create_visible());
        assert_eq!(
            workspace.selected_calendar_event_id.as_deref(),
            Some("event-1")
        );
        assert_eq!(
            workspace.event_create_title_input.read(cx).value().as_ref(),
            "Timegrid review"
        );
        assert_eq!(
            workspace.event_create_start_input.read(cx).value().as_ref(),
            "2026-05-12T09:00"
        );
        assert_eq!(
            workspace.event_create_end_input.read(cx).value().as_ref(),
            "2026-05-12T10:00"
        );
    });
}

#[gpui::test]
fn desktop_calendar_timegrid_move_and_resize_should_match_web_state_flow(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.simulate_resize(gpui::size(gpui::px(1120.0), gpui::px(760.0)));

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Calendar;
        workspace.calendar_mode = DesktopCalendarMode::Week;
        workspace.calendar_anchor = Date::new(2026, 5, 4).expect("test date should be valid");
        workspace.dismiss_overlay(|overlay| matches!(overlay, Overlay::EventCreate { .. }));
        workspace.selected_calendar_event_id = None;
        workspace.calendar_events = vec![DesktopCalendarEvent {
            id: "event-1".to_string(),
            title: "Move across week".to_string(),
            start_at: dt(2026, 5, 4, 9, 0),
            end_at: dt(2026, 5, 4, 10, 30),
            all_day: false,
            color: Some("blueberry".to_string()),
            notes: None,
            ..Default::default()
        }];
        cx.notify();
    });
    cx.run_until_parked();

    let event_block = calendar_timegrid_event_debug_selector("event-1");
    let resize_handle = calendar_timegrid_event_resize_debug_selector("event-1");
    assert_rendered_bounds(cx, "desktop-calendar-timegrid-7");
    assert_rendered_bounds(cx, "desktop-calendar-timegrid-hour-2026-05-06-13");
    assert_rendered_bounds(cx, event_block);
    let original_bounds = rendered_bounds(cx, event_block);

    workspace.update_in(cx, |workspace, _window, cx| {
        let event = workspace
            .calendar_events
            .iter_mut()
            .find(|event| event.id == "event-1")
            .expect("event should exist before move");
        assert!(move_timegrid_event_to(
            event,
            Date::new(2026, 5, 6).expect("test date should be valid"),
            DESKTOP_HOUR_ROW_PX * 13.18 + 8.0,
            8.0,
        ));
        workspace.persist_and_notify(cx);
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        let event = workspace
            .calendar_events
            .iter()
            .find(|event| event.id == "event-1")
            .expect("event should still exist after move");
        assert_eq!(event.start_at, dt(2026, 5, 6, 13, 15));
        assert_eq!(event.end_at, dt(2026, 5, 6, 14, 45));
    });
    let moved_bounds = rendered_bounds(cx, event_block);
    let target_hour_bounds = rendered_bounds(cx, "desktop-calendar-timegrid-hour-2026-05-06-13");
    let moved_start_point = gpui::point(
        moved_bounds.center().x,
        moved_bounds.origin.y + gpui::px(2.0),
    );
    assert!(target_hour_bounds.contains(&moved_start_point));
    assert!(
        f32::from((moved_bounds.origin.x - original_bounds.origin.x).abs()) > DESKTOP_HOUR_ROW_PX,
        "moving across week columns should change the rendered x-position"
    );
    assert!(
        f32::from((moved_bounds.origin.y - original_bounds.origin.y).abs()) > DESKTOP_HOUR_ROW_PX,
        "moving to a later time should change the rendered y-position"
    );

    assert_rendered_bounds(cx, resize_handle);
    let height_before_resize = f32::from(rendered_bounds(cx, event_block).size.height);
    workspace.update_in(cx, |workspace, _window, cx| {
        let event = workspace
            .calendar_events
            .iter_mut()
            .find(|event| event.id == "event-1")
            .expect("event should exist before resize");
        assert!(resize_timegrid_event_end_to(
            event,
            Date::new(2026, 5, 6).expect("test date should be valid"),
            DESKTOP_HOUR_ROW_PX * 16.05,
        ));
        workspace.persist_and_notify(cx);
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        let event = workspace
            .calendar_events
            .iter()
            .find(|event| event.id == "event-1")
            .expect("event should still exist after resize");
        assert_eq!(event.start_at, dt(2026, 5, 6, 13, 15));
        assert_eq!(event.end_at, dt(2026, 5, 6, 16, 0));
    });
    let height_after_resize = f32::from(rendered_bounds(cx, event_block).size.height);
    assert!(
        height_after_resize > height_before_resize,
        "resizing the end time should increase the rendered event height"
    );
    assert_rendered_bounds(cx, resize_handle);
}

#[gpui::test]
fn desktop_workspace_sidebar_controls_and_cards_should_match_web_flow(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    let mut general_id = String::new();
    let mut code_id = String::new();
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.active_view = AppView::Chat;
        workspace.sidebar_visible = true;
        workspace.threads.clear();
        let general = Workspace::create_thread_with_title(
            String::new(),
            String::new(),
            workspace.current_model.clone(),
            workspace.permission_mode,
            "General chat",
            window,
            cx,
        );
        general_id = general.id.clone();
        let code = Workspace::create_thread_with_title(
            "Alpha".to_string(),
            "/tmp/alpha".to_string(),
            workspace.current_model.clone(),
            workspace.permission_mode,
            "Alpha session",
            window,
            cx,
        );
        code_id = code.id.clone();
        workspace.active_thread_id = Some(general_id.clone());
        workspace.threads = vec![general, code];
        cx.notify();
    });
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-workspace-sidebar");
    assert_rendered_bounds(cx, "desktop-sidebar-header");
    assert_rendered_bounds(cx, "desktop-sidebar-search");
    assert_rendered_bounds(cx, "desktop-sidebar-new-thread");
    assert_rendered_bounds(cx, "desktop-workspace-navigation");
    let brand = rendered_bounds(cx, "desktop-sidebar-header");
    let navigation = rendered_bounds(cx, "desktop-workspace-navigation");
    let palette = rendered_bounds(cx, "desktop-sidebar-command-palette");
    assert!(rendered_bounds(cx, "desktop-sidebar-drag-area").right() <= palette.left());
    assert_eq!(brand.top(), navigation.top());
    assert_eq!(brand.center().y, navigation.center().y);
    assert_eq!(palette.center().y, brand.center().y);
    assert!(palette.left() > brand.center().x && palette.right() <= brand.right());
    #[cfg(target_os = "macos")]
    {
        let logo = rendered_bounds(cx, "desktop-sidebar-brand-logo");
        assert_eq!(logo.left() - brand.left(), gpui::px(88.0));
        workspace.update_in(cx, |_, window, cx| {
            window.toggle_fullscreen();
            cx.notify();
        });
        cx.run_until_parked();
        let fullscreen_logo = rendered_bounds(cx, "desktop-sidebar-brand-logo");
        assert_eq!(fullscreen_logo.left() - brand.left(), gpui::px(16.0));
        assert_eq!(
            rendered_bounds(cx, "desktop-sidebar-command-palette"),
            palette
        );
        workspace.update_in(cx, |_, window, cx| {
            window.toggle_fullscreen();
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(rendered_bounds(cx, "desktop-sidebar-brand-logo"), logo);
    }
    // No Threads tab: the active card (and ⌘K) return to the conversation.
    assert_no_rendered_bounds(cx, "desktop-workspace-threads");
    assert_no_rendered_bounds(cx, "desktop-workspace-mode-code");
    assert_rendered_bounds(cx, "desktop-sidebar-footer");
    // One control row: search, then choose project folder and new thread.
    // There is no project filter; search matches project names instead.
    assert_no_rendered_bounds(cx, "desktop-sidebar-filter");
    let search = rendered_bounds(cx, "desktop-sidebar-search");
    let new_project = rendered_bounds(cx, "desktop-sidebar-new-project");
    let new_thread = rendered_bounds(cx, "desktop-sidebar-new-thread");
    // The crew is its own app, so Chat's sidebar has none of it.
    assert_no_rendered_bounds(cx, "desktop-crew-rail");
    assert_eq!(palette.center().x, new_thread.center().x);
    assert_eq!(palette.size, new_thread.size);
    assert_eq!(
        search.center().y,
        new_project.center().y,
        "{search:?} {new_project:?}"
    );
    assert_eq!(
        search.center().y,
        new_thread.center().y,
        "{search:?} {new_thread:?}"
    );
    assert!(search.right() <= new_project.left() && new_project.right() <= new_thread.left());
    assert_rendered_bounds(cx, thread_row_debug_selector(&general_id));
    assert_rendered_bounds(cx, thread_row_debug_selector(&code_id));

    let original_chat = workspace.update_in(cx, |workspace, window, cx| {
        let chat = workspace
            .active_thread()
            .expect("general thread")
            .chat
            .clone();
        chat.update(cx, |chat, cx| {
            chat.set_composer_draft("Keep this draft".into(), window, cx)
        });
        chat.entity_id()
    });
    // Another app's sidebar has no threads; going back to Chat returns to
    // the same thread with its draft.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.activate_sidebar_view(AppView::Today, window, cx);
    });
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, thread_row_debug_selector(&general_id));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.activate_sidebar_view(AppView::Chat, window, cx);
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        assert_eq!(workspace.active_view, AppView::Chat);
        let chat = &workspace.active_thread().expect("same thread").chat;
        assert_eq!(chat.entity_id(), original_chat);
        assert_eq!(
            chat.read(cx).input_state.read(cx).value().as_str(),
            "Keep this draft"
        );
    });
    assert_rendered_bounds(cx, thread_row_debug_selector(&general_id));
    assert_rendered_bounds(cx, thread_row_debug_selector(&code_id));

    // The square-pen button lets the user start another general chat.
    click_debug_selector(cx, "desktop-sidebar-new-thread");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-project-none");
    cx.run_until_parked();
    let new_general_id = workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::Chat);
        assert_eq!(workspace.threads.len(), 3);
        let thread = workspace
            .active_thread()
            .expect("new chat should become active");
        assert!(thread.project_name.is_empty());
        thread.id.clone()
    });
    assert_rendered_bounds(cx, thread_row_debug_selector(&new_general_id));

    // The card has no delete button; Delete is the thread menu's last row,
    // and ⌘⌫ on the focused card asks the same question.
    hover_debug_selector(cx, thread_row_debug_selector(&new_general_id));
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, thread_delete_debug_selector(&new_general_id));
    open_thread_menu_by_right_click(cx, &new_general_id);
    click_debug_selector(cx, "desktop-thread-menu-delete");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "bruhs-prompt");
    assert!(
        !cx.has_pending_prompt(),
        "thread deletion uses the in-app prompt"
    );
    press_key(cx, "escape");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "bruhs-prompt");
    workspace.update_in(cx, |workspace, _, _| {
        assert_eq!(workspace.active_thread_id.as_ref(), Some(&new_general_id));
        assert_eq!(workspace.threads.len(), 3);
    });
    workspace.update_in(cx, |workspace, window, cx| {
        let entity = workspace.active_thread().unwrap().chat.entity_id();
        workspace
            .sidebar_viewport
            .borrow()
            .row_targets(entity)
            .unwrap()[0]
            .focus(window, cx);
    });
    press_key(cx, "cmd-backspace");
    assert_rendered_bounds(cx, "bruhs-prompt");
    click_prompt_button(cx, 1);
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_thread_id, None);
        assert_eq!(workspace.threads.len(), 2);
        assert!(workspace
            .threads
            .iter()
            .all(|thread| thread.id != new_general_id));
    });

    // Search narrows the list by project name as well as by title.
    for (query, shown, hidden) in [
        ("alpha", &code_id, &general_id),
        ("general", &general_id, &code_id),
    ] {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace
                .sidebar_search
                .update(cx, |input, cx| input.set_value(query, window, cx));
        });
        cx.run_until_parked();
        assert_rendered_bounds(cx, thread_row_debug_selector(shown));
        assert_no_rendered_bounds(cx, thread_row_debug_selector(hidden));
    }
    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .sidebar_search
            .update(cx, |input, cx| input.set_value("", window, cx));
    });
    cx.run_until_parked();

    // Cards select threads; Add project opens the picker from the filter.
    click_debug_selector(cx, thread_row_debug_selector(&code_id));
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(
            workspace.active_thread_id.as_deref(),
            Some(code_id.as_str())
        );
    });
    click_debug_selector(cx, "desktop-sidebar-new-project");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-sidebar-project-filter-menu");
    click_debug_selector(cx, "desktop-sidebar-project-filter-row-0");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(matches!(
            workspace.top_layer,
            Some(super::TopLayer::ProjectPicker {
                palette_page: Some(super::PalettePickerPage::AddProject),
                thread: None,
                ..
            })
        ));
    });
    assert_rendered_bounds(cx, "desktop-project-picker-dialog");
    click_debug_selector(cx, "desktop-project-cancel");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-bar");
}

/// A workspace with two sidebar threads ("General chat" active, "Alpha
/// session"), Escape bound like the app. Returns the two thread ids.
pub(super) fn thread_menu_workspace(
    cx: &mut gpui::TestAppContext,
) -> (
    Entity<Workspace>,
    &mut gpui::VisualTestContext,
    String,
    String,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        cx.bind_keys([
            gpui::KeyBinding::new("escape", super::CloseOverlays, None),
            gpui::KeyBinding::new("cmd-k", FocusCommandBar, None),
        ]);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        cx.set_global(DesktopState::new().expect("desktop state should initialize"));
    });
    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    let (general_id, code_id) = workspace.update_in(cx, |workspace, window, cx| {
        workspace.active_view = AppView::Chat;
        workspace.sidebar_visible = true;
        let general = Workspace::create_thread_with_title(
            String::new(),
            String::new(),
            workspace.current_model.clone(),
            workspace.permission_mode,
            "General chat",
            window,
            cx,
        );
        let code = Workspace::create_thread_with_title(
            "Alpha".to_string(),
            "/tmp/alpha".to_string(),
            workspace.current_model.clone(),
            workspace.permission_mode,
            "Alpha session",
            window,
            cx,
        );
        let ids = (general.id.clone(), code.id.clone());
        workspace.active_thread_id = Some(general.id.clone());
        workspace.threads = vec![general, code];
        cx.notify();
        ids
    });
    cx.run_until_parked();
    (workspace, cx, general_id, code_id)
}

/// A full key press. GPUI clicks a focused control on key up, which
/// `simulate_keystrokes` never sends.
fn press_key(cx: &mut gpui::VisualTestContext, key: &'static str) {
    let keystroke = gpui::Keystroke::parse(key).expect("test keystroke should parse");
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    cx.run_until_parked();
}

#[gpui::test]
fn thread_menu_messaging_changes_only_the_selected_card(cx: &mut gpui::TestAppContext) {
    use bruhs_models::thread_link::ThreadAccess;

    let (workspace, cx, active, target) = thread_menu_workspace(cx);
    workspace.update_in(cx, |ws, window, cx| {
        ws.toggle_thread_menu(&target, window, cx)
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-thread-menu-messaging");
    cx.run_until_parked();
    workspace.read_with(cx, |ws, cx| {
        assert_eq!(ws.active_thread_id.as_deref(), Some(active.as_str()));
        assert_eq!(ws.threads[0].chat.read(cx).thread_access, ThreadAccess::Off);
        assert_eq!(
            ws.threads[1].chat.read(cx).thread_access,
            ThreadAccess::Message
        );
    });
}

#[gpui::test]
async fn sidebar_file_drop_opens_target_and_keeps_drafts_separate(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, source_id, target_id) = thread_menu_workspace(cx);
    cx.executor().allow_parking();
    let (source, target) = workspace.update_in(cx, |ws, window, cx| {
        let source = ws.threads[0].chat.clone();
        let target = ws.threads[1].chat.clone();
        source.update(cx, |chat, cx| {
            chat.set_composer_draft("Keep the source draft.".into(), window, cx)
        });
        target.update(cx, |chat, cx| {
            chat.set_composer_draft("Keep the target draft.".into(), window, cx)
        });
        (source, target)
    });
    let directory = bruhs_os::temp::tempdir().unwrap();
    let path = directory.path().join("sidebar-example.txt");
    std::fs::write(&path, b"File dropped on the conversation").unwrap();
    let position = rendered_bounds(cx, thread_row_debug_selector(&target_id)).center();
    cx.simulate_event(gpui::FileDropEvent::Entered {
        position,
        paths: gpui::ExternalPaths([path].into_iter().collect()),
    });
    cx.simulate_event(gpui::FileDropEvent::Pending { position });
    cx.simulate_event(gpui::FileDropEvent::Submit { position });
    workspace.read_with(cx, |ws, _| {
        assert_eq!(ws.active_thread_id.as_deref(), Some(target_id.as_str()))
    });
    workspace.update(cx, |ws, cx| ws.select_thread_by_id(&source_id, cx));
    cx.condition(&target, |chat, _| {
        !chat.fixture_ready_composer_files().is_empty()
    })
    .await;
    let files = target.read_with(cx, |chat, cx| {
        assert_eq!(chat.mobile_fixture_draft(cx), "Keep the target draft.");
        assert!(chat.messages.is_empty());
        chat.fixture_ready_composer_files()
    });
    source.read_with(cx, |chat, cx| {
        assert_eq!(chat.mobile_fixture_draft(cx), "Keep the source draft.");
        assert!(chat.fixture_ready_composer_files().is_empty());
    });
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "sidebar-example.txt");
    assert_eq!(
        std::fs::read(&files[0].path).unwrap(),
        b"File dropped on the conversation"
    );
    std::fs::remove_file(&files[0].path).unwrap();
}

fn start_sidebar_drag(cx: &mut gpui::VisualTestContext, id: &str) {
    let start = rendered_bounds(cx, thread_row_debug_selector(id)).center();
    cx.simulate_mouse_down(start, gpui::MouseButton::Left, gpui::Modifiers::default());
    move_sidebar_drag(cx, gpui::point(start.x + px(8.), start.y));
    assert!(cx.update(|_, cx| cx.has_active_drag()));
}

fn move_sidebar_drag(cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_mouse_move(
        at,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.run_until_parked();
}

fn submit_sidebar_drag(cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_mouse_up(at, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| cx.has_active_drag()));
}

#[gpui::test]
fn sidebar_drag_reorders_pins_unpins_and_cancels(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, first, second) = thread_menu_workspace(cx);
    workspace.update(cx, |ws, cx| {
        ws.sidebar_working_section = false;
        ws.threads[0].active_rank = Some(0);
        ws.threads[1].active_rank = Some(1);
        cx.notify();
    });
    cx.run_until_parked();
    start_sidebar_drag(cx, &first);
    assert_rendered_bounds(cx, "desktop-sidebar-drop-shelf-Pinned");
    let second_row = rendered_bounds(cx, thread_row_debug_selector(&second));
    let below_second = gpui::point(second_row.center().x, second_row.bottom() - px(4.));
    move_sidebar_drag(cx, below_second);
    assert!(rendered_bounds(cx, thread_row_debug_selector(&second)).top() < second_row.top());
    submit_sidebar_drag(cx, below_second);
    workspace.read_with(cx, |ws, cx| {
        assert_eq!(ws.active_thread_id.as_deref(), Some(first.as_str()));
        let order: Vec<_> = ws
            .sidebar_shelves(cx)
            .active
            .iter()
            .map(|thread| &thread.id)
            .collect();
        assert_eq!(order, [&second, &first]);
    });

    start_sidebar_drag(cx, &first);
    let pin = rendered_bounds(cx, "desktop-sidebar-drop-shelf-Pinned").center();
    move_sidebar_drag(cx, pin);
    assert_rendered_bounds(cx, "desktop-sidebar-drop-action-Pin");
    let preview = rendered_bounds(cx, "desktop-sidebar-thread-drag-preview");
    let pinned_label = rendered_bounds(cx, "desktop-sidebar-drop-shelf-Pinned");
    let active_label = rendered_bounds(cx, "desktop-sidebar-drop-shelf-Active");
    for (rule, label, shelf) in [
        (
            "desktop-sidebar-drop-rule-Pinned",
            "desktop-sidebar-drop-label-Pinned",
            pinned_label,
        ),
        (
            "desktop-sidebar-drop-rule-Active",
            "desktop-sidebar-drop-label-Active",
            active_label,
        ),
    ] {
        let rule = rendered_bounds(cx, rule);
        let label = rendered_bounds(cx, label);
        assert!(label.right() < rule.left());
        assert!(rule.top() >= label.top() && rule.bottom() <= label.bottom());
        assert!(label.top() > shelf.top() && label.bottom() < shelf.bottom());
    }
    assert!(pinned_label.bottom() <= preview.top());
    assert!(preview.bottom() <= active_label.top());
    assert!(active_label.bottom() <= rendered_bounds(cx, thread_row_debug_selector(&second)).top());
    move_sidebar_drag(cx, preview.center());
    assert_rendered_bounds(cx, "desktop-sidebar-drop-action-Pin");
    move_sidebar_drag(cx, active_label.center());
    assert_no_rendered_bounds(cx, "desktop-sidebar-drop-action-Pin");
    move_sidebar_drag(cx, pin);
    assert_rendered_bounds(cx, "desktop-sidebar-drop-action-Pin");
    press_key(cx, "escape");
    assert_no_rendered_bounds(cx, "desktop-sidebar-drop-shelf-Pinned");
    submit_sidebar_drag(cx, pin);
    assert!(!workspace.read_with(cx, |ws, _| ws.threads[0].pinned));

    start_sidebar_drag(cx, &first);
    move_sidebar_drag(cx, pin);
    submit_sidebar_drag(cx, pin);
    workspace.read_with(cx, |ws, _| {
        assert!(ws.threads[0].pinned);
        assert_eq!(ws.threads[0].pin_rank, Some(0));
        assert_eq!(ws.threads[0].active_rank, Some(1));
    });
    start_sidebar_drag(cx, &first);
    let unpin = rendered_bounds(cx, "desktop-sidebar-drop-shelf-Active").center();
    move_sidebar_drag(cx, unpin);
    assert_rendered_bounds(cx, "desktop-sidebar-drop-action-Unpin");
    let unpin_preview = rendered_bounds(cx, "desktop-sidebar-thread-drag-preview");
    move_sidebar_drag(cx, unpin_preview.center());
    submit_sidebar_drag(cx, unpin_preview.center());
    workspace.update_in(cx, |ws, window, cx| {
        assert!(!ws.threads[0].pinned);
        assert_eq!(ws.threads[0].active_rank, Some(0));
        ws.undo_sidebar(window, cx);
        assert!(ws.threads[0].pinned);
        assert_eq!(ws.snapshot(cx).threads[0].pin_rank, Some(0));
    });
}

#[gpui::test]
fn sidebar_drag_settles_and_restores_parked_rows(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, first, second) = thread_menu_workspace(cx);
    workspace.update(cx, |ws, cx| {
        ws.sidebar_working_section = false;
        cx.notify();
    });
    cx.run_until_parked();
    start_sidebar_drag(cx, &second);
    let settled = rendered_bounds(cx, "desktop-sidebar-drop-shelf-Settled").center();
    move_sidebar_drag(cx, settled);
    assert_rendered_bounds(cx, "desktop-sidebar-drop-action-Settle");
    submit_sidebar_drag(cx, settled);
    workspace.read_with(cx, |ws, _| assert!(ws.threads[1].settled));
    click_debug_selector(cx, "desktop-sidebar-settled-fold");
    cx.run_until_parked();

    workspace.update(cx, |ws, cx| {
        ws.threads[1].updated_at_ms = bruhs_models::EpochMs::UNIX_EPOCH;
        cx.notify();
    });
    cx.run_until_parked();
    start_sidebar_drag(cx, &second);
    let first_row = rendered_bounds(cx, thread_row_debug_selector(&first));
    let active = gpui::point(first_row.center().x, first_row.bottom() - px(4.));
    move_sidebar_drag(cx, active);
    assert_rendered_bounds(cx, "desktop-sidebar-drop-action-Un-settle");
    submit_sidebar_drag(cx, active);
    workspace.read_with(cx, |ws, cx| {
        assert_eq!(
            ws.thread_section(&second, cx),
            Some(super::SidebarSection::Active)
        );
        let saved = &ws.snapshot(cx).threads[1];
        assert_eq!(saved.updated_at_ms, bruhs_models::EpochMs::UNIX_EPOCH);
        assert_eq!(saved.idle_settle_resumed_at, Some(saved.updated_at_ms));
    });

    workspace.update(cx, |ws, cx| {
        ws.sidebar_snoozed_open = true;
        ws.snooze_thread_by_id(
            &second,
            bruhs_models::EpochMs::now().as_millis() + 60_000,
            cx,
        );
    });
    cx.run_until_parked();
    start_sidebar_drag(cx, &second);
    let first_row = rendered_bounds(cx, thread_row_debug_selector(&first));
    let active = gpui::point(first_row.center().x, first_row.bottom() - px(4.));
    move_sidebar_drag(cx, active);
    assert_rendered_bounds(cx, "desktop-sidebar-drop-action-Wake");
    submit_sidebar_drag(cx, active);
    workspace.read_with(cx, |ws, cx| {
        assert_eq!(
            ws.thread_section(&second, cx),
            Some(super::SidebarSection::Active)
        );
        assert!(ws.threads[1].snoozed_until_ms.is_none());
    });
}

#[gpui::test]
fn sidebar_drag_scrolls_held_pointer_at_viewport_edge(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, first, _) = thread_menu_workspace(cx);
    workspace.update_in(cx, |ws, window, cx| {
        ws.sidebar_working_section = false;
        ws.threads[0].active_rank = Some(0);
        ws.threads[1].active_rank = Some(1);
        for rank in 2..24 {
            let mut thread = Workspace::create_thread_with_title(
                String::new(),
                String::new(),
                ws.current_model.clone(),
                ws.permission_mode,
                &format!("Conversation {rank}"),
                window,
                cx,
            );
            thread.active_rank = Some(rank);
            ws.threads.push(thread);
        }
        cx.notify();
    });
    cx.simulate_resize(gpui::size(px(1024.), px(550.)));
    cx.run_until_parked();
    let viewport = workspace.read_with(cx, |ws, _| {
        ws.sidebar_viewport.borrow().list.viewport_bounds()
    });
    let edge = gpui::point(viewport.center().x, viewport.bottom() - px(4.));
    let offset = |cx: &gpui::VisualTestContext| {
        workspace.read_with(cx, |ws, _| {
            let offset = ws.sidebar_viewport.borrow().list.logical_scroll_top();
            (offset.item_ix, offset.offset_in_item)
        })
    };
    start_sidebar_drag(cx, &first);
    let before = offset(cx);
    move_sidebar_drag(cx, edge);
    for _ in 0..12 {
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }
    let scrolled = offset(cx);
    assert!(
        scrolled.0 > before.0,
        "held pointer should scroll a full row"
    );
    assert_no_rendered_bounds(cx, "desktop-sidebar-drop-action-Settle");
    move_sidebar_drag(cx, viewport.center());
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    assert_eq!(offset(cx), scrolled);
    press_key(cx, "escape");
    assert!(!cx.update(|_, cx| cx.has_active_drag()));
    workspace.read_with(cx, |ws, _| assert_eq!(ws.threads[0].active_rank, Some(0)));
}

#[gpui::test]
fn sidebar_f2_renames_an_inactive_thread_without_opening_it(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, active, target) = thread_menu_workspace(cx);
    let row = workspace.read_with(cx, |ws, _| {
        let thread = ws
            .threads
            .iter()
            .find(|thread| thread.id == target)
            .unwrap();
        ws.sidebar_viewport
            .borrow()
            .row_targets(thread.chat.entity_id())
            .unwrap()[0]
            .clone()
    });
    cx.update(|window, cx| row.focus(window, cx));
    press_key(cx, "f2");
    cx.simulate_input("Discard this");
    press_key(cx, "escape");
    assert_eq!(keys::focused(cx), Some(row.clone()));
    workspace.read_with(cx, |ws, cx| {
        assert_eq!(ws.threads[1].chat.read(cx).thread_title, "Alpha session");
    });
    open_thread_menu_by_pointer(cx, &target);
    click_debug_selector(cx, "desktop-thread-menu-rename");
    cx.simulate_input("  Renamed from sidebar  ");
    press_key(cx, "enter");
    assert_eq!(keys::focused(cx), Some(row));
    workspace.read_with(cx, |ws, cx| {
        assert_eq!(ws.active_thread_id.as_deref(), Some(active.as_str()));
        assert_eq!(
            ws.threads[1].chat.read(cx).thread_title,
            "Renamed from sidebar"
        );
    });
    let selector = thread_row_debug_selector(&target);
    click_debug_selector(cx, selector);
    cx.run_until_parked();
    double_click_debug_selector(cx, selector);
    cx.run_until_parked();
    workspace.read_with(cx, |ws, _| assert!(ws.sidebar_rename.is_some()));
    press_key(cx, "escape");
}

#[gpui::test]
fn sidebar_arrows_move_focus_without_opening_a_thread(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, active, _) = thread_menu_workspace(cx);
    workspace.update_in(cx, |ws, window, cx| {
        let entity = ws.threads[0].chat.entity_id();
        ws.sidebar_viewport.borrow().row_targets(entity).unwrap()[0].focus(window, cx);
    });
    press_key(cx, "home");
    let first = keys::focused(cx).expect("first conversation receives focus");
    press_key(cx, "down");
    let second = keys::focused(cx).expect("second conversation receives focus");
    assert_ne!(first, second);
    press_key(cx, "up");
    assert_eq!(keys::focused(cx), Some(first));
    press_key(cx, "end");
    assert_eq!(keys::focused(cx), Some(second));
    workspace.read_with(cx, |ws, _| {
        assert_eq!(ws.active_thread_id.as_deref(), Some(active.as_str()));
    });
}

fn open_thread_menu_by_right_click(cx: &mut gpui::VisualTestContext, thread_id: &str) {
    let row = cx
        .debug_bounds(thread_row_debug_selector(thread_id))
        .expect("the thread's card is visible");
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Right,
        position: row.center(),
        modifiers: gpui::Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    cx.run_until_parked();
}

#[gpui::test]
fn thread_menu_opens_settings_for_the_clicked_threads_original_project(
    cx: &mut gpui::TestAppContext,
) {
    let (workspace, cx, general, code) = thread_menu_workspace(cx);
    open_thread_menu_by_right_click(cx, &general);
    assert_no_rendered_bounds(cx, "desktop-thread-menu-project-settings");
    press_key(cx, "escape");

    workspace.update_in(cx, |ws, _, cx| {
        ws.threads[1].chat.update(cx, |chat, _| {
            chat.project_settings_root = Some("/tmp/original".into());
        });
    });
    open_thread_menu_by_right_click(cx, &code);
    click_debug_selector(cx, "desktop-thread-menu-project-settings");
    workspace.update_in(cx, |ws, window, _| {
        assert!(ws.settings_visible());
        assert_eq!(ws.settings_section, super::SettingsSection::Projects);
        assert_eq!(ws.settings_project_scope, "/tmp/original");
        assert_eq!(ws.active_thread_id.as_deref(), Some(general.as_str()));
        assert!(!ws.thread_menu_has_focus(window));
    });
}

fn open_thread_menu_by_pointer(cx: &mut gpui::VisualTestContext, thread_id: &str) {
    hover_debug_selector(cx, thread_row_debug_selector(thread_id));
    cx.run_until_parked();
    click_debug_selector(cx, thread_actions_debug_selector(thread_id));
    cx.run_until_parked();
}

#[gpui::test]
fn settings_restores_an_archived_thread_and_draft_after_restart(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, id, _) = thread_menu_workspace(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        let chat = workspace.active_thread().unwrap().chat.clone();
        chat.update(cx, |chat, cx| {
            chat.set_composer_draft("Unsent thought".into(), window, cx)
        });
    });
    open_thread_menu_by_pointer(cx, &id);
    click_debug_selector(cx, "desktop-thread-menu-archive");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| {
        let bytes = serde_json::to_vec(&workspace.snapshot(cx)).unwrap();
        let saved = super::decode_desktop_state(&bytes).unwrap();
        assert!(saved.threads.iter().all(|thread| thread.id != id));
        assert_eq!(saved.archived_threads.len(), 1);
        workspace.archived_threads = saved
            .archived_threads
            .into_iter()
            .map(|record| super::archive::ArchivedThread::Stored(Box::new(record)))
            .collect();
        workspace.open_settings(&super::OpenSettings, window, cx);
        workspace.set_settings_section(super::SettingsSection::Archived, cx);
    });
    cx.run_until_parked();
    click_debug_selector(
        cx,
        Box::leak(format!("settings-restore-thread-{id}").into_boxed_str()),
    );
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _, cx| {
        let thread = workspace
            .threads
            .iter()
            .find(|thread| thread.id == id)
            .unwrap();
        assert_eq!(
            thread.chat.read(cx).input_state.read(cx).value().as_str(),
            "Unsent thought"
        );
        assert!(workspace.snapshot(cx).archived_threads.is_empty());
    });
}

#[gpui::test]
fn saved_send_shortcut_controls_newlines_and_sending(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, id, _) = thread_menu_workspace(cx);
    let chat = workspace.update_in(cx, |workspace, window, cx| {
        workspace.send_shortcut = super::SendShortcut::ModEnterMultiline;
        workspace.stamp_run_prefs_on_threads(cx);
        assert_eq!(
            workspace.snapshot(cx).send_shortcut.as_deref(),
            Some("mod-enter-multiline")
        );
        let chat = workspace.active_thread().unwrap().chat.clone();
        chat.update(cx, |chat, cx| {
            chat.set_composer_draft("first\nsecond".into(), window, cx);
            chat.is_streaming = true;
            chat.focus_composer(window, cx);
        });
        chat
    });
    cx.run_until_parked();
    press_key(cx, "enter");
    chat.update_in(cx, |chat, _, cx| {
        assert_eq!(
            chat.input_state.read(cx).value().as_str(),
            "first\nsecond\n"
        );
        assert!(chat.prompt_queue.for_thread(&id).is_empty());
    });
    press_key(
        cx,
        if cfg!(target_os = "macos") {
            "cmd-enter"
        } else {
            "ctrl-enter"
        },
    );
    chat.update_in(cx, |chat, window, cx| {
        assert_eq!(chat.prompt_queue.for_thread(&id).len(), 1);
        chat.set_composer_draft("one line".into(), window, cx);
    });
    press_key(cx, "enter");
    chat.update_in(cx, |chat, _, _| {
        assert_eq!(chat.prompt_queue.for_thread(&id).len(), 2)
    });
}

#[gpui::test]
fn settings_records_a_dictation_shortcut_and_applies_the_voice_model_to_chats(
    cx: &mut gpui::TestAppContext,
) {
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_settings(&super::OpenSettings, window, cx);
        workspace.set_settings_section(super::SettingsSection::Voice, cx);
        workspace.select_settings_option("settings-voice-model", "large_v3_turbo", window, cx);
        workspace.select_settings_option("settings-voice-language", "fr", window, cx);
        let saved = workspace.snapshot(cx).dictation_prefs.unwrap();
        assert_eq!(saved.model, bruhs_models::WhisperModel::LargeV3Turbo);
        assert_eq!(saved.options().language.as_deref(), Some("fr"));
        for thread in &workspace.threads {
            assert_eq!(thread.chat.read(cx).dictation_prefs, saved);
        }
        workspace.set_settings_section(super::SettingsSection::Keyboard, cx);
        let index = workspace
            .keybindings
            .iter()
            .position(|rule| rule.command == "voice.dictate")
            .unwrap();
        workspace
            .keybinding_filter
            .update(cx, |input, cx| input.set_value("voice.dictate", window, cx));
        workspace.select_keybinding(index, window, cx);
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-record-shortcut");
    cx.run_until_parked();
    press_key(
        cx,
        if cfg!(target_os = "macos") {
            "cmd-alt-v"
        } else {
            "ctrl-alt-v"
        },
    );
    cx.run_until_parked();
    click_debug_selector(cx, "keybinding-edit-save");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _, cx| {
        let rule = workspace
            .snapshot(cx)
            .keybindings
            .into_iter()
            .find(|rule| rule.command == "voice.dictate")
            .unwrap();
        assert_eq!(rule.key, "mod+alt+v");
        assert!(workspace.settings_visible());
    });
}

#[gpui::test]
fn shortcut_chips_filter_record_and_cancel(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    workspace.update_in(cx, |ws, w, cx| {
        ws.open_settings(&super::OpenSettings, w, cx);
        ws.set_settings_section(super::SettingsSection::Keyboard, cx);
    });
    for query in [
        super::keybindings_ui::shortcut_label("mod+k"),
        if cfg!(target_os = "macos") {
            "Cmd+K".into()
        } else {
            "Ctrl+K".into()
        },
    ] {
        workspace.update_in(cx, |ws, w, cx| {
            ws.keybinding_filter
                .update(cx, |f, cx| f.set_value(query, w, cx))
        });
        cx.run_until_parked();
        assert_rendered_bounds(cx, "shortcut-key-0");
    }
    click_debug_selector(cx, "shortcut-key-0");
    cx.run_until_parked();
    press_key(
        cx,
        if cfg!(target_os = "macos") {
            "cmd-b"
        } else {
            "ctrl-b"
        },
    );
    cx.run_until_parked();
    assert_rendered_bounds(cx, "shortcut-edit-conflict");
    workspace.read_with(cx, |ws, _| {
        assert_eq!(ws.settings_keybindings()[0].key, "mod+k")
    });
    press_key(cx, "escape");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-settings-keybinding-editor");
    workspace.read_with(cx, |ws, _| assert!(ws.settings_visible()));
    workspace.update_in(cx, |ws, w, cx| {
        ws.keybinding_filter
            .update(cx, |f, cx| f.set_value("command.palette", w, cx));
    });
    cx.run_until_parked();
    click_debug_selector(cx, "shortcut-key-0");
    cx.run_until_parked();
    press_key(cx, "alt-8");
    cx.run_until_parked();
    click_debug_selector(cx, "keybinding-edit-save");
    cx.run_until_parked();
    workspace.read_with(cx, |ws, _| {
        assert_eq!(ws.settings_keybindings()[0].key, "alt+8")
    });
    click_debug_selector(cx, "shortcut-options-command.palette");
    cx.run_until_parked();
    click_debug_selector(cx, "shortcut-options-command.palette-option-reset-0");
    cx.run_until_parked();
    workspace.read_with(cx, |ws, _| {
        assert_eq!(ws.settings_keybindings()[0].key, "mod+k")
    });
}

#[gpui::test]
fn settings_new_keybinding_previews_conflicts_and_applies_only_on_save(
    cx: &mut gpui::TestAppContext,
) {
    let (workspace, cx, _, code) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(gpui::px(1040.), gpui::px(820.)));
    let checkout = bruhs_os::temp::tempdir().unwrap();
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec![
            "-c",
            "user.name=Shortcut test",
            "-c",
            "user.email=shortcuts@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "Initial",
        ],
    ] {
        assert!(std::process::Command::new("git")
            .args(args)
            .current_dir(checkout.path())
            .status()
            .unwrap()
            .success());
    }
    let saved = workspace.update_in(cx, |ws, w, cx| {
        let thread = ws.threads.iter_mut().find(|t| t.id == code).unwrap();
        thread.project_path = checkout.path().to_string_lossy().into_owned();
        thread.chat.update(cx, |chat, cx| {
            chat.set_project_context(thread.project_path.clone(), "Alpha", true, cx)
        });
        ws.active_thread_id = Some(code);
        ws.open_settings(&super::OpenSettings, w, cx);
        ws.set_settings_section(super::SettingsSection::Keyboard, cx);
        ws.keybindings.clone()
    });
    let click = |cx: &mut gpui::VisualTestContext, id| {
        cx.run_until_parked();
        click_debug_selector(cx, id);
        cx.run_until_parked();
    };
    let shortcut = if cfg!(target_os = "macos") {
        "cmd-alt-v"
    } else {
        "ctrl-alt-v"
    };
    for cancel in [true, false] {
        click(cx, "desktop-keybindings-add");
        click(cx, "keybinding-new-command");
        let list = rendered_bounds(cx, "keybinding-new-command-list");
        let option = rendered_bounds(cx, "keybinding-new-command-option-branch.menu");
        if !list.contains(&option.center()) {
            cx.simulate_event(gpui::ScrollEvent {
                position: list.center(),
                delta: gpui::ScrollDelta::Pixels(gpui::point(
                    px(0.),
                    list.center().y - option.center().y,
                )),
                ..Default::default()
            });
            cx.run_until_parked();
        }
        click(cx, "keybinding-new-command-option-branch.menu");
        workspace.read_with(cx, |ws, _| {
            assert_eq!(
                ws.keybinding_draft.as_ref().unwrap().command.as_deref(),
                Some("branch.menu")
            );
        });
        click(cx, "keybinding-new-record");
        press_key(
            cx,
            if cfg!(target_os = "macos") {
                "cmd-b"
            } else {
                "ctrl-b"
            },
        );
        assert_rendered_bounds(cx, "keybinding-new-conflict");
        click(cx, "keybinding-new-record");
        press_key(cx, "escape");
        workspace.read_with(cx, |ws, _| assert!(ws.keybinding_draft.is_some()));
        click(cx, "keybinding-new-record");
        press_key(cx, shortcut);
        click(cx, "keybinding-new-when");
        click(cx, "when-root-+ Group");
        press_key(cx, "escape");
        workspace.read_with(cx, |ws, _| {
            assert!(ws.settings_visible() && ws.keybinding_draft.is_some());
            assert!(ws.keybinding_when_open.is_none());
        });
        workspace.read_with(cx, |ws, _| assert_eq!(ws.keybindings, saved));
        if cancel {
            click(cx, "keybinding-new-cancel");
            workspace.read_with(cx, |ws, _| assert_eq!(ws.keybindings, saved));
        } else {
            click(cx, "keybinding-new-save");
            workspace.update_in(cx, |ws, w, cx| {
                let bindings = ws.snapshot(cx).keybindings;
                assert_eq!(bindings.len(), saved.len() + 1);
                let added = bindings.last().unwrap();
                assert_eq!(
                    (&*added.command, &*added.key, added.when.as_deref()),
                    (
                        "branch.menu",
                        "mod+alt+v",
                        Some("terminalFocus || !terminalFocus")
                    )
                );
                assert!(ws.keybinding_add_focus.is_focused(w));
                ws.close_transient_surfaces();
                cx.notify();
            });
            cx.run_until_parked();
            workspace.update_in(cx, |ws, w, cx| {
                ws.active_thread()
                    .unwrap()
                    .chat
                    .clone()
                    .update(cx, |chat, cx| chat.focus_composer(w, cx));
            });
            cx.run_until_parked();
            assert_no_rendered_bounds(cx, "desktop-composer-context-strip");
            workspace.update_in(cx, |_, w, cx| {
                assert!(
                    w.available_actions(cx)
                        .iter()
                        .any(|a| a.name().ends_with("ToggleBranchMenu")),
                    "branch menu must be reachable from focus"
                );
                assert!(
                    w.bindings_for_action(&super::ToggleBranchMenu)
                        .iter()
                        .any(|b| b
                            .keystrokes()
                            .iter()
                            .any(|k| k.inner() == &gpui::Keystroke::parse(shortcut).unwrap())),
                    "saved shortcut must reach the action"
                );
            });
            press_key(cx, shortcut);
            assert_rendered_bounds(cx, "desktop-git-branch-menu");
        }
    }
}

#[gpui::test]
fn keybindings_sharing_a_chord_dispatch_the_command_for_the_current_focus(
    cx: &mut gpui::TestAppContext,
) {
    use bruhs_models::logic::keybindings::Keybinding;
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    let key = if cfg!(target_os = "macos") {
        "cmd-alt-u"
    } else {
        "ctrl-alt-u"
    };
    workspace.update_in(cx, |ws, w, cx| {
        for (command, when) in [
            ("sidebar.toggle", "composerFocus"),
            ("settings.open", "!composerFocus"),
        ] {
            ws.keybindings.push(Keybinding {
                key: "mod+alt+u".into(),
                command: command.into(),
                when: Some(when.into()),
            });
        }
        ws.sync_keybindings(cx);
        ws.active_thread()
            .unwrap()
            .chat
            .clone()
            .update(cx, |c, cx| c.focus_composer(w, cx));
    });
    cx.run_until_parked();
    press_key(cx, key);
    workspace.update_in(cx, |ws, w, cx| {
        assert!(!ws.sidebar_visible);
        assert!(!ws.settings_visible());
        ws.workspace_focus_handle.focus(w, cx);
    });
    press_key(cx, key);
    workspace.read_with(cx, |ws, _| assert!(ws.settings_visible()));
}

#[gpui::test]
fn workspace_focus_shortcuts_cycle_visible_areas_and_restore_the_sidebar(
    cx: &mut gpui::TestAppContext,
) {
    use super::workspace_focus::Area;

    cx.executor().allow_parking();
    let (workspace, cx, thread_id, _) = thread_menu_workspace(cx);
    workspace.update_in(cx, |ws, window, cx| {
        ws.details.close();
        ws.details.hidden_inline.insert(thread_id.clone());
        ws.close_panel(&super::ClosePanel, window, cx);
        ws.terminal_drawer_open = false;
        cx.notify();
    });
    cx.simulate_resize(gpui::size(
        bruhs_ui::zoom::window_px(1720.0),
        bruhs_ui::zoom::window_px(800.0),
    ));
    cx.run_until_parked();
    let (sidebar, content, composer, details, panel) = workspace.update_in(cx, |ws, window, cx| {
        let sidebar = ws.sidebar_search.focus_handle(cx);
        sidebar.focus(window, cx);
        assert!(ws
            .area_focus
            .handle(Area::Sidebar)
            .contains(&sidebar, window));
        (
            sidebar,
            ws.area_focus.handle(Area::Content).clone(),
            ws.active_thread()
                .unwrap()
                .chat
                .read(cx)
                .input_state
                .focus_handle(cx),
            ws.details.card.clone(),
            ws.area_focus.handle(Area::Panel).clone(),
        )
    });
    cx.run_until_parked();
    let assert_focus =
        |cx: &mut gpui::VisualTestContext, area: Area, handle: &gpui::FocusHandle| {
            cx.update(|window, cx| {
                assert!(
                    handle.contains_focused(window, cx),
                    "expected {area:?} ({handle:?}), got {:?}",
                    window.focused(cx),
                );
            });
        };
    press_key(cx, "f6");
    assert_focus(cx, Area::Content, &content);
    press_key(cx, "f6");
    assert_focus(cx, Area::Composer, &composer);
    press_key(cx, "f6");
    assert_focus(cx, Area::Sidebar, &sidebar);
    press_key(cx, "shift-f6");
    assert_focus(cx, Area::Composer, &composer);
    workspace.update_in(cx, |ws, _, cx| {
        ws.details.hidden_inline.remove(&thread_id);
        cx.notify();
    });
    cx.run_until_parked();
    press_key(cx, "f6");
    assert_focus(cx, Area::Details, &details);
    press_key(cx, "shift-f6");
    assert_focus(cx, Area::Composer, &composer);
    workspace.update_in(cx, |ws, _, cx| {
        ws.details.hidden_inline.insert(thread_id);
        ws.set_tasks_panel_visible(true, cx);
        let binding = ws
            .keybindings
            .iter_mut()
            .find(|rule| rule.command == "workspace.focusNext" && rule.when.is_none())
            .unwrap();
        binding.key = "alt+f7".into();
        ws.sync_keybindings(cx);
        cx.notify();
    });
    cx.run_until_parked();
    press_key(cx, "f6");
    assert_focus(cx, Area::Composer, &composer);
    press_key(cx, "alt-f7");
    assert_focus(cx, Area::Panel, &panel);
    press_key(cx, "alt-f7");
    assert_focus(cx, Area::Sidebar, &sidebar);
    workspace.update_in(cx, |ws, window, cx| {
        ws.open_settings(&super::OpenSettings, window, cx)
    });
    cx.run_until_parked();
    let (nav, settings) = workspace.read_with(cx, |ws, _| {
        (
            ws.area_focus.handle(Area::SettingsNav).clone(),
            ws.area_focus.handle(Area::SettingsContent).clone(),
        )
    });
    cx.update(|window, cx| nav.focus(window, cx));
    press_key(cx, "alt-f7");
    assert_focus(cx, Area::SettingsContent, &settings);
    press_key(cx, "shift-f6");
    assert_focus(cx, Area::SettingsNav, &nav);
}

#[gpui::test]
fn usage_metric_keybindings_can_be_remapped(cx: &mut gpui::TestAppContext) {
    // Opening Usage starts a report load on the desktop runtime.
    cx.executor().allow_parking();
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    workspace.update_in(cx, |ws, window, cx| ws.open_usage_dashboard(window, cx));
    cx.run_until_parked();
    assert_rendered_bounds(cx, "usage-mode-Limits");
    click_debug_selector(cx, "usage-sources");
    cx.run_until_parked();
    press_key(cx, "escape");
    assert_rendered_bounds(cx, "usage-mode-Limits");
    press_key(cx, "c");
    assert_rendered_bounds(cx, "usage-mode-Cost");
    let day = if cfg!(target_os = "macos") {
        "cmd-!"
    } else {
        "ctrl-shift-1"
    };
    press_key(cx, day);
    click_debug_selector(cx, "usage-sources");
    cx.run_until_parked();
    press_key(cx, "escape");
    assert_rendered_bounds(cx, "usage-mode-Cost");
    assert_rendered_bounds(cx, "usage-selected-period-0");
    workspace.update_in(cx, |ws, _, cx| {
        let binding = ws
            .keybindings
            .iter_mut()
            .find(|rule| rule.command == "usage.tokens")
            .expect("Tokens shortcut");
        binding.key = "u".into();
        ws.sync_keybindings(cx);
    });
    press_key(cx, "t");
    assert_rendered_bounds(cx, "usage-mode-Cost");
    press_key(cx, "u");
    assert_rendered_bounds(cx, "usage-mode-Tokens");
    assert_rendered_bounds(cx, "usage-sources");
    press_key(cx, "escape");
    assert_no_rendered_bounds(cx, "usage-mode-Tokens");
}

#[gpui::test]
fn desktop_thread_menu_disables_regeneration_only_while_the_title_is_pending(
    cx: &mut gpui::TestAppContext,
) {
    let (workspace, cx, _, id) = thread_menu_workspace(cx);
    workspace.update_in(cx, |ws, _, cx| {
        ws.text_generation_model = Some("local".into());
        ws.sidebar_working_open = true;
        let thread = ws.threads.iter().find(|t| t.id == id).unwrap();
        thread.chat.update(cx, |chat, cx| {
            chat.thread_title = "Previous title".into();
            chat.messages = vec![crate::views::chat::Message::user("Repair radar imports")];
            chat.is_streaming = true;
            cx.notify();
        });
        ws.title_requests.insert(
            id.clone(),
            super::thread_titles::PendingTitle::new(1, "Previous title".into(), None),
        );
        cx.notify();
    });
    cx.run_until_parked();
    open_thread_menu_by_pointer(cx, &id);
    click_debug_selector(cx, "desktop-thread-menu-regenerate");
    workspace.update_in(cx, |ws, _, cx| {
        assert_eq!(ws.thread_menu_id.as_ref(), Some(&id));
        assert!(ws.title_requests.remove(&id).is_some());
        cx.notify();
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-thread-menu-regenerate");
    workspace.update_in(cx, |ws, _, cx| {
        assert!(ws.thread_menu_id.is_none());
        let thread = ws.threads.iter().find(|t| t.id == id).unwrap();
        assert_eq!(thread.chat.read(cx).thread_title, "Repair radar imports");
    });
}

/// The card's "…" menu opens under the button that opened it (web: the
/// button's left edge, 4 px below it), and Escape closes it again.
#[gpui::test]
fn desktop_thread_menu_should_open_under_its_trigger_like_web(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, general_id, code_id) = thread_menu_workspace(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        let input = workspace.threads[0].chat.read(cx).input_state.clone();
        input.update(cx, |input, cx| input.set_value("Unsaved draft", window, cx));
    });
    for id in [&general_id, &code_id] {
        open_thread_menu_by_pointer(cx, id);
        workspace.update_in(cx, |workspace, _window, _cx| {
            assert_eq!(workspace.thread_menu_id.as_deref(), Some(id.as_str()));
        });
        let trigger = rendered_bounds(cx, thread_actions_debug_selector(id));
        let menu = rendered_bounds(cx, "desktop-thread-menu");
        assert_eq!(
            menu.origin,
            gpui::point(trigger.left(), trigger.bottom() + gpui::px(4.0)),
            "the menu should hang 4 px under its trigger ({trigger:?}), not {menu:?}"
        );
        assert_no_rendered_bounds(cx, "desktop-thread-menu-hour");
        assert_no_rendered_bounds(cx, "desktop-thread-menu-custom");
        assert_no_rendered_bounds(cx, "desktop-thread-menu-wake");
        let mut rows = vec![
            "desktop-thread-menu-pin",
            "desktop-thread-menu-settle",
            "desktop-thread-menu-snooze",
            "desktop-thread-menu-rename",
            "desktop-thread-menu-regenerate",
        ];
        if id == &general_id {
            rows.push("desktop-thread-menu-discard");
            assert_no_rendered_bounds(cx, "desktop-thread-menu-project-settings");
        } else {
            rows.push("desktop-thread-menu-project-settings");
            assert_no_rendered_bounds(cx, "desktop-thread-menu-discard");
        }
        rows.extend(["desktop-thread-menu-archive", "desktop-thread-menu-delete"]);
        let tops: Vec<_> = rows
            .into_iter()
            .map(|selector| rendered_bounds(cx, selector).top())
            .collect();
        assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "{tops:?}");

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        workspace.update_in(cx, |workspace, _window, _cx| {
            assert_eq!(workspace.thread_menu_id, None, "Escape closes the menu");
        });
        assert_no_rendered_bounds(cx, "desktop-thread-menu");
    }
}

/// The sidebar follows the shared size scale (docs/ui-standards.md):
/// 32px controls and menu rows, 24px card actions.
#[gpui::test]
fn desktop_sidebar_should_use_the_shared_size_scale(cx: &mut gpui::TestAppContext) {
    let (_workspace, cx, general_id, _code_id) = thread_menu_workspace(cx);
    let control = gpui::size(gpui::px(theme::CONTROL_PX), gpui::px(theme::CONTROL_PX));
    assert_eq!(
        rendered_bounds(cx, "desktop-sidebar-search").size.height,
        gpui::px(theme::CONTROL_PX)
    );
    for button in ["desktop-sidebar-new-project", "desktop-sidebar-new-thread"] {
        assert_eq!(rendered_bounds(cx, button).size, control, "{button}");
    }
    open_thread_menu_by_pointer(cx, &general_id);
    assert_eq!(
        rendered_bounds(cx, thread_actions_debug_selector(&general_id)).size,
        gpui::size(
            gpui::px(theme::CONTROL_XS_PX),
            gpui::px(theme::CONTROL_XS_PX)
        )
    );
    for row in [
        "desktop-thread-menu-pin",
        "desktop-thread-menu-settle",
        "desktop-thread-menu-snooze",
        "desktop-thread-menu-regenerate",
    ] {
        assert_eq!(
            rendered_bounds(cx, row).size.height,
            gpui::px(theme::CONTROL_PX),
            "{row}"
        );
    }
}

/// Keyboard: the menu takes focus, arrows move through it, Escape hands
/// focus back to "…", Tab moves on from it, and Enter runs an item. A click
/// outside closes it without reaching what is underneath.
#[gpui::test]
fn desktop_thread_menu_should_keep_focus_and_dismiss_like_a_menu(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, general_id, code_id) = thread_menu_workspace(cx);
    let entity = workspace.update_in(cx, |workspace, _window, _cx| {
        workspace.threads[0].chat.entity_id()
    });
    // The focused item's slot: Pin 0, Settle 1, Wake 2, In 1 hour 3, Later
    // today 4, Tomorrow 5, Next week 6, Regenerate title 7, Discard draft 8,
    // Custom… 9, Archive 10, Delete 11.
    let item_focused = |workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext| {
        workspace.update_in(cx, |workspace, window, _cx| {
            workspace
                .thread_menu_items
                .iter()
                .position(|handle| handle.is_focused(window))
        })
    };
    // Which of the card's targets has focus: card 0, "…" 1.
    let row_focused = |workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext| {
        workspace.update_in(cx, |workspace, window, _cx| {
            workspace
                .sidebar_viewport
                .borrow()
                .row_targets(entity)
                .expect("the card is listed")
                .iter()
                .position(|handle| handle.is_focused(window))
        })
    };

    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .sidebar_viewport
            .borrow()
            .row_targets(entity)
            .expect("the card is listed")[0]
            .focus(window, cx);
    });
    press_key(cx, "shift-f10");
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.thread_menu_id.clone()),
        Some(general_id.clone())
    );
    assert_eq!(item_focused(&workspace, cx), Some(0), "Pin takes focus");
    cx.simulate_keystrokes("down");
    assert_eq!(item_focused(&workspace, cx), Some(1));
    cx.simulate_keystrokes("up up");
    assert_eq!(
        item_focused(&workspace, cx),
        Some(11),
        "Up from Pin reaches Delete, the last row"
    );
    cx.simulate_keystrokes("up");
    assert_eq!(
        item_focused(&workspace, cx),
        Some(10),
        "Archive is above it"
    );
    cx.simulate_keystrokes("home");
    assert_eq!(item_focused(&workspace, cx), Some(0));
    cx.simulate_keystrokes("end");
    assert_eq!(item_focused(&workspace, cx), Some(11));

    cx.simulate_keystrokes("escape");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.thread_menu_id, None, "Escape closes the menu");
    });
    assert_eq!(row_focused(&workspace, cx), Some(1), "Escape returns to …");

    // Enter on the focused button opens the menu; Tab closes it and moves
    // on past the card, Shift+Tab back to the card.
    press_key(cx, "enter");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(
            workspace.thread_menu_id.as_deref(),
            Some(general_id.as_str())
        );
    });
    assert_eq!(item_focused(&workspace, cx), Some(0));
    press_key(cx, "tab");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.thread_menu_id, None, "Tab closes the menu");
    });
    assert_eq!(row_focused(&workspace, cx), None, "Tab moves on from …");
    open_thread_menu_by_pointer(cx, &general_id);
    press_key(cx, "shift-tab");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.thread_menu_id, None);
    });
    assert_eq!(row_focused(&workspace, cx), Some(0), "Shift+Tab moves back");

    // Enter on Pin pins and hands focus back to "…".
    open_thread_menu_by_pointer(cx, &general_id);
    press_key(cx, "enter");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.thread_menu_id, None);
        assert!(workspace.threads[0].pinned, "Enter on Pin pins the thread");
    });
    assert_eq!(row_focused(&workspace, cx), Some(1), "focus returns to …");

    // Settle moves the card into the Settled fold. Wherever focus lands,
    // workspace shortcuts keep working.
    open_thread_menu_by_pointer(cx, &general_id);
    cx.simulate_keystrokes("down");
    press_key(cx, "enter");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.thread_menu_id, None);
        assert!(workspace.threads[0].settled, "Enter on Settle settles it");
    });
    cx.simulate_keystrokes("cmd-k");
    assert_rendered_bounds(cx, "desktop-command-bar");
    cx.simulate_keystrokes("escape");
    assert_no_rendered_bounds(cx, "desktop-command-bar");

    // A shortcut that opens another surface closes the menu and its
    // backdrop, so neither sits above the command bar.
    open_thread_menu_by_pointer(cx, &code_id);
    cx.simulate_keystrokes("cmd-k");
    assert_rendered_bounds(cx, "desktop-command-bar");
    assert_no_rendered_bounds(cx, "desktop-thread-menu");
    assert_no_rendered_bounds(cx, "desktop-thread-menu-backdrop");
    cx.simulate_keystrokes("escape");

    // A click outside lands on the backdrop: the menu closes and the button
    // under the pointer (new thread) does not run.
    open_thread_menu_by_pointer(cx, &code_id);
    assert_rendered_bounds(cx, "desktop-thread-menu-backdrop");
    let threads_before = workspace.update_in(cx, |workspace, _window, _cx| workspace.threads.len());
    click_debug_selector(cx, "desktop-sidebar-new-thread");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(
            workspace.thread_menu_id, None,
            "the backdrop closes the menu"
        );
        assert!(!workspace.project_picker_visible());
        assert_eq!(
            workspace.threads.len(),
            threads_before,
            "the click does not reach the button under the backdrop"
        );
    });
    assert_no_rendered_bounds(cx, "desktop-thread-menu-backdrop");

    // A menu whose card goes away (here ⌘B hides the sidebar) takes its
    // backdrop along, so no invisible layer swallows the next click.
    let active_before = workspace.read_with(cx, |workspace, _| workspace.active_thread_id.clone());
    let row = cx
        .debug_bounds(thread_row_debug_selector(&code_id))
        .expect("second thread row is visible");
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Right,
        position: row.center(),
        modifiers: gpui::Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.thread_menu_id.as_deref(), Some(code_id.as_str()));
        assert_eq!(workspace.active_thread_id, active_before);
    });
    assert_rendered_bounds(cx, "desktop-thread-menu-backdrop");
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.sidebar_visible = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-thread-menu-backdrop");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.thread_menu_id, None);
    });
}

#[gpui::test]
fn desktop_thread_menu_snooze_returns_to_parent_and_applies_to_clicked_thread(
    cx: &mut gpui::TestAppContext,
) {
    let (workspace, cx, active, target) = thread_menu_workspace(cx);
    open_thread_menu_by_right_click(cx, &target);
    cx.simulate_keystrokes("down down");
    let snooze_focus = workspace.update_in(cx, |_, window, cx| window.focused(cx).unwrap());

    for (open, back) in [("right", "left"), ("enter", "escape"), ("enter", "click")] {
        press_key(cx, open);
        assert_no_rendered_bounds(cx, "desktop-thread-menu-pin");
        let tops = [
            "desktop-thread-menu-back",
            "desktop-thread-menu-hour",
            "desktop-thread-menu-later",
            "desktop-thread-menu-tomorrow",
            "desktop-thread-menu-next-week",
            "desktop-thread-menu-custom",
        ]
        .map(|selector| rendered_bounds(cx, selector).top());
        assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "{tops:?}");

        if back == "click" {
            click_debug_selector(cx, "desktop-thread-menu-back");
            cx.run_until_parked();
        } else {
            press_key(cx, back);
        }
        assert_rendered_bounds(cx, "desktop-thread-menu-snooze");
        assert_no_rendered_bounds(cx, "desktop-thread-menu-custom");
        workspace.update_in(cx, |_, window, _| assert!(snooze_focus.is_focused(window)));
    }

    press_key(cx, "escape");
    assert_no_rendered_bounds(cx, "desktop-thread-menu");
    open_thread_menu_by_pointer(cx, &target);
    click_debug_selector(cx, "desktop-thread-menu-snooze");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-thread-menu-hour");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-thread-menu");
    workspace.update_in(cx, |ws, _, cx| {
        assert_eq!(ws.active_thread_id.as_deref(), Some(active.as_str()));
        assert!(ws.threads[0].snoozed_until_ms.is_none());
        assert!(ws.threads[1].snoozed_until_ms.is_some());
        ws.sidebar_snoozed_open = true;
        cx.notify();
    });
    cx.run_until_parked();
    open_thread_menu_by_right_click(cx, &target);
    let settle = rendered_bounds(cx, "desktop-thread-menu-settle");
    let wake = rendered_bounds(cx, "desktop-thread-menu-wake");
    let snooze = rendered_bounds(cx, "desktop-thread-menu-snooze");
    assert!(settle.top() < wake.top() && wake.top() < snooze.top());
}

/// "Custom…" opens the web's "Snooze until" dialog. A duration wins and
/// counts from now, a picked time snoozes until then, and an empty or past
/// entry keeps the dialog open.
#[gpui::test]
fn desktop_thread_menu_custom_snooze_should_match_web(cx: &mut gpui::TestAppContext) {
    use bruhs_models::logic::sidebar::SnoozeUnit;

    let (workspace, cx, general_id, code_id) = thread_menu_workspace(cx);
    let snoozed_until =
        |workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext, id: &str| {
            workspace.update_in(cx, |workspace, _window, _cx| {
                workspace
                    .threads
                    .iter()
                    .find(|thread| thread.id == id)
                    .and_then(|thread| thread.snoozed_until_ms)
            })
        };
    open_thread_menu_by_pointer(cx, &general_id);
    click_debug_selector(cx, "desktop-thread-menu-snooze");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-thread-menu-custom");
    cx.run_until_parked();
    let dialog = rendered_bounds(cx, "desktop-snooze-custom");
    let picker = rendered_bounds(cx, "desktop-snooze-until-picker");
    // The trigger spans its field, as the dialog's other controls do.
    assert!(
        picker.size.width > dialog.size.width / 2.0,
        "the date trigger spans its field"
    );
    assert_eq!(f32::from(picker.size.height), theme::CONTROL_PX);
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.thread_menu_id, None, "the menu closes");
        assert_eq!(
            workspace.snooze_custom(),
            Some((general_id.as_str(), SnoozeUnit::Hours, false)),
            "the dialog starts empty, on hours"
        );
    });

    // Nothing entered: Snooze keeps the dialog open.
    click_debug_selector(cx, "desktop-snooze-submit");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-snooze-custom");
    assert_eq!(snoozed_until(&workspace, cx, &general_id), None);

    // Two days from now.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .snooze_inputs
            .amount
            .update(cx, |input, cx| input.set_value("2", window, cx));
    });
    click_debug_selector(cx, "desktop-snooze-unit");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-snooze-unit-option-days");
    cx.run_until_parked();
    let before = EpochMs::now().as_millis();
    click_debug_selector(cx, "desktop-snooze-submit");
    cx.run_until_parked();
    let after = EpochMs::now().as_millis();
    assert_no_rendered_bounds(cx, "desktop-snooze-custom");
    let two_days = 2 * 86_400_000;
    let until = snoozed_until(&workspace, cx, &general_id).expect("snoozed for two days");
    assert!(
        (before + two_days..=after + two_days).contains(&until),
        "{until} is two days from the click"
    );

    // A past time keeps the dialog open; a future one snoozes until then.
    open_thread_menu_by_pointer(cx, &code_id);
    click_debug_selector(cx, "desktop-thread-menu-snooze");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-thread-menu-custom");
    cx.run_until_parked();
    for (picked, closes) in [("2001-01-01T09:00", false), ("2099-06-15T09:30", true)] {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace
                .snooze_inputs
                .when
                .update(cx, |input, cx| input.set_value(picked, window, cx));
        });
        click_debug_selector(cx, "desktop-snooze-submit");
        cx.run_until_parked();
        if closes {
            assert_no_rendered_bounds(cx, "desktop-snooze-custom");
        } else {
            assert_rendered_bounds(cx, "desktop-snooze-custom");
        }
    }
    assert_eq!(
        snoozed_until(&workspace, cx, &code_id),
        super::snooze_ui::local_datetime_ms("2099-06-15T09:30"),
        "snoozed until the picked local time"
    );
}

#[gpui::test]
fn desktop_status_bar_actions_should_match_web_flow(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Chat;
        workspace.sidebar_visible = true;
        workspace.set_current_model("gpt-5.5", cx);
        workspace.set_permission_mode(PermissionMode::Default, cx);
    });
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-status-bar");
    assert_rendered_bounds(cx, "desktop-model-status");
    assert_rendered_bounds(cx, "desktop-composer-dictate");
    assert_no_rendered_bounds(cx, "desktop-composer-options");
    assert_provider_logo_bounds(cx, "desktop-chat-provider-logo-codex");

    assert_no_rendered_bounds(cx, "desktop-permission-mode");
    click_debug_selector(cx, "desktop-model-status");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "model-options-footer");
    click_debug_selector(cx, "desktop-model-picker-mode-plan");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.permission_mode, PermissionMode::Plan)
    });
    click_debug_selector(cx, "desktop-permission-mode");
    cx.run_until_parked();
    click_debug_selector(
        cx,
        leaked_debug_selector(format!(
            "desktop-permission-mode-option-{}",
            PermissionMode::BypassPermissions.as_str()
        )),
    );
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.permission_mode, PermissionMode::Plan)
    });
    click_debug_selector(cx, "desktop-model-picker-mode-build");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.permission_mode, PermissionMode::BypassPermissions)
    });
    assert_rendered_bounds(cx, "desktop-composer-status");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-model-picker");

    click_debug_selector(cx, "desktop-model-status");
    cx.run_until_parked();

    // The model chip opens the model picker, not Settings.
    assert_rendered_bounds(cx, "desktop-model-picker");
    assert_no_rendered_bounds(cx, "desktop-settings-dialog");
    let target: &'static str = workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(!workspace.settings_visible());
        super::MODEL_CATALOG
            .iter()
            .map(|model| model.id)
            .find(|id| *id != workspace.current_model)
            .expect("a second model to pick")
    });
    click_debug_selector(
        cx,
        leaked_debug_selector(format!(
            "desktop-model-picker-tab-{}",
            bruhs_models::agent::AgentProvider::for_model(target)
        )),
    );
    cx.run_until_parked();
    click_debug_selector(
        cx,
        leaked_debug_selector(format!(
            "desktop-model-picker-option-{}",
            super::element_key(target)
        )),
    );
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        let active_chat = workspace
            .active_thread()
            .expect("status bar test has an active thread")
            .chat
            .read(cx);
        assert_eq!(active_chat.model_id, target);
        assert!(active_chat.model_picker_open);
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-model-picker");

    click_debug_selector(cx, "desktop-composer-input");
    cx.simulate_input("/set");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-slash-command-row-settings");
    click_debug_selector(cx, "desktop-slash-command-row-settings");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.settings_visible());
    });
}

#[gpui::test]
fn desktop_chat_header_tasks_toggle_should_match_web_flow(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.simulate_resize(gpui::size(gpui::px(1180.0), gpui::px(760.0)));

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Chat;
        workspace.sidebar_visible = false;
        workspace.set_tasks_panel_visible(false, cx);
    });
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-thread-details-toggle");
    assert_rendered_bounds(cx, "desktop-chat-terminal-toggle");
    assert_rendered_bounds(cx, "desktop-chat-panel-toggle");
    let drag = rendered_bounds(cx, "desktop-chat-drag-area");
    assert!(drag.size.width > gpui::px(0.0));
    assert!(rendered_bounds(cx, "desktop-chat-header-rename-button").right() <= drag.left());
    assert!(drag.right() <= rendered_bounds(cx, "desktop-thread-details-toggle").left());
    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(!workspace.tasks_panel_visible);
        let active_chat = workspace
            .active_thread()
            .expect("workspace should have an active thread")
            .chat
            .read(cx);
        assert!(!active_chat.tasks_panel_visible);
    });

    if cx.debug_bounds("thread-details-card").is_none() {
        click_debug_selector(cx, "desktop-thread-details-toggle");
        cx.run_until_parked();
    }
    assert_no_rendered_bounds(cx, "detail-tasks");
    click_debug_selector(cx, "detail-activity");
    cx.run_until_parked();
    click_debug_selector(cx, "detail-tasks");
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-background-tasks-panel");
    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(workspace.tasks_panel_visible);
        let active_chat = workspace
            .active_thread()
            .expect("workspace should have an active thread")
            .chat
            .read(cx);
        assert!(active_chat.tasks_panel_visible);
    });

    if cx.debug_bounds("thread-details-card").is_none() {
        click_debug_selector(cx, "desktop-thread-details-toggle");
        cx.run_until_parked();
    }
    click_debug_selector(cx, "detail-tasks");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(!workspace.tasks_panel_visible);
        let active_chat = workspace
            .active_thread()
            .expect("workspace should have an active thread")
            .chat
            .read(cx);
        assert!(!active_chat.tasks_panel_visible);
    });
}

#[gpui::test]
fn desktop_tasks_panel_expand_dismiss_and_close_should_match_web_flow(
    cx: &mut gpui::TestAppContext,
) {
    let app = cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        let app = state.app.clone();
        cx.set_global(state);
        app
    });
    let running_task = app.registry().register(
        "thread-1",
        TaskKind::Shell,
        "Running command",
        serde_json::json!({}),
    );
    app.registry()
        .append_log(&running_task.id, "running output\nstill going");
    let recent_task = app.registry().register(
        "thread-1",
        TaskKind::Shell,
        "Completed command",
        serde_json::json!({}),
    );
    app.registry()
        .append_log(&recent_task.id, "finished output\nexit 0");
    app.registry()
        .update(&recent_task.id, TaskUpdate::exited(200_000, 0));

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.simulate_resize(gpui::size(gpui::px(1180.0), gpui::px(760.0)));
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Chat;
        workspace.sidebar_visible = false;
        workspace.tasks_panel_visible = true;
        cx.notify();
    });
    cx.run_until_parked();

    let running_row = background_task_expand_debug_selector(&running_task.id);
    let recent_row = background_task_expand_debug_selector(&recent_task.id);
    let running_log = background_task_log_debug_selector(&running_task.id);
    let recent_log = background_task_log_debug_selector(&recent_task.id);
    assert_rendered_bounds(cx, "desktop-background-tasks-panel");
    assert_rendered_bounds(cx, running_row);
    assert_rendered_bounds(cx, recent_row);
    assert_no_rendered_bounds(cx, running_log);
    assert_no_rendered_bounds(cx, recent_log);

    click_debug_selector(cx, running_row);
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        assert_eq!(
            workspace.tasks_panel.read(cx).expanded_task_id_for_test(),
            Some(running_task.id.as_str())
        );
    });
    assert_rendered_bounds(cx, running_log);

    click_debug_selector(cx, recent_row);
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        assert_eq!(
            workspace.tasks_panel.read(cx).expanded_task_id_for_test(),
            Some(recent_task.id.as_str())
        );
    });
    assert_rendered_bounds(cx, recent_log);

    hover_debug_selector(cx, background_task_row_debug_selector(&recent_task.id));
    cx.run_until_parked();
    click_debug_selector(cx, background_task_dismiss_debug_selector(&recent_task.id));
    cx.run_until_parked();
    assert!(app.registry().get(&recent_task.id).is_none());
    workspace.update_in(cx, |workspace, _window, cx| {
        let tasks_panel = workspace.tasks_panel.read(cx);
        assert_eq!(tasks_panel.expanded_task_id_for_test(), None);
        assert!(!tasks_panel.has_task_for_test(&recent_task.id));
    });

    click_debug_selector(cx, "desktop-panel-close");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(!workspace.tasks_panel_visible);
    });
}

#[gpui::test]
fn desktop_sidebar_footer_nav_should_switch_views_like_web(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    // Single-row sidebar footer dock: Apps popover trigger + Usage + Settings.
    assert_rendered_bounds(cx, "desktop-sidebar-toggle");
    assert_rendered_bounds(cx, "desktop-sidebar-footer");
    for selector in [
        "desktop-sidebar-apps-trigger",
        "desktop-sidebar-nav-usage",
        "desktop-sidebar-nav-settings",
    ] {
        assert_rendered_bounds(cx, selector);
    }

    let open_app = |cx: &mut gpui::VisualTestContext, selector: &'static str| {
        click_debug_selector(cx, "desktop-sidebar-apps-trigger");
        cx.run_until_parked();
        assert_rendered_bounds(cx, "desktop-sidebar-apps-menu");
        click_debug_selector(cx, selector);
        cx.run_until_parked();
        assert_no_rendered_bounds(cx, "desktop-sidebar-apps-menu");
    };

    open_app(cx, "desktop-sidebar-nav-today");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::Today);
    });
    assert_rendered_bounds(cx, "desktop-today-scroll");

    open_app(cx, "desktop-sidebar-nav-tasks");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::Tasks);
    });
    // The thread sidebar stays on every view, like the web.
    assert_rendered_bounds(cx, "desktop-workspace-sidebar");

    open_app(cx, "desktop-sidebar-nav-calendar");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::Calendar);
    });
    open_app(cx, "desktop-sidebar-nav-terminal");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::Terminal);
    });
    open_app(cx, "desktop-sidebar-nav-people");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::People);
    });
    click_debug_selector(cx, "desktop-sidebar-nav-settings");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(workspace.settings_visible());
        workspace.close_transient_surfaces();
        cx.notify();
    });
    cx.run_until_parked();

    // The sidebar toggle stays in the top bar; the bar has no Threads tab.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.toggle_sidebar_for_window(window, cx);
    });
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-workspace-sidebar");
    assert_rendered_bounds(cx, "desktop-collapsed-sidebar-strip");
    click_debug_selector(cx, "desktop-sidebar-toggle");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-workspace-sidebar");
    assert_rendered_bounds(cx, "desktop-collapsed-sidebar-strip");
    assert_no_rendered_bounds(cx, "desktop-workspace-threads");
    assert_no_rendered_bounds(cx, "desktop-workspace-mode-code");

    // shadcn `SidebarTrigger`: a 28 px ghost button around a 16 px icon.
    let toggle = rendered_bounds(cx, "desktop-sidebar-toggle");
    assert_eq!(
        (f32::from(toggle.size.width), f32::from(toggle.size.height)),
        (28.0, 28.0)
    );
    // One key press toggles once (the click above left focus on it).
    for shown in [false, true] {
        press_key(cx, "enter");
        workspace.update_in(cx, |workspace, _window, _cx| {
            assert_eq!(workspace.sidebar_visible, shown, "Enter toggles once");
        });
    }
}

/// The sidebar footer is a single-row dock: a labeled `Apps` switcher pill on
/// the left and compact utility controls (`Usage`, optional update check, and
/// `Settings`) on the right. Clicking `Apps` opens a grouped, labeled popover
/// above the footer with all 10 views; Agent workflows unread updates surface
/// both on the `Apps` trigger and inside the popover.
#[gpui::test]
fn desktop_sidebar_footer_single_row_dock_and_apps_popover(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });
    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.run_until_parked();

    let footer = rendered_bounds(cx, "desktop-sidebar-footer");
    let trigger = rendered_bounds(cx, "desktop-sidebar-apps-trigger");
    let usage = rendered_bounds(cx, "desktop-sidebar-nav-usage");
    let settings = rendered_bounds(cx, "desktop-sidebar-nav-settings");

    // All dock controls sit on a single horizontal row (32px controls inside 8px vertical padding + 1px border).
    assert_eq!(f32::from(trigger.size.height), theme::CONTROL_PX);
    assert_eq!(
        (f32::from(usage.size.width), f32::from(usage.size.height)),
        (theme::CONTROL_PX, theme::CONTROL_PX)
    );
    assert_eq!(
        (
            f32::from(settings.size.width),
            f32::from(settings.size.height)
        ),
        (theme::CONTROL_PX, theme::CONTROL_PX)
    );
    assert_eq!(trigger.top(), usage.top());
    assert_eq!(trigger.top(), settings.top());
    assert_no_rendered_bounds(cx, "desktop-sidebar-check-updates");
    assert!(
        f32::from(footer.size.height) <= 52.0,
        "footer should remain a single compact row, got {}px",
        f32::from(footer.size.height)
    );
    assert_eq!(trigger.left(), footer.left() + px(8.0));
    assert_eq!(settings.right(), footer.right() - px(8.0));
    assert_no_rendered_bounds(cx, "desktop-sidebar-apps-menu");
    assert_no_rendered_bounds(cx, "desktop-sidebar-apps-unread-badge");

    // Unread Agent workflows count surfaces directly on the Apps trigger even while closed.
    workspace.update_in(cx, |workspace, _window, cx| {
        let unread = |id: &str| bruhs_models::reactive::OutboxItem {
            id: id.into(),
            agent_id: "agent-1".into(),
            run_id: "run-1".into(),
            kind: bruhs_models::reactive::OutboxKind::Notify,
            title: "Water bill paid".into(),
            message: String::new(),
            created_at: EpochMs::UNIX_EPOCH,
            read_at: None,
            resolved_at: None,
            answer: None,
            system: Default::default(),
            approval: None,
        };
        workspace.reactive_automations.update(cx, |panel, cx| {
            panel.show_snapshot_for_test(
                bruhs_models::reactive::ReactiveSnapshot {
                    outbox: vec![unread("update-1"), unread("update-2"), unread("update-3")],
                    ..Default::default()
                },
                cx,
            );
        });
        cx.notify();
    });
    cx.run_until_parked();
    let trigger_badge = rendered_bounds(cx, "desktop-sidebar-apps-unread-badge");
    assert_eq!(f32::from(trigger_badge.size.height), 16.0);

    // Opening the Apps popover floats above the footer with all app destinations and the unread badge.
    click_debug_selector(cx, "desktop-sidebar-apps-trigger");
    cx.run_until_parked();
    let menu = rendered_bounds(cx, "desktop-sidebar-apps-menu");
    assert!(
        menu.bottom() <= trigger.top(),
        "Apps popover should open above the footer trigger"
    );
    for selector in [
        "desktop-sidebar-nav-today",
        "desktop-sidebar-nav-inbox",
        "desktop-sidebar-nav-tasks",
        "desktop-sidebar-nav-calendar",
        "desktop-sidebar-nav-meetings",
        "desktop-sidebar-nav-knowledge",
        "desktop-sidebar-nav-people",
        "desktop-sidebar-nav-life",
        "desktop-sidebar-nav-whiteboards",
        "desktop-sidebar-nav-terminal",
        "desktop-sidebar-nav-workbench",
        "desktop-sidebar-nav-agent-workflows",
        "desktop-sidebar-agent-workflows-badge",
    ] {
        assert_rendered_bounds(cx, selector);
    }

    // Escape closes the popover cleanly without leaving it open.
    press_key(cx, "escape");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-sidebar-apps-menu");

    // Reopen and choose Agent workflows from the popover.
    click_debug_selector(cx, "desktop-sidebar-apps-trigger");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-sidebar-nav-agent-workflows");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-sidebar-apps-menu");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::Automations);
    });
}

/// Like the web, each capture destination shows its icon above its label.
#[gpui::test]
fn desktop_capture_kinds_should_show_their_icons_above_the_labels(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });
    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_capture_dialog(&super::OpenCapture, window, cx);
    });
    cx.run_until_parked();
    for kind in bruhs_models::CaptureKind::ALL {
        let name = kind.label().to_lowercase();
        let tab = rendered_bounds(
            cx,
            leaked_debug_selector(format!("desktop-capture-kind-{name}")),
        );
        let icon = rendered_bounds(
            cx,
            leaked_debug_selector(format!("desktop-capture-kind-{name}-icon")),
        );
        assert_eq!(f32::from(icon.size.width), theme::ICON_INLINE_PX, "{name}");
        assert!(
            (icon.center().x - tab.center().x).abs() < px(1.0),
            "{name}'s icon is centered"
        );
        assert!(
            icon.center().y < tab.center().y,
            "{name}'s icon sits above its label"
        );
    }
}

#[gpui::test]
fn desktop_today_plan_review_apply_and_undo_should_be_one_transaction(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    let clock = bruhs_time::DateTime::new(2026, 11, 13, 8, 0, 0)
        .expect("a valid date")
        .in_local()
        .single()
        .unwrap();
    let now = EpochMs::saturating_from_i64(clock.as_millis());
    let now_ms = now.as_f64();

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Today;
        workspace.day_plan_test_now = Some(clock);
        workspace.calendar_events.clear();
        workspace.work_items = vec![DesktopWorkItem {
            source: None,
            id: "today-task".to_string(),
            project_id: None,
            title: "Protect focus".to_string(),
            description: None,
            status: DesktopWorkItemStatus::Todo,
            priority: DesktopPriority::High,
            due_date: None,
            planning: WorkItemPlanning::default(),
            updated_at: EpochMs::UNIX_EPOCH,
        }];
        workspace.day_plan_proposal = Some(bruhs_models::DayPlanProposal {
            id: "proposal".to_string(),
            created_at_ms: now.as_millis(),
            blocks: vec![bruhs_models::ProposedTimeBlock {
                id: "today-block".to_string(),
                task_id: "today-task".to_string(),
                task_title: "Protect focus".to_string(),
                start_at_ms: now_ms + 3_600_000.0,
                end_at_ms: now_ms + 6_300_000.0,
            }],
            unscheduled_count: 0,
            unscheduled_task_ids: Vec::new(),
            busy_blocks_respected: 0,
        });
        cx.notify();
    });
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-today-plan-apply");
    click_debug_selector(cx, "desktop-today-plan-apply");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(workspace.day_plan_proposal.is_none());
        let encoded = serde_json::to_vec(&workspace.snapshot(cx)).unwrap();
        let restored: PersistedWorkspaceState = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(
            restored.day_plan_undo.as_ref().unwrap().ownership,
            workspace.day_plan_undo.as_ref().unwrap().ownership
        );
        assert_eq!(restored.calendar_events.len(), 1);
        assert_eq!(workspace.calendar_events.len(), 1);
        assert_eq!(
            workspace.work_items[0].planning.time_block_event_ids,
            ["today-block"]
        );
        let task = &mut workspace.work_items[0];
        task.title = "Newer owner title".into();
        task.description = Some("Keep the newer description".into());
        task.status = DesktopWorkItemStatus::Done;
        task.planning.estimate_minutes = Some(120);
        task.planning
            .time_block_event_ids
            .push("manual-block".into());
    });

    assert_rendered_bounds(cx, "desktop-today-plan-undo");
    click_debug_selector(cx, "desktop-today-plan-undo");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.calendar_events.is_empty());
        assert_eq!(workspace.work_items[0].title, "Newer owner title");
        assert_eq!(workspace.work_items[0].status, DesktopWorkItemStatus::Done);
        assert_eq!(workspace.work_items[0].planning.estimate_minutes, Some(120));
        assert_eq!(
            workspace.work_items[0].planning.time_block_event_ids,
            ["manual-block"]
        );
        assert!(workspace.day_plan_undo.is_none());
    });
    for kind in ["deleted", "completed", "conflict"] {
        workspace.update_in(cx, |workspace, _window, cx| {
            workspace.work_items[0].title = "Protect focus".into();
            workspace.work_items[0].status = DesktopWorkItemStatus::Todo;
            workspace.work_items[0].planning = WorkItemPlanning::default();
            workspace.calendar_events.clear();
            workspace.draft_desktop_day_plan(cx);
            let block = workspace.day_plan_proposal.as_ref().unwrap().blocks[0].clone();
            match kind {
                "deleted" => workspace.work_items.clear(),
                "completed" => workspace.work_items[0].status = DesktopWorkItemStatus::Done,
                _ => workspace.calendar_events.push(DesktopCalendarEvent {
                    id: "new-independent-commitment".into(),
                    title: "New commitment".into(),
                    start_at: super::local_datetime_from_ms(block.start_at_ms).unwrap(),
                    end_at: super::local_datetime_from_ms(block.end_at_ms).unwrap(),
                    all_day: false,
                    color: None,
                    notes: None,
                    ..Default::default()
                }),
            }
            let before_tasks = workspace.planning_work_items();
            let before_events = workspace.planning_calendar_events(cx);
            workspace.apply_desktop_day_plan(cx);
            assert_eq!(workspace.planning_work_items(), before_tasks);
            assert_eq!(workspace.planning_calendar_events(cx), before_events);
            assert!(workspace.day_plan_error.is_some());
            assert!(workspace.day_plan_undo.is_none());
            if workspace.work_items.is_empty() {
                workspace.work_items.push(DesktopWorkItem {
                    source: None,
                    id: "today-task".into(),
                    project_id: None,
                    title: "Protect focus".into(),
                    description: None,
                    status: DesktopWorkItemStatus::Todo,
                    priority: DesktopPriority::High,
                    due_date: None,
                    planning: WorkItemPlanning::default(),
                    updated_at: now,
                });
            }
        });
    }
}

#[gpui::test]
fn desktop_palette_should_reopen_by_keyboard_after_escape_and_navigation(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        cx.bind_keys([
            gpui::KeyBinding::new("cmd-k", FocusCommandBar, None),
            gpui::KeyBinding::new("escape", super::CloseOverlays, None),
        ]);
        theme::apply_bruhs_theme(cx);
        cx.set_global(DesktopState::new().expect("desktop state should initialize"));
    });
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        bruhs_ui::Root::new(workspace, window, cx)
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-sidebar-command-palette");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-bar");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-command-bar");
    cx.simulate_keystrokes("cmd-k");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-bar");
    click_debug_selector(cx, "desktop-command-action-nav-automations");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-command-bar");
    cx.simulate_keystrokes("cmd-k");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-bar");
    for selector in [
        "desktop-command-action-nav-today",
        "desktop-command-action-nav-tasks",
        "desktop-command-action-nav-calendar",
        "desktop-command-action-nav-life",
        "desktop-command-action-nav-inbox",
        "desktop-command-action-nav-knowledge",
        "desktop-command-action-nav-people",
        "desktop-command-action-nav-search",
        "desktop-command-action-nav-chat",
    ] {
        click_debug_selector(cx, selector);
        cx.run_until_parked();
        assert_no_rendered_bounds(cx, "desktop-command-bar");
        cx.simulate_keystrokes("cmd-k");
        cx.run_until_parked();
        assert_rendered_bounds(cx, "desktop-command-bar");
    }
    // The shortcut itself is also a dismissal path.
    cx.simulate_keystrokes("cmd-k");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-command-bar");
    cx.simulate_keystrokes("cmd-k");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-bar");
}

#[gpui::test]
fn desktop_command_bar_should_not_activate_calendar_content(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    let initial_event_count = workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Calendar;
        workspace.calendar_mode = DesktopCalendarMode::Day;
        workspace.dismiss_overlay(|overlay| matches!(overlay, Overlay::EventCreate { .. }));
        cx.notify();
        workspace.calendar_events.len()
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-calendar-page");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.focus_command_bar(&FocusCommandBar, window, cx);
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.command_bar_visible());
        assert!(!workspace.event_create_visible());
        assert_eq!(workspace.calendar_events.len(), initial_event_count);
    });
    assert_rendered_bounds(cx, "desktop-command-bar");
    assert_no_rendered_bounds(cx, "desktop-event-create-dialog");
}

#[gpui::test]
fn desktop_compact_layout_should_use_drawers_without_collapsing_main_content(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    // Below web's `sm` (640px) the sidebar, right panel and task detail are
    // all drawers; `breakpoint_tests` covers where each one docks.
    cx.simulate_resize(gpui::size(gpui::px(600.0), gpui::px(700.0)));

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Chat;
        workspace.sidebar_visible = true;
        workspace.compact_sidebar_open = false;
        workspace.tasks_panel_visible = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-composer");
    assert_no_rendered_bounds(cx, "desktop-workspace-sidebar");

    // Compact: the drag strip carries the sidebar toggle above the chat.
    let sidebar_toggle = rendered_bounds(cx, "desktop-sidebar-toggle");
    #[cfg(target_os = "macos")]
    assert_eq!(
        sidebar_toggle.left() - rendered_bounds(cx, "desktop-workspace-navigation").left(),
        gpui::px(88.0),
    );
    let composer = rendered_bounds(cx, "desktop-composer");
    assert!(
        f32::from(sidebar_toggle.origin.y + sidebar_toggle.size.height)
            <= f32::from(composer.origin.y),
        "compact strip should sit above the chat"
    );

    click_debug_selector(cx, "desktop-sidebar-toggle");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-compact-sidebar-backdrop");
    assert_rendered_bounds(cx, "desktop-compact-sidebar-drawer");
    assert_rendered_bounds(cx, "desktop-workspace-sidebar");

    click_debug_selector(cx, "desktop-compact-sidebar-backdrop");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-compact-sidebar-drawer");
    assert_rendered_bounds(cx, "desktop-composer");

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.tasks_panel_visible = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-compact-tasks-panel");
    assert_rendered_bounds(cx, "desktop-composer");

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Tasks;
        workspace.tasks_panel_visible = false;
        workspace.projects = vec![DesktopProject {
            id: "project-1".to_string(),
            name: "Alpha".to_string(),
        }];
        workspace.selected_project_id = Some("project-1".to_string());
        workspace.work_items = vec![DesktopWorkItem {
            source: None,
            id: "task-1".to_string(),
            project_id: Some("project-1".to_string()),
            title: "Compact detail".to_string(),
            description: None,
            status: DesktopWorkItemStatus::Todo,
            priority: DesktopPriority::None,
            due_date: None,
            planning: WorkItemPlanning::default(),
            updated_at: EpochMs::UNIX_EPOCH,
        }];
        workspace.selected_work_item_id = Some("task-1".to_string());
        workspace.compact_sidebar_open = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, task_row_debug_selector("task-1"));
    assert_rendered_bounds(cx, "desktop-compact-task-detail");
    assert_rendered_bounds(cx, "desktop-task-detail");
    assert_no_rendered_bounds(cx, "desktop-project-sidebar");

    click_debug_selector(cx, "desktop-sidebar-toggle");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-compact-sidebar-drawer");
    assert_rendered_bounds(cx, "desktop-workspace-sidebar");
}

#[gpui::test]
fn desktop_command_bar_filter_click_should_open_settings_like_web(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.focus_command_bar(&FocusCommandBar, window, cx);
        workspace.command_input.update(cx, |input, cx| {
            input.set_value("settings", window, cx);
        });
        cx.notify();
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(workspace.command_bar_visible());
        assert!(!workspace.settings_visible());
        assert_eq!(
            workspace.command_input.read(cx).value().as_ref(),
            "settings"
        );
    });
    assert_rendered_bounds(cx, "desktop-command-bar");
    assert_rendered_bounds(cx, "desktop-command-action-settings");

    click_debug_selector(cx, "desktop-command-action-settings");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(!workspace.command_bar_visible());
        assert!(workspace.settings_visible());
    });
    assert_rendered_bounds(cx, "desktop-settings-dialog");
    click_debug_selector(cx, "desktop-settings-nav-projects");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-settings-row-project-start-folder");
}

#[gpui::test]
fn desktop_command_bar_actions_should_match_web_flow(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Chat;
        workspace.sidebar_visible = true;
        cx.notify();
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.focus_command_bar(&FocusCommandBar, window, cx);
    });
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-command-bar");
    assert_rendered_bounds(cx, "desktop-command-action-nav-tasks");
    click_debug_selector(cx, "desktop-command-action-nav-tasks");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::Tasks);
        assert!(!workspace.command_bar_visible());
    });

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.focus_command_bar(&FocusCommandBar, window, cx);
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-action-nav-calendar");
    click_debug_selector(cx, "desktop-command-action-nav-calendar");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::Calendar);
        assert!(!workspace.command_bar_visible());
    });

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.focus_command_bar(&FocusCommandBar, window, cx);
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-action-nav-chat");
    click_debug_selector(cx, "desktop-command-action-nav-chat");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::Chat);
        assert!(!workspace.command_bar_visible());
    });

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.focus_command_bar(&FocusCommandBar, window, cx);
    });
    cx.run_until_parked();
    cx.simulate_input("project folder");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-action-open-project");
    click_debug_selector(cx, "desktop-command-action-open-project");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(!workspace.command_bar_visible());
        assert!(workspace.project_picker_visible());
    });
    assert_rendered_bounds(cx, "desktop-project-picker-dialog");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.close_transient_surfaces();
        workspace.focus_command_bar(&FocusCommandBar, window, cx);
    });
    cx.run_until_parked();
    // The list scrolls past 320px now; filter first, like a user would.
    cx.simulate_input("new task");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-action-new-task");
    click_debug_selector(cx, "desktop-command-action-new-task");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.active_view, AppView::Tasks);
        assert!(!workspace.command_bar_visible());
        assert!(workspace.task_create_visible());
    });
    assert_rendered_bounds(cx, "desktop-task-create-dialog");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.close_transient_surfaces();
        workspace.sidebar_visible = true;
        workspace.focus_command_bar(&FocusCommandBar, window, cx);
        workspace.command_input.update(cx, |input, cx| {
            input.set_value("sidebar", window, cx);
        });
        cx.notify();
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-action-toggle-sidebar");
    click_debug_selector(cx, "desktop-command-action-toggle-sidebar");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(!workspace.command_bar_visible());
        assert!(!workspace.sidebar_visible);
    });
}

#[gpui::test]
fn desktop_palette_picker_back_restores_search_and_focus(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(px(640.0), px(480.0)));
    let threads_before = workspace.read_with(cx, |workspace, _| workspace.threads.len());

    cx.simulate_keystrokes("cmd-k");
    cx.run_until_parked();
    cx.simulate_input("new project");
    cx.run_until_parked();
    let palette_footer = rendered_bounds(cx, "desktop-palette-footer");
    click_debug_selector(cx, "desktop-command-action-open-project");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-command-bar");
    assert_rendered_bounds(cx, "desktop-project-picker-dialog");
    assert_eq!(
        rendered_bounds(cx, "desktop-palette-footer").size,
        palette_footer.size
    );
    assert!(workspace.read_with(cx, |workspace, _| workspace
        .blur_scrim
        .clear_bounds()
        .is_none()));
    click_debug_selector(cx, "desktop-project-cancel");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-action-open-project");
    workspace.update_in(cx, |workspace, window, cx| {
        assert_eq!(workspace.command_query(cx), "new project");
        assert!(workspace.command_input.focus_handle(cx).is_focused(window));
        workspace.command_input.update(cx, |input, cx| {
            input.set_value("new thread", window, cx);
        });
    });
    cx.run_until_parked();

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-project-none");
    assert_eq!(
        rendered_bounds(cx, "desktop-palette-footer").size,
        palette_footer.size
    );
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.threads.len()),
        threads_before
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-action-new-thread");
    workspace.update_in(cx, |workspace, window, cx| {
        assert_eq!(workspace.command_query(cx), "new thread");
        assert!(workspace.command_input.focus_handle(cx).is_focused(window));
    });

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("up");
    press_key(cx, "enter");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-project-picker-dialog");
    assert_no_rendered_bounds(cx, "desktop-command-bar");
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.threads.len(), threads_before + 1);
        assert!(workspace.active_thread().unwrap().project_name.is_empty());
    });
}

#[gpui::test]
fn desktop_new_project_and_thread_search_and_dismiss_on_backdrop(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(px(640.0), px(480.0)));
    let projects = bruhs_os::temp::Builder::new()
        .prefix("bruhs-picker-fixture")
        .tempdir_in(home_dir_path().expect("home directory"))
        .expect("project fixtures");
    let project_path = |name| {
        let path = projects.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::canonicalize(path)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    let design_path = project_path("brand");
    let api_path = project_path("service");
    let design_row = leaked_debug_selector(format!(
        "desktop-project-recent-{}",
        super::element_key(&design_path)
    ));
    let api_row = leaked_debug_selector(format!(
        "desktop-project-recent-{}",
        super::element_key(&api_path)
    ));
    let threads_before = workspace.update_in(cx, |workspace, window, cx| {
        workspace.recent_projects = vec![
            DesktopProjectLocation {
                name: "Design".into(),
                path: design_path.clone(),
            },
            DesktopProjectLocation {
                name: "API".into(),
                path: api_path.clone(),
            },
        ];
        workspace
            .sidebar_search
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
        workspace.threads.len()
    });
    cx.run_until_parked();

    for (command, action, query, shown, hidden) in [
        (
            "new project",
            "desktop-command-action-open-project",
            "DESIGN",
            design_row,
            api_row,
        ),
        (
            "new thread",
            "desktop-command-action-new-thread",
            "fixture SERVICE",
            api_row,
            design_row,
        ),
    ] {
        cx.simulate_keystrokes("cmd-k");
        cx.run_until_parked();
        cx.simulate_input(command);
        cx.run_until_parked();
        click_debug_selector(cx, action);
        cx.run_until_parked();
        assert_rendered_bounds(cx, "desktop-project-picker-search");
        assert_rendered_bounds(cx, "desktop-project-local");
        cx.simulate_input(query);
        cx.run_until_parked();
        assert_rendered_bounds(cx, shown);
        assert_no_rendered_bounds(cx, hidden);

        cx.simulate_input(" missing");
        cx.run_until_parked();
        assert_rendered_bounds(cx, "desktop-project-picker-no-matches");
        assert_no_rendered_bounds(cx, shown);
        click_debug_selector(cx, "desktop-project-picker-search");
        cx.run_until_parked();
        assert_rendered_bounds(cx, "desktop-project-picker-dialog");

        let backdrop = rendered_bounds(cx, "desktop-project-picker-overlay");
        cx.simulate_click(
            backdrop.origin + gpui::point(px(8.), px(8.)),
            gpui::Modifiers::default(),
        );
        cx.run_until_parked();
        assert_no_rendered_bounds(cx, "desktop-project-picker-dialog");
        assert_no_rendered_bounds(cx, "desktop-command-bar");
        workspace.update_in(cx, |workspace, window, cx| {
            assert_eq!(workspace.threads.len(), threads_before);
            assert!(workspace.sidebar_search.focus_handle(cx).is_focused(window));
        });
    }

    click_debug_selector(cx, "desktop-sidebar-new-thread");
    cx.run_until_parked();
    cx.simulate_input("bruhs-picker-fixture");
    cx.run_until_parked();
    assert_rendered_bounds(cx, design_row);
    assert_rendered_bounds(cx, api_row);
    cx.simulate_keystrokes("down");
    press_key(cx, "enter");
    assert_no_rendered_bounds(cx, "desktop-project-picker-dialog");
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.threads.len(), threads_before + 1);
        assert_eq!(workspace.active_thread().unwrap().project_path, api_path);
    });
}

#[gpui::test]
fn desktop_palette_child_dialogs_and_servers_return_to_search(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(px(640.0), px(480.0)));
    cx.simulate_keystrokes("cmd-k");
    cx.run_until_parked();

    for (query, action, back) in [
        (
            "import thread",
            "desktop-command-action-import-thread",
            "desktop-import-back",
        ),
        (
            "move in",
            "desktop-command-action-move-in",
            "desktop-move-in-back",
        ),
        (
            "local server",
            "desktop-command-action-local-servers",
            "desktop-local-servers-back",
        ),
    ] {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace
                .command_input
                .update(cx, |input, cx| input.set_value(query, window, cx));
        });
        cx.run_until_parked();
        click_debug_selector(cx, action);
        cx.run_until_parked();
        assert_rendered_bounds(cx, back);
        assert!(workspace.read_with(cx, |workspace, _| workspace
            .blur_scrim
            .clear_bounds()
            .is_none()));
        match back {
            "desktop-import-back" => cx.simulate_keystrokes("escape"),
            "desktop-move-in-back" => click_debug_selector(cx, back),
            _ => {
                cx.simulate_input("filtered server");
                workspace.update_in(cx, |workspace, window, cx| {
                    workspace.palette_back_focus.focus(window, cx);
                });
                press_key(cx, "enter");
            }
        }
        cx.run_until_parked();
        assert_rendered_bounds(cx, action);
        assert_no_rendered_bounds(cx, back);
        workspace.update_in(cx, |workspace, window, cx| {
            assert_eq!(workspace.command_query(cx), query);
            assert!(workspace.command_input.focus_handle(cx).is_focused(window));
        });
    }

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_local_servers(&OpenLocalServers, window, cx);
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-command-mode");
    assert_no_rendered_bounds(cx, "desktop-local-servers-back");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-command-bar");
}

#[gpui::test]
fn desktop_project_sidebar_create_select_and_delete_should_match_web_flow(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Tasks;
        workspace.sidebar_visible = true;
        workspace.projects.clear();
        workspace.work_items.clear();
        workspace.selected_project_id = None;
        workspace.selected_work_item_id = None;
        workspace
            .dismiss_overlay(|overlay| matches!(overlay, Overlay::ProjectDeleteConfirm { .. }));
        cx.notify();
    });
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-project-sidebar");
    assert_rendered_bounds(cx, "desktop-project-all");
    assert_rendered_bounds(cx, "desktop-project-new");

    click_debug_selector(cx, "desktop-project-new");
    cx.run_until_parked();

    let empty_project_id = workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.projects.len(), 1);
        let project = workspace
            .projects
            .first()
            .expect("new project should be appended");
        assert_eq!(project.name, "Project 1");
        assert_eq!(
            workspace.selected_project_id.as_deref(),
            Some(project.id.as_str())
        );
        project.id.clone()
    });

    let empty_row_selector = project_row_debug_selector(&empty_project_id);
    assert_rendered_bounds(cx, empty_row_selector);
    hover_debug_selector(cx, empty_row_selector);
    cx.run_until_parked();
    click_debug_selector(cx, project_delete_debug_selector(&empty_project_id));
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.projects.is_empty());
        assert!(workspace.work_items.is_empty());
        assert!(workspace.selected_project_id.is_none());
        assert!(workspace.project_delete_confirm_id().is_none());
    });

    click_debug_selector(cx, "desktop-project-new");
    cx.run_until_parked();

    let guarded_project_id = workspace.update_in(cx, |workspace, _window, cx| {
        let project_id = workspace
            .selected_project_id
            .clone()
            .expect("new project should be selected");
        workspace.work_items.push(DesktopWorkItem {
            source: None,
            id: "task-1".to_string(),
            project_id: Some(project_id.clone()),
            title: "Scoped task".to_string(),
            description: None,
            status: DesktopWorkItemStatus::Todo,
            priority: DesktopPriority::Medium,
            due_date: None,
            planning: WorkItemPlanning::default(),
            updated_at: EpochMs::UNIX_EPOCH,
        });
        workspace.selected_work_item_id = None;
        cx.notify();
        project_id
    });
    cx.run_until_parked();

    let guarded_row_selector = project_row_debug_selector(&guarded_project_id);
    hover_debug_selector(cx, guarded_row_selector);
    cx.run_until_parked();
    click_debug_selector(cx, project_delete_debug_selector(&guarded_project_id));
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, window, _cx| {
        assert_eq!(
            workspace.project_delete_confirm_id(),
            Some(guarded_project_id.as_str())
        );
        assert_eq!(workspace.projects.len(), 1);
        assert_eq!(workspace.work_items.len(), 1);
        assert!(workspace
            .modal_start_focus_handle
            .contains_focused(window, _cx));
    });
    assert_rendered_bounds(cx, "desktop-project-delete-dialog");
    assert_rendered_bounds(cx, "desktop-project-delete-prompt");
    assert_rendered_bounds(cx, "desktop-project-delete-cancel");
    assert_rendered_bounds(cx, "desktop-project-delete-confirm");

    click_debug_selector(cx, "desktop-project-delete-cancel");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.project_delete_confirm_id().is_none());
        assert_eq!(workspace.projects.len(), 1);
        assert_eq!(workspace.work_items.len(), 1);
        assert_eq!(
            workspace.selected_project_id.as_deref(),
            Some(guarded_project_id.as_str())
        );
        assert!(workspace.selected_work_item_id.is_none());
    });

    hover_debug_selector(cx, guarded_row_selector);
    cx.run_until_parked();
    click_debug_selector(cx, project_delete_debug_selector(&guarded_project_id));
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-project-delete-confirm");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.project_delete_confirm_id().is_none());
        assert!(workspace
            .projects
            .iter()
            .all(|project| project.id != guarded_project_id));
        assert!(workspace
            .work_items
            .iter()
            .all(|item| item.project_id.as_deref() != Some(guarded_project_id.as_str())));
        assert!(workspace.selected_project_id.is_none());
        assert!(workspace.selected_work_item_id.is_none());
    });
}

#[gpui::test]
fn desktop_task_detail_edit_select_close_and_delete_should_match_web_flow(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Tasks;
        workspace.sidebar_visible = true;
        workspace.projects = vec![
            DesktopProject {
                id: "project-1".to_string(),
                name: "Alpha".to_string(),
            },
            DesktopProject {
                id: "project-2".to_string(),
                name: "Beta".to_string(),
            },
        ];
        workspace.work_items = vec![DesktopWorkItem {
            source: None,
            id: "task-1".to_string(),
            project_id: Some("project-1".to_string()),
            title: "Original task".to_string(),
            description: Some("Original description".to_string()),
            status: DesktopWorkItemStatus::Todo,
            priority: DesktopPriority::Low,
            due_date: Some("2026-05-06".to_string()),
            planning: WorkItemPlanning::default(),
            updated_at: EpochMs::UNIX_EPOCH,
        }];
        workspace.selected_project_id = None;
        workspace.selected_work_item_id = None;
        workspace.task_detail_menu_open = None;
        cx.notify();
    });
    cx.run_until_parked();

    let row_selector = task_row_debug_selector("task-1");
    assert_rendered_bounds(cx, row_selector);
    click_debug_selector(cx, row_selector);
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, cx| {
        assert_eq!(workspace.selected_work_item_id.as_deref(), Some("task-1"));
        assert_eq!(
            workspace.task_detail_title_input.read(cx).value().as_ref(),
            "Original task"
        );
        assert_eq!(
            workspace
                .task_detail_description_input
                .read(cx)
                .value()
                .as_ref(),
            "Original description"
        );
        assert_eq!(
            workspace.task_detail_due_input.read(cx).value().as_ref(),
            "2026-05-06"
        );
    });
    assert_rendered_bounds(cx, "desktop-task-detail");
    assert_rendered_bounds(cx, "desktop-task-detail-title-input");
    assert_rendered_bounds(cx, "desktop-task-detail-description-input");
    assert_rendered_bounds(cx, "desktop-task-detail-due-picker");
    assert_rendered_bounds(cx, "desktop-task-detail-select-project");
    assert_rendered_bounds(cx, "desktop-task-detail-select-status");
    assert_rendered_bounds(cx, "desktop-task-detail-select-priority");

    click_debug_selector(cx, "desktop-task-detail-title-input");
    cx.simulate_keystrokes("secondary-a backspace");
    cx.simulate_input("Updated task");
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-task-detail-description-input");
    cx.simulate_keystrokes("secondary-a backspace");
    cx.simulate_input("Updated description");
    cx.run_until_parked();

    // The due date is a picker now (web `DatePicker`): open it on the
    // value's month and click the 7th.
    click_debug_selector(cx, "desktop-task-detail-due-picker");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-date-picker-popover");
    click_debug_selector(cx, "desktop-date-picker-day-2026-05-07");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-date-picker-popover");

    workspace.update_in(cx, |workspace, _window, _cx| {
        let item = workspace
            .work_items
            .iter()
            .find(|item| item.id == "task-1")
            .expect("task should still exist");
        assert_eq!(item.title, "Updated task");
        assert_eq!(item.description.as_deref(), Some("Updated description"));
        assert_eq!(item.due_date.as_deref(), Some("2026-05-07"));
        assert!(item.updated_at > EpochMs::UNIX_EPOCH);
    });

    click_debug_selector(cx, "desktop-task-detail-status-chip-done");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        let item = workspace
            .work_items
            .iter()
            .find(|item| item.id == "task-1")
            .expect("task should still exist");
        assert_eq!(item.status, DesktopWorkItemStatus::Done);
    });

    click_debug_selector(cx, "desktop-task-detail-select-project");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-task-detail-menu-project");
    click_debug_selector(cx, task_detail_project_option_debug_selector("project-2"));
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-task-detail-select-status");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-task-detail-status-option-canceled");
    click_debug_selector(cx, "desktop-task-detail-status-option-canceled");
    cx.run_until_parked();

    click_debug_selector(cx, "desktop-task-detail-select-priority");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-task-detail-priority-option-high");
    click_debug_selector(cx, "desktop-task-detail-priority-option-high");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.task_detail_menu_open, None);
        let item = workspace
            .work_items
            .iter()
            .find(|item| item.id == "task-1")
            .expect("task should still exist");
        assert_eq!(item.project_id.as_deref(), Some("project-2"));
        assert_eq!(item.status, DesktopWorkItemStatus::Canceled);
        assert_eq!(item.priority, DesktopPriority::High);
    });

    click_debug_selector(cx, "desktop-task-detail-close");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.selected_work_item_id, None);
        assert_eq!(workspace.task_detail_menu_open, None);
        assert_eq!(workspace.work_items.len(), 1);
    });

    click_debug_selector(cx, row_selector);
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-task-detail-delete");
    click_debug_selector(cx, "desktop-task-detail-delete");
    cx.run_until_parked();
    // Web: Delete task asks first (PM-29).
    assert_rendered_bounds(cx, "desktop-task-delete-dialog");
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert_eq!(workspace.work_items.len(), 1);
    });
    click_debug_selector(cx, "desktop-task-delete-confirm");
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.work_items.is_empty());
        assert_eq!(workspace.selected_work_item_id, None);
        assert_eq!(workspace.task_detail_menu_open, None);
    });
    assert_no_rendered_bounds(cx, "desktop-task-delete-dialog");
}

#[gpui::test]
fn desktop_task_board_drop_handler_should_match_web_status_move_flow(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });

    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    cx.simulate_resize(gpui::size(gpui::px(1100.0), gpui::px(760.0)));

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Tasks;
        workspace.sidebar_visible = true;
        workspace.task_view_mode = DesktopTaskViewMode::Board;
        workspace.projects = vec![DesktopProject {
            id: "project-1".to_string(),
            name: "Alpha".to_string(),
        }];
        workspace.selected_project_id = Some("project-1".to_string());
        workspace.work_items = vec![DesktopWorkItem {
            source: None,
            id: "task-1".to_string(),
            project_id: Some("project-1".to_string()),
            title: "Drag me".to_string(),
            description: None,
            status: DesktopWorkItemStatus::Todo,
            priority: DesktopPriority::High,
            due_date: None,
            planning: WorkItemPlanning::default(),
            updated_at: EpochMs::UNIX_EPOCH,
        }];
        workspace.selected_work_item_id = None;
        cx.notify();
    });
    cx.run_until_parked();

    assert_rendered_bounds(cx, "desktop-task-board");
    let card_selector = task_card_debug_selector("task-1");
    let todo_selector = task_board_column_debug_selector(DesktopWorkItemStatus::Todo);
    let done_selector = task_board_column_debug_selector(DesktopWorkItemStatus::Done);
    assert_rendered_bounds(cx, card_selector);
    assert_rendered_bounds(cx, todo_selector);
    assert_rendered_bounds(cx, done_selector);
    let todo_bounds = cx
        .debug_bounds(todo_selector)
        .expect("todo column should have rendered bounds");
    let card_center = cx
        .debug_bounds(card_selector)
        .expect("todo card should have rendered bounds")
        .center();
    assert!(todo_bounds.contains(&card_center));

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.update_work_item_status("task-1", DesktopWorkItemStatus::Done, cx);
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, _cx| {
        let item = workspace
            .work_items
            .iter()
            .find(|item| item.id == "task-1")
            .expect("dragged task should still exist");
        assert_eq!(item.status, DesktopWorkItemStatus::Done);
        assert!(item.updated_at > EpochMs::UNIX_EPOCH);
        assert!(workspace.selected_work_item_id.is_none());
        assert!(workspace.task_detail_menu_open.is_none());
    });
    assert_rendered_bounds(cx, card_selector);
    let done_bounds = cx
        .debug_bounds(done_selector)
        .expect("done column should have rendered bounds");
    let card_center = cx
        .debug_bounds(card_selector)
        .expect("done card should have rendered bounds")
        .center();
    assert!(done_bounds.contains(&card_center));
}

fn assert_provider_logo_bounds(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} should be rendered"));
    assert_eq!(f32::from(bounds.size.width), assets::PROVIDER_LOGO_SIZE_PX);
    assert_eq!(f32::from(bounds.size.height), assets::PROVIDER_LOGO_SIZE_PX);
}

fn click_debug_selector(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = rendered_bounds(cx, selector);
    cx.simulate_click(bounds.center(), gpui::Modifiers::default());
}

pub(super) fn click_prompt_button(cx: &mut gpui::VisualTestContext, index: usize) {
    cx.run_until_parked();
    click_debug_selector(
        cx,
        ["bruhs-prompt-button-0", "bruhs-prompt-button-1"][index],
    );
}

fn double_click_debug_selector(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = rendered_bounds(cx, selector);
    let position = bounds.center();
    cx.simulate_event(gpui::MouseDownEvent {
        position,
        modifiers: gpui::Modifiers::default(),
        button: gpui::MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        position,
        modifiers: gpui::Modifiers::default(),
        button: gpui::MouseButton::Left,
        click_count: 2,
    });
}

/// A click on an event opens its card; the card's Edit opens the dialog.
pub(super) fn edit_from_calendar_card(cx: &mut gpui::VisualTestContext) {
    assert_rendered_bounds(cx, "desktop-calendar-event-card");
    click_debug_selector(cx, "desktop-calendar-card-edit");
    cx.run_until_parked();
}

/// A click on the grid drafts an event; More options opens the dialog.
pub(super) fn more_options_from_calendar_composer(cx: &mut gpui::VisualTestContext) {
    assert_rendered_bounds(cx, "desktop-calendar-composer");
    click_debug_selector(cx, "desktop-calendar-composer-more");
    cx.run_until_parked();
}

fn hover_debug_selector(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = rendered_bounds(cx, selector);
    cx.simulate_mouse_move(bounds.center(), None, gpui::Modifiers::default());
}

fn rendered_bounds(
    cx: &mut gpui::VisualTestContext,
    selector: &'static str,
) -> gpui::Bounds<gpui::Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} should be rendered"))
}

fn assert_rendered_bounds(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    let _ = rendered_bounds(cx, selector);
}

fn assert_no_rendered_bounds(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    assert!(
        cx.debug_bounds(selector).is_none(),
        "{selector} should not be rendered"
    );
}

fn project_row_debug_selector(project_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-project-row-{}",
        super::element_key(project_id)
    ))
}

fn project_delete_debug_selector(project_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-project-delete-{}",
        super::element_key(project_id)
    ))
}

fn project_dir_debug_selector(project_path: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-project-dir-{}",
        super::element_key(project_path)
    ))
}

fn task_row_debug_selector(item_id: &str) -> &'static str {
    leaked_debug_selector(format!("desktop-task-row-{}", super::element_key(item_id)))
}

fn task_card_debug_selector(item_id: &str) -> &'static str {
    leaked_debug_selector(format!("desktop-task-card-{}", super::element_key(item_id)))
}

fn task_board_column_debug_selector(status: DesktopWorkItemStatus) -> &'static str {
    leaked_debug_selector(format!("desktop-task-board-column-{}", status.as_str()))
}

fn calendar_event_pill_debug_selector(event_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-calendar-event-pill-{}",
        super::element_key(event_id)
    ))
}

fn calendar_task_pill_debug_selector(task_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-calendar-task-pill-{}",
        super::element_key(task_id)
    ))
}

fn calendar_timegrid_event_debug_selector(event_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-calendar-time-event-{}",
        super::element_key(event_id)
    ))
}

fn calendar_timegrid_event_resize_debug_selector(event_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-calendar-time-event-resize-{}",
        super::element_key(event_id)
    ))
}

fn background_task_row_debug_selector(task_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-background-task-row-{}",
        super::element_key(task_id)
    ))
}

fn background_task_expand_debug_selector(task_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-background-task-expand-{}",
        super::element_key(task_id)
    ))
}

fn background_task_dismiss_debug_selector(task_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-background-task-dismiss-{}",
        super::element_key(task_id)
    ))
}

fn background_task_log_debug_selector(task_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-background-task-log-{}",
        super::element_key(task_id)
    ))
}

fn task_detail_project_option_debug_selector(project_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-task-detail-project-option-{}",
        super::element_key(project_id)
    ))
}

fn thread_row_debug_selector(thread_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-thread-row-{}",
        super::element_key(thread_id)
    ))
}

fn thread_actions_debug_selector(thread_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-thread-actions-{}",
        super::element_key(thread_id)
    ))
}

fn thread_delete_debug_selector(thread_id: &str) -> &'static str {
    leaked_debug_selector(format!(
        "desktop-thread-delete-{}",
        super::element_key(thread_id)
    ))
}

fn leaked_debug_selector(selector: String) -> &'static str {
    Box::leak(selector.into_boxed_str())
}

#[derive(Clone, Copy)]
enum TestAuthState {
    Unauthenticated,
}

fn set_model_for_visual_test(
    workspace: &Entity<Workspace>,
    cx: &mut gpui::VisualTestContext,
    model_id: &'static str,
    auth_state: TestAuthState,
) {
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.current_model = model_id.to_string();
        let chats = workspace
            .threads
            .iter()
            .map(|thread| thread.chat.clone())
            .collect::<Vec<_>>();
        for chat in chats {
            chat.update(cx, |chat, cx| {
                chat.model_id = model_id.to_string();
                match auth_state {
                    TestAuthState::Unauthenticated => chat.force_unauthenticated_for_test(cx),
                }
            });
        }
        cx.notify();
    });
}

fn work_item(id: &str, status: DesktopWorkItemStatus) -> DesktopWorkItem {
    DesktopWorkItem {
        source: None,
        id: id.to_string(),
        project_id: None,
        title: id.to_string(),
        description: None,
        status,
        priority: DesktopPriority::Medium,
        due_date: None,
        planning: WorkItemPlanning::default(),
        updated_at: EpochMs::UNIX_EPOCH,
    }
}

fn persisted_thread(id: &str, model_id: &str, permission_mode: PermissionMode) -> PersistedThread {
    PersistedThread {
        model_options: Default::default(),
        kiro_choices: Default::default(),
        id: id.to_string(),
        title: "Thread".to_string(),
        project_name: String::new(),
        project_path: None,
        model_id: model_id.to_string(),
        permission_mode,
        project_permission_override: false,
        messages: Vec::new(),
        updated_at_ms: EpochMs::UNIX_EPOCH,
        pinned: false,
        settled: false,
        settled_at_ms: None,
        idle_settle_resumed_at: None,
        cleanup_busy: false,
        pin_rank: None,
        active_rank: None,
        snoozed_until_ms: None,
        branch: None,
        prompt_queue: Vec::new(),
        fresh_session: false,
        session_id: None,
        session_provider: None,
        import_context: None,
        import_key: None,
        fork: None,
        goal: None,
        worktree_path: None,
        project_settings_root: None,
        effort: None,
        run_locked: false,
        draft_placement: None,
        role: None,
        instructions_stamp: None,
    }
}

#[test]
#[cfg(unix)]
fn desktop_state_and_backup_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!(
        "bruhs-desktop-private-state-{}",
        bruhs_models::Uuid::new_v4()
    ));
    let path = dir.join("desktop-state.json");
    write_desktop_state_atomically(&path, &PersistedWorkspaceState::default(), 1).unwrap();
    write_desktop_state_atomically(&path, &PersistedWorkspaceState::default(), 2).unwrap();
    for file in [&path, &desktop_state_backup_path(&path)] {
        assert_eq!(
            fs::metadata(file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn desktop_state_write_preserves_crash_leftovers() {
    let dir = std::env::temp_dir().join(format!(
        "bruhs-desktop-stale-temp-{}",
        bruhs_models::Uuid::new_v4()
    ));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("desktop-state.json");
    let orphan = dir.join(".desktop-state.json.1.tmp");
    fs::write(&orphan, "recoverable orphan").unwrap();
    write_desktop_state_atomically(&path, &PersistedWorkspaceState::default(), 1).unwrap();
    assert_eq!(fs::read_to_string(&orphan).unwrap(), "recoverable orphan");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn independent_native_writers_cannot_replace_a_newer_workspace() {
    use super::{save_desktop_state, AtomicOrdering, PersistenceCoordinator};
    let dir = std::env::temp_dir().join(format!(
        "bruhs-native-conflict-{}",
        bruhs_models::Uuid::new_v4()
    ));
    let path = dir.join("state.json");
    let first = std::sync::Arc::new(PersistenceCoordinator::default());
    let stale = std::sync::Arc::new(PersistenceCoordinator::default());
    first.latest_generation.store(1, AtomicOrdering::Release);
    stale.latest_generation.store(1, AtomicOrdering::Release);
    save_desktop_state(
        Some(path.clone()),
        PersistedWorkspaceState {
            current_model: Some("newer-state".into()),
            ..Default::default()
        },
        first,
        1,
    )
    .unwrap();
    let result = save_desktop_state(
        Some(path.clone()),
        PersistedWorkspaceState {
            current_model: Some("stale-state".into()),
            ..Default::default()
        },
        stale,
        1,
    );
    assert!(result.is_err(), "a separate stale writer must fail closed");
    assert_eq!(
        load_desktop_state_from_path(&path)
            .unwrap()
            .unwrap()
            .current_model
            .as_deref(),
        Some("newer-state")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn desktop_state_writes_should_be_atomic_and_keep_one_backup() {
    let dir = std::env::temp_dir().join(format!(
        "bruhs-desktop-persistence-{}",
        bruhs_models::Uuid::new_v4()
    ));
    let path = dir.join("desktop-state.json");
    let first = PersistedWorkspaceState {
        current_model: Some("first-model".to_string()),
        ..PersistedWorkspaceState::default()
    };
    let second = PersistedWorkspaceState {
        current_model: Some("second-model".to_string()),
        ..PersistedWorkspaceState::default()
    };

    write_desktop_state_atomically(&path, &first, 1).expect("first state should write atomically");
    write_desktop_state_atomically(&path, &second, 2)
        .expect("second state should replace the first atomically");

    let current = load_desktop_state_from_path(&path)
        .expect("current state should parse")
        .expect("current state should exist");
    let backup = load_desktop_state_from_path(&desktop_state_backup_path(&path))
        .expect("backup state should parse")
        .expect("backup state should exist");
    assert_eq!(current.current_model.as_deref(), Some("second-model"));
    assert_eq!(backup.current_model.as_deref(), Some("first-model"));
    assert!(
        fs::read_dir(&dir)
            .expect("persistence directory should be readable")
            .all(|entry| !entry
                .expect("persistence entry should be readable")
                .file_name()
                .to_string_lossy()
                .ends_with(".tmp")),
        "successful atomic writes should not leave temporary files"
    );

    fs::remove_dir_all(dir).expect("persistence test directory should be removable");
}

#[test]
fn desktop_state_load_should_recover_from_valid_backup() {
    let dir = std::env::temp_dir().join(format!(
        "bruhs-desktop-recovery-{}",
        bruhs_models::Uuid::new_v4()
    ));
    let path = dir.join("desktop-state.json");
    let first = PersistedWorkspaceState {
        current_model: Some("recoverable-model".to_string()),
        ..PersistedWorkspaceState::default()
    };
    let second = PersistedWorkspaceState {
        current_model: Some("newer-model".to_string()),
        ..PersistedWorkspaceState::default()
    };
    write_desktop_state_atomically(&path, &first, 1).expect("first state should write atomically");
    write_desktop_state_atomically(&path, &second, 2).expect("second state should create a backup");
    fs::write(&path, "{ invalid json")
        .expect("current state should be corruptible for recovery test");

    let (recovered, warning, _) = load_desktop_state_with_backup(&path);
    assert_eq!(
        recovered
            .expect("backup should recover state")
            .current_model
            .as_deref(),
        Some("recoverable-model")
    );
    assert!(
        warning
            .as_deref()
            .is_some_and(|warning| warning.contains("Recovered the previous state")),
        "recovery should return a visible warning"
    );

    fs::remove_dir_all(dir).expect("recovery test directory should be removable");
}

#[test]
fn command_actions_should_match_web_reference() {
    assert_eq!(COMMAND_BAR_INPUT_PLACEHOLDER, "What do you need?");
    assert_eq!(COMMAND_BAR_BODY_FONT_FAMILY, "Monaspace Neon");
    assert_eq!(COMMAND_BAR_LABEL_FONT_FAMILY, "Monaspace Argon");
    assert_eq!(COMMAND_BAR_INPUT_TEXT_SIZE_PX, 13.0);
    assert_eq!(COMMAND_BAR_INPUT_X_PADDING_PX, 16.0);
    assert_eq!(COMMAND_BAR_INPUT_Y_PADDING_PX, 12.0);
    assert_eq!(COMMAND_BAR_OVERLAY_OPACITY, 0.70);
    assert_eq!(COMMAND_BAR_LIST_MAX_HEIGHT_PX, 576.0);
    assert_eq!(COMMAND_BAR_LIST_X_PADDING_PX, 8.0);
    assert_eq!(COMMAND_BAR_LIST_Y_PADDING_PX, 8.0);
    assert_eq!(COMMAND_BAR_EMPTY_X_PADDING_PX, 16.0);
    assert_eq!(COMMAND_BAR_EMPTY_Y_PADDING_PX, 32.0);
    assert_eq!(COMMAND_BAR_ACTION_RADIUS_PX, 8.0);
    assert_eq!(COMMAND_BAR_ACTION_TEXT_SIZE_PX, 12.0);
    assert_eq!(COMMAND_BAR_ACTION_X_PADDING_PX, 12.0);
    assert_eq!(COMMAND_BAR_ACTION_Y_PADDING_PX, 8.0);
    // The chosen row takes `theme::selection()` and hover `theme::fill_hover()`.
    assert_eq!(COMMAND_BAR_GROUP_TEXT_SIZE_PX, 12.0);
    assert_eq!(COMMAND_BAR_GROUP_X_PADDING_PX, 12.0);
    assert_eq!(COMMAND_BAR_GROUP_BOTTOM_PADDING_PX, 4.0);
    assert_eq!(COMMAND_BAR_GROUP_TOP_PADDING_PX, 12.0);
    assert_eq!(COMMAND_BAR_FOOTER_TEXT_SIZE_PX, 12.0);
    assert_eq!(COMMAND_BAR_FOOTER_X_PADDING_PX, 16.0);
    assert_eq!(COMMAND_BAR_FOOTER_Y_PADDING_PX, 8.0);
    // The footer's line is `theme::hairline()`.
    assert_eq!(COMMAND_BAR_FOOTER_HINT_GAP_PX, 4.0);
    let actions = COMMAND_ACTIONS
        .iter()
        .map(|action| (action.id, action.group, action.label, action.hint))
        .collect::<Vec<_>>();
    assert_eq!(
        actions,
        [
            ("nav-today", "Navigate", "Today", "plan & focus"),
            ("nav-chat", "Navigate", "Threads", "conversations"),
            ("nav-inbox", "Navigate", "Inbox", "messages and replies"),
            (
                "nav-knowledge",
                "Navigate",
                "Knowledge",
                "documents & sources"
            ),
            ("nav-tasks", "Navigate", "Tasks", "projects & issues"),
            ("nav-calendar", "Navigate", "Calendar", "schedule & events"),
            ("nav-life", "Navigate", "Life", "finance, health & habits",),
            (
                "nav-automations",
                "Navigate",
                "Agent workflows",
                "permissions, jobs & audit",
            ),
            (
                "nav-meetings",
                "Navigate",
                "Meetings",
                "recorded conversations"
            ),
            (
                "nav-workbench",
                "Navigate",
                "Workbench",
                "agents, delivery, verification, usage and providers"
            ),
            (
                "open-usage",
                "Navigate",
                "Usage",
                "provider limits, tokens, and cost"
            ),
            (
                "nav-whiteboards",
                "Navigate",
                "Whiteboards",
                "local diagrams for this project"
            ),
            (
                "new-whiteboard",
                "Create",
                "New whiteboard",
                "draw and link a project diagram"
            ),
            ("nav-people", "Navigate", "People", "meeting profiles"),
            ("nav-search", "Navigate", "Search", "everything, instantly"),
            (
                "nav-terminal",
                "Navigate",
                "Terminal",
                "shells, no thread needed"
            ),
            (
                "open-project",
                "Agent",
                "Choose project folder",
                "attach a folder to this thread"
            ),
            ("new-thread", "Agent", "New thread", "⌘⇧O"),
            (
                "import-thread",
                "Agent",
                "Import thread...",
                "Claude Code, Codex, Cursor"
            ),
            (
                "move-in",
                "Agent",
                "Move in...",
                "OpenClaw, Hermes Agent, a prompt"
            ),
            ("pin-thread", "Actions", "Pin / unpin thread", "⌘⇧P"),
            (
                "settle-thread",
                "Actions",
                "Settle / unsettle thread",
                "⌘⇧S"
            ),
            ("copy-thread-link", "Actions", "Copy thread link", "⌘⇧C"),
            (
                "copy-prompt-link",
                "Actions",
                "Copy prompt link",
                "Share the composer draft"
            ),
            (
                "copy-resume-command",
                "Actions",
                "Copy resume command",
                "Claude Code / Codex"
            ),
            (
                "copy-thread-markdown",
                "Actions",
                "Copy thread as Markdown",
                "for Cursor and others"
            ),
            (
                "continue-in-workbench",
                "Actions",
                "Continue in workbench",
                "local task with this conversation"
            ),
            (
                "copy-pull-link",
                "Actions",
                "Copy pull request link",
                "open pull request"
            ),
            (
                "copy-pull-number",
                "Actions",
                "Copy pull request number",
                "# and the number"
            ),
            ("new-task", "Tasks", "New task", "create"),
            ("plan-day", "Planning", "Plan my day", "review focus blocks"),
            (
                "smart-scheduling",
                "Planning",
                "Smart scheduling",
                "availability, links & conflicts",
            ),
            ("new-document", "Knowledge", "New document", "Markdown note"),
            (
                "import-conversation",
                "Inbox",
                "Import conversation",
                "email, Slack, Discord, iMessage, X"
            ),
            (
                "new-web-clip",
                "Knowledge",
                "Save web clip",
                "source & excerpt"
            ),
            ("capture", "Actions", "Capture anything", "⌘⇧Space"),
            (
                "new-meeting-note",
                "Meetings",
                "New meeting note",
                "local text"
            ),
            ("toggle-sidebar", "View", "Toggle sidebar", "⌘B"),
            ("toggle-diff", "View", "Toggle diff panel", "⌘D"),
            ("toggle-panel", "View", "Toggle right panel", "⌘⌥B"),
            ("toggle-tasks", "View", "Toggle tasks panel", "⌘⇧T"),
            ("toggle-terminal", "View", "Toggle terminal", "⌘J"),
            ("new-terminal", "View", "New terminal", "project or home"),
            ("open-terminal", "View", "Open in system Terminal", "app"),
            ("local-servers", "View", "Open a local server…", "servers"),
            ("toggle-preview", "View", "Toggle preview", "⌘⇧J"),
            ("toggle-files", "View", "Toggle files panel", "project tree"),
            ("stash-prompt", "Actions", "Stash prompt", "⌘S"),
            ("open-in-editor", "Actions", "Open project in editor", "⌘⌥O"),
            ("model-picker", "Actions", "Model", "switch provider"),
            (
                "copy-prompt-link-with-context",
                "Actions",
                "Copy prompt link with repo and model",
                ""
            ),
            ("settings", "Actions", "Settings", "preferences"),
            ("report-bug", "Actions", "Report a bug", "opens browser"),
            (
                "workspace.focusNext",
                "Actions",
                "Focus next workspace area",
                "F6",
            ),
            (
                "workspace.focusPrevious",
                "Actions",
                "Focus previous workspace area",
                "Shift+F6",
            ),
        ]
    );
}

#[test]
fn command_action_filter_should_match_web_raw_query_behavior() {
    let matching_labels = COMMAND_ACTIONS
        .iter()
        .filter(|action| Workspace::command_action_matches_query(action, " "))
        .map(|action| action.label)
        .collect::<Vec<_>>();

    assert_eq!(
        matching_labels,
        [
            "Today",
            "Inbox",
            "Knowledge",
            "Tasks",
            "Calendar",
            "Life",
            "Agent workflows",
            "Meetings",
            "Workbench",
            "Usage",
            "Whiteboards",
            "New whiteboard",
            "People",
            "Search",
            "Terminal",
            "Choose project folder",
            "New thread",
            "Import thread...",
            "Move in...",
            "Pin / unpin thread",
            "Settle / unsettle thread",
            "Copy thread link",
            "Copy prompt link",
            "Copy resume command",
            "Copy thread as Markdown",
            "Continue in workbench",
            "Copy pull request link",
            "Copy pull request number",
            "New task",
            "Plan my day",
            "Smart scheduling",
            "New document",
            "Import conversation",
            "Save web clip",
            "Capture anything",
            "New meeting note",
            "Toggle sidebar",
            "Toggle diff panel",
            "Toggle right panel",
            "Toggle tasks panel",
            "Toggle terminal",
            "New terminal",
            "Open in system Terminal",
            "Open a local server…",
            "Toggle preview",
            "Toggle files panel",
            "Stash prompt",
            "Open project in editor",
            "Model",
            "Copy prompt link with repo and model",
            "Report a bug",
            "Focus next workspace area",
            "Focus previous workspace area",
        ]
    );
}

#[test]
fn command_bar_selection_should_match_web_arrow_behavior() {
    assert_eq!(
        Workspace::move_command_selected_index(0, COMMAND_ACTIONS.len(), "ArrowDown"),
        Some(1)
    );
    assert_eq!(
        Workspace::move_command_selected_index(0, COMMAND_ACTIONS.len(), "down"),
        Some(1)
    );
    assert_eq!(
        Workspace::move_command_selected_index(
            COMMAND_ACTIONS.len() - 1,
            COMMAND_ACTIONS.len(),
            "ArrowDown"
        ),
        Some(0)
    );
    assert_eq!(
        Workspace::move_command_selected_index(0, COMMAND_ACTIONS.len(), "ArrowUp"),
        Some(COMMAND_ACTIONS.len() - 1)
    );
    assert_eq!(
        Workspace::move_command_selected_index(0, COMMAND_ACTIONS.len(), "up"),
        Some(COMMAND_ACTIONS.len() - 1)
    );
    assert_eq!(
        // Out-of-range indices clamp to the last row before moving.
        Workspace::move_command_selected_index(
            COMMAND_ACTIONS.len() + 1,
            COMMAND_ACTIONS.len(),
            "ArrowUp"
        ),
        Some(COMMAND_ACTIONS.len() - 2)
    );
    assert_eq!(
        Workspace::move_command_selected_index(0, 0, "ArrowDown"),
        Some(0)
    );
    assert_eq!(
        Workspace::move_command_selected_index(0, COMMAND_ACTIONS.len(), "Enter"),
        None
    );
    assert_eq!(Workspace::clamp_command_selected_index(12, 7), 6);
}

#[test]
fn desktop_model_settings_options_should_match_web_reference() {
    let models = MODEL_CATALOG
        .iter()
        .map(|model| (model.id, model.label, model.provider.as_str()))
        .collect::<Vec<_>>();

    assert_eq!(
        models,
        vec![
            ("cursor/default", "Cursor default", "cursor"),
            ("antigravity/default", "Antigravity default", "antigravity"),
            ("grok/default", "Grok default", "grok"),
            ("opencode/default", "OpenCode default", "opencode"),
        ]
    );

    let grouped = desktop_model_provider_groups_like_web()
        .into_iter()
        .map(|(provider, models)| {
            (
                provider.as_str(),
                models
                    .into_iter()
                    .map(|(_, model)| model.id)
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();

    assert_eq!(
        grouped,
        vec![
            ("antigravity", vec!["antigravity/default"]),
            ("cursor", vec!["cursor/default"]),
            ("grok", vec!["grok/default"]),
            ("opencode", vec!["opencode/default"]),
        ]
    );

    assert_eq!(provider_label(AgentProvider::Claude), "Anthropic");
    assert_eq!(provider_label(AgentProvider::Codex), "OpenAI Codex");
    assert_eq!(assets::PROVIDER_LOGO_SIZE_PX, 12.0);
    assert_eq!(assets::PROVIDER_LOGO_OPACITY, 0.6);
}

#[test]
fn tasks_panel_shortcut_should_toggle_state_like_web_reference() {
    assert!(tasks_panel_visibility_after_toggle(false));
    assert!(!tasks_panel_visibility_after_toggle(true));
}

#[test]
fn plain_key_shortcuts_should_not_capture_focused_inputs_like_web_reference() {
    assert_eq!(DESKTOP_TEXT_INPUT_GUARDED_SHORTCUTS, ["/", "c"]);
    assert!(focused_input_should_receive_plain_shortcut("/", true));
    assert!(focused_input_should_receive_plain_shortcut("c", true));
    assert!(!focused_input_should_receive_plain_shortcut("/", false));
}

#[test]
fn permission_mode_should_be_workspace_global_like_web_reference() {
    let persisted = PersistedWorkspaceState {
        permission_mode: Some(PermissionMode::Plan),
        active_thread_id: Some("thread-1".to_string()),
        threads: vec![persisted_thread(
            "thread-1",
            "gpt-5.4",
            PermissionMode::AcceptEdits,
        )],
        ..PersistedWorkspaceState::default()
    };

    assert_eq!(
        initial_permission_mode_from_persisted(Some(&persisted)),
        PermissionMode::Plan
    );
    assert_eq!(
        restored_thread_model_id("claude-sonnet-4-6", "gpt-5.4"),
        "gpt-5.4"
    );
    assert_eq!(
        restored_thread_model_id("claude-sonnet-4-6", ""),
        "claude-sonnet-4-6"
    );
    assert_eq!(
        restored_thread_permission_mode(PermissionMode::Plan, PermissionMode::AcceptEdits),
        PermissionMode::Plan
    );
    assert_eq!(
        permission_mode_after_cycle(PermissionMode::Plan),
        PermissionMode::BypassPermissions
    );
}

#[test]
fn permission_mode_restore_should_migrate_from_active_thread_state() {
    let persisted = PersistedWorkspaceState {
        active_thread_id: Some("thread-2".to_string()),
        threads: vec![
            persisted_thread("thread-1", "gpt-5.4", PermissionMode::AcceptEdits),
            persisted_thread(
                "thread-2",
                "claude-sonnet-4-6",
                PermissionMode::BypassPermissions,
            ),
        ],
        ..PersistedWorkspaceState::default()
    };

    assert_eq!(
        initial_permission_mode_from_persisted(Some(&persisted)),
        PermissionMode::BypassPermissions
    );
}

#[test]
fn active_view_restore_should_start_in_chat_like_web_reference() {
    assert_eq!(
        initial_active_view_after_start(Some(AppView::Tasks)),
        AppView::Chat
    );
    assert_eq!(
        initial_active_view_after_start(Some(AppView::Calendar)),
        AppView::Chat
    );
    assert_eq!(initial_active_view_after_start(None), AppView::Chat);
}

#[test]
fn sidebar_restore_should_start_visible_like_web_reference() {
    assert!(initial_sidebar_visible_after_start(Some(false)));
    assert!(initial_sidebar_visible_after_start(Some(true)));
    assert!(initial_sidebar_visible_after_start(None));
}

#[test]
fn active_thread_restore_should_select_first_thread_like_web_reference() {
    let thread_ids = vec![
        "thread-1".to_string(),
        "thread-2".to_string(),
        "thread-3".to_string(),
    ];

    assert_eq!(
        initial_active_thread_id_after_start(Some("thread-3".to_string()), &thread_ids),
        Some("thread-1".to_string())
    );
    assert_eq!(
        initial_active_thread_id_after_start(Some("missing".to_string()), &thread_ids),
        Some("thread-1".to_string())
    );
    assert_eq!(initial_active_thread_id_after_start(None, &[]), None);
}

#[test]
fn task_selection_restore_should_start_empty_like_web_reference() {
    assert_eq!(
        initial_selected_project_after_start(Some("project-1".to_string())),
        None
    );
    assert_eq!(
        initial_selected_work_item_after_start(Some("task-1".to_string())),
        None
    );
    assert_eq!(initial_selected_project_after_start(None), None);
    assert_eq!(initial_selected_work_item_after_start(None), None);
}

#[test]
fn calendar_view_restore_should_start_fresh_like_web_reference() {
    let today = Date::new(2026, 5, 5).expect("test date should be valid");

    assert_eq!(
        initial_calendar_mode_after_start(Some(DesktopCalendarMode::Day)),
        DesktopCalendarMode::Month
    );
    assert_eq!(
        initial_calendar_mode_after_start(None),
        DesktopCalendarMode::Month
    );
    assert_eq!(
        initial_calendar_anchor_after_start(Some("2026-01-01"), today),
        today
    );
    assert_eq!(
        initial_selected_calendar_event_after_start(Some("event-1".to_string())),
        None
    );
    assert_eq!(initial_selected_calendar_event_after_start(None), None);
}

#[test]
fn desktop_sidebar_copy_should_match_web_reference() {
    assert_eq!(
        CHAT_NO_ACTIVE_THREAD_LABEL,
        "Pick a conversation, or start a new one."
    );
    assert_eq!(CHAT_NO_ACTIVE_THREAD_TEXT_SIZE_PX, 13.0);
    assert_eq!(THREAD_TITLE_GENERAL, "New thread");
}

#[test]
fn active_thread_delete_should_clear_selection_like_web_reference() {
    assert_eq!(
        thread_selection_after_delete(Some("thread-1".to_string()), "thread-1"),
        None
    );
    assert_eq!(
        thread_selection_after_delete(Some("thread-2".to_string()), "thread-1"),
        Some("thread-2".to_string())
    );
    assert_eq!(thread_selection_after_delete(None, "thread-1"), None);
}

#[test]
fn desktop_workspace_sidebar_typography_should_match_web_reference() {
    assert_eq!(WORKSPACE_SIDE_PANEL_WIDTH_PX, 248.0);
    assert_eq!(WORKSPACE_SIDE_PANEL_MIN_WIDTH_PX, 208.0);
    assert_eq!(WORKSPACE_SIDEBAR_BORDER_OPACITY, 0.50);
    assert_eq!(WORKSPACE_SIDEBAR_TAB_RADIUS_PX, 4.0);
}

#[test]
fn project_picker_directory_error_should_match_web_dialog_copy() {
    assert_eq!(
        project_picker_directory_error_like_web("Cannot read directory"),
        "Could not list directory"
    );
    assert_eq!(
        project_picker_directory_error_like_web("Path must be within your home directory"),
        "Could not list directory"
    );
}

#[test]
fn project_picker_recents_should_match_web_dedupe_order_and_cap() {
    let mut recents = (0..5)
        .map(|index| DesktopProjectLocation {
            path: format!("/projects/{index}"),
            name: format!("Project {index}"),
        })
        .collect::<Vec<_>>();

    push_recent_project(
        &mut recents,
        DesktopProjectLocation {
            path: "/projects/2".to_string(),
            name: "Renamed".to_string(),
        },
    );
    assert_eq!(
        recents
            .iter()
            .map(|project| project.path.as_str())
            .collect::<Vec<_>>(),
        vec![
            "/projects/2",
            "/projects/0",
            "/projects/1",
            "/projects/3",
            "/projects/4"
        ]
    );
    assert_eq!(recents[0].name, "Renamed");

    push_recent_project(
        &mut recents,
        DesktopProjectLocation {
            path: "/projects/5".to_string(),
            name: "Project 5".to_string(),
        },
    );
    assert_eq!(
        recents
            .iter()
            .map(|project| project.path.as_str())
            .collect::<Vec<_>>(),
        vec![
            "/projects/5",
            "/projects/2",
            "/projects/0",
            "/projects/1",
            "/projects/3"
        ]
    );
}

#[test]
fn read_project_directory_should_treat_empty_path_like_web_reference() {
    if home_dir_path().is_none() {
        return;
    }

    let home_listing =
        read_project_directory(None).expect("home directory should be listable in tests");
    let empty_listing = read_project_directory(Some(""))
        .expect("empty path should fall back to the home directory");

    assert_eq!(empty_listing.current, home_listing.current);
    assert_eq!(empty_listing.name, home_listing.name);
    assert_eq!(empty_listing.parent, home_listing.parent);
}

#[test]
fn read_project_directory_should_match_web_file_error() {
    let Some(home) = home_dir_path().and_then(|path| fs::canonicalize(path).ok()) else {
        return;
    };
    let Ok(cwd) = std::env::current_dir().and_then(fs::canonicalize) else {
        return;
    };
    if !cwd.starts_with(&home) {
        return;
    }

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = cwd.join("target").join(format!(
        "desktop-list-dir-file-test-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("test directory should be creatable");
    let file = dir.join("not-a-directory");
    fs::write(&file, "not a directory").expect("test file should be writable");

    let result = read_project_directory(file.to_str());

    let _ = fs::remove_file(&file);
    let _ = fs::remove_dir(&dir);
    assert_eq!(result.err().as_deref(), Some("Cannot read directory"));
}

#[test]
fn read_project_directory_should_match_web_filter_sort_and_parent_rules() {
    let Some(home) = home_dir_path().and_then(|path| fs::canonicalize(path).ok()) else {
        return;
    };
    let Ok(cwd) = std::env::current_dir().and_then(fs::canonicalize) else {
        return;
    };
    if !cwd.starts_with(&home) {
        return;
    }

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = cwd.join("target").join(format!(
        "desktop-list-dir-rules-test-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(root.join("zeta")).expect("test directory should be creatable");
    fs::create_dir_all(root.join("alpha")).expect("test directory should be creatable");
    fs::create_dir_all(root.join(".hidden")).expect("hidden test directory should be creatable");
    fs::write(root.join("file.txt"), "not a directory").expect("test file should be writable");

    let listing = read_project_directory(root.to_str()).expect("test directory should be listable");
    let expected_parent = root.parent().map(|path| path.to_string_lossy().to_string());

    let _ = fs::remove_dir_all(&root);
    assert_eq!(listing.current, root.to_string_lossy());
    assert_eq!(listing.parent, expected_parent);
    assert_eq!(
        listing
            .dirs
            .iter()
            .map(|directory| directory.name.as_str())
            .collect::<Vec<_>>(),
        vec!["alpha", "zeta"]
    );
}

#[test]
fn canonical_project_location_should_reject_empty_path_like_web_reference() {
    let result = canonical_project_location("", "Fallback");
    assert_eq!(result.err().as_deref(), Some("Path is required"));
}

#[test]
fn desktop_task_form_copy_should_match_web_reference() {
    assert_eq!(TASK_DIALOG_BODY_FONT_FAMILY, "Monaspace Neon");
    assert_eq!(TASK_DIALOG_LABEL_FONT_FAMILY, "Monaspace Argon");
    assert_eq!(TASK_DIALOG_TITLE_TEXT_SIZE_PX, 13.0);
    assert_eq!(TASK_FORM_LABEL_TEXT_SIZE_PX, 12.0);
    // The theme's field gap (`--spacing(2)`).
    assert_eq!(FORM_FIELD_GAP_PX, 8.0);
    assert_eq!(FORM_CONTROL_RADIUS_PX, 8.0);
    assert_eq!(FORM_SELECT_BODY_FONT_FAMILY, "Monaspace Neon");
    assert_eq!(FORM_SELECT_BODY_TEXT_SIZE_PX, 13.0);
    assert_eq!(FORM_SELECT_HEIGHT_PX, 32.0);
    assert_eq!(FORM_SELECT_MENU_MAX_HEIGHT_PX, 184.0);
    assert_eq!(FORM_INPUT_HEIGHT_PX, 32.0);
    assert_eq!(FORM_INPUT_TEXT_SIZE_PX, 14.0);
    assert_eq!(FORM_THREE_ROW_TEXTAREA_HEIGHT_PX, 76.0);
    assert_eq!(FORM_FIVE_ROW_TEXTAREA_HEIGHT_PX, 118.0);
    assert_eq!(FORM_DIALOG_SECTION_X_PADDING_PX, 16.0);
    assert_eq!(FORM_GRID_GAP_PX, 12.0);
    assert_eq!(FORM_SELECT_MENU_Y_PADDING_PX, 4.0);
    assert_eq!(FORM_SELECT_OPTION_GAP_PX, 8.0);
    assert_eq!(FORM_SELECT_OPTION_X_PADDING_PX, 12.0);
    assert_eq!(FORM_SELECT_OPTION_Y_PADDING_PX, 6.0);
    assert_eq!(TASK_CREATE_OVERLAY_OPACITY, 0.70);
    assert_eq!(TASK_CREATE_HEADER_Y_PADDING_PX, 12.0);
    assert_eq!(TASK_CREATE_BODY_Y_PADDING_PX, 12.0);
    assert_eq!(TASK_CREATE_BODY_GAP_PX, 12.0);
    assert_eq!(TASK_CREATE_FOOTER_Y_PADDING_PX, 12.0);
    assert_eq!(TASK_CREATE_FOOTER_GAP_PX, 8.0);
    assert_eq!(TASK_CREATE_FOOTER_BG_OPACITY, 0.40);
    assert_eq!(TASK_DETAIL_PANEL_WIDTH_PX, 384.0);
    assert_eq!(TASK_DETAIL_TITLE_TEXT_SIZE_PX, 14.0);
    assert_eq!(TASK_DETAIL_HEADER_Y_PADDING_PX, 12.0);
    assert_eq!(TASK_DETAIL_BODY_Y_PADDING_PX, 16.0);
    assert_eq!(TASK_DETAIL_BODY_GAP_PX, 16.0);
    assert_eq!(TASK_DETAIL_FOOTER_Y_PADDING_PX, 12.0);
    assert_eq!(TASK_DETAIL_STATUS_CHIP_RADIUS_PX, 8.0);
    assert_eq!(TASK_DETAIL_STATUS_CHIP_X_PADDING_PX, 10.0);
    assert_eq!(TASK_DETAIL_STATUS_CHIP_Y_PADDING_PX, 4.0);
    assert_eq!(TASK_DETAIL_STATUS_CHIP_GAP_PX, 6.0);
    assert_eq!(TASK_DETAIL_STATUS_CHIP_TEXT_SIZE_PX, 12.0);
    assert_eq!(TASK_DETAIL_STATUS_CHIP_ACTIVE_BORDER_OPACITY, 0.30);
    assert_eq!(TASK_CREATE_TITLE_PLACEHOLDER, "What needs to be done?");
    assert_eq!(
        TASK_CREATE_DESCRIPTION_PLACEHOLDER,
        "Add details (optional)"
    );
    assert_eq!(TASK_CREATE_DUE_PLACEHOLDER, "Select date");
    assert_eq!(TASK_DETAIL_CLOSE_LABEL, "Close");
    assert_eq!(TASK_DETAIL_TITLE_PLACEHOLDER, "Title");
    assert_eq!(TASK_DETAIL_DESCRIPTION_PLACEHOLDER, "Add description");
    assert_eq!(TASK_DETAIL_DUE_PLACEHOLDER, "");
    assert_eq!(EVENT_DIALOG_BODY_FONT_FAMILY, "Monaspace Neon");
    assert_eq!(EVENT_DIALOG_LABEL_FONT_FAMILY, "Monaspace Argon");
    assert_eq!(EVENT_DIALOG_TITLE_TEXT_SIZE_PX, 13.0);
    assert_eq!(EVENT_FORM_LABEL_TEXT_SIZE_PX, 12.0);
    assert_eq!(EVENT_CREATE_OVERLAY_OPACITY, 0.70);
    assert_eq!(EVENT_CREATE_HEADER_Y_PADDING_PX, 12.0);
    assert_eq!(EVENT_CREATE_BODY_Y_PADDING_PX, 12.0);
    assert_eq!(EVENT_CREATE_BODY_GAP_PX, 12.0);
    assert_eq!(EVENT_CREATE_FOOTER_Y_PADDING_PX, 12.0);
    assert_eq!(EVENT_CREATE_FOOTER_GAP_PX, 8.0);
    assert_eq!(EVENT_CREATE_FOOTER_BG_OPACITY, 0.40);
    assert_eq!(EVENT_CREATE_ACTION_GAP_PX, 8.0);
    assert_eq!(EVENT_CREATE_DELETE_X_PADDING_PX, 12.0);
    assert_eq!(EVENT_CREATE_DELETE_Y_PADDING_PX, 8.0);
    assert_eq!(EVENT_CREATE_DELETE_HOVER_BG_OPACITY, 0.10);
    assert_eq!(EVENT_COLOR_OPTION_X_PADDING_PX, 12.0);
    assert_eq!(EVENT_COLOR_OPTION_Y_PADDING_PX, 6.0);
    assert_eq!(EVENT_ALL_DAY_GAP_PX, 8.0);
    assert_eq!(EVENT_ALL_DAY_CHECK_SIZE_PX, 14.0);
    assert_eq!(EVENT_ALL_DAY_CHECK_RADIUS_PX, 4.0);
    assert_eq!(EVENT_ALL_DAY_CHECK_TEXT_SIZE_PX, 12.0);
    assert_eq!(EVENT_EDIT_LABEL, "Edit event");
    assert_eq!(EVENT_CREATE_SUBMIT_LABEL, "Create");
    assert_eq!(EVENT_SAVE_SUBMIT_LABEL, "Save");
    assert_eq!(EVENT_DELETE_LABEL, "Delete");
    assert_eq!(EVENT_CANCEL_LABEL, "Cancel");
    assert_eq!(EVENT_TITLE_PLACEHOLDER, "What's happening?");
    assert_eq!(EVENT_DATETIME_PLACEHOLDER, "");
    assert_eq!(EVENT_NOTES_PLACEHOLDER, "Add details (optional)");
}

#[test]
fn desktop_multiline_form_rows_should_match_web_reference() {
    assert_eq!(TASK_CREATE_DESCRIPTION_ROWS, 3);
    assert_eq!(TASK_DETAIL_DESCRIPTION_ROWS, 5);
    assert_eq!(EVENT_NOTES_ROWS, 3);
}

#[test]
fn desktop_task_detail_selects_should_match_web_native_select_behavior() {
    let mut item = work_item("task-1", DesktopWorkItemStatus::Todo);
    item.project_id = Some("project-1".to_string());
    item.priority = DesktopPriority::High;

    assert!(!select_task_detail_project_option_like_web(
        &mut item,
        Some("project-1".to_string())
    ));
    assert_eq!(item.updated_at, EpochMs::UNIX_EPOCH);
    assert_eq!(
        task_detail_menu_after_native_select_selection(
            Some(TaskDetailMenu::Project),
            TaskDetailMenu::Project
        ),
        None
    );
    assert_eq!(
        task_detail_menu_after_native_select_selection(
            Some(TaskDetailMenu::Status),
            TaskDetailMenu::Project
        ),
        Some(TaskDetailMenu::Status)
    );

    assert!(select_task_detail_project_option_like_web(&mut item, None));
    assert_eq!(item.project_id, None);
    assert!(item.updated_at > EpochMs::UNIX_EPOCH);

    item.updated_at = EpochMs::UNIX_EPOCH;
    assert!(!select_task_detail_status_option_like_web(
        &mut item,
        DesktopWorkItemStatus::Todo
    ));
    assert_eq!(item.updated_at, EpochMs::UNIX_EPOCH);

    assert!(select_task_detail_status_option_like_web(
        &mut item,
        DesktopWorkItemStatus::Done
    ));
    assert_eq!(item.status, DesktopWorkItemStatus::Done);
    assert!(item.updated_at > EpochMs::UNIX_EPOCH);

    item.updated_at = EpochMs::UNIX_EPOCH;
    assert!(!select_task_detail_priority_option_like_web(
        &mut item,
        DesktopPriority::High
    ));
    assert_eq!(item.updated_at, EpochMs::UNIX_EPOCH);

    assert!(select_task_detail_priority_option_like_web(
        &mut item,
        DesktopPriority::Low
    ));
    assert_eq!(item.priority, DesktopPriority::Low);
    assert!(item.updated_at > EpochMs::UNIX_EPOCH);
}

#[test]
fn desktop_task_detail_status_chips_should_update_active_status_like_web_reference() {
    let mut item = work_item("task-1", DesktopWorkItemStatus::Todo);

    click_task_detail_status_chip_like_web(&mut item, DesktopWorkItemStatus::Todo);

    assert_eq!(item.status, DesktopWorkItemStatus::Todo);
    assert!(item.updated_at > EpochMs::UNIX_EPOCH);
}

#[test]
fn task_create_submit_should_preserve_selection_like_web_reference() {
    assert_eq!(
        task_create_selected_work_item_after_submit(None, "created"),
        None
    );
    assert_eq!(
        task_create_selected_work_item_after_submit(Some("existing".to_string()), "created"),
        Some("existing".to_string())
    );
}

#[test]
fn project_filter_change_should_preserve_selected_task_like_web_reference() {
    assert_eq!(
        project_filter_selection_after_change(Some("project-2".to_string()), None),
        (Some("project-2".to_string()), None)
    );
    assert_eq!(
        project_filter_selection_after_change(
            Some("project-2".to_string()),
            Some("task-1".to_string())
        ),
        (Some("project-2".to_string()), Some("task-1".to_string()))
    );
    assert_eq!(
        project_filter_selection_after_change(None, Some("task-1".to_string())),
        (None, Some("task-1".to_string()))
    );
}

#[test]
fn desktop_project_sidebar_copy_should_match_web_reference() {
    assert_eq!(TASKS_ALL_PROJECTS_LABEL, "All tasks");
    assert_eq!(TASKS_NEW_PROJECT_LABEL, "New project");
    assert_eq!(TASKS_NEW_TASK_LABEL, "New task");
    assert_eq!(PROJECT_SIDEBAR_BODY_FONT_FAMILY, "Monaspace Neon");
    assert_eq!(PROJECT_SIDEBAR_LABEL_FONT_FAMILY, "Monaspace Argon");
    assert_eq!(PROJECT_SIDEBAR_BORDER_OPACITY, 0.50);
    assert_eq!(PROJECT_SIDEBAR_CONTENT_X_PADDING_PX, 12.0);
    assert_eq!(PROJECT_SIDEBAR_CONTENT_Y_PADDING_PX, 8.0);
    assert_eq!(PROJECT_SIDEBAR_ROW_STACK_GAP_PX, 2.0);
    assert_eq!(PROJECT_SIDEBAR_ROW_HEIGHT_PX, 32.0);
    assert_eq!(PROJECT_SIDEBAR_ROW_RADIUS_PX, 8.0);
    assert_eq!(PROJECT_SIDEBAR_ROW_GAP_PX, 6.0);
    assert_eq!(PROJECT_SIDEBAR_ROW_X_PADDING_PX, 8.0);
    assert_eq!(PROJECT_SIDEBAR_ROW_TEXT_SIZE_PX, 12.0);
    assert_eq!(PROJECT_SIDEBAR_FOOTER_TEXT_SIZE_PX, 12.0);
    assert_eq!(PROJECT_SIDEBAR_FOOTER_HEIGHT_PX, 36.0);
    assert_eq!(PROJECT_SIDEBAR_FOOTER_CONTAINER_X_PADDING_PX, 12.0);
    assert_eq!(PROJECT_SIDEBAR_FOOTER_CONTAINER_BOTTOM_PADDING_PX, 12.0);
    assert_eq!(PROJECT_SIDEBAR_FOOTER_GAP_PX, 6.0);
    assert_eq!(PROJECT_SIDEBAR_FOOTER_X_PADDING_PX, 12.0);
    assert_eq!(PROJECT_SIDEBAR_FOOTER_Y_PADDING_PX, 8.0);
    assert_eq!(PROJECT_SIDEBAR_FOOTER_BORDER_OPACITY, 0.50);
    assert_eq!(PROJECT_SIDEBAR_FOOTER_HOVER_BORDER_OPACITY, 0.50);
    assert_eq!(PROJECT_SIDEBAR_DELETE_ICON_SIZE_PX, theme::ICON_PX);
    assert_eq!(PROJECT_SIDEBAR_ROW_ACTION_RADIUS_PX, 4.0);
    assert_eq!(PROJECT_SIDEBAR_ROW_ACTION_PADDING_PX, 2.0);
    assert_eq!(CALENDAR_NEW_EVENT_LABEL, "New event");
    assert_eq!(PROJECT_DELETE_LABEL, "Delete project");
    assert_eq!(PROJECT_DELETE_CANCEL_LABEL, "Cancel");
    assert_eq!(PROJECT_DELETE_CONFIRM_LABEL, "Delete");
    assert_eq!(PROJECT_DELETE_BODY_PADDING_PX, 16.0);
    assert_eq!(PROJECT_DELETE_BODY_GAP_PX, 16.0);
    assert_eq!(PROJECT_DELETE_ACTION_GAP_PX, 8.0);
    assert_eq!(PROJECT_DELETE_PROMPT_TEXT_SIZE_PX, 14.0);
}

#[test]
fn desktop_tasks_header_typography_should_match_web_reference() {
    assert_eq!(TASKS_HEADER_BODY_FONT_FAMILY, "Monaspace Neon");
    assert_eq!(TASKS_HEADER_CONTROL_GAP_PX, 4.0);
    assert_eq!(TASKS_HEADER_CONTROL_RADIUS_PX, 8.0);
    assert_eq!(TASKS_HEADER_NEW_TASK_LEFT_MARGIN_PX, 4.0);
}

#[test]
fn desktop_dialog_metrics_should_match_web_reference() {
    assert_eq!(DESKTOP_DIALOG_MD_WIDTH_PX, 448.0);
    assert_eq!(DESKTOP_DIALOG_LG_WIDTH_PX, 576.0);
    // Modal dialogs take the bruhs `.dialog` radius, `rounded-mango`.
    assert_eq!(DESKTOP_DIALOG_RADIUS_PX, 22.0);
    assert_eq!(DESKTOP_MODAL_TITLE_TEXT_SIZE_PX, 16.0);
    assert_eq!(DESKTOP_MODAL_OVERLAY_OPACITY, 0.70);
    assert_eq!(DESKTOP_MODAL_HEADER_X_PADDING_PX, 16.0);
    assert_eq!(DESKTOP_MODAL_HEADER_Y_PADDING_PX, 10.0);
    assert_eq!(bruhs_ui::dialog::DIALOG_EDGE_GAP_PX, 32.0);
    assert_eq!(DESKTOP_MODAL_FOCUS_TRAP_KEY, "tab");
    assert_eq!(DESKTOP_MODAL_FOCUS_START_TAB_INDEX, 0);
    assert_eq!(DESKTOP_MODAL_FOCUS_END_TAB_INDEX, 999);
    assert_eq!(SETTINGS_CODE_FONT_FAMILY, "Monaspace Neon");
    assert_eq!(SETTINGS_CLOSE_BUTTON_SIZE_PX, theme::CONTROL_SM_PX);
    assert_eq!(SETTINGS_CONTROL_RADIUS_PX, 8.0);
    assert_eq!(SETTINGS_BODY_X_PADDING_PX, 24.0);
    assert_eq!(SETTINGS_BODY_Y_PADDING_PX, 20.0);
    assert_eq!(SETTINGS_BODY_GAP_PX, 24.0);
    assert_eq!(SETTINGS_SECTION_GAP_PX, 8.0);
    assert_eq!(SETTINGS_META_TEXT_SIZE_PX, 12.0);
    assert_eq!(SETTINGS_CODE_RADIUS_PX, 4.0);
    assert_eq!(SETTINGS_MODEL_ROW_MIN_HEIGHT_PX, 44.0);
    assert_eq!(SETTINGS_ROW_TEXT_GAP_PX, 4.0);
    assert_eq!(SETTINGS_MODEL_LABEL_TEXT_SIZE_PX, 13.0);
    assert_eq!(SETTINGS_CLOSE_LABEL, "Close settings");
}

#[test]
fn desktop_task_status_glyphs_should_match_web_reference() {
    let glyphs = DesktopWorkItemStatus::all()
        .iter()
        .map(|status| (status.as_str(), status.glyph()))
        .collect::<Vec<_>>();

    assert_eq!(
        glyphs,
        vec![
            ("backlog", "⬚"),
            ("todo", "⃝"),
            ("in_progress", "◐"),
            ("done", "●"),
            ("canceled", "⊘"),
        ]
    );
}

#[test]
fn desktop_priority_glyphs_should_match_web_reference() {
    let glyphs = DesktopPriority::all()
        .iter()
        .map(|priority| (priority.as_str(), priority.glyph()))
        .collect::<Vec<_>>();

    assert_eq!(
        glyphs,
        vec![
            ("none", ""),
            ("urgent", "‼"),
            ("high", "▲"),
            ("medium", "◆"),
            ("low", "▼"),
        ]
    );
}

#[test]
fn desktop_task_board_columns_should_match_web_reference() {
    let columns = DesktopWorkItemStatus::board_columns()
        .iter()
        .map(|status| status.as_str())
        .collect::<Vec<_>>();

    assert_eq!(columns, vec!["backlog", "todo", "in_progress", "done"]);
}

#[test]
fn desktop_task_board_typography_should_match_web_reference() {
    assert_eq!(TASK_BOARD_BODY_FONT_FAMILY, "Monaspace Neon");
    assert_eq!(TASK_BOARD_PADDING_PX, 16.0);
    assert_eq!(TASK_BOARD_GAP_PX, 12.0);
    assert_eq!(TASK_BOARD_COLUMN_MIN_WIDTH_PX, 190.0);
    assert_eq!(TASK_BOARD_COLUMN_RADIUS_PX, 8.0);
    assert_eq!(TASK_BOARD_DRAG_OVER_RING_PX, 2.0);
    assert_eq!(TASK_BOARD_DRAG_OVER_RING_OPACITY, 0.40);
    assert_eq!(TASK_BOARD_COLUMN_COMPLETED_OPACITY, 0.70);
    assert_eq!(TASK_BOARD_COLUMN_COMPLETED_BG_OPACITY, 0.50);
    assert_eq!(TASK_BOARD_COLUMN_ACTIVE_BG_OPACITY, 0.30);
    assert_eq!(TASK_BOARD_HEADER_X_PADDING_PX, 12.0);
    assert_eq!(TASK_BOARD_HEADER_Y_PADDING_PX, 10.0);
    assert_eq!(TASK_BOARD_HEADER_GAP_PX, 8.0);
    assert_eq!(TASK_BOARD_HEADER_DOT_SIZE_PX, 8.0);
    assert_eq!(TASK_BOARD_HEADER_DOT_RADIUS_PX, 999.0);
    assert_eq!(TASK_BOARD_COUNT_RADIUS_PX, 999.0);
    assert_eq!(TASK_BOARD_COUNT_X_PADDING_PX, 6.0);
    assert_eq!(TASK_BOARD_COUNT_BG_OPACITY, 0.50);
    assert_eq!(TASK_BOARD_HEADER_TEXT_SIZE_PX, 12.0);
    assert_eq!(TASK_BOARD_BODY_PADDING_PX, 8.0);
    assert_eq!(TASK_BOARD_BODY_GAP_PX, 8.0);
    assert_eq!(TASK_BOARD_EMPTY_Y_PADDING_PX, 16.0);
    assert_eq!(TASK_BOARD_COUNT_TEXT_SIZE_PX, 12.0);
    assert_eq!(TASK_CARD_RADIUS_PX, 8.0);
    assert_eq!(TASK_CARD_PADDING_PX, 12.0);
    assert_eq!(TASK_CARD_GAP_PX, 8.0);
    assert_eq!(TASK_CARD_TOP_ROW_GAP_PX, 8.0);
    assert_eq!(TASK_CARD_BORDER_OPACITY, 0.30);
    assert_eq!(TASK_CARD_BG_OPACITY, 0.60);
    assert_eq!(TASK_CARD_HOVER_BORDER_OPACITY, 0.50);
    assert_eq!(TASK_DRAG_PREVIEW_RADIUS_PX, 6.0);
    assert_eq!(TASK_DRAG_PREVIEW_BORDER_OPACITY, 0.45);
    assert_eq!(TASK_DRAG_PREVIEW_BG_OPACITY, 0.92);
    assert_eq!(TASK_CARD_PRIORITY_MARGIN_TOP_PX, 2.0);
    assert_eq!(TASK_CARD_TITLE_TEXT_SIZE_PX, 12.0);
    assert_eq!(TASK_CARD_DUE_TEXT_SIZE_PX, 12.0);
    assert_eq!(TASK_PRIORITY_EMPTY_OPACITY, 0.20);
}

#[test]
fn desktop_task_list_typography_should_match_web_reference() {
    assert_eq!(TASK_LIST_BODY_FONT_FAMILY, "Monaspace Neon");
    assert_eq!(TASK_LIST_HEADER_HEIGHT_PX, 34.0);
    assert_eq!(TASK_LIST_HEADER_X_PADDING_PX, 20.0);
    assert_eq!(TASK_LIST_HEADER_GAP_PX, 8.0);
    assert_eq!(TASK_LIST_HEADER_BORDER_OPACITY, 0.50);
    assert_eq!(TASK_LIST_HEADER_TEXT_SIZE_PX, 12.0);
    assert_eq!(TASK_LIST_BODY_Y_PADDING_PX, 4.0);
    assert_eq!(TASK_LIST_STATUS_SLOT_WIDTH_PX, 24.0);
    assert_eq!(TASK_LIST_PRIORITY_COLUMN_WIDTH_PX, 32.0);
    assert_eq!(TASK_LIST_DUE_COLUMN_WIDTH_PX, 80.0);
    assert_eq!(TASK_ROW_BODY_FONT_FAMILY, "Monaspace Neon");
    assert_eq!(TASK_ROW_RADIUS_PX, 8.0);
    assert_eq!(TASK_ROW_X_PADDING_PX, 20.0);
    assert_eq!(TASK_ROW_Y_PADDING_PX, 8.0);
    assert_eq!(TASK_ROW_GAP_PX, 8.0);
    assert_eq!(TASK_ROW_STATUS_DOT_SIZE_PX, 10.0);
    assert_eq!(TASK_ROW_STATUS_DOT_RADIUS_PX, 999.0);
    assert_eq!(TASK_ROW_TITLE_TEXT_SIZE_PX, 12.0);
    assert_eq!(TASK_ROW_DUE_TEXT_SIZE_PX, 12.0);
    assert_eq!(TASK_PRIORITY_BAR_WIDTH_PX, 2.0);
    assert_eq!(TASK_PRIORITY_BAR_GAP_PX, 1.0);
    assert_eq!(TASK_PRIORITY_BAR_RADIUS_PX, 999.0);
    assert_eq!(TASK_PRIORITY_BAR_HEIGHTS_PX, [4.0, 6.0, 8.0, 10.0]);
}

#[test]
fn desktop_calendar_modes_should_match_web_reference() {
    let modes = [
        DesktopCalendarMode::Day,
        DesktopCalendarMode::Week,
        DesktopCalendarMode::Month,
    ]
    .iter()
    .map(|mode| (mode.as_str(), mode.label()))
    .collect::<Vec<_>>();

    assert_eq!(
        modes,
        vec![("day", "Day"), ("week", "Week"), ("month", "Month")]
    );
    assert_eq!(CALENDAR_PREVIOUS_LABEL, "Previous");
    assert_eq!(CALENDAR_NEXT_LABEL, "Next");
    assert_eq!(CALENDAR_NEW_EVENT_LABEL, "New event");
    assert_eq!(CALENDAR_TASK_DUE_LABEL, "Task due");
    assert_eq!(CALENDAR_BODY_FONT_FAMILY, "Monaspace Neon");
    // Web text-body-sm and text-label are 13px; text-label-sm is 12px.
    assert_eq!(CALENDAR_NAV_TEXT_SIZE_PX, 13.0);
    assert_eq!(CALENDAR_TODAY_TEXT_SIZE_PX, 13.0);
    assert_eq!(CALENDAR_DATE_TEXT_SIZE_PX, 13.0);
    assert_eq!(CALENDAR_PILL_TEXT_SIZE_PX, 12.0);
    assert_eq!(CALENDAR_TIMEGRID_HEADER_TEXT_SIZE_PX, 13.0);
    assert_eq!(CALENDAR_TIMEGRID_HOUR_TEXT_SIZE_PX, 12.0);
    assert_eq!(CALENDAR_TIMEGRID_EVENT_TEXT_SIZE_PX, 12.0);
    assert_eq!(DESKTOP_TIMEGRID_NOW_DOT_PX, 8.0);
    assert_eq!(DESKTOP_TIMEGRID_RESIZE_HANDLE_PX, 6.0);
    assert_eq!(TIMEGRID_DRAG_PREVIEW_RADIUS_PX, 6.0);
    assert_eq!(TIMEGRID_DRAG_PREVIEW_BORDER_OPACITY, 0.55);
    assert_eq!(TIMEGRID_DRAG_PREVIEW_BG_OPACITY, 0.32);
}

#[test]
fn desktop_calendar_title_formatting_should_match_web_reference() {
    let may_four = Date::new(2026, 5, 4).expect("test date should be valid");
    let may_thirty_one = Date::new(2026, 5, 31).expect("test date should be valid");

    assert_eq!(format_month_year(may_four), "May 2026");
    assert_eq!(format_full_date(may_four), "May 4, 2026");
    assert_eq!(format_week_range(may_four), "May 3 to 9, 2026");
    assert_eq!(format_week_range(may_thirty_one), "May 31 to Jun 6, 2026");
}

#[test]
fn desktop_calendar_metrics_should_match_web_reference() {
    assert_eq!(CALENDAR_HEADER_BORDER_OPACITY, 0.40);
    assert_eq!(CALENDAR_HEADER_TITLE_GROUP_GAP_PX, 12.0);
    assert_eq!(CALENDAR_NAV_GROUP_GAP_PX, 4.0);
    assert_eq!(CALENDAR_NAV_BUTTON_SIZE_PX, 32.0);
    assert_eq!(CALENDAR_CONTROL_RADIUS_PX, 8.0);
    // Web's padding less the 1px border that stands in for its focus ring.
    assert_eq!(CALENDAR_TODAY_X_PADDING_PX, 7.0);
    assert_eq!(CALENDAR_ACTION_GROUP_GAP_PX, 8.0);
    assert_eq!(CALENDAR_MONTH_TODAY_SIZE_PX, 20.0);
    assert_eq!(CALENDAR_MONTH_TODAY_RADIUS_PX, 999.0);
    assert_eq!(CALENDAR_MONTH_CELL_PADDING_PX, 6.0);
    assert_eq!(CALENDAR_MONTH_CELL_BORDER_OPACITY, 0.30);
    assert_eq!(CALENDAR_WEEKDAY_X_PADDING_PX, 8.0);
    assert_eq!(CALENDAR_WEEKDAY_Y_PADDING_PX, 6.0);
    assert_eq!(CALENDAR_PILL_DOT_SIZE_PX, 6.0);
    assert_eq!(CALENDAR_PILL_DOT_RADIUS_PX, 999.0);
    assert_eq!(CALENDAR_TIMEGRID_AXIS_WIDTH_PX, 56.0);
    assert_eq!(CALENDAR_TIMEGRID_HEADER_X_PADDING_PX, 8.0);
    assert_eq!(CALENDAR_TIMEGRID_HEADER_Y_PADDING_PX, 6.0);
    assert_eq!(CALENDAR_TIMEGRID_HEADER_BORDER_OPACITY, 0.40);
    assert_eq!(CALENDAR_TIMEGRID_COLUMN_BORDER_OPACITY, 0.30);
    assert_eq!(CALENDAR_TIMEGRID_HOUR_X_PADDING_PX, 6.0);
    assert_eq!(CALENDAR_TIMEGRID_HOUR_TOP_PADDING_PX, 2.0);
    assert_eq!(CALENDAR_TIMEGRID_HOUR_LABEL_BORDER_OPACITY, 0.40);
    assert_eq!(CALENDAR_TIMEGRID_HOUR_SLOT_BORDER_OPACITY, 0.30);
    assert_eq!(CALENDAR_TIMEGRID_NOW_LINE_HEIGHT_PX, 1.0);
    assert_eq!(CALENDAR_TIMEGRID_NOW_DOT_OFFSET_PX, -4.0);
    assert_eq!(CALENDAR_TIMEGRID_NOW_DOT_RADIUS_PX, 999.0);
    assert_eq!(CALENDAR_TIMEGRID_EVENT_INSET_PX, 2.0);
    assert_eq!(CALENDAR_TIMEGRID_EVENT_RADIUS_PX, 8.0);
    assert_eq!(CALENDAR_TIMEGRID_EVENT_X_PADDING_PX, 6.0);
    assert_eq!(CALENDAR_TIMEGRID_EVENT_Y_PADDING_PX, 4.0);
    assert_eq!(CALENDAR_TIMEGRID_EVENT_BORDER_OPACITY, 0.40);
    assert_eq!(CALENDAR_TIMEGRID_EVENT_BG_OPACITY, 0.30);
    assert_eq!(CALENDAR_TIMEGRID_EVENT_HOVER_BG_OPACITY, 0.34);
}

#[test]
fn desktop_calendar_weekday_headers_should_match_web_reference() {
    assert_eq!(
        WEEKDAY_NAMES,
        &["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
    );
}

#[test]
fn desktop_event_color_options_should_match_web_reference() {
    assert_eq!(
        EVENT_COLOR_OPTIONS,
        &[
            ("persimmon", "Persimmon"),
            ("blueberry", "Blueberry"),
            ("pandan", "Pandan"),
            ("lychee", "Lychee"),
            ("durian", "Durian"),
            ("mangosteen", "Mangosteen"),
            ("dragonfruit", "Dragonfruit"),
        ]
    );
    assert_eq!(
        event_color(Some("persimmon")),
        crate::theme::persimmon_400()
    );
    assert_eq!(event_color(None), crate::theme::rambutan_500());
    assert_eq!(
        event_timegrid_surface_color(Some("blueberry")),
        crate::theme::blueberry_500()
    );
    assert_eq!(
        event_timegrid_surface_color(None),
        crate::theme::rambutan_500()
    );
    assert_eq!(
        event_timegrid_text_color(Some("pandan")),
        crate::theme::pandan_100()
    );
    assert_eq!(
        event_timegrid_text_color(None),
        crate::theme::rambutan_100()
    );
}

#[test]
fn default_event_start_should_round_up_to_next_half_hour() {
    assert_eq!(
        default_event_start(dt(2026, 5, 4, 10, 7)),
        dt(2026, 5, 4, 10, 30)
    );
}

#[test]
fn default_event_start_should_roll_to_next_day() {
    assert_eq!(
        default_event_start(dt(2026, 5, 4, 23, 59)),
        dt(2026, 5, 5, 0, 0)
    );
}

#[test]
fn event_form_datetime_should_round_trip_without_seconds() {
    let value = dt(2026, 5, 4, 9, 30);
    assert_eq!(
        parse_event_form_datetime(&format_event_form_datetime(value)),
        Some(value)
    );
}

#[test]
fn event_dialog_open_should_preserve_calendar_anchor_like_web_reference() {
    let current_anchor = Date::new(2026, 7, 15).expect("test date should be valid");
    let event_start_at = dt(2026, 5, 4, 9, 0);

    assert_eq!(
        calendar_anchor_after_event_dialog_open(current_anchor, event_start_at),
        current_anchor
    );
}

#[test]
fn normalize_event_form_times_should_extend_end_after_start() {
    let start = dt(2026, 5, 4, 9, 0);
    let end = dt(2026, 5, 4, 8, 0);
    assert_eq!(
        normalize_event_form_times(start, end, false),
        (start, dt(2026, 5, 4, 10, 0))
    );
}

#[test]
fn normalize_event_form_times_should_convert_all_day_to_midnight_range() {
    let start = dt(2026, 5, 4, 9, 30);
    let end = dt(2026, 5, 4, 12, 0);
    assert_eq!(
        normalize_event_form_times(start, end, true),
        (dt(2026, 5, 4, 0, 0), dt(2026, 5, 5, 0, 0))
    );
}

#[test]
fn event_form_times_from_inputs_should_match_web_invalid_datetime_fallbacks() {
    let fallback_now = dt(2026, 5, 4, 9, 2);
    assert_eq!(
        event_form_times_from_inputs("not-a-date", "also-bad", false, fallback_now),
        (dt(2026, 5, 4, 9, 30), dt(2026, 5, 4, 10, 30))
    );
    assert_eq!(
        event_form_times_from_inputs("2026-05-04T11:00", "also-bad", false, fallback_now),
        (dt(2026, 5, 4, 11, 0), dt(2026, 5, 4, 12, 0))
    );
    assert_eq!(
        event_form_times_from_inputs("not-a-date", "also-bad", true, fallback_now),
        (dt(2026, 5, 4, 0, 0), dt(2026, 5, 5, 0, 0))
    );
}

#[test]
fn work_item_due_on_should_match_local_date_string() {
    let item = DesktopWorkItem {
        source: None,
        id: "task-1".to_string(),
        project_id: None,
        title: "Ship parity".to_string(),
        description: None,
        status: DesktopWorkItemStatus::Todo,
        priority: DesktopPriority::Medium,
        due_date: Some("2026-05-04".to_string()),
        planning: WorkItemPlanning::default(),
        updated_at: EpochMs::UNIX_EPOCH,
    };

    assert!(work_item_due_on(
        &item,
        Date::new(2026, 5, 4).expect("test date should be valid")
    ));
}

#[test]
fn format_desktop_due_date_should_match_web_relative_labels() {
    let today = Date::new(2026, 5, 4).expect("test date should be valid");

    assert_eq!(
        format_desktop_due_date("2026-05-04", today).map(|(label, _)| label),
        Some("today".to_string())
    );
    assert_eq!(
        format_desktop_due_date("2026-05-05", today).map(|(label, _)| label),
        Some("tomorrow".to_string())
    );
    assert_eq!(
        format_desktop_due_date("2026-05-06", today).map(|(label, _)| label),
        Some("May 6".to_string())
    );
    assert!(format_desktop_due_date("not-a-date", today).is_none());
}

#[test]
fn project_task_count_should_only_count_matching_project_items() {
    let mut first = work_item("task-1", DesktopWorkItemStatus::Todo);
    first.project_id = Some("project-1".to_string());
    let mut second = work_item("task-2", DesktopWorkItemStatus::Todo);
    second.project_id = Some("project-2".to_string());
    let mut third = work_item("task-3", DesktopWorkItemStatus::Todo);
    third.project_id = Some("project-1".to_string());

    assert_eq!(project_task_count(&[first, second, third], "project-1"), 2);
}

#[test]
fn selected_project_name_should_match_web_missing_project_fallback() {
    let projects = vec![DesktopProject {
        id: "project-1".to_string(),
        name: "Roadmap".to_string(),
    }];

    assert_eq!(selected_project_name_like_web(&projects, None), "All tasks");
    assert_eq!(
        selected_project_name_like_web(&projects, Some("project-1")),
        "Roadmap"
    );
    assert_eq!(
        selected_project_name_like_web(&projects, Some("missing")),
        "Project"
    );
}

#[test]
fn project_delete_prompt_should_match_web_pluralization() {
    assert_eq!(
        project_delete_prompt("Roadmap", 1),
        "Delete project \"Roadmap\" and 1 task?"
    );
    assert_eq!(
        project_delete_prompt("Roadmap", 2),
        "Delete project \"Roadmap\" and 2 tasks?"
    );
}

#[test]
fn move_work_item_to_status_should_update_matching_item() {
    let mut items = vec![work_item("task-1", DesktopWorkItemStatus::Todo)];

    assert!(move_work_item_to_status(
        &mut items,
        "task-1",
        DesktopWorkItemStatus::Done
    ));
    assert_eq!(items[0].status, DesktopWorkItemStatus::Done);
    assert!(items[0].updated_at > EpochMs::UNIX_EPOCH);
}

#[test]
fn move_work_item_to_status_should_noop_when_status_already_matches() {
    let mut items = vec![work_item("task-1", DesktopWorkItemStatus::Todo)];

    assert!(!move_work_item_to_status(
        &mut items,
        "task-1",
        DesktopWorkItemStatus::Todo
    ));
    assert_eq!(items[0].updated_at, EpochMs::UNIX_EPOCH);
}

#[test]
fn move_work_item_to_status_should_noop_when_item_is_missing() {
    let mut items = vec![work_item("task-1", DesktopWorkItemStatus::Todo)];

    assert!(!move_work_item_to_status(
        &mut items,
        "missing",
        DesktopWorkItemStatus::Done
    ));
    assert_eq!(items[0].status, DesktopWorkItemStatus::Todo);
}

#[test]
fn activation_keys_should_match_web_button_keyboard_behavior() {
    assert!(is_web_checkbox_activation_key("space"));
    assert!(!is_web_checkbox_activation_key("enter"));
}

#[test]
fn snap_timegrid_offset_seconds_should_snap_to_fifteen_minutes() {
    assert_eq!(
        snap_timegrid_offset_seconds(DESKTOP_HOUR_ROW_PX * 1.20),
        4500
    );
}

#[test]
fn move_timegrid_event_to_should_snap_and_preserve_duration() {
    let mut event = event("event", dt(2026, 5, 4, 9, 0), dt(2026, 5, 4, 10, 30));
    let date = Date::new(2026, 5, 5).expect("test date should be valid");
    let pointer_y = DESKTOP_HOUR_ROW_PX * 13.18 + 8.0;

    assert!(move_timegrid_event_to(&mut event, date, pointer_y, 8.0));
    assert_eq!(event.start_at, dt(2026, 5, 5, 13, 15));
    assert_eq!(event.end_at, dt(2026, 5, 5, 14, 45));
}

#[test]
fn move_timegrid_event_to_should_preserve_short_duration_like_web() {
    let mut event = event("event", dt(2026, 5, 4, 9, 0), dt(2026, 5, 4, 9, 10));
    let date = Date::new(2026, 5, 5).expect("test date should be valid");
    let pointer_y = DESKTOP_HOUR_ROW_PX * 13.18;

    assert!(move_timegrid_event_to(&mut event, date, pointer_y, 0.0));
    assert_eq!(event.start_at, dt(2026, 5, 5, 13, 15));
    assert_eq!(event.end_at, dt(2026, 5, 5, 13, 25));
}

#[test]
fn move_timegrid_event_to_should_clamp_inside_target_day() {
    let mut event = event("event", dt(2026, 5, 4, 22, 30), dt(2026, 5, 5, 1, 0));
    let date = Date::new(2026, 5, 6).expect("test date should be valid");

    assert!(move_timegrid_event_to(
        &mut event,
        date,
        DESKTOP_HOUR_ROW_PX * 23.75,
        0.0
    ));
    assert_eq!(event.start_at, dt(2026, 5, 6, 21, 30));
    assert_eq!(event.end_at, dt(2026, 5, 7, 0, 0));
}

#[test]
fn resize_timegrid_event_end_to_should_snap_and_enforce_min_duration() {
    let mut event = event("event", dt(2026, 5, 4, 9, 0), dt(2026, 5, 4, 10, 0));
    let date = Date::new(2026, 5, 4).expect("test date should be valid");

    assert!(resize_timegrid_event_end_to(
        &mut event,
        date,
        DESKTOP_HOUR_ROW_PX * 9.05
    ));
    assert_eq!(event.end_at, dt(2026, 5, 4, 9, 15));
}

#[test]
fn lay_out_timegrid_events_should_split_overlapping_events_into_lanes() {
    let date = Date::new(2026, 5, 4).expect("test date should be valid");
    let events = vec![
        event("a", dt(2026, 5, 4, 9, 0), dt(2026, 5, 4, 10, 0)),
        event("b", dt(2026, 5, 4, 9, 30), dt(2026, 5, 4, 10, 30)),
        event("c", dt(2026, 5, 4, 11, 0), dt(2026, 5, 4, 12, 0)),
    ];

    let laid_out = lay_out_timegrid_events(&events, date);

    assert_eq!(
        laid_out
            .iter()
            .map(|event| (event.event.id.as_str(), event.lane, event.lanes))
            .collect::<Vec<_>>(),
        vec![("a", 0, 2), ("b", 1, 2), ("c", 0, 2)]
    );
}

#[test]
fn lay_out_timegrid_events_should_preserve_same_start_order_like_web_reference() {
    let date = Date::new(2026, 5, 4).expect("test date should be valid");
    let events = vec![
        event("long", dt(2026, 5, 4, 9, 0), dt(2026, 5, 4, 11, 0)),
        event("short", dt(2026, 5, 4, 9, 0), dt(2026, 5, 4, 10, 0)),
    ];

    let laid_out = lay_out_timegrid_events(&events, date);

    assert_eq!(
        laid_out
            .iter()
            .map(|event| (event.event.id.as_str(), event.lane, event.lanes))
            .collect::<Vec<_>>(),
        vec![("long", 0, 2), ("short", 1, 2)]
    );
}

#[test]
fn lay_out_timegrid_events_should_use_web_minimum_display_height() {
    let date = Date::new(2026, 5, 4).expect("test date should be valid");
    let events = vec![event("short", dt(2026, 5, 4, 9, 0), dt(2026, 5, 4, 9, 15))];

    let laid_out = lay_out_timegrid_events(&events, date);

    assert_eq!(DESKTOP_TIMEGRID_MIN_DISPLAY_SECONDS, 30 * 60);
    assert_eq!(DESKTOP_TIMEGRID_MIN_DISPLAY_PX, 20.0);
    assert_eq!(laid_out.len(), 1);
    assert_eq!(laid_out[0].height_px, 20.0);
}

#[test]
fn lay_out_timegrid_events_should_skip_all_day_events() {
    let date = Date::new(2026, 5, 4).expect("test date should be valid");
    let mut all_day = event("all-day", dt(2026, 5, 4, 0, 0), dt(2026, 5, 5, 0, 0));
    all_day.all_day = true;

    assert!(lay_out_timegrid_events(&[all_day], date).is_empty());
}

fn update_report(
    codex: (&str, &str),
    app: bruhs_models::updates::AppUpdateState,
    runs: Vec<bruhs_models::updates::ProviderRun>,
) -> bruhs_models::updates::UpdatesReport {
    use bruhs_models::agent::AgentProvider;
    use bruhs_models::updates::{
        detect_install, update_command, AppUpdate, CommandContext, ProviderUpdate,
        ProviderUpdateState, UpdatesReport,
    };
    let provider = |provider, installed: &str, latest: &str, path: &str| {
        let install = detect_install(provider, path, path);
        ProviderUpdate {
            provider,
            state: ProviderUpdateState::Unknown,
            installed: Some(installed.into()),
            latest: Some(latest.into()),
            binary_path: Some(path.into()),
            update_command: update_command(
                &install,
                &CommandContext {
                    resolved: path,
                    ..CommandContext::default()
                },
            ),
            install: Some(install),
            manual_hint: None,
            compat: None,
            error: None,
        }
        .settle()
    };
    UpdatesReport {
        checked_at: bruhs_models::time::EpochMs::now(),
        online: true,
        providers: vec![
            provider(
                AgentProvider::Claude,
                "2.1.319",
                "2.1.319",
                "/Users/a/.local/share/claude/versions/2.1.319",
            ),
            provider(
                AgentProvider::Codex,
                codex.0,
                codex.1,
                "/opt/homebrew/Caskroom/codex/0.166.0/bin/codex",
            ),
        ],
        app: AppUpdate {
            state: app,
            built_commit: Some("3c5dfc3378a291b5801baee78ce72a9b77bfcdab".into()),
            remote_commit: Some("e723466aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into()),
            remote_branch: Some("origin/main".into()),
            local_branch: None,
            repo_root: Some("/Users/a/bruhs-ai".into()),
            command: bruhs_models::updates::app_update_command(
                "/Users/a/bruhs-ai",
                app,
                true,
                "cargo run --release -p bruhs-desktop",
            ),
            error: None,
            release: None,
        },
        runs,
    }
}

fn update_run(
    id: u64,
    phase: bruhs_models::updates::RunPhase,
    outcome: Option<bruhs_models::updates::RunOutcome>,
) -> bruhs_models::updates::ProviderRun {
    bruhs_models::updates::ProviderRun {
        id,
        provider: bruhs_models::agent::AgentProvider::Codex,
        phase,
        started_at: bruhs_models::time::EpochMs::now(),
        finished_at: outcome.map(|_| bruhs_models::time::EpochMs::now()),
        command: Some("brew upgrade --cask codex".into()),
        last_line: Some("==> Upgrading codex".into()),
        from_version: Some("0.166.0".into()),
        to_version: Some("0.167.0".into()),
        outcome,
        message: outcome.map(|_| "Update command exited with code 1: offline".into()),
        output: "==> Upgrading codex\nError: offline".into(),
    }
}

/// Web `SidebarUpdateButton`, `UpdateConfirmDialog` and Settings → Updates.
/// The tests never confirm an update or click Check now: those run real
/// installers and checks.
fn assert_hover_corners(
    cx: &mut gpui::VisualTestContext,
    selector: &'static str,
    top: f32,
    bottom: f32,
) {
    hover_debug_selector(cx, selector);
    cx.run_until_parked();
    let row = rendered_bounds(cx, selector);
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let row = row.scale(scale);
        let hover = window
            .painted_quads()
            .into_iter()
            .find(|quad| {
                quad.bounds.contains(&row.center())
                    && (quad.bounds.size.height - row.size.height).as_f32().abs() <= 1.0
                    // Ghost hover is the theme's `fill-hover` role.
                    && quad.background == theme::fill_hover().into()
            })
            .unwrap_or_else(|| panic!("{selector} should paint a hover background"));
        let top = gpui::px(top).scale(scale);
        let bottom = gpui::px(bottom).scale(scale);
        assert_eq!(
            hover.corner_radii,
            gpui::Corners {
                top_left: top,
                top_right: top,
                bottom_left: bottom,
                bottom_right: bottom,
            }
        );
    });
}

#[gpui::test]
fn advanced_hover_follows_the_provider_card(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(860.)));
    workspace.update_in(cx, |ws, w, cx| {
        ws.open_settings(&OpenSettings, w, cx);
        ws.set_settings_section(super::SettingsSection::Updates, cx);
    });
    cx.run_until_parked();
    assert_hover_corners(cx, "provider-health-advanced", 0., 13.);
    click_debug_selector(cx, "provider-health-advanced");
    cx.run_until_parked();
    assert_hover_corners(cx, "provider-health-advanced", 0., 0.);
}

#[gpui::test]
fn desktop_update_pills_dialog_and_settings_should_match_web(cx: &mut gpui::TestAppContext) {
    use bruhs_models::updates::{AppUpdateState, RunOutcome, RunPhase};
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });
    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    let seed = |cx: &mut gpui::VisualTestContext, report| {
        workspace.update_in(cx, |workspace, _window, cx| {
            workspace
                .updates
                .update(cx, |updates, cx| updates.set_report_for_test(report, cx));
        });
        cx.run_until_parked();
    };

    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-sidebar-update");
    seed(
        cx,
        update_report(("0.166.0", "0.166.0"), AppUpdateState::UpToDate, vec![]),
    );
    assert_no_rendered_bounds(cx, "desktop-sidebar-update");

    assert_no_rendered_bounds(cx, "desktop-sidebar-check-updates");

    // Updating Codex requires confirmation.
    seed(
        cx,
        update_report(("0.166.0", "0.167.0"), AppUpdateState::Behind, vec![]),
    );
    assert_no_rendered_bounds(cx, "desktop-sidebar-check-updates");
    click_debug_selector(cx, "desktop-sidebar-update");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-update-confirm");
    assert_hover_corners(cx, "desktop-update-confirm-provider-codex", 0.0, 7.0);
    let label = rendered_bounds(cx, "desktop-settings-row-update-app-label");
    let control = rendered_bounds(cx, "desktop-settings-row-update-app-control");
    assert!(
        control.top() >= label.bottom(),
        "version and actions should stack in the update dialog"
    );
    click_debug_selector(cx, "desktop-update-confirm-cancel");
    cx.run_until_parked();
    workspace.update_in(cx, |ws, window, _| {
        assert!(ws.modal_focus.restart_sidebar.is_focused(window))
    });
    keys::press(cx, "enter");
    assert_rendered_bounds(cx, "desktop-update-confirm");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    workspace.update_in(cx, |ws, window, _| {
        assert!(ws.modal_focus.restart_sidebar.is_focused(window))
    });

    assert_no_rendered_bounds(cx, "desktop-update-confirm");
    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(workspace
            .updates
            .read(cx)
            .report
            .as_ref()
            .unwrap()
            .runs
            .is_empty());
    });

    // Provider-only and desktop-only updates both expose the desktop status in the modal.
    for (provider, app, can_update_providers) in [
        (("0.166.0", "0.167.0"), AppUpdateState::UpToDate, true),
        (("0.167.0", "0.167.0"), AppUpdateState::Behind, false),
    ] {
        let mut report = update_report(provider, app, vec![]);
        if can_update_providers {
            let mut claude = report.providers[0].clone();
            claude.latest = Some("2.1.320".into());
            report.providers[0] = claude.settle();
        }
        seed(cx, report);
        click_debug_selector(cx, "desktop-sidebar-update");
        cx.run_until_parked();
        let app = rendered_bounds(cx, "desktop-update-confirm-app");
        if can_update_providers {
            assert_rendered_bounds(cx, "desktop-update-confirm-run");
            let providers = rendered_bounds(cx, "desktop-update-confirm-providers");
            assert!(providers.contains(&app.center()));
            assert!(
                app.bottom() <= rendered_bounds(cx, "desktop-update-confirm-provider-claude").top()
            );
            assert_no_rendered_bounds(cx, "desktop-update-confirm-command-codex");
            assert_no_rendered_bounds(cx, "desktop-update-confirm-command-claude");
            assert_hover_corners(cx, "desktop-update-confirm-provider-claude", 0.0, 0.0);
            assert_hover_corners(cx, "desktop-update-confirm-provider-codex", 0.0, 7.0);

            click_debug_selector(cx, "desktop-update-confirm-provider-claude");
            let claude_command = rendered_bounds(cx, "desktop-update-confirm-command-claude");
            assert!(
                claude_command.bottom()
                    <= rendered_bounds(cx, "desktop-update-confirm-provider-codex").top()
            );
            assert_no_rendered_bounds(cx, "desktop-update-confirm-command-codex");

            click_debug_selector(cx, "desktop-update-confirm-provider-codex");
            let codex_command = rendered_bounds(cx, "desktop-update-confirm-command-codex");
            assert_hover_corners(cx, "desktop-update-confirm-provider-codex", 0.0, 0.0);
            assert!(
                codex_command.bottom()
                    <= rendered_bounds(cx, "desktop-update-confirm-providers").bottom()
            );
            keys::press(cx, "space");
            assert_no_rendered_bounds(cx, "desktop-update-confirm-command-codex");
            assert_rendered_bounds(cx, "desktop-update-confirm-command-claude");

            hover_debug_selector(cx, "desktop-update-session-info");
            cx.run_until_parked();
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(500));
            cx.run_until_parked();
            assert_rendered_bounds(cx, "tooltip-bubble");

            workspace.update_in(cx, |ws, window, cx| ws.modal_focus.close.focus(window, cx));
            cx.run_until_parked();
            keys::press(cx, "shift-tab");
            workspace.update_in(cx, |ws, window, _| {
                assert!(ws.modal_focus.update_session_info.is_focused(window));
            });
            assert_rendered_bounds(cx, "tooltip-bubble");
            keys::press(cx, "tab");
            assert_no_rendered_bounds(cx, "tooltip-bubble");
        } else {
            assert_no_rendered_bounds(cx, "desktop-update-confirm-run");
            assert_no_rendered_bounds(cx, "desktop-update-session-info");
        }
        click_debug_selector(cx, "desktop-update-confirm-cancel");
        cx.run_until_parked();
    }
    seed(
        cx,
        update_report(("0.166.0", "0.167.0"), AppUpdateState::Behind, vec![]),
    );

    // Settings rows: Update now and its copy button, the app command.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_settings(&OpenSettings, window, cx);
        workspace.set_settings_section(super::SettingsSection::Updates, cx);
    });
    cx.run_until_parked();
    click_debug_selector(cx, "provider-select-codex");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-settings-row-update-checks");
    assert_no_rendered_bounds(cx, "desktop-settings-row-update-claude");
    assert_no_rendered_bounds(cx, "desktop-settings-row-update-codex");
    assert_rendered_bounds(cx, "desktop-settings-update-codex");
    assert_rendered_bounds(cx, "desktop-settings-copy-codex");
    assert_no_rendered_bounds(cx, "desktop-settings-update-claude");
    assert_no_rendered_bounds(cx, "desktop-settings-update-command");
    assert_no_rendered_bounds(cx, "desktop-settings-update-compat");

    // A known-broken Codex warns on its card.
    seed(
        cx,
        update_report(("0.140.0", "0.140.0"), AppUpdateState::UpToDate, vec![]),
    );
    assert_rendered_bounds(cx, "desktop-settings-update-compat");

    // A run in progress shows its step on the card and in the sidebar.
    seed(
        cx,
        update_report(
            ("0.166.0", "0.167.0"),
            AppUpdateState::UpToDate,
            vec![update_run(7, RunPhase::Running, None)],
        ),
    );
    assert_rendered_bounds(cx, "desktop-settings-update-progress");
    assert_no_rendered_bounds(cx, "desktop-settings-update-codex");
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.close_transient_surfaces();
        cx.notify();
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-sidebar-update");
    // Like theme `.spinner`, its loader slows to 1.2s a turn with reduced
    // motion (the default until the system says otherwise) rather than
    // stopping, and turns every 600ms with full motion.
    assert_rendered_bounds(cx, "desktop-sidebar-update-spinner-reduced");
    workspace.update_in(cx, |_workspace, _window, cx| {
        crate::motion::set_reduced_motion(false, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-sidebar-update-spinner-animated");
    assert_no_rendered_bounds(cx, "desktop-sidebar-update-spinner-reduced");
    workspace.update_in(cx, |_workspace, _window, cx| {
        crate::motion::set_reduced_motion(true, cx);
        cx.notify();
    });

    // A failed run stays until dismissed.
    seed(
        cx,
        update_report(
            ("0.166.0", "0.167.0"),
            AppUpdateState::UpToDate,
            vec![update_run(7, RunPhase::Done, Some(RunOutcome::Failed))],
        ),
    );
    assert_rendered_bounds(cx, "desktop-sidebar-update-dismiss");
    click_debug_selector(cx, "desktop-sidebar-update-dismiss");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, cx| {
        assert!(workspace.updates.read(cx).dismissed.contains(&7));
    });
    // Dismissed, it falls back to Update (Codex is still behind).
    assert_no_rendered_bounds(cx, "desktop-sidebar-update-dismiss");
    assert_rendered_bounds(cx, "desktop-sidebar-update");

    // Only the app behind: the pill opens Settings → Updates, where the
    // dismissed failure is still on the card.
    seed(
        cx,
        update_report(
            ("0.167.0", "0.167.0"),
            AppUpdateState::RebuildNeeded,
            vec![update_run(7, RunPhase::Done, Some(RunOutcome::Failed))],
        ),
    );
    click_debug_selector(cx, "desktop-sidebar-update");
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _window, _cx| {
        assert!(workspace.settings_visible());
        assert_eq!(workspace.settings_section, super::SettingsSection::About);
    });
    assert_rendered_bounds(cx, "desktop-settings-update-command");

    assert_no_rendered_bounds(cx, "desktop-settings-row-updates-status");
    assert_no_rendered_bounds(cx, "desktop-settings-updates-check-now");
}

#[gpui::test]
fn settings_combined_update_requires_confirmation_and_returns_to_settings(
    cx: &mut gpui::TestAppContext,
) {
    use super::updates_ui::AppInstall;
    use bruhs_models::updates::AppUpdateState;
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    workspace.update_in(cx, |ws, window, cx| {
        ws.updates.update(cx, |u, cx| {
            u.bundle = Some("Fixture.app".into());
            u.install = AppInstall::Ready {
                version: "0.2.0".into(),
                staged: "Staged.app".into(),
                restart_error: None,
            };
            u.set_report_for_test(
                update_report(("0.166.0", "0.167.0"), AppUpdateState::Behind, vec![]),
                cx,
            );
        });
        ws.open_settings(&OpenSettings, window, cx);
        ws.set_settings_section(super::SettingsSection::Updates, cx);
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-settings-updates-update-all");
    workspace.update_in(cx, |ws, window, _| {
        assert!(ws.modal_focus.update_cancel.is_focused(window))
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    workspace.update_in(cx, |ws, window, _| {
        assert!(ws.settings_visible());
        assert!(ws.modal_focus.update_all.is_focused(window));
    });
    click_debug_selector(cx, "desktop-settings-updates-update-all");
    assert_rendered_bounds(cx, "desktop-update-confirm-run");
    assert_rendered_bounds(cx, "desktop-combined-update-table");
    assert_rendered_bounds(cx, "desktop-settings-row-update-app");
    assert_rendered_bounds(cx, "desktop-update-confirm-app");
    assert_rendered_bounds(cx, "desktop-update-select-bruhs");
    click_debug_selector(cx, "desktop-combined-update-details");
    assert_no_rendered_bounds(cx, "desktop-update-confirm-app");
    click_debug_selector(cx, "desktop-combined-update-details");
    assert_rendered_bounds(cx, "desktop-update-confirm-app");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    workspace.update_in(cx, |ws, window, cx| {
        assert!(ws.settings_visible());
        assert!(ws.modal_focus.update_all.is_focused(window));
        assert!(ws.updates.read(cx).report.as_ref().unwrap().runs.is_empty());
    });
    workspace.update_in(cx, |ws, _, cx| {
        ws.meetings_hub.update(cx, |hub, cx| {
            hub.show_update_notice("Restart deferred.".into(), false, cx);
        });
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-hub-notice-dismiss");
    workspace.update_in(cx, |ws, window, cx| {
        assert!(ws.settings_visible());
        assert!(ws.meetings_hub.read(cx).notice.is_none());
        assert!(ws.modal_start_focus_handle.is_focused(window));
    });
}

/// A downloaded release prompts to restart. Later closes the confirmation.
#[gpui::test]
fn desktop_restart_to_update_should_confirm_first(cx: &mut gpui::TestAppContext) {
    use bruhs_models::updates::AppUpdateState;
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        let state = DesktopState::new().expect("desktop state should initialize");
        cx.set_global(state);
    });
    let workspace_cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let workspace_for_window = workspace_cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *workspace_for_window.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = workspace_cell
        .borrow()
        .clone()
        .expect("workspace entity should be captured");
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.updates.update(cx, |updates, cx| {
            let mut report = update_report(("0.167.0", "0.167.0"), AppUpdateState::Behind, vec![]);
            report.app.release = Some(bruhs_models::updates::ReleaseUpdate {
                current_version: "0.1.0".into(),
                latest_version: Some("0.2.0".into()),
                release_url: None,
                download_url: None,
                sha256: None,
            });
            updates.set_report_for_test(report, cx);
            updates.install = super::updates_ui::AppInstall::Ready {
                version: "0.2.0".into(),
                staged: std::path::PathBuf::from("/nonexistent/Bruhs.app"),
                restart_error: None,
            };
        });
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-sidebar-update");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-restart-confirm");
    click_debug_selector(cx, "desktop-restart-confirm-later");
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-restart-confirm");
    // A staged app and an outdated provider share the sidebar dialog.
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.updates.update(cx, |updates, cx| {
            let mut report = updates.report.clone().expect("release report");
            report.providers =
                update_report(("0.166.0", "0.167.0"), AppUpdateState::Behind, vec![]).providers;
            updates.set_report_for_test(report, cx);
        });
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-sidebar-update");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-update-confirm-run");
    assert_rendered_bounds(cx, "desktop-settings-restart-update");
    click_debug_selector(cx, "desktop-update-confirm-cancel");
    cx.run_until_parked();
    // Still offered from the sidebar and Settings.
    assert_rendered_bounds(cx, "desktop-sidebar-update");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_settings(&OpenSettings, window, cx);
        workspace.set_settings_section(super::SettingsSection::About, cx);
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-settings-restart-update");
    // The version's changelog entry sits beside Restart.
    assert_rendered_bounds(cx, "desktop-settings-release-notes");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.set_settings_section(super::SettingsSection::About, cx);
        workspace.select_settings_option("settings-update-track", "nightly", window, cx);
        assert_eq!(
            workspace.snapshot(cx).update_track,
            Some(super::updates_ui::UpdateTrack::Nightly)
        );
        assert!(matches!(
            workspace.updates.read(cx).install,
            super::updates_ui::AppInstall::Idle
        ));
        assert!(workspace.updates.read(cx).report.is_none());
    });
}

#[gpui::test]
fn desktop_update_dialog_displays_native_package_download_states(cx: &mut gpui::TestAppContext) {
    use super::updates_ui::AppInstall;
    use bruhs_core::updates::release::{StageProgress, UpdatePackage};
    use bruhs_models::updates::{AppUpdateState, ReleaseUpdate};

    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    let updates = workspace.read_with(cx, |workspace, _| workspace.updates.clone());
    let mut report = update_report(("0.167.0", "0.167.0"), AppUpdateState::Behind, vec![]);
    report.app.command = None;
    report.app.release = Some(ReleaseUpdate {
        current_version: "0.3.0".into(),
        latest_version: Some("0.4.0".into()),
        release_url: Some("https://example.invalid/releases".into()),
        download_url: Some("https://example.invalid/package".into()),
        sha256: Some("0".repeat(64)),
    });
    for package in [
        UpdatePackage::WindowsInstaller,
        UpdatePackage::DebianPackage,
    ] {
        updates.update(cx, |updates, cx| {
            updates.bundle = None;
            updates.package = Some(package);
            updates.install = AppInstall::Idle;
            updates.set_report_for_test(report.clone(), cx);
        });
        cx.run_until_parked();
        click_debug_selector(cx, "desktop-sidebar-update");
        cx.run_until_parked();
        assert_rendered_bounds(cx, "desktop-settings-download-package");
        assert_no_rendered_bounds(cx, "desktop-settings-release-download");

        updates.update(cx, |updates, cx| {
            updates.install = AppInstall::Staging {
                version: "0.4.0".into(),
                progress: StageProgress::Verifying,
            };
            cx.notify();
        });
        cx.run_until_parked();
        assert_rendered_bounds(cx, "desktop-settings-update-progress");
        assert_no_rendered_bounds(cx, "desktop-settings-download-package");

        updates.update(cx, |updates, cx| {
            updates.install = AppInstall::PackageSaved {
                version: "0.4.0".into(),
                path: package.asset_name().into(),
            };
            cx.notify();
        });
        cx.run_until_parked();
        assert_rendered_bounds(cx, "desktop-settings-show-update-package");
        assert_no_rendered_bounds(cx, "desktop-settings-restart-update");
        click_debug_selector(cx, "desktop-update-confirm-cancel");
        cx.run_until_parked();
    }
    updates.update(cx, |updates, cx| {
        report.app.release.as_mut().unwrap().sha256 = None;
        updates.install = AppInstall::Idle;
        updates.set_report_for_test(report, cx);
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-sidebar-update");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-settings-release-download");
    assert_no_rendered_bounds(cx, "desktop-settings-download-package");
}

#[gpui::test]
fn desktop_update_retries_on_demand_and_retains_a_staged_restart(cx: &mut gpui::TestAppContext) {
    use super::updates_ui::AppInstall;
    use bruhs_core::updates::release::StageProgress;
    use bruhs_models::updates::{AppUpdateState, ReleaseUpdate};
    cx.executor().allow_parking();
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    let dir = bruhs_os::temp::tempdir().unwrap();
    let bundle = dir.path().join("Unsigned.app");
    std::fs::create_dir(&bundle).unwrap();
    let updates = workspace.read_with(cx, |workspace, _| workspace.updates.clone());
    let release = |state| {
        let mut report = update_report(("1", "1"), state, vec![]);
        report.app.command = None;
        report.app.release = Some(ReleaseUpdate {
            current_version: "0.1.0".into(),
            latest_version: Some("0.2.0".into()),
            release_url: Some("https://example.invalid/releases".into()),
            download_url: Some("http://127.0.0.1:0/update.zip".into()),
            sha256: Some("0".repeat(64)),
        });
        report
    };
    updates.update(cx, |u, cx| {
        u.bundle = Some(bundle);
        u.set_report_for_test(release(AppUpdateState::UpToDate), cx);
    });
    workspace.update_in(cx, |ws, w, cx| {
        ws.open_settings(&OpenSettings, w, cx);
        ws.set_settings_section(super::SettingsSection::About, cx);
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-about-check-update");
    assert_no_rendered_bounds(cx, "desktop-update-architecture");
    updates.update(cx, |u, cx| {
        u.translated = true;
        u.set_report_for_test(release(AppUpdateState::Behind), cx)
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-update-architecture");
    click_debug_selector(cx, "desktop-settings-stage-update");
    let failed_at = |cx: &mut gpui::VisualTestContext| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            cx.run_until_parked();
            match updates.read_with(cx, |u, _| u.install.clone()) {
                AppInstall::Failed { at, error, .. } if error.contains("Developer ID") => break at,
                AppInstall::Staging { .. } if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                state => panic!("expected an unsigned-bundle error, got {state:?}"),
            }
        }
    };
    let first = failed_at(cx);
    assert_rendered_bounds(cx, "desktop-settings-update-error");
    click_debug_selector(cx, "desktop-settings-stage-update");
    assert!(failed_at(cx) > first);
    updates.update(cx, |u, cx| {
        u.install = AppInstall::Staging {
            version: "0.2.0".into(),
            progress: StageProgress::Downloading(Some(46)),
        };
        cx.notify();
    });
    cx.run_until_parked();
    updates.update(cx, |u, cx| {
        // An offline refresh can finish while the verified-release download is in flight.
        let mut offline = release(AppUpdateState::Unknown);
        offline.online = false;
        u.set_report_for_test(offline, cx);
    });
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-sidebar-update");
    assert_no_rendered_bounds(cx, "desktop-sidebar-check-updates");
    assert_rendered_bounds(cx, "desktop-settings-update-progress");
    assert_no_rendered_bounds(cx, "desktop-settings-stage-update");
    updates.update(cx, |u, cx| {
        u.install = AppInstall::Ready {
            version: "0.2.0".into(),
            staged: dir.path().join("Staged.app"),
            restart_error: None,
        };
        cx.notify();
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-settings-restart-update");
    click_debug_selector(cx, "desktop-restart-confirm-run");
    updates.read_with(cx, |u, _| assert!(matches!(&u.install, AppInstall::Ready { restart_error: Some(error), .. } if error.contains("Developer ID"))));
    click_debug_selector(cx, "desktop-restart-confirm-later");
    assert_rendered_bounds(cx, "desktop-settings-about-version");
    workspace.update_in(cx, |ws, window, _| {
        assert!(ws.modal_focus.restart_row.is_focused(window))
    });
    keys::press(cx, "enter");
    assert_rendered_bounds(cx, "desktop-restart-confirm");
    cx.simulate_keystrokes("escape");
    assert_rendered_bounds(cx, "desktop-settings-about-version");
    assert_rendered_bounds(cx, "desktop-sidebar-update");
}

struct TaskControlGeometryHarness {
    workspace: Entity<Workspace>,
}

impl gpui::Render for TaskControlGeometryHarness {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        cx: &mut gpui::Context<'_, Self>,
    ) -> impl gpui::IntoElement {
        use gpui::div;
        use gpui::prelude::*;

        let tabs = self
            .workspace
            .update(cx, |workspace, cx| workspace.render_task_view_mode_tabs(cx));
        div().size_full().flex().items_start().child(tabs)
    }
}

#[gpui::test]
fn native_task_tabs_keep_content_still_during_keyboard_focus(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        cx.set_global(DesktopState::new().unwrap());
    });
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let harness = cx.new(|cx| TaskControlGeometryHarness {
            workspace: cx.new(|cx| Workspace::new(window, cx)),
        });
        bruhs_ui::Root::new(harness, window, cx)
    });
    cx.run_until_parked();
    let selectors = ["desktop-task-view-list", "desktop-task-view-board"];
    let before = selectors.map(|selector| cx.debug_bounds(selector).unwrap());
    for (index, selector) in selectors.into_iter().enumerate() {
        cx.simulate_mouse_move(before[index].center(), None, gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds(selector), Some(before[index]));
    }
    // A click focuses the first item; the arrow keys then move keyboard focus
    // (and the focus ring) across both without resizing either.
    cx.simulate_click(before[0].center(), gpui::Modifiers::default());
    cx.run_until_parked();
    for key in ["right", "left"] {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        cx.update(|window, _| assert!(window.last_input_was_keyboard()));
        for (index, selector) in selectors.into_iter().enumerate() {
            assert_eq!(
                cx.debug_bounds(selector),
                Some(before[index]),
                "focus resized {selector}"
            );
        }
    }
}

#[gpui::test]
fn saved_snooze_choices_set_the_selected_threads_wake_time(cx: &mut gpui::TestAppContext) {
    use super::snooze_options::Choice;
    let (workspace, cx, id, _) = thread_menu_workspace(cx);
    workspace.update_in(cx, |this, _, cx| {
        this.snooze_options = Some(vec![Choice::After { minutes: 135 }]);
        assert_eq!(this.snapshot(cx).snooze_options, this.snooze_options);
    });
    open_thread_menu_by_pointer(cx, &id);
    click_debug_selector(cx, "desktop-thread-menu-snooze");
    cx.run_until_parked();
    let choice = rendered_bounds(cx, "desktop-thread-snooze-0");
    let before = EpochMs::now().as_millis();
    cx.simulate_click(choice.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    workspace.update_in(cx, |this, _, _| {
        let until = this
            .threads
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .snoozed_until_ms
            .unwrap();
        assert!(
            (before + 135 * 60_000..=EpochMs::now().as_millis() + 135 * 60_000).contains(&until)
        );
    });
}

#[gpui::test]
fn update_confirm_preserves_the_layout_under_its_scrim(cx: &mut gpui::TestAppContext) {
    use super::SettingsSection;

    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    let updates = workspace.read_with(cx, |workspace, _| workspace.updates.clone());
    updates.update(cx, |updates, cx| {
        updates.set_report_for_test(
            update_report(
                ("0.166.0", "0.167.0"),
                bruhs_models::updates::AppUpdateState::UpToDate,
                vec![],
            ),
            cx,
        );
    });

    for width in [1720., 820.] {
        cx.simulate_resize(gpui::size(px(width), px(850.)));
        cx.run_until_parked();
        assert_eq!(
            workspace.read_with(cx, |workspace, _| workspace.details.inline),
            width == 1720.
        );
        if cx.debug_bounds("thread-details-card").is_none() {
            click_debug_selector(cx, "desktop-thread-details-toggle");
        }
        let details = rendered_bounds(cx, "thread-details-card");
        let composer = rendered_bounds(cx, "desktop-composer");
        click_debug_selector(cx, "desktop-sidebar-update");
        assert_rendered_bounds(cx, "desktop-modal-dialog");
        assert_eq!(rendered_bounds(cx, "thread-details-card"), details);
        assert_eq!(rendered_bounds(cx, "desktop-composer"), composer);
        keys::press(cx, "escape");
        assert_no_rendered_bounds(cx, "desktop-modal-dialog");
        assert_eq!(rendered_bounds(cx, "thread-details-card"), details);
        assert_eq!(rendered_bounds(cx, "desktop-composer"), composer);
    }

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_settings(&OpenSettings, window, cx);
        workspace.set_settings_section(SettingsSection::Updates, cx);
    });
    cx.run_until_parked();
    let settings = rendered_bounds(cx, "desktop-settings-dialog");
    assert!(workspace.read_with(cx, |workspace, _| workspace
        .blur_scrim
        .clear_bounds()
        .is_some()));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.activate_sidebar_update(true, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(rendered_bounds(cx, "desktop-settings-dialog"), settings);
    assert!(workspace.read_with(cx, |workspace, _| workspace
        .blur_scrim
        .clear_bounds()
        .is_none()));
}

#[gpui::test]
fn update_confirm_uses_responsive_panel_breakpoints(cx: &mut gpui::TestAppContext) {
    use bruhs_models::updates::AppUpdateState;
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    let updates = workspace.read_with(cx, |workspace, _| workspace.updates.clone());
    let report = update_report(("0.166.0", "0.167.0"), AppUpdateState::UpToDate, vec![]);
    updates.update(cx, |u, cx| u.set_report_for_test(report, cx));
    workspace.update_in(cx, |ws, _, cx| {
        ws.overlay = Some(Overlay::UpdateConfirm {
            from_settings: true,
            details_open: false,
            expanded_commands: Default::default(),
            toggled: Default::default(),
        });
        cx.notify();
    });

    // At 1040px and 640px: centered 576px dialog, 32px side-by-side footer buttons with 8px gap.
    for width in [1040.0_f32, 640.0_f32] {
        cx.simulate_resize(gpui::size(px(width), px(800.0)));
        cx.run_until_parked();
        let dialog = rendered_bounds(cx, "desktop-modal-dialog");
        let cancel = rendered_bounds(cx, "desktop-update-confirm-cancel");
        let run = rendered_bounds(cx, "desktop-update-confirm-run");
        assert!(
            (f32::from(dialog.size.width) - 576.0).abs() <= 1.0,
            "width={width}: expected 576px dialog, got {:?}",
            dialog.size.width
        );
        assert!(
            (f32::from(cancel.size.height) - theme::CONTROL_PX).abs() <= 1.0
                && (f32::from(run.size.height) - theme::CONTROL_PX).abs() <= 1.0,
            "width={width}: expected 32px buttons, got {:?} and {:?}",
            cancel.size.height,
            run.size.height
        );
        assert!(
            (f32::from(cancel.origin.y) - f32::from(run.origin.y)).abs() <= 1.0,
            "width={width}: expected side-by-side buttons, got y={:?} and {:?}",
            cancel.origin.y,
            run.origin.y
        );
        let gap = f32::from(run.left()) - f32::from(cancel.right());
        assert!(
            (gap - 8.0).abs() <= 1.0,
            "width={width}: expected 8px horizontal gap, got {gap}"
        );
    }

    // The compact dialog stays centered and stacks its actions.
    for (width, height) in [(639.0_f32, 800.0_f32), (540.0, 480.0)] {
        cx.simulate_resize(gpui::size(px(width), px(height)));
        cx.run_until_parked();
        let dialog = rendered_bounds(cx, "desktop-modal-dialog");
        let cancel = rendered_bounds(cx, "desktop-update-confirm-cancel");
        let run = rendered_bounds(cx, "desktop-update-confirm-run");
        assert!(dialog.left() > px(0.0) && dialog.right() < px(width));
        let center = gpui::point(px(width / 2.0), px(height / 2.0));
        let delta = dialog.center() - center;
        assert!(delta.x.abs() <= px(1.0) && delta.y.abs() <= px(1.0));
        assert!(
            (f32::from(cancel.size.height) - 36.0).abs() <= 1.0
                && (f32::from(run.size.height) - 36.0).abs() <= 1.0,
            "width={width}: expected 36px stacked buttons, got {:?} and {:?}",
            cancel.size.height,
            run.size.height
        );
        let gap = f32::from(run.top()) - f32::from(cancel.bottom());
        assert!(
            (gap - 8.0).abs() <= 1.0,
            "width={width}: expected 8px vertical gap, got {gap}"
        );
    }
}

#[gpui::test]
fn update_confirm_keeps_details_and_actions_reachable_at_high_zoom(cx: &mut gpui::TestAppContext) {
    use bruhs_models::updates::AppUpdateState;
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    let report = update_report(("0.166.0", "0.167.0"), AppUpdateState::UpToDate, vec![]);
    workspace.update_in(cx, |ws, window, cx| {
        ws.updates
            .update(cx, |updates, cx| updates.set_report_for_test(report, cx));
        ws.open_settings(&OpenSettings, window, cx);
        ws.set_settings_section(super::SettingsSection::About, cx);
    });

    cx.simulate_resize(gpui::size(gpui::px(640.0), gpui::px(480.0)));
    for zoom in [2.5, 3.0] {
        workspace.update_in(cx, |ws, window, cx| {
            ws.set_zoom(zoom, window, cx);
            ws.activate_sidebar_update(true, window, cx);
        });
        cx.run_until_parked();

        let dialog = rendered_bounds(cx, "desktop-modal-dialog");
        let cancel = rendered_bounds(cx, "desktop-update-confirm-cancel");
        let update = rendered_bounds(cx, "desktop-update-confirm-run");
        let scroll = workspace.read_with(cx, |ws, _| ws.modal_scroll.clone());
        let body = scroll.bounds();
        assert!(dialog.top() >= gpui::px(0.0) && dialog.bottom() <= gpui::px(480.0));
        for target in [cancel, update] {
            assert!(
                target.left() >= dialog.left()
                    && target.right() <= dialog.right()
                    && target.top() >= body.bottom()
                    && target.bottom() <= dialog.bottom(),
                "zoom {zoom}: action {target:?} must fit below the details in {dialog:?}"
            );
        }
        assert!(
            body.size.height >= gpui::px(theme::CONTROL_PX * zoom),
            "zoom {zoom}: update details need room to show at least one control"
        );
        assert!(scroll.max_offset().y > gpui::px(0.0));
        let start = scroll.offset().y;
        keys::press(cx, "pagedown");
        assert!(
            scroll.offset().y < start,
            "Page Down scrolls update details"
        );
        assert_eq!(rendered_bounds(cx, "desktop-update-confirm-run"), update);
        keys::press(cx, "pageup");
        assert_eq!(scroll.offset().y, start);

        keys::press(cx, "tab");
        assert!(workspace.update_in(cx, |ws, window, cx| {
            ws.modal_start_focus_handle.contains_focused(window, cx)
        }));
        keys::press(cx, "escape");
        assert_no_rendered_bounds(cx, "desktop-update-confirm-run");
        assert!(workspace.update_in(cx, |ws, window, _| {
            ws.settings_visible() && ws.modal_focus.update_all.is_focused(window)
        }));
    }
    workspace.update_in(cx, |ws, window, cx| ws.set_zoom(1.0, window, cx));
}

#[gpui::test]
fn desktop_sidebar_project_filter_searches_extends_and_clears_without_switching_chat(
    cx: &mut gpui::TestAppContext,
) {
    let (workspace, cx, general, alpha) = thread_menu_workspace(cx);
    let beta = workspace.update_in(cx, |ws, window, cx| {
        for (name, path) in [("Alpha", "/tmp/alpha"), ("Beta", "/tmp/beta")] {
            ws.remember_project(
                DesktopProjectLocation {
                    name: name.into(),
                    path: path.into(),
                },
                cx,
            );
        }
        let thread = ws.build_project_thread("Beta".into(), "/tmp/beta".into(), window, cx);
        let id = thread.id.clone();
        ws.threads.push(thread);
        cx.notify();
        id
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-sidebar-new-project");
    cx.simulate_input("Alpha");
    keys::press(cx, "enter");
    assert_no_rendered_bounds(cx, "desktop-sidebar-project-filter-menu");
    assert_rendered_bounds(cx, thread_row_debug_selector(&alpha));
    assert_no_rendered_bounds(cx, thread_row_debug_selector(&beta));
    assert_no_rendered_bounds(cx, thread_row_debug_selector(&general));
    workspace.read_with(cx, |ws, _| {
        assert_eq!(ws.active_thread_id.as_deref(), Some(general.as_str()))
    });

    click_debug_selector(cx, "desktop-sidebar-new-project");
    cx.simulate_input("Beta");
    keys::press(cx, "shift-enter");
    assert_rendered_bounds(cx, "desktop-sidebar-project-filter-menu");
    assert_rendered_bounds(cx, thread_row_debug_selector(&alpha));
    assert_rendered_bounds(cx, thread_row_debug_selector(&beta));
    assert_no_rendered_bounds(cx, thread_row_debug_selector(&general));
    keys::press(cx, "escape");
    assert_no_rendered_bounds(cx, "desktop-sidebar-project-filter-menu");
    assert!(workspace.update_in(cx, |ws, window, _| ws
        .sidebar_project_filter_focus
        .is_focused(window)));

    click_debug_selector(cx, "desktop-sidebar-new-project");
    click_debug_selector(cx, "desktop-sidebar-project-filter-row-1");
    assert_rendered_bounds(cx, thread_row_debug_selector(&general));
    workspace.read_with(cx, |ws, cx| {
        assert!(ws.snapshot(cx).sidebar_project_filter.is_empty())
    });

    click_debug_selector(cx, "desktop-sidebar-new-project");
    cx.simulate_input("Alpha");
    keys::press(cx, "enter");
    click_debug_selector(cx, "desktop-sidebar-new-thread");
    workspace.read_with(cx, |ws, cx| {
        assert_eq!(
            ws.active_thread().expect("new thread").project_path,
            "/tmp/alpha"
        );
        assert_eq!(ws.snapshot(cx).sidebar_project_filter.len(), 1);
    });
}

#[gpui::test]
fn the_tasks_bar_narrows_inside_the_top_bar(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        cx.set_global(DesktopState::new().expect("desktop state should initialize"));
    });
    let cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let captured = cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *captured.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = cell.borrow().clone().expect("workspace");
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Tasks;
        workspace.sidebar_visible = true;
        workspace.task_view_mode = DesktopTaskViewMode::List;
        cx.notify();
    });
    for width in [1280.0, 900.0, 640.0, 420.0] {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(800.0)));
        cx.run_until_parked();
        let bar = cx
            .debug_bounds("desktop-workspace-navigation")
            .expect("the top bar");
        let mut controls = vec!["desktop-task-open-create"];
        controls.push(if cx.debug_bounds("desktop-task-view-list").is_some() {
            "desktop-task-view-list"
        } else {
            "desktop-task-view-menu"
        });
        if cx.debug_bounds("desktop-task-open-projects").is_some() {
            controls.push("desktop-task-open-projects");
        }
        for control in controls {
            let bounds = cx.debug_bounds(control).expect(control);
            assert!(
                bounds.top() >= bar.top()
                    && bounds.bottom() <= bar.bottom()
                    && bounds.right() <= bar.right(),
                "{control} at {width}: {bounds:?} outside {bar:?}"
            );
        }
        if width < 700.0 {
            assert!(
                cx.debug_bounds("desktop-task-view-menu").is_some(),
                "narrow, List and Board are a menu"
            );
        }
    }
    // The menu works from the keyboard: Enter on the focused trigger
    // opens it, Down lands on List, a second Down on Board.
    click_debug_selector(cx, "desktop-task-view-menu");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.task_view_mode_menu_open, "Enter opens the menu");
    });
    cx.simulate_keystrokes("down down enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.task_view_mode, DesktopTaskViewMode::Board);
        assert!(!workspace.task_view_mode_menu_open);
    });
}

#[gpui::test]
fn a_narrow_bar_truncates_the_subtitle_before_the_title(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        cx.set_global(DesktopState::new().expect("desktop state should initialize"));
    });
    let cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let captured = cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *captured.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = cell.borrow().clone().expect("workspace");
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Today;
        cx.notify();
    });
    // At 200% text too, where the title's ellipsis first showed.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.set_zoom(2.0, window, cx)
    });
    let full = cx
        .debug_bounds("desktop-page-heading")
        .expect("title")
        .size
        .width;
    for width in [1280.0, 960.0, 800.0, 720.0] {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(800.0)));
        cx.run_until_parked();
        let title = cx.debug_bounds("desktop-page-heading").expect("title");
        let subtitle = cx.debug_bounds("desktop-page-subtitle").expect("subtitle");
        assert_eq!(
            title.size.width, full,
            "at {width} the title keeps its width while the date has {:?}",
            subtitle.size.width
        );
    }
}

#[gpui::test]
fn the_life_bar_narrows_inside_the_top_bar(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        cx.set_global(DesktopState::new().expect("desktop state should initialize"));
    });
    let cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let captured = cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *captured.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = cell.borrow().clone().expect("workspace");
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Life;
        workspace.life_tab = bruhs_models::LifeSection::Health;
        workspace.sidebar_visible = true;
        cx.notify();
    });
    for width in [1280.0, 900.0, 640.0, 420.0] {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(800.0)));
        cx.run_until_parked();
        let bar = cx
            .debug_bounds("desktop-workspace-navigation")
            .expect("the top bar");
        // Docked, Finance and Health are the sidebar's; otherwise the bar
        // has the tabs or, narrowest, the menu.
        let docked = cx.debug_bounds("desktop-life-sidebar").is_some();
        let tabs = cx.debug_bounds("life-tab-health").is_some();
        let menu = cx.debug_bounds("desktop-life-section-menu").is_some();
        assert_eq!(
            usize::from(docked) + usize::from(tabs) + usize::from(menu),
            1,
            "at {width} one way to switch: sidebar {docked}, tabs {tabs}, menu {menu}"
        );
        let mut controls = vec!["life-primary-entry", "ask-agent-about-life"];
        if tabs {
            controls.push("life-tab-health");
        }
        if menu {
            controls.push("desktop-life-section-menu");
        }
        for control in controls {
            let bounds = cx.debug_bounds(control).expect(control);
            assert!(
                bounds.top() >= bar.top()
                    && bounds.bottom() <= bar.bottom()
                    && bounds.right() <= bar.right(),
                "{control} at {width}: {bounds:?} outside {bar:?}"
            );
        }
        if width < 480.0 {
            assert!(menu, "narrowest, Finance and Health are a menu");
        }
    }
    // Docked, the sidebar switches the section.
    cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-life-sidebar-finance");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.life_tab, bruhs_models::LifeSection::Finance);
    });
    click_debug_selector(cx, "desktop-life-sidebar-health");
    cx.run_until_parked();
    cx.simulate_resize(gpui::size(gpui::px(420.0), gpui::px(800.0)));
    cx.run_until_parked();
    // Enter opens the menu, Down lands on Health (the current one), Up
    // on Finance, and Enter picks it.
    click_debug_selector(cx, "desktop-life-section-menu");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.life_section_menu_open, "Enter opens the menu");
    });
    cx.simulate_keystrokes("down up enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.life_tab, bruhs_models::LifeSection::Finance);
        assert!(!workspace.life_section_menu_open);
    });
}

#[gpui::test]
fn knowledge_kinds_are_the_sidebar_list_while_it_is_docked(cx: &mut gpui::TestAppContext) {
    use bruhs_models::models::ui::KnowledgeKindFilter;
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        cx.set_global(DesktopState::new().expect("desktop state should initialize"));
    });
    let cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let captured = cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *captured.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = cell.borrow().clone().expect("workspace");
    cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.active_view = AppView::Knowledge;
        workspace.sidebar_visible = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("desktop-knowledge-sidebar").is_some());
    assert!(
        cx.debug_bounds("desktop-knowledge-kind-All").is_none(),
        "docked, the page leaves the kinds to the sidebar"
    );
    click_debug_selector(cx, "desktop-knowledge-sidebar-Sources");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.library_pages.knowledge_kind,
            KnowledgeKindFilter::Sources
        );
    });
    // Hidden, the page has its tabs back.
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.sidebar_visible = false;
        cx.notify();
    });
    cx.run_until_parked();
    cx.run_until_parked();
    assert!(cx.debug_bounds("desktop-knowledge-kind-All").is_some());
}

fn docked_workspace(
    cx: &mut gpui::TestAppContext,
    view: AppView,
    height: f32,
) -> (Entity<Workspace>, &mut gpui::VisualTestContext) {
    cx.update(|cx| {
        bruhs_ui::init(cx);
        bruhs_ui::Theme::change(bruhs_ui::ThemeMode::Dark, None, cx);
        theme::apply_bruhs_theme(cx);
        cx.set_global(DesktopState::new().expect("desktop state should initialize"));
    });
    let cell: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::new(RefCell::new(None));
    let captured = cell.clone();
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *captured.borrow_mut() = Some(workspace.clone());
        bruhs_ui::Root::new(workspace, window, cx)
    });
    let workspace = cell.borrow().clone().expect("workspace");
    cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(height)));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.sidebar_visible = true;
        workspace.activate_sidebar_view(view, window, cx);
    });
    cx.run_until_parked();
    (workspace, cx)
}

#[gpui::test]
fn the_search_sidebar_chooses_an_app_and_starts_at_the_first_hit(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = docked_workspace(cx, AppView::Search, 800.0);
    workspace.update(cx, |workspace, _| workspace.search_selected = 3);
    click_debug_selector(cx, "desktop-search-sidebar-people");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.search_app_filter,
            Some(super::library_sidebar_ui::SearchApp::People)
        );
        assert_eq!(workspace.search_selected, 0);
    });
    click_debug_selector(cx, "desktop-search-sidebar-all");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.search_app_filter, None)
    });
}

#[gpui::test]
fn the_people_sidebar_filters_by_tracking_and_voice(cx: &mut gpui::TestAppContext) {
    use super::library_sidebar_ui::PeopleFilter;
    let mut tracked = bruhs_models::PersonProfile::new("Ada");
    tracked.tracked = true;
    tracked.voice_embedding = Some(vec![0.5]);
    let mut quiet = bruhs_models::PersonProfile::new("Grace");
    quiet.tracked = false;
    quiet.voice_embedding = None;
    let kept = |filter: PeopleFilter| {
        [&tracked, &quiet]
            .into_iter()
            .filter(|person| filter.keeps(person))
            .map(|person| person.display_name.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(kept(PeopleFilter::All), ["Ada", "Grace"]);
    assert_eq!(kept(PeopleFilter::Tracked), ["Ada"]);
    assert_eq!(kept(PeopleFilter::NotTracked), ["Grace"]);
    assert_eq!(kept(PeopleFilter::Voice), ["Ada"]);

    let (workspace, cx) = docked_workspace(cx, AppView::People, 800.0);
    click_debug_selector(cx, "desktop-people-sidebar-not-tracked");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.people_filter, PeopleFilter::NotTracked);
    });
}

#[gpui::test]
fn the_workflows_sidebar_scrolls_a_section_to_the_top(cx: &mut gpui::TestAppContext) {
    // Short enough that Audit timeline starts below the fold.
    let (workspace, cx) = docked_workspace(cx, AppView::Automations, 420.0);
    cx.run_until_parked();
    let current = |workspace: &Workspace| {
        workspace.automation_anchors.current(
            super::library_sidebar_ui::AUTOMATION_SECTIONS.map(|(key, _, _)| key),
            &workspace.automations_scroll,
        )
    };
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            current(workspace),
            Some("mcp"),
            "the first section at the top"
        );
    });
    click_debug_selector(cx, "desktop-automations-sidebar-audit");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        let scroll = &workspace.automations_scroll;
        let audit = workspace
            .automation_anchors
            .position("audit")
            .expect("audit is measured");
        let offset = scroll.offset().y;
        assert!(offset < gpui::px(0.0), "the page scrolled");
        let at_bottom = offset <= -scroll.max_offset().y + gpui::px(0.5);
        assert!(
            at_bottom || (offset + audit - gpui::px(16.0)).abs() < gpui::px(1.0),
            "audit sits 16px under the top, or the page is at its end: {offset:?} {audit:?}"
        );
        assert_eq!(
            current(workspace),
            Some("audit"),
            "the row it chose is marked"
        );
    });
    // Scrolled back by hand, the mark follows the page.
    workspace.update(cx, |workspace, cx| {
        workspace
            .automations_scroll
            .set_offset(gpui::point(gpui::px(0.0), gpui::px(0.0)));
        cx.notify();
    });
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(current(workspace), Some("mcp"));
    });
}

#[gpui::test]
fn whiteboards_actions_live_in_the_top_bar(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = docked_workspace(cx, AppView::Whiteboards { board_id: None }, 800.0);
    cx.run_until_parked();
    // No folder yet: the page offers one, and the bar offers nothing that
    // would fail without it.
    for action in [
        "desktop-whiteboard-new",
        "desktop-whiteboard-import",
        "desktop-whiteboard-commands",
    ] {
        assert!(cx.debug_bounds(action).is_none(), "{action} needs a folder");
    }
    let folder = bruhs_os::temp::tempdir().unwrap();
    workspace.update(cx, |workspace, cx| {
        workspace.recent_projects = vec![DesktopProjectLocation {
            path: folder.path().to_string_lossy().into_owned(),
            name: "boards".into(),
        }];
        cx.notify();
    });
    cx.run_until_parked();
    cx.run_until_parked();
    let new_board = cx
        .debug_bounds("desktop-whiteboard-new")
        .expect("New board is in the bar once there is a folder");
    assert!(
        new_board.bottom() <= gpui::px(44.0),
        "the actions share the 44px top bar: {new_board:?}"
    );
    // No board is open, so there is no list to go back to.
    assert!(cx.debug_bounds("desktop-whiteboard-all").is_none());
    // Narrow, the actions keep their row as icons.
    let wide = cx
        .debug_bounds("desktop-whiteboard-import")
        .expect("Import")
        .size
        .width;
    cx.simulate_resize(gpui::size(gpui::px(640.0), gpui::px(800.0)));
    workspace.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    cx.run_until_parked();
    let import = cx
        .debug_bounds("desktop-whiteboard-import")
        .expect("Import");
    assert!(import.size.width < wide, "{wide:?} -> {import:?}");
    assert!(import.bottom() <= gpui::px(44.0));
}
