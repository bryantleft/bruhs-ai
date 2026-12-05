//! Settings, Plugins (D21), laid out like Claude's: a filter, then the
//! accounts that need attention, the accounts that work (and mailboxes) and
//! the plugins that aren't active, each by name. A row is the logo, the name
//! (over the account once connected) and its controls: the fix for a failing
//! account, Connect, or an actions menu. A shared account or mailbox has a
//! line under it that opens one switch per bruh. Disconnect asks first.
//!
//! Tokens are write-only. Their inputs are never filled, are cleared on
//! submit, cancel and unmount, and keep their keys from the app's
//! shortcuts. Nothing about apps reaches IndexedDB or any browser storage:
//! the page holds the listing only while it is open. The rows, their order
//! and every line of copy are `bruhs_models::apps`', so the desktop page
//! matches.
//!
//! Each component ends in `.into_any()`: without it the page's nested view
//! types make the debug wasm link (`rust-lld`) crash.

mod form;

use std::collections::{HashMap, HashSet};

use bruhs_models::apps::{
    account_trouble, app_account_line, app_logo_rgb, app_logo_svg, apps_wait_reason,
    bruh_access_more, bruh_access_names, connected_as, connector, disconnect_confirm,
    open_apps_from_own_address, plugin_groups, plugin_matches, AccountFix, AppAccount,
    AppConnector, AppsBruh, AppsListing, PluginRow, ADD_ACCOUNT, APPS_LOADING, APPS_SEARCH,
    BRUH_ACCESS_SHOWN, CONNECT, DISCONNECT, GRANTS_LABEL, MAIL_GROUP, MAIL_HINT, MAIL_PROVIDERS,
    NO_APPS_MATCH, NO_BRUHS_FOR_APPS, NO_BRUH_ACCESS, OPEN_VAULT, PLUGIN_GROUPS, REPLACE_TOKEN,
    TEST,
};
use bruhs_models::crew::{
    apps_ready, apps_reason, face_portrait, grant_switch_on, set_listing_grant, AppGrant, BruhLook,
    ServiceNotice, APPS_NEED_ASK,
};
use bruhs_models::secrets::{review_text, SavedCredentialState};
use bruhs_models::vault::{
    CredentialScope, VaultBusy as Busy, VaultNotice, KEEP, LOAD_RETRY, REFRESH,
    STATE_NEEDS_ATTENTION,
};
use leptos::{html, prelude::*};
use wasm_bindgen::JsCast;

use super::vault_settings::{focus_on_page, unique_id, CredentialSync, BUTTON, DANGER_BUTTON};
use crate::ui::{
    button_class, ActionMenu, BrailleBruh, ButtonSize, ButtonVariant, Icon, MenuAction, Switch,
};
use form::{ConnectFormView, ReplaceFormView};

/// Why a disabled control waits: the listing's state or a running change.
const STATUS_ID: &str = "apps-status";
const WAIT_ID: &str = "apps-wait";
/// Why every grant switch is off: an older service.
const GRANTS_OFF_ID: &str = "apps-grants-off";
/// The Disconnect question's Keep; one question is open at a time.
const KEEP_ID: &str = "apps-keep";
const NOTE: &str = "mt-1 text-label-sm text-rambutan-400";
/// One row of the list. `tailwind.css` rules between neighbors.
const ROW: &str = "bruhs-plugin-row relative min-w-0 py-2";
/// A row's logo, name and controls.
const LINE: &str = "flex min-h-control-sm min-w-0 items-center gap-3";
/// The lines under a row, in its name's column.
const UNDER: &str = "min-w-0 pl-9";
const NAME: &str = "break-words text-label text-rambutan-100";
const DETAIL: &str = "text-label-sm text-rambutan-400 [overflow-wrap:anywhere]";
/// A bruh's face beside its name.
const FACE_PX: f64 = 18.0;

/// A row's small button.
fn row_button() -> String {
    button_class(
        ButtonVariant::Outline,
        ButtonSize::Small,
        "shrink-0 cursor-pointer",
    )
}

#[derive(Clone, PartialEq)]
enum Load {
    Loading,
    Ready,
    Failed(String),
    /// An older server: no `/api/apps`.
    ServingOld,
    /// A page on another address: every Apps route is the owner's (D23).
    OwnerOnly,
}

impl Load {
    /// What the status line says, and so why nothing can change yet; `None`
    /// once the listing is in.
    fn message(&self) -> Option<String> {
        match self {
            Self::Loading => Some(APPS_LOADING.to_owned()),
            Self::Ready => None,
            Self::Failed(message) => Some(format!("{message} {LOAD_RETRY}")),
            Self::ServingOld => Some(ServiceNotice::ServingOld.message().to_owned()),
            Self::OwnerOnly => Some(open_apps_from_own_address(crate::api::BASE_URL)),
        }
    }
}

/// Whether focus fell to the page's body, as it does when the focused
/// control is disabled while it waits.
pub(crate) fn focus_dropped() -> bool {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return false;
    };
    match (document.active_element(), document.body()) {
        (None, _) => true,
        (Some(active), Some(body)) => AsRef::<web_sys::Element>::as_ref(&body) == &active,
        (Some(_), None) => false,
    }
}

/// Focus the element `selector` names once the view has drawn.
pub(crate) fn focus_selector_after_render(selector: String) {
    request_animation_frame(move || {
        let target = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.query_selector(&selector).ok().flatten())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
        if let Some(target) = target {
            let _ = target.focus();
        }
    });
}

/// An account's or mailbox's actions menu trigger.
fn menu_id(id: &str) -> String {
    format!("apps-menu-{id}")
}

fn menu_selector(id: &str) -> String {
    format!("[id=\"{}\"]", menu_id(id))
}

/// The id a grant names: an app account's entry id or a mailbox's id.
fn grant_target(grant: &AppGrant) -> &str {
    match grant {
        AppGrant::Token { entry_id } => entry_id,
        AppGrant::Mailbox { mailbox_id } => mailbox_id,
    }
}

