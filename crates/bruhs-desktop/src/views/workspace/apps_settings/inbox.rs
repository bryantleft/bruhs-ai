//! Settings, Inbox: every Google and Microsoft account Bruhs reads, one row
//! per address (`bruhs_models::inbox_accounts`). A row is the provider's
//! mark, the address and a menu that reconnects or disconnects it; under it,
//! a Mail switch (with the bruhs that may send from the mailbox) and, for a
//! Google account, a Calendar switch with the calendars it syncs.
//!
//! Mail accounts are the connection broker's: this page lists, adds and
//! disconnects them in process, as Vault did. Calendar accounts are the
//! meetings hub's. The page draws through [`AppsSettings`], so a mailbox's
//! bruh switches share the Plugins page's grants, focus and flips.

use super::*;
use crate::assets::inbox_logos;
use crate::views::service_connections::browser_login;
use bruhs_models::connections::{ConnectionState, ServiceConnection, ServiceProvider};
use bruhs_models::inbox_accounts::{
    add_provider_account, disconnect_account_confirm, inbox_accounts, mail_needs_attention,
    InboxAccount, InboxProvider, CALENDAR_PAUSED, DISCONNECT_ACCOUNT, INBOX_ACCOUNTS,
    INBOX_ADD_ACCOUNT, INBOX_CALENDAR, INBOX_DESCRIPTION, INBOX_LOADING, INBOX_MAIL, MAIL_KEYCHAIN,
    MAIL_NEEDS_SIGN_IN, MAIL_SIGNING_IN, NO_INBOX_ACCOUNTS, NO_INBOX_ACCOUNTS_HINT,
    PRIMARY_CALENDAR, RECONNECT_MAIL, SYNC_CALENDAR,
};

const ADD_MENU: &str = "desktop-inbox-add";

/// What the mail side is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
enum MailWork {
    Loading,
    SignIn(ServiceProvider),
    Disconnect(String),
}

/// The Inbox page's own state, kept on [`AppsSettings`].
pub(in crate::views::workspace) struct InboxState {
    /// Every saved connection (the broker's list); Inbox reads Gmail and
    /// Outlook.
    mail: Vec<ServiceConnection>,
    loaded: bool,
    work: Option<MailWork>,
    /// The last sign-in or disconnect that failed, and why.
    error: Option<String>,
    task: Option<Task<()>>,
    add_open: bool,
    add_focus: FocusHandle,
    /// The row whose Disconnect account is asking, by its key.
    asking: Option<String>,
    /// The question's Keep button, focused while it asks.
    keep_focus: FocusHandle,
    page_focus: FocusHandle,
    /// Each Mail and Calendar switch, by `mail:{row}` or `calendar:{row}`.
    switch_focus: HashMap<String, FocusHandle>,
    /// Every mail request, as `VERB provider [id]`; tests never sign in.
    #[cfg(test)]
    requests: Vec<String>,
}

impl InboxState {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            mail: Vec::new(),
            loaded: false,
            work: None,
            error: None,
            task: None,
            add_open: false,
            add_focus: cx.focus_handle().tab_stop(true),
            asking: None,
            keep_focus: cx.focus_handle().tab_stop(true),
            page_focus: cx.focus_handle(),
            switch_focus: HashMap::new(),
            #[cfg(test)]
            requests: Vec::new(),
        }
    }
}

/// A row's key: its family and address, which also names its focus.
fn row_key(account: &InboxAccount) -> String {
    format!(
        "inbox-{}-{}",
        account.provider.id(),
        account.address.to_lowercase()
    )
}

/// A Mail or Calendar line's gap between its mark and its name.
const SIDE_GAP_PX: f32 = 8.0;
/// What sits under a Mail or Calendar line starts in its name's column.
const SIDE_INDENT_PX: f32 = theme::ICON_PX + SIDE_GAP_PX;
/// A calendar checkbox's box and the gap before its label (bruhs-ui's
/// `Checkbox`), so the Mail line's chevron sits over the checkboxes and its
/// label starts where the calendar names do.
const CHECKBOX_COLUMN: AccessColumn = AccessColumn {
    width: 16.0,
    gap: 8.0,
};

/// A full-color mark from `assets/inbox/`, `size` px square.
fn color_mark(path: &'static str, size: f32) -> AnyElement {
    img(path).size(px(size)).flex_none().into_any_element()
}

