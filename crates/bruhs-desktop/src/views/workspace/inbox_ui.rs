//! Native provider-neutral Inbox, sharing the same persisted records and
//! triage semantics as the web surface.

use bruhs_models::num::ToIntSaturating;
use bruhs_models::{InboxCard, InboxDirectory, InboxFilter, INBOX_PAGE_SIZE};
use bruhs_ui::input::{Input, InputEvent};
use bruhs_ui::zoom::px;
use gpui::Toggled;

use super::navigation_ui::PageBarDensity;
use super::*;
use bruhs_ui::press::on_press_view;
use bruhs_ui::scroll::{reveal_on_focus, ScrollableElement};

/// The Linked person dropdown's trigger and options.
const LINKED_PERSON_DROPDOWN_ID: &str = "desktop-inbox-linked-person";
const LINK_PERSON_LABEL: &str = "Link person";
const LINKED_PERSON_MENU_WIDTH_PX: f32 = 224.0;
/// Web `sm:px-5` and `px-3`: a conversation's header, Linked person row and
/// reply bar.
const CONVERSATION_GUTTER_PX: f32 = 20.0;
const CONVERSATION_GUTTER_COMPACT_PX: f32 = 12.0;
/// Web `max-w-3xl`: the message column and the reply box.
const CONVERSATION_COLUMN_PX: f32 = 768.0;
/// Web `max-w-[88%]`: a message's share of the column.
const CONVERSATION_MESSAGE_WIDTH: f32 = 0.88;
/// Web `rows=3` at `text-body` with `py-1.5`.
const REPLY_BOX_HEIGHT_PX: f32 = 75.0;
/// The page width (CSS pixels) the Inbox filter tabs fit in, with the
/// page's gutters.
const INBOX_FILTER_TABS_MIN_PX: f32 = 460.0;
/// A message's height before it has been drawn, when none has.
const MESSAGE_ESTIMATE_PX: f32 = 80.0;

/// Where a conversation's messages were last drawn: the first one's top in
/// the conversation scroll's content, the gap between them, and each one's
/// height at the column's width (`None` until it has been drawn).
#[derive(Default)]
pub(super) struct MessageGeometry {
    conversation: String,
    width: Pixels,
    top: Pixels,
    gap: Pixels,
    heights: Vec<Option<Pixels>>,
}

impl MessageGeometry {
    /// The mean drawn height, for messages not drawn yet.
    fn estimate(&self) -> Option<Pixels> {
        let (sum, count) = self
            .heights
            .iter()
            .flatten()
            .fold((0.0, 0.0), |(sum, count), height| {
                (sum + f32::from(*height), count + 1.0)
            });
        (count > 0.0).then(|| gpui::px(sum / count))
    }
}

/// For each message, `Some(height)` when it is out of view and drawn empty.
#[derive(Clone)]
struct MessageRows(Rc<Vec<Option<Pixels>>>);

impl MessageRows {
    fn empty_height(&self, index: usize) -> Option<Pixels> {
        self.0.get(index).copied().flatten()
    }
}