/// A grant switch's name: `{target}:{agent}`.
fn switch_key(grant: &AppGrant, agent_id: &str) -> String {
    format!("{}:{agent_id}", grant_target(grant))
}

/// Which form is open: none, one app's Connect, or one account's Replace
/// token. One at a time, as on the Vault page.
#[derive(Clone, PartialEq)]
enum Open {
    None,
    Connect(&'static str),
    Replace(String),
}

/// The line above the apps after a change.
#[derive(Clone, PartialEq)]
enum Notice {
    /// It landed: what happened, in pandan.
    Done(String),
    /// It got no answer, and the listing reloads.
    MayHaveChanged,
}

/// One entry of the list: a group's heading, a row, or nothing to show.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Item {
    Heading(usize),
    Row(PluginRow),
    NoMatch,
}

/// The page's state, shared by every row and form. A row can move between
/// groups, so what it remembers lives here.
#[derive(Clone, Copy)]
struct Page {
    listing: RwSignal<AppsListing>,
    load: RwSignal<Load>,
    busy: RwSignal<Busy>,
    open: RwSignal<Open>,
    /// The account whose menu asked to add another, so the form opens under
    /// it.
    add_anchor: RwSignal<Option<String>>,
    notice: RwSignal<Option<Notice>>,
    wait: Signal<Option<&'static str>>,
    /// The filter's text.
    query: RwSignal<String>,
    /// The account whose Disconnect is asking.
    asking: RwSignal<Option<String>>,
    /// What an account's last Test said: whether it passed, and its message.
    tested: RwSignal<HashMap<String, (bool, String)>>,
    /// An account's failed Test or Disconnect.
    row_errors: RwSignal<HashMap<String, String>>,
    /// A refused grant, by the account or mailbox it was for.
    grant_errors: RwSignal<HashMap<String, String>>,
    /// The grant flip being sent, by switch, shown until the listing answers.
    pending: RwSignal<Option<(String, bool)>>,
    /// The accounts and mailboxes whose bruh switches show.
    expanded: RwSignal<HashSet<String>>,
    /// The whole page, for the late-answer focus guard.
    page_ref: NodeRef<html::Div>,
    refresh: Callback<()>,
    /// The Vault section on the same Settings page, when there is one.
    sync: Option<CredentialSync>,
}

impl Page {
    /// An account was added, replaced or removed, or may have been: the
    /// Vault section reads its listing again (final review BC M4).
    fn vault_changed(self) {
        if let Some(sync) = self.sync {
            CredentialSync::bump(sync.vault);
        }
    }

    fn ready(self) -> bool {
        self.load.with(|load| *load == Load::Ready)
    }

    /// Why a change can't start now, if it can't: a running change, or the
    /// status line's reason the listing isn't loaded.
    fn blocked(self) -> Option<String> {
        self.wait
            .get()
            .map(str::to_owned)
            .or_else(|| self.load.with(Load::message))
    }

