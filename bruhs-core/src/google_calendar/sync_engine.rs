//! Background sync engine for Google Calendar. Owns the polling tokio
//! task; consumers subscribe to a tokio::sync::broadcast channel of
//! `CalendarSyncEvent`s.
//!
//! Every connected account syncs on each tick: the legacy account (when it
//! holds tokens) and each account in the registry, each with its own
//! tokens, calendar list and sync cursors (see [`super::accounts`]). Status
//! and calendar-list frames name their account; events name their calendar.
//!
//! Durability: Google's `nextSyncToken` only moves forward once every
//! upsert/delete fetched with it was handed to at least one subscriber. If
//! nobody is listening (or a send fails) the old token is kept and the next
//! tick fetches the same changes again. A subscriber that falls behind the
//! broadcast buffer loses events after they were sent; it asks for
//! [`SyncEngine::force_full_sync`], which re-lists every enabled calendar
//! without a sync token so the dropped events are replayed.

use bruhs_models::CalendarSyncEvent;
use bruhs_models::EpochMs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};

use super::accounts::AccountSlot;
use super::cursor::{CalendarFiles, CursorError};
use super::tokens::{TokenError, TokenSet, TokenStore};

/// Broadcast channel capacity. Each subscriber buffers up to this many
/// events before the slowest one is dropped. 256 is generous for a poll
/// that emits at most ~30 events per tick.
const CHANNEL_CAPACITY: usize = 256;

/// Default poll interval: 5 minutes (matches spec §3.4).
pub const SYNC_INTERVAL_SECS: u64 = 300;

/// Calendar-list refresh cadence: 1 hour (matches spec §3.4).
pub const CALENDARS_REFRESH_SECS: u64 = 3600;

/// Calendar synced when the stored calendar list is empty (first run).
pub const PRIMARY_CALENDAR: &str = "primary";

#[derive(Clone)]
pub struct SyncEngine {
    tx: broadcast::Sender<CalendarSyncEvent>,
    force: Arc<Notify>,
    /// Signalled after an account connects: re-list calendars, then sync.
    refresh: Arc<Notify>,
    /// Set by `force_full_sync`; the next tick ignores stored sync tokens.
    full_resync: Arc<AtomicBool>,
    /// The legacy account's tokens; other accounts are `for_slot` of it.
    tokens: TokenStore,
    /// The calendar state root, at the legacy account.
    files: CalendarFiles,
}

/// One account's storage.
#[derive(Debug, Clone)]
pub(super) struct AccountStore {
    pub slot: AccountSlot,
    pub tokens: TokenStore,
    pub files: CalendarFiles,
}

impl AccountStore {
    fn id(&self) -> Option<String> {
        Some(self.slot.id().to_owned())
    }
}

impl SyncEngine {
    pub fn new(tokens: TokenStore, files: CalendarFiles) -> Self {
        let (tx, _) = broadcast::channel(CHANNEL_CAPACITY);
        Self {
            tx,
            force: Arc::new(Notify::new()),
            refresh: Arc::new(Notify::new()),
            full_resync: Arc::new(AtomicBool::new(false)),
            tokens,
            files,
        }
    }

    /// Subscribe to the event stream. Each subscriber sees events that
    /// land AFTER it subscribes; clients hydrate earlier state from their
    /// own storage.
    pub fn subscribe(&self) -> broadcast::Receiver<CalendarSyncEvent> {
        self.tx.subscribe()
    }

    /// Trigger an immediate sync tick (used by the Refresh button).
    pub fn force_sync(&self) {
        self.force.notify_one();
    }

    /// Re-list every account's calendars now, then sync. Used after an
    /// account connects so its calendars show without waiting an hour.
    pub fn refresh_now(&self) {
        self.refresh.notify_one();
    }

    /// Trigger an immediate tick that re-lists every enabled calendar from
    /// scratch instead of continuing from the stored sync tokens. Used when
    /// a subscriber lagged and lost events.
    pub fn force_full_sync(&self) {
        self.full_resync.store(true, Ordering::SeqCst);
        self.force.notify_one();
    }

    /// Whether a full resync was requested and has not completed yet.
    pub fn full_sync_pending(&self) -> bool {
        self.full_resync.load(Ordering::SeqCst)
    }

    /// The legacy account's tokens.
    pub(super) fn tokens(&self) -> &TokenStore {
        &self.tokens
    }

    /// The calendar state root (and the legacy account's files).
    pub(super) fn files(&self) -> &CalendarFiles {
        &self.files
    }

    /// `slot`'s storage.
    pub(super) fn account(&self, slot: &AccountSlot) -> AccountStore {
        AccountStore {
            slot: slot.clone(),
            tokens: self.tokens.for_slot(slot),
            files: self.files.for_slot(slot),
        }
    }

    /// The legacy account, then every account in the registry.
    pub(super) async fn accounts(&self) -> Result<Vec<AccountStore>, CursorError> {
        let mut out = vec![self.account(&AccountSlot::Legacy)];
        for record in self.files.load_accounts().await? {
            if AccountSlot::from_id(&record.key).is_some() {
                out.push(self.account(&record.slot()));
            }
        }
        Ok(out)
    }

    /// Send `event` to all subscribers. Returns whether at least one
    /// subscriber received it (status events may go unheard).
    pub(super) fn emit(&self, event: CalendarSyncEvent) -> bool {
        self.tx.send(event).is_ok()
    }

    fn emit_failed(&self, account: Option<String>, now_ms: i64, message: String) {
        tracing::warn!("google calendar sync: {message}");
        // Status only: nothing to retry if nobody is listening.
        self.emit(CalendarSyncEvent::SyncFailed {
            at_ms: EpochMs::saturating_from_i64(now_ms).as_f64(),
            message,
            account,
        });
    }

    /// Every account to visit; the legacy one alone (after a reported
    /// failure) when the registry cannot be read.
    async fn accounts_or_legacy(&self, now_ms: i64) -> Vec<AccountStore> {
        match self.accounts().await {
            Ok(accounts) => accounts,
            Err(e) => {
                self.emit_failed(None, now_ms, format!("account list: {e}"));
                vec![self.account(&AccountSlot::Legacy)]
            }
        }
    }
}

use bruhs_time::{Span, Timestamp};
use std::time::Duration;

use super::client::{CalendarClient, ListEventsRequest};
use super::config::OAuthConfig;
use super::cursor::SyncCursor;
use super::mapping::{classify, ClassifiedEvent};
use super::oauth::{refresh_access_token, OAuthError};

