//! The Inbox app's sidebar: the views (Inbox, Unread, Snoozed, Archived,
//! All) with their counts, then one row per account. The page keeps the
//! search and the list; it shows the views as tabs only when this sidebar
//! is not docked beside it.

use super::sidebar_ui::{SIDEBAR_CONTROLS_X_PADDING_PX, SIDEBAR_SECTION_LABEL_INSET_PX};
use super::*;
use bruhs_models::{InboxAccount, InboxAccountRow, InboxCounts, InboxDirectory, InboxFilter};

const INBOX_SIDEBAR_GAP_PX: f32 = 2.0;
const INBOX_SIDEBAR_ROW_BORDER_PX: f32 = 1.0;
const INBOX_SIDEBAR_ROW_X_PADDING_PX: f32 = 8.0 - INBOX_SIDEBAR_ROW_BORDER_PX;
const INBOX_SIDEBAR_RADIUS_PX: f32 = 8.0;
const INBOX_SIDEBAR_LABEL_TEXT_PX: f32 = 12.0;
const INBOX_SIDEBAR_HAIRLINE_OPACITY: f32 = 0.80;
const ACCOUNTS_TITLE: &str = "Accounts";
const ALL_ACCOUNTS: &str = "All accounts";

fn view_icon(filter: InboxFilter) -> &'static str {
    match filter {
        InboxFilter::Inbox => bruhs_ui::icons::INBOX,
        InboxFilter::Unread => bruhs_ui::icons::MAIL,
        InboxFilter::Snoozed => bruhs_ui::icons::CLOCK,
        InboxFilter::Archived => bruhs_ui::icons::ARCHIVE,
        InboxFilter::All => bruhs_ui::icons::LAYERS,
    }
}

/// A source's icon: an envelope for mail, a speech bubble for chats.
pub(super) fn source_icon(source: InboxSource) -> &'static str {
    match source {
        InboxSource::Email => bruhs_ui::icons::MAIL,
        InboxSource::Import => bruhs_ui::icons::DOWNLOAD,
        InboxSource::Slack | InboxSource::Discord | InboxSource::IMessage | InboxSource::X => {
            bruhs_ui::icons::MESSAGE_SQUARE
        }
    }
}

fn account_icon(account: &InboxAccount) -> &'static str {
    source_icon(account.source)
}

/// A conversation's source as its icon, named for screen readers and in
/// a tooltip, where a row or header would otherwise spell it out.
pub(super) fn source_mark(id: SharedString, source: InboxSource, size: f32) -> Stateful<Div> {
    let label = source.label();
    let selector = format!("desktop-inbox-source-{id}");
    div()
        .id(id)
        .debug_selector(move || selector)
        .flex_shrink_0()
        .flex()
        .items_center()
        .role(Role::Image)
        .aria_label(label)
        .tooltip(move |window, cx| bruhs_ui::tooltip::Tooltip::new(label).build(window, cx))
        .child(
            svg()
                .path(source_icon(source))
                .size(px(size))
                .text_color(theme::rambutan_500()),
        )
}

/// The count a view shows: what is waiting in it. Archived and All have
/// no count, since nothing in them needs the user.
pub(super) fn view_count(filter: InboxFilter, counts: InboxCounts) -> Option<usize> {
    match filter {
        InboxFilter::Inbox => Some(counts.open),
        InboxFilter::Unread => Some(counts.unread),
        InboxFilter::Snoozed => Some(counts.snoozed),
        InboxFilter::Archived | InboxFilter::All => None,
    }
    .filter(|count| *count > 0)
}

/// What "All accounts" and each account count: what the chosen view
/// holds for it, by the view's own rule, so the accounts add up to the view.
fn account_counts(
    directory: &InboxDirectory,
    accounts: &[InboxAccountRow],
    filter: InboxFilter,
    now: i64,
) -> (Option<usize>, Vec<Option<usize>>) {
    (
        view_count(filter, directory.counts(None, now)),
        accounts
            .iter()
            .map(|row| view_count(filter, directory.counts(Some(&row.account), now)))
            .collect(),
    )
}