    /// Why the grant switches are off, if they are: a service whose
    /// protocol predates app grants (ruling F19).
    fn grants_off(self) -> Option<&'static str> {
        let protocol = self.listing.with(|listing| listing.protocol);
        (!apps_ready(protocol))
            .then(|| apps_reason(Some(protocol)).unwrap_or(ServiceNotice::ServingOld.message()))
    }

    /// A change that got no answer may have landed: the listing reloads,
    /// which closes any form, and the page says so.
    fn unanswered(self) {
        self.refresh.try_run(());
        self.notice.try_set(Some(Notice::MayHaveChanged));
        self.vault_changed();
    }

    fn account(self, id: &str) -> Option<AppAccount> {
        self.listing
            .with(|listing| listing.accounts.iter().find(|row| row.id == id).cloned())
    }

    /// Where focus rests on `app`: its first account's actions menu, or its
    /// Connect when it has no account.
    fn app_selector(self, app: &str) -> String {
        self.listing
            .with_untracked(|listing| {
                listing
                    .accounts
                    .iter()
                    .find(|account| account.app == app)
                    .map(|account| menu_selector(&account.id))
            })
            .unwrap_or_else(|| format!("[data-apps-app=\"{app}\"] [data-apps-connect]"))
    }

    fn open_connect(self, app: &'static str, anchor: Option<String>) {
        self.notice.set(None);
        self.asking.set(None);
        self.add_anchor.set(anchor);
        self.open.set(Open::Connect(app));
    }

    fn open_replace(self, id: String) {
        self.notice.set(None);
        self.asking.set(None);
        self.add_anchor.set(None);
        self.open.set(Open::Replace(id));
    }

    fn close_form(self) {
        self.add_anchor.try_set(None);
        self.open.try_set(Open::None);
    }

    /// Cancel `form`, with focus back on what opened it. A form already
    /// closed by its answer has nothing left to do.
    fn cancel(self, form: &Open) {
        if self.open.try_get_untracked().as_ref() != Some(form) {
            return;
        }
        let held = focus_on_page(self.page_ref);
        let selector = match form {
            Open::None => None,
            Open::Connect(app) => Some(self.app_selector(app)),
            Open::Replace(id) => Some(menu_selector(id)),
        };
        self.close_form();
        if let (true, Some(selector)) = (held, selector) {
            focus_selector_after_render(selector);
        }
    }

    /// The server answered a connect or a replace with the account.
    fn saved(self, account: AppAccount) {
        let line = connected_as(&review_text(&account.account));
        let held = focus_on_page(self.page_ref);
        let closes = self
            .open
            .try_get_untracked()
            .is_some_and(|open| match open {
                Open::None => false,
                Open::Connect(app) => app == account.app,
                Open::Replace(id) => id == account.id,
            });
        let app = account.app.clone();
        self.tested.try_update(|tested| tested.remove(&account.id));
        self.listing.try_update(|listing| {
            match listing.accounts.iter_mut().find(|row| row.id == account.id) {
                Some(row) => *row = account,
                None => listing.accounts.push(account),
            }
        });
        self.notice.try_set(Some(Notice::Done(line)));
        self.vault_changed();
        if closes {
            self.close_form();
            if held {
                focus_selector_after_render(self.app_selector(&app));
            }
        }
    }

    /// An account is gone: its row, its form and its question go, and the
    /// server took it out of every bruh's grants with it. Focus that was on
    /// the page goes to the app's next account, or to its Connect.
    fn forget(self, id: &str) {
        let held = focus_on_page(self.page_ref);
        let app = self.listing.try_with_untracked(|listing| {
            listing
                .accounts
                .iter()
                .find(|account| account.id == id)
                .map(|account| account.app.clone())
        });
        if self.open.try_get_untracked() == Some(Open::Replace(id.to_owned())) {
            self.close_form();
        }
        self.asking.try_update(|asking| {
            asking.take_if(|asking| asking == id);
        });
        self.listing.try_update(|listing| {
            listing.accounts.retain(|account| account.id != id);
            for bruh in &mut listing.bruhs {
                bruh.apps.retain(|grant| grant != id);
            }
        });
        self.tested.try_update(|tested| tested.remove(id));
        self.row_errors.try_update(|errors| errors.remove(id));
        self.vault_changed();
        if let (true, Some(Some(app))) = (held, app) {
            focus_selector_after_render(self.app_selector(&app));
        }
    }

    fn test(self, id: String) {
        if self.busy.get_untracked() != Busy::Idle {
            return;
        }
        self.busy.set(Busy::Checking);
        self.notice.set(None);
        self.row_errors.update(|errors| {
            errors.remove(&id);
        });
        wasm_bindgen_futures::spawn_local(async move {
            let result = crate::api::test_app_account(&id).await;
            self.busy.try_set(Busy::Idle);
            match result {
                // A refused token answers 200 with `ok: false`.
                Ok(result) => {
                    if result.ok {
                        self.listing.try_update(|listing| {
                            if let Some(account) =
                                listing.accounts.iter_mut().find(|account| account.id == id)
                            {
                                account.attention = None;
                            }
                        });
                    }
                    self.tested.try_update(|tested| {
                        tested.insert(id.clone(), (result.ok, result.message));
                    });
                }
                Err(err) if err.is_status(404) => {
                    self.forget(&id);
                    return;
                }
                Err(err) => {
                    self.row_errors.try_update(|errors| {
                        errors.insert(id.clone(), crate::api::vault_message(&err));
                    });
                }
            }
            // The control was disabled while it waited, which drops focus.
            if focus_dropped() {
                focus_selector_after_render(menu_selector(&id));
            }
        });
    }

    fn ask_disconnect(self, id: String) {
        if self.wait.get_untracked().is_some() {
            return;
        }
        self.row_errors.update(|errors| {
            errors.remove(&id);
        });
        self.asking.set(Some(id));
        focus_selector_after_render(format!("#{KEEP_ID}"));
    }

    fn keep(self) {
        let Some(id) = self.asking.get_untracked() else {
            return;
        };
        self.asking.set(None);
        focus_selector_after_render(menu_selector(&id));
    }

    fn disconnect(self) {
        if self.busy.get_untracked() != Busy::Idle {
            return;
        }
        let Some(id) = self.asking.get_untracked() else {
            return;
        };
        self.busy.set(Busy::Changing);
        self.notice.set(None);
        self.row_errors.update(|errors| {
            errors.remove(&id);
        });
        wasm_bindgen_futures::spawn_local(async move {
            let result = crate::api::delete_vault_entry(&id).await;
            self.busy.try_set(Busy::Idle);
            match result {
                Ok(()) => self.forget(&id),
                Err(err) if err.is_status(404) => self.forget(&id),
                Err(err) if crate::api::vault_failure(&err).may_have_landed() => self.unanswered(),
                Err(err) => {
                    self.row_errors.try_update(|errors| {
                        errors.insert(id, crate::api::vault_message(&err));
                    });
                }
            }
        });
    }

    /// Whether `grant`'s switch for `bruh` shows on: the flip on its way,
    /// else what the listing holds.
    fn switched(self, grant: &AppGrant, bruh: &AppsBruh) -> bool {
        let key = switch_key(grant, &bruh.agent_id);
        self.pending
            .with(|pending| match pending {
                Some((pending, on)) if *pending == key => Some(*on),
                _ => None,
            })
            .unwrap_or_else(|| grant_switch_on(bruh, grant))
    }

    /// Flip one bruh's switch for `grant`: `SetAppGrant` goes at once, then
    /// the listing reloads; a refusal snaps the switch back and says why.
    fn flip(self, agent_id: String, grant: AppGrant, on: bool) {
        if self.busy.get_untracked() != Busy::Idle || self.grants_off().is_some() {
            return;
        }
        let key = switch_key(&grant, &agent_id);
        let target = grant_target(&grant).to_owned();
        self.busy.set(Busy::Changing);
        self.notice.set(None);
        self.grant_errors.update(|errors| {
            errors.remove(&target);
        });
        self.pending.set(Some((key.clone(), on)));
        wasm_bindgen_futures::spawn_local(async move {
            let sent = crate::api::set_app_grant(&agent_id, &grant, on).await;
            let next = match &sent {
                Ok(_) => crate::api::apps_listing().await.ok(),
                Err(_) => None,
            };
            self.busy.try_set(Busy::Idle);
            match sent {
                // The listing shows what the server holds; if it can't be
                // read, the grant shows as sent.
                Ok(_) => {
                    self.listing.try_update(|listing| match next {
                        Some(next) => *listing = next,
                        None => set_listing_grant(listing, &agent_id, &grant, on),
                    });
                }
                Err(err) if crate::api::vault_failure(&err).may_have_landed() => self.unanswered(),
                Err(err) => {
                    self.grant_errors.try_update(|errors| {
                        errors.insert(target, crate::api::vault_message(&err));
                    });
                }
            }
            self.pending.try_set(None);
            // The switch was disabled while it waited, which drops focus.
            if focus_dropped() {
                focus_selector_after_render(format!("[data-apps-grant=\"{key}\"]"));
            }
        });
    }

    /// The filter changed: a form or question on a row it hides closes.
    fn searched(self) {
        let query = self.query.get_untracked();
        let hidden =
            |app: &str| connector(app).is_some_and(|app| !plugin_matches(&query, &[app.name]));
        let gone = |id: &str| {
            self.listing.with_untracked(|listing| {
                listing
                    .accounts
                    .iter()
                    .any(|account| account.id == id && hidden(&account.app))
            })
        };
        if self
            .asking
            .with_untracked(|id| id.as_deref().is_some_and(gone))
        {
            self.asking.set(None);
        }
        let close = self.open.with_untracked(|open| match open {
            Open::None => false,
            Open::Connect(app) => hidden(app),
            Open::Replace(id) => gone(id),
        });
        if close {
            self.close_form();
        }
    }
}