/// What one calendar's sync produced.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct CalendarOutcome {
    upserted: usize,
    deleted: usize,
    /// Every change event reached at least one subscriber.
    delivered: bool,
    /// The calendar could not be listed; a `SyncFailed` was emitted.
    failed: bool,
    /// The provider rejected the stored sync token (HTTP 410).
    token_expired: bool,
}

/// The calendar one `sync_one_calendar` call lists.
struct CalendarRef<'a> {
    client: &'a CalendarClient,
    account: &'a AccountStore,
    access_token: &'a str,
    local_id: &'a str,
    provider_id: &'a str,
}

/// The end of one successful listing.
struct Listed {
    next_sync_token: Option<String>,
}

/// Days before now that a window listing covers.
pub const SYNC_WINDOW_PAST_DAYS: i64 = 7;
/// Days after now that a window listing covers: the six weeks a month
/// grid can show from today.
pub const SYNC_WINDOW_FUTURE_DAYS: i64 = 42;
/// How old a window listing may get before the window is listed again.
pub const WINDOW_RELIST_SECS: i64 = 86_400;

/// A `timeMin`..`timeMax` listing range around a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SyncWindow {
    time_min: Timestamp,
    time_max: Timestamp,
}

impl SyncWindow {
    fn around(now_ms: i64) -> Self {
        let now = Timestamp::from_millis(now_ms).unwrap_or_else(Timestamp::now);
        Self {
            time_min: now - Span::days(SYNC_WINDOW_PAST_DAYS),
            time_max: now + Span::days(SYNC_WINDOW_FUTURE_DAYS),
        }
    }
}

/// One `events.list` request shape.
#[derive(Debug, Clone, Copy)]
enum Listing<'a> {
    /// Changes since a sync token.
    Changes(&'a str),
    /// Every event in a range.
    Window(SyncWindow),
}

/// Whether the window has not been listed within [`WINDOW_RELIST_SECS`].
fn window_relist_due(cursor: &SyncCursor, now_ms: i64) -> bool {
    cursor.window_listed_at_ms.is_none_or(|listed| {
        now_ms.saturating_sub(listed) >= WINDOW_RELIST_SECS.saturating_mul(1_000)
    })
}

/// How one account's part of a tick went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AccountTick {
    /// The legacy slot holds no tokens: nothing to sync.
    NotConnected,
    /// The account is connected but paused: nothing to sync.
    Paused,
    /// The account synced; `complete` when every change reached a
    /// subscriber and nothing failed.
    Ran { complete: bool },
}

/// The local id of the calendar synced when `slot`'s list is empty. The
/// legacy account keeps the id it has always used; another account's is
/// its own, so two accounts' fallback calendars never share an id.
fn fallback_calendar_id(slot: &AccountSlot) -> String {
    match slot {
        AccountSlot::Legacy => PRIMARY_CALENDAR.to_owned(),
        AccountSlot::Account(key) => format!("{PRIMARY_CALENDAR}:{key}"),
    }
}

/// `list` with every calendar naming `slot` as its account (lists saved
/// before accounts existed name none).
pub(super) fn tag_calendars(
    mut list: Vec<bruhs_models::Calendar>,
    slot: &AccountSlot,
) -> Vec<bruhs_models::Calendar> {
    for calendar in &mut list {
        calendar.account.get_or_insert_with(|| slot.id().to_owned());
    }
    list
}

impl SyncEngine {
    /// Run one sync tick for every account's enabled calendars. Failures
    /// are reported as `SyncFailed` events naming the account.
    pub(super) async fn run_tick(&self, cfg: &OAuthConfig, client: &CalendarClient) {
        let now_ms = Timestamp::now().as_millis();
        let full = self.full_resync.swap(false, Ordering::SeqCst);
        let mut any_connected = false;
        let mut all_complete = true;
        for account in self.accounts_or_legacy(now_ms).await {
            match self.sync_account(cfg, client, &account, now_ms, full).await {
                AccountTick::NotConnected => {}
                // Connected: no stand-in sync time for every account.
                AccountTick::Paused => any_connected = true,
                AccountTick::Ran { complete } => {
                    any_connected = true;
                    all_complete &= complete;
                }
            }
        }
        // A replay nobody heard (or that failed) has to happen again.
        self.restore_full_resync(full && !all_complete);
        if !any_connected {
            let at_ms = EpochMs::saturating_from_i64(now_ms).as_f64();
            self.emit(CalendarSyncEvent::SyncStarted {
                at_ms,
                account: None,
            });
            self.emit(CalendarSyncEvent::SyncCompleted {
                at_ms,
                upserted: 0,
                deleted: 0,
                account: None,
            });
        }
    }

    /// `account`'s tokens with an access token that is not about to
    /// expire, refreshing (and saving) it when needed.
    async fn fresh_tokens(
        cfg: &OAuthConfig,
        account: &AccountStore,
        mut current: TokenSet,
        now_ms: i64,
    ) -> Result<TokenSet, String> {
        if !current.is_expiring_soon(now_ms) {
            return Ok(current);
        }
        let refreshed = refresh_access_token(cfg, &current.refresh_token)
            .await
            .map_err(|e| format!("token refresh: {e}"))?;
        current.access_token = refreshed.access_token;
        current.expires_at_ms = now_ms + refreshed.expires_in_secs * 1000;
        account
            .tokens
            .put(&current)
            .await
            .map_err(|e| format!("keychain write: {e}"))?;
        Ok(current)
    }

    /// `account`'s stored tokens; `Err(None)` when the legacy slot holds
    /// none (not connected), `Err(Some(message))` on a failure.
    async fn stored_tokens(account: &AccountStore) -> Result<TokenSet, Option<String>> {
        match account.tokens.get().await {
            Ok(tokens) => Ok(tokens),
            Err(TokenError::NotFound) if account.slot == AccountSlot::Legacy => Err(None),
            Err(TokenError::NotFound) => Err(Some(
                "this account's sign-in is missing from the keychain; connect it again".to_owned(),
            )),
            Err(e) => Err(Some(format!("keychain read: {e}"))),
        }
    }