impl Workspace {
    /// The conversations' directory, refreshed after a save or when their
    /// number changes. A refresh reads every conversation again but keeps
    /// the search text of those whose text is unchanged.
    pub(super) fn with_inbox_directory<R>(&self, read: impl FnOnce(&InboxDirectory) -> R) -> R {
        let mut cache = self.inbox_directory.borrow_mut();
        let current = cache
            .as_ref()
            .is_some_and(|(count, _)| *count == self.inbox_conversations.len())
            && !self.inbox_directory_stale.get();
        if !current {
            let directory = match cache.take() {
                Some((_, previous)) => previous.refresh(&self.inbox_conversations),
                None => InboxDirectory::new(&self.inbox_conversations),
            };
            *cache = Some((self.inbox_conversations.len(), directory));
            self.inbox_directory_stale.set(false);
        }
        let (_, directory) = cache.as_ref().expect("the directory was just built");
        read(directory)
    }

    /// The chosen account, while it still has a conversation.
    pub(super) fn current_inbox_account(
        &self,
        accounts: &[InboxAccountRow],
    ) -> Option<InboxAccount> {
        self.inbox_account
            .clone()
            .filter(|account| accounts.iter().any(|row| row.account == *account))
    }

    fn choose_inbox_view(&mut self, filter: InboxFilter, cx: &mut Context<'_, Self>) {
        self.inbox_filter = filter;
        self.inbox_page = 0;
        self.show_inbox_list();
        cx.notify();
    }

    fn choose_inbox_account(&mut self, account: Option<InboxAccount>, cx: &mut Context<'_, Self>) {
        self.inbox_account = account;
        self.inbox_page = 0;
        self.show_inbox_list();
        cx.notify();
    }

    /// From the Email view, back to the conversations the sidebar filters.
    fn show_inbox_list(&mut self) {
        self.inbox_mail_visible = false;
        if !matches!(
            self.active_view,
            AppView::Inbox | AppView::ConversationDetail { .. }
        ) {
            self.active_view = AppView::Inbox;
        }
    }

    pub(super) fn render_inbox_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let now = EpochMs::now().as_millis();
        // Each account counts what the chosen view holds for it, by the
        // view's own rule, so the accounts add up to the view's count.
        let filter = self.inbox_filter;
        let (accounts, counts, all_count, account_counts) =
            self.with_inbox_directory(|directory| {
                let accounts = directory.accounts();
                let account = self.current_inbox_account(&accounts);
                let (all_count, account_counts) = account_counts(directory, &accounts, filter, now);
                (
                    accounts,
                    directory.counts(account.as_ref(), now),
                    all_count,
                    account_counts,
                )
            });
        let account = self.current_inbox_account(&accounts);
        // The Email view is a mail client of its own: no view is chosen.
        let list_shown = !self.inbox_mail_visible;
        let views = div()
            .id("desktop-inbox-views")
            .debug_selector(|| "desktop-inbox-views".to_string())
            .role(Role::List)
            .aria_label("Views")
            .flex()
            .flex_col()
            .gap(px(INBOX_SIDEBAR_GAP_PX))
            .children(InboxFilter::ALL.into_iter().map(|filter| {
                let count = view_count(filter, counts);
                self.render_inbox_sidebar_row(
                    format!("desktop-inbox-view-{}", filter.label()),
                    view_icon(filter),
                    SharedString::from(filter.label()),
                    count,
                    list_shown && self.inbox_filter == filter,
                    cx,
                    move |this, cx| this.choose_inbox_view(filter, cx),
                )
            }));
        let accounts_list = (!accounts.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(INBOX_SIDEBAR_GAP_PX))
                .child(sidebar_section_heading(ACCOUNTS_TITLE))
                .child(
                    div()
                        .id("desktop-inbox-accounts")
                        .debug_selector(|| "desktop-inbox-accounts".to_string())
                        .role(Role::List)
                        .aria_label(ACCOUNTS_TITLE)
                        .flex()
                        .flex_col()
                        .gap(px(INBOX_SIDEBAR_GAP_PX))
                        // One account needs no "all".
                        .when(accounts.len() > 1, |list| {
                            list.child(self.render_inbox_sidebar_row(
                                "desktop-inbox-account-all".to_string(),
                                bruhs_ui::icons::LAYERS,
                                SharedString::from(ALL_ACCOUNTS),
                                all_count,
                                // Every account is the default: only a narrowed
                                // list highlights its account, so the default
                                // shows one highlight, the view's.
                                false,
                                cx,
                                |this, cx| this.choose_inbox_account(None, cx),
                            ))
                        })
                        .children(accounts.iter().enumerate().map(|(index, row)| {
                            let chosen = row.account.clone();
                            let only = accounts.len() == 1;
                            self.render_inbox_sidebar_row(
                                format!("desktop-inbox-account-{index}"),
                                account_icon(&row.account),
                                SharedString::from(row.account.name().into_owned()),
                                account_counts.get(index).copied().flatten(),
                                // A lone account is never narrowed to, so it
                                // never reads as a second selection.
                                list_shown && !only && account.as_ref() == Some(&row.account),
                                cx,
                                move |this, cx| {
                                    let account = (!only).then(|| chosen.clone());
                                    this.choose_inbox_account(account, cx);
                                },
                            )
                        })),
                )
        });
        div()
            .id("desktop-inbox-sidebar")
            .debug_selector(|| "desktop-inbox-sidebar".to_string())
            .role(Role::Navigation)
            .aria_label("Inbox")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(SIDEBAR_CONTROLS_X_PADDING_PX))
            .pb_2()
            .flex()
            .flex_col()
            .gap_3()
            .child(views)
            .children(accounts_list)
            .into_any_element()
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one row's id, look, state and action"
    )]
    fn render_inbox_sidebar_row(
        &self,
        selector: String,
        icon: &'static str,
        label: SharedString,
        count: Option<usize>,
        chosen: bool,
        cx: &Context<'_, Self>,
        on_press: impl Fn(&mut Self, &mut Context<'_, Self>) + 'static,
    ) -> AnyElement {
        on_press_view(
            app_sidebar_row(selector, icon, label, count, chosen, None),
            cx,
            move |this, _window, cx| on_press(this, cx),
        )
        .into_any_element()
    }
}