/// What a form tells the page. The page owns these, so an answer still
/// lands when the row that held the form has gone.
#[derive(Clone, Copy)]
struct Answers {
    saved: Callback<AppAccount>,
    unanswered: Callback<()>,
}

#[component]
pub fn AppsSettings(
    /// Show the Vault section, where mail accounts connect.
    on_open_vault: Callback<()>,
) -> impl IntoView {
    let listing = RwSignal::new(AppsListing::default());
    let load = RwSignal::new(Load::Loading);
    let busy = RwSignal::new(Busy::Idle);
    let open = RwSignal::new(Open::None);
    let add_anchor = RwSignal::new(None::<String>);
    let notice = RwSignal::new(None::<Notice>);
    let query = RwSignal::new(String::new());
    let asking = RwSignal::new(None::<String>);
    let tested = RwSignal::new(HashMap::<String, (bool, String)>::new());
    let row_errors = RwSignal::new(HashMap::<String, String>::new());
    let grant_errors = RwSignal::new(HashMap::<String, String>::new());
    let page_ref = NodeRef::<html::Div>::new();
    let wait = Signal::derive(move || {
        load.with(|load| apps_wait_reason(busy.get(), *load == Load::Loading))
    });
    let refresh = Callback::new(move |_: ()| {
        if busy.get_untracked() != Busy::Idle {
            return;
        }
        busy.set(Busy::Changing);
        notice.set(None);
        open.set(Open::None);
        add_anchor.set(None);
        asking.set(None);
        tested.update(HashMap::clear);
        row_errors.update(HashMap::clear);
        grant_errors.update(HashMap::clear);
        load.set(Load::Loading);
        wasm_bindgen_futures::spawn_local(async move {
            let (next, state) = match crate::api::apps_listing().await {
                Ok(next) => (next, Load::Ready),
                Err(error) if error.is_status(404) => (AppsListing::default(), Load::ServingOld),
                Err(error) if error.is_status(403) => (AppsListing::default(), Load::OwnerOnly),
                Err(error) => (
                    AppsListing::default(),
                    Load::Failed(crate::api::vault_message(&error)),
                ),
            };
            listing.try_set(next);
            load.try_set(state);
            busy.try_set(Busy::Idle);
        });
    });
    let page = Page {
        listing,
        load,
        busy,
        open,
        add_anchor,
        notice,
        wait,
        query,
        asking,
        tested,
        row_errors,
        grant_errors,
        pending: RwSignal::new(None),
        expanded: RwSignal::new(HashSet::new()),
        page_ref,
        refresh,
        sync: use_context::<CredentialSync>(),
    };
    provide_context(Answers {
        saved: Callback::new(move |account| page.saved(account)),
        unanswered: Callback::new(move |_: ()| page.unanswered()),
    });
    Effect::new(move |_| refresh.run(()));
    // The Vault deleted an app token: read the listing again. A loaded page
    // keeps its open form and rows; one that isn't loaded reloads in full.
    if let Some(sync) = page.sync {
        CredentialSync::on_bump(sync.apps, move || {
            if load.with_untracked(|load| *load != Load::Ready) {
                refresh.run(());
                return;
            }
            if busy.get_untracked() != Busy::Idle {
                return;
            }
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(next) = crate::api::apps_listing().await {
                    if busy.try_get_untracked() == Some(Busy::Idle) {
                        listing.try_set(next);
                    }
                }
            });
        });
    }
    let items = Memo::new(move |_| {
        let query = query.get();
        let groups = tested.with(|tested| {
            listing.with(|listing| {
                plugin_groups(listing, &query, |id| {
                    tested.get(id).map(|(passed, _)| *passed)
                })
            })
        });
        let mut items = Vec::new();
        for (index, rows) in groups.into_iter().enumerate() {
            if rows.is_empty() {
                continue;
            }
            items.push(Item::Heading(index));
            items.extend(rows.into_iter().map(Item::Row));
        }
        if items.is_empty() {
            items.push(Item::NoMatch);
        }
        items
    });
    let search = NodeRef::<html::Input>::new();
    // Showing the page reads the listing, so Refresh is for a read that
    // failed or a service since updated.
    let can_refresh =
        Memo::new(move |_| load.with(|load| matches!(load, Load::Failed(_) | Load::ServingOld)));
    view! {
        <div node_ref=page_ref class="min-w-0 text-body-sm text-rambutan-200">
            <div class="relative">
                <span aria-hidden="true" class="pointer-events-none absolute inset-y-0 left-2.5 flex items-center text-rambutan-400"><Icon name="search" size=14 /></span>
                <input
                    node_ref=search type="text" data-apps-search="" aria-label=APPS_SEARCH placeholder=APPS_SEARCH autocomplete="off" spellcheck="false"
                    class="bruhs-control block min-h-control w-full min-w-0 rounded-seed bg-longan-950 pl-8 pr-3 text-body-sm text-rambutan-100 inset-ring inset-ring-longan-700 focus:outline focus:outline-2 focus:outline-persimmon-400"
                    prop:value=move || query.get()
                    on:input=move |event| { query.set(event_target_value(&event)); page.searched(); }
                    on:keydown=move |event: web_sys::KeyboardEvent| {
                        // Escape empties the filter before it can leave Settings.
                        if event.key() == "Escape" && !query.with_untracked(String::is_empty) {
                            event.prevent_default();
                            event.stop_propagation();
                            query.set(String::new());
                        }
                    }
                />
            </div>
            <div id=STATUS_ID>{move || match load.get() {
                Load::Loading => view! { <p role="status" class="mt-3 text-label-sm text-rambutan-400">{APPS_LOADING}</p> }.into_any(),
                state @ Load::Failed(_) => view! { <p role="alert" class="mt-3 text-label-sm text-lychee-300">{state.message()}</p> }.into_any(),
                state @ (Load::ServingOld | Load::OwnerOnly) => view! { <p role="status" data-apps-notice="" class="mt-3 text-label-sm text-durian-300">{state.message()}</p> }.into_any(),
                Load::Ready => ().into_any(),
            }}</div>
            <Show when=move || can_refresh.get()>
                <button type="button" data-apps-refresh="" class=format!("mt-2 {BUTTON}") aria-describedby=format!("{STATUS_ID} {WAIT_ID}") disabled=move || wait.get().is_some() title=move || wait.get()
                    on:click=move |_| {
                        // The button goes while it loads; focus waits above.
                        if let Some(search) = search.get_untracked() {
                            let _ = search.focus();
                        }
                        refresh.run(());
                    }>{REFRESH}</button>
            </Show>
            {move || (page.ready()).then(|| page.grants_off()).flatten().map(|reason| view! { <p id=GRANTS_OFF_ID role="status" data-apps-grants-off="" class="mt-3 text-label-sm text-durian-300">{reason}</p> })}
            // Always drawn, so every control's `aria-describedby` names an
            // element; empty while nothing runs. A load says so above.
            <p id=WAIT_ID role="status" class="mt-2 text-label-sm text-rambutan-400 empty:hidden">{move || wait.get().filter(|_| load.with(|load| *load != Load::Loading))}</p>
            {move || notice.get().map(|notice| {
                let (text, warns) = match notice {
                    Notice::Done(text) => (text, false),
                    Notice::MayHaveChanged => (VaultNotice::MayHaveChanged.message().to_owned(), true),
                };
                view! { <p role="status" data-apps-page-notice="" class=if warns { "mt-2 text-label-sm text-durian-300" } else { "mt-2 text-label-sm text-pandan-300" }>{text}</p> }
            })}
            // One list, so a row keeps its form and focus when its group
            // changes.
            <div class="min-w-0">
                <For
                    each=move || items.get()
                    key=|item| item.clone()
                    children=move |item| render_item(item, page, on_open_vault)
                />
            </div>
        </div>
    }
    .into_any()
}