    /// Sync one account's enabled calendars.
    async fn sync_account(
        &self,
        cfg: &OAuthConfig,
        client: &CalendarClient,
        account: &AccountStore,
        now_ms: i64,
        full: bool,
    ) -> AccountTick {
        let stored = Self::stored_tokens(account).await;
        if matches!(stored, Err(None)) {
            return AccountTick::NotConnected;
        }
        if account.files.paused().await.unwrap_or(false) {
            return AccountTick::Paused;
        }
        self.emit(CalendarSyncEvent::SyncStarted {
            at_ms: EpochMs::saturating_from_i64(now_ms).as_f64(),
            account: account.id(),
        });
        let failed = |message: String| {
            self.emit_failed(account.id(), now_ms, message);
            AccountTick::Ran { complete: false }
        };
        let current = match stored {
            Ok(tokens) => tokens,
            Err(message) => return failed(message.unwrap_or_default()),
        };
        let current = match Self::fresh_tokens(cfg, account, current, now_ms).await {
            Ok(tokens) => tokens,
            Err(message) => return failed(message),
        };

        // Enumerate enabled calendars. An unreadable list is an error:
        // syncing "primary" instead would ignore the user's toggles.
        let mut calendars = match account.files.load_calendars().await {
            Ok(list) => list,
            Err(e) => return failed(format!("calendar list: {e}")),
        };
        // An account added after the last hourly refresh has no list yet:
        // fetch it now rather than syncing a stand-in calendar.
        if calendars.is_empty() && account.slot != AccountSlot::Legacy {
            if let Some(list) = self
                .refresh_account_calendars(client, account, &current.access_token, now_ms)
                .await
            {
                calendars = list;
            }
        }
        // If the list is still empty (first run, or never refreshed), sync
        // the primary calendar so the first tick still works.
        let enabled: Vec<(String, String)> = if calendars.is_empty() {
            vec![(
                fallback_calendar_id(&account.slot),
                PRIMARY_CALENDAR.to_string(),
            )]
        } else {
            calendars
                .iter()
                .filter(|c| c.sync_enabled)
                .filter_map(|c| c.provider_id.as_ref().map(|p| (c.id.clone(), p.clone())))
                .collect()
        };

        let mut total_upserted = 0usize;
        let mut total_deleted = 0usize;
        let mut all_delivered = true;
        let mut any_failed = false;
        for (local_id, provider_id) in &enabled {
            let calendar = CalendarRef {
                client,
                account,
                access_token: &current.access_token,
                local_id,
                provider_id,
            };
            let outcome = self.sync_one_calendar(&calendar, now_ms, full).await;
            total_upserted += outcome.upserted;
            total_deleted += outcome.deleted;
            all_delivered &= outcome.delivered;
            any_failed |= outcome.failed;
        }

        // A failed calendar already reported SyncFailed. Completing the
        // account would clear that error and advance the client's sync time
        // past changes it never received.
        if any_failed {
            return AccountTick::Ran { complete: false };
        }
        self.emit(CalendarSyncEvent::SyncCompleted {
            at_ms: EpochMs::saturating_from_i64(now_ms).as_f64(),
            upserted: total_upserted,
            deleted: total_deleted,
            account: account.id(),
        });
        AccountTick::Ran {
            complete: all_delivered,
        }
    }

    /// Re-arm a full resync that this tick consumed but did not finish.
    fn restore_full_resync(&self, needed: bool) {
        if needed {
            self.full_resync.store(true, Ordering::SeqCst);
        }
    }

    /// Sync a single calendar. Never errors; failures are emitted as
    /// `SyncFailed` events.
    ///
    /// Without a stored sync token (first run, after a 410, or with
    /// `full`) the sync window is listed and its `nextSyncToken` starts the
    /// incremental chain. With a token, changes since it are listed; then,
    /// once the last window listing is older than [`WINDOW_RELIST_SECS`],
    /// the window is listed again so instances of unchanged recurring
    /// series that slid into it arrive. That relisting only adds upserts:
    /// the incremental token chain continues untouched, so no change made
    /// outside the window is skipped.
    async fn sync_one_calendar(
        &self,
        calendar: &CalendarRef<'_>,
        now_ms: i64,
        full: bool,
    ) -> CalendarOutcome {
        let provider_id = calendar.provider_id;
        let files = &calendar.account.files;
        let mut cursor = match files.load_cursor(provider_id).await {
            Ok(cursor) => cursor,
            Err(e) => {
                // Unreadable cursor: fall back to a full window listing.
                tracing::warn!("sync cursor for {provider_id} unreadable, resyncing: {e}");
                SyncCursor::default()
            }
        };
        let request_token = if full {
            None
        } else {
            cursor.sync_token.clone()
        };
        let mut outcome = CalendarOutcome {
            delivered: true,
            ..CalendarOutcome::default()
        };

        let Some(token) = request_token else {
            let window = SyncWindow::around(now_ms);
            let Some(listed) = self
                .list_all_pages(calendar, Listing::Window(window), now_ms, &mut outcome)
                .await
            else {
                return outcome;
            };
            if outcome.delivered {
                if let Some(ns) = listed.next_sync_token {
                    cursor.sync_token = Some(ns);
                }
                cursor.window_listed_at_ms = Some(now_ms);
            } else {
                tracing::info!(
                    "holding sync token for {provider_id}: changes were not delivered to any subscriber"
                );
            }
            cursor.last_synced_at_ms = Some(now_ms);
            Self::save_cursor(files, provider_id, cursor).await;
            return outcome;
        };

        match self
            .list_all_pages(calendar, Listing::Changes(&token), now_ms, &mut outcome)
            .await
        {
            Some(listed) if outcome.delivered => {
                if let Some(ns) = listed.next_sync_token {
                    cursor.sync_token = Some(ns);
                }
            }
            Some(_) => tracing::info!(
                "holding sync token for {provider_id}: changes were not delivered to any subscriber"
            ),
            None if outcome.token_expired => {
                cursor.sync_token = None;
                Self::save_cursor(files, provider_id, cursor).await;
                return outcome;
            }
            None => return outcome,
        }

        if window_relist_due(&cursor, now_ms) {
            let changes_delivered = outcome.delivered;
            outcome.delivered = true;
            let window = SyncWindow::around(now_ms);
            let listed = self
                .list_all_pages(calendar, Listing::Window(window), now_ms, &mut outcome)
                .await;
            if listed.is_none() {
                // The changes above were handled; keep their token.
                Self::save_cursor(files, provider_id, cursor).await;
                outcome.delivered = false;
                return outcome;
            }
            if outcome.delivered {
                cursor.window_listed_at_ms = Some(now_ms);
            }
            outcome.delivered &= changes_delivered;
        }
        cursor.last_synced_at_ms = Some(now_ms);
        Self::save_cursor(files, provider_id, cursor).await;
        outcome
    }