/// One row of an app's sidebar list: its icon, its name and what is
/// waiting in it, filled while it is the one chosen. The caller adds the
/// press. A row with an action on hover names its `hover_group`, and the
/// count steps aside for that action.
pub(super) fn app_sidebar_row(
    selector: String,
    icon: &'static str,
    label: SharedString,
    count: Option<usize>,
    chosen: bool,
    hover_group: Option<SharedString>,
) -> Stateful<Div> {
    sidebar_row(selector, icon, label, count, chosen, hover_group, false)
}

/// The row at the end of an app's list that makes another (New project,
/// New folder): quieter than the rows it adds to until it is hovered.
pub(super) fn app_sidebar_add_row(selector: String, label: SharedString) -> Stateful<Div> {
    sidebar_row(
        selector,
        bruhs_ui::icons::PLUS,
        label,
        None,
        false,
        None,
        true,
    )
}

/// The rule that groups an add row's icon and words with its hover.
const SIDEBAR_ADD_ROW_GROUP: &str = "app-sidebar-add-row";

fn sidebar_row(
    selector: String,
    icon: &'static str,
    label: SharedString,
    count: Option<usize>,
    chosen: bool,
    hover_group: Option<SharedString>,
    muted: bool,
) -> Stateful<Div> {
    let aria = count.map_or_else(|| label.to_string(), |count| format!("{label}, {count}"));
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(aria)
        .aria_selected(chosen)
        .tab_index(0)
        .w_full()
        .min_h(px(theme::CONTROL_PX))
        .min_w_0()
        .px(px(INBOX_SIDEBAR_ROW_X_PADDING_PX))
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .rounded(px(INBOX_SIDEBAR_RADIUS_PX))
        .border(px(INBOX_SIDEBAR_ROW_BORDER_PX))
        .border_color(gpui::transparent_black())
        .focus_visible(|el| el.border_color(theme::persimmon_400()))
        .when(muted, |el| el.group(SIDEBAR_ADD_ROW_GROUP))
        .map(|el| {
            if chosen {
                el.bg(theme::selection())
            } else {
                el.hover(|el| el.bg(theme::fill_hover()))
            }
        })
        .child(
            svg()
                .path(icon)
                .flex_shrink_0()
                .size(px(theme::ICON_PX))
                .text_color(if chosen {
                    theme::rambutan_100()
                } else if muted {
                    theme::rambutan_500()
                } else {
                    theme::rambutan_400()
                })
                .when(muted, |el| {
                    el.group_hover(SIDEBAR_ADD_ROW_GROUP, |el| {
                        el.text_color(theme::rambutan_300())
                    })
                }),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_size(px(theme::APP_UI_TEXT_SIZE_PX))
                .text_color(if chosen {
                    theme::rambutan_100()
                } else if muted {
                    theme::rambutan_400()
                } else {
                    theme::rambutan_200()
                })
                .when(muted, |el| {
                    el.group_hover(SIDEBAR_ADD_ROW_GROUP, |el| {
                        el.text_color(theme::rambutan_200())
                    })
                })
                .child(label),
        )
        .when_some(count, |row, count| {
            row.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(INBOX_SIDEBAR_LABEL_TEXT_PX))
                    .font_features(theme::tabular_nums())
                    .text_color(theme::rambutan_400())
                    .when_some(hover_group, |el, group| {
                        el.group_hover(group, |el| el.opacity(0.0))
                    })
                    .child(count.to_string()),
            )
        })
}