/// A family's own mark: Google's G or Microsoft's four squares.
fn provider_mark(provider: InboxProvider) -> &'static str {
    match provider {
        InboxProvider::Google => inbox_logos::GOOGLE,
        InboxProvider::Microsoft => inbox_logos::MICROSOFT,
    }
}

/// The family's mail app: Gmail or Outlook.
fn mail_mark(provider: InboxProvider) -> &'static str {
    match provider {
        InboxProvider::Google => inbox_logos::GMAIL,
        InboxProvider::Microsoft => inbox_logos::OUTLOOK,
    }
}

/// The family's calendar app: Google Calendar or Microsoft's calendar.
fn calendar_mark(provider: InboxProvider) -> &'static str {
    match provider {
        InboxProvider::Google => inbox_logos::GOOGLE_CALENDAR,
        InboxProvider::Microsoft => inbox_logos::MICROSOFT_CALENDAR,
    }
}

impl AppsSettings {
    /// The hub that owns Google Calendar, once the workspace gave it.
    fn hub(&self) -> Option<&Entity<MeetingsHub>> {
        self.calendar.as_ref().map(|(hub, _)| hub)
    }

    /// One row per account, from the mail list and the hub's calendars.
    fn inbox_rows(&self, cx: &App) -> Vec<InboxAccount> {
        let calendars = self
            .hub()
            .map(|hub| hub.read(cx).google_accounts.clone())
            .unwrap_or_default();
        inbox_accounts(&self.inbox.mail, &calendars)
    }

    /// Every Inbox row's key, for its menu's focus.
    pub(in crate::views::workspace) fn inbox_ids(&self, cx: &App) -> Vec<String> {
        self.inbox_rows(cx).iter().map(row_key).collect()
    }

    /// Keep one focus handle per drawn Mail and Calendar switch.
    fn keep_inbox_focus(&mut self, rows: &[InboxAccount], cx: &mut Context<'_, Self>) {
        let keys: HashSet<String> = rows
            .iter()
            .flat_map(|row| {
                let key = row_key(row);
                let calendar = row
                    .provider
                    .has_calendar()
                    .then(|| format!("calendar:{key}"));
                std::iter::once(format!("mail:{key}")).chain(calendar)
            })
            .collect();
        let focus = &mut self.inbox.switch_focus;
        focus.retain(|key, _| keys.contains(key));
        for key in keys {
            focus
                .entry(key)
                .or_insert_with(|| cx.focus_handle().tab_stop(true));
        }
    }

    fn record_inbox(&mut self, request: String) {
        #[cfg(test)]
        self.inbox.requests.push(request);
        #[cfg(not(test))]
        drop(request);
    }