    /// Lists every page of one request, emitting its changes. Returns the
    /// final page's `nextSyncToken`, or `None` when a request failed (a
    /// `SyncFailed` was emitted and `outcome` marks the failure).
    async fn list_all_pages(
        &self,
        calendar: &CalendarRef<'_>,
        listing: Listing<'_>,
        now_ms: i64,
        outcome: &mut CalendarOutcome,
    ) -> Option<Listed> {
        let provider_id = calendar.provider_id;
        let mut page_token: Option<String> = None;
        loop {
            let req = build_request_for(provider_id, listing, page_token.take());
            let resp = match calendar
                .client
                .list_events(calendar.access_token, &req)
                .await
            {
                Ok(r) => r,
                Err(OAuthError::Status { status: 410, body }) => {
                    tracing::info!("sync token invalidated for {provider_id}: 410");
                    self.emit_failed(
                        calendar.account.id(),
                        now_ms,
                        format!("sync token expired ({provider_id}): {body}"),
                    );
                    outcome.delivered = false;
                    outcome.failed = true;
                    outcome.token_expired = true;
                    return None;
                }
                Err(e) => {
                    self.emit_failed(
                        calendar.account.id(),
                        now_ms,
                        format!("events.list ({provider_id}): {e}"),
                    );
                    outcome.delivered = false;
                    outcome.failed = true;
                    return None;
                }
            };
            for raw in &resp.items {
                match classify(raw, Some(calendar.local_id), now_ms) {
                    Ok(ClassifiedEvent::Upsert(event)) => {
                        outcome.upserted += 1;
                        outcome.delivered &= self.emit(CalendarSyncEvent::EventUpserted { event });
                    }
                    Ok(ClassifiedEvent::Delete { google_event_id }) => {
                        outcome.deleted += 1;
                        outcome.delivered &= self.emit(CalendarSyncEvent::EventDeleted {
                            google_event_id,
                            calendar_id: Some(calendar.local_id.to_owned()),
                        });
                    }
                    Err(reason) => {
                        tracing::warn!("skipping malformed event in {provider_id}: {reason}");
                    }
                }
            }
            if let Some(np) = resp.next_page_token {
                page_token = Some(np);
                continue;
            }
            return Some(Listed {
                next_sync_token: resp.next_sync_token,
            });
        }
    }

    async fn save_cursor(files: &CalendarFiles, provider_id: &str, cursor: SyncCursor) {
        if let Err(e) = files.save_cursor(provider_id, cursor).await {
            tracing::warn!("could not save sync cursor for {provider_id}: {e}");
        }
    }

    /// Re-enumerate every account's calendars and persist the result.
    /// Emits `CalendarsRefreshed` per account. Preserves the user's
    /// `sync_enabled` toggle across refreshes; newly-discovered calendars
    /// default to `sync_enabled = primary` (primary on, others off).
    /// Nothing is written when an account's stored list cannot be read.
    pub(super) async fn refresh_calendars(&self, cfg: &OAuthConfig, client: &CalendarClient) {
        let now_ms = Timestamp::now().as_millis();
        for account in self.accounts_or_legacy(now_ms).await {
            if account.files.paused().await.unwrap_or(false) {
                continue;
            }
            let current = match Self::stored_tokens(&account).await {
                Ok(tokens) => tokens,
                Err(None) => continue,
                Err(Some(message)) => {
                    self.emit_failed(account.id(), now_ms, message);
                    continue;
                }
            };
            let current = match Self::fresh_tokens(cfg, &account, current, now_ms).await {
                Ok(tokens) => tokens,
                Err(message) => {
                    self.emit_failed(account.id(), now_ms, message);
                    continue;
                }
            };
            self.refresh_account_calendars(client, &account, &current.access_token, now_ms)
                .await;
        }
    }

    /// Re-enumerate one account's calendars with `access_token`, persist
    /// and announce the merged list. `None` (after a `SyncFailed`) when the
    /// listing or the save failed.
    async fn refresh_account_calendars(
        &self,
        client: &CalendarClient,
        account: &AccountStore,
        access_token: &str,
        now_ms: i64,
    ) -> Option<Vec<bruhs_models::Calendar>> {
        let resp = match client.list_calendars(access_token).await {
            Ok(r) => r,
            Err(e) => {
                self.emit_failed(account.id(), now_ms, format!("calendarList: {e}"));
                return None;
            }
        };
        let slot = account.slot.clone();
        let merged = account
            .files
            .merge_calendars(move |existing| merge_calendar_list(&existing, &resp.items, &slot))
            .await;
        match merged {
            Ok(next) => {
                // Status only: clients also fetch the list on demand.
                self.emit(CalendarSyncEvent::CalendarsRefreshed {
                    calendars: next.clone(),
                    account: account.id(),
                });
                Some(next)
            }
            Err(e) => {
                self.emit_failed(account.id(), now_ms, format!("save calendars: {e}"));
                None
            }
        }
    }

    /// Drive the engine forever. Polls every `SYNC_INTERVAL_SECS`, or
    /// immediately when `force_sync()` is signalled. Re-enumerates the
    /// calendar lists every `CALENDARS_REFRESH_SECS`, and at once (then
    /// syncs) when `refresh_now()` is signalled.
    pub async fn run_forever(self, cfg: OAuthConfig, client: CalendarClient) {
        let force = Arc::clone(&self.force);
        let refresh = Arc::clone(&self.refresh);
        let mut event_tick = tokio::time::interval(Duration::from_secs(SYNC_INTERVAL_SECS));
        let mut calendars_tick = tokio::time::interval(Duration::from_secs(CALENDARS_REFRESH_SECS));
        event_tick.tick().await; // consume the immediate first tick
        calendars_tick.tick().await; // consume the immediate first tick

        // First run: refresh calendars now so later event ticks have a
        // list to iterate.
        self.refresh_calendars(&cfg, &client).await;
        loop {
            tokio::select! {
                _ = event_tick.tick() => self.run_tick(&cfg, &client).await,
                _ = calendars_tick.tick() => self.refresh_calendars(&cfg, &client).await,
                // Force triggers an immediate event tick ("Refresh" in
                // Settings, or a lagged subscriber asking for a replay).
                _ = force.notified() => self.run_tick(&cfg, &client).await,
                // A newly connected account: list its calendars, then sync.
                _ = refresh.notified() => {
                    self.refresh_calendars(&cfg, &client).await;
                    self.run_tick(&cfg, &client).await;
                }
            }
        }
    }
}

