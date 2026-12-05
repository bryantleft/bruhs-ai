//! Settings, Plugins (D21), laid out like Claude's: a filter, then accounts
//! that need attention, accounts that work (and the mailboxes a bruh may
//! send from) and the plugins that aren't active, each by name. A row is a
//! logo, a name (over the account, once connected) and its controls: the fix
//! for a failing account, Connect, or an actions menu. A shared account or mailbox
//! has a line under it that opens one switch per bruh, and Disconnect asks
//! first. The web's `components/apps_settings.rs` still lists every app with
//! its instructions in one column.
//!
//! The server owns every token: the page lists and changes accounts
//! through `/api/apps`, and a switch sends `SetAppGrant` at once. Tokens
//! are write-only. Their fields are masked, never filled, and emptied on
//! submit, on cancel and when the form goes away, Settings closing
//! included. Every rule and line of copy is `bruhs_models::apps`' and
//! `bruhs_models::crew`'s.

mod form;
mod inbox;

pub(super) use inbox::InboxSettings;

use super::vault_settings::{button, field, is_forbidden, panel, small, CredentialsChanged};
use super::*;
use crate::app_state::spawn_tokio;
use crate::server_client::ServerError;
use crate::views::crew_face::bruh_portrait;
use crate::views::dropdown::Dropdown;
use bruhs_models::apps::{
    account_trouble, app_account_line, app_logo_rgb, apps_wait_reason, bruh_access_more,
    bruh_access_names, connected_as, connector, disconnect_confirm, open_apps_from_own_address,
    plugin_groups, plugin_matches, AccountFix, AppAccount, AppConnector, AppMailbox, AppsBruh,
    AppsListing, CalendarLink, PluginRow, ACTIVE_GROUP, ADD_ACCOUNT, APPS_LOADING, APPS_SEARCH,
    ATTENTION_GROUP, BRUH_ACCESS_SHOWN, CALENDARS_HEADING, CALENDAR_HINT, CALENDAR_PLUGIN,
    CALENDAR_REFRESH, CONNECT, CONNECTORS, DISCONNECT, GRANTS_LABEL, IMPORTED_EVENTS,
    INACTIVE_GROUP, MAIL_GROUP, MAIL_HINT, MAIL_PROVIDERS, NO_APPS_MATCH, NO_BRUHS_FOR_APPS,
    NO_BRUH_ACCESS, NO_CALENDARS_YET, OPEN_VAULT, REMOVE_IMPORTED, REPLACE_TOKEN, TEST,
};
use bruhs_models::crew::{
    apps_ready, apps_reason, grant_switch_on, set_listing_grant, AppGrant, ServiceNotice,
    APPS_NEED_ASK,
};
use bruhs_models::secrets::{review_text, SavedCredentialState};
use bruhs_models::vault::{
    CredentialScope, VaultBusy, VaultNotice, KEEP, REFRESH, STATE_NEEDS_ATTENTION,
};
use bruhs_ui::{checkbox::Checkbox, press::Interactivity, switch::switch};
use form::AppFormState;
use std::collections::HashMap;

/// Google Calendar's row, for its actions menu's focus.
const CALENDAR_ROW: &str = "google-calendar";

/// A row's logo, and the column the lines under it indent past.
const LOGO_PX: f32 = 24.0;
const LOGO_GAP_PX: f32 = 12.0;
/// A row's small button, and the line that opens its bruhs.
const ROW_PX: f32 = theme::CONTROL_SM_PX;
/// Where the filter's text starts, past its magnifier.
const SEARCH_TEXT_X_PX: f32 = 32.0;
/// A group's heading.
const GROUP_TEXT_PX: f32 = 14.0;
/// A bruh's face beside its name.
const FACE_PX: f32 = 18.0;
/// An actions menu's width, for its longest item.
const MENU_PX: f32 = 144.0;

/// Settings, Apps' Open Vault: Workspace shows the Vault section.
pub(super) struct OpenVault;

/// An app's brand mark in its own color, or the text color.
fn app_logo(id: &str) -> AnyElement {
    let color = app_logo_rgb(id).map_or_else(theme::rambutan_100, |color| rgb(color).into());
    mark(assets::app_logo_path(id), color)
}

fn mark(path: impl Into<SharedString>, color: Hsla) -> AnyElement {
    svg()
        .path(path)
        .size(px(LOGO_PX))
        .flex_none()
        .text_color(color)
        .into_any_element()
}

/// A row: its mark, its name (over whose it is, once connected) and its
/// controls.
fn entry_row(
    logo: AnyElement,
    name: impl Into<SharedString>,
    detail: Option<String>,
    controls: Vec<AnyElement>,
) -> Div {
    div()
        .min_h(px(ROW_PX))
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(LOGO_GAP_PX))
        .child(logo)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(heading(name))
                .children(detail.map(|detail| small(detail, theme::rambutan_400()))),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap_2()
                .children(controls),
        )
}

/// The lines under a row, in its name's column.
fn under() -> Div {
    div()
        .pl(px(LOGO_PX + LOGO_GAP_PX))
        .min_w_0()
        .flex()
        .flex_col()
}

/// A bruh's face beside its name. `key` names the face for selectors.
fn bruh_tag(key: &str, bruh: &AppsBruh, color: Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(bruh_portrait(key, FACE_PX, &bruh.look))
        .child(small(review_text(&bruh.name), color))
}

/// A group's heading over its rows, which a rule in the name's column
/// separates.
fn group(id: &'static str, label: &'static str, rows: Vec<AnyElement>) -> AnyElement {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(Role::Group)
        .aria_label(label)
        .mt_5()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .pb_1()
                .text_size(px(GROUP_TEXT_PX))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::rambutan_100())
                .child(label),
        )
        .children(rows.into_iter().enumerate().map(|(index, row)| {
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .when(index > 0, |el| {
                    el.child(
                        div()
                            .ml(px(LOGO_PX + LOGO_GAP_PX))
                            .h(px(1.))
                            .bg(theme::longan_800()),
                    )
                })
                .child(div().min_w_0().py_2().child(row))
        }))
        .into_any_element()
}

/// A switch's id (`crate::views::kept_selector`).
fn grant_selector(target: &str, agent_id: &str) -> &'static str {
    crate::views::kept_selector(format!("desktop-apps-grant-{target}-{agent_id}"))
}

/// The id a grant names: an app account's entry id or a mailbox's id.
fn grant_target(grant: &AppGrant) -> &str {
    match grant {
        AppGrant::Token { entry_id } => entry_id,
        AppGrant::Mailbox { mailbox_id } => mailbox_id,
    }
}

#[derive(Clone, PartialEq)]
enum Load {
    /// Not asked yet: the first draw asks.
    Idle,
    Loading,
    Ready,
    Failed(String),
    /// An older server: no `/api/apps`.
    ServingOld,
    /// A client on another address: every Apps route is the owner's (D23).
    OwnerOnly,
}

/// Which form is open: one app's Connect, or one account's Replace token.
/// One at a time, as on the Vault page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Open {
    Connect(&'static str),
    Replace(String),
}

/// The line above the apps after a change.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Notice {
    /// It landed: what happened, in pandan.
    Done(String),
    /// It got no answer, and the listing reloads.
    MayHaveChanged,
}

/// One account row's controls that focus returns to.
pub(super) struct RowFocus {
    pub(super) menu: FocusHandle,
    pub(super) keep: FocusHandle,
}

/// A grant flip on its way: which switch, and where it goes.
struct Pending {
    key: String,
    on: bool,
}