fn render_item(item: Item, page: Page, on_open_vault: Callback<()>) -> AnyView {
    match item {
        Item::Heading(index) => {
            let label = PLUGIN_GROUPS[index];
            let slug = label.to_lowercase().replace(' ', "-");
            view! { <h3 data-apps-group=slug class="mt-5 pb-1 text-[0.875rem] font-medium text-rambutan-100">{label}</h3> }
                .into_any()
        }
        Item::NoMatch => view! { <p role="status" data-apps-no-match="" class="py-3 text-label-sm text-rambutan-400">{NO_APPS_MATCH}</p> }
            .into_any(),
        Item::Row(PluginRow::Account { app, id }) => match connector(app) {
            Some(app) => view! { <AccountRow id=id app=app page=page /> }.into_any(),
            None => ().into_any(),
        },
        Item::Row(PluginRow::App(app)) => match connector(app) {
            Some(app) => view! { <AppRow app=app page=page /> }.into_any(),
            None => ().into_any(),
        },
        Item::Row(PluginRow::Mail) => view! { <MailRow on_open_vault=on_open_vault /> }.into_any(),
        Item::Row(PluginRow::Mailbox(id)) => {
            view! { <MailboxRow id=id page=page on_open_vault=on_open_vault /> }.into_any()
        }
    }
}

/// An app's brand mark in its own color, or the text color.
fn app_logo(id: &str) -> AnyView {
    let color = app_logo_rgb(id).map(|rgb| format!("#{rgb:06x}"));
    let svg = app_logo_svg(id).unwrap_or_default();
    view! { <span aria-hidden="true" data-apps-logo="" class="bruhs-plugin-logo text-rambutan-100" style:color=color inner_html=svg></span> }
        .into_any()
}

fn mail_mark() -> AnyView {
    view! { <span aria-hidden="true" class="inline-flex h-6 w-6 shrink-0 text-rambutan-300"><Icon name="inbox" size=24 /></span> }
        .into_any()
}

/// A bruh's still face beside its name.
fn bruh_tag(look: &BruhLook, name: String, tone: &'static str) -> AnyView {
    let face = face_portrait(look);
    view! {
        <span class=format!("inline-flex min-w-0 items-center gap-1 text-label-sm {tone}")>
            <BrailleBruh size=FACE_PX view=Signal::derive(move || face) />
            <span class="break-words">{name}</span>
        </span>
    }
    .into_any()
}