/// The stored list updated from a fresh `calendarList` response: known
/// calendars keep their local id, toggle and last sync time. Every
/// calendar names `slot` as its account.
fn merge_calendar_list(
    existing: &[bruhs_models::Calendar],
    fetched: &[super::client::RawCalendarListItem],
    slot: &AccountSlot,
) -> Vec<bruhs_models::Calendar> {
    let mut next: Vec<bruhs_models::Calendar> = fetched
        .iter()
        .map(|raw| {
            let prior = existing
                .iter()
                .find(|c| c.provider_id.as_deref() == Some(raw.id.as_str()));
            bruhs_models::Calendar {
                id: prior.map_or_else(
                    || bruhs_models::Uuid::new_v4().to_string(),
                    |p| p.id.clone(),
                ),
                source: bruhs_models::EventSource::Google,
                provider_id: Some(raw.id.clone()),
                name: raw
                    .summary_override
                    .clone()
                    .or_else(|| raw.summary.clone())
                    .unwrap_or_else(|| raw.id.clone()),
                color: raw
                    .background_color
                    .as_deref()
                    .and_then(bruhs_models::calendar_color_token)
                    .map(str::to_owned),
                sync_enabled: prior.map_or(raw.primary, |p| p.sync_enabled),
                primary: raw.primary,
                last_synced_at: prior.and_then(|p| p.last_synced_at),
                account: Some(slot.id().to_owned()),
            }
        })
        .collect();
    next.sort_by(|a, b| b.primary.cmp(&a.primary).then(a.name.cmp(&b.name)));
    next
}

fn build_request_for(
    provider_id: &str,
    listing: Listing<'_>,
    page_token: Option<String>,
) -> ListEventsRequest {
    match listing {
        Listing::Changes(token) => ListEventsRequest {
            calendar_id: provider_id.to_string(),
            sync_token: Some(token.to_string()),
            page_token,
            ..Default::default()
        },
        Listing::Window(window) => ListEventsRequest {
            calendar_id: provider_id.to_string(),
            time_min_rfc3339: Some(window.time_min.to_rfc3339()),
            time_max_rfc3339: Some(window.time_max.to_rfc3339()),
            page_token,
            ..Default::default()
        },
    }
}

#[cfg(test)]
mod tick_tests {
    use super::*;
    use crate::google_calendar::config::OAuthConfig;
    use bruhs_mock_http::matchers::{method, path, query_param, query_param_is_missing};
    use bruhs_mock_http::{Mock, MockServer, ResponseTemplate};
    use bruhs_models::{Calendar, EventSource};

    struct Fixture {
        dir: bruhs_os::temp::TempDir,
        server: MockServer,
        engine: SyncEngine,
        cfg: OAuthConfig,
        client: CalendarClient,
    }

    /// Engine with fresh in-memory tokens and a temp state directory; never
    /// touches the real keychain or `~/Library`.
    async fn fixture() -> Fixture {
        let dir = bruhs_os::temp::tempdir().unwrap();
        let tokens = TokenStore::in_memory();
        tokens
            .put(&TokenSet {
                access_token: "at-current".into(),
                refresh_token: "rt-current".into(),
                expires_at_ms: i64::MAX / 2,
                email: Some("test@example.com".into()),
                obtained_at_ms: 0,
                subject: None,
            })
            .await
            .unwrap();
        let server = MockServer::start().await;
        Fixture {
            engine: SyncEngine::new(tokens, CalendarFiles::at(dir.path())),
            cfg: OAuthConfig::for_test(&server.uri()),
            client: CalendarClient::with_base(server.uri()),
            server,
            dir,
        }
    }

