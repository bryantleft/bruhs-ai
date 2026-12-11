//! The Meetings app's sidebar, after Granola: the calendar's next meetings
//! under Coming up, the views (All meetings, Notes, Follow ups, Decisions),
//! then the folders the
//! user files meetings and notes into. The page lists what the chosen view
//! holds; while this sidebar is hidden or a drawer it shows every meeting
//! with the notes above them.

use super::inbox_sidebar_ui::{app_sidebar_add_row, app_sidebar_row, sidebar_section_heading};
use super::sidebar_ui::SIDEBAR_CONTROLS_X_PADDING_PX;
use super::*;
use crate::views::dropdown::{Dropdown, DropdownTriggerVariant};
use bruhs_models::{MeetingFolder, MeetingFolderItem};
use bruhs_ui::input::{Escape as InputEscape, Input};
use bruhs_ui::press::on_press_view;

const COMING_UP_TITLE: &str = "Coming up";
const FOLDERS_TITLE: &str = "Folders";
const ALL_MEETINGS_LABEL: &str = "All meetings";
const NOTES_LABEL: &str = "Notes";
const FOLLOW_UPS_LABEL: &str = "Follow ups";
const DECISIONS_LABEL: &str = "Decisions";
const NEW_FOLDER_LABEL: &str = "New folder";
/// The group a folder's Rename button names for its icon's hover.
const FOLDER_RENAME_GROUP: &str = "meetings-folder-rename";
const ADD_TO_FOLDER_LABEL: &str = "Add to folder";
/// Folder ids are uuids, so this never names one.
const NEW_FOLDER_VALUE: &str = "+new-folder";
const FOLDER_MENU_ID: &str = "desktop-meeting-folder-menu";
const FOLDER_MENU_WIDTH_PX: f32 = 220.0;
const COMING_UP_SHOWN: usize = 3;
const MEETINGS_SIDEBAR_GAP_PX: f32 = 2.0;
const MEETINGS_SIDEBAR_META_TEXT_PX: f32 = 12.0;
const FOLDER_ACTION_PX: f32 = 22.0;
const FOLDER_ACTION_ICON_PX: f32 = 13.0;
const FOLDER_ACTIONS_RIGHT_PX: f32 = 4.0;
const FOLDER_INPUT_X_PADDING_PX: f32 = 7.0;

/// What the Meetings page lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum MeetingsView {
    #[default]
    All,
    Notes,
    /// Action items people own from recent meetings.
    FollowUps,
    /// Decisions from recent meeting summaries.
    Decisions,
    Folder(String),
}

impl MeetingsView {
    /// The page's title for a view other than a folder.
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::All | Self::Folder(_) => "Meetings",
            Self::Notes => "Meeting notes",
            Self::FollowUps => FOLLOW_UPS_LABEL,
            Self::Decisions => DECISIONS_LABEL,
        }
    }
}

/// A calendar event's place in Coming up: on now, later today, or on a
/// later day, which its weekday names.
fn coming_up_when(start: DateTime, end: DateTime, now: DateTime) -> String {
    if start <= now && now < end {
        "Now".to_string()
    } else if start.date() == now.date() {
        start.format(crate::clock_format::pattern()).to_string()
    } else {
        let weekday = WEEKDAY_NAMES
            .get(usize::try_from(start.date().weekday().num_days_from_sunday()).unwrap_or(0))
            .copied()
            .unwrap_or_default();
        format!("{weekday} {}", start.format(crate::clock_format::pattern()))
    }
}

impl Workspace {
    /// The calendar's next timed events, from one on now through tomorrow,
    /// soonest first.
    fn coming_up_events(&self, cx: &Context<'_, Self>) -> Vec<DesktopCalendarEvent> {
        let now = Zoned::now().datetime();
        let until = at_hour(now.date() + Span::days(2), 0);
        let mut events: Vec<DesktopCalendarEvent> = self
            .visible_calendar_events(cx)
            .into_iter()
            .filter(|event| !event.all_day && event.end_at > now && event.start_at < until)
            .collect();
        events.sort_by(|a, b| a.start_at.cmp(&b.start_at).then(a.title.cmp(&b.title)));
        events.truncate(COMING_UP_SHOWN);
        events
    }

    pub(super) fn meeting_folder(&self, id: &str) -> Option<&MeetingFolder> {
        self.meeting_folders.iter().find(|folder| folder.id == id)
    }