/// A plugin with no account: its name, Connect, and its form while that is
/// open.
#[component]
fn AppRow(app: &'static AppConnector, page: Page) -> impl IntoView {
    let connecting = Signal::derive(move || page.open.with(|open| *open == Open::Connect(app.id)));
    view! {
        <div data-apps-app=app.id role="group" aria-label=app.name class=ROW>
            <div class=LINE>
                {app_logo(app.id)}
                <h4 data-setting-title="" tabindex="-1" class=format!("min-w-0 flex-1 {NAME}")>{app.name}</h4>
                <button type="button" data-apps-connect="" class=row_button() aria-label=format!("{CONNECT}: {}", app.name) aria-expanded=move || connecting.get().to_string() aria-describedby=format!("{STATUS_ID} {WAIT_ID}") disabled=move || page.blocked().is_some() title=move || page.blocked() on:click=move |_| page.open_connect(app.id, None)>{CONNECT}</button>
            </div>
            <Show when=move || connecting.get()>
                <div class=UNDER><ConnectForm app=app page=page /></div>
            </Show>
        </div>
    }
    .into_any()
}

/// `app`'s Connect form, wired to the page.
#[component]
fn ConnectForm(app: &'static AppConnector, page: Page) -> impl IntoView {
    let answers = expect_context::<Answers>();
    view! {
        <ConnectFormView app=app bruhs=Signal::derive(move || page.listing.with(|listing| listing.bruhs.clone())) busy=page.busy wait=page.wait on_connected=answers.saved on_close=Callback::new(move |_: ()| page.cancel(&Open::Connect(app.id))) on_unanswered=answers.unanswered wait_id=WAIT_ID />
    }
    .into_any()
}

/// One account's row: the app's mark and name, the account under it, its
/// fix when it fails and its actions menu; then why, its Disconnect question
/// or form, and a shared one's bruhs.
#[component]
fn AccountRow(id: String, app: &'static AppConnector, page: Page) -> impl IntoView {
    let id = StoredValue::new(id);
    let answers = expect_context::<Answers>();
    let account = Memo::new(move |_| id.with_value(|id| page.account(id)));
    let shared = account.with_untracked(|account| {
        account
            .as_ref()
            .is_some_and(|account| account.scope == CredentialScope::Global)
    });
    let name = Signal::derive(move || {
        account.with(|account| {
            account
                .as_ref()
                .map(|account| review_text(&account.name))
                .unwrap_or_default()
        })
    });
    let detail = Memo::new(move |_| {
        account.with(|account| {
            account.as_ref().map(|account| {
                page.listing
                    .with(|listing| app_account_line(app, account, &listing.bruhs))
            })
        })
    });
    let tested =
        Memo::new(move |_| id.with_value(|id| page.tested.with(|tested| tested.get(id).cloned())));
    let trouble = Memo::new(move |_| {
        let passed = tested.with(|tested| tested.as_ref().map(|(passed, _)| *passed));
        account.with(|account| {
            account
                .as_ref()
                .and_then(|account| account_trouble(account, passed))
        })
    });
    let stuck = Memo::new(move |_| {
        account.with(|account| {
            account
                .as_ref()
                .is_some_and(|account| account.state == SavedCredentialState::NeedsAttention)
        })
    });
    // An earlier Test's line stands in for the stored attention.
    let attention = Memo::new(move |_| {
        let untested = tested.with(Option::is_none);
        account.with(|account| {
            account
                .as_ref()
                .and_then(|account| account.attention)
                .filter(|_| untested)
                .map(|attention| attention.message())
        })
    });
    let error = Memo::new(move |_| {
        id.with_value(|id| page.row_errors.with(|errors| errors.get(id).cloned()))
    });
    let asking = Memo::new(move |_| {
        id.with_value(|id| page.asking.with(|asking| asking.as_ref() == Some(id)))
    });
    let replacing = Memo::new(move |_| {
        page.open
            .with(|open| id.with_value(|id| matches!(open, Open::Replace(open) if open == id)))
    });
    let adding = Memo::new(move |_| {
        page.open.with(|open| *open == Open::Connect(app.id))
            && id.with_value(|id| match page.add_anchor.get() {
                Some(anchor) => anchor == *id,
                None => page.listing.with(|listing| {
                    listing
                        .accounts
                        .iter()
                        .find(|other| other.app == app.id)
                        .is_some_and(|first| first.id == *id)
                }),
            })
    });
    let waiting = Signal::derive(move || page.wait.get().is_some());
    let menu = id.with_value(|id| menu_id(id));
    let actions = vec![
        MenuAction::new(TEST, "check", move |()| page.test(id.get_value())),
        MenuAction::new(REPLACE_TOKEN, "key-round", move |()| {
            page.open_replace(id.get_value());
        }),
        MenuAction::new(ADD_ACCOUNT, "plug", move |()| {
            page.open_connect(app.id, Some(id.get_value()));
        }),
        MenuAction {
            destructive: true,
            ..MenuAction::new(DISCONNECT, "trash", move |()| {
                page.ask_disconnect(id.get_value());
            })
        },
    ];
    let question_id = unique_id("apps-disconnect-question");
    let menu_label = format!("Actions for {}", name.get_untracked());
    view! {
        <div data-apps-account=id.get_value() data-apps-of=app.id role="group" aria-label=move || name.get() class=ROW>
            <div class=LINE>
                {app_logo(app.id)}
                <div class="min-w-0 flex-1">
                    <h4 data-setting-title="" tabindex="-1" class=NAME>{app.name}</h4>
                    <p data-apps-line="" class=DETAIL>{move || detail.get()}</p>
                </div>
                <div class="flex shrink-0 flex-wrap items-center justify-end gap-2">
                    {move || trouble.get().map(|(word, fix)| view! {
                        <span data-apps-trouble="" class="rounded-orb bg-durian-300/10 px-2 text-label-sm text-durian-300">{word}</span>
                        <button type="button" data-apps-fix="" class=row_button() aria-label=move || format!("{}: {}", fix.label(), name.get()) aria-describedby=WAIT_ID disabled=move || waiting.get() title=move || page.wait.get()
                            on:click=move |_| match fix {
                                AccountFix::Reconnect => page.open_replace(id.get_value()),
                                AccountFix::CheckAgain => page.test(id.get_value()),
                            }>{fix.label()}</button>
                    })}
                    <ActionMenu id=menu label=menu_label actions=actions disabled=waiting />
                </div>
            </div>
            <div class=UNDER>
                {move || stuck.get().then(|| view! { <p class="text-label-sm text-durian-300">{STATE_NEEDS_ATTENTION}</p> })}
                {move || attention.get().map(|attention| view! { <p data-apps-attention="" class="text-label-sm text-durian-300">{attention}</p> })}
                {move || tested.get().map(|(ok, message)| view! { <p role="status" data-apps-tested="" class=if ok { "text-label-sm text-pandan-300" } else { "text-label-sm text-durian-300" }>{message}</p> })}
                {move || error.get().map(|message| view! { <p role="alert" class="text-label-sm text-lychee-300">{message}</p> })}
                <Show when=move || asking.get()>
                    <div role="group" aria-labelledby=question_id.clone() data-apps-question="" class="mt-2 space-y-2 rounded-grape bg-longan-900 p-3 inset-ring inset-ring-longan-700/50" on:keydown=move |event: web_sys::KeyboardEvent| if event.key() == "Escape" { event.prevent_default(); event.stop_propagation(); page.keep(); }>
                        <p id=question_id.clone() class="text-body-sm text-rambutan-200">{move || disconnect_confirm(&name.get())}</p>
                        <div class="flex flex-wrap items-center gap-2">
                            <button type="button" data-apps-confirm="" class=DANGER_BUTTON aria-describedby=WAIT_ID disabled=move || waiting.get() title=move || page.wait.get() on:click=move |_| page.disconnect()>{DISCONNECT}</button>
                            <button type="button" id=KEEP_ID class=BUTTON aria-describedby=WAIT_ID disabled=move || waiting.get() title=move || page.wait.get() on:click=move |_| page.keep()>{KEEP}</button>
                        </div>
                    </div>
                </Show>
                <Show when=move || replacing.get()>
                    <ReplaceFormView app=app id=id.get_value() busy=page.busy wait=page.wait on_replaced=answers.saved on_close=Callback::new(move |_: ()| page.cancel(&Open::Replace(id.get_value()))) on_unanswered=answers.unanswered wait_id=WAIT_ID />
                </Show>
                <Show when=move || adding.get()>
                    <ConnectForm app=app page=page />
                </Show>
            </div>
            // A bruh's own account is its own; only shared ones are granted.
            {shared.then(|| view! { <Access grant=AppGrant::Token { entry_id: id.get_value() } page=page /> })}
        </div>
    }
    .into_any()
}