/// A row's accessible name, in the order the web row reads from its
/// content: read state, sender, date, subject, Important, preview and source.
pub(super) fn inbox_row_label(card: &InboxCard) -> String {
    let subject = if card.subject.trim().is_empty() {
        "(No subject)"
    } else {
        card.subject.as_str()
    };
    let state = if card.unread {
        "Unread conversation:"
    } else {
        "Read conversation:"
    };
    let date = inbox_date(card.message_at_ms);
    [
        state,
        card.sender.as_str(),
        date.as_str(),
        subject,
        if card.important { "Important" } else { "" },
        if card.has_draft { "Draft" } else { "" },
        card.preview.as_str(),
        card.source.label(),
    ]
    .into_iter()
    .filter(|part| !part.trim().is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

impl Workspace {
    pub(super) fn open_inbox_view(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.active_view = AppView::Inbox;
        self.inbox_import_visible = false;
        self.compact_sidebar_open = false;
        self.close_transient_surfaces();
        self.workspace_focus_handle.focus(window, cx);
        self.persist_view_and_notify(cx);
    }

    /// Back to Inbox: the list, with focus on the row the conversation was
    /// opened from when it was opened from one (web: the same).
    pub(super) fn back_to_inbox(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let row = self
            .inbox_return_row
            .take()
            .and_then(|id| self.inbox_row_focus.borrow().get(&id).cloned());
        self.open_inbox_view(window, cx);
        if let Some(row) = row {
            row.focus(window, cx);
        }
    }

    pub(super) fn start_inbox_import(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let inputs: [&dyn TextInput; 4] = [
            &self.inbox_sender_input,
            &self.inbox_address_input,
            &self.inbox_subject_input,
            &self.inbox_body_input,
        ];
        for input in inputs {
            input.set_text_value("".into(), window, cx);
        }
        // Like the web dialog, closing the form returns focus to the button
        // that opened it.
        self.inbox_import_returns_focus = self.inbox_import_focus.is_focused(window);
        // The command bar's Import conversation closes the bar, as the web's.
        self.close_transient_surfaces();
        self.active_view = AppView::Inbox;
        self.inbox_import_visible = true;
        self.inbox_mail_visible = false;
        self.inbox_import_source = InboxSource::Email;
        self.inbox_import_tried = false;
        self.persistence_error = None;
        cx.notify();
        self.inbox_sender_input
            .update(cx, |input, cx| input.focus(window, cx));
    }

    /// Cancel or Escape: close the import form. Focus returns to Import
    /// conversation when it opened the form, as the web dialog restores its
    /// invoker; otherwise (the command bar opened it) to the page.
    pub(super) fn cancel_inbox_import(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.inbox_import_visible = false;
        if std::mem::take(&mut self.inbox_import_returns_focus) {
            self.inbox_import_focus.focus(window, cx);
        } else {
            self.workspace_focus_handle.focus(window, cx);
        }
        cx.notify();
    }

    /// The import form's provider choice, a pressed button as on the web.
    fn inbox_source_button(&self, source: InboxSource, cx: &Context<'_, Self>) -> AnyElement {
        let selected = self.inbox_import_source == source;
        web_button(
            ("inbox-import-source", element_key(source.label())),
            WebButtonVariant::Ghost,
            WebButtonSize::Default,
            ButtonState::Enabled,
        )
        .debug_selector(move || format!("desktop-inbox-import-source-{}", source.label()))
        .aria_label(source.label())
        .aria_toggled(if selected {
            Toggled::True
        } else {
            Toggled::False
        })
        .text_size(px(12.0))
        .rounded(px(4.0))
        .border_color(if selected {
            gpui::transparent_black()
        } else {
            theme::longan_700()
        })
        .when(selected, |button| {
            button
                .bg(theme::selection())
                .text_color(theme::rambutan_100())
        })
        .when(!selected, |button| button.text_color(theme::rambutan_400()))
        .child(source.label())
        .map(|el| {
            on_press_view(el, cx, move |this, _, cx| {
                this.inbox_import_source = source;
                cx.notify();
            })
        })
        .into_any_element()
    }

    /// While the Inbox shows, redraws it when the next snooze ends, so the
    /// conversation comes back (and the counts move) with nothing else
    /// happening. The list reads the clock as it draws; this only wakes it.
    pub(super) fn schedule_inbox_snooze_wake(&mut self, cx: &mut Context<'_, Self>) {
        let showing = matches!(
            self.active_view,
            AppView::Inbox | AppView::ConversationDetail { .. }
        );
        let now = EpochMs::now().as_millis();
        let next = showing
            .then(|| {
                self.inbox_conversations
                    .iter()
                    .filter_map(|conversation| conversation.snoozed_until_ms)
                    .filter(|until| *until > now)
                    .min()
            })
            .flatten();
        if self.inbox_snooze_wake.as_ref().map(|(at, _)| *at) == next {
            return;
        }
        self.inbox_snooze_wake = next.map(|at| {
            let wait = u64::try_from(at - now).unwrap_or(0);
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(wait))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.inbox_snooze_wake = None;
                    cx.notify();
                });
            });
            (at, task)
        });
    }

    pub(super) fn save_inbox_import(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let sender = self.inbox_sender_input.read(cx).value().trim().to_string();
        let body = self.inbox_body_input.read(cx).value().trim().to_string();
        if sender.is_empty() || body.is_empty() {
            self.inbox_import_tried = true;
            cx.notify();
            return;
        }
        // Only Email asks for an address; another source's is not kept.
        let address = if self.inbox_import_source == InboxSource::Email {
            self.inbox_address_input.read(cx).value().trim().to_string()
        } else {
            String::new()
        };
        let now = EpochMs::now().as_millis();
        // Display names and aliases, Unicode case folded; a name two
        // profiles answer to links to neither.
        let linked_person_id = bruhs_models::unique_person_named(
            self.meetings_hub.read(cx).people.iter().map(Arc::as_ref),
            &sender,
        )
        .map(|person| person.id.clone());
        let mut conversation = InboxConversation::new(
            self.inbox_import_source,
            self.inbox_subject_input.read(cx).value().to_string(),
            vec![InboxParticipant {
                id: bruhs_models::Uuid::new_v4().to_string(),
                display_name: sender.clone(),
                address,
                person_id: linked_person_id,
            }],
            now,
        );
        conversation.receive(InboxMessage::incoming(sender, body, now));
        let id = conversation.id.clone();
        self.inbox_conversations.insert(0, conversation);
        self.inbox_import_visible = false;
        self.select_inbox_conversation(&id, window, cx);
    }

    pub(super) fn select_inbox_conversation(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        // The reply box is about to hold this conversation's draft.
        self.keep_inbox_reply(cx);
        let Some(conversation) = self
            .inbox_conversations
            .iter_mut()
            .find(|conversation| conversation.id == id)
        else {
            return;
        };
        let was_unread = conversation.unread;
        conversation.mark_read(true);
        let draft = conversation.draft_body().to_string();
        if was_unread {
            if let Some((_, directory)) = self.inbox_directory.borrow_mut().as_mut() {
                directory.set_unread(id, false);
            }
        }
        self.inbox_person_menu_open = false;
        self.detail_actions_open = false;
        self.inbox_reply_input
            .update(cx, |input, cx| input.set_value(draft, window, cx));
        self.inbox_reply_for = Some(id.to_string());
        self.active_view = AppView::ConversationDetail {
            conversation_id: id.to_string(),
        };
        // A conversation opens at its top, not where the last one was left.
        self.library_pages
            .conversation_scroll
            .set_offset(gpui::Point::default());
        self.inbox_mail_visible = false;
        self.workspace_focus_handle.focus(window, cx);
        self.persist_view_and_notify(cx);
    }

    fn mutate_current_conversation(
        &mut self,
        update: impl FnOnce(&mut InboxConversation),
        cx: &mut Context<'_, Self>,
    ) {
        let AppView::ConversationDetail { conversation_id } = &self.active_view else {
            return;
        };
        if let Some(conversation) = self
            .inbox_conversations
            .iter_mut()
            .find(|conversation| conversation.id == *conversation_id)
        {
            update(conversation);
            self.persist_and_notify(cx);
        }
    }

    /// Web's Linked person: link the conversation's first participant to
    /// `person_id`, or unlink it with an empty id, and save.
    pub(super) fn link_current_conversation_person(
        &mut self,
        person_id: &str,
        cx: &mut Context<'_, Self>,
    ) {
        self.inbox_person_menu_open = false;
        let AppView::ConversationDetail { conversation_id } = &self.active_view else {
            return;
        };
        let changed = self
            .inbox_conversations
            .iter_mut()
            .find(|conversation| conversation.id == *conversation_id)
            .is_some_and(|conversation| conversation.link_person(Some(person_id.to_string())));
        if changed {
            self.persist_and_notify(cx);
        } else {
            cx.notify();
        }
    }

    /// Linked person, at the end of the line under the title: Unlinked,
    /// then every person in the directory.
    fn render_linked_person(
        &self,
        conversation: &InboxConversation,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let options = std::iter::once(DropdownOption {
            value: "".into(),
            label: "Unlinked".to_string(),
            description: None,
        })
        .chain(
            self.meetings_hub
                .read(cx)
                .people
                .iter()
                .map(|person| DropdownOption {
                    value: person.id.clone().into(),
                    label: person.display_name.clone(),
                    description: None,
                }),
        )
        .collect();
        let entity = cx.entity().downgrade();
        let toggle_entity = entity.clone();
        let on_toggle: ToggleHandler = Rc::new(move |_window, cx| {
            let _ = toggle_entity.update(cx, |this, cx| {
                this.inbox_person_menu_open = !this.inbox_person_menu_open;
                this.detail_actions_open = false;
                cx.notify();
            });
        });
        let on_select: SelectHandler = Rc::new(move |value, _window, cx| {
            let _ = entity.update(cx, |this, cx| {
                this.link_current_conversation_person(value, cx);
            });
        });
        // A quiet toolbar menu on the people line: "Link person" until one
        // is chosen, then their name; it floats rather than pushing the
        // conversation down.
        let linked = conversation.linked_person_id().unwrap_or_default();
        let linked_name = self
            .meetings_hub
            .read(cx)
            .people
            .iter()
            .find(|person| !linked.is_empty() && person.id == linked)
            .map(|person| person.display_name.clone());
        let trigger_label = linked_name
            .clone()
            .unwrap_or_else(|| LINK_PERSON_LABEL.to_string());
        // INBOX-08: the linked record opens from the conversation.
        let open_person = linked_name.map(|name| {
            let person_id = linked.to_string();
            let label = format!("Open {name} in People");
            on_press_view(
                web_button(
                    "open-linked-person",
                    WebButtonVariant::Ghost,
                    WebButtonSize::Small,
                    ButtonState::Enabled,
                )
                .debug_selector(|| "desktop-inbox-open-person".into())
                .aria_label(label.clone())
                .tooltip(move |window, cx| {
                    bruhs_ui::tooltip::Tooltip::new(label.clone()).build(window, cx)
                })
                .child("Open"),
                cx,
                move |this, window, cx| this.open_person_profile(&person_id, window, cx),
            )
        });
        div()
            .id("desktop-inbox-linked-person-row")
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            .child(
                crate::views::dropdown::Dropdown::new(
                    LINKED_PERSON_DROPDOWN_ID,
                    "Linked person",
                    linked,
                    vec![DropdownGroup {
                        label: None,
                        mark: None,
                        options,
                    }],
                    if self.inbox_person_menu_open {
                        Listbox::Popover
                    } else {
                        Listbox::Closed
                    },
                    on_toggle,
                    on_select,
                )
                .selection_label(trigger_label, None)
                .trigger_variant(crate::views::dropdown::DropdownTriggerVariant::Toolbar)
                .leading_icon(bruhs_ui::icons::USER_PLUS)
                .compact()
                .end_aligned_popover(px(LINKED_PERSON_MENU_WIDTH_PX)),
            )
            .children(open_person)
            .into_any_element()
    }

    /// Back to the list: "← Inbox" (an arrow when `words` is false), or
    /// a close icon beside the list when `close`.
    fn inbox_back_button(&self, close: bool, words: bool, cx: &Context<'_, Self>) -> AnyElement {
        let button = web_button(
            "back-to-inbox",
            WebButtonVariant::Ghost,
            if close || !words {
                WebButtonSize::IconSmall
            } else {
                WebButtonSize::Small
            },
            ButtonState::Enabled,
        )
        .debug_selector(|| "desktop-inbox-back".to_string())
        .track_focus(&self.inbox_back_focus)
        .aria_label("Back to Inbox")
        .map(|el| {
            on_press_view(el, cx, |this, window, cx| {
                this.back_to_inbox(window, cx);
            })
        });
        if close {
            button
                .tooltip(|window, cx| bruhs_ui::tooltip::Tooltip::new("Close").build(window, cx))
                .child(
                    svg()
                        .path(assets::CLOSE_ICON_PATH)
                        .size(px(theme::ICON_XS_PX))
                        .text_color(theme::rambutan_400()),
                )
                .into_any_element()
        } else {
            button
                .when(!words, |el| {
                    el.tooltip(|window, cx| {
                        bruhs_ui::tooltip::Tooltip::new("Back to Inbox").build(window, cx)
                    })
                })
                .child(
                    svg()
                        .path(bruhs_ui::icons::ARROW_LEFT)
                        .size(px(theme::ICON_XS_PX))
                        .text_color(theme::rambutan_400()),
                )
                .when(words, |el| el.child("Inbox"))
                .into_any_element()
        }
    }

    /// Keeps the reply box's text as its conversation's draft when it
    /// differs, so leaving the conversation (the box loses focus, or another
    /// conversation opens) or quitting never drops it (INBOX-18). Unchanged
    /// text leaves the conversation as it was.
    pub(super) fn keep_inbox_reply(&mut self, cx: &mut Context<'_, Self>) {
        let Some(id) = self.inbox_reply_for.as_deref() else {
            return;
        };
        let body = self.inbox_reply_input.read(cx).value().to_string();
        let Some(conversation) = self
            .inbox_conversations
            .iter_mut()
            .find(|conversation| conversation.id == id)
        else {
            return;
        };
        if conversation.draft_body() == body {
            return;
        }
        conversation.upsert_draft(body, EpochMs::now().as_millis());
        self.persist_and_notify(cx);
    }

    pub(super) fn save_inbox_draft(&mut self, cx: &mut Context<'_, Self>) {
        let body = self.inbox_reply_input.read(cx).value().to_string();
        self.mutate_current_conversation(
            move |conversation| conversation.upsert_draft(body, EpochMs::now().as_millis()),
            cx,
        );
    }

    pub(super) fn send_inbox_draft(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let body = self.inbox_reply_input.read(cx).value().to_string();
        if body.trim().is_empty() {
            return;
        }
        self.mutate_current_conversation(
            move |conversation| {
                let now = EpochMs::now().as_millis();
                conversation.upsert_draft(body, now);
                conversation.send_draft(now);
            },
            cx,
        );
        self.inbox_reply_input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    pub(super) fn delete_current_conversation(&mut self, cx: &mut Context<'_, Self>) {
        let AppView::ConversationDetail { conversation_id } = &self.active_view else {
            return;
        };
        self.inbox_conversations
            .retain(|conversation| conversation.id != *conversation_id);
        self.active_view = AppView::Inbox;
        self.persist_and_notify(cx);
    }

    fn ask_agent_about_current_conversation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let AppView::ConversationDetail { conversation_id } = &self.active_view else {
            return;
        };
        let Some(conversation) = self
            .inbox_conversations
            .iter()
            .find(|conversation| conversation.id == *conversation_id)
        else {
            return;
        };
        let prompt = bruhs_models::inbox_agent_prompt(conversation);
        let Some(chat) = self.active_thread().map(|thread| thread.chat.clone()) else {
            return;
        };
        self.active_view = AppView::Chat;
        chat.update(cx, |chat, cx| chat.set_composer_draft(prompt, window, cx));
        self.persist_and_notify(cx);
    }

    pub(super) fn render_inbox_page(&self, cx: &Context<'_, Self>) -> Div {
        if self.inbox_import_visible {
            return self.render_inbox_import(cx);
        }
        if self.inbox_mail_visible {
            return div()
                .flex_1()
                .h_full()
                .min_w_0()
                .child(self.connected_inbox.clone());
        }
        let now = EpochMs::now().as_millis();
        let query = self.inbox_search_input.read(cx).value();
        let (counts, total, page) = self.with_inbox_directory(|directory| {
            let account = self.current_inbox_account(&directory.accounts());
            let matches = directory.matching(&query, self.inbox_filter, account.as_ref(), now);
            (
                directory.counts(account.as_ref(), now),
                matches.len(),
                directory.page(&matches, self.inbox_page),
            )
        });
        // The docked sidebar lists the views; without it the page does.
        let views_on_page = !self.sidebar_docked_now.get();
        let start = InboxDirectory::page_start(total, self.inbox_page);
        let in_detail = matches!(self.active_view, AppView::ConversationDetail { .. });
        // The five filter tabs need about 400 CSS pixels; a narrower list
        // (beside a conversation, or a small window or large text) picks
        // its filter from a menu instead of clipping the tabs.
        let filter_menu = in_detail || self.page_width_css.get() < INBOX_FILTER_TABS_MIN_PX;
        let last = page.len().saturating_sub(1);
        // Rows outside the list's view draw empty at a row's height, with
        // their name, focus and press: a page lays out only what shows.
        let in_view = self.inbox_rows_in_view(page.len());
        let row_height = self.inbox_row_geometry.get().map(|(_, height)| height);
        let cards = page
            .into_iter()
            .enumerate()
            .map(|(index, card)| {
                let edge = RowEdge {
                    first: index == 0,
                    last: index == last,
                };
                let empty = row_height.filter(|_| !in_view.contains(&index));
                self.render_inbox_card(&card, in_detail, edge, empty, cx)
            })
            .collect::<Vec<_>>();
        let measure = {
            let geometry = self.inbox_row_geometry.clone();
            let scroll = self.library_pages.inbox_scroll.clone();
            let full = in_view.start;
            let measured = !in_view.is_empty();
            let rendered_offset = scroll.offset().y;
            let rendered_view = scroll.bounds().size.height;
            let view_id = cx.entity_id();
            move |rows: Vec<Bounds<Pixels>>, _window: &mut Window, cx: &mut App| {
                let mut moved = (scroll.offset().y - rendered_offset).abs() > gpui::px(0.5)
                    || (scroll.bounds().size.height - rendered_view).abs() > gpui::px(0.5);
                if measured {
                    if let (Some(first), Some(row)) = (rows.first(), rows.get(full)) {
                        let top = first.top() - scroll.bounds().top() - scroll.offset().y;
                        let next = (top, row.size.height);
                        if geometry.get().is_none_or(|(old_top, old_height)| {
                            (old_top - next.0).abs() > gpui::px(0.5)
                                || (old_height - next.1).abs() > gpui::px(0.5)
                        }) {
                            geometry.set(Some(next));
                            moved = true;
                        }
                    }
                }
                if moved {
                    // Draw again with the rows the new layout shows.
                    cx.defer(move |cx| cx.notify(view_id));
                }
            }
        };
        let (empty, next_step) = inbox_empty_state(
            &query,
            self.inbox_filter,
            self.saved_records_loaded,
            !self.inbox_conversations.is_empty(),
        );
        let empty_action = inbox_empty_action(
            &query,
            self.inbox_filter,
            self.saved_records_loaded,
            !self.inbox_conversations.is_empty(),
        );

        div()
            .debug_selector(|| "desktop-inbox-page".into())
            .flex_1()
            .h_full()
            .min_w_0()
            .bg(cx.theme().background)
            .flex()
            .flex_col()
            // Beside an open conversation the list keeps only its search,
            // filters and rows; Email and Import move next to the search.
            .when(!in_detail, |page| {
                page.child(
                    self.in_top_bar(
                        crate::views::page_header::page_header("Inbox", None).child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(self.inbox_email_button(true, cx))
                                .child(self.inbox_import_button(false, cx)),
                        ),
                    ),
                )
            })
            .child(
                div()
                    .id("inbox-library-scroll")
                    .flex_1()
                    .min_h_0()
                    .track_scroll(&self.library_pages.inbox_scroll)
                    .overflow_y_scroll()
                    .when(in_detail, |pane| pane.px_3().pt_3())
                    .when(!in_detail, |pane| pane.px(px(PAGE_GUTTER_PX)).pt_4())
                    .pb_4()
                    // Start under the page title, as tall as its rows: a
                    // stretched column would be held to the viewport,
                    // leaving nothing to scroll to. Centred across a wide
                    // page, as Meetings centres its column.
                    .flex()
                    .items_start()
                    .justify_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(1024.0))
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .debug_selector(|| {
                                                        "desktop-inbox-search".into()
                                                    })
                                                    .flex_1()
                                                    .min_w_0()
                                                    .child(
                                                        Input::new(&self.inbox_search_input)
                                                            .aria_label("Search inbox")
                                                            .role(Role::SearchInput),
                                                    ),
                                            )
                                            .when(in_detail, |row| {
                                                row.child(self.inbox_email_button(true, cx))
                                                    .child(self.inbox_import_button(true, cx))
                                            }),
                                    )
                                    .when(views_on_page && filter_menu, |column| {
                                        column.child(self.render_inbox_filter_menu(cx))
                                    })
                                    .when(views_on_page && !filter_menu, |column| {
                                        column.child(
                                            self.render_inbox_filter_tabs(counts, cx).self_start(),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .on_children_prepainted(measure)
                                    .id("desktop-inbox-conversations")
                                    .role(Role::Region)
                                    .aria_label("Conversations")
                                    .flex()
                                    .flex_col()
                                    .rounded(px(INBOX_LIST_RADIUS_PX))
                                    .border_1()
                                    .border_color(theme::longan_800())
                                    .overflow_hidden()
                                    .children(cards)
                                    .when(total == 0, |element| {
                                        element.child(
                                            bruhs_ui::empty_state::EmptyState::new()
                                                .child(
                                                    bruhs_ui::empty_state::empty_state_heading(
                                                        empty,
                                                    )
                                                    .id("desktop-inbox-empty")
                                                    .debug_selector(|| "desktop-inbox-empty".into())
                                                    .role(Role::Status)
                                                    .aria_label(empty),
                                                )
                                                // After the heading, which is a child
                                                // for its own role and name.
                                                .child(
                                                    bruhs_ui::empty_state::empty_state_description(
                                                        next_step,
                                                    ),
                                                )
                                                .children(empty_action.map(|action| {
                                                    self.inbox_empty_action_button(action, cx)
                                                })),
                                        )
                                    }),
                            ),
                    )
                    .vertical_scrollbar(&self.library_pages.inbox_scroll),
            )
            .when(total > INBOX_PAGE_SIZE, |element| {
                element.child(
                    div()
                        .id("desktop-inbox-pages")
                        .role(Role::Navigation)
                        .aria_label("Inbox pages")
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(theme::longan_800())
                        .child(self.inbox_page_button(
                            "desktop-inbox-previous",
                            "Previous",
                            start == 0,
                            (start / INBOX_PAGE_SIZE).saturating_sub(1),
                            cx,
                        ))
                        .child(
                            div()
                                .id("desktop-inbox-page-status")
                                .role(Role::Status)
                                .text_size(px(12.0))
                                .text_color(theme::rambutan_400())
                                .child(format!(
                                    "{} to {} of {}",
                                    start + 1,
                                    (start + INBOX_PAGE_SIZE).min(total),
                                    total
                                )),
                        )
                        .child(self.inbox_page_button(
                            "desktop-inbox-next",
                            "Next",
                            start + INBOX_PAGE_SIZE >= total,
                            start / INBOX_PAGE_SIZE + 1,
                            cx,
                        )),
                )
            })
    }

    /// Inbox / Unread / Snoozed / Archived / All: the theme's segmented
    /// control, with each view's count.
    fn render_inbox_filter_tabs(
        &self,
        counts: bruhs_models::InboxCounts,
        cx: &Context<'_, Self>,
    ) -> bruhs_ui::tabs::Tabs {
        let view = cx.entity().downgrade();
        bruhs_ui::tabs::Tabs::new(
            "desktop-inbox-filter-group",
            "Inbox filter",
            bruhs_ui::tabs::TabStyle::Segmented,
            InboxFilter::ALL
                .iter()
                .position(|value| *value == self.inbox_filter)
                .unwrap_or(0),
        )
        .items(InboxFilter::ALL.into_iter().map(|value| {
            let count = Some(match value {
                InboxFilter::Inbox => counts.open,
                InboxFilter::Unread => counts.unread,
                InboxFilter::Snoozed => counts.snoozed,
                InboxFilter::Archived | InboxFilter::All => 0,
            })
            .filter(|count| *count > 0);
            bruhs_ui::tabs::TabItem::new(
                ("inbox-filter", element_key(value.label())),
                count.map_or_else(
                    || value.label().to_string(),
                    |count| format!("{}, {count}", value.label()),
                ),
            )
            .debug_selector(format!("desktop-inbox-filter-{}", value.label()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(value.label())
                    .when_some(count, |tab, count| {
                        tab.child(
                            div()
                                .font_features(theme::tabular_nums())
                                .text_color(theme::rambutan_500())
                                .child(count.to_string()),
                        )
                    }),
            )
        }))
        .on_select(move |index, _, cx| {
            if let Some(&value) = InboxFilter::ALL.get(index) {
                view.update(cx, |this, cx| {
                    this.inbox_filter = value;
                    this.inbox_page = 0;
                    cx.notify();
                })
                .ok();
            }
        })
    }

    /// Beside an open conversation the five filters don't fit as tabs, so
    /// they are a list.
    fn render_inbox_filter_menu(&self, cx: &Context<'_, Self>) -> AnyElement {
        let entity = cx.entity().downgrade();
        let toggle_entity = entity.clone();
        let on_toggle: ToggleHandler = Rc::new(move |_window, cx| {
            let _ = toggle_entity.update(cx, |this, cx| {
                this.inbox_filter_menu_open = !this.inbox_filter_menu_open;
                this.inbox_person_menu_open = false;
                this.detail_actions_open = false;
                cx.notify();
            });
        });
        let on_select: SelectHandler = Rc::new(move |value, _window, cx| {
            let _ = entity.update(cx, |this, cx| {
                if let Some(filter) = InboxFilter::ALL
                    .into_iter()
                    .find(|filter| filter.label() == &*value)
                {
                    this.inbox_filter = filter;
                    this.inbox_page = 0;
                }
                this.inbox_filter_menu_open = false;
                cx.notify();
            });
        });
        let options = InboxFilter::ALL
            .into_iter()
            .map(|filter| DropdownOption {
                value: filter.label().into(),
                label: filter.label().to_string(),
                description: None,
            })
            .collect();
        div()
            .w(px(160.0))
            .child(dropdown(
                "desktop-inbox-filter-menu",
                "Inbox filter",
                self.inbox_filter.label(),
                vec![DropdownGroup {
                    label: None,
                    mark: None,
                    options,
                }],
                Listbox::open_if(self.inbox_filter_menu_open),
                on_toggle,
                on_select,
            ))
            .into_any_element()
    }

    /// Email: the connected mail view. `compact` beside an open
    /// conversation, where it is an icon.
    fn inbox_email_button(&self, compact: bool, cx: &Context<'_, Self>) -> AnyElement {
        let button = web_button(
            "desktop-inbox-email",
            if compact {
                WebButtonVariant::Ghost
            } else {
                WebButtonVariant::Outline
            },
            if compact {
                WebButtonSize::IconDefault
            } else {
                WebButtonSize::Small
            },
            ButtonState::Enabled,
        )
        .debug_selector(|| "desktop-inbox-email".into())
        .aria_label("Email")
        .map(|el| {
            on_press_view(el, cx, |this, window, cx| {
                this.activate_sidebar_view(AppView::Inbox, window, cx);
                this.open_connected_inbox(cx);
            })
        });
        if compact {
            button
                .tooltip(|window, cx| bruhs_ui::tooltip::Tooltip::new("Email").build(window, cx))
                .child(
                    svg()
                        .path(assets::MAIL_ICON_PATH)
                        .size(px(theme::ICON_PX))
                        .text_color(theme::rambutan_300()),
                )
                .into_any_element()
        } else {
            button.child("Email").into_any_element()
        }
    }

    /// Import conversation. `compact` beside an open conversation, where it
    /// is an icon.
    /// The empty list's next step, as a button.
    fn inbox_empty_action_button(
        &self,
        action: InboxEmptyAction,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let (id, label, variant): (&'static str, &'static str, _) = match action {
            InboxEmptyAction::Import => (
                "desktop-inbox-empty-import",
                "Import a message",
                WebButtonVariant::Primary,
            ),
            InboxEmptyAction::ShowAll => (
                "desktop-inbox-empty-all",
                "Show all",
                WebButtonVariant::Outline,
            ),
            InboxEmptyAction::ClearSearch => (
                "desktop-inbox-empty-clear",
                "Clear search",
                WebButtonVariant::Outline,
            ),
        };
        web_button(id, variant, WebButtonSize::Small, ButtonState::Enabled)
            .debug_selector(move || id.to_string())
            .aria_label(label)
            .mt_2()
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| match action {
                InboxEmptyAction::Import => this.start_inbox_import(window, cx),
                InboxEmptyAction::ShowAll => {
                    this.inbox_filter = InboxFilter::All;
                    this.inbox_page = 0;
                    cx.notify();
                }
                InboxEmptyAction::ClearSearch => {
                    this.inbox_search_input
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    this.inbox_page = 0;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn inbox_import_button(&self, compact: bool, cx: &Context<'_, Self>) -> AnyElement {
        let button = web_button(
            "desktop-import-conversation",
            if compact {
                WebButtonVariant::Ghost
            } else {
                WebButtonVariant::Primary
            },
            if compact {
                WebButtonSize::IconDefault
            } else {
                WebButtonSize::Small
            },
            ButtonState::Enabled,
        )
        .debug_selector(|| "desktop-import-conversation".into())
        .aria_label("Import conversation")
        .track_focus(&self.inbox_import_focus)
        .on_click(cx.listener(|this, _, window, cx| this.start_inbox_import(window, cx)));
        if compact {
            button
                .tooltip(|window, cx| {
                    bruhs_ui::tooltip::Tooltip::new("Import conversation").build(window, cx)
                })
                .child(
                    svg()
                        .path(assets::PLUS_ICON_PATH)
                        .size(px(theme::ICON_PX))
                        .text_color(theme::rambutan_300()),
                )
                .into_any_element()
        } else {
            button.child("Import conversation").into_any_element()
        }
    }

    fn inbox_page_button(
        &self,
        id: &'static str,
        label: &'static str,
        disabled: bool,
        page: usize,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        web_button(
            id,
            WebButtonVariant::Ghost,
            WebButtonSize::Default,
            ButtonState::disabled_if(disabled),
        )
        .debug_selector(move || id.into())
        .aria_label(label)
        .min_h(px(theme::CONTROL_PX))
        .when(!disabled, |button| {
            on_press_view(button, cx, move |this, _, cx| {
                this.inbox_page = page;
                cx.notify();
            })
        })
        .child(label)
        .into_any_element()
    }

    /// One conversation row. `compact` beside an open conversation, where
    /// the row leaves out its source so the sender has room.
    /// Which of a conversation's `count` messages the view shows (with
    /// some margin either side), from the heights they were last drawn at.
    fn inbox_messages_in_view(&self, conversation_id: &str, count: usize) -> MessageRows {
        const MARGIN_PX: f32 = 400.0;
        let geometry = self.inbox_message_geometry.borrow();
        let scroll = &self.library_pages.conversation_scroll;
        let fresh = geometry.conversation != conversation_id;
        let view = f32::from(scroll.bounds().size.height);
        // Until the view has a size, draw the opening screenful.
        let view = if view < 1.0 { 2000.0 } else { view };
        let top = if fresh { 0.0 } else { f32::from(geometry.top) };
        let from = f32::from(-scroll.offset().y) - MARGIN_PX;
        let to = from + view + 2.0 * MARGIN_PX;
        let estimate = if fresh { None } else { geometry.estimate() };
        let gap = if fresh { 0.0 } else { f32::from(geometry.gap) };
        let mut y = top;
        let rows = (0..count)
            .map(|index| {
                let measured = (!fresh)
                    .then(|| geometry.heights.get(index).copied().flatten())
                    .flatten();
                let height = measured.or(estimate).map_or(MESSAGE_ESTIMATE_PX, f32::from);
                let shown = y + height >= from && y <= to;
                y += height + gap;
                // An unmeasured message is drawn in full once in view.
                (!shown).then(|| {
                    measured
                        .or(estimate)
                        .unwrap_or(gpui::px(MESSAGE_ESTIMATE_PX))
                })
            })
            .collect();
        MessageRows(Rc::new(rows))
    }

    /// Records the drawn messages' heights, the column's top and the gap
    /// between messages; draws again when they moved.
    fn measure_inbox_messages(
        &self,
        conversation_id: &str,
        rows: MessageRows,
        view_id: gpui::EntityId,
    ) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static {
        let geometry = self.inbox_message_geometry.clone();
        let scroll = self.library_pages.conversation_scroll.clone();
        let conversation_id = conversation_id.to_string();
        let rendered_offset = scroll.offset().y;
        let rendered_view = scroll.bounds().size.height;
        move |bounds, _window, cx| {
            let Some(first) = bounds.first() else {
                return;
            };
            let mut geometry = geometry.borrow_mut();
            let width = first.size.width;
            if geometry.conversation != conversation_id
                || (geometry.width - width).abs() > gpui::px(0.5)
            {
                // Another conversation, or another width: wrapping changed.
                *geometry = MessageGeometry {
                    conversation: conversation_id.clone(),
                    width,
                    ..MessageGeometry::default()
                };
            }
            let mut moved = (scroll.offset().y - rendered_offset).abs() > gpui::px(0.5)
                || (scroll.bounds().size.height - rendered_view).abs() > gpui::px(0.5);
            let top = first.top() - scroll.bounds().top() - scroll.offset().y;
            if (geometry.top - top).abs() > gpui::px(0.5) {
                geometry.top = top;
                moved = true;
            }
            if let [a, b, ..] = bounds.as_slice() {
                let gap = b.top() - a.bottom();
                if (geometry.gap - gap).abs() > gpui::px(0.5) {
                    geometry.gap = gap;
                    moved = true;
                }
            }
            geometry.heights.resize(bounds.len(), None);
            for (index, row) in bounds.iter().enumerate() {
                if rows.empty_height(index).is_some() {
                    continue;
                }
                let height = Some(row.size.height);
                if geometry.heights[index]
                    .is_none_or(|old| (old - row.size.height).abs() > gpui::px(0.5))
                {
                    geometry.heights[index] = height;
                    moved = true;
                }
            }
            if moved {
                cx.defer(move |cx| cx.notify(view_id));
            }
        }
    }

    /// The rows of a page of `rows` that the list's view shows, with a few
    /// either side; every row until the list has been drawn once.
    fn inbox_rows_in_view(&self, rows: usize) -> std::ops::Range<usize> {
        const OVERSCAN: usize = 3;
        let Some((top, height)) = self.inbox_row_geometry.get() else {
            return 0..rows;
        };
        let scroll = &self.library_pages.inbox_scroll;
        let height = f32::from(height);
        let view = f32::from(scroll.bounds().size.height);
        if height < 1.0 || view < 1.0 {
            return 0..rows;
        }
        let from = f32::from(-scroll.offset().y - top);
        let first = (from / height).floor().max(0.0).to_usize_saturating();
        let end = ((from + view) / height)
            .ceil()
            .max(0.0)
            .to_usize_saturating();
        let first = first.saturating_sub(OVERSCAN).min(rows);
        first..end.saturating_add(OVERSCAN).clamp(first, rows)
    }

    /// One row of the list; `empty` draws it at that height with its name,
    /// focus and press but without its content, for rows out of view.
    fn render_inbox_card(
        &self,
        conversation: &InboxCard,
        compact: bool,
        edge: RowEdge,
        empty: Option<Pixels>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let id = conversation.id.clone();
        let key = element_key(&id);
        let selected = matches!(
            &self.active_view,
            AppView::ConversationDetail { conversation_id } if conversation_id == &id
        );
        let focus = self
            .inbox_row_focus
            .borrow_mut()
            .entry(id.clone())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let subject = if conversation.subject.trim().is_empty() {
            "(No subject)".to_string()
        } else {
            conversation.subject.clone()
        };
        // One line: the subject, then the preview in a quieter tone.
        let subject_len = subject.len();
        let line = if conversation.preview.trim().is_empty() {
            subject
        } else {
            format!("{subject} — {}", conversation.preview)
        };
        let line_len = line.len();
        let summary = StyledText::new(line).with_highlights([
            (
                0..subject_len,
                HighlightStyle {
                    color: Some(if conversation.unread {
                        theme::rambutan_200()
                    } else {
                        theme::rambutan_300()
                    }),
                    ..Default::default()
                },
            ),
            (
                subject_len..line_len,
                HighlightStyle {
                    color: Some(theme::rambutan_500()),
                    ..Default::default()
                },
            ),
        ]);
        let meta = |text: SharedString| {
            div()
                .flex_shrink_0()
                .font_family(theme::UI_SMALL_FONT_FAMILY)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(12.0))
                .line_height(relative(1.5))
                .child(text)
        };
        let row = div()
            .id(("inbox-card", key))
            .aria_selected(selected)
            .debug_selector(move || format!("desktop-inbox-card-{key}"))
            .role(Role::Button)
            .aria_label(inbox_row_label(conversation))
            .track_focus(&focus)
            .cursor_pointer()
            .w_full()
            .min_w_0()
            .when(selected, |row| row.bg(theme::selection()))
            .when(!selected, |row| {
                row.bg(theme::longan_900().opacity(0.45))
                    .hover(|element| element.bg(theme::fill_hover()))
            })
            // gpui clips to rectangles, so the end rows round their own
            // corners inside the list's; the list's border closes the last
            // row, whose own line stays for the focus colour only.
            .when(edge.first, |row| row.rounded_t(px(INBOX_ROW_RADIUS_PX)))
            .when(edge.last, |row| row.rounded_b(px(INBOX_ROW_RADIUS_PX)))
            .border_b_1()
            .border_color(if edge.last {
                gpui::transparent_black()
            } else {
                theme::longan_800()
            })
            .px_3()
            .py_2()
            .focus_visible(|element| element.border_color(theme::persimmon_400()))
            .map(|el| {
                on_press_view(el, cx, move |this, window, cx| {
                    // Opening a row lands on Back to Inbox, which returns
                    // here.
                    this.inbox_return_row = Some(id.clone());
                    this.select_inbox_conversation(&id, window, cx);
                    this.inbox_back_focus.focus(window, cx);
                })
            });
        if let Some(height) = empty {
            return row.h(height).into_any_element();
        }
        row
            // Unread rows are told by their semibold, brighter sender: no
            // dot, which would read as a bulleted list.
            .flex()
            .items_start()
            .child(
                div()
                    .debug_selector(move || format!("desktop-inbox-card-body-{key}"))
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        // The sender (semibold while unread), then Draft,
                        // Important, the source and the date.
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(
                                div()
                                    .truncate()
                                    .font_family(theme::UI_FONT_FAMILY)
                                    .text_size(px(13.0))
                                    .line_height(relative(1.5))
                                    .min_w_0()
                                    .flex_1()
                                    .font_weight(if conversation.unread {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if conversation.unread {
                                        theme::rambutan_100()
                                    } else {
                                        theme::rambutan_300()
                                    })
                                    .child(conversation.sender.clone()),
                            )
                            .when(conversation.has_draft, |line| {
                                line.child(
                                    meta("Draft".into())
                                        .debug_selector(move || {
                                            format!("desktop-inbox-card-draft-{key}")
                                        })
                                        .text_color(theme::persimmon_400()),
                                )
                            })
                            .when(conversation.important, |line| {
                                line.child(
                                    meta("Important".into()).text_color(theme::rambutan_200()),
                                )
                            })
                            // The source as its icon, then the date.
                            .when(!compact, |line| {
                                line.child(
                                    super::inbox_sidebar_ui::source_mark(
                                        SharedString::from(format!("inbox-card-source-{key}")),
                                        conversation.source,
                                        INBOX_SOURCE_ICON_PX,
                                    )
                                    .self_center(),
                                )
                            })
                            .child(
                                meta(inbox_date(conversation.message_at_ms).into())
                                    .font_features(theme::tabular_nums())
                                    .text_color(theme::rambutan_500()),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .font_family(theme::CODE_FONT_FAMILY)
                            .text_size(px(13.0))
                            .line_height(relative(1.5))
                            .child(summary),
                    ),
            )
            .into_any_element()
    }

    fn render_inbox_import(&self, cx: &Context<'_, Self>) -> Div {
        use bruhs_ui::field::Field;
        let missing =
            |empty: bool, error: &'static str| (self.inbox_import_tried && empty).then_some(error);
        let sender_error = missing(
            self.inbox_sender_input.read(cx).value().trim().is_empty(),
            "Add who it's from.",
        );
        let message_error = missing(
            self.inbox_body_input.read(cx).value().trim().is_empty(),
            "Add the message.",
        );
        // A field Tab lands on scrolls into view, as in a browser.
        let scroll = &self.library_pages.inbox_import_scroll;
        let reveal = |id: &'static str, focus: &gpui::FocusHandle, field: Field| {
            let row = import_row()
                .debug_selector(move || format!("desktop-inbox-{id}"))
                .child(field);
            reveal_on_focus(focus, scroll, row).id(id)
        };
        div()
            .flex_1()
            .h_full()
            .bg(cx.theme().background)
            .flex()
            .flex_col()
            .child(self.in_top_bar(crate::views::page_header::page_header(
                "Import conversation",
                None,
            )))
            .child(
                div()
                    .id("desktop-inbox-import-scroll")
                    .debug_selector(|| "desktop-inbox-import-scroll".into())
                    .flex_1()
                    .min_h_0()
                    .track_scroll(&self.library_pages.inbox_import_scroll)
                    .overflow_y_scroll()
                    .px(px(PAGE_GUTTER_PX))
                    .py_4()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        import_row().child(
                            Field::new().label("Source").child(
                                div().flex().flex_wrap().gap_1().children(
                                    InboxSource::ALL
                                        .into_iter()
                                        .map(|source| self.inbox_source_button(source, cx)),
                                ),
                            ),
                        ),
                    )
                    .child(reveal(
                        "import-from",
                        &self.inbox_sender_input.focus_handle(cx),
                        Field::new()
                            .label("From")
                            .error(sender_error)
                            .child(Input::new(&self.inbox_sender_input).aria_label("From")),
                    ))
                    .when(self.inbox_import_source == InboxSource::Email, |form| {
                        form.child(reveal(
                            "import-address",
                            &self.inbox_address_input.focus_handle(cx),
                            Field::new().label("Email address (optional)").child(
                                Input::new(&self.inbox_address_input).aria_label("Email address"),
                            ),
                        ))
                    })
                    .child(reveal(
                        "import-subject",
                        &self.inbox_subject_input.focus_handle(cx),
                        Field::new()
                            .label("Subject (optional)")
                            .child(Input::new(&self.inbox_subject_input).aria_label("Subject")),
                    ))
                    .child(reveal(
                        "import-message",
                        &self.inbox_body_input.focus_handle(cx),
                        Field::new()
                            .label("Message")
                            .error(message_error)
                            .child(Textarea::new(&self.inbox_body_input).aria_label("Message")),
                    ))
                    .when_some(self.persistence_error.clone(), |element, error| {
                        element.child(import_row().child(bruhs_ui::field::field_error(error)))
                    })
                    .vertical_scrollbar(&self.library_pages.inbox_import_scroll),
            )
            // The actions stay below the scroll area, so a short window or
            // large text never hides them.
            .child(
                div()
                    .flex_none()
                    .px(px(PAGE_GUTTER_PX))
                    .py_3()
                    .border_t_1()
                    .border_color(theme::longan_800())
                    .child(
                        import_row()
                            .flex()
                            .flex_wrap()
                            .justify_end()
                            .gap_2()
                            .child(
                                web_button(
                                    "cancel-inbox-import",
                                    WebButtonVariant::Outline,
                                    WebButtonSize::Default,
                                    ButtonState::Enabled,
                                )
                                .debug_selector(|| "desktop-inbox-import-cancel".into())
                                .aria_label("Cancel")
                                .child("Cancel")
                                .on_click(cx.listener(
                                    |this, _event, window, cx| this.cancel_inbox_import(window, cx),
                                )),
                            )
                            .child(
                                web_button(
                                    "save-inbox-import",
                                    WebButtonVariant::Primary,
                                    WebButtonSize::Default,
                                    ButtonState::Enabled,
                                )
                                .debug_selector(|| "desktop-inbox-import-submit".into())
                                .aria_label("Import")
                                .child("Import")
                                .on_click(cx.listener(
                                    |this, _event, window, cx| this.save_inbox_import(window, cx),
                                )),
                            ),
                    ),
            )
    }

    pub(super) fn render_conversation_detail(
        &self,
        conversation_id: &str,
        narrow: bool,
        split: bool,
        short: bool,
        cx: &Context<'_, Self>,
    ) -> Div {
        let Some(conversation) = self
            .inbox_conversations
            .iter()
            .find(|conversation| conversation.id == conversation_id)
        else {
            return self.render_inbox_page(cx);
        };
        // Web `px-3 sm:px-5`; `narrow` is below `sm`.
        let gutter = if narrow {
            CONVERSATION_GUTTER_COMPACT_PX
        } else {
            CONVERSATION_GUTTER_PX
        };
        let shown_messages = conversation
            .messages
            .iter()
            .filter(|message| message.send_state != bruhs_models::MessageSendState::Draft)
            .count();
        // Messages outside the view draw empty at their measured (or
        // estimated) height: a long thread lays out only what shows.
        let message_rows = self.inbox_messages_in_view(conversation_id, shown_messages);
        let messages = conversation
            .messages
            .iter()
            .filter(|message| message.send_state != bruhs_models::MessageSendState::Draft)
            .enumerate()
            .map(|(index, message)| {
                if let Some(height) = message_rows.empty_height(index) {
                    return div().w_full().h(height).into_any_element();
                }
                let outgoing = message.direction == bruhs_models::MessageDirection::Outgoing;
                // Web: a block 88% of the column, at its left when
                // received and its right when sent.
                div()
                    .w_full()
                    .flex()
                    .when(outgoing, |row| row.justify_end())
                    .child(
                        div()
                            .id(("inbox-message", index))
                            .debug_selector(move || format!("desktop-inbox-message-{index}"))
                            .min_w_0()
                            .w(relative(CONVERSATION_MESSAGE_WIDTH))
                            .rounded(px(8.0))
                            .when(outgoing, |message| message.rounded_br(px(4.0)))
                            .when(!outgoing, |message| message.rounded_bl(px(4.0)))
                            .bg(if outgoing {
                                theme::longan_800()
                            } else {
                                theme::longan_900()
                            })
                            .border_1()
                            .border_color(if outgoing {
                                theme::longan_700()
                            } else {
                                theme::longan_800()
                            })
                            .px_3()
                            .py(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_baseline()
                                    .justify_between()
                                    .gap_x(px(16.0))
                                    .gap_y_1()
                                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(12.0))
                                    .text_color(theme::rambutan_500())
                                    .child(div().min_w_0().child(message.sender_name.clone()))
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_baseline()
                                            .gap_3()
                                            .when_some(inbox_message_note(message), |row, note| {
                                                row.child(
                                                    div()
                                                        .debug_selector(move || {
                                                            format!(
                                                                "desktop-inbox-message-logged-{index}"
                                                            )
                                                        })
                                                        .text_color(theme::rambutan_400())
                                                        .child(note),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .debug_selector(move || {
                                                        format!(
                                                            "desktop-inbox-message-time-{index}"
                                                        )
                                                    })
                                                    .font_features(theme::tabular_nums())
                                                    .child(inbox_message_time(message.sent_at_ms)),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .mt_1()
                                    .font_family(theme::CODE_FONT_FAMILY)
                                    .text_size(px(14.0))
                                    .text_color(theme::rambutan_200())
                                    .child(message.body.clone()),
                            ),
                    )
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        let archived = conversation.archived;
        let unread = conversation.unread;
        let important = conversation.labels.iter().any(|label| label == "important");
        let snoozed = conversation
            .snoozed_until_ms
            .is_some_and(|at| at > EpochMs::now().as_millis());

        // The conversation's row in the window's top bar: the list's name
        // beside the list (else back to it), space that drags the window,
        // then the conversation's actions. It narrows to icons, never wraps.
        let words = self.page_bar_density() > PageBarDensity::Icons;
        let bar = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap_2()
            .map(|row| {
                if split {
                    row.child(crate::views::page_header::page_title("Inbox"))
                } else {
                    row.child(self.inbox_back_button(false, words, cx))
                }
            })
            .child(crate::views::page_header::drag_space())
            .child(
                div()
                    .id("desktop-inbox-actions")
                    .debug_selector(|| "desktop-inbox-actions".to_string())
                    .role(Role::Group)
                    .aria_label("Conversation toolbar")
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Self::page_bar_button(
                            "desktop-inbox-ask-agent",
                            WebButtonVariant::Ghost,
                            bruhs_ui::icons::BOT,
                            "Ask agent",
                            "Ask agent about this conversation",
                            words,
                        )
                        .map(|el| {
                            on_press_view(el, cx, |this, window, cx| {
                                this.ask_agent_about_current_conversation(window, cx);
                            })
                        }),
                    )
                    .child(
                        Self::page_bar_button(
                            "desktop-inbox-archive",
                            WebButtonVariant::Outline,
                            assets::ARCHIVE_ICON_PATH,
                            if archived { "Unarchive" } else { "Archive" },
                            if archived {
                                "Unarchive conversation"
                            } else {
                                "Archive conversation"
                            },
                            words,
                        )
                        .map(|el| {
                            on_press_view(el, cx, move |this, _, cx| {
                                this.mutate_current_conversation(
                                    |conversation| conversation.set_archived(!archived),
                                    cx,
                                );
                            })
                        }),
                    )
                    .child(self.detail_actions_menu(
                        "desktop-inbox-more-actions",
                        "More conversation actions",
                        vec![
                            (
                                "read",
                                if unread { "Mark read" } else { "Mark unread" },
                                assets::MESSAGE_SQUARE_ICON_PATH,
                            ),
                            (
                                "snooze",
                                if snoozed {
                                    "Unsnooze"
                                } else {
                                    "Snooze for 24 hours"
                                },
                                assets::CALENDAR_ICON_PATH,
                            ),
                            (
                                "importance",
                                if important {
                                    "Remove importance"
                                } else {
                                    "Mark important"
                                },
                                assets::BOOKMARK_ICON_PATH,
                            ),
                            ("delete", "Delete", IconName::Trash.path()),
                        ],
                        move |this, command, window, cx| match command {
                            "read" => this.mutate_current_conversation(
                                |conversation| conversation.mark_read(unread),
                                cx,
                            ),
                            "snooze" => this.mutate_current_conversation(
                                |conversation| {
                                    conversation.snooze_until(
                                        (!snoozed).then(|| EpochMs::now().as_millis() + 86_400_000),
                                    )
                                },
                                cx,
                            ),
                            "importance" => this.mutate_current_conversation(
                                |conversation| conversation.toggle_label("important"),
                                cx,
                            ),
                            "delete" => this.request_record_delete(window, cx),
                            _ => {}
                        },
                        cx,
                    ))
                    .when(split, |actions| {
                        actions.child(self.inbox_back_button(true, words, cx))
                    }),
            );
        let header = div()
            .flex_shrink_0()
            .px(px(gutter))
            .pt_4()
            .pb_3()
            .border_b_1()
            .border_color(theme::longan_800())
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .id("desktop-inbox-conversation-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(conversation.subject.clone())
                    .debug_selector(|| "desktop-inbox-conversation-title".to_string())
                    .font_family(theme::HEADING_FONT_FAMILY)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(20.0))
                    .line_height(relative(1.35))
                    .text_color(theme::rambutan_100())
                    .line_clamp(3)
                    .tooltip({
                        let title = conversation.subject.clone();
                        move |window, cx| {
                            bruhs_ui::tooltip::Tooltip::new(title.clone()).build(window, cx)
                        }
                    })
                    .child(conversation.subject.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_x_3()
                    .gap_y_2()
                    .child(
                        div()
                            .debug_selector(|| "desktop-inbox-conversation-subtitle".to_string())
                            .min_w_0()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_x_3()
                            .gap_y_1()
                            .font_family(theme::UI_SMALL_FONT_FAMILY)
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(12.0))
                            .text_color(theme::rambutan_400())
                            .child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(super::inbox_sidebar_ui::source_mark(
                                        "inbox-conversation-source".into(),
                                        conversation.source,
                                        INBOX_SOURCE_ICON_PX,
                                    ))
                                    .child(
                                        div().min_w_0().child(conversation_people(conversation)),
                                    ),
                            )
                            .when(important, |el| {
                                el.child(div().text_color(theme::rambutan_200()).child("Important"))
                            })
                            .when(snoozed, |el| {
                                el.child(div().text_color(theme::rambutan_200()).child("Snoozed"))
                            }),
                    )
                    .child(self.render_linked_person(conversation, cx)),
            );
        // In line with the title, `max-w-3xl` wide.
        let column = div()
            .on_children_prepainted(self.measure_inbox_messages(
                conversation_id,
                message_rows,
                cx.entity_id(),
            ))
            .id("desktop-inbox-messages")
            .role(Role::Region)
            .aria_label("Conversation messages")
            .debug_selector(|| "desktop-inbox-message-column".to_string())
            .w_full()
            .max_w(px(CONVERSATION_COLUMN_PX + 2.0 * gutter))
            .px(px(gutter))
            .py_4()
            .flex()
            .flex_col()
            .gap_3()
            .children(messages);
        let reply = div()
            .flex_shrink_0()
            .border_t_1()
            .border_color(theme::longan_800())
            .bg(theme::longan_950())
            .px(px(gutter))
            .py_3()
            .flex()
            .child(
                // A three-row reply box in the message column's
                // width, the hint at its left and the actions at its
                // right.
                div()
                    .debug_selector(|| "desktop-inbox-reply".to_string())
                    .w_full()
                    .max_w(px(CONVERSATION_COLUMN_PX))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .debug_selector(|| "desktop-inbox-reply-box".to_string())
                            .child(
                                Textarea::new(&self.inbox_reply_input)
                                    .h(px(REPLY_BOX_HEIGHT_PX))
                                    .aria_label("Reply draft"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .debug_selector(|| "desktop-inbox-reply-hint".to_string())
                                    .font_family(theme::UI_SMALL_FONT_FAMILY)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(12.0))
                                    .text_color(theme::rambutan_400())
                                    .child(bruhs_ui::kbd::shortcut_hint(bruhs_models::REPLY_HINT)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        web_button(
                                            "save-inbox-draft",
                                            WebButtonVariant::Outline,
                                            WebButtonSize::Default,
                                            ButtonState::Enabled,
                                        )
                                        .border_color(theme::longan_700())
                                        .text_color(theme::rambutan_300())
                                        .debug_selector(|| "desktop-inbox-save-draft".into())
                                        .aria_label("Save draft")
                                        .child("Save draft")
                                        .on_click(
                                            cx.listener(|this, _event, _window, cx| {
                                                this.save_inbox_draft(cx)
                                            }),
                                        ),
                                    )
                                    .child(
                                        web_button(
                                            "send-inbox-draft",
                                            WebButtonVariant::Primary,
                                            WebButtonSize::Default,
                                            ButtonState::disabled_if(
                                                self.inbox_reply_input
                                                    .read(cx)
                                                    .value()
                                                    .trim()
                                                    .is_empty(),
                                            ),
                                        )
                                        .debug_selector(|| "desktop-inbox-log-reply".into())
                                        .aria_label("Log reply")
                                        .child("Log reply")
                                        .on_click(
                                            cx.listener(|this, _event, window, cx| {
                                                this.send_inbox_draft(window, cx)
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            );
        let page = div()
            .flex_1()
            .h_full()
            .min_w_0()
            .bg(cx.theme().background)
            .flex()
            .flex_col()
            .child(self.in_top_bar(bar));
        if short {
            // A short window (or large text) has no room for a pinned header
            // and reply box, so the whole conversation scrolls as one, and
            // the reply box with its actions scrolls into view on focus.
            let scroll = &self.library_pages.conversation_scroll;
            return page.child(
                div()
                    .id("desktop-inbox-conversation-scroll")
                    .debug_selector(|| "desktop-inbox-conversation-scroll".into())
                    .flex_1()
                    .min_h_0()
                    .track_scroll(scroll)
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .child(header)
                    .child(div().flex().child(column))
                    .child(reveal_on_focus(
                        &self.inbox_reply_input.focus_handle(cx),
                        scroll,
                        reply,
                    ))
                    .vertical_scrollbar(scroll),
            );
        }
        let scroll = &self.library_pages.conversation_scroll;
        page.child(header)
            .child(
                div()
                    .id("desktop-inbox-conversation-messages")
                    .flex_1()
                    .min_h_0()
                    .track_scroll(scroll)
                    .overflow_y_scroll()
                    // Keep the message column at its content height rather
                    // than stretching it to the viewport, which leaves
                    // nothing to scroll to.
                    .flex()
                    .items_start()
                    .child(column)
                    .vertical_scrollbar(scroll),
            )
            .child(reply)
    }

    #[cfg(any(test, debug_assertions))]
    pub(super) fn smoke_inbox_fixture(&mut self, cx: &mut Context<'_, Self>) {
        use bruhs_models::connections::{ConnectionState, ServiceConnection, ServiceProvider};
        let calendar = |id: &str, name: &str, primary: bool, account: Option<&str>, color: &str| {
            bruhs_models::Calendar {
                id: id.into(),
                source: bruhs_models::EventSource::Google,
                provider_id: Some(id.into()),
                name: name.into(),
                color: Some(color.into()),
                sync_enabled: primary,
                primary,
                last_synced_at: None,
                account: account.map(str::to_owned),
            }
        };
        self.meetings_hub.update(cx, |hub, cx| {
            let ago = |ms: i64| Some(EpochMs::now().as_millis().saturating_sub(ms));
            hub.google_accounts = vec![
                bruhs_models::GoogleCalendarSyncState {
                    last_synced_at: ago(120_000),
                    ..bruhs_models::GoogleCalendarSyncState::connected(Some(
                        "sample@gmail.com".into(),
                    ))
                },
                bruhs_models::GoogleCalendarSyncState {
                    last_synced_at: ago(3_600_000),
                    ..bruhs_models::GoogleCalendarSyncState::connected(Some(
                        "work@example.com".into(),
                    ))
                    .with_account("sample-work")
                },
            ];
            hub.calendars = vec![
                calendar("primary", "sample@gmail.com", true, None, "blueberry"),
                calendar("team", "Team", false, None, "pandan"),
                calendar(
                    "work-primary",
                    "work@example.com",
                    true,
                    Some("sample-work"),
                    "mangosteen",
                ),
            ];
            hub.google_busy = false;
            hub.google_error = None;
            cx.notify();
        });
        let mail =
            |id: &str, provider: ServiceProvider, account: &str, mailbox: &str| ServiceConnection {
                id: Some(id.into()),
                provider,
                configured: true,
                account: Some(account.into()),
                scopes: Vec::new(),
                state: ConnectionState::Connected,
                mailbox_id: Some(mailbox.into()),
            };
        self.apps_settings.update(cx, |apps, cx| {
            apps.smoke_fixture(cx);
            apps.smoke_inbox_fixture(
                vec![
                    mail(
                        "sample-gmail",
                        ServiceProvider::Gmail,
                        "sample@gmail.com",
                        "sample-mail",
                    ),
                    mail(
                        "sample-outlook",
                        ServiceProvider::Outlook,
                        "sample@outlook.com",
                        "sample-outlook-mail",
                    ),
                ],
                cx,
            );
        });
    }

    #[cfg(any(test, debug_assertions))]
    pub(super) fn smoke_inbox_paused(&mut self, cx: &mut Context<'_, Self>) {
        self.meetings_hub.update(cx, |hub, cx| {
            if let Some(state) = hub.google_accounts.get_mut(1) {
                state.paused = true;
            }
            cx.notify();
        });
    }
}

/// What an empty conversation list says and the next step it offers: saved
/// conversations that could not be loaded, nothing imported yet, a search
/// with no match, or the filter's own empty view. The desktop reads its
/// state file before the first frame, so there is no loading state.
pub(super) fn inbox_empty_state(
    query: &str,
    filter: InboxFilter,
    records_loaded: bool,
    any_records: bool,
) -> (&'static str, &'static str) {
    if !records_loaded {
        (
            bruhs_models::INBOX_LOAD_FAILED,
            bruhs_models::INBOX_LOAD_FAILED_DETAIL,
        )
    } else if !any_records {
        (
            "No conversations yet.",
            "Import a message to start. Imported conversations stay on this device.",
        )
    } else if query.trim().is_empty() {
        (
            filter.empty_message(),
            "Import a message or choose another view.",
        )
    } else {
        (
            "No matching conversations.",
            "Try another search or choose All.",
        )
    }
}

/// The button an empty list offers for its next step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InboxEmptyAction {
    /// Nothing imported yet.
    Import,
    /// A view with nothing in it, while All has conversations.
    ShowAll,
    /// A search that matched nothing.
    ClearSearch,
}

/// What [`inbox_empty_state`]'s next step offers to do; nothing when the
/// records could not be loaded, which no button here can fix.
pub(super) fn inbox_empty_action(
    query: &str,
    filter: InboxFilter,
    records_loaded: bool,
    any_records: bool,
) -> Option<InboxEmptyAction> {
    if !records_loaded {
        None
    } else if !any_records {
        Some(InboxEmptyAction::Import)
    } else if !query.trim().is_empty() {
        Some(InboxEmptyAction::ClearSearch)
    } else if filter != InboxFilter::All {
        Some(InboxEmptyAction::ShowAll)
    } else {
        None
    }
}

/// The line under a conversation's title: its people, with each email
/// address ("Ada Lovelace <ada@example.com>"); the source shows as an icon.
pub(super) fn conversation_people(conversation: &InboxConversation) -> String {
    let people = conversation
        .participants
        .iter()
        .map(|person| {
            let address = person.address.trim();
            if conversation.source == InboxSource::Email
                && !address.is_empty()
                && address != person.display_name
            {
                format!("{} <{address}>", person.display_name)
            } else {
                person.display_name.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    // The source shows as its icon beside these names, so it is not
    // spelled out here.
    people
}

/// ⌘↵ in the reply box logs the reply, as on the web. A field that inserted a
/// newline at the cursor before reporting the key would differ from the web,
/// which prevents it, so the reply is the text without any such newline.
fn reply_without_submit_newline(value: &str, cursor: usize) -> String {
    match cursor.checked_sub(1) {
        Some(at) if value.get(at..cursor) == Some("\n") => {
            format!("{}{}", &value[..at], &value[cursor..])
        }
        _ => value.to_string(),
    }
}

/// A row's date: the time today, then Yesterday, the weekday within the
/// last week, the month and day this year, and the full date before that.
pub(super) fn inbox_date(timestamp_ms: i64) -> String {
    bruhs_time::Timestamp::from_millis(timestamp_ms).map_or_else(
        || "Unknown date".into(),
        |date| {
            let date = date.to_local();
            inbox_day(date.date(), Zoned::now().date())
                .unwrap_or_else(|| date.format(crate::clock_format::pattern()).to_string())
        },
    )
}

/// A message's time: the time today, else its day and time
/// ("Yesterday, 1:52 AM").
/// The note a message shows beside its time: a reply logged here says it
/// was not sent, since no provider delivered it (INBOX-07).
pub(super) fn inbox_message_note(message: &bruhs_models::InboxMessage) -> Option<&'static str> {
    message.logged_locally().then_some("Logged here, not sent")
}

pub(super) fn inbox_message_time(timestamp_ms: i64) -> String {
    bruhs_time::Timestamp::from_millis(timestamp_ms).map_or_else(
        || "Unknown date".into(),
        |date| {
            let date = date.to_local();
            let time = date.format(crate::clock_format::pattern()).to_string();
            match inbox_day(date.date(), Zoned::now().date()) {
                Some(day) => format!("{day}, {time}"),
                None => time,
            }
        },
    )
}

/// The day words for `date` seen on `today`; `None` for today itself.
fn inbox_day(date: Date, today: Date) -> Option<String> {
    let days = today.unix_days() - date.unix_days();
    Some(match days {
        0 => return None,
        1 => "Yesterday".to_string(),
        2..=6 => date.format("%a").to_string(),
        _ if date.year() == today.year() => date.format("%b %-d").to_string(),
        _ => date.format("%b %-d, %Y").to_string(),
    })
}

/// One column of the import form, as wide as the web's (`max-w-2xl`).
fn import_row() -> Div {
    div().w_full().max_w(px(680.0))
}

/// The conversation import form and the reply box.
pub(super) struct InboxInputs {
    pub(super) inbox_search_input: Entity<InputState>,
    pub(super) inbox_sender_input: Entity<InputState>,
    pub(super) inbox_address_input: Entity<InputState>,
    pub(super) inbox_subject_input: Entity<InputState>,
    pub(super) inbox_body_input: Entity<TextareaState>,
    pub(super) inbox_reply_input: Entity<TextareaState>,
}

impl Workspace {
    /// The conversation import form and the reply box; edits redraw.
    pub(super) fn new_inbox_inputs(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        subscriptions: &mut Vec<Subscription>,
    ) -> InboxInputs {
        let inbox_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search people, subjects, and messages…")
        });
        subscriptions.push(cx.subscribe_in(
            &inbox_search_input,
            window,
            |this: &mut Self, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.inbox_page = 0;
                    cx.notify();
                }
            },
        ));
        let inbox_sender_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Name or handle"));
        subscriptions.push(redraw_on_edit(&inbox_sender_input, window, cx));
        let inbox_address_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("name@example.com"));
        subscriptions.push(redraw_on_edit(&inbox_address_input, window, cx));
        let inbox_subject_input = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(redraw_on_edit(&inbox_subject_input, window, cx));
        let inbox_body_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Paste the message…")
                .rows(6)
        });
        subscriptions.push(redraw_on_edit(&inbox_body_input, window, cx));
        let inbox_reply_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Write a reply…")
                .rows(4)
        });
        subscriptions.push(redraw_on_edit(&inbox_reply_input, window, cx));
        subscriptions.push(cx.subscribe_in(
            &inbox_reply_input,
            window,
            |this: &mut Self, input, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter {
                    secondary: true,
                    shift: false,
                } = event
                {
                    let (value, cursor) = {
                        let input = input.read(cx);
                        (input.value().to_string(), input.cursor())
                    };
                    let body = reply_without_submit_newline(&value, cursor);
                    input.update(cx, |input, cx| input.set_value(body, window, cx));
                    this.send_inbox_draft(window, cx);
                } else if matches!(event, InputEvent::Blur) {
                    this.keep_inbox_reply(cx);
                }
            },
        ));
        InboxInputs {
            inbox_search_input,
            inbox_sender_input,
            inbox_address_input,
            inbox_subject_input,
            inbox_body_input,
            inbox_reply_input,
        }
    }
}

