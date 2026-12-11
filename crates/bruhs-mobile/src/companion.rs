use bruhs_device::DeviceStore;
use bruhs_mobile_client::{
    client::{pair_desktop, HostClient, TextSource},
    delivery::{self, Recovery},
    host::{origin_of, parse_pairing, Authority, Host, Pairing},
    transport::HttpsTransport,
    vault::{Drafts, QueuedPrompt, ThreadWorkspace, Vault},
    ClientResult, Failure, FailureKind,
};
use bruhs_models::{mobile::*, Uuid};
use bruhs_ui::{
    banner::{banner, BannerTone},
    button::{web_button, ButtonState, WebButtonSize, WebButtonVariant},
    checkbox::{Checkbox, ChoiceKind},
    empty_state::EmptyState,
    input::InputEvent,
    page_header::page_title,
    press::Pressable,
    text_field::TextField,
    theme,
};
use gpui::{prelude::*, *};
use std::{
    future::Future,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::runtime::Runtime;

mod composer;
mod directory;
mod links;
mod media;
mod question;
mod render;
use question::QuestionForm;
mod tasks;
use bruhs_mobile_client::vault::UncertainTask;
use bruhs_models::ids::ThreadId;
const DEVELOPMENT: bool = cfg!(debug_assertions);

#[derive(Clone)]
enum Source {
    Diff,
    Message(usize, String),
    QuestionLink(String, MobileQuestion),
}
struct Reader {
    source: Source,
    page: MobileTextPage,
    previous: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConnectionPage {
    Home,
    Pair,
    Paste,
    Task,
}

pub struct Companion {
    runtime: Runtime,
    speech: media::Speech,
    transport: ClientResult<HttpsTransport>,
    vault: Vault<DeviceStore>,
    hosts: Vec<Host>,
    selected: Option<Host>,
    pairing: Option<Pairing>,
    linked: Option<links::Linked>,
    access: bool,
    connection_page: ConnectionPage,
    brand_mark: Option<std::sync::Arc<RenderImage>>,
    address: TextField,
    token: TextField,
    draft: TextField,
    drafts: Drafts,
    session: Option<MobileSessionInfo>,
    threads: Vec<MobileThread>,
    search: TextField,
    repository: TextField,
    creating: bool,
    thread_limit: usize,
    active_only: bool,
    catalog_at: Option<std::time::Instant>,
    workspace: ThreadWorkspace,
    prompt_access_until: Option<i64>,
    thread: Option<MobileThreadSnapshot>,
    text: Option<Reader>,
    question: Option<QuestionForm>,
    tasks: Option<bruhs_mobile_client::tasks::TaskSnapshot>,
    task_id: Option<ThreadId>,
    task_form: Option<tasks::TaskForm>,
    task_pending: Option<UncertainTask>,
    task_checked: bool,
    pending: Option<MobileCommand>,
    online: bool,
    expired: bool,
    status: Option<(BannerTone, String)>,
    operation: Option<tokio::task::AbortHandle>,
    generation: u64,
    foreground: bool,
    _subscriptions: Vec<Subscription>,
}
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(i64::MAX)
}
impl Companion {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let mut vault = Vault::new(DeviceStore, DEVELOPMENT);
        let (hosts, last_host, status) =
            match vault.cleanup_removed().and_then(|()| vault.launch_hosts()) {
                Ok((hosts, last)) => (hosts, last, None),
                Err(e) => (Vec::new(), None, Some((BannerTone::Error, e.to_string()))),
            };
        let address = TextField::new(false, window, cx);
        address.set_placeholder("Paste pairing link", window, cx);
        let address_changed = address.subscribe(cx, |_: &mut Self, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let search = TextField::new(false, window, cx);
        search.set_placeholder("Search threads or projects", window, cx);
        let search_changed = search.subscribe(cx, |this: &mut Self, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.thread_limit = PAGE_SIZE;
                cx.notify();
            }
        });
        let repository = TextField::new(false, window, cx);
        repository.set_placeholder("owner/repository (optional)", window, cx);
        let token = TextField::new(false, window, cx);
        token.set_placeholder("Task host token", window, cx);
        if let TextField::Line(field) = &token {
            field.update(cx, |state, cx| state.set_masked(true, window, cx));
        }
        let draft = TextField::new(true, window, cx);
        draft.set_placeholder("Write a prompt", window, cx);
        let changed = draft.subscribe(cx, |this: &mut Self, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.save_draft(cx);
                cx.notify();
            }
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            this.foreground = window.is_window_active();
            this.speech.foreground(this.foreground);
            if !this.foreground {
                this.cancel();
                this.online = false;
            } else {
                this.refresh(window, cx);
            }
            cx.notify();
        });
        cx.spawn(async move |view, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(REFRESH_MS))
                .await;
            if view
                .update_in(cx, |this, window, cx| this.refresh(window, cx))
                .is_err()
            {
                break;
            }
        })
        .detach();
        let icon_size = size(px(56.), px(56.)).to_device_pixels(window.scale_factor());
        let renderer = cx.svg_renderer();
        let brand_mark = renderer
            .parse_svg(include_bytes!("../../bruhs-desktop/assets/bruhs.svg"))
            .and_then(|svg| renderer.render_parsed(&svg, SvgSize::ExactSize(icon_size)))
            .ok();
        let resume = hosts
            .iter()
            .find(|host| Some(host.id) == last_host)
            .cloned();
        let mut companion = Self {
            speech: media::Speech::new(),
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("mobile I/O runtime"),
            transport: HttpsTransport::new(),
            vault,
            hosts,
            selected: None,
            pairing: None,
            linked: None,
            access: false,
            connection_page: ConnectionPage::Home,
            brand_mark,
            address,
            token,
            draft,
            drafts: Drafts::new(),
            session: None,
            threads: vec![],
            search,
            repository,
            creating: false,
            thread_limit: PAGE_SIZE,
            active_only: false,
            catalog_at: None,
            workspace: ThreadWorkspace::default(),
            prompt_access_until: None,
            thread: None,
            text: None,
            question: None,
            tasks: None,
            task_id: None,
            task_form: None,
            task_pending: None,
            task_checked: false,
            pending: None,
            online: false,
            expired: false,
            status,
            operation: None,
            generation: 0,
            foreground: true,
            _subscriptions: vec![changed, address_changed, search_changed, activation],
        };
        if resume.is_some() {
            companion.select(resume, window, cx);
        }
        companion
    }
    pub fn open_link(&mut self, url: &str, w: &mut Window, cx: &mut Context<'_, Self>) {
        if url.starts_with("bruhs://pair") {
            match parse_pairing(url, DEVELOPMENT) {
                Ok(pairing) => {
                    self.select(None, w, cx);
                    self.pairing = Some(pairing);
                }
                Err(error) => self.status = Some((BannerTone::Error, error.message)),
            }
        } else {
            match bruhs_models::logic::app_link::parse_prompt_link(url) {
                Ok(Some(link)) => {
                    self.cancel();
                    self.speech.cancel();
                    self.thread = None;
                    self.text = None;
                    self.linked = Some(links::Linked::new(link));
                    self.status = None;
                }
                Err(error) => self.status = Some((BannerTone::Error, error.to_string())),
                Ok(None) => {}
            }
        }
        cx.notify();
    }
    fn cancel(&mut self) {
        self.generation += 1;
        if let Some(task) = self.operation.take() {
            task.abort();
        }
    }
    fn run<R: Send + 'static>(
        &mut self,
        cx: &mut Context<'_, Self>,
        work: impl Future<Output = ClientResult<R>> + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Window, &mut Context<'_, Self>) + 'static,
    ) {
        if self.operation.is_some() || !self.foreground {
            return;
        }
        let generation = self.generation;
        let job = self.runtime.spawn(work);
        self.operation = Some(job.abort_handle());
        cx.spawn(async move |this, cx| {
            let result = job.await.unwrap_or_else(|_| {
                Err(Failure::new(
                    FailureKind::Network,
                    "The request was interrupted.",
                ))
            });
            let _ = this.update_in(cx, |this, w, cx| {
                if generation != this.generation {
                    return;
                }
                this.operation = None;
                match result {
                    Ok(v) => done(this, v, w, cx),
                    Err(e) => {
                        this.request_failed(e, w, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn request_failed(&mut self, error: Failure, w: &mut Window, cx: &mut Context<'_, Self>) {
        self.online = false;
        self.session = None;
        if error.kind == FailureKind::Unauthorized {
            if let Some(host) = self.selected.clone() {
                let cleared = self
                    .vault
                    .save_drafts(&host, &Drafts::new())
                    .and_then(|()| {
                        if host.authority == Authority::Desktop {
                            self.vault
                                .save_workspace(&host, &ThreadWorkspace::default())?;
                            self.vault.save_pending(&host, None)?;
                        }
                        Ok(())
                    });
                self.select(None, w, cx);
                self.selected = Some(host);
                self.expired = true;
                self.access = true;
                if let Err(storage) = cleared {
                    self.status = Some((
                        BannerTone::Error,
                        format!("{} {}", error.message, storage.message),
                    ));
                    return;
                }
            }
        }
        self.status = Some((BannerTone::Error, error.message));
    }
    fn client(&mut self) -> Option<HostClient<HttpsTransport>> {
        let transport = match &self.transport {
            Ok(t) => t.clone(),
            Err(e) => {
                self.status = Some((BannerTone::Error, e.to_string()));
                return None;
            }
        };
        HostClient::new(self.selected.clone()?, transport, DEVELOPMENT).ok()
    }
    fn review(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match parse_pairing(&self.address.value(cx), DEVELOPMENT) {
            Ok(p) => {
                self.pairing = Some(p);
                self.status = None;
                self.address.set_value("", window, cx);
            }
            Err(e) => self.status = Some((BannerTone::Error, e.message)),
        }
        cx.notify();
    }
    fn pair(&mut self, cx: &mut Context<'_, Self>) {
        let Ok(transport) = &self.transport else {
            self.status = Some((
                BannerTone::Error,
                "Device trust settings are unavailable.".into(),
            ));
            return;
        };
        let transport = transport.clone();
        let Some(p) = self.pairing.take() else { return };
        self.run(
            cx,
            async move {
                let r = pair_desktop(&transport, &p, "Bruhs mobile", DEVELOPMENT).await?;
                Ok(Host {
                    id: r.device.id,
                    name: p.origin.clone(),
                    origin: p.origin,
                    authority: Authority::Desktop,
                    token: r.token,
                    expires_at_ms: Some(r.device.expires_at_ms),
                })
            },
            Self::save_host,
        );
    }
    fn add_tasks(&mut self, cx: &mut Context<'_, Self>) {
        let outcome = origin_of(&self.address.value(cx), DEVELOPMENT).and_then(|origin| {
            let h = Host {
                id: Uuid::new_v4(),
                name: origin.clone(),
                origin,
                authority: Authority::Tasks,
                token: self.token.value(cx).to_string(),
                expires_at_ms: None,
            };
            let t = self
                .transport
                .as_ref()
                .map_err(|e| Failure::new(e.kind, &e.message))?
                .clone();
            Ok((HostClient::new(h.clone(), t, DEVELOPMENT)?, h))
        });
        match outcome {
            Ok((client, h)) => self.run(
                cx,
                async move {
                    client.tasks().await?;
                    Ok(h)
                },
                Self::save_host,
            ),
            Err(e) => {
                self.status = Some((BannerTone::Error, e.message));
                cx.notify();
            }
        }
    }
    fn save_host(&mut self, h: Host, w: &mut Window, cx: &mut Context<'_, Self>) {
        match self.vault.save_host(&h) {
            Ok(()) => {
                self.hosts.retain(|v| v.id != h.id);
                self.hosts.push(h.clone());
                self.address.set_value("", w, cx);
                self.token.set_value("", w, cx);
                self.select(Some(h), w, cx);
            }
            Err(e) => self.status = Some((BannerTone::Error, e.message)),
        }
    }
    fn select(&mut self, h: Option<Host>, w: &mut Window, cx: &mut Context<'_, Self>) {
        self.cancel();
        self.speech.cancel();
        self.selected = None;
        self.expired = false;
        self.access = false;
        if let Some(link) = &mut self.linked {
            link.reset_host();
        }
        self.thread = None;
        self.question = None;
        self.text = None;
        self.session = None;
        self.pending = None;
        self.tasks = None;
        self.task_id = None;
        self.task_form = None;
        self.task_pending = None;
        self.task_checked = false;
        self.threads.clear();
        self.active_only = false;
        self.search.set_value("", w, cx);
        self.repository.set_value("", w, cx);
        self.creating = false;
        self.thread_limit = PAGE_SIZE;
        self.catalog_at = None;
        self.workspace = ThreadWorkspace::default();
        self.prompt_access_until = None;
        self.drafts.clear();
        self.online = false;
        self.status = None;
        self.connection_page = ConnectionPage::Home;
        self.pairing = None;
        self.draft.set_value("", w, cx);
        self.token.set_value("", w, cx);
        self.address.set_value("", w, cx);
        self.address.set_placeholder("Paste pairing link", w, cx);
        if let Some(h) = h {
            let records = self.vault.drafts(&h).and_then(|drafts| {
                let pending = if h.authority == Authority::Desktop {
                    self.vault.pending(&h)?
                } else {
                    None
                };
                let marker = if h.authority == Authority::Tasks {
                    self.vault.task_pending(&h)?
                } else {
                    None
                };
                let workspace = if h.authority == Authority::Desktop {
                    self.vault.workspace(&h)?
                } else {
                    ThreadWorkspace::default()
                };
                Ok((drafts, pending, marker, workspace))
            });
            match records {
                Ok((d, p, marker, workspace)) => {
                    self.workspace = workspace;
                    if let Err(error) = self.vault.remember_host(&h) {
                        self.status = Some((BannerTone::Error, error.message));
                    }
                    self.task_pending = marker;
                    self.selected = Some(h);
                    self.drafts = d;
                    self.pending = p;
                    self.refresh(w, cx);
                }
                Err(e) => self.status = Some((BannerTone::Error, e.message)),
            }
        }
        cx.notify();
    }
    fn refresh(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.operation.is_some() || !self.foreground || self.expired {
            return;
        }
        let Some(client) = self.client() else { return };
        if client.host().authority == Authority::Tasks {
            self.run(cx, async move { client.tasks().await }, |this, t, _, _| {
                this.tasks = Some(t);
                this.task_checked = this.task_pending.is_some();
                this.online = true;
            });
            return;
        }
        let thread = self.thread.as_ref().map(|s| s.thread.id.clone());
        let reading = self.text.is_some();
        let read_catalog = self
            .catalog_at
            .is_none_or(|last| last.elapsed() >= Duration::from_secs(8));
        let linked = self.linked.as_ref().and_then(links::Linked::poll_id);
        self.run(
            cx,
            async move {
                let session = client.session().await?;
                if session.device.revoked || session.device.expires_at_ms <= now_ms() {
                    return Err(Failure::new(
                        FailureKind::Unauthorized,
                        "This pairing has expired or been revoked. Pair again.",
                    ));
                }
                let (page, snapshot) = if reading {
                    (None, None)
                } else if let Some(id) = thread {
                    (None, Some(client.thread(&id, None).await?))
                } else if read_catalog {
                    (Some(client.thread_catalog().await?), None)
                } else {
                    (None, None)
                };
                let link = if let Some(id) = linked {
                    Some(client.linked_draft(id).await?)
                } else {
                    None
                };
                Ok((session, page, snapshot, link))
            },
            |this, (session, page, snapshot, link), w, cx| {
                if !this.online && this.pending.is_none() {
                    this.status = None;
                }
                if let (Some(_), Recovery::Receipt(r)) = (
                    &this.pending,
                    delivery::recover_delivery(this.pending.as_ref(), &session),
                ) {
                    let receipt = r.clone();
                    this.receipt(receipt, w, cx);
                }
                let created = this.linked.as_mut().zip(link).and_then(|(view, link)| {
                    view.state = Some(link.state);
                    view.new_thread_ready()
                });
                if this
                    .text
                    .as_ref()
                    .is_some_and(|r| matches!(r.source, Source::Diff | Source::QuestionLink(..)))
                    && !session.device.scopes.contains(&MobileScope::Diff)
                {
                    this.text = None;
                    this.status = Some((
                        BannerTone::Warning,
                        "Project preview access ended on the computer.".into(),
                    ));
                }
                this.prompt_access_until = session
                    .device
                    .scopes
                    .contains(&MobileScope::Prompt)
                    .then_some(session.device.expires_at_ms);
                this.session = Some(session);
                this.online = true;
                if let Some(page) = page {
                    this.threads = page;
                    this.catalog_at = Some(std::time::Instant::now());
                }
                if let Some(mut snapshot) = snapshot {
                    if let Some(old) = &this.thread {
                        let first = snapshot.messages.first().map(|m| m.index);
                        if let Some(first) = first {
                            let mut earlier: Vec<_> = old
                                .messages
                                .iter()
                                .filter(|m| m.index < first)
                                .cloned()
                                .collect();
                            if !earlier.is_empty() {
                                earlier.append(&mut snapshot.messages);
                                snapshot.messages = earlier;
                                snapshot.next_before = old.next_before;
                            }
                        }
                    }
                    this.thread = Some(snapshot);
                }
                if let Some(id) = created {
                    this.open_thread(id, w, cx);
                } else {
                    this.deliver_queued(cx);
                }
            },
        );
    }
    fn open_thread(&mut self, id: String, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.cancel();
        let Some(c) = self.client() else { return };
        self.run(
            cx,
            async move { c.thread(&id, None).await },
            |this, s, w, cx| {
                this.draft.set_value(
                    this.drafts.get(&s.thread.id).cloned().unwrap_or_default(),
                    w,
                    cx,
                );
                this.thread = Some(s);
                this.linked = None;
                this.status = None;
            },
        );
    }
    fn save_draft(&mut self, cx: &App) {
        let key = self
            .thread
            .as_ref()
            .map(|s| s.thread.id.as_str())
            .or_else(|| self.task_id.as_ref().map(ThreadId::as_str));
        if let (Some(key), Some(h)) = (key, &self.selected) {
            let text = self.draft.value(cx);
            if text.is_empty() {
                self.drafts.remove(key);
            } else {
                self.drafts.insert(key.into(), text.to_string());
            }
            if let Err(e) = self.vault.save_drafts(h, &self.drafts) {
                self.status = Some((BannerTone::Error, e.message));
            }
        }
    }
    fn allowed(&self, scope: MobileScope) -> bool {
        self.foreground
            && self.selected.as_ref().is_some_and(|h| {
                delivery::can_mutate(
                    h,
                    self.online,
                    self.pending.as_ref(),
                    self.session.as_ref(),
                    scope,
                    now_ms(),
                )
            })
    }
    fn send(&mut self, action: MobileAction, cx: &mut Context<'_, Self>) {
        self.send_with_id(Uuid::new_v4(), action, cx);
    }
    fn send_with_id(&mut self, id: Uuid, action: MobileAction, cx: &mut Context<'_, Self>) {
        if !self.allowed(action.scope()) {
            return;
        }
        self.cancel();
        let (Some(h), Some(session)) = (&self.selected, &self.session) else {
            return;
        };
        let cmd = MobileCommand {
            id,
            sequence: session.next_sequence,
            action,
        };
        match self.vault.save_pending(h, Some(&cmd)) {
            Ok(()) => {
                self.pending = Some(cmd.clone());
                self.post(cmd, cx);
            }
            Err(e) => {
                self.status = Some((BannerTone::Error, e.message));
                cx.notify();
            }
        }
    }
    fn post(&mut self, cmd: MobileCommand, cx: &mut Context<'_, Self>) {
        let Some(c) = self.client() else { return };
        self.session = None;
        self.run(
            cx,
            async move { c.command(&cmd).await },
            |this, receipt, w, cx| {
                this.receipt(receipt, w, cx);
                this.refresh(w, cx);
            },
        );
    }
    fn receipt(&mut self, r: MobileCommandReceipt, w: &mut Window, cx: &mut Context<'_, Self>) {
        let (Some(h), Some(cmd)) = (&self.selected, &self.pending) else {
            return;
        };
        if cmd.id != r.id || cmd.sequence != r.sequence {
            return;
        }
        self.status = Some((
            match &r.outcome {
                MobileCommandOutcome::Pending => BannerTone::Info,
                MobileCommandOutcome::Accepted { .. } => BannerTone::Success,
                MobileCommandOutcome::Unconfirmed => BannerTone::Warning,
                MobileCommandOutcome::Rejected { .. } => BannerTone::Error,
            },
            delivery::delivery_status(&r).into(),
        ));
        if matches!(r.outcome, MobileCommandOutcome::Pending) {
            return;
        }
        if let Some(link) = &mut self.linked {
            link.receipt(cmd, &r);
        }
        if let MobileAction::Prompt { thread_id, text } = &cmd.action {
            if matches!(r.outcome, MobileCommandOutcome::Accepted { .. })
                && self
                    .drafts
                    .get(thread_id)
                    .is_some_and(|current| current.trim() == text)
            {
                let mut drafts = self.drafts.clone();
                drafts.remove(thread_id);
                if let Err(e) = self.vault.save_drafts(h, &drafts) {
                    self.status = Some((BannerTone::Error, e.message));
                    return;
                }
                self.drafts = drafts;
                if self
                    .thread
                    .as_ref()
                    .is_some_and(|s| &s.thread.id == thread_id)
                {
                    self.draft.set_value("", w, cx);
                }
            }
        }
        if self.workspace.outbox.iter().any(|q| q.id == cmd.id) {
            let mut workspace = self.workspace.clone();
            if matches!(r.outcome, MobileCommandOutcome::Accepted { .. }) {
                workspace.outbox.retain(|q| q.id != cmd.id);
            } else if let Some(q) = workspace.outbox.iter_mut().find(|q| q.id == cmd.id) {
                q.issue = Some(delivery::delivery_status(&r).into());
            }
            if let Err(e) = self.vault.save_workspace(h, &workspace) {
                self.status = Some((BannerTone::Error, e.message));
                return;
            }
            self.workspace = workspace;
        }
        if let Err(e) = self.vault.save_pending(h, None) {
            self.status = Some((BannerTone::Error, e.message));
            return;
        }
        self.pending = None;
        if let Some(s) = &mut self.session {
            s.next_sequence = s.next_sequence.max(r.sequence.saturating_add(1));
            s.last_command = Some(r);
        }
    }
}