/// A section's name with a hairline after it, as the Crew list's.
pub(super) fn sidebar_section_heading(title: &'static str) -> Stateful<Div> {
    div()
        .id(title)
        .min_h(px(theme::CONTROL_PX))
        .pl(px(SIDEBAR_SECTION_LABEL_INSET_PX))
        .flex()
        .items_center()
        .gap_2()
        .role(Role::Heading)
        .aria_label(title)
        .text_size(px(INBOX_SIDEBAR_LABEL_TEXT_PX))
        .font_family(theme::UI_SMALL_FONT_FAMILY)
        .text_color(theme::rambutan_500())
        .child(div().flex_shrink_0().child(title))
        .child(
            div()
                .flex_1()
                .h(px(1.0))
                .bg(theme::longan_800().opacity(INBOX_SIDEBAR_HAIRLINE_OPACITY)),
        )
}

#[cfg(test)]
mod account_count_tests {
    use super::account_counts;
    use bruhs_models::{InboxConversation, InboxDirectory, InboxFilter, InboxMessage, InboxSource};

    #[test]
    fn accounts_count_what_the_chosen_view_holds_and_add_up_to_it() {
        let conversation = |source, id: &str, unread: bool, archived: bool| {
            let mut item = InboxConversation::new(source, id, vec![], 1);
            item.id = id.into();
            item.receive(InboxMessage::incoming("Ada", "Hi", 1));
            item.mark_read(!unread);
            item.set_archived(archived);
            item
        };
        let directory = InboxDirectory::new(&[
            conversation(InboxSource::Email, "mail-unread", true, false),
            conversation(InboxSource::Email, "mail-read", false, false),
            conversation(InboxSource::Slack, "slack-unread", true, false),
            conversation(InboxSource::Slack, "slack-archived", false, true),
        ]);
        let accounts = directory.accounts();
        assert_eq!(accounts.len(), 2);
        let sum = |each: &[Option<usize>]| each.iter().flatten().sum::<usize>();
        // Inbox counts what is open, so the read mail counts too.
        let (all, each) = account_counts(&directory, &accounts, InboxFilter::Inbox, 0);
        assert_eq!(all, Some(3));
        assert_eq!(sum(&each), 3);
        // Unread counts only what is unread.
        let (all, each) = account_counts(&directory, &accounts, InboxFilter::Unread, 0);
        assert_eq!(all, Some(2));
        assert_eq!(each, vec![Some(1), Some(1)]);
        // Archived shows no count, and neither do its accounts.
        let (all, each) = account_counts(&directory, &accounts, InboxFilter::Archived, 0);
        assert_eq!(all, None);
        assert_eq!(each, vec![None, None]);
    }
}