    /// Read the mail accounts again, unless a sign-in or disconnect runs.
    pub(super) fn refresh_inbox(&mut self, cx: &mut Context<'_, Self>) {
        if self.inbox.work.is_some() {
            return;
        }
        self.inbox.work = Some(MailWork::Loading);
        self.record_inbox("LIST connections".into());
        if cfg!(test) {
            return;
        }
        let manager = cx
            .global::<crate::app_state::DesktopState>()
            .app
            .secrets()
            .connections()
            .clone();
        let operation = spawn_tokio(cx, async move { manager.list().await });
        self.inbox.task = Some(cx.spawn(async move |this, cx| {
            let result = operation.await;
            let _ = this.update(cx, |this, cx| {
                this.inbox.work = None;
                this.inbox.loaded = true;
                match result {
                    Ok(rows) => this.inbox.mail = rows,
                    Err(error) => this.inbox.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    /// Sign in to mail: `reconnect`'s account again, or add one, offering
    /// `hint` to the provider's chooser.
    fn sign_in_mail(
        &mut self,
        provider: ServiceProvider,
        reconnect: Option<String>,
        hint: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(
            self.inbox.work,
            Some(MailWork::SignIn(_) | MailWork::Disconnect(_))
        ) {
            return;
        }
        self.inbox.work = Some(MailWork::SignIn(provider));
        self.inbox.error = None;
        self.record_inbox(match &reconnect {
            Some(id) => format!("RECONNECT {} {id}", provider.id()),
            None => format!("ADD {}", provider.id()),
        });
        cx.notify();
        if cfg!(test) {
            return;
        }
        self.inbox.task = Some(browser_login(
            provider,
            reconnect,
            hint,
            cx,
            |this, message, rows, cx| this.mail_answered(message, rows, cx),
        ));
    }

    fn disconnect_mail(
        &mut self,
        provider: ServiceProvider,
        id: String,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(
            self.inbox.work,
            Some(MailWork::SignIn(_) | MailWork::Disconnect(_))
        ) {
            return;
        }
        self.inbox.work = Some(MailWork::Disconnect(id.clone()));
        self.inbox.error = None;
        self.record_inbox(format!("DISCONNECT {} {id}", provider.id()));
        cx.notify();
        if cfg!(test) {
            return;
        }
        let manager = cx
            .global::<crate::app_state::DesktopState>()
            .app
            .secrets()
            .connections()
            .clone();
        let operation = spawn_tokio(cx, async move {
            manager.disconnect(provider, &id).await?;
            manager.list().await
        });
        self.inbox.task = Some(cx.spawn(async move |this, cx| {
            let result = operation.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(rows) => this.mail_answered(None, Some(rows), cx),
                Err(error) => this.mail_answered(Some(error.to_string()), None, cx),
            });
        }));
    }

    /// A sign-in or disconnect ended: `message` says why when it failed,
    /// and `rows` are the accounts read again.
    fn mail_answered(
        &mut self,
        message: Option<String>,
        rows: Option<Vec<ServiceConnection>>,
        cx: &mut Context<'_, Self>,
    ) {
        self.inbox.work = None;
        self.inbox.task = None;
        self.inbox.error = message;
        if let Some(rows) = rows {
            self.inbox.mail = rows;
            self.inbox.loaded = true;
        }
        // A new mailbox may be granted to bruhs: its row comes from the
        // listing.
        self.reread_listing_quietly(cx);
        cx.notify();
    }

    /// Read the Plugins listing again without a window, for its mailboxes.
    fn reread_listing_quietly(&mut self, cx: &mut Context<'_, Self>) {
        if self.load != Load::Ready || self.busy != VaultBusy::Idle || cfg!(test) {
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

    /// Stop waiting for the browser; the login is cancelled.
    fn cancel_mail(&mut self, cx: &mut Context<'_, Self>) {
        if matches!(self.inbox.work, Some(MailWork::SignIn(_))) {
            self.record_inbox("CANCEL sign-in".into());
            self.inbox.task = None;
            self.inbox.work = None;
            cx.notify();
        }
    }

    /// The Calendar switch: on resumes a paused account, or signs one in
    /// (the address offered); off pauses it, keeping its sign-in.
    fn set_calendar(&mut self, account: &InboxAccount, on: bool, cx: &mut Context<'_, Self>) {
        let Some(hub) = self.hub().cloned() else {
            return;
        };
        if hub.read(cx).google_busy {
            return;
        }
        let Some(state) = &account.calendar else {
            if on {
                let hint = (!account.address.is_empty()).then(|| account.address.clone());
                self.record_inbox(format!("CALENDAR connect {}", account.address));
                if !cfg!(test) {
                    hub.update(cx, |hub, cx| hub.connect_google(hint, cx));
                }
            }
            return;
        };
        let id = state.account_id().to_owned();
        let verb = if on { "resume" } else { "pause" };
        self.record_inbox(format!("CALENDAR {verb} {id}"));
        if !cfg!(test) {
            hub.update(cx, |hub, cx| hub.set_google_paused(id, !on, cx));
        }
    }

    /// Disconnect account's calendar side: its sign-in, calendars and
    /// events go.
    fn disconnect_calendar(&mut self, account: &InboxAccount, cx: &mut Context<'_, Self>) {
        let (Some(hub), Some(state)) = (self.hub().cloned(), &account.calendar) else {
            return;
        };
        if hub.read(cx).google_busy {
            return;
        }
        let id = state.account_id().to_owned();
        self.record_inbox(format!("CALENDAR disconnect {id}"));
        if !cfg!(test) {
            hub.update(cx, |hub, cx| hub.disconnect_google(id, cx));
        }
    }

    /// Sync every Google Calendar account now.
    fn sync_calendars(&mut self, cx: &mut Context<'_, Self>) {
        let Some(hub) = self.hub().cloned() else {
            return;
        };
        self.record_inbox("CALENDAR sync".into());
        if !cfg!(test) {
            hub.update(cx, |hub, cx| hub.refresh_google_sync(cx));
        }
    }

    /// Disconnect both sides of an account.
    fn disconnect_inbox_account(&mut self, account: &InboxAccount, cx: &mut Context<'_, Self>) {
        if let Some(id) = account.mail.as_ref().and_then(|mail| mail.id.clone()) {
            self.disconnect_mail(account.provider.mail(), id, cx);
        }
        self.disconnect_calendar(account, cx);
    }

    /// Disconnect account asks first, its Keep focused.
    pub(in crate::views::workspace) fn ask_inbox_disconnect(
        &mut self,
        key: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.inbox.asking = Some(key);
        self.inbox.keep_focus.clone().focus(window, cx);
        cx.notify();
    }

    /// Keep the account: the question closes and its menu takes focus.
    fn keep_inbox_account(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(key) = self.inbox.asking.take() {
            if let Some(focus) = self.rows_focus.get(&key) {
                focus.menu.clone().focus(window, cx);
            }
        }
        cx.notify();
    }

    /// The asked account goes.
    fn confirm_inbox_disconnect(&mut self, cx: &mut Context<'_, Self>) {
        let Some(key) = self.inbox.asking.take() else {
            return;
        };
        if let Some(row) = self
            .inbox_rows(cx)
            .into_iter()
            .find(|row| row_key(row) == key)
        {
            self.disconnect_inbox_account(&row, cx);
        }
        cx.notify();
    }

    /// Settings hid: the Add account menu and any question close.
    pub(super) fn leave_inbox(&mut self) {
        self.inbox.add_open = false;
        self.inbox.asking = None;
    }

    pub(super) fn inbox_holds_visit(&self) -> bool {
        self.inbox.add_open || self.inbox.asking.is_some()
    }

    /// `BRUHS_DESKTOP_SMOKE_SCENE=inbox-fixture`: mail accounts as the
    /// broker would list them (the hub's calendars come from the scene).
    #[cfg(any(test, debug_assertions))]
    pub(in crate::views::workspace) fn smoke_inbox_fixture(
        &mut self,
        mail: Vec<ServiceConnection>,
        cx: &mut Context<'_, Self>,
    ) {
        self.inbox.task = None;
        self.inbox.work = None;
        self.inbox.error = None;
        self.inbox.loaded = true;
        self.inbox.mail = mail;
        cx.notify();
    }

    #[cfg(test)]
    pub(in crate::views::workspace) fn inbox_keep_focused_for_test(
        &self,
        window: &Window,
        _: &App,
    ) -> bool {
        self.inbox.keep_focus.is_focused(window)
    }

    #[cfg(test)]
    pub(in crate::views::workspace) fn inbox_requests_for_test(&self) -> Vec<String> {
        self.inbox.requests.clone()
    }

    /// The focus handles a keyboard reaches on the page: Add account, then
    /// each row's switches and its menu.
    #[cfg(test)]
    pub(in crate::views::workspace) fn inbox_focus_for_test(
        &self,
        cx: &App,
    ) -> Vec<(String, FocusHandle)> {
        let mut handles = vec![("add".to_owned(), self.inbox.add_focus.clone())];
        handles.extend(
            self.inbox
                .switch_focus
                .iter()
                .map(|(key, handle)| (key.clone(), handle.clone())),
        );
        for id in self.inbox_ids(cx) {
            if let Some(focus) = self.rows_focus.get(&id) {
                handles.push((format!("menu:{id}"), focus.menu.clone()));
            }
        }
        handles
    }

    // ── Drawing ─────────────────────────────────────────────────────────

    /// Add account: a menu of the families, each starting its mail login.
    fn render_add_account(&self, cx: &Context<'_, Self>) -> AnyElement {
        let options = InboxProvider::ALL
            .iter()
            .map(|provider| DropdownOption {
                value: provider.id().into(),
                label: provider.name().into(),
                description: None,
            })
            .collect();
        let entity = cx.entity().downgrade();
        let toggle = entity.clone();
        let on_toggle: ToggleHandler = Rc::new(move |_, cx| {
            let _ = toggle.update(cx, |this, cx| {
                this.inbox.add_open = !this.inbox.add_open;
                cx.notify();
            });
        });
        let on_select: SelectHandler = Rc::new(move |value, _, cx| {
            let _ = entity.update(cx, |this, cx| {
                this.inbox.add_open = false;
                let provider = match value {
                    "microsoft" => InboxProvider::Microsoft,
                    _ => InboxProvider::Google,
                };
                this.sign_in_mail(provider.mail(), None, None, cx);
                cx.notify();
            });
        });
        Dropdown::new(
            ADD_MENU,
            INBOX_ADD_ACCOUNT,
            "",
            vec![DropdownGroup {
                label: None,
                mark: None,
                options,
            }],
            if self.inbox.add_open {
                Listbox::Popover
            } else {
                Listbox::Closed
            },
            on_toggle,
            on_select,
        )
        .roving_focus(self.inbox.add_focus.clone(), true)
        .compact()
        .leading_icon(bruhs_ui::icons::PLUS)
        .selection_label(INBOX_ADD_ACCOUNT.into(), None)
        .option_mark(|value| {
            let provider = match value {
                "microsoft" => InboxProvider::Microsoft,
                _ => InboxProvider::Google,
            };
            Some(color_mark(provider_mark(provider), theme::ICON_PX))
        })
        .end_aligned_popover(px(MENU_PX))
        .into_any_element()
    }

    /// An empty Inbox's way in: one button per family, with its mark, that
    /// starts its mail sign-in.
    fn render_add_provider(
        &self,
        provider: InboxProvider,
        busy: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let selector = format!("desktop-inbox-add-{}", provider.id());
        let label = add_provider_account(provider);
        let pressable = web_button(
            SharedString::from(selector.clone()),
            WebButtonVariant::Outline,
            WebButtonSize::Small,
            ButtonState::disabled_if(busy),
        )
        .debug_selector(move || selector)
        .aria_label(label.clone())
        .gap_2()
        .child(color_mark(provider_mark(provider), theme::ICON_PX))
        .child(label);
        on_press_view(pressable, cx, move |this, _, cx| {
            this.sign_in_mail(provider.mail(), None, None, cx);
        })
        .into_any_element()
    }

    /// A Mail or Calendar line: its name and detail, then its switch (or
    /// nothing, for a side Bruhs can't sync). The detail's selector names
    /// what it says, for tests.
    fn side_line(
        &self,
        logo: &'static str,
        label: &'static str,
        detail: Option<(String, Hsla, String)>,
        toggle: Option<bruhs_ui::press::Control>,
    ) -> Div {
        div()
            .min_h(px(ROW_PX))
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(SIDE_GAP_PX))
                    .child(color_mark(logo, theme::ICON_PX))
                    .child(small(label, theme::rambutan_200()).flex_none())
                    .children(detail.map(|(text, color, selector)| {
                        small(text, color)
                            .truncate()
                            .debug_selector(move || selector)
                    })),
            )
            .children(toggle)
    }

    /// The Mail line: its switch, why it waits or needs you, and once on,
    /// which bruhs may send from it.
    fn render_mail_side(&self, account: &InboxAccount, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let key = row_key(account);
        let mail = account.mail.as_ref();
        let on = mail.is_some();
        let detail = mail.and_then(|mail| match mail.state {
            ConnectionState::NeedsSignIn => Some((MAIL_NEEDS_SIGN_IN.into(), theme::durian_300())),
            ConnectionState::Unavailable => Some((MAIL_KEYCHAIN.into(), theme::durian_300())),
            _ => None,
        });
        let detail =
            detail.map(|(text, color)| (text, color, format!("desktop-inbox-mail-detail-{key}")));
        let selector = format!("desktop-inbox-mail-{key}");
        let mut toggle = switch(
            crate::views::kept_selector(selector),
            format!("{INBOX_MAIL}: {}", review_text(&account.address)),
            on,
            Interactivity::Enabled,
        );
        if let Some(handle) = self.inbox.switch_focus.get(&format!("mail:{key}")) {
            toggle = toggle.track_focus(handle);
        }
        let row = account.clone();
        let toggle = on_press_view(toggle, cx, move |this, _, cx| {
            let provider = row.provider.mail();
            match row.mail.as_ref().and_then(|mail| mail.id.clone()) {
                Some(id) => this.disconnect_mail(provider, id, cx),
                None => {
                    let hint = (!row.address.is_empty()).then(|| row.address.clone());
                    this.sign_in_mail(provider, None, hint, cx);
                }
            }
        });
        let mut lines = vec![self
            .side_line(
                mail_mark(account.provider),
                INBOX_MAIL,
                detail,
                Some(toggle),
            )
            .into_any_element()];
        if let Some(mailbox_id) = mail
            .filter(|mail| mail.state == ConnectionState::Connected)
            .and_then(|mail| mail.mailbox_id.clone())
        {
            lines.push(
                div()
                    // Less the access button's 1px border, so its chevron
                    // and label share the checkboxes' columns.
                    .pl(px(SIDE_INDENT_PX - 1.0))
                    .child(self.render_access(
                        &AppGrant::Mailbox { mailbox_id },
                        CHECKBOX_COLUMN,
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        lines
    }

    /// The Calendar line: a Google account's switch, when it synced, and
    /// once on, its calendars to sync. Microsoft calendars wait.
    fn render_calendar_side(
        &self,
        account: &InboxAccount,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        // Bruhs syncs Google calendars only; a Microsoft account shows mail.
        if !account.provider.has_calendar() {
            return Vec::new();
        }
        let key = row_key(account);
        let state = account.calendar.as_ref();
        let paused = state.is_some_and(|state| state.paused);
        let detail = state.map(|state| match &state.last_error {
            _ if state.paused => (
                CALENDAR_PAUSED.into(),
                theme::rambutan_400(),
                format!("desktop-inbox-calendar-paused-{key}"),
            ),
            Some(error) => (
                error.clone(),
                theme::lychee_300(),
                format!("desktop-inbox-calendar-failed-{key}"),
            ),
            None => (
                super::super::settings_ui::calendar_detail(state, EpochMs::now()),
                theme::rambutan_400(),
                format!("desktop-inbox-calendar-synced-{key}"),
            ),
        });
        let on = state.is_some() && !paused;
        let selector = format!("desktop-inbox-calendar-{key}");
        let mut toggle = switch(
            crate::views::kept_selector(selector),
            format!("{INBOX_CALENDAR}: {}", review_text(&account.address)),
            on,
            Interactivity::Enabled,
        );
        if let Some(handle) = self.inbox.switch_focus.get(&format!("calendar:{key}")) {
            toggle = toggle.track_focus(handle);
        }
        let row = account.clone();
        let toggle = on_press_view(toggle, cx, move |this, _, cx| {
            this.set_calendar(&row, !on, cx);
        });
        let mut lines = vec![self
            .side_line(
                calendar_mark(account.provider),
                INBOX_CALENDAR,
                detail,
                Some(toggle),
            )
            .into_any_element()];
        if let (Some(state), Some(hub), false) = (state, self.hub(), paused) {
            let account_id = state.account_id().to_owned();
            let calendars: Vec<_> = hub
                .read(cx)
                .calendars
                .iter()
                .filter(|calendar| {
                    bruhs_models::google_account(calendar.account.as_deref()) == account_id
                })
                .cloned()
                .collect();
            let list_selector = format!("desktop-inbox-calendars-{key}");
            let mut list = div()
                .id(SharedString::from(list_selector.clone()))
                .debug_selector(move || list_selector)
                .role(Role::Group)
                .aria_label(CALENDARS_HEADING)
                .pl(px(SIDE_INDENT_PX))
                .flex()
                .flex_col();
            if calendars.is_empty() {
                list = list.child(note(NO_CALENDARS_YET));
            }
            for calendar in calendars {
                let selector = format!("desktop-inbox-calendar-sync-{key}-{}", calendar.id);
                let (id, enabled, hub) = (calendar.id.clone(), calendar.sync_enabled, hub.clone());
                list = list.child(
                    div()
                        .min_h(px(ROW_PX))
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Checkbox::new(SharedString::from(selector.clone()))
                                .debug_selector(selector)
                                .label(calendar.name.clone())
                                .checked(enabled)
                                .when_some(calendar.color.as_deref(), |el, color| {
                                    el.color(
                                        super::super::calendar_ui::event_timegrid_surface_color(
                                            Some(color),
                                        ),
                                    )
                                })
                                .on_click(move |_, _, cx| {
                                    let id = id.clone();
                                    hub.update(cx, |hub, cx| {
                                        hub.set_calendar_sync(id, !enabled, cx);
                                    });
                                }),
                        )
                        .when(calendar.primary, |el| {
                            el.child(small(PRIMARY_CALENDAR, theme::rambutan_400()))
                        }),
                );
            }
            lines.push(list.into_any_element());
        }
        lines
    }

    /// One account: its mark, address and menu, then its Mail and
    /// Calendar sides.
    fn render_inbox_account(&self, account: &InboxAccount, cx: &Context<'_, Self>) -> AnyElement {
        let key = row_key(account);
        let address = review_text(&account.address);
        let mut actions: Vec<(&'static str, &'static str)> = Vec::new();
        if account.mail.as_ref().is_some_and(mail_needs_attention) {
            actions.push(("reconnect", RECONNECT_MAIL));
        }
        if account.calendar.as_ref().is_some_and(|state| !state.paused) {
            actions.push(("refresh", SYNC_CALENDAR));
        }
        actions.push(("disconnect", DISCONNECT_ACCOUNT));
        let row = account.clone();
        let asked = key.clone();
        let menu = self.actions_menu(
            &key,
            format!("Actions for {address}"),
            &actions,
            false,
            move |this, action, window, cx| match action {
                "reconnect" => {
                    if let Some(id) = row.mail.as_ref().and_then(|mail| mail.id.clone()) {
                        this.sign_in_mail(row.provider.mail(), Some(id), None, cx);
                    }
                }
                "refresh" => this.sync_calendars(cx),
                "disconnect" => this.ask_inbox_disconnect(asked.clone(), window, cx),
                _ => {}
            },
            cx,
        );
        let confirm = (self.inbox.asking.as_deref() == Some(key.as_str()))
            .then(|| self.render_disconnect_question(account, cx));
        let selector = format!("desktop-inbox-account-{key}");
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::Group)
            // The mark says whose account it is; a screen reader hears it.
            .aria_label(format!("{address}, {}", account.provider.name()))
            .min_w_0()
            .flex()
            .flex_col()
            .child(entry_row(
                color_mark(provider_mark(account.provider), LOGO_PX),
                address,
                None,
                vec![menu],
            ))
            .child(
                under()
                    .children(self.render_mail_side(account, cx))
                    .children(self.render_calendar_side(account, cx))
                    .children(confirm),
            )
            .into_any_element()
    }

    /// Disconnect account's question: what goes, then Disconnect or Keep.
    /// Escape keeps.
    fn render_disconnect_question(
        &self,
        account: &InboxAccount,
        cx: &Context<'_, Self>,
    ) -> Stateful<Div> {
        let question = disconnect_account_confirm(
            &review_text(&account.address),
            account.mail.is_some(),
            account.calendar.is_some(),
        );
        let busy = matches!(
            self.inbox.work,
            Some(MailWork::SignIn(_) | MailWork::Disconnect(_))
        );
        let keep = button(
            "desktop-inbox-keep",
            "desktop-inbox-keep".into(),
            KEEP,
            WebButtonVariant::Outline,
            false,
        )
        .track_focus(&self.inbox.keep_focus);
        panel()
            .id("desktop-inbox-question")
            .debug_selector(|| "desktop-inbox-question".into())
            .role(Role::Group)
            .aria_label(question.clone())
            .on_action(cx.listener(|this, _: &CloseOverlays, window, cx| {
                this.keep_inbox_account(window, cx);
            }))
            .child(
                div()
                    .text_size(px(theme::APP_BODY_TEXT_SIZE_PX))
                    .text_color(theme::rambutan_200())
                    .child(question),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(on_press_view(
                        button(
                            "desktop-inbox-confirm",
                            "desktop-inbox-confirm".into(),
                            DISCONNECT,
                            WebButtonVariant::Destructive,
                            busy,
                        ),
                        cx,
                        |this, _, cx| this.confirm_inbox_disconnect(cx),
                    ))
                    .child(on_press_view(keep, cx, |this, window, cx| {
                        this.keep_inbox_account(window, cx);
                    })),
            )
    }

    /// The page: Add account, what is waiting or failed, then each account.
    pub(in crate::views::workspace) fn render_inbox(
        &mut self,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        if self.load == Load::Idle {
            // The listing names each mailbox's bruhs.
            self.request_listing(cx);
        }
        if !self.inbox.loaded && self.inbox.work.is_none() {
            self.refresh_inbox(cx);
        }
        self.keep_focus(cx);
        let rows = self.inbox_rows(cx);
        self.keep_inbox_focus(&rows, cx);
        let hub = self.hub().map(|hub| hub.read(cx));
        let calendar_error = hub.and_then(|hub| hub.google_error.clone());
        let leftover = hub.is_some_and(|hub| !hub.google_connected() && hub.has_google_events());
        let signing_in = matches!(self.inbox.work, Some(MailWork::SignIn(_)));
        let loading = !self.inbox.loaded && rows.is_empty();
        let waiting = signing_in.then(|| {
            div()
                .mt_2()
                .flex()
                .items_center()
                .gap_2()
                .child(line(
                    "desktop-inbox-signing-in".into(),
                    MAIL_SIGNING_IN,
                    theme::rambutan_400(),
                    Role::Status,
                ))
                .child(on_press_view(
                    row_button(
                        "desktop-inbox-cancel",
                        "desktop-inbox-cancel".into(),
                        bruhs_models::vault::CANCEL,
                        WebButtonVariant::Ghost,
                        false,
                    ),
                    cx,
                    |this, _, cx| this.cancel_mail(cx),
                ))
        });
        let errors = [
            ("desktop-inbox-mail-error", self.inbox.error.clone()),
            ("desktop-inbox-calendar-error", calendar_error),
        ]
        .into_iter()
        .filter_map(|(id, error)| {
            error.map(|error| line(id.into(), error, theme::lychee_300(), Role::Alert).mt_2())
        });
        let accounts: Vec<AnyElement> = rows
            .iter()
            .map(|account| self.render_inbox_account(account, cx))
            .collect();
        let empty =
            (accounts.is_empty() && !loading).then(|| {
                div()
                    .mt_5()
                    .debug_selector(|| "desktop-inbox-empty".into())
                    .child(
                        bruhs_ui::empty_state::EmptyState::new()
                            .py(px(32.))
                            .heading(NO_INBOX_ACCOUNTS)
                            .description(NO_INBOX_ACCOUNTS_HINT)
                            .child(div().flex().flex_wrap().justify_center().gap_2().children(
                                InboxProvider::ALL.map(|provider| {
                                    self.render_add_provider(provider, signing_in, cx)
                                }),
                            )),
                    )
            });
        let leftover = leftover.then(|| {
            let hub = self.hub().cloned();
            div()
                .mt_5()
                .min_h(px(ROW_PX))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(small(IMPORTED_EVENTS, theme::rambutan_400()))
                .child(on_press_view(
                    row_button(
                        "desktop-inbox-calendar-clear",
                        "desktop-inbox-calendar-clear".into(),
                        REMOVE_IMPORTED,
                        WebButtonVariant::Ghost,
                        false,
                    ),
                    cx,
                    move |_, _, cx| {
                        if let Some(hub) = &hub {
                            hub.update(cx, |hub, cx| hub.clear_google_events(cx));
                        }
                    },
                ))
        });
        div()
            .id("desktop-inbox")
            .debug_selector(|| "desktop-inbox".into())
            .track_focus(&self.inbox.page_focus)
            .min_w_0()
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .text_size(px(theme::APP_BODY_TEXT_SIZE_PX))
            .text_color(theme::rambutan_200())
            .flex()
            .flex_col()
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(small(INBOX_DESCRIPTION, theme::rambutan_400()).flex_1())
                    // An empty page offers each family below instead.
                    .when(empty.is_none(), |el| {
                        el.child(div().flex_none().child(self.render_add_account(cx)))
                    }),
            )
            .children(waiting)
            .children(errors)
            .when(loading, |el| {
                el.child(
                    line(
                        "desktop-inbox-loading".into(),
                        INBOX_LOADING,
                        theme::rambutan_400(),
                        Role::Status,
                    )
                    .mt_5(),
                )
            })
            .when(!accounts.is_empty(), |el| {
                el.child(group("desktop-inbox-accounts", INBOX_ACCOUNTS, accounts))
            })
            .children(empty)
            .children(leftover)
            .into_any_element()
    }
}

/// Settings, Inbox: draws [`AppsSettings::render_inbox`], redrawn as the
/// page changes.
pub(in crate::views::workspace) struct InboxSettings {
    apps: Entity<AppsSettings>,
    _redraw: Subscription,
}

impl InboxSettings {
    pub(in crate::views::workspace) fn new(
        apps: Entity<AppsSettings>,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let redraw = cx.observe(&apps, |_, _, cx| cx.notify());
        Self {
            apps,
            _redraw: redraw,
        }
    }
}

impl Render for InboxSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.apps.update(cx, |apps, cx| apps.render_inbox(cx))
    }
}
