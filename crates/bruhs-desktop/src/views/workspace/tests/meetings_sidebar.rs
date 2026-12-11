//! The Meetings sidebar, by what a pointer and the keys do: a new folder
//! named in place, a note filed from its Folder menu, the folder's page, and a
//! deleted folder.

use super::*;
use crate::views::workspace::element_key;
use crate::views::workspace::meetings_sidebar_ui;

fn meetings(cx: &mut gpui::TestAppContext) -> (Entity<Workspace>, &mut gpui::VisualTestContext) {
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
        workspace.sidebar_visible = true;
        workspace.active_view = AppView::Meetings;
        workspace.meeting_folders.clear();
        workspace.meeting_notes = vec![bruhs_models::MeetingNote {
            id: "n1".into(),
            title: "Hiring loop".into(),
            body: "Questions for the panel.".into(),
            created_at: 0,
            updated_at: 0,
            recording_id: None,
        }];
        workspace.calendar_events.clear();
        cx.notify();
    });
    cx.run_until_parked();
    (workspace, cx)
}

fn only_folder_id(workspace: &Entity<Workspace>, cx: &mut gpui::VisualTestContext) -> String {
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.meeting_folders.len(), 1);
        workspace.meeting_folders[0].id.clone()
    })
}

#[gpui::test]
fn a_new_folder_is_named_in_place_and_chosen(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = meetings(cx);
    assert_rendered_bounds(cx, "desktop-meetings-sidebar");
    assert_rendered_bounds(cx, "desktop-meetings-coming-up-empty");

    click_debug_selector(cx, "desktop-meetings-folder-new");
    cx.run_until_parked();
    let id = only_folder_id(&workspace, cx);
    let key = element_key(&id);
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-meetings-folder-rename-{key}")),
    );
    // The placeholder name is selected, so typing replaces it.
    cx.simulate_input("Hiring");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(workspace.meeting_folders[0].name, "Hiring");
        assert_eq!(
            workspace.meetings_view,
            meetings_sidebar_ui::MeetingsView::Folder(id.clone())
        );
        assert_eq!(workspace.renaming_meeting_folder, None);
        assert_eq!(
            workspace.snapshot(cx).meeting_folders,
            workspace.meeting_folders,
            "folders are saved"
        );
    });
    assert_rendered_bounds(
        cx,
        leaked_debug_selector(format!("desktop-meetings-folder-{key}")),
    );
}

#[gpui::test]
fn a_blank_or_escaped_rename_keeps_the_name(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = meetings(cx);
    click_debug_selector(cx, "desktop-meetings-folder-new");
    cx.run_until_parked();
    cx.simulate_keystrokes("backspace enter");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.meeting_folders[0].name,
            bruhs_models::NEW_FOLDER_NAME
        );
    });
    let key = element_key(&only_folder_id(&workspace, cx));
    click_debug_selector(
        cx,
        leaked_debug_selector(format!("desktop-meetings-folder-rename-button-{key}")),
    );
    cx.run_until_parked();
    cx.simulate_input("Gone");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.meeting_folders[0].name,
            bruhs_models::NEW_FOLDER_NAME
        );
        assert_eq!(workspace.renaming_meeting_folder, None);
    });
}

#[gpui::test]
fn a_note_filed_from_its_menu_lists_in_the_folder_until_the_folder_goes(
    cx: &mut gpui::TestAppContext,
) {
    let (workspace, cx) = meetings(cx);
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.meeting_folders = vec![bruhs_models::MeetingFolder::new("f1", "Hiring")];
        cx.notify();
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_local_meeting_note("n1".into(), window, cx);
    });
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-meeting-folder-menu");
    cx.run_until_parked();
    click_debug_selector(cx, "desktop-meeting-folder-menu-option-f1");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.meeting_folders[0]
            .contains(&bruhs_models::MeetingFolderItem::Note("n1".into())));
        // Filing keeps the menu open for another folder.
        assert!(workspace.meeting_folder_menu_open);
    });
    // New folder from the menu files the note there and names it in place.
    click_debug_selector(cx, "desktop-meeting-folder-menu-option-+new-folder");
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(!workspace.meeting_folder_menu_open);
        let made = workspace.meeting_folders.last().expect("a new folder");
        assert_eq!(made.name, bruhs_models::NEW_FOLDER_NAME);
        assert!(made.contains(&bruhs_models::MeetingFolderItem::Note("n1".into())));
        assert_eq!(workspace.renaming_meeting_folder.as_ref(), Some(&made.id));
    });
    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.renaming_meeting_folder = None;
        workspace.meeting_folders.truncate(1);
        cx.notify();
    });
    cx.run_until_parked();

    let folder = leaked_debug_selector(format!("desktop-meetings-folder-{}", element_key("f1")));
    click_debug_selector(cx, folder);
    cx.run_until_parked();
    let note_row = leaked_debug_selector(format!(
        "desktop-meetings-folder-note-{}",
        element_key("n1")
    ));
    assert_rendered_bounds(cx, note_row);
    // The whole folder page is the folder's: no notes panel above it.
    assert_no_rendered_bounds(cx, "desktop-meeting-notes");

    click_debug_selector(
        cx,
        leaked_debug_selector(format!(
            "desktop-meetings-folder-delete-{}",
            element_key("f1")
        )),
    );
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.meeting_folders.is_empty());
        assert_eq!(
            workspace.meetings_view,
            meetings_sidebar_ui::MeetingsView::All
        );
        assert_eq!(workspace.meeting_notes.len(), 1, "the note stays");
    });
}

#[gpui::test]
fn the_views_list_one_thing_and_a_hidden_sidebar_shows_both(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = meetings(cx);
    assert_no_rendered_bounds(cx, "desktop-meeting-notes");
    click_debug_selector(cx, "desktop-meetings-view-notes");
    cx.run_until_parked();
    assert_rendered_bounds(cx, "desktop-meeting-notes");
    assert_no_rendered_bounds(cx, "desktop-meetings-list");

    workspace.update_in(cx, |workspace, _window, cx| {
        workspace.sidebar_visible = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_no_rendered_bounds(cx, "desktop-meetings-sidebar");
    assert_rendered_bounds(cx, "desktop-meeting-notes");
}