/// Mail with no mailbox yet: its Connect opens the Vault, where mail
/// accounts connect.
#[component]
fn MailRow(on_open_vault: Callback<()>) -> impl IntoView {
    let hint = unique_id("apps-mail-hint");
    view! {
        <div data-apps-mail="" role="group" aria-label=MAIL_GROUP title=MAIL_HINT class=ROW>
            <div class=LINE>
                {mail_mark()}
                <div class="min-w-0 flex-1">
                    <h4 data-setting-title="" tabindex="-1" class=NAME>{MAIL_GROUP}</h4>
                    <p class=DETAIL>{MAIL_PROVIDERS}</p>
                </div>
                <button type="button" data-apps-open-vault="" class=row_button() aria-label=format!("{CONNECT}: {MAIL_GROUP}") aria-describedby=hint.clone() on:click=move |_| on_open_vault.run(())>{CONNECT}</button>
            </div>
            <p id=hint class="sr-only">{MAIL_HINT}</p>
        </div>
    }
    .into_any()
}

/// A connected mailbox: its provider, its address, a menu that opens the
/// Vault, and which bruhs may send from it.
#[component]
fn MailboxRow(id: String, page: Page, on_open_vault: Callback<()>) -> impl IntoView {
    let key = StoredValue::new(id.clone());
    let mailbox = Memo::new(move |_| {
        page.listing.with(|listing| {
            key.with_value(|id| {
                listing
                    .mailboxes
                    .iter()
                    .find(|mailbox| &mailbox.mailbox_id == id)
                    .map(|mailbox| (mailbox.provider.name(), review_text(&mailbox.account)))
            })
        })
    });
    let (provider, account) = mailbox.get_untracked().unwrap_or_default();
    let actions = vec![MenuAction::new(OPEN_VAULT, "key-round", move |()| {
        on_open_vault.run(());
    })];
    let menu_label = format!("Actions for {account}");
    view! {
        <div data-apps-mailbox=key.get_value() role="group" aria-label=account class=ROW>
            <div class=LINE>
                {mail_mark()}
                <div class="min-w-0 flex-1">
                    <h4 data-setting-title="" tabindex="-1" class=NAME>{provider}</h4>
                    <p class=DETAIL>{move || mailbox.get().map(|(_, account)| account)}</p>
                </div>
                <ActionMenu id=menu_id(&id) label=menu_label actions=actions />
            </div>
            <Access grant=AppGrant::Mailbox { mailbox_id: id } page=page />
        </div>
    }
    .into_any()
}