    /// The chosen folder, while it still exists.
    pub(super) fn current_meetings_view(&self) -> MeetingsView {
        match &self.meetings_view {
            MeetingsView::Folder(id) if self.meeting_folder(id).is_none() => MeetingsView::All,
            view => view.clone(),
        }
    }

    fn folder_live_count(&self, folder: &MeetingFolder, cx: &Context<'_, Self>) -> usize {
        let hub = self.meetings_hub.read(cx);
        folder.live_count(
            |id| hub.meeting(id).is_some(),
            |id| self.meeting_notes.iter().any(|note| note.id == id),
        )
    }

    pub(super) fn choose_meetings_view(&mut self, view: MeetingsView, cx: &mut Context<'_, Self>) {
        self.meetings_view = view;
        self.meeting_notes_page = 0;
        if self.active_view != AppView::Meetings {
            self.active_view = AppView::Meetings;
            self.close_transient_surfaces();
        }
        cx.notify();
    }

    /// New folder: made, chosen and named in place.
    pub(super) fn create_meeting_folder(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let folder = MeetingFolder::new(
            bruhs_models::Uuid::new_v4().to_string(),
            bruhs_models::NEW_FOLDER_NAME,
        );
        let id = folder.id.clone();
        self.meeting_folders.push(folder);
        self.choose_meetings_view(MeetingsView::Folder(id.clone()), cx);
        self.begin_meeting_folder_rename(id, window, cx);
        self.persist_and_notify(cx);
    }

    fn begin_meeting_folder_rename(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(name) = self.meeting_folder(&id).map(|folder| folder.name.clone()) else {
            return;
        };
        self.renaming_meeting_folder = Some(id);
        self.meeting_folder_input.update(cx, |input, cx| {
            let length = name.len();
            input.set_value(name, window, cx);
            // Selected, so typing replaces the placeholder name.
            input.set_selected_range(0..length, cx);
        });
        self.meeting_folder_input
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
        cx.notify();
    }

    /// Enter or leaving the field keeps the name; a blank one keeps the old.
    pub(super) fn commit_meeting_folder_rename(&mut self, cx: &mut Context<'_, Self>) {
        let Some(id) = self.renaming_meeting_folder.take() else {
            return;
        };
        let typed = self.meeting_folder_input.read(cx).value().to_string();
        if let (Some(name), Some(folder)) = (
            bruhs_models::folder_name(&typed),
            self.meeting_folders
                .iter_mut()
                .find(|folder| folder.id == id),
        ) {
            folder.name = name;
        }
        self.persist_and_notify(cx);
    }

    fn cancel_meeting_folder_rename(&mut self, cx: &mut Context<'_, Self>) {
        self.renaming_meeting_folder = None;
        cx.notify();
    }

    /// Deletes the folder; what was filed in it stays where it was.
    pub(super) fn delete_meeting_folder(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        self.meeting_folders.retain(|folder| folder.id != id);
        if self.renaming_meeting_folder.as_deref() == Some(id) {
            self.renaming_meeting_folder = None;
        }
        if self.meetings_view == MeetingsView::Folder(id.to_string()) {
            self.meetings_view = MeetingsView::All;
        }
        self.persist_and_notify(cx);
    }

    /// Files a meeting or note into the folder, or takes it out.
    pub(super) fn toggle_in_meeting_folder(
        &mut self,
        folder_id: &str,
        item: MeetingFolderItem,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(folder) = self
            .meeting_folders
            .iter_mut()
            .find(|folder| folder.id == folder_id)
        {
            folder.toggle(item);
            self.persist_and_notify(cx);
        }
    }