pub(super) struct AppsSettings {
    client: ServerClient,
    listing: AppsListing,
    load: Load,
    busy: VaultBusy,
    notice: Option<Notice>,
    pub(super) form: Option<AppFormState>,
    /// The account whose Disconnect is asking.
    asking: Option<String>,
    /// What an account's last Test said: whether it passed, and its message.
    tested: HashMap<String, (bool, String)>,
    /// An account's failed Test or Disconnect.
    row_errors: HashMap<String, String>,
    /// A refused grant, by the account or mailbox it was for.
    grant_errors: HashMap<String, String>,
    pending: Option<Pending>,
    /// Each app's Connect, by connector id.
    pub(super) connect_focus: HashMap<&'static str, FocusHandle>,
    pub(super) rows_focus: HashMap<String, RowFocus>,
    /// The account or mailbox whose actions menu is open.
    row_menu: Option<String>,
    /// The account whose menu asked to add another, so the form opens under
    /// it.
    add_anchor: Option<String>,
    /// The accounts and mailboxes whose bruh switches show.
    expanded: HashSet<String>,
    /// Each line that shows those switches, by account or mailbox.
    access_focus: HashMap<String, FocusHandle>,
    /// Each grant switch, by `{target}:{agent}`.
    switch_focus: HashMap<String, FocusHandle>,
    /// Narrows the rows by name.
    pub(super) search: Entity<InputState>,
    _search_subscription: Subscription,
    /// Open Vault.
    vault_focus: FocusHandle,
    /// Focus anywhere on the page, so an answer knows it may move it.
    page_focus: FocusHandle,
    next_serial: u64,
    task: Option<Task<()>>,
    /// A quiet listing read for the other section's change (BC M4).
    reread_task: Option<Task<()>>,
    /// Google Calendar's connection, which the meetings hub owns.
    calendar: Option<(Entity<MeetingsHub>, Subscription)>,
    /// Settings, Inbox's mail accounts and its menu.
    inbox: inbox::InboxState,
    /// Every request, as `METHOD path`; tests never reach a server.
    #[cfg(test)]
    apps_requests: Vec<String>,
    /// The last grant a switch would send, held for a test.
    #[cfg(test)]
    last_grant: Option<(String, AppGrant, bool)>,
}