/// Under a shared account or mailbox: a line naming the bruhs that have it,
/// which opens one switch per bruh, each beside the bruh's face and name
/// with why it can't use apps yet.
#[component]
fn Access(grant: AppGrant, page: Page) -> impl IntoView {
    let target = StoredValue::new(grant_target(&grant).to_owned());
    let grant = StoredValue::new(grant);
    let switches = unique_id("apps-grants");
    let none = Memo::new(move |_| page.listing.with(|listing| listing.bruhs.is_empty()));
    let open = Memo::new(move |_| {
        target.with_value(|target| page.expanded.with(|expanded| expanded.contains(target)))
    });
    let granted = Memo::new(move |_| {
        page.listing.with(|listing| {
            grant.with_value(|grant| {
                listing
                    .bruhs
                    .iter()
                    .filter(|bruh| page.switched(grant, bruh))
                    .map(|bruh| {
                        (
                            bruh.agent_id.clone(),
                            review_text(&bruh.name),
                            bruh.look.clone(),
                        )
                    })
                    .collect::<Vec<_>>()
            })
        })
    });
    let bruhs = move || {
        page.listing.with(|listing| {
            listing
                .bruhs
                .iter()
                .map(|bruh| bruh.agent_id.clone())
                .collect::<Vec<_>>()
        })
    };
    let error = Memo::new(move |_| {
        target.with_value(|target| page.grant_errors.with(|errors| errors.get(target).cloned()))
    });
    let controls = StoredValue::new(switches);
    view! {
        <div class="mt-1 min-w-0">
            <Show when=move || !none.get() fallback=move || view! {
                <div class=UNDER>{move || page.ready().then(|| view! { <p role="status" class=NOTE>{NO_BRUHS_FOR_APPS}</p> })}</div>
            }>
                <button type="button" data-apps-access=target.get_value()
                    class="bruhs-control flex min-h-control-sm max-w-full cursor-pointer items-center gap-3 rounded-seed pr-2 text-left text-label-sm text-rambutan-400 transition-colors duration-150 hover:bg-longan-900 hover:text-rambutan-100 focus-visible:outline focus-visible:outline-2 focus-visible:outline-persimmon-400"
                    aria-label=move || {
                        let names: Vec<String> = granted.with(|granted| granted.iter().map(|(_, name, _)| name.clone()).collect());
                        format!("{GRANTS_LABEL}: {}", bruh_access_names(&names))
                    }
                    aria-expanded=move || open.get().to_string()
                    aria-controls=move || open.get().then(|| controls.get_value())
                    on:click=move |_| page.expanded.update(|expanded| {
                        let target = target.get_value();
                        if !expanded.remove(&target) {
                            expanded.insert(target);
                        }
                    })>
                    <span aria-hidden="true" class="flex w-6 shrink-0 justify-center">
                        {move || view! { <Icon name=if open.get() { "chevron-down" } else { "chevron-right" } size=14 /> }}
                    </span>
                    <span class="flex min-w-0 flex-wrap items-center gap-2">
                        {move || granted.with(|granted| {
                            if granted.is_empty() {
                                return view! { <span>{NO_BRUH_ACCESS}</span> }.into_any();
                            }
                            let shown = granted.iter().take(BRUH_ACCESS_SHOWN).map(|(_, name, look)| bruh_tag(look, name.clone(), "")).collect_view();
                            view! { {shown} {bruh_access_more(granted.len()).map(|more| view! { <span>{more}</span> })} }.into_any()
                        })}
                    </span>
                </button>
                <Show when=move || open.get()>
                    <div id=controls.get_value() role="group" aria-label=GRANTS_LABEL class=UNDER>
                        <ul class="flex min-w-0 flex-wrap gap-x-5">
                            <For
                                each=bruhs
                                key=|id| id.clone()
                                children=move |agent_id| view! { <GrantSwitch agent_id=agent_id grant=grant page=page /> }
                            />
                        </ul>
                    </div>
                </Show>
            </Show>
            {move || error.get().map(|message| view! { <p role="alert" class=format!("{UNDER} text-label-sm text-lychee-300")>{message}</p> })}
        </div>
    }
    .into_any()
}

#[component]
fn GrantSwitch(agent_id: String, grant: StoredValue<AppGrant>, page: Page) -> impl IntoView {
    let agent_id = StoredValue::new(agent_id);
    let bruh = Memo::new(move |_| {
        page.listing.with(|listing| {
            agent_id.with_value(|id| {
                listing
                    .bruhs
                    .iter()
                    .find(|bruh| &bruh.agent_id == id)
                    .cloned()
            })
        })
    });
    let checked = Signal::derive(move || {
        bruh.with(|bruh| {
            bruh.as_ref()
                .is_some_and(|bruh| grant.with_value(|grant| page.switched(grant, bruh)))
        })
    });
    let reason = Signal::derive(move || page.wait.get().or_else(|| page.grants_off()));
    let reason_id = unique_id("apps-grant-reason");
    let selector = StoredValue::new(
        grant.with_value(|grant| agent_id.with_value(|agent_id| switch_key(grant, agent_id))),
    );
    let name = Memo::new(move |_| {
        bruh.with(|bruh| {
            bruh.as_ref()
                .map(|bruh| review_text(&bruh.name))
                .unwrap_or_default()
        })
    });
    let look = Memo::new(move |_| bruh.with(|bruh| bruh.as_ref().map(|bruh| bruh.look.clone())));
    let needs_ask = Memo::new(move |_| {
        bruh.with(|bruh| bruh.as_ref().is_some_and(|bruh| bruh.unavailable.is_some()))
    });
    let described = {
        let reason_id = reason_id.clone();
        move || {
            let mut ids = vec![WAIT_ID.to_owned()];
            if page.grants_off().is_some() {
                ids.push(GRANTS_OFF_ID.to_owned());
            }
            if needs_ask.get() {
                ids.push(reason_id.clone());
            }
            ids.join(" ")
        }
    };
    let flip = Callback::new(move |on: bool| {
        page.flip(agent_id.get_value(), grant.get_value(), on);
    });
    view! {
        <li class="flex min-h-control min-w-0 flex-wrap items-center gap-2">
            // The label makes the whole 44px touch target press the switch.
            <label class="bruhs-control inline-flex shrink-0 items-center justify-center">
                <Switch
                    label=name.get_untracked()
                    checked=checked
                    disabled=Signal::derive(move || reason.get().is_some())
                    on_change=flip
                    attr:data-apps-grant=selector.get_value()
                    attr:title=move || reason.get()
                    attr:aria-describedby=described
                />
            </label>
            {move || look.get().map(|look| bruh_tag(&look, name.get(), "text-rambutan-200"))}
            {move || needs_ask.get().then(|| view! { <span id=reason_id.clone() data-apps-need-ask="" class="text-label-sm text-durian-300">{APPS_NEED_ASK}</span> })}
        </li>
    }
    .into_any()
}