    fn one_event_page(sync_token: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "items": [
                {
                    "id": "evt-1",
                    "status": "confirmed",
                    "summary": "Sync",
                    "start": { "dateTime": "2026-05-15T09:00:00Z" },
                    "end":   { "dateTime": "2026-05-15T10:00:00Z" }
                }
            ],
            "nextSyncToken": sync_token
        }))
    }

    fn drain(rx: &mut broadcast::Receiver<CalendarSyncEvent>) -> Vec<CalendarSyncEvent> {
        let mut out = Vec::new();
        while let Ok(event) = rx.try_recv() {
            out.push(event);
        }
        out
    }

    async fn stored_token(f: &Fixture) -> Option<String> {
        f.engine
            .files
            .load_cursor(PRIMARY_CALENDAR)
            .await
            .unwrap()
            .sync_token
    }

    #[tokio::test]
    async fn run_tick_emits_upserted_for_confirmed_items() {
        let f = fixture().await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .respond_with(one_event_page("tok-1"))
            .mount(&f.server)
            .await;

        let mut rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;

        let events = drain(&mut rx);
        assert!(matches!(
            events.as_slice(),
            [
                CalendarSyncEvent::SyncStarted { .. },
                CalendarSyncEvent::EventUpserted { .. },
                CalendarSyncEvent::SyncCompleted {
                    upserted: 1,
                    deleted: 0,
                    ..
                },
            ]
        ));
        assert_eq!(stored_token(&f).await.as_deref(), Some("tok-1"));
    }

    /// A paused account keeps its sign-in but is neither synced nor
    /// listed, and no stand-in sync time is announced for it.
    #[tokio::test]
    async fn a_paused_account_is_skipped() {
        let f = fixture().await;
        Mock::given(method("GET"))
            .respond_with(one_event_page("tok-1"))
            .expect(0)
            .mount(&f.server)
            .await;
        f.engine.files.set_paused(true).await.unwrap();

        let mut rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        f.engine.refresh_calendars(&f.cfg, &f.client).await;
        assert!(drain(&mut rx).is_empty());
        assert_eq!(stored_token(&f).await, None);
    }

    /// With nobody subscribed the fetched changes went nowhere, so the next
    /// tick must fetch them again instead of continuing past them.
    #[tokio::test]
    async fn sync_token_is_held_until_changes_are_delivered() {
        let f = fixture().await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .respond_with(one_event_page("tok-1"))
            .mount(&f.server)
            .await;

        f.engine.run_tick(&f.cfg, &f.client).await;
        assert_eq!(stored_token(&f).await, None);

        let mut rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        assert!(drain(&mut rx)
            .iter()
            .any(|e| matches!(e, CalendarSyncEvent::EventUpserted { .. })));
        assert_eq!(stored_token(&f).await.as_deref(), Some("tok-1"));
    }

    #[tokio::test]
    async fn force_full_sync_ignores_the_stored_token_once() {
        let f = fixture().await;
        f.engine
            .files
            .save_cursor(
                PRIMARY_CALENDAR,
                SyncCursor {
                    sync_token: Some("tok-old".into()),
                    last_synced_at_ms: Some(1),
                    window_listed_at_ms: None,
                },
            )
            .await
            .unwrap();
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param_is_missing("syncToken"))
            .respond_with(one_event_page("tok-full"))
            .expect(1)
            .mount(&f.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param("syncToken", "tok-full"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "items": [], "nextSyncToken": "tok-2" })),
            )
            .expect(1)
            .mount(&f.server)
            .await;

        let mut rx = f.engine.subscribe();
        f.engine.force_full_sync();
        f.engine.force.notified().await; // the permit force_full_sync left
        f.engine.run_tick(&f.cfg, &f.client).await;
        assert!(drain(&mut rx)
            .iter()
            .any(|e| matches!(e, CalendarSyncEvent::EventUpserted { .. })));
        assert_eq!(stored_token(&f).await.as_deref(), Some("tok-full"));

        // The next ordinary tick continues from the new token.
        f.engine.run_tick(&f.cfg, &f.client).await;
        assert_eq!(stored_token(&f).await.as_deref(), Some("tok-2"));
    }

    #[tokio::test]
    async fn undelivered_full_sync_is_retried() {
        let f = fixture().await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param_is_missing("syncToken"))
            .respond_with(one_event_page("tok-full"))
            .expect(2)
            .mount(&f.server)
            .await;

        f.engine.force_full_sync();
        f.engine.run_tick(&f.cfg, &f.client).await; // nobody listening
        assert!(f.engine.full_resync.load(Ordering::SeqCst));

        let _rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        assert!(!f.engine.full_resync.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn corrupt_calendar_list_fails_the_tick_without_syncing() {
        let f = fixture().await;
        let list_path = f.dir.path().join("calendars.json");
        std::fs::write(&list_path, b"[{ broken").unwrap();
        Mock::given(method("GET"))
            .respond_with(one_event_page("tok-1"))
            .expect(0)
            .mount(&f.server)
            .await;

        let mut rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        assert!(drain(&mut rx)
            .iter()
            .any(|e| matches!(e, CalendarSyncEvent::SyncFailed { message, .. } if message.contains("calendar list"))));
    }

    #[tokio::test]
    async fn refresh_keeps_toggles_and_never_overwrites_a_corrupt_list() {
        let f = fixture().await;
        Mock::given(method("GET"))
            .and(path("/users/me/calendarList"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "items": [
                    { "id": "me@example.com", "summary": "Me", "primary": true,
                      "backgroundColor": "#9fe1e7" },
                    { "id": "team@group.calendar.google.com", "summary": "Team",
                      "backgroundColor": "#616161" }
                ]
            })))
            .mount(&f.server)
            .await;
        let team_local = Calendar {
            id: "local-team".into(),
            source: EventSource::Google,
            provider_id: Some("team@group.calendar.google.com".into()),
            name: "Team".into(),
            color: None,
            sync_enabled: true,
            primary: false,
            last_synced_at: Some(7),
            account: None,
        };
        f.engine
            .files
            .merge_calendars(move |_| vec![team_local])
            .await
            .unwrap();

        f.engine.refresh_calendars(&f.cfg, &f.client).await;
        let list = f.engine.files.load_calendars().await.unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].primary && list[0].sync_enabled);
        assert_eq!(
            list[0].color.as_deref(),
            Some("blueberry"),
            "Google's color"
        );
        let team = list.iter().find(|c| c.id == "local-team").unwrap();
        assert_eq!(team.color, None, "a grey calendar draws neutral");
        assert!(team.sync_enabled, "user toggle must survive a refresh");
        assert_eq!(team.last_synced_at, Some(7));

        let list_path = f.dir.path().join("calendars.json");
        std::fs::write(&list_path, b"not json").unwrap();
        let mut rx = f.engine.subscribe();
        f.engine.refresh_calendars(&f.cfg, &f.client).await;
        assert_eq!(std::fs::read(&list_path).unwrap(), b"not json");
        assert!(drain(&mut rx)
            .iter()
            .any(|e| matches!(e, CalendarSyncEvent::SyncFailed { .. })));
    }

    /// A record the sync engine delivered is not a local edit. Its stamps
    /// must not be newer than the sync time the tick reports, or the next
    /// remote change to it is mistaken for a conflict with local intent.
    #[tokio::test]
    async fn synced_records_are_not_newer_than_the_sync_that_delivered_them() {
        let f = fixture().await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .respond_with(one_event_page("tok-1"))
            .mount(&f.server)
            .await;

        let mut rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        let events = drain(&mut rx);
        let synced = events
            .iter()
            .find_map(|e| match e {
                CalendarSyncEvent::EventUpserted { event } => Some(event.as_ref().clone()),
                _ => None,
            })
            .expect("an upsert");
        let completed_at = events
            .iter()
            .find_map(|e| match e {
                CalendarSyncEvent::SyncCompleted { at_ms, .. } => {
                    Some(EpochMs::saturating_from_f64(*at_ms).as_millis())
                }
                _ => None,
            })
            .expect("a completed sync");
        assert!(
            synced.updated_at <= completed_at,
            "{} > {completed_at}",
            synced.updated_at
        );
        assert!(synced.created_at <= completed_at);

        let mut remote = synced.clone();
        remote.start_at_ms += 3_600_000.0;
        assert!(
            !bruhs_models::should_defer_remote_event(&synced, &remote, Some(completed_at)),
            "an untouched synced event must take the remote change"
        );
    }

    /// A calendar that failed must leave the failure visible; a trailing
    /// SyncCompleted would clear the error and report a stale success.
    #[tokio::test]
    async fn a_failed_calendar_does_not_report_a_completed_sync() {
        let f = fixture().await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .respond_with(ResponseTemplate::new(503).set_body_string("backend unavailable"))
            .mount(&f.server)
            .await;

        let mut rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        let events = drain(&mut rx);
        assert!(events
            .iter()
            .any(|e| matches!(e, CalendarSyncEvent::SyncFailed { message, .. } if message.contains("503"))));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, CalendarSyncEvent::SyncCompleted { .. })),
            "{events:?}"
        );
        assert_eq!(stored_token(&f).await, None);
    }

    /// The provider boundary is read-only: a sync issues only GET requests
    /// to the Calendar API, never an insert, patch, update or delete.
    #[tokio::test]
    async fn a_sync_only_reads_from_the_provider() {
        let f = fixture().await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .respond_with(one_event_page("tok-1"))
            .mount(&f.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/users/me/calendarList"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "items": [{ "id": "primary", "summary": "Me", "primary": true }]
            })))
            .mount(&f.server)
            .await;

        let _rx = f.engine.subscribe();
        f.engine.refresh_calendars(&f.cfg, &f.client).await;
        f.engine.run_tick(&f.cfg, &f.client).await;
        f.engine.force_full_sync();
        f.engine.run_tick(&f.cfg, &f.client).await;
        let requests = f.server.received_requests().await.unwrap();
        assert!(requests.len() >= 3, "{}", requests.len());
        for request in requests {
            assert_eq!(request.method.as_str(), "GET", "{}", request.url);
        }
    }

    async fn save_token_cursor(f: &Fixture, window_listed_at_ms: Option<i64>) {
        f.engine
            .files
            .save_cursor(
                PRIMARY_CALENDAR,
                SyncCursor {
                    sync_token: Some("tok-old".into()),
                    last_synced_at_ms: Some(1),
                    window_listed_at_ms,
                },
            )
            .await
            .unwrap();
    }

    fn empty_changes(next: &str) -> ResponseTemplate {
        ResponseTemplate::new(200)
            .set_body_json(serde_json::json!({ "items": [], "nextSyncToken": next }))
    }

    async fn stored_cursor(f: &Fixture) -> SyncCursor {
        f.engine.files.load_cursor(PRIMARY_CALENDAR).await.unwrap()
    }

    /// CAL-12: a sync token only reports changes, so instances of an
    /// unchanged recurring series that slide into the window would never
    /// arrive. A day-old window is listed again, and the incremental token
    /// chain continues from the changes listing, not the window's token.
    #[tokio::test]
    async fn a_stale_window_is_listed_again_without_breaking_the_token_chain() {
        let f = fixture().await;
        let day_ms = 86_400_000;
        save_token_cursor(&f, Some(Timestamp::now().as_millis() - 2 * day_ms)).await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param("syncToken", "tok-old"))
            .respond_with(empty_changes("tok-2"))
            .expect(1)
            .mount(&f.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param_is_missing("syncToken"))
            .respond_with(one_event_page("tok-window"))
            .expect(1)
            .mount(&f.server)
            .await;

        let mut rx = f.engine.subscribe();
        let before = Timestamp::now().as_millis();
        f.engine.run_tick(&f.cfg, &f.client).await;
        let events = drain(&mut rx);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, CalendarSyncEvent::EventUpserted { .. })),
            "a day-old window was not listed again: {events:?}"
        );
        assert!(events
            .iter()
            .any(|e| matches!(e, CalendarSyncEvent::SyncCompleted { upserted: 1, .. })));
        let cursor = stored_cursor(&f).await;
        assert_eq!(cursor.sync_token.as_deref(), Some("tok-2"));
        assert!(cursor.window_listed_at_ms.is_some_and(|at| at >= before));

        // The window request covers the month grid ahead.
        let requests = f.server.received_requests().await.unwrap();
        let window = requests
            .iter()
            .find(|r| !r.url.query().unwrap_or_default().contains("syncToken"))
            .expect("a window request");
        let time_max = window
            .url
            .query_pairs()
            .find(|(k, _)| k == "timeMax")
            .map(|(_, v)| bruhs_time::Zoned::parse_rfc3339(&v).unwrap())
            .expect("timeMax");
        assert!(
            time_max.as_millis() >= before + (SYNC_WINDOW_FUTURE_DAYS - 1) * day_ms,
            "{time_max}"
        );
    }

    /// A window listed within the last day is not listed again.
    #[tokio::test]
    async fn a_fresh_window_continues_by_sync_token_only() {
        let f = fixture().await;
        let listed_at = Timestamp::now().as_millis() - 3_600_000;
        save_token_cursor(&f, Some(listed_at)).await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param("syncToken", "tok-old"))
            .respond_with(empty_changes("tok-2"))
            .expect(1)
            .mount(&f.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param_is_missing("syncToken"))
            .respond_with(one_event_page("tok-window"))
            .expect(0)
            .mount(&f.server)
            .await;

        let _rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        let cursor = stored_cursor(&f).await;
        assert_eq!(cursor.sync_token.as_deref(), Some("tok-2"));
        assert_eq!(cursor.window_listed_at_ms, Some(listed_at));
    }

    /// A cursor saved before the sliding window has no listing time, so the
    /// first tick after an upgrade lists the window once.
    #[tokio::test]
    async fn a_cursor_from_before_the_sliding_window_lists_the_window_once() {
        let f = fixture().await;
        let cursors = f.dir.path().join("cursors");
        save_token_cursor(&f, None).await;
        let files: Vec<_> = std::fs::read_dir(&cursors)
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert_eq!(files.len(), 1);
        // The shape written by older builds.
        std::fs::write(
            files[0].path(),
            r#"{ "sync_token": "tok-old", "last_synced_at_ms": 1 }"#,
        )
        .unwrap();
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param("syncToken", "tok-old"))
            .respond_with(empty_changes("tok-2"))
            .expect(1)
            .mount(&f.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param("syncToken", "tok-2"))
            .respond_with(empty_changes("tok-3"))
            .expect(1)
            .mount(&f.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param_is_missing("syncToken"))
            .respond_with(one_event_page("tok-window"))
            .expect(1)
            .mount(&f.server)
            .await;

        let _rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        f.engine.run_tick(&f.cfg, &f.client).await;
        assert_eq!(stored_cursor(&f).await.sync_token.as_deref(), Some("tok-3"));
        let window_requests = f
            .server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| !r.url.query().unwrap_or_default().contains("syncToken"))
            .count();
        assert_eq!(
            window_requests, 1,
            "a cursor from before the sliding window lists the window once"
        );
    }

    /// A window listing nobody heard is listed again on the next tick.
    #[tokio::test]
    async fn an_undelivered_window_listing_is_retried() {
        let f = fixture().await;
        save_token_cursor(&f, None).await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param("syncToken", "tok-old"))
            .respond_with(empty_changes("tok-old"))
            .mount(&f.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(query_param_is_missing("syncToken"))
            .respond_with(one_event_page("tok-window"))
            .expect(2)
            .mount(&f.server)
            .await;

        f.engine.run_tick(&f.cfg, &f.client).await; // nobody listening
        assert_eq!(stored_cursor(&f).await.window_listed_at_ms, None);
        let _rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        assert!(
            stored_cursor(&f).await.window_listed_at_ms.is_some(),
            "a delivered window listing records its time"
        );
    }

    const WORK: &str = "0123456789abcdef";

    /// Adds the registry account [`WORK`] with tokens `at-work`.
    async fn add_work_account(f: &Fixture) -> AccountStore {
        let work = f.engine.account(&AccountSlot::Account(WORK.into()));
        work.tokens
            .put(&TokenSet {
                access_token: "at-work".into(),
                refresh_token: "rt-work".into(),
                expires_at_ms: i64::MAX / 2,
                email: Some("work@example.com".into()),
                obtained_at_ms: 0,
                subject: Some("sub-work".into()),
            })
            .await
            .unwrap();
        f.engine
            .files
            .upsert_account(crate::google_calendar::accounts::AccountRecord {
                key: WORK.into(),
                subject: "sub-work".into(),
                email: Some("work@example.com".into()),
            })
            .await
            .unwrap();
        work
    }

    fn page_with(event_id: &str, sync_token: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "items": [{
                "id": event_id,
                "status": "confirmed",
                "summary": "Standup",
                "start": { "dateTime": "2026-05-15T09:00:00Z" },
                "end":   { "dateTime": "2026-05-15T10:00:00Z" }
            }],
            "nextSyncToken": sync_token
        }))
    }

    /// Two accounts each sync their own "primary" calendar with their own
    /// token; the same invitation in both arrives once per calendar, and
    /// neither account's cursor or list touches the other's.
    #[tokio::test]
    async fn two_accounts_sync_side_by_side_without_colliding() {
        use bruhs_mock_http::matchers::header;
        let f = fixture().await;
        let work = add_work_account(&f).await;
        let home = Calendar {
            id: "home-primary".into(),
            source: EventSource::Google,
            provider_id: Some("primary".into()),
            name: "Home".into(),
            color: None,
            sync_enabled: true,
            primary: true,
            last_synced_at: None,
            account: None,
        };
        f.engine
            .files
            .merge_calendars(move |_| vec![home])
            .await
            .unwrap();
        Mock::given(method("GET"))
            .and(path("/users/me/calendarList"))
            .and(header("authorization", "Bearer at-work"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "items": [{ "id": "primary", "summary": "Work", "primary": true }]
            })))
            .expect(1)
            .mount(&f.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(header("authorization", "Bearer at-current"))
            .respond_with(page_with("shared-invite", "tok-home"))
            .mount(&f.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .and(header("authorization", "Bearer at-work"))
            .respond_with(page_with("shared-invite", "tok-work"))
            .mount(&f.server)
            .await;

        let mut rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        let events = drain(&mut rx);

        let work_list = work.files.load_calendars().await.unwrap();
        assert_eq!(work_list.len(), 1);
        assert_eq!(work_list[0].account.as_deref(), Some(WORK));
        let work_calendar = work_list[0].id.clone();
        assert_ne!(work_calendar, "home-primary");

        let upserted: Vec<Option<String>> = events
            .iter()
            .filter_map(|e| match e {
                CalendarSyncEvent::EventUpserted { event } => Some(event.calendar_id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            upserted,
            vec![Some("home-primary".to_owned()), Some(work_calendar)],
            "{events:?}"
        );
        let completed: Vec<Option<&str>> = events
            .iter()
            .filter(|e| matches!(e, CalendarSyncEvent::SyncCompleted { .. }))
            .map(CalendarSyncEvent::account)
            .collect();
        assert_eq!(completed, vec![Some("default"), Some(WORK)]);
        assert!(events.iter().any(|e| matches!(
            e,
            CalendarSyncEvent::CalendarsRefreshed { account: Some(a), .. } if a == WORK
        )));

        assert_eq!(stored_token(&f).await.as_deref(), Some("tok-home"));
        assert_eq!(
            work.files
                .load_cursor(PRIMARY_CALENDAR)
                .await
                .unwrap()
                .sync_token
                .as_deref(),
            Some("tok-work")
        );
    }

    /// A delete names the calendar it came from.
    #[tokio::test]
    async fn a_delete_names_its_calendar() {
        let f = fixture().await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "items": [{ "id": "gone", "status": "cancelled" }],
                "nextSyncToken": "tok-1"
            })))
            .mount(&f.server)
            .await;
        let mut rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        assert!(drain(&mut rx).contains(&CalendarSyncEvent::EventDeleted {
            google_event_id: "gone".into(),
            calendar_id: Some(PRIMARY_CALENDAR.into()),
        }));
    }

    /// A registry account whose keychain item is gone reports its own
    /// failure; the legacy account still completes.
    #[tokio::test]
    async fn one_accounts_missing_sign_in_does_not_stop_the_other() {
        let f = fixture().await;
        let work = add_work_account(&f).await;
        work.tokens.delete().await.unwrap();
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .respond_with(one_event_page("tok-1"))
            .mount(&f.server)
            .await;
        let mut rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        let events = drain(&mut rx);
        assert!(events.iter().any(|e| matches!(
            e,
            CalendarSyncEvent::SyncFailed { account: Some(a), .. } if a == WORK
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            CalendarSyncEvent::SyncCompleted { account: Some(a), .. } if a == "default"
        )));
    }

    /// Only a registry account, no legacy tokens: it syncs alone.
    #[tokio::test]
    async fn a_registry_account_syncs_without_a_legacy_account() {
        let f = fixture().await;
        f.engine.tokens.delete().await.unwrap();
        let _work = add_work_account(&f).await;
        Mock::given(method("GET"))
            .and(path("/users/me/calendarList"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "items": [{ "id": "primary", "summary": "Work", "primary": true }]
            })))
            .mount(&f.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/calendars/primary/events"))
            .respond_with(one_event_page("tok-1"))
            .mount(&f.server)
            .await;
        let mut rx = f.engine.subscribe();
        f.engine.run_tick(&f.cfg, &f.client).await;
        let events = drain(&mut rx);
        let accounts: Vec<Option<&str>> = events
            .iter()
            .filter(|e| e.is_status())
            .map(CalendarSyncEvent::account)
            .collect();
        assert_eq!(accounts, vec![Some(WORK), Some(WORK)], "{events:?}");
    }

    #[tokio::test]
    async fn without_tokens_a_tick_completes_quietly() {
        let dir = bruhs_os::temp::tempdir().unwrap();
        let server = MockServer::start().await;
        let engine = SyncEngine::new(TokenStore::in_memory(), CalendarFiles::at(dir.path()));
        let mut rx = engine.subscribe();
        engine
            .run_tick(
                &OAuthConfig::for_test(&server.uri()),
                &CalendarClient::with_base(server.uri()),
            )
            .await;
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [
                CalendarSyncEvent::SyncStarted { .. },
                CalendarSyncEvent::SyncCompleted { upserted: 0, .. }
            ]
        ));
        assert!(server.received_requests().await.unwrap().is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bruhs_models::CalendarSyncEvent;

    fn engine() -> SyncEngine {
        SyncEngine::new(
            TokenStore::in_memory(),
            CalendarFiles::at(std::env::temp_dir().join("bruhs-unused")),
        )
    }

    #[tokio::test]
    async fn subscribe_then_emit_receives() {
        let engine = engine();
        let mut rx = engine.subscribe();
        assert!(engine.emit(CalendarSyncEvent::SyncStarted {
            at_ms: 1.0,
            account: None,
        }));
        let got = rx.recv().await.unwrap();
        assert!(matches!(got, CalendarSyncEvent::SyncStarted { .. }));
    }

    #[tokio::test]
    async fn emit_with_no_subscribers_reports_undelivered() {
        let engine = engine();
        assert!(!engine.emit(CalendarSyncEvent::Disconnected { account: None }));
    }

    #[tokio::test]
    async fn force_sync_signals_handle() {
        let engine = engine();
        engine.force_sync();
        engine.force.notified().await;
    }
}