impl AppsSettings {
    pub(super) fn new(
        client: ServerClient,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(APPS_SEARCH));
        let subscription = cx.subscribe_in(&search, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                this.searched(window, cx);
            }
        });
        Self {
            client,
            search,
            _search_subscription: subscription,
            vault_focus: cx.focus_handle().tab_stop(true),
            listing: AppsListing::default(),
            load: Load::Idle,
            busy: VaultBusy::Idle,
            notice: None,
            form: None,
            asking: None,
            tested: HashMap::new(),
            row_errors: HashMap::new(),
            grant_errors: HashMap::new(),
            pending: None,
            connect_focus: CONNECTORS
                .iter()
                .map(|app| (app.id, cx.focus_handle().tab_stop(true)))
                .collect(),
            rows_focus: HashMap::new(),
            row_menu: None,
            add_anchor: None,
            expanded: HashSet::new(),
            access_focus: HashMap::new(),
            switch_focus: HashMap::new(),
            page_focus: cx.focus_handle(),
            next_serial: 0,
            task: None,
            reread_task: None,
            calendar: None,
            inbox: inbox::InboxState::new(cx),
            #[cfg(test)]
            apps_requests: Vec::new(),
            #[cfg(test)]
            last_grant: None,
        }
    }

    /// Show Google Calendar's row from `hub`, redrawn as it changes.
    pub(super) fn show_calendar(&mut self, hub: Entity<MeetingsHub>, cx: &mut Context<'_, Self>) {
        let redraw = cx.observe(&hub, |_, _, cx| cx.notify());
        self.calendar = Some((hub, redraw));
    }

    /// Google Calendar's group, by its connection and any error.
    fn calendar_link(&self, cx: &App) -> CalendarLink {
        let Some((hub, _)) = &self.calendar else {
            return CalendarLink::Off;
        };
        let hub = hub.read(cx);
        if hub.google_error.is_some() || hub.google_last_error().is_some() {
            CalendarLink::Trouble
        } else if hub.google_connected() {
            CalendarLink::On
        } else {
            CalendarLink::Off
        }
    }

    /// A form or a Disconnect question is open.
    pub(super) fn has_editor(&self) -> bool {
        self.form.is_some() || self.asking.is_some()
    }

    /// Close the form, emptying its tokens, and any Disconnect question.
    pub(super) fn clear_editor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.close_form(window, cx);
        self.asking = None;
        self.row_menu = None;
        cx.notify();
    }

    /// `BRUHS_DESKTOP_SMOKE_SCENE=apps-fixture`: a loaded listing with
    /// GitHub, Linear and a mailbox connected and Notion locked, for captures without a
    /// service or real tokens.
    #[cfg(debug_assertions)]
    pub(in crate::views::workspace) fn smoke_fixture(&mut self, cx: &mut Context<'_, Self>) {
        let account = |app: &str, name: &str, account: &str| AppAccount {
            id: format!("sample-{app}"),
            app: app.into(),
            name: name.into(),
            account: account.into(),
            scope: CredentialScope::Global,
            state: SavedCredentialState::Saved,
            attention: None,
        };
        self.task = None;
        let mut locked = account("notion", "Notion", "Sample workspace");
        locked.attention = Some(bruhs_models::vault::VaultAttention::KeychainNeedsYou);
        self.listing_answered(
            Ok(AppsListing {
                accounts: vec![
                    locked,
                    account("github", "Work GitHub", "sample-dev"),
                    account("linear", "Linear", "sample@example.com"),
                ],
                mailboxes: vec![
                    bruhs_models::apps::AppMailbox {
                        mailbox_id: "sample-mail".into(),
                        provider: bruhs_models::connections::ServiceProvider::Gmail,
                        account: "sample@gmail.com".into(),
                    },
                    bruhs_models::apps::AppMailbox {
                        mailbox_id: "sample-outlook-mail".into(),
                        provider: bruhs_models::connections::ServiceProvider::Outlook,
                        account: "sample@outlook.com".into(),
                    },
                ],
                bruhs: [
                    ("ash", "Ash", bruhs_models::crew::BruhColor::Bruh),
                    ("cody", "Cody", bruhs_models::crew::BruhColor::Blueberry),
                ]
                .map(|(id, name, face)| bruhs_models::apps::AppsBruh {
                    agent_id: id.into(),
                    name: name.into(),
                    apps: vec!["sample-github".into()],
                    mail: vec!["sample-mail".into()],
                    unavailable: None,
                    look: bruhs_models::crew::BruhLook {
                        face,
                        ..Default::default()
                    },
                })
                .into(),
                protocol: bruhs_models::crew::APPS_PROTOCOL,
            }),
            cx,
        );
    }

    /// Whether Settings hiding has anything here to drop: a form, a
    /// question or a search.
    pub(super) fn holds_visit(&self, cx: &App) -> bool {
        self.has_editor()
            || self.row_menu.is_some()
            || !self.expanded.is_empty()
            || self.inbox_holds_visit()
            || !self.search.read(cx).value().is_empty()
    }

    /// Settings hid. The form and question close and the search goes, so
    /// the next visit starts with every row.
    pub(super) fn left(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.clear_editor(window, cx);
        self.expanded.clear();
        self.leave_inbox();
        if !self.search.read(cx).value().is_empty() {
            self.search
                .update(cx, |search, cx| search.set_value("", window, cx));
        }
    }

    /// A search hides rows: a form or question on a hidden row closes.
    fn searched(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let query = self.search.read(cx).value();
        let hidden: Vec<&str> = CONNECTORS
            .iter()
            .filter(|app| !plugin_matches(&query, &[app.name]))
            .map(|app| app.id)
            .collect();
        let gone = |id: &str| {
            self.listing
                .accounts
                .iter()
                .any(|account| account.id == id && hidden.contains(&account.app.as_str()))
        };
        let close = match self.form.as_ref().map(|form| &form.open) {
            Some(Open::Connect(app)) => hidden.contains(app),
            Some(Open::Replace(id)) => gone(id),
            None => false,
        };
        if self.asking.as_deref().is_some_and(gone) {
            self.asking = None;
        }
        if close {
            self.close_form(window, cx);
        }
        cx.notify();
    }

    fn record(&mut self, request: String) {
        #[cfg(test)]
        self.apps_requests.push(request);
        #[cfg(not(test))]
        drop(request);
    }

    /// A press that starts a wait disables its own control, whose focus
    /// would then point at nothing and leave every key dead. Focus on the
    /// page moves to the page itself, and a text field keeps it.
    fn hold_focus_on_page(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.page_focus.contains_focused(window, cx) && !window.has_focused_input(cx) {
            self.page_focus.focus(window, cx);
        }
    }

    /// Ask the server for the listing again. Closes any form, as the web
    /// does, and waits while a change runs.
    pub(super) fn refresh(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        // Settings, Inbox's mail accounts, which may have changed elsewhere.
        self.refresh_inbox(cx);
        if self.busy != VaultBusy::Idle {
            return;
        }
        self.clear_editor(window, cx);
        self.notice = None;
        self.tested.clear();
        self.row_errors.clear();
        self.grant_errors.clear();
        self.hold_focus_on_page(window, cx);
        self.request_listing(cx);
    }

    /// Read the listing, as the page waits for it.
    fn request_listing(&mut self, cx: &mut Context<'_, Self>) {
        self.load = Load::Loading;
        self.busy = VaultBusy::Changing;
        self.record("GET /api/apps".into());
        cx.notify();
        if cfg!(test) {
            return;
        }
        let client = self.client.clone();
        let operation = spawn_tokio(cx, async move { client.apps_listing().await });
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = operation.await;
            // The page may be gone by now.
            let _ = this.update(cx, |this, cx| this.listing_answered(result, cx));
        }));
    }

    fn listing_answered(
        &mut self,
        result: Result<AppsListing, ServerError>,
        cx: &mut Context<'_, Self>,
    ) {
        let (listing, load) = match result {
            Ok(listing) => (listing, Load::Ready),
            Err(error) if error.is_not_found() => (AppsListing::default(), Load::ServingOld),
            Err(error) if is_forbidden(&error) => (AppsListing::default(), Load::OwnerOnly),
            Err(error) => (AppsListing::default(), Load::Failed(error.vault_message())),
        };
        self.listing = listing;
        self.load = load;
        self.busy = VaultBusy::Idle;
        cx.notify();
    }

    /// The listing's state line, if it has one (web `#apps-status`), and so
    /// why nothing can change yet.
    pub(super) fn status_line(&self) -> Option<String> {
        match &self.load {
            Load::Idle | Load::Ready => None,
            Load::Loading => Some(APPS_LOADING.into()),
            // Refresh sits beside it.
            Load::Failed(message) => Some(message.clone()),
            Load::ServingOld => Some(ServiceNotice::ServingOld.message().into()),
            Load::OwnerOnly => Some(open_apps_from_own_address(self.client.base_url())),
        }
    }

    fn wait(&self) -> Option<&'static str> {
        apps_wait_reason(self.busy, self.load == Load::Loading)
    }

    /// Connect waits for a running change and for a listing it can add to.
    fn blocked(&self) -> bool {
        self.wait().is_some() || self.load != Load::Ready
    }

    /// Why the grant switches are off, if they are: a service whose
    /// protocol predates app grants (ruling F19).
    pub(super) fn grants_off(&self) -> Option<&'static str> {
        let protocol = self.listing.protocol;
        (!apps_ready(protocol))
            .then(|| apps_reason(Some(protocol)).unwrap_or(ServiceNotice::ServingOld.message()))
    }

    /// A change that got no answer may have landed: the listing reloads,
    /// which closes any form, and the page says so.
    fn unanswered(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.refresh(window, cx);
        self.notice = Some(Notice::MayHaveChanged);
        cx.emit(CredentialsChanged);
    }

    /// The Vault section deleted an app token (final review BC M4): read
    /// the listing again. A loaded page keeps its open form and rows; one
    /// that isn't loaded reloads in full, and one not shown yet waits to be.
    /// Waits out a running change.
    pub(super) fn reread(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.load {
            // Not shown yet: it reads the listing when it shows.
            Load::Idle => return,
            Load::Ready => {}
            _ => {
                self.refresh(window, cx);
                return;
            }
        }
        if self.busy != VaultBusy::Idle {
            return;
        }
        self.record("GET /api/apps".into());
        if cfg!(test) {
            return;
        }
        let client = self.client.clone();
        let operation = spawn_tokio(cx, async move { client.apps_listing().await });
        self.reread_task = Some(cx.spawn(async move |this, cx| {
            let result = operation.await;
            let _ = this.update(cx, |this, cx| {
                if let (Ok(listing), VaultBusy::Idle) = (result, this.busy) {
                    this.listing = listing;
                    cx.notify();
                }
            });
        }));
    }

    fn row_focus(&mut self, id: &str, cx: &mut Context<'_, Self>) -> &RowFocus {
        self.rows_focus
            .entry(id.to_owned())
            .or_insert_with(|| RowFocus {
                menu: cx.focus_handle().tab_stop(true),
                keep: cx.focus_handle().tab_stop(true),
            })
    }

    fn switch_key(grant: &AppGrant, agent_id: &str) -> String {
        format!("{}:{agent_id}", grant_target(grant))
    }

    /// The question Disconnect asks, while it asks.
    pub(super) fn confirm_line(&self) -> Option<String> {
        let id = self.asking.as_ref()?;
        self.listing
            .accounts
            .iter()
            .find(|account| &account.id == id)
            .map(|account| disconnect_confirm(&review_text(&account.name)))
    }

    // ── Accounts ────────────────────────────────────────────────────────

    fn ask_disconnect(&mut self, id: String, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.wait().is_some() {
            return;
        }
        self.row_errors.remove(&id);
        let keep = self.row_focus(&id, cx).keep.clone();
        self.asking = Some(id);
        keep.focus(window, cx);
        cx.notify();
    }

    fn keep(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(id) = self.asking.take() else {
            return;
        };
        let menu = self.row_focus(&id, cx).menu.clone();
        menu.focus(window, cx);
        cx.notify();
    }

    fn disconnect(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.busy != VaultBusy::Idle {
            return;
        }
        let Some(id) = self.asking.clone() else {
            return;
        };
        self.busy = VaultBusy::Changing;
        self.notice = None;
        self.row_errors.remove(&id);
        self.hold_focus_on_page(window, cx);
        self.record(format!(
            "DELETE {}",
            crate::server_client::vault::vault_entry_path(&id)
        ));
        cx.notify();
        if cfg!(test) {
            return;
        }
        let client = self.client.clone();
        let target = id.clone();
        let operation = spawn_tokio(cx, async move { client.delete_vault_entry(&target).await });
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = operation.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.disconnected(id, result, window, cx);
            });
        }));
    }

    /// The server answered a Disconnect. Gone either way on a 404.
    fn disconnected(
        &mut self,
        id: String,
        result: Result<(), ServerError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.busy = VaultBusy::Idle;
        match result {
            Ok(()) => self.forget(&id, window, cx),
            Err(error) if error.is_not_found() => self.forget(&id, window, cx),
            Err(error) if error.vault_may_have_landed() => self.unanswered(window, cx),
            Err(error) => {
                self.row_errors.insert(id, error.vault_message());
            }
        }
        cx.notify();
    }

    /// An account is gone: its row, its form and its question go, and the
    /// server took it out of every bruh's grants with it. Focus that was on
    /// the page goes to the app's next account, or to its Connect; an answer
    /// that lands after Settings closed leaves focus where it is.
    fn forget(&mut self, id: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        let held = self.page_focus.contains_focused(window, cx);
        let app = self
            .listing
            .accounts
            .iter()
            .find(|account| account.id == id)
            .map(|account| account.app.clone());
        if matches!(&self.form, Some(form) if form.open == Open::Replace(id.to_owned())) {
            self.close_form(window, cx);
        }
        if self.asking.as_deref() == Some(id) {
            self.asking = None;
        }
        self.listing.accounts.retain(|account| account.id != id);
        for bruh in &mut self.listing.bruhs {
            bruh.apps.retain(|grant| grant != id);
        }
        self.tested.remove(id);
        self.row_errors.remove(id);
        self.grant_errors.remove(id);
        self.rows_focus.remove(id);
        cx.emit(CredentialsChanged);
        let next = app.and_then(|app| self.app_focus(&app, cx));
        if let (true, Some(next)) = (held, next) {
            next.focus(window, cx);
        }
    }

    /// Where focus rests on `app`: its first account's actions menu, or its
    /// Connect when it has no account.
    fn app_focus(&mut self, app: &str, cx: &mut Context<'_, Self>) -> Option<FocusHandle> {
        let first = self
            .listing
            .accounts
            .iter()
            .find(|account| account.app == app)
            .map(|account| account.id.clone());
        match first {
            Some(id) => Some(self.row_focus(&id, cx).menu.clone()),
            None => self.connect_focus.get(app).cloned(),
        }
    }

    fn test(&mut self, id: String, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.busy != VaultBusy::Idle {
            return;
        }
        self.busy = VaultBusy::Checking;
        self.notice = None;
        self.row_errors.remove(&id);
        self.hold_focus_on_page(window, cx);
        self.record(format!(
            "POST {}",
            crate::server_client::apps::app_test_path(&id)
        ));
        cx.notify();
        if cfg!(test) {
            return;
        }
        let client = self.client.clone();
        let target = id.clone();
        let operation = spawn_tokio(cx, async move { client.test_app_account(&target).await });
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = operation.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.test_answered(id, result, window, cx);
            });
        }));
    }

    /// The server answered a Test. A refused token is a 200 with `ok:
    /// false`, so the row reads `ok`.
    fn test_answered(
        &mut self,
        id: String,
        result: Result<bruhs_models::apps::AppTestResult, ServerError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.busy = VaultBusy::Idle;
        match result {
            Ok(result) => {
                if result.ok {
                    if let Some(account) = self
                        .listing
                        .accounts
                        .iter_mut()
                        .find(|account| account.id == id)
                    {
                        account.attention = None;
                    }
                }
                // The menu was disabled while it waited, which moved focus
                // to the page: it goes back to the menu.
                if self.page_focus.is_focused(window) {
                    self.row_focus(&id, cx).menu.clone().focus(window, cx);
                }
                self.tested.insert(id, (result.ok, result.message));
            }
            Err(error) if error.is_not_found() => self.forget(&id, window, cx),
            Err(error) => {
                self.row_errors.insert(id, error.vault_message());
            }
        }
        cx.notify();
    }

    // ── Grants ──────────────────────────────────────────────────────────

    /// Flip one bruh's switch for `grant`: `SetAppGrant` goes at once, then
    /// the listing reloads; a refusal snaps the switch back and says why.
    fn flip(
        &mut self,
        agent_id: String,
        grant: AppGrant,
        on: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.busy != VaultBusy::Idle || self.grants_off().is_some() {
            return;
        }
        let key = Self::switch_key(&grant, &agent_id);
        self.busy = VaultBusy::Changing;
        self.notice = None;
        self.grant_errors.remove(grant_target(&grant));
        self.pending = Some(Pending {
            key: key.clone(),
            on,
        });
        self.hold_focus_on_page(window, cx);
        self.record(format!(
            "POST {}",
            crate::server_client::apps::COMMANDS_PATH
        ));
        cx.notify();
        #[cfg(test)]
        {
            drop(key);
            self.last_grant = Some((agent_id, grant, on));
        }
        #[cfg(not(test))]
        self.send_flip(key, agent_id, grant, on, window, cx);
    }

    /// Send a flip, then read the listing again once it went through; the
    /// answer comes back to `flipped`.
    #[cfg(not(test))]
    fn send_flip(
        &mut self,
        key: String,
        agent_id: String,
        grant: AppGrant,
        on: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let client = self.client.clone();
        let (target_bruh, target_grant) = (agent_id.clone(), grant.clone());
        let operation = spawn_tokio(cx, async move {
            let sent = client.set_app_grant(&target_bruh, &target_grant, on).await;
            let next = match &sent {
                Ok(()) => client.apps_listing().await.ok(),
                Err(_) => None,
            };
            (sent, next)
        });
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let (sent, next) = operation.await;
            // The page or its window may be gone by now.
            let _ = this.update_in(cx, |this, window, cx| {
                this.flipped(&key, &agent_id, &grant, on, sent, next, window, cx);
            });
        }));
    }

    /// The server answered a flip, and the listing was read again if it
    /// went through.
    #[expect(
        clippy::too_many_arguments,
        reason = "one flip's whole answer, as the web's closure holds it"
    )]
    fn flipped(
        &mut self,
        key: &str,
        agent_id: &str,
        grant: &AppGrant,
        on: bool,
        sent: Result<(), ServerError>,
        next: Option<AppsListing>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.busy = VaultBusy::Idle;
        self.pending = None;
        // The switch was disabled while it waited, which moved focus to
        // the page: it goes back to the switch.
        if self.page_focus.is_focused(window) {
            if let Some(handle) = self.switch_focus.get(key) {
                handle.focus(window, cx);
            }
        }
        match sent {
            // The listing shows what the server holds; if it can't be
            // read, the grant shows as sent.
            Ok(()) => match next {
                Some(next) => self.listing = next,
                None => set_listing_grant(&mut self.listing, agent_id, grant, on),
            },
            Err(error) if error.vault_may_have_landed() => self.unanswered(window, cx),
            Err(error) => {
                self.grant_errors
                    .insert(grant_target(grant).to_owned(), error.vault_message());
            }
        }
        cx.notify();
    }

    /// Every row's buttons and every switch keep their focus handles while
    /// they show, on Plugins and on Inbox alike.
    fn keep_focus(&mut self, cx: &mut Context<'_, Self>) {
        let inbox = self.inbox_ids(cx);
        let ids: Vec<String> = self
            .listing
            .accounts
            .iter()
            .map(|account| account.id.clone())
            .chain(
                self.listing
                    .mailboxes
                    .iter()
                    .map(|mailbox| mailbox.mailbox_id.clone()),
            )
            .chain(
                self.calendar
                    .as_ref()
                    .filter(|(hub, _)| hub.read(cx).google_connected())
                    .map(|_| CALENDAR_ROW.to_owned()),
            )
            .chain(inbox)
            .collect();
        self.rows_focus.retain(|id, _| ids.contains(id));
        self.row_menu.take_if(|id| !ids.contains(id));
        for id in &ids {
            self.row_focus(id, cx);
        }
        let mut targets: Vec<AppGrant> = self
            .listing
            .accounts
            .iter()
            .filter(|account| account.scope == CredentialScope::Global)
            .map(|account| AppGrant::Token {
                entry_id: account.id.clone(),
            })
            .collect();
        targets.extend(
            self.listing
                .mailboxes
                .iter()
                .map(|mailbox| AppGrant::Mailbox {
                    mailbox_id: mailbox.mailbox_id.clone(),
                }),
        );
        let keys: HashSet<String> = targets
            .iter()
            .flat_map(|grant| {
                self.listing
                    .bruhs
                    .iter()
                    .map(move |bruh| Self::switch_key(grant, &bruh.agent_id))
            })
            .collect();
        let shared: HashSet<String> = targets
            .iter()
            .map(|grant| grant_target(grant).to_owned())
            .collect();
        self.expanded.retain(|target| shared.contains(target));
        self.access_focus
            .retain(|target, _| shared.contains(target));
        for target in shared {
            self.access_focus
                .entry(target)
                .or_insert_with(|| cx.focus_handle().tab_stop(true));
        }
        self.switch_focus.retain(|key, _| keys.contains(key));
        for key in keys {
            self.switch_focus
                .entry(key)
                .or_insert_with(|| cx.focus_handle().tab_stop(true));
        }
    }

    #[cfg(test)]
    pub(super) fn apps_requests_for_test(&self) -> Vec<String> {
        self.apps_requests.clone()
    }

    /// Show `listing` as if the server had sent it.
    #[cfg(test)]
    pub(super) fn show_listing_for_test(
        &mut self,
        listing: AppsListing,
        cx: &mut Context<'_, Self>,
    ) {
        self.answer_listing_for_test(Ok(listing), cx);
    }

    /// Answer the listing request as the server would.
    #[cfg(test)]
    pub(super) fn answer_listing_for_test(
        &mut self,
        result: Result<AppsListing, ServerError>,
        cx: &mut Context<'_, Self>,
    ) {
        self.listing_answered(result, cx);
    }
}