    pub(super) fn render_meetings_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let view = self.current_meetings_view();
        let on_page = matches!(self.active_view, AppView::Meetings);
        let coming_up = self.coming_up_events(cx);
        let now = Zoned::now().datetime();
        let coming_up_rows = coming_up.into_iter().enumerate().map(|(index, event)| {
            let when = coming_up_when(event.start_at, event.end_at, now);
            let id = event.id.clone();
            let date = event.start_at.date();
            on_press_view(
                app_sidebar_row(
                    format!("desktop-meetings-coming-up-{index}"),
                    bruhs_ui::icons::CALENDAR,
                    SharedString::from(event.title),
                    None,
                    false,
                    None,
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(MEETINGS_SIDEBAR_META_TEXT_PX))
                        .font_features(theme::tabular_nums())
                        .text_color(theme::rambutan_400())
                        .child(when),
                ),
                cx,
                move |this, window, cx| {
                    this.calendar_anchor = date;
                    this.open_event_edit(id.clone(), window, cx);
                },
            )
        });
        let coming_up_section = div()
            .flex()
            .flex_col()
            .gap(px(MEETINGS_SIDEBAR_GAP_PX))
            .child(sidebar_section_heading(COMING_UP_TITLE))
            .child(
                div()
                    .id("desktop-meetings-coming-up")
                    .debug_selector(|| "desktop-meetings-coming-up".to_string())
                    .role(Role::List)
                    .aria_label(COMING_UP_TITLE)
                    .flex()
                    .flex_col()
                    .gap(px(MEETINGS_SIDEBAR_GAP_PX))
                    .children(coming_up_rows)
                    .when(self.coming_up_events(cx).is_empty(), |list| {
                        list.child(
                            div()
                                .debug_selector(|| "desktop-meetings-coming-up-empty".to_string())
                                .pl(px(super::sidebar_ui::SIDEBAR_SECTION_LABEL_INSET_PX))
                                .text_size(px(MEETINGS_SIDEBAR_META_TEXT_PX))
                                .text_color(theme::rambutan_500())
                                .child("Nothing on the calendar through tomorrow."),
                        )
                    }),
            );
        let meeting_count = self.meetings_hub.read(cx).meetings.len();
        let views = div()
            .id("desktop-meetings-views")
            .role(Role::List)
            .aria_label("Views")
            .flex()
            .flex_col()
            .gap(px(MEETINGS_SIDEBAR_GAP_PX))
            .child(on_press_view(
                app_sidebar_row(
                    "desktop-meetings-view-all".to_string(),
                    bruhs_ui::icons::MIC,
                    SharedString::from(ALL_MEETINGS_LABEL),
                    Some(meeting_count).filter(|count| *count > 0),
                    on_page && view == MeetingsView::All,
                    None,
                ),
                cx,
                |this, _window, cx| this.choose_meetings_view(MeetingsView::All, cx),
            ))
            .child(on_press_view(
                app_sidebar_row(
                    "desktop-meetings-view-notes".to_string(),
                    bruhs_ui::icons::FILE_TEXT,
                    SharedString::from(NOTES_LABEL),
                    Some(self.meeting_notes.len()).filter(|count| *count > 0),
                    on_page && view == MeetingsView::Notes,
                    None,
                ),
                cx,
                |this, _window, cx| this.choose_meetings_view(MeetingsView::Notes, cx),
            ))
            .child(on_press_view(
                app_sidebar_row(
                    "desktop-meetings-view-follow-ups".to_string(),
                    bruhs_ui::icons::SEND,
                    SharedString::from(FOLLOW_UPS_LABEL),
                    Some(self.meeting_follow_ups(cx).len()).filter(|count| *count > 0),
                    on_page && view == MeetingsView::FollowUps,
                    None,
                ),
                cx,
                |this, _window, cx| this.choose_meetings_view(MeetingsView::FollowUps, cx),
            ))
            .child(on_press_view(
                app_sidebar_row(
                    "desktop-meetings-view-decisions".to_string(),
                    assets::CHECK_ICON_PATH,
                    SharedString::from(DECISIONS_LABEL),
                    Some(self.meeting_decisions(cx).len()).filter(|count| *count > 0),
                    on_page && view == MeetingsView::Decisions,
                    None,
                ),
                cx,
                |this, _window, cx| this.choose_meetings_view(MeetingsView::Decisions, cx),
            ));
        let folder_rows = self.meeting_folders.iter().map(|folder| {
            self.render_meeting_folder_row(
                folder,
                on_page && view == MeetingsView::Folder(folder.id.clone()),
                cx,
            )
        });
        let new_folder = on_press_view(
            app_sidebar_add_row(
                "desktop-meetings-folder-new".to_string(),
                SharedString::from(NEW_FOLDER_LABEL),
            ),
            cx,
            |this, window, cx| this.create_meeting_folder(window, cx),
        );
        div()
            .id("desktop-meetings-sidebar")
            .debug_selector(|| "desktop-meetings-sidebar".to_string())
            .role(Role::Navigation)
            .aria_label("Meetings")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(SIDEBAR_CONTROLS_X_PADDING_PX))
            .pb_2()
            .flex()
            .flex_col()
            .gap_3()
            .child(coming_up_section)
            .child(views)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(MEETINGS_SIDEBAR_GAP_PX))
                    .child(sidebar_section_heading(FOLDERS_TITLE))
                    .child(
                        div()
                            .id("desktop-meetings-folders")
                            .debug_selector(|| "desktop-meetings-folders".to_string())
                            .role(Role::List)
                            .aria_label(FOLDERS_TITLE)
                            .flex()
                            .flex_col()
                            .gap(px(MEETINGS_SIDEBAR_GAP_PX))
                            .children(folder_rows)
                            .child(new_folder),
                    ),
            )
            .into_any_element()
    }

    fn render_meeting_folder_row(
        &self,
        folder: &MeetingFolder,
        chosen: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let key = element_key(&folder.id);
        if self.renaming_meeting_folder.as_deref() == Some(folder.id.as_str()) {
            return div()
                .debug_selector(move || format!("desktop-meetings-folder-rename-{key}"))
                .min_h(px(theme::CONTROL_PX))
                .flex()
                .items_center()
                .gap_2()
                .px(px(FOLDER_INPUT_X_PADDING_PX))
                .rounded(px(8.0))
                .border_1()
                .border_color(theme::persimmon_400())
                .capture_action(cx.listener(|this, _: &InputEscape, _window, cx| {
                    this.cancel_meeting_folder_rename(cx);
                    cx.stop_propagation();
                }))
                .child(
                    svg()
                        .path(bruhs_ui::icons::FOLDER)
                        .flex_shrink_0()
                        .size(px(theme::ICON_PX))
                        .text_color(theme::rambutan_400()),
                )
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(&self.meeting_folder_input)
                            .appearance(false)
                            .px_0()
                            .aria_label("Folder name"),
                    ),
                )
                .into_any_element();
        }
        let group = SharedString::from(format!("desktop-meetings-folder-{key}"));
        let count = self.folder_live_count(folder, cx);
        let id = folder.id.clone();
        let rename_id = folder.id.clone();
        let delete_id = folder.id.clone();
        let action = |selector: String, label: &'static str, danger: bool| {
            div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .size(px(FOLDER_ACTION_PX))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .tab_index(0)
                .role(Role::Button)
                .aria_label(label)
                .border_1()
                .border_color(gpui::transparent_black())
                .focus_visible(|el| el.border_color(theme::persimmon_400()))
                .cursor_pointer()
                .text_color(theme::rambutan_500())
                .hover(move |el| {
                    el.bg(theme::fill_hover()).text_color(if danger {
                        theme::lychee_400()
                    } else {
                        theme::rambutan_200()
                    })
                })
                .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
        };
        let actions = div()
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(FOLDER_ACTIONS_RIGHT_PX))
            .flex()
            .items_center()
            .gap(px(2.0))
            // Hidden, not removed, so the keyboard still reaches them.
            .opacity(0.0)
            .group_hover(group.clone(), |el| el.opacity(1.0))
            .child(on_press_view(
                action(
                    format!("desktop-meetings-folder-rename-button-{key}"),
                    "Rename folder",
                    false,
                )
                // An svg keeps its own colour, so it follows the button's
                // hover through a group, as the Delete icon's does.
                .group(FOLDER_RENAME_GROUP)
                .child(
                    svg()
                        .path(bruhs_ui::icons::PENCIL)
                        .size(px(FOLDER_ACTION_ICON_PX))
                        .text_color(theme::rambutan_500())
                        .group_hover(FOLDER_RENAME_GROUP, |el| {
                            el.text_color(theme::rambutan_200())
                        }),
                ),
                cx,
                move |this, window, cx| {
                    this.begin_meeting_folder_rename(rename_id.clone(), window, cx)
                },
            ))
            .child(on_press_view(
                action(
                    format!("desktop-meetings-folder-delete-{key}"),
                    "Delete folder",
                    true,
                )
                .child(Icon::new(IconName::Delete).size(px(FOLDER_ACTION_ICON_PX))),
                cx,
                move |this, _window, cx| this.delete_meeting_folder(&delete_id, cx),
            ));
        on_press_view(
            app_sidebar_row(
                format!("desktop-meetings-folder-{key}"),
                bruhs_ui::icons::FOLDER,
                SharedString::from(folder.name.clone()),
                Some(count).filter(|count| *count > 0),
                chosen,
                Some(group.clone()),
            )
            .relative()
            .group(group)
            .child(actions),
            cx,
            move |this, _window, cx| {
                this.choose_meetings_view(MeetingsView::Folder(id.clone()), cx)
            },
        )
        .into_any_element()
    }

    /// The Folder menu in a meeting's or note's top bar: each folder is a
    /// check that files the item or takes it out, and New folder files it
    /// into a new one. The trigger names the folders it is in.
    pub(super) fn render_folder_menu(
        &self,
        item: MeetingFolderItem,
        words: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let filed: Vec<&MeetingFolder> = self
            .meeting_folders
            .iter()
            .filter(|folder| folder.contains(&item))
            .collect();
        // The first folder's name stands for the rest, so a well-filed
        // meeting keeps a short trigger; the menu lists them all.
        let summary = match filed.as_slice() {
            [] => ADD_TO_FOLDER_LABEL.to_owned(),
            [only] => only.name.clone(),
            [first, rest @ ..] => format!("{} +{}", first.name, rest.len()),
        };
        let checked = filed
            .iter()
            .map(|folder| SharedString::from(folder.id.clone()))
            .collect();
        let mut groups = Vec::new();
        if !self.meeting_folders.is_empty() {
            groups.push(DropdownGroup {
                label: None,
                mark: None,
                options: self
                    .meeting_folders
                    .iter()
                    .map(|folder| DropdownOption {
                        value: folder.id.clone().into(),
                        label: folder.name.clone(),
                        description: None,
                    })
                    .collect(),
            });
        }
        groups.push(DropdownGroup {
            label: None,
            mark: None,
            options: vec![DropdownOption {
                value: NEW_FOLDER_VALUE.into(),
                label: NEW_FOLDER_LABEL.into(),
                description: None,
            }],
        });
        let toggle_entity = cx.weak_entity();
        let toggle: ToggleHandler = Rc::new(move |_, cx| {
            let _ = toggle_entity.update(cx, |this, cx| {
                this.meeting_folder_menu_open = !this.meeting_folder_menu_open;
                cx.notify();
            });
        });
        let select_entity = cx.weak_entity();
        let select: SelectHandler = Rc::new(move |value, window, cx| {
            let item = item.clone();
            let _ = select_entity.update(cx, |this, cx| {
                if value == NEW_FOLDER_VALUE {
                    this.meeting_folder_menu_open = false;
                    this.create_meeting_folder_for(item, window, cx);
                } else {
                    // The menu stays open, so several folders take one visit.
                    this.toggle_in_meeting_folder(value, item, cx);
                }
            });
        });
        Dropdown::new(
            FOLDER_MENU_ID,
            FOLDERS_TITLE,
            "",
            groups,
            if self.meeting_folder_menu_open {
                Listbox::Popover
            } else {
                Listbox::Closed
            },
            toggle,
            select,
        )
        .group_selection(summary, checked, Vec::new())
        .option_mark(|value| {
            svg()
                .path(if value == NEW_FOLDER_VALUE {
                    bruhs_ui::icons::PLUS
                } else {
                    bruhs_ui::icons::FOLDER
                })
                .size(px(theme::ICON_XS_PX))
                .text_color(theme::rambutan_400())
                .into_any_element()
        })
        .trigger_variant(DropdownTriggerVariant::Toolbar)
        .map(|menu| {
            if words {
                menu.leading_icon(bruhs_ui::icons::FOLDER).compact()
            } else {
                menu.icon_trigger(bruhs_ui::icons::FOLDER)
            }
        })
        .end_aligned_popover(px(FOLDER_MENU_WIDTH_PX))
        .into_any_element()
    }

    /// New folder from a meeting's or note's menu: the item is filed in it,
    /// and a docked sidebar names it in place.
    fn create_meeting_folder_for(
        &mut self,
        item: MeetingFolderItem,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let mut folder = MeetingFolder::new(
            bruhs_models::Uuid::new_v4().to_string(),
            bruhs_models::NEW_FOLDER_NAME,
        );
        folder.toggle(item);
        let id = folder.id.clone();
        self.meeting_folders.push(folder);
        if self.sidebar_docked_now.get() {
            self.begin_meeting_folder_rename(id, window, cx);
        }
        self.persist_and_notify(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::coming_up_when;
    use bruhs_time::Date;

    #[test]
    fn coming_up_says_now_then_the_time_then_the_weekday() {
        crate::clock_format::set_for_test(true);
        let day = Date::new(2026, 12, 9).expect("date");
        let at = |date: Date, h: u32, m: u32| date.and_hms(h, m, 0).expect("time");
        let now = at(day, 10, 0);
        assert_eq!(coming_up_when(at(day, 9, 30), at(day, 10, 30), now), "Now");
        assert_eq!(coming_up_when(at(day, 14, 0), at(day, 15, 0), now), "14:00");
        let tomorrow = Date::new(2026, 12, 10).expect("date");
        assert_eq!(
            coming_up_when(at(tomorrow, 9, 5), at(tomorrow, 9, 30), now),
            "Thu 09:05"
        );
    }
}