/// The conversation list's corner radius.
const INBOX_LIST_RADIUS_PX: f32 = 8.0;
/// An end row's corners: the list's radius inside its 1px border.
const INBOX_ROW_RADIUS_PX: f32 = INBOX_LIST_RADIUS_PX - 1.0;
/// A conversation's source icon, in a row's meta line and the header.
const INBOX_SOURCE_ICON_PX: f32 = 14.0;

/// Where a row sits in the conversation list.
#[derive(Clone, Copy)]
struct RowEdge {
    first: bool,
    last: bool,
}

#[cfg(test)]
mod parity_tests;

#[cfg(test)]
mod tests {
    use super::{
        conversation_people, element_key, inbox_date, inbox_day, inbox_row_label, AppView, Date,
        InboxCard, InboxConversation, InboxMessage, InboxSource,
    };
    use gpui::{Modifiers, TestAppContext};

    #[gpui::test]
    fn inbox_search_and_filters_reach_archived_full_text_and_refresh_after_edits(
        cx: &mut TestAppContext,
    ) {
        let (workspace, cx) = super::super::performance_tests::fixture(cx);
        workspace.update(cx, |workspace, cx| {
            workspace.active_view = AppView::Inbox;
            workspace.inbox_conversations.clear();
            for (id, archived) in [("open", false), ("archived", true)] {
                let mut conversation = InboxConversation::new(InboxSource::Email, id, vec![], 10);
                conversation.id = id.into();
                conversation.receive(InboxMessage::incoming(
                    "Ada",
                    format!("{} Deep CAFÉ 世界", "x".repeat(300)),
                    20,
                ));
                conversation.set_archived(archived);
                workspace.inbox_conversations.push(conversation);
            }
            workspace.persist_and_notify(cx);
        });
        cx.run_until_parked();
        let archived_row =
            Box::leak(format!("desktop-inbox-card-{}", element_key("archived")).into_boxed_str());
        let open_row =
            Box::leak(format!("desktop-inbox-card-{}", element_key("open")).into_boxed_str());
        assert!(cx.debug_bounds(open_row).is_some());
        assert!(cx.debug_bounds(archived_row).is_none());
        let archived = cx.debug_bounds("desktop-inbox-view-Archived").unwrap();
        cx.simulate_click(archived.center(), Modifiers::default());
        cx.run_until_parked();
        assert!(
            cx.debug_bounds(archived_row).is_some(),
            "archived conversations must remain reachable"
        );
        assert!(cx.debug_bounds(open_row).is_none());
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.inbox_page = usize::MAX;
            workspace
                .inbox_search_input
                .update(cx, |input, cx| input.focus(window, cx));
        });
        cx.simulate_input("deep café 世界");
        cx.run_until_parked();
        assert!(
            cx.debug_bounds(archived_row).is_some(),
            "search includes full text beyond the row preview"
        );
        workspace.read_with(cx, |workspace, _| assert_eq!(workspace.inbox_page, 0));
        workspace.update(cx, |workspace, cx| {
            workspace.inbox_conversations[1].messages[0].body =
                "Changed without changing the record count or timestamp".into();
            workspace.persist_and_notify(cx);
        });
        cx.run_until_parked();
        assert!(
            cx.debug_bounds(archived_row).is_none(),
            "saved edits must invalidate the full-text index"
        );
        assert!(cx.debug_bounds("desktop-inbox-empty").is_some());
        workspace.update_in(cx, |workspace, window, cx| {
            workspace
                .inbox_search_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        });
        cx.run_until_parked();
        let all = cx.debug_bounds("desktop-inbox-view-All").unwrap();
        cx.simulate_click(all.center(), Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds(open_row).is_some());
        assert!(cx.debug_bounds(archived_row).is_some());
    }

    /// A row reads as the web's row does, from its content: read state,
    /// sender, date, subject, Important, preview and source.
    #[test]
    fn inbox_rows_read_their_content_in_order() {
        let card = InboxCard {
            id: "launch".into(),
            source: InboxSource::Email,
            subject: "Launch review".into(),
            sender: "Ada".into(),
            preview: "Can we walk through it?".into(),
            unread: true,
            important: true,
            has_draft: true,
            message_at_ms: i64::MAX,
        };
        assert_eq!(
            inbox_row_label(&card),
            "Unread conversation: Ada Unknown date Launch review Important Draft Can we walk through it? Email"
        );
        let read = InboxCard {
            subject: " ".into(),
            unread: false,
            important: false,
            has_draft: false,
            source: InboxSource::Import,
            ..card
        };
        assert_eq!(
            inbox_row_label(&read),
            "Read conversation: Ada Unknown date (No subject) Can we walk through it? Other"
        );
    }

    #[test]
    fn inbox_days_read_as_words_near_today() {
        let today = Date::new(2026, 12, 8).unwrap();
        let day = |y, m, d| inbox_day(Date::new(y, m, d).unwrap(), today);
        assert_eq!(day(2026, 12, 8), None, "today shows the time");
        assert_eq!(day(2026, 12, 7).as_deref(), Some("Yesterday"));
        assert_eq!(day(2026, 12, 4).as_deref(), Some("Fri"));
        assert_eq!(day(2026, 12, 2).as_deref(), Some("Wed"));
        assert_eq!(day(2026, 12, 1).as_deref(), Some("Dec 1"));
        assert_eq!(day(2025, 12, 1).as_deref(), Some("Dec 1, 2025"));
        assert_eq!(day(2026, 12, 9).as_deref(), Some("Dec 9"), "a later day");
    }

    #[test]
    fn conversation_people_show_email_addresses_then_the_source() {
        let person = |name: &str, address: &str| bruhs_models::InboxParticipant {
            id: name.into(),
            display_name: name.into(),
            address: address.into(),
            person_id: None,
        };
        let mut mail = InboxConversation::new(
            InboxSource::Email,
            "Notes",
            vec![person("Ada", "ada@example.com"), person("Grace", "")],
            0,
        );
        assert_eq!(conversation_people(&mail), "Ada <ada@example.com>, Grace");
        mail.source = InboxSource::Slack;
        assert_eq!(conversation_people(&mail), "Ada, Grace");
        mail.participants.clear();
        assert_eq!(conversation_people(&mail), "");
    }

    #[test]
    fn inbox_rejects_dates_outside_the_calendar_range() {
        assert_eq!(inbox_date(i64::MAX), "Unknown date");
        assert_eq!(inbox_date(i64::MIN), "Unknown date");
    }
}