// ── Drawing ─────────────────────────────────────────────────────────────

/// Web `NOTE`: `mt-1 text-label-sm text-rambutan-400`.
fn note(text: impl Into<SharedString>) -> Div {
    small(text, theme::rambutan_400()).mt_1()
}

/// Web `text-label text-rambutan-100`, for an app's, account's or
/// mailbox's name.
fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .text_size(px(theme::APP_UI_TEXT_SIZE_PX))
        .text_color(theme::rambutan_100())
        .child(text.into())
}

/// A row's small button.
fn row_button(
    id: impl Into<ElementId>,
    selector: String,
    label: &'static str,
    variant: WebButtonVariant,
    disabled: bool,
) -> Stateful<Div> {
    button(id, selector, label, variant, disabled).min_h(px(ROW_PX))
}

/// A status or alert line with its own id, for `role`.
fn line(id: String, text: impl Into<SharedString>, color: Hsla, role: Role) -> Stateful<Div> {
    let selector = id.clone();
    small(text, color)
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .role(role)
}

impl AppsSettings {
    /// Under a shared account or mailbox: a line naming the bruhs that have
    /// it, which opens one switch per bruh on a wrapping line, each beside
    /// the bruh's name with why it can't use apps yet.
    fn render_access(&self, grant: &AppGrant, cx: &Context<'_, Self>) -> AnyElement {
        let target = grant_target(grant).to_owned();
        if self.listing.bruhs.is_empty() {
            return under()
                .when(self.load == Load::Ready, |el| {
                    el.child(note(NO_BRUHS_FOR_APPS))
                })
                .into_any_element();
        }
        let open = self.expanded.contains(&target);
        let reason = self.wait().or_else(|| self.grants_off());
        let switched = |bruh: &AppsBruh| {
            let key = Self::switch_key(grant, &bruh.agent_id);
            match &self.pending {
                Some(pending) if pending.key == key => pending.on,
                _ => grant_switch_on(bruh, grant),
            }
        };
        let granted: Vec<&AppsBruh> = self
            .listing
            .bruhs
            .iter()
            .filter(|bruh| switched(bruh))
            .collect();
        let names: Vec<String> = granted.iter().map(|bruh| review_text(&bruh.name)).collect();
        let faces = granted.iter().take(BRUH_ACCESS_SHOWN).map(|bruh| {
            bruh_tag(
                &format!("apps-access-{target}-{}", bruh.agent_id),
                bruh,
                theme::rambutan_400(),
            )
        });
        let selector = format!("desktop-apps-access-{target}");
        let mut line_button = web_button(
            SharedString::from(selector.clone()),
            WebButtonVariant::Ghost,
            WebButtonSize::Small,
            ButtonState::Enabled,
        )
        .debug_selector(move || selector)
        .min_h(px(ROW_PX))
        .px_0()
        .gap(px(LOGO_GAP_PX))
        .justify_start()
        .aria_label(format!("{GRANTS_LABEL}: {}", bruh_access_names(&names)))
        .aria_expanded(open)
        .child(
            div()
                .w(px(LOGO_PX))
                .flex_none()
                .flex()
                .justify_center()
                .child(
                    svg()
                        .path(if open {
                            bruhs_ui::icons::CHEVRON_DOWN
                        } else {
                            bruhs_ui::icons::CHEVRON_RIGHT
                        })
                        .size(px(14.))
                        .text_color(theme::rambutan_400()),
                ),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .when(granted.is_empty(), |el| {
                    el.child(small(NO_BRUH_ACCESS, theme::rambutan_400()))
                })
                .children(faces)
                .children(
                    bruh_access_more(granted.len()).map(|more| small(more, theme::rambutan_400())),
                ),
        );
        if let Some(handle) = self.access_focus.get(&target) {
            line_button = line_button.track_focus(handle);
        }
        let toggled = target.clone();
        let line_button = on_press_view(line_button, cx, move |this, _, cx| {
            if !this.expanded.remove(&toggled) {
                this.expanded.insert(toggled.clone());
            }
            cx.notify();
        });
        let switches = open.then(|| {
            let switches = self.listing.bruhs.iter().map(|bruh| {
                let key = Self::switch_key(grant, &bruh.agent_id);
                let checked = switched(bruh);
                let name = review_text(&bruh.name);
                let mut toggle = switch(
                    grant_selector(&target, &bruh.agent_id),
                    name,
                    checked,
                    Interactivity::disabled_if(reason.is_some()),
                );
                if let Some(handle) = self.switch_focus.get(&key) {
                    toggle = toggle.track_focus(handle);
                }
                let (agent_id, grant) = (bruh.agent_id.clone(), grant.clone());
                let toggle = on_press_view(toggle, cx, move |this, window, cx| {
                    this.flip(agent_id.clone(), grant.clone(), !checked, window, cx);
                });
                div()
                    .min_h(px(ROW_PX))
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(toggle)
                    .child(bruh_tag(
                        &format!("apps-switch-{target}-{}", bruh.agent_id),
                        bruh,
                        theme::rambutan_200(),
                    ))
                    .when(bruh.unavailable.is_some(), |el| {
                        let selector = format!("desktop-apps-need-ask-{key}");
                        el.child(
                            small(APPS_NEED_ASK, theme::durian_300())
                                .debug_selector(move || selector),
                        )
                    })
            });
            under()
                .id(SharedString::from(format!("desktop-apps-grants-{target}")))
                .role(Role::Group)
                .aria_label(GRANTS_LABEL)
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .gap_x_5()
                        .children(switches),
                )
        });
        div()
            .mt_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().flex().child(line_button))
            .children(switches)
            .when_some(self.grant_errors.get(&target).cloned(), |el, message| {
                el.child(under().child(line(
                    format!("desktop-apps-grant-error-{target}"),
                    message,
                    theme::lychee_300(),
                    Role::Alert,
                )))
            })
            .into_any_element()
    }

    /// Mail with no mailbox yet: its Connect opens the Vault, where mail
    /// accounts connect.
    fn render_mail(&self, cx: &Context<'_, Self>) -> AnyElement {
        let open = on_press_view(
            row_button(
                "desktop-apps-open-vault",
                "desktop-apps-open-vault".into(),
                CONNECT,
                WebButtonVariant::Outline,
                false,
            )
            .aria_label(format!("{CONNECT}: {MAIL_GROUP}"))
            .track_focus(&self.vault_focus),
            cx,
            |_, _, cx| cx.emit(OpenVault),
        );
        div()
            .id("desktop-apps-mail")
            .debug_selector(|| "desktop-apps-mail".into())
            .role(Role::Group)
            .aria_label(MAIL_GROUP)
            .tooltip(|window, cx| bruhs_ui::tooltip::Tooltip::new(MAIL_HINT).build(window, cx))
            .min_w_0()
            .child(entry_row(
                mark(bruhs_ui::icons::INBOX, theme::rambutan_300()),
                MAIL_GROUP,
                Some(MAIL_PROVIDERS.into()),
                vec![open.into_any_element()],
            ))
            .into_any_element()
    }

    /// Google Calendar: Connect, or once connected whose it is (the first
    /// account), a menu that refreshes or disconnects it, and which
    /// calendars sync. Disconnecting an account removes the events it
    /// imported; events left from before stay until Remove all.
    fn render_calendar(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let (hub_entity, _) = self.calendar.as_ref()?;
        let hub = hub_entity.read(cx);
        let busy = hub.google_busy;
        let first = hub
            .google_accounts
            .iter()
            .find(|state| state.is_connected())
            .cloned()
            .unwrap_or_default();
        let connected = first.is_connected();
        let control = if connected {
            let hub = hub_entity.clone();
            let account = first.account_id().to_owned();
            self.actions_menu(
                CALENDAR_ROW,
                format!("Actions for {CALENDAR_PLUGIN}"),
                &[("refresh", CALENDAR_REFRESH), ("disconnect", DISCONNECT)],
                busy,
                move |_, action, _, cx| match action {
                    "refresh" => hub.update(cx, |hub, cx| hub.refresh_google_sync(cx)),
                    "disconnect" => {
                        let account = account.clone();
                        hub.update(cx, |hub, cx| hub.disconnect_google(account, cx));
                    }
                    _ => {}
                },
                cx,
            )
        } else {
            let hub = hub_entity.clone();
            on_press_view(
                row_button(
                    "desktop-apps-connect-google-calendar",
                    "desktop-apps-connect-google-calendar".into(),
                    if busy { "Connecting…" } else { CONNECT },
                    WebButtonVariant::Outline,
                    busy,
                )
                .aria_label(format!("{CONNECT}: {CALENDAR_PLUGIN}")),
                cx,
                move |_, _, cx| hub.update(cx, |hub, cx| hub.connect_google(None, cx)),
            )
            .into_any_element()
        };
        let error = hub
            .google_error
            .clone()
            .or_else(|| hub.google_last_error().map(str::to_owned))
            .map(|error| {
                line(
                    "desktop-apps-calendar-error".into(),
                    error,
                    theme::lychee_300(),
                    Role::Alert,
                )
            });
        let calendars = connected.then(|| {
            let mut list = div()
                .id("desktop-apps-calendars")
                .debug_selector(|| "desktop-apps-calendars".into())
                .role(Role::Group)
                .aria_label(CALENDARS_HEADING)
                .mt_1()
                .flex()
                .flex_col()
                .gap_1();
            if hub.calendars.is_empty() {
                list = list.child(note(NO_CALENDARS_YET));
            }
            for (ix, calendar) in hub.calendars.iter().enumerate() {
                let id = calendar.id.clone();
                let enabled = calendar.sync_enabled;
                let hub = hub_entity.clone();
                list = list.child(
                    div()
                        .min_h(px(ROW_PX))
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Checkbox::new(("desktop-apps-calendar-sync", ix))
                                .checked(enabled)
                                .on_click(move |_, _, cx| {
                                    let id = id.clone();
                                    hub.update(cx, |hub, cx| {
                                        hub.set_calendar_sync(id, !enabled, cx);
                                    });
                                }),
                        )
                        .child(small(calendar.name.clone(), theme::rambutan_200()))
                        .when(calendar.primary, |el| {
                            el.child(small("Primary", theme::rambutan_400()))
                        }),
                );
            }
            list
        });
        let imported = (!connected && hub.has_google_events()).then(|| {
            let hub = hub_entity.clone();
            div()
                .min_h(px(ROW_PX))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(small(IMPORTED_EVENTS, theme::rambutan_400()))
                .child(on_press_view(
                    row_button(
                        "desktop-apps-calendar-clear",
                        "desktop-apps-calendar-clear".into(),
                        REMOVE_IMPORTED,
                        WebButtonVariant::Ghost,
                        false,
                    ),
                    cx,
                    move |_, _, cx| hub.update(cx, |hub, cx| hub.clear_google_events(cx)),
                ))
        });
        let detail = super::settings_ui::calendar_detail(&first, EpochMs::now());
        Some(
            div()
                .id("desktop-apps-google-calendar")
                .debug_selector(|| "desktop-apps-google-calendar".into())
                .role(Role::Group)
                .aria_label(CALENDAR_PLUGIN)
                .tooltip(|window, cx| {
                    bruhs_ui::tooltip::Tooltip::new(CALENDAR_HINT).build(window, cx)
                })
                .min_w_0()
                .flex()
                .flex_col()
                .child(entry_row(
                    app_logo("google-calendar"),
                    CALENDAR_PLUGIN,
                    detail,
                    vec![control],
                ))
                .when(
                    error.is_some() || calendars.is_some() || imported.is_some(),
                    |el| {
                        el.child(
                            under()
                                .children(error)
                                .children(calendars)
                                .children(imported),
                        )
                    },
                )
                .into_any_element(),
        )
    }

    /// A connected mailbox: its provider, its address, a menu that opens the
    /// Vault, and which bruhs may send from it.
    fn render_mailbox(&self, mailbox: &AppMailbox, cx: &Context<'_, Self>) -> AnyElement {
        let id = mailbox.mailbox_id.clone();
        let account = review_text(&mailbox.account);
        let menu = self.actions_menu(
            &id,
            format!("Actions for {account}"),
            &[("vault", OPEN_VAULT)],
            false,
            |_, _, _, cx| cx.emit(OpenVault),
            cx,
        );
        let selector = format!("desktop-apps-mailbox-{id}");
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::Group)
            .aria_label(account.clone())
            .min_w_0()
            .flex()
            .flex_col()
            .child(entry_row(
                mark(bruhs_ui::icons::INBOX, theme::rambutan_300()),
                mailbox.provider.name(),
                Some(account),
                vec![menu],
            ))
            .child(self.render_access(&AppGrant::Mailbox { mailbox_id: id }, cx))
            .into_any_element()
    }

    /// A plugin with no account: its name, Connect, and its form while that
    /// is open.
    fn render_app(&self, app: &'static AppConnector, cx: &Context<'_, Self>) -> AnyElement {
        let connecting = matches!(&self.form, Some(form) if form.open == Open::Connect(app.id));
        let mut connect = row_button(
            SharedString::from(format!("desktop-apps-connect-{}", app.id)),
            format!("desktop-apps-connect-{}", app.id),
            CONNECT,
            WebButtonVariant::Outline,
            self.blocked(),
        )
        .aria_label(format!("{CONNECT}: {}", app.name))
        .aria_expanded(connecting);
        if let Some(handle) = self.connect_focus.get(app.id) {
            connect = connect.track_focus(handle);
        }
        let connect = on_press_view(connect, cx, move |this, window, cx| {
            this.open_connect(app.id, window, cx);
        });
        let selector = format!("desktop-apps-app-{}", app.id);
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::Group)
            .aria_label(app.name)
            .min_w_0()
            .flex()
            .flex_col()
            .child(entry_row(
                app_logo(app.id),
                app.name,
                None,
                vec![connect.into_any_element()],
            ))
            .when(connecting, |el| {
                el.child(
                    under().children(self.form.as_ref().map(|form| self.render_form(form, cx))),
                )
            })
            .into_any_element()
    }

    /// A row's `⋯` menu; `pick` takes the chosen action and the row's id.
    fn actions_menu(
        &self,
        id: &str,
        label: String,
        actions: &[(&'static str, &'static str)],
        disabled: bool,
        pick: impl Fn(&mut Self, &str, &mut Window, &mut Context<'_, Self>) + 'static,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let trigger = SharedString::from(format!("desktop-apps-actions-{id}"));
        let Some(focus) = self.rows_focus.get(id).map(|focus| focus.menu.clone()) else {
            return div().into_any_element();
        };
        if disabled {
            let selector = trigger.to_string();
            return web_button(
                trigger,
                WebButtonVariant::Ghost,
                WebButtonSize::IconSmall,
                ButtonState::Disabled,
            )
            .debug_selector(move || selector)
            .aria_label(label)
            .child(
                svg()
                    .path(bruhs_ui::icons::ELLIPSIS)
                    .size(px(16.))
                    .text_color(theme::rambutan_400()),
            )
            .into_any_element();
        }
        let options = actions
            .iter()
            .map(|(value, label)| DropdownOption {
                value: (*value).into(),
                label: (*label).into(),
                description: None,
            })
            .collect();
        let open = self.row_menu.as_deref() == Some(id);
        let toggle_id = id.to_owned();
        let entity = cx.entity().downgrade();
        let toggle = entity.clone();
        let on_toggle: ToggleHandler = Rc::new(move |_, cx| {
            let _ = toggle.update(cx, |this, cx| {
                this.row_menu = (this.row_menu.as_deref() != Some(toggle_id.as_str()))
                    .then(|| toggle_id.clone());
                cx.notify();
            });
        });
        let on_select: SelectHandler = Rc::new(move |action, window, cx| {
            let _ = entity.update(cx, |this, cx| {
                this.row_menu = None;
                pick(this, action, window, cx);
                cx.notify();
            });
        });
        Dropdown::new(
            trigger,
            &label,
            "",
            vec![DropdownGroup {
                label: None,
                mark: None,
                options,
            }],
            if open {
                Listbox::Popover
            } else {
                Listbox::Closed
            },
            on_toggle,
            on_select,
        )
        .roving_focus(focus, true)
        .action_menu(
            bruhs_ui::icons::ELLIPSIS,
            |action| {
                let (icon, color) = match action {
                    "replace" => (bruhs_ui::icons::KEY_ROUND, theme::rambutan_400()),
                    "add" => (bruhs_ui::icons::PLUG, theme::rambutan_400()),
                    "vault" => (bruhs_ui::icons::KEY_ROUND, theme::rambutan_400()),
                    "reconnect" => (bruhs_ui::icons::LOG_IN, theme::rambutan_400()),
                    "disconnect" => (bruhs_ui::icons::IconName::Trash.path(), theme::lychee_300()),
                    _ => (assets::CHECK_ICON_PATH, theme::rambutan_400()),
                };
                svg()
                    .path(icon)
                    .size(px(14.))
                    .text_color(color)
                    .into_any_element()
            },
            Some("disconnect"),
        )
        .end_aligned_popover(px(MENU_PX))
        .into_any_element()
    }

    /// An account's menu: Test, Replace token, Add account (another one of
    /// the same app) and Disconnect.
    fn account_actions(
        &self,
        app: &'static AppConnector,
        account: &AppAccount,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let id = account.id.clone();
        self.actions_menu(
            &account.id,
            format!("Actions for {}", review_text(&account.name)),
            &[
                ("test", TEST),
                ("replace", REPLACE_TOKEN),
                ("add", ADD_ACCOUNT),
                ("disconnect", DISCONNECT),
            ],
            self.wait().is_some(),
            move |this, action, window, cx| match action {
                "test" => this.test(id.clone(), window, cx),
                "replace" => this.open_replace(id.clone(), window, cx),
                "add" => {
                    this.open_connect(app.id, window, cx);
                    this.add_anchor = Some(id.clone());
                }
                "disconnect" => this.ask_disconnect(id.clone(), window, cx),
                _ => {}
            },
            cx,
        )
    }

    /// Why `account` needs attention, if it does ([`account_trouble`]).
    fn trouble(&self, account: &AppAccount) -> Option<(&'static str, AccountFix)> {
        let tested = self.tested.get(&account.id).map(|(passed, _)| *passed);
        account_trouble(account, tested)
    }

    /// The pill and the fix beside a failing account.
    fn trouble_controls(
        &self,
        account: &AppAccount,
        (word, fix_with): (&'static str, AccountFix),
        cx: &Context<'_, Self>,
    ) -> [AnyElement; 2] {
        let id = account.id.clone();
        let label = fix_with.label();
        let pill = small(word, theme::durian_300())
            .flex_none()
            .px_2()
            .rounded_full()
            .bg(theme::durian_300().opacity(0.12));
        let selector = format!("desktop-apps-fix-{id}");
        let fix = row_button(
            SharedString::from(selector.clone()),
            selector,
            label,
            WebButtonVariant::Outline,
            self.wait().is_some(),
        )
        .aria_label(format!("{label}: {}", review_text(&account.name)));
        let fix = on_press_view(fix, cx, move |this, window, cx| match fix_with {
            AccountFix::Reconnect => this.open_replace(id.clone(), window, cx),
            AccountFix::CheckAgain => this.test(id.clone(), window, cx),
        });
        [pill.into_any_element(), fix.into_any_element()]
    }

    /// One account's row: the app's mark and name, the account under it, its
    /// fix when it fails and its actions menu; then why, its Disconnect
    /// question or form, and a shared one's bruhs.
    fn render_account(
        &self,
        app: &'static AppConnector,
        account: &AppAccount,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let id = account.id.clone();
        let waiting = self.wait().is_some();
        let asking = self.asking.as_deref() == Some(id.as_str());
        let replacing = matches!(&self.form, Some(form) if form.open == Open::Replace(id.clone()));
        let adding = matches!(&self.form, Some(form) if form.open == Open::Connect(app.id))
            && match &self.add_anchor {
                Some(anchor) => anchor == &id,
                None => self
                    .listing
                    .accounts
                    .iter()
                    .find(|other| other.app == app.id)
                    .is_some_and(|first| first.id == id),
            };
        let tested = self.tested.get(&id).cloned();
        let focus = self.rows_focus.get(&id);
        let stuck = account.state == SavedCredentialState::NeedsAttention;
        // An earlier Test's line stands in for the stored attention.
        let attention = account
            .attention
            .filter(|_| tested.is_none())
            .map(|attention| attention.message());
        let mut controls = Vec::new();
        if let Some(trouble) = self.trouble(account) {
            controls.extend(self.trouble_controls(account, trouble, cx));
        }
        controls.push(self.account_actions(app, account, cx));
        let row = entry_row(
            app_logo(app.id),
            app.name,
            Some(app_account_line(app, account, &self.listing.bruhs)),
            controls,
        );
        let confirm = asking.then(|| {
            let mut keep = button(
                "desktop-apps-keep",
                "desktop-apps-keep".into(),
                KEEP,
                WebButtonVariant::Outline,
                waiting,
            );
            if let Some(focus) = focus {
                keep = keep.track_focus(&focus.keep);
            }
            let mut question = panel().id("desktop-apps-question").role(Role::Group);
            // Named by the question, as the web's group is.
            if let Some(line) = self.confirm_line() {
                question = question.aria_label(line);
            }
            question
                .on_action(cx.listener(|this, _: &CloseOverlays, window, cx| {
                    this.keep(window, cx);
                }))
                .child(
                    div()
                        .text_size(px(theme::APP_BODY_TEXT_SIZE_PX))
                        .text_color(theme::rambutan_200())
                        .children(self.confirm_line()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(on_press_view(
                            button(
                                "desktop-apps-confirm",
                                "desktop-apps-confirm".into(),
                                DISCONNECT,
                                WebButtonVariant::Destructive,
                                waiting,
                            ),
                            cx,
                            |this, window, cx| this.disconnect(window, cx),
                        ))
                        .child(on_press_view(keep, cx, |this, window, cx| {
                            this.keep(window, cx);
                        })),
                )
        });
        let selector = format!("desktop-apps-account-{id}");
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::Group)
            .aria_label(review_text(&account.name))
            .min_w_0()
            .flex()
            .flex_col()
            .child(row)
            .child(
                under()
                    .when(stuck, |el| {
                        el.child(small(STATE_NEEDS_ATTENTION, theme::durian_300()))
                    })
                    .when_some(attention, |el, attention| {
                        let selector = format!("desktop-apps-attention-{id}");
                        el.child(
                            small(attention, theme::durian_300()).debug_selector(move || selector),
                        )
                    })
                    .when_some(tested, |el, (ok, message)| {
                        el.child(line(
                            format!("desktop-apps-tested-{id}"),
                            message,
                            if ok {
                                theme::pandan_300()
                            } else {
                                theme::durian_300()
                            },
                            Role::Status,
                        ))
                    })
                    .when_some(self.row_errors.get(&id).cloned(), |el, message| {
                        el.child(line(
                            format!("desktop-apps-error-{id}"),
                            message,
                            theme::lychee_300(),
                            Role::Alert,
                        ))
                    })
                    .children(confirm)
                    .when(replacing || adding, |el| {
                        el.children(self.form.as_ref().map(|form| self.render_form(form, cx)))
                    }),
            )
            // A bruh's own account is its own; only shared ones are granted.
            .when(account.scope == CredentialScope::Global, |el| {
                el.child(self.render_access(&AppGrant::Token { entry_id: id }, cx))
            })
            .into_any_element()
    }

    /// The three groups' rows ([`plugin_groups`]), drawn.
    fn render_groups(&self, cx: &Context<'_, Self>) -> [Vec<AnyElement>; 3] {
        let query = self.search.read(cx).value();
        let tested = |id: &str| self.tested.get(id).map(|(passed, _)| *passed);
        plugin_groups(&self.listing, self.calendar_link(cx), &query, tested).map(|rows| {
            rows.into_iter()
                .filter_map(|row| self.render_row(row, cx))
                .collect()
        })
    }

    fn render_row(&self, row: PluginRow, cx: &Context<'_, Self>) -> Option<AnyElement> {
        Some(match row {
            PluginRow::Account { app, id } => {
                let account = self.listing.accounts.iter().find(|a| a.id == id)?;
                self.render_account(connector(app)?, account, cx)
            }
            PluginRow::App(app) => self.render_app(connector(app)?, cx),
            PluginRow::Mail => self.render_mail(cx),
            PluginRow::Calendar => self.render_calendar(cx)?,
            PluginRow::Mailbox(id) => {
                let mailboxes = &self.listing.mailboxes;
                self.render_mailbox(mailboxes.iter().find(|m| m.mailbox_id == id)?, cx)
            }
        })
    }
}

impl gpui::EventEmitter<CredentialsChanged> for AppsSettings {}
impl gpui::EventEmitter<OpenVault> for AppsSettings {}

impl Render for AppsSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        if self.load == Load::Idle {
            self.refresh(window, cx);
        }
        self.keep_focus(cx);
        let wait = self.wait();
        let status = self.status_line().map(|text| {
            let notice = matches!(self.load, Load::ServingOld | Load::OwnerOnly);
            let (color, role) = match &self.load {
                Load::Failed(_) => (theme::lychee_300(), Role::Alert),
                _ if notice => (theme::durian_300(), Role::Status),
                _ => (theme::rambutan_400(), Role::Status),
            };
            small(text, color)
                .mt_3()
                .id("desktop-apps-status")
                .role(role)
                .when(notice, |el| {
                    el.debug_selector(|| "desktop-apps-notice".into())
                })
        });
        let grants_off = self
            .grants_off()
            .filter(|_| self.load == Load::Ready)
            .map(|reason| {
                line(
                    "desktop-apps-grants-off".into(),
                    reason,
                    theme::durian_300(),
                    Role::Status,
                )
                .mt_3()
            });
        let notice = self.notice.clone().map(|notice| {
            let (text, color) = match notice {
                Notice::Done(text) => (text, theme::pandan_300()),
                Notice::MayHaveChanged => (
                    VaultNotice::MayHaveChanged.message().to_owned(),
                    theme::durian_300(),
                ),
            };
            line("desktop-apps-page-notice".into(), text, color, Role::Status).mt_2()
        });
        // Showing the page reads the listing, so Refresh is for a read that
        // failed or a service since updated.
        let refresh = matches!(self.load, Load::Failed(_) | Load::ServingOld).then(|| {
            div().mt_2().flex().child(on_press_view(
                button(
                    "desktop-apps-refresh",
                    "desktop-apps-refresh".into(),
                    REFRESH,
                    WebButtonVariant::Outline,
                    wait.is_some(),
                ),
                cx,
                |this, window, cx| this.refresh(window, cx),
            ))
        });
        let [attention, active, inactive] = self.render_groups(cx);
        let no_match = attention.is_empty() && active.is_empty() && inactive.is_empty();
        div()
            .id("desktop-apps")
            .track_focus(&self.page_focus)
            .min_w_0()
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_size(px(theme::APP_BODY_TEXT_SIZE_PX))
            .text_color(theme::rambutan_200())
            .flex()
            .flex_col()
            .child(
                div()
                    .debug_selector(|| "desktop-apps-search".into())
                    .relative()
                    .child(field(&self.search, APPS_SEARCH, false, None).pl(px(SEARCH_TEXT_X_PX)))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(px(10.))
                            .flex()
                            .items_center()
                            .child(
                                svg()
                                    .path(bruhs_ui::icons::SEARCH)
                                    .size(px(14.))
                                    .text_color(theme::rambutan_400()),
                            ),
                    ),
            )
            .children(status)
            .children(refresh)
            .children(grants_off)
            // A load says so in the status line above.
            .when_some(wait.filter(|_| self.load != Load::Loading), |el, reason| {
                el.child(
                    line(
                        "desktop-apps-wait".into(),
                        reason,
                        theme::rambutan_400(),
                        Role::Status,
                    )
                    .mt_2(),
                )
            })
            .children(notice)
            .when(!attention.is_empty(), |el| {
                el.child(group(
                    "desktop-apps-needs-attention",
                    ATTENTION_GROUP,
                    attention,
                ))
            })
            .when(!active.is_empty(), |el| {
                el.child(group("desktop-apps-active", ACTIVE_GROUP, active))
            })
            .when(!inactive.is_empty(), |el| {
                el.child(group("desktop-apps-inactive", INACTIVE_GROUP, inactive))
            })
            .when(no_match, |el| {
                el.child(
                    small(NO_APPS_MATCH, theme::rambutan_400())
                        .py_3()
                        .debug_selector(|| "desktop-apps-no-match".into()),
                )
            })
    }
}

#[cfg(test)]
mod tests;
