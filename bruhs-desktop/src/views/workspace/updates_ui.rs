//! Update checks on the desktop (web `updates.rs` + `components/updates.rs`):
//! the sidebar update pills, the update confirmation and
//! Settings → Updates. Checks and updates run in process through `bruhs_core::updates`.

mod combined;

use super::*;
use crate::app_state::spawn_tokio;
use bruhs_core::agent_extensions::registry::updates as registry;
use bruhs_core::updates::{
    release::{self, StageProgress, UpdatePackage},
    BuildInfo, UpdateChecker,
};
use bruhs_models::agent::AgentProvider;
use bruhs_models::time::EpochMs;
use bruhs_models::updates::{
    provider_cli_label, running_label, sidebar_label, AppUpdateState, ProviderRun, ProviderUpdate,
    ProviderUpdateState, ReleaseUpdate, UpdatesReport, POLL_INTERVAL_MS,
    PROVIDER_UPDATE_SESSION_NOTE, RUN_POLL_INTERVAL_MS, SUCCESS_VISIBLE_MS,
};
use bruhs_ui::dialog::DIALOG_EDGE_GAP_PX;
use bruhs_ui::press::{focusable_control, on_press_view, Interactivity};
use bruhs_ui::zoom::px;
use combined::CombinedRun;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub(super) enum UpdateRow<'a> {
    Confirmation,
    About(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum UpdateChoice {
    Bruhs,
    Provider(AgentProvider),
    Registry(String),
    Peer(bruhs_models::Uuid, AgentProvider),
}

impl UpdateChoice {
    fn selected(&self, toggled: &HashSet<Self>) -> bool {
        // Providers start checked. Restarting Bruhs requires an explicit check.
        matches!(self, Self::Bruhs) == toggled.contains(self)
    }
}

const RESTART_CONFIRM_LABEL: &str = "Restart to update";
const UPDATE_PROVIDER_LIST_RADIUS_PX: f32 = 8.0;
const UPDATE_STACKED_BUTTON_HEIGHT_PX: f32 = 36.0;
const UPDATE_BUTTON_GAP_PX: f32 = 8.0;

/// Background download and restart state for a packaged build.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum AppInstall {
    Idle,
    Staging {
        version: String,
        progress: StageProgress,
    },
    /// Verified and unpacked beside the app; restart swaps it in.
    Ready {
        version: String,
        staged: std::path::PathBuf,
        restart_error: Option<String>,
    },
    PackageSaved {
        version: String,
        path: PathBuf,
    },
    /// Retried after [`APP_RETRY_AFTER`] (or on the next launch).
    Failed {
        version: String,
        error: String,
        at: std::time::Instant,
    },
}

enum AppDownloadTarget {
    Bundle(PathBuf),
    Package(UpdatePackage, PathBuf),
}

impl AppInstall {
    fn failed_restart(failure: &release::FailedRestart) -> Self {
        Self::Failed {
            version: failure.version.clone(),
            error: failure.message.clone(),
            at: std::time::Instant::now(),
        }
    }

    fn progress_label(&self) -> Option<String> {
        let Self::Staging { version, progress } = self else {
            return None;
        };
        Some(match progress {
            StageProgress::Downloading(Some(percent)) => {
                format!("Downloading v{version} ({percent}%)")
            }
            StageProgress::Downloading(None) => format!("Downloading v{version}…"),
            StageProgress::Verifying => format!("Verifying v{version}…"),
        })
    }
}

/// How long a failed app update waits before the next check tries again.
const APP_RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// The sidebar's provider pill (web `SidebarRuns`).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum SidebarRuns {
    None,
    Active(Vec<ProviderRun>),
    Finished(ProviderRun),
}

pub(super) use bruhs_core::updates::release::UpdateTrack;

pub(super) struct DesktopUpdates {
    pub track: UpdateTrack,
    checker: UpdateChecker,
    pub(super) bundle: Option<std::path::PathBuf>,
    pub(super) package: Option<UpdatePackage>,
    pub(super) translated: bool,
    pub report: Option<UpdatesReport>,
    registry: Vec<registry::Installed>,
    registry_notice: Option<String>,
    registry_errors: HashMap<String, String>,
    registry_busy: HashSet<String>,
    pub(super) registry_revision: u64,
    pub checking: bool,
    /// Why the last check failed.
    /// Why the last update did not start; kept until the next start or
    /// Check now (web `start_error`).
    pub start_error: Option<String>,
    /// Runs dismissed from the sidebar during this session.
    pub dismissed: HashSet<u64>,
    /// This app's own update, when it is a packaged release.
    pub install: AppInstall,
    last_restart_failure: Option<release::FailedRestart>,
    starting: HashSet<AgentProvider>,
    combined: Option<CombinedRun>,
    combined_timer: Option<Task<()>>,
    /// Runs that finished before this window opened stay out of the sidebar.
    loaded_at: EpochMs,
    /// The copy button that shows its check, like web's.
    pub copied: crate::views::copy_feedback::CopyFeedback,
    _poll: Option<Task<()>>,
}

impl DesktopUpdates {
    pub(super) fn new(track: UpdateTrack, cx: &mut Context<'_, Self>) -> Self {
        let bundle = release::current_app_bundle();
        let last_restart_failure = bundle
            .as_deref()
            .and_then(combined::install_record_path)
            .and_then(|path| release::FailedRestart::read(&path, env!("BRUHS_RELEASE_VERSION")));
        let install = last_restart_failure
            .as_ref()
            .map_or(AppInstall::Idle, AppInstall::failed_restart);
        let mut this = Self {
            bundle,
            last_restart_failure,
            package: UpdatePackage::current(),
            translated: bruhs_core::updates::release::running_under_rosetta(),
            checker: UpdateChecker::new(
                BuildInfo::new(
                    env!("BRUHS_BUILD_COMMIT"),
                    env!("BRUHS_REPO_ROOT"),
                    "cargo run --release -p bruhs-desktop",
                )
                .with_release(env!("BRUHS_RELEASE_VERSION")),
            ),
            track,
            report: None,
            checking: false,
            registry: Vec::new(),
            registry_notice: None,
            registry_errors: HashMap::new(),
            registry_busy: HashSet::new(),
            registry_revision: 0,
            start_error: None,
            dismissed: HashSet::new(),
            install,
            starting: HashSet::new(),
            combined: None,
            combined_timer: None,
            loaded_at: EpochMs::now(),
            copied: Default::default(),
            _poll: None,
        };
        // Tests drive checks by hand; a real check spawns CLIs and dials out.
        if cfg!(not(test)) {
            #[cfg(feature = "native-performance")]
            if crate::native_performance::block_service(
                cx,
                crate::native_performance::Service::Updates,
            ) {
                return this;
            }
            this.start_polling(cx);
        }
        this
    }

    /// Check on open and every five minutes; every second while a run is
    /// active or a success is on screen (it leaves after three seconds).
    fn start_polling(&mut self, cx: &mut Context<'_, Self>) {
        let tick = std::time::Duration::from_millis(u64::from(RUN_POLL_INTERVAL_MS));
        let every = POLL_INTERVAL_MS / RUN_POLL_INTERVAL_MS;
        self._poll = Some(cx.spawn(async move |this, cx| {
            let mut ticks: u32 = 0;
            loop {
                let Ok(()) = this.update(cx, |this, cx| {
                    let running = this.report.as_ref().is_some_and(UpdatesReport::any_running);
                    if ticks.is_multiple_of(every) || running {
                        this.check(false, cx);
                    } else if matches!(
                        this.sidebar_runs(EpochMs::now()),
                        SidebarRuns::Finished(run) if !run.needs_attention()
                    ) {
                        // A success leaves after three seconds; a failure
                        // stays until dismissed and needs no redraws.
                        cx.notify();
                    }
                }) else {
                    return;
                };
                ticks = ticks.wrapping_add(1);
                cx.background_executor().timer(tick).await;
            }
        }));
    }

    pub(super) fn set_track(&mut self, track: UpdateTrack, cx: &mut Context<'_, Self>) {
        if self.track == track {
            return;
        }
        self.combined = None;
        self.combined_timer = None;
        self.track = track;
        self.report = None;
        // Let an active writer finish before reusing the shared staging directory.
        if !matches!(self.install, AppInstall::Staging { .. }) {
            self.install = AppInstall::Idle;
        }
        self.check(true, cx);
        cx.notify();
    }

    pub(super) fn check(&mut self, force: bool, cx: &mut Context<'_, Self>) {
        self.run_check(force, false, cx);
    }

    fn check_now(&mut self, cx: &mut Context<'_, Self>) {
        self.start_error = None;
        self.run_check(true, true, cx);
    }

    fn run_check(&mut self, force: bool, manual: bool, cx: &mut Context<'_, Self>) {
        if self.checking || cx.try_global::<crate::app_state::DesktopState>().is_none() {
            return;
        }
        self.checking = true;
        cx.notify();
        let checker = self.checker.clone();
        let track = self.track;
        let revision = self.registry_revision;
        let task = spawn_tokio(cx, async move {
            tokio::join!(
                checker.report_on_track(force, true, true, track),
                registry::check(true, manual)
            )
        });
        cx.spawn(async move |this, cx| {
            let (report, registry) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.checking = false;
                if track == this.track {
                    if this.registry_revision == revision {
                        match registry {
                            Ok(checked) => {
                                this.registry = checked.installed;
                                this.registry_notice = checked.notice;
                                this.registry_errors.retain(|id, _| {
                                    this.registry.iter().any(|r| {
                                        r.id() == id
                                            && !matches!(
                                                r.state,
                                                registry::State::Current | registry::State::Ahead
                                            )
                                    })
                                });
                            }
                            Err(e) => {
                                this.registry.clear();
                                this.registry_notice =
                                    Some(format!("Could not read installed registry agents. {e}"));
                            }
                        }
                    } else {
                        this.check(false, cx);
                    }
                    this.report = Some(report);
                    this.stage_app_update(false, cx);
                } else {
                    // The switch flipped while this ran: ask again for the
                    // side it is on now.
                    this.check(false, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Start updating `provider`. The installer runs in its own process
    /// group, so it finishes even if bruhs quits.
    pub(super) fn update(&mut self, provider: AgentProvider, cx: &mut Context<'_, Self>) {
        if cx.try_global::<crate::app_state::DesktopState>().is_none()
            || !self.starting.insert(provider)
        {
            return;
        }
        let checker = self.checker.clone();
        let task = spawn_tokio(cx, async move { checker.start_update(provider) });
        cx.spawn(async move |this, cx| {
            let started = task.await;
            let _ = this.update(cx, |this, cx| {
                this.starting.remove(&provider);
                if let Some(batch) = &mut this.combined {
                    batch.provider_started(
                        provider,
                        started
                            .as_ref()
                            .map(|run| run.id)
                            .map_err(ToString::to_string),
                    );
                }
                match started {
                    Ok(run) => {
                        this.start_error = None;
                        if let Some(report) = &mut this.report {
                            report.runs.retain(|r| r.id != run.id);
                            report.runs.push(run);
                        }
                    }
                    Err(error) => {
                        this.start_error = Some(error.to_string());
                        this.check(false, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Download and verify a newer release in the background, once per
    /// version. A user-initiated retry bypasses the automatic failure backoff.
    fn stage_app_update(&mut self, retry: bool, cx: &mut Context<'_, Self>) {
        let Some(app) = self.bundle.clone() else {
            return;
        };
        let Some(release) = self
            .report
            .as_ref()
            .and_then(|r| r.app.installable_release())
            .cloned()
        else {
            return;
        };
        let Some(version) = release.latest_version.clone() else {
            return;
        };
        let current = match &self.install {
            AppInstall::Idle | AppInstall::PackageSaved { .. } => None,
            AppInstall::Failed { at, .. } if retry || at.elapsed() >= APP_RETRY_AFTER => None,
            // Releases share a staging directory. Finish this download before
            // starting a newer release discovered by another poll.
            AppInstall::Staging { .. } => return,
            AppInstall::Ready { version: v, .. } | AppInstall::Failed { version: v, .. } => Some(v),
        };
        if current == Some(&version) {
            return;
        }
        if let Some(failure) = self
            .last_restart_failure
            .as_ref()
            .filter(|f| !retry && f.version == version)
        {
            self.install = AppInstall::failed_restart(failure);
            return;
        }
        self.start_app_download(release, version, AppDownloadTarget::Bundle(app), cx);
    }

    fn download_app_package(&mut self, cx: &mut Context<'_, Self>) {
        if matches!(self.install, AppInstall::Staging { .. }) {
            return;
        }
        let Some((package, release, version)) = self.package.and_then(|package| {
            let release = self.report.as_ref()?.app.installable_release()?;
            Some((package, release.clone(), release.latest_version.clone()?))
        }) else {
            return;
        };
        let directory = bruhs_os::UserDirs::new()
            .and_then(|dirs| dirs.download_dir().map(std::path::Path::to_path_buf))
            .or_else(|| bruhs_os::BaseDirs::new().map(|dirs| dirs.home_dir().join("Downloads")));
        let Some(directory) = directory else {
            self.install = AppInstall::Failed {
                version,
                error: "Bruhs could not find your Downloads folder. Open the release page to download the update.".into(),
                at: std::time::Instant::now(),
            };
            cx.notify();
            return;
        };
        self.start_app_download(
            release,
            version,
            AppDownloadTarget::Package(package, directory),
            cx,
        );
    }

    fn start_app_download(
        &mut self,
        release: ReleaseUpdate,
        version: String,
        target: AppDownloadTarget,
        cx: &mut Context<'_, Self>,
    ) {
        let track = self.track;
        let initial = StageProgress::Downloading(None);
        self.install = AppInstall::Staging {
            version: version.clone(),
            progress: initial,
        };
        let (sender, mut progress) = tokio::sync::watch::channel(initial);
        cx.notify();
        let runtime = &cx.global::<crate::app_state::DesktopState>().runtime;
        let is_bundle = matches!(target, AppDownloadTarget::Bundle(_));
        let task = runtime.spawn(async move {
            let progress = move |state| {
                sender.send_replace(state);
            };
            match target {
                AppDownloadTarget::Bundle(app) => {
                    release::stage_update_with_progress(&release, &app, progress).await
                }
                AppDownloadTarget::Package(package, directory) => {
                    release::download_package(&release, package, &directory, progress).await
                }
            }
        });
        cx.spawn(async move |this, cx| {
            while progress.changed().await.is_ok() {
                let next = *progress.borrow_and_update();
                let _ = this.update(cx, |this, cx| {
                    if let AppInstall::Staging { progress, .. } = &mut this.install {
                        *progress = next;
                        cx.notify();
                    }
                });
            }
            let staged = task
                .await
                .unwrap_or_else(|error| Err(format!("The update download stopped: {error}")));
            let _ = this.update(cx, |this, cx| {
                if this.track != track {
                    this.install = AppInstall::Idle;
                    this.stage_app_update(false, cx);
                    cx.notify();
                    return;
                }
                this.install = match staged {
                    Ok(staged) if is_bundle => AppInstall::Ready {
                        version,
                        staged,
                        restart_error: None,
                    },
                    Ok(path) => AppInstall::PackageSaved { version, path },
                    Err(error) => {
                        tracing::warn!("app update v{version}: {error}");
                        AppInstall::Failed {
                            version,
                            error,
                            at: std::time::Instant::now(),
                        }
                    }
                };
                this.stage_app_update(false, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn registry_config_changed(&mut self, cx: &mut Context<'_, Self>) {
        self.registry_revision += 1;
        self.registry.clear();
        self.check(false, cx);
        cx.notify();
    }

    fn registry_targets(&self) -> impl Iterator<Item = &registry::Installed> {
        self.registry
            .iter()
            .filter(|r| r.target().is_some() && !self.registry_busy.contains(r.id()))
    }

    fn update_registry(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        let Some(row) = self.registry_targets().find(|r| r.id() == id).cloned() else {
            return;
        };
        let id = id.to_owned();
        self.registry_busy.insert(id.clone());
        self.registry_errors.remove(&id);
        let job = spawn_tokio(cx, async move { row.apply().await });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.registry_busy.remove(&id);
                if let Some(batch) = &mut this.combined {
                    let error = result.as_ref().err().map(ToString::to_string);
                    batch.registry_finished(&id, error.as_deref());
                }
                match result {
                    Ok(updated) => {
                        if let Some(row) = this.registry.iter_mut().find(|r| r.id() == id) {
                            *row = updated;
                        }
                        this.registry_revision += 1;
                    }
                    Err(err) => {
                        this.registry_errors.insert(id, err.to_string());
                        this.check(false, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Start each available provider update. The built-in checker queues shared installers.
    pub(super) fn update_all(&mut self, cx: &mut Context<'_, Self>) {
        let providers = self
            .report
            .as_ref()
            .map(UpdatesReport::updatable_providers)
            .unwrap_or_default();
        let agents: Vec<_> = self.registry_targets().map(|r| r.id().to_owned()).collect();
        for id in agents {
            self.update_registry(&id, cx);
        }
        for provider in providers {
            self.update(provider, cx);
        }
    }

    pub(super) fn dismiss(&mut self, id: u64, cx: &mut Context<'_, Self>) {
        self.dismissed.insert(id);
        cx.notify();
    }

    /// Web `Updates::sidebar_runs`.
    pub(super) fn sidebar_runs(&self, now: EpochMs) -> SidebarRuns {
        let Some(report) = &self.report else {
            return SidebarRuns::None;
        };
        let active: Vec<ProviderRun> = report
            .runs
            .iter()
            .filter(|r| r.is_active())
            .cloned()
            .collect();
        if !active.is_empty() {
            return SidebarRuns::Active(active);
        }
        report
            .runs
            .iter()
            .filter(|r| !self.dismissed.contains(&r.id))
            .filter(|r| r.finished_at.is_some_and(|at| at >= self.loaded_at))
            .filter(|r| {
                r.needs_attention()
                    || r.finished_at
                        .is_some_and(|at| now.millis_since(at) < SUCCESS_VISIBLE_MS)
            })
            .max_by_key(|r| r.id)
            .cloned()
            .map_or(SidebarRuns::None, SidebarRuns::Finished)
    }

    #[cfg(test)]
    pub(super) fn set_report_for_test(
        &mut self,
        report: UpdatesReport,
        cx: &mut Context<'_, Self>,
    ) {
        self.report = Some(report);
        cx.notify();
    }
}

type Tone = (gpui::Hsla, gpui::Hsla, gpui::Hsla);

fn pill(id: &'static str, (bg, border, text): Tone) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .h(px(32.0))
        .w_full()
        .px(px(8.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(text)
        .text_size(px(theme::APP_UI_TEXT_SIZE_PX))
        .flex()
        .items_center()
        .gap(px(8.0))
}

fn tone_action() -> Tone {
    (
        theme::persimmon_500().opacity(0.10),
        theme::persimmon_500().opacity(0.25),
        theme::persimmon_200(),
    )
}

fn tone_info() -> Tone {
    (
        theme::longan_800().opacity(0.6),
        gpui::white().opacity(0.10),
        theme::rambutan_200(),
    )
}

fn tone_failed() -> Tone {
    (
        theme::lychee_500().opacity(0.10),
        theme::lychee_500().opacity(0.25),
        theme::lychee_200(),
    )
}

/// The running pill's loader: the theme's spinner, which slows to 1.2s a
/// turn under reduced motion rather than stopping.
fn update_spinner(color: gpui::Hsla, cx: &App) -> AnyElement {
    let selector = if crate::motion::reduce_motion(cx) {
        "desktop-sidebar-update-spinner-reduced"
    } else {
        "desktop-sidebar-update-spinner-animated"
    };
    div()
        .debug_selector(move || selector.into())
        .flex_none()
        .child(
            bruhs_ui::spinner::Spinner::new()
                .size(px(theme::ICON_PX))
                .color(color)
                .label("Updating"),
        )
        .into_any_element()
}

pub(super) fn icon_svg(path: &'static str, size: f32, color: gpui::Hsla) -> Svg {
    svg()
        .path(path)
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
}

fn meta(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(SETTINGS_META_TEXT_SIZE_PX))
        .text_color(theme::rambutan_400())
        .child(text.into())
}

impl Workspace {
    fn open_provider_updates(
        &mut self,
        provider: AgentProvider,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_settings(&OpenSettings, window, cx);
        self.selected_provider_id = provider.as_str().to_owned();
        self.set_settings_section(SettingsSection::Updates, cx);
    }

    /// Web `SidebarUpdateButton`: the provider pill while runs are active or
    /// just finished, else Update while something is behind.
    pub(super) fn render_sidebar_update_button(
        &self,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let updates = self.updates.read(cx);
        let element = if let Some(run) = &updates.combined {
            self.combined_sidebar(run, cx)
        } else {
            self.provider_or_desktop_pill(updates, cx)?
        };
        let update_bounds = self.modal_focus.update_sidebar_bounds.clone();
        Some(
            div()
                .px(px(8.0))
                .pt(px(4.0))
                .flex_shrink_0()
                .on_children_prepainted(move |children, _, _| {
                    update_bounds.set(children.first().copied());
                })
                .child(element)
                .into_any_element(),
        )
    }

    fn provider_or_desktop_pill(
        &self,
        updates: &DesktopUpdates,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        Some(match updates.sidebar_runs(EpochMs::now()) {
            SidebarRuns::Active(active) => {
                let provider = active.first()?.provider;
                let tooltip: SharedString = active
                    .iter()
                    .map(|r| format!("{}: {}", provider_cli_label(r.provider), r.phase_line()))
                    .collect::<Vec<_>>()
                    .join("\n")
                    .into();
                pill("desktop-sidebar-update", tone_info())
                    .role(Role::Button)
                    .aria_label(running_label(&active).unwrap_or_default())
                    .track_focus(&self.modal_focus.restart_sidebar)
                    .tab_index(0)
                    .cursor_pointer()
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .map(|el| {
                        on_press_view(el, cx, move |this, window, cx| {
                            this.open_provider_updates(provider, window, cx);
                        })
                    })
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .child(update_spinner(theme::rambutan_300(), cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(running_label(&active).unwrap_or_default()),
                    )
                    .into_any_element()
            }
            SidebarRuns::Finished(run) => {
                let provider = run.provider;
                let failed = run.needs_attention();
                let id = run.id;
                let tooltip: SharedString = if failed {
                    run.message.clone().unwrap_or_default().into()
                } else {
                    "New sessions will use the updated provider.".into()
                };
                pill(
                    "desktop-sidebar-update",
                    if failed { tone_failed() } else { tone_info() },
                )
                .pr(px(4.0))
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                .child(
                    div()
                        .id("desktop-sidebar-update-open")
                        .track_focus(&self.modal_focus.restart_sidebar)
                        .role(Role::Button)
                        .aria_label(run.pill_label())
                        .tab_index(0)
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .focus_visible(|el| el.border_color(theme::persimmon_400()))
                        .map(|el| {
                            on_press_view(el, cx, move |this, window, cx| {
                                this.open_provider_updates(provider, window, cx);
                            })
                        })
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .child(if failed {
                            icon_svg(
                                assets::ALERT_TRIANGLE_ICON_PATH,
                                theme::ICON_PX,
                                theme::lychee_200(),
                            )
                        } else {
                            icon_svg(assets::CHECK_ICON_PATH, theme::ICON_PX, theme::pandan_400())
                        })
                        .child(div().flex_1().min_w_0().truncate().child(run.pill_label())),
                )
                .when(failed, |el| {
                    el.child(
                        div()
                            .id("desktop-sidebar-update-dismiss")
                            .debug_selector(|| "desktop-sidebar-update-dismiss".to_string())
                            .role(Role::Button)
                            .aria_label("Dismiss")
                            .tab_index(0)
                            .border_1()
                            .border_color(gpui::transparent_black())
                            .focus_visible(|el| el.border_color(theme::persimmon_400()))
                            .map(|el| {
                                on_press_view(el, cx, move |this, _window, cx| {
                                    this.updates
                                        .update(cx, |updates, cx| updates.dismiss(id, cx));
                                })
                            })
                            .size(px(24.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|el| el.bg(theme::fill_hover()))
                            .tooltip(|window, cx| {
                                Tooltip::new("Dismiss until provider status changes")
                                    .build(window, cx)
                            })
                            .child(icon_svg(
                                assets::CLOSE_ICON_PATH,
                                theme::ICON_PX,
                                theme::lychee_200(),
                            )),
                    )
                })
                .into_any_element()
            }
            SidebarRuns::None
                if self.linked_projects.peer_updates().is_empty()
                    && updates.registry_targets().next().is_none()
                    && updates.registry_busy.is_empty()
                    && matches!(updates.install, AppInstall::Ready { .. })
                    && !updates
                        .report
                        .as_ref()
                        .is_some_and(|report| !report.updatable_providers().is_empty()) =>
            {
                let AppInstall::Ready { version, .. } = &updates.install else {
                    return None;
                };
                let tooltip: SharedString =
                    format!("Bruhs v{version} is ready. Restart to finish updating.").into();
                pill("desktop-sidebar-update", tone_action())
                    .role(Role::Button)
                    .aria_label(RESTART_CONFIRM_LABEL)
                    .track_focus(&self.modal_focus.restart_sidebar)
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(|el| {
                        el.bg(theme::persimmon_500().opacity(0.15))
                            .text_color(theme::persimmon_100())
                    })
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .map(|el| {
                        on_press_view(el, cx, |this, window, cx| {
                            this.open_restart_confirm(window, cx);
                        })
                    })
                    .child(icon_svg(
                        assets::REFRESH_ICON_PATH,
                        theme::ICON_PX,
                        theme::persimmon_200(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(RESTART_CONFIRM_LABEL),
                    )
                    .into_any_element()
            }
            SidebarRuns::None => {
                let registry_count = updates.registry_targets().count();
                let peers = self.linked_projects.peer_updates();
                let busy = !updates.registry_busy.is_empty();
                let report = updates.report.as_ref();
                let progress = updates.install.progress_label();
                if progress.is_none()
                    && !busy
                    && peers.is_empty()
                    && registry_count == 0
                    && !report.is_some_and(UpdatesReport::has_updates)
                {
                    return None;
                }
                let can_update = !peers.is_empty()
                    || registry_count > 0
                    || progress.is_some()
                    || report.is_some_and(|r| {
                        !r.updatable_providers().is_empty() || r.app.state == AppUpdateState::Behind
                    });
                let label = progress.clone().unwrap_or_else(|| {
                    if busy {
                        "Updating providers…"
                    } else if registry_count > 0 || !peers.is_empty() {
                        "Update"
                    } else {
                        report.map_or("Update", sidebar_label)
                    }
                    .to_owned()
                });
                let tooltip: SharedString = if busy {
                    "Updating installed registry agents".into()
                } else if registry_count > 0 {
                    updates
                        .registry_targets()
                        .map(|r| r.name())
                        .collect::<Vec<_>>()
                        .join(", ")
                        .into()
                } else if let Some(progress) = progress {
                    progress.into()
                } else {
                    report
                        .map(UpdatesReport::summary)
                        .unwrap_or_default()
                        .into()
                };
                let count = peers.len()
                    + registry_count
                    + report.map_or(0, |r| {
                        r.providers.iter().filter(|p| p.is_outdated()).count()
                            + usize::from(r.app.needs_action())
                    });
                pill("desktop-sidebar-update", tone_action())
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .track_focus(&self.modal_focus.restart_sidebar)
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(|el| {
                        el.bg(theme::persimmon_500().opacity(0.15))
                            .text_color(theme::persimmon_100())
                    })
                    .focus_visible(|el| el.border_color(theme::persimmon_400()))
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .map(|el| {
                        on_press_view(el, cx, move |this, window, cx| {
                            this.activate_sidebar_update(can_update, window, cx);
                        })
                    })
                    .child(icon_svg(
                        assets::DOWNLOAD_ICON_PATH,
                        theme::ICON_PX,
                        theme::persimmon_200(),
                    ))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .when(count > 1, |el| {
                        el.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme::persimmon_300().opacity(0.8))
                                .child(count.to_string()),
                        )
                    })
                    .into_any_element()
            }
        })
    }

    pub(super) fn activate_sidebar_update(
        &mut self,
        can_update: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if can_update {
            self.open_overlay(Overlay::UpdateConfirm {
                from_settings: self.settings_visible(),
                details_open: true,
                expanded_commands: HashSet::new(),
                toggled: HashSet::new(),
            });
            if self
                .updates
                .read(cx)
                .combined_targets(self.linked_projects.peer_updates())
                .is_some()
            {
                let cancel = self.modal_focus.update_cancel.clone();
                cx.defer_in(window, move |_, window, cx| cancel.focus(window, cx));
            } else {
                self.focus_first_modal_tab_stop(window, cx);
            }
            cx.notify();
        } else {
            self.open_settings(&OpenSettings, window, cx);
            self.set_settings_section(SettingsSection::About, cx);
        }
    }

    pub(super) fn open_restart_confirm(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let previous = self.overlay.take().map(Box::new);
        self.open_overlay(Overlay::RestartConfirm { previous });
        self.focus_first_modal_tab_stop(window, cx);
        cx.notify();
    }

    pub(super) fn dismiss_restart_confirm(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let Some(Overlay::RestartConfirm { previous }) = &mut self.overlay else {
            return false;
        };
        self.overlay = previous.take().map(|overlay| *overlay);
        let focus = if self.overlay.is_some() {
            self.modal_focus.restart_row.clone()
        } else {
            self.modal_focus.restart_sidebar.clone()
        };
        cx.defer_in(window, move |_, window, cx| focus.focus(window, cx));
        cx.notify();
        true
    }

    /// Swap in the staged update once this process exits, then quit; the
    /// bundled helpers stop with it and the new app opens.
    fn restart_to_update(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if self.updates.read(cx).combined.is_some() {
            return false;
        }
        let AppInstall::Ready {
            staged, version, ..
        } = self.updates.read(cx).install.clone()
        else {
            return false;
        };
        let Some(app) = self.updates.read(cx).bundle.clone() else {
            return false;
        };
        let result = combined::install_record_path(&app)
            .ok_or_else(|| {
                "Bruhs could not find its update state folder. Install the release DMG using Finder.".to_owned()
            })
            .and_then(|path| {
                release::install_on_exit(&app, &staged, env!("BRUHS_RELEASE_VERSION"), &version, &path)
            });
        match result {
            Ok(()) => {
                self.persist(cx);
                cx.quit();
                true
            }
            Err(error) => self.updates.update(cx, |updates, cx| {
                if let AppInstall::Ready { restart_error, .. } = &mut updates.install {
                    *restart_error = Some(error);
                }
                cx.notify();
                false
            }),
        }
    }

    /// Later closes the dialog and leaves the restart action available.
    pub(super) fn render_restart_confirm(
        &self,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let (version, error) = match &self.updates.read(cx).install {
            AppInstall::Ready {
                version,
                restart_error,
                ..
            } => (version.clone(), restart_error.clone()),
            _ => (String::new(), None),
        };
        let title = if version.is_empty() {
            "Restart to update?".to_string()
        } else {
            format!("Restart to update to v{version}?")
        };
        let content = div()
            .debug_selector(|| "desktop-restart-confirm".to_string())
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .when_some(error, |el, error| el.child(meta(error).id("restart-error").role(Role::Alert).text_color(theme::lychee_200())))
            .child(meta(
                "Bruhs quits, swaps in the new version and opens again. Running chats stop; their threads stay.",
            ))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        web_button(
                            "restart-confirm-later",
                            WebButtonVariant::Ghost,
                            WebButtonSize::Small,
                            ButtonState::Enabled,
                        )
                        .debug_selector(|| "desktop-restart-confirm-later".to_string())
                        .tab_index(0)
                        .role(Role::Button)
                        .child("Later")
                        .map(|el| on_press_view(el, cx, |this, window, cx| {
                            this.dismiss_restart_confirm(window, cx);
                        })),
                    )
                    .child(
                        web_button(
                            "restart-confirm-run",
                            WebButtonVariant::Primary,
                            WebButtonSize::Small,
                            ButtonState::Enabled,
                        )
                        .debug_selector(|| "desktop-restart-confirm-run".to_string())
                        .tab_index(0)
                        .role(Role::Button)
                        .child("Restart")
                        .map(|el| on_press_view(el, cx, |this, _, cx| { this.restart_to_update(cx); })),
                    ),
            );
        self.render_modal_shell(title, content, None, window, cx)
    }

    pub(super) fn dismiss_update_confirm(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let Some(Overlay::UpdateConfirm { from_settings, .. }) = self.overlay else {
            return false;
        };
        self.overlay = from_settings.then_some(Overlay::Settings {
            open_dropdown: None,
        });
        let focus = if from_settings && self.updates.read(cx).combined.is_some() {
            self.modal_start_focus_handle.clone()
        } else if from_settings {
            self.modal_focus.update_all.clone()
        } else {
            self.modal_focus.restart_sidebar.clone()
        };
        cx.defer_in(window, move |_, window, cx| focus.focus(window, cx));
        cx.notify();
        true
    }

    /// Web `UpdateConfirmDialog`.
    pub(super) fn render_update_confirm(
        &self,
        window: &Window,
        cx: &Context<'_, Self>,
        details_open: bool,
        expanded_commands: &HashSet<AgentProvider>,
        toggled: &HashSet<UpdateChoice>,
    ) -> AnyElement {
        let updates = self.updates.read(cx);
        let report = updates.report.as_ref();
        let providers = report
            .map(UpdatesReport::updatable_providers)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|provider| report?.provider(provider))
            .collect::<Vec<_>>();
        let skipped = report
            .map(UpdatesReport::skipped_providers)
            .unwrap_or_default();
        let registry: Vec<_> = updates.registry_targets().collect();
        let provider_count = providers.len() + registry.len();
        let peers = self.linked_projects.peer_updates();
        let available = updates.available_update_targets(peers.clone());
        let selected = available.clone().map(|targets| targets.selected(toggled));
        let has_targets = available
            .as_ref()
            .is_some_and(|targets| targets.version.is_some() || targets.provider_count() > 0);
        let can_submit = selected
            .as_ref()
            .is_some_and(|targets| targets.version.is_some() || targets.provider_count() > 0);
        let combined = updates.combined_targets(peers.clone());
        let combined_dialog = combined.is_some();
        let show_details = !combined_dialog || details_open;
        let restarting = selected.as_ref().is_some_and(|p| p.version.is_some());
        let app_selectable = available.as_ref().is_some_and(|p| p.version.is_some());
        let action: SharedString = selected
            .as_ref()
            .map_or_else(
                || "Update".into(),
                |targets| targets.action_label(&registry),
            )
            .into();
        let desktop_update = report.is_some_and(|r| r.app.needs_action())
            || matches!(
                updates.install,
                AppInstall::Staging { .. } | AppInstall::Ready { .. }
            );
        let skipped_hosts = self.linked_projects.skipped_update_hosts();
        let skipped_count = skipped.len();
        let rows = providers
            .iter()
            .enumerate()
            .map(|(index, provider)| {
                confirm_cli_provider_row(
                    provider,
                    expanded_commands.contains(&provider.provider),
                    index + 1 == provider_count && peers.is_empty(),
                    toggled,
                    cx,
                )
            })
            .chain(registry.iter().map(|r| {
                let detail = updates
                    .registry_errors
                    .get(r.id())
                    .cloned()
                    .unwrap_or_else(|| "ACP Registry".into());
                div()
                    .px(px(12.0))
                    .py(px(9.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(confirm_update_checkbox(
                        format!("registry-{}", r.id()),
                        r.name(),
                        UpdateChoice::Registry(r.id().to_owned()),
                        toggled,
                        cx,
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(confirm_provider_header(
                                assets::BOT_ICON_PATH,
                                r.name().to_owned(),
                                meta(registry_status(r)),
                            ))
                            .child(meta(detail).pl(px(24.0))),
                    )
            }))
            .chain(peers.iter().map(|peer| {
                let name = format!("{} on {}", provider_cli_label(peer.provider), peer.machine);
                div()
                    .px(px(12.0))
                    .py(px(9.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(confirm_update_checkbox(
                        format!("peer-{}-{}", peer.host, peer.provider.as_str()),
                        &name,
                        UpdateChoice::Peer(peer.host, peer.provider),
                        toggled,
                        cx,
                    ))
                    .child(div().min_w_0().flex_1().child(confirm_provider_header(
                        assets::provider_logo_path(peer.provider),
                        name,
                        meta(format!(
                            "{} → {}",
                            peer.target.installed, peer.target.latest
                        )),
                    )))
            }));
        let compact = bruhs_ui::zoom::css_px(window.viewport_size().width) < 640.0;
        let viewport_height = window.viewport_size().height;
        let normal_button_height = if compact {
            UPDATE_STACKED_BUTTON_HEIGHT_PX
        } else {
            theme::CONTROL_PX
        };
        let second_button_height = if compact && has_targets {
            UPDATE_BUTTON_GAP_PX + normal_button_height
        } else {
            0.0
        };
        let normal_header_top = 16.0;
        let header_bottom = 4.0;
        let normal_footer_padding = 12.0;
        // Give update details the height of two controls before spending space
        // on the outer inset. Zoom scales the header and both actions, too.
        let review_height = px(theme::CONTROL_PX * 3.0
            + normal_header_top
            + header_bottom
            + normal_footer_padding * 2.0
            + normal_button_height
            + second_button_height
            + 2.0);
        let edge_gap =
            ((viewport_height - review_height).max(px(0.0)) / 2.0).min(px(DIALOG_EDGE_GAP_PX));
        let short = viewport_height < review_height;
        let inline_padding = px(if short { 12.0 } else { 24.0 });
        let content = div()
            .debug_selector(|| "desktop-update-confirm".to_string())
            .px(inline_padding)
            .py(px(8.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .when_some(combined.as_ref(), |el, plan| {
                el.child(plan.render_summary(&registry))
            })
            .when(!skipped_hosts.is_empty(), |el| {
                el.child(meta("Skipped machines"))
                    .children(skipped_hosts.into_iter().map(meta))
            })
            .when(restarting, |el| {
                let working = self
                    .threads
                    .iter()
                    .filter(|t| t.chat.read(cx).is_working())
                    .count();
                let detail = match working {
                    0 => "Bruhs restarts last.".to_owned(),
                    1 => "Bruhs restarts last and interrupts 1 running thread.".to_owned(),
                    n => format!("Bruhs restarts last and interrupts {n} running threads."),
                };
                el.child(meta(format!(
                    "{detail} Choose Later during the countdown to keep working."
                )))
            })
            .when(combined_dialog, |el| {
                el.child(confirm_details_toggle(
                    "desktop-combined-update-details",
                    "Update details",
                    details_open,
                    cx,
                ))
            })
            .when(show_details, |el| {
                el.child(
                    div()
                        .debug_selector(|| "desktop-update-confirm-providers".into())
                        .flex()
                        .flex_col()
                        .rounded(px(UPDATE_PROVIDER_LIST_RADIUS_PX))
                        .overflow_hidden()
                        .bg(theme::longan_900())
                        .border_1()
                        .border_color(theme::ring_card())
                        .child(
                            div()
                                .debug_selector(|| "desktop-update-confirm-app".into())
                                .flex()
                                .items_start()
                                .when(app_selectable, |row| {
                                    row.child(div().pl(px(12.0)).pt(px(9.0)).child(
                                        confirm_update_checkbox(
                                            "bruhs",
                                            "Bruhs",
                                            UpdateChoice::Bruhs,
                                            toggled,
                                            cx,
                                        ),
                                    ))
                                })
                                .when(!app_selectable && has_targets, |row| row.pl(px(36.0)))
                                .child(div().min_w_0().flex_1().children(
                                    self.render_app_update_row(UpdateRow::Confirmation, cx),
                                )),
                        )
                        .children(
                            rows.map(|row| row.border_t_1().border_color(theme::ring_card())),
                        ),
                )
            })
            .when(skipped_count > 0, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(meta(format!("{skipped_count} skipped")))
                        .children(
                            skipped
                                .into_iter()
                                .map(|(p, why)| meta(format!("{}, {why}", provider_cli_label(p)))),
                        ),
                )
            });
        let machine_title = combined
            .as_ref()
            .filter(|targets| !targets.peers.is_empty())
            .map(|p| match p.machine_count() {
                1 => "Update 1 machine?".into(),
                n => format!("Update {n} machines?"),
            });
        let button_height = px(if short {
            theme::CONTROL_PX
        } else {
            normal_button_height
        });
        let cancel_btn = web_button(
            "update-confirm-cancel",
            WebButtonVariant::Ghost,
            WebButtonSize::Default,
            ButtonState::Enabled,
        )
        .h(button_height)
        .when(compact, |el| el.w_full().justify_center())
        .debug_selector(|| "desktop-update-confirm-cancel".to_string())
        .when(combined_dialog, |el| {
            el.track_focus(&self.modal_focus.update_cancel)
        })
        .aria_label(if combined_dialog {
            "Cancel updates"
        } else if has_targets {
            "Cancel provider updates"
        } else {
            "Close update details"
        })
        .child(if has_targets { "Cancel" } else { "Close" })
        .map(|el| {
            on_press_view(el, cx, |this, window, cx| {
                this.dismiss_update_confirm(window, cx);
            })
        });
        let footer = div()
            .flex()
            .gap(px(UPDATE_BUTTON_GAP_PX))
            .when(compact, |el| el.flex_col())
            .when(!compact, |el| el.justify_end())
            .child(cancel_btn)
            .when(has_targets, |el| {
                el.child(
                    web_button(
                        "update-confirm-run",
                        WebButtonVariant::Primary,
                        WebButtonSize::Default,
                        ButtonState::disabled_if(!can_submit),
                    )
                    .h(button_height)
                    .when(compact, |el| el.w_full().justify_center())
                    .debug_selector(|| "desktop-update-confirm-run".to_string())
                    .aria_label(action.clone())
                    .child(action)
                    .map(|el| {
                        on_press_view(el, cx, move |this, window, cx| {
                            if !can_submit {
                                return;
                            }
                            let (Some(available), Some(selected)) = (&available, &selected) else {
                                return;
                            };
                            let peers = this.linked_projects.peer_updates();
                            if !this.updates.update(cx, |updates, cx| {
                                updates.start_selected_updates(available, selected, peers, cx)
                            }) {
                                this.meetings_hub.update(cx, |hub, cx| {
                                    hub.show_notice(
                                        "The available updates changed. Review the updated list.",
                                        false,
                                        cx,
                                    )
                                });
                                cx.notify();
                                return;
                            }
                            for peer in &selected.peers {
                                this.start_peer_update(peer.clone(), cx);
                            }
                            this.dismiss_update_confirm(window, cx);
                        })
                    }),
                )
            });

        let title: SharedString = if let Some(title) = machine_title {
            title.into()
        } else if combined_dialog {
            if cfg!(target_os = "macos") {
                "Update this Mac?".into()
            } else {
                "Update this computer?".into()
            }
        } else if !has_targets && desktop_update {
            "Desktop update".into()
        } else {
            "Updates".into()
        };
        // A uniform scrim avoids the seams between the native blur panes.
        let card =
            bruhs_ui::dialog::dialog_panel("desktop-modal-dialog", title.clone(), Role::Dialog, cx);
        bruhs_ui::dialog::dialog_backdrop("desktop-modal-overlay")
            .py(edge_gap)
            .on_click(cx.listener(|this, _ev, window, cx| {
                if this.dismiss_update_confirm(window, cx) {
                    return;
                }
                this.close_transient_surfaces();
                cx.notify();
            }))
            .child(
                card.debug_selector(|| "desktop-modal-dialog".to_string())
                    .w(px(DESKTOP_DIALOG_LG_WIDTH_PX))
                    .max_h(viewport_height - edge_gap * 2.0)
                    .track_focus(&self.modal_start_focus_handle)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        let scroll = &this.modal_scroll;
                        let maximum = scroll.max_offset().y;
                        let page = scroll.bounds().size.height;
                        if maximum > px(0.0) && page > px(0.0) {
                            let mut offset = scroll.offset();
                            let step = (page - px(8.0)).max(page / 2.0);
                            let delta = match event.keystroke.key.as_str() {
                                "pageup" => step,
                                "pagedown" => -step,
                                _ => px(0.0),
                            };
                            if delta != px(0.0) {
                                offset.y = (offset.y + delta).clamp(-maximum, px(0.0));
                                scroll.set_offset(offset);
                                window.prevent_default();
                                cx.stop_propagation();
                                cx.notify();
                                return;
                            }
                        }
                        this.trap_modal_tab_focus(event, window, cx);
                    }))
                    .on_click(cx.listener(|_this, _ev, _window, cx| {
                        cx.stop_propagation();
                    }))
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(inline_padding)
                            .pt(px(if short {
                                header_bottom
                            } else {
                                normal_header_top
                            }))
                            .pb(px(header_bottom))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .font_family(theme::HEADING_FONT_FAMILY)
                                            .text_size(px(DESKTOP_MODAL_TITLE_TEXT_SIZE_PX))
                                            .font_weight(FontWeight::MEDIUM)
                                            .line_height(relative(1.5))
                                            .text_color(theme::rambutan_100())
                                            .child(title),
                                    )
                                    .when(provider_count > 0, |el| {
                                        el.child(self.render_update_session_info(window))
                                    }),
                            )
                            .child(
                                web_button(
                                    "close-modal",
                                    WebButtonVariant::Ghost,
                                    WebButtonSize::IconSmall,
                                    ButtonState::Enabled,
                                )
                                .debug_selector(|| "desktop-modal-close".to_string())
                                .aria_label("Close dialog")
                                .child(
                                    svg()
                                        .path(assets::CLOSE_ICON_PATH)
                                        .size(px(theme::ICON_PX))
                                        .text_color(theme::rambutan_400()),
                                )
                                .track_focus(&self.modal_focus.close)
                                .tab_index(0)
                                .role(Role::Button)
                                .focus_visible(|el| el.border_color(theme::persimmon_400()))
                                .map(|el| {
                                    on_press_view(el, cx, |this, window, cx| {
                                        if this.dismiss_update_confirm(window, cx) {
                                            return;
                                        }
                                        this.close_transient_surfaces();
                                        cx.notify();
                                    })
                                }),
                            ),
                    )
                    .child(self.render_modal_content_start())
                    .child(
                        div()
                            .id("desktop-modal-body")
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.modal_scroll)
                            .child(content)
                            .vertical_scrollbar(&self.modal_scroll),
                    )
                    .child(
                        div()
                            .id("desktop-modal-footer")
                            .debug_selector(|| "desktop-modal-footer".into())
                            .flex_shrink_0()
                            .px(inline_padding)
                            .py(px(if short {
                                header_bottom
                            } else {
                                normal_footer_padding
                            }))
                            .child(footer),
                    )
                    .child(self.render_modal_focus_sentinel()),
            )
            .into_any_element()
    }

    fn render_update_session_info(&self, window: &Window) -> Stateful<Div> {
        let focus = &self.modal_focus.update_session_info;
        let trigger = div()
            .id("desktop-update-session-info")
            .debug_selector(|| "desktop-update-session-info".into())
            .role(Role::Image)
            .aria_label("How updates affect sessions")
            .aria_description(PROVIDER_UPDATE_SESSION_NOTE)
            .track_focus(focus)
            .tab_index(0)
            .relative()
            .size(px(theme::CONTROL_XS_PX))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .child(icon_svg(
                bruhs_ui::icons::INFO,
                theme::ICON_INLINE_PX,
                theme::rambutan_400(),
            ));
        if focus.is_focused(window) && window.last_input_was_keyboard() {
            trigger.child(
                div()
                    .absolute()
                    .top(relative(1.0))
                    .left_0()
                    .mt(px(6.0))
                    .child(gpui::deferred(
                        gpui::anchored()
                            .snap_to_window_with_margin(px(8.0))
                            .child(Tooltip::new(PROVIDER_UPDATE_SESSION_NOTE).bubble(window)),
                    )),
            )
        } else {
            trigger
                .tooltip(|window, cx| Tooltip::new(PROVIDER_UPDATE_SESSION_NOTE).build(window, cx))
        }
    }

    pub(super) fn render_settings_updates_rows(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let updates = self.updates.read(cx);
        let updatable = self.linked_projects.peer_updates().len()
            + updates.registry_targets().count()
            + updates
                .report
                .as_ref()
                .map_or(0, |r| r.updatable_providers().len());
        let includes_desktop = updates
            .combined_targets(self.linked_projects.peer_updates())
            .is_some();
        let mut rows = Vec::new();
        if let Some(error) = updates.start_error.as_ref() {
            rows.push(
                meta(error.clone())
                    .id("desktop-settings-update-error")
                    .role(Role::Status)
                    .into_any_element(),
            );
        }
        if includes_desktop || updatable > 1 {
            let action = web_button(
                "desktop-settings-updates-update-all",
                WebButtonVariant::Primary,
                WebButtonSize::Small,
                ButtonState::disabled_if(updates.combined.is_some()),
            )
            .debug_selector(|| "desktop-settings-updates-update-all".to_string())
            .track_focus(&self.modal_focus.update_all)
            .aria_label(if includes_desktop {
                "Review provider and desktop updates"
            } else {
                "Update providers"
            })
            .child("Update all")
            .map(|el| {
                on_press_view(el, cx, |this, window, cx| {
                    if this.updates.read(cx).combined.is_some() {
                        return;
                    }
                    if this
                        .updates
                        .read(cx)
                        .combined_targets(this.linked_projects.peer_updates())
                        .is_some()
                    {
                        this.activate_sidebar_update(true, window, cx);
                    } else {
                        this.updates
                            .update(cx, |updates, cx| updates.update_all(cx));
                    }
                })
            });
            rows.push(self.settings_row(
                "desktop-settings-batch-update",
                "Available updates",
                "",
                action.into_any_element(),
            ));
        }
        rows.extend(self.linked_provider_rows(cx));
        if let Some(notice) = &updates.registry_notice {
            rows.push(meta(notice.clone()).into_any_element());
        }
        for row in &updates.registry {
            let id = row.id().to_owned();
            let busy = updates.registry_busy.contains(&id);
            let control = if busy {
                meta("Installing…").into_any_element()
            } else if row.target().is_some() {
                let label = if matches!(row.state, registry::State::Repair(_)) {
                    "Repair"
                } else {
                    "Update"
                };
                web_button(
                    SharedString::from(format!("registry-update-{id}")),
                    WebButtonVariant::Outline,
                    WebButtonSize::Small,
                    ButtonState::Enabled,
                )
                .aria_label(format!("{label} {}", row.name()))
                .child(label)
                .map(|el| {
                    on_press_view(el, cx, move |ws, _, cx| {
                        ws.updates.update(cx, |u, cx| u.update_registry(&id, cx))
                    })
                })
                .into_any_element()
            } else {
                meta(registry_status(row)).into_any_element()
            };
            let description = updates
                .registry_errors
                .get(row.id())
                .cloned()
                .unwrap_or_else(|| {
                    if row.target().is_some() {
                        registry_status(row)
                    } else {
                        format!("ACP Registry ({})", row.version())
                    }
                });
            rows.push(self.settings_row(
                format!("desktop-settings-registry-update-{}", row.id()),
                row.name().to_owned(),
                description,
                control,
            ));
        }

        rows
    }

    pub(super) fn provider_update_details(
        &self,
        provider: AgentProvider,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let updates = self.updates.read(cx);
        let entry = updates
            .report
            .as_ref()
            .and_then(|report| report.provider(provider).cloned());
        let run = updates
            .report
            .as_ref()
            .and_then(|report| report.run(provider).cloned());
        let failure = match provider {
            AgentProvider::Claude => "desktop-settings-update-failure-claude",
            AgentProvider::Codex => "desktop-settings-update-failure-codex",
            _ => return Vec::new(),
        };
        let mut rows = Vec::new();
        let running = run.as_ref().is_some_and(ProviderRun::is_active);
        if let Some(entry) = entry
            .as_ref()
            .filter(|entry| entry.is_outdated() && !running)
        {
            rows.push(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(meta(entry.status_line()))
                    .child(self.provider_update_control(entry.clone(), cx))
                    .into_any_element(),
            );
        }
        let body = || {
            div()
                .px(px(16.0))
                .pb(px(12.0))
                .text_size(px(SETTINGS_META_TEXT_SIZE_PX))
        };
        if let Some((title, message)) = entry.as_ref().and_then(ProviderUpdate::compat_warning) {
            rows.push(
                body()
                    .child(
                        div()
                            .debug_selector(|| "desktop-settings-update-compat".to_string())
                            .rounded(px(8.0))
                            .p(px(12.0))
                            .bg(theme::durian_500().opacity(0.10))
                            .border_1()
                            .border_color(theme::durian_500().opacity(0.20))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_color(theme::durian_200())
                                    .child(icon_svg(
                                        assets::ALERT_TRIANGLE_ICON_PATH,
                                        12.0,
                                        theme::durian_200(),
                                    ))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .text_color(theme::rambutan_300())
                                    .child(message),
                            ),
                    )
                    .into_any_element(),
            );
        }
        if let Some(hint) = entry
            .as_ref()
            .filter(|entry| entry.is_outdated() && entry.update_command.is_none())
            .and_then(|entry| entry.manual_hint.clone())
        {
            rows.push(
                body()
                    .text_color(theme::rambutan_400())
                    .child(hint)
                    .into_any_element(),
            );
        }
        match run {
            Some(run) if run.is_active() => rows.push(
                body()
                    .debug_selector(|| "desktop-settings-update-progress".to_string())
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(theme::rambutan_300())
                    .child(icon_svg(
                        assets::REFRESH_ICON_PATH,
                        12.0,
                        theme::rambutan_300(),
                    ))
                    .child(div().min_w_0().truncate().child(run.phase_line()))
                    .into_any_element(),
            ),
            Some(run) if run.needs_attention() => rows.push(
                body()
                    .child(
                        div()
                            .debug_selector(move || failure.to_string())
                            .rounded(px(8.0))
                            .p(px(12.0))
                            .bg(theme::lychee_500().opacity(0.10))
                            .border_1()
                            .border_color(theme::lychee_500().opacity(0.20))
                            .child(
                                div()
                                    .text_color(theme::lychee_200())
                                    .child(run.message.clone().unwrap_or_default()),
                            )
                            .when(!run.output.is_empty(), |el| {
                                // Web: `max-h-40 overflow-auto`.
                                el.child(
                                    div()
                                        .id(failure)
                                        .mt(px(8.0))
                                        .max_h(px(160.0))
                                        .overflow_y_scroll()
                                        .font_family(
                                            crate::theme::FontFace::Code
                                                .with_default(SETTINGS_CODE_FONT_FAMILY),
                                        )
                                        .text_color(theme::rambutan_300())
                                        .child(run.output.clone()),
                                )
                            }),
                    )
                    .into_any_element(),
            ),
            _ => {}
        }
        rows
    }

    fn provider_update_control(&self, entry: ProviderUpdate, cx: &Context<'_, Self>) -> AnyElement {
        let provider = entry.provider;
        match (entry.state, entry.command_line()) {
            (ProviderUpdateState::Outdated, Some(command)) => {
                let (id, copy_id) = match provider {
                    AgentProvider::Claude => (
                        "desktop-settings-update-claude",
                        "desktop-settings-copy-claude",
                    ),
                    AgentProvider::Codex => (
                        "desktop-settings-update-codex",
                        "desktop-settings-copy-codex",
                    ),
                    _ => return meta("Manage updates in this provider's CLI.").into_any_element(),
                };
                let tooltip: SharedString = format!("Runs `{command}`").into();
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        web_button(
                            id,
                            WebButtonVariant::Primary,
                            WebButtonSize::Small,
                            ButtonState::Enabled,
                        )
                        .debug_selector(move || id.to_string())
                        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                        .aria_label("Update now")
                        .child("Update now")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.updates
                                .update(cx, |updates, cx| updates.update(provider, cx));
                        })),
                    )
                    .child(copy_button(
                        copy_id,
                        command,
                        "Copy update command. Run it in a terminal when you are ready to update.",
                        self.updates.read(cx).copied.is_shown(copy_id),
                        cx,
                    ))
                    .into_any_element()
            }
            (ProviderUpdateState::Outdated, None) => meta("Update by hand").into_any_element(),
            _ => div().into_any_element(),
        }
    }

    pub(super) fn render_app_update_row(
        &self,
        location: UpdateRow<'_>,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let version = match location {
            UpdateRow::About(version) => Some(version),
            _ => None,
        };
        // Settings rows use the 32px control; the confirmation keeps its own.
        let size = if version.is_some() {
            WebButtonSize::Default
        } else {
            WebButtonSize::Small
        };
        let app = self
            .updates
            .read(cx)
            .report
            .as_ref()
            .map(|report| report.app.clone());
        let line: SharedString = app
            .as_ref()
            .map_or_else(|| "Not checked yet.".to_string(), |app| app.status_line())
            .into();
        let install = self.updates.read(cx).install.clone();
        let release_url = app
            .as_ref()
            .and_then(|app| app.release.as_ref())
            .and_then(|release| release.release_url.clone())
            .or_else(|| {
                let AppInstall::Failed { version, .. } = &install else {
                    return None;
                };
                let failure = self
                    .updates
                    .read(cx)
                    .last_restart_failure
                    .as_ref()
                    .filter(|failure| failure.version == *version)?;
                Some(format!(
                    "https://github.com/{}/releases/tag/v{}",
                    bruhs_models::updates::RELEASE_REPO,
                    failure.version
                ))
            });
        let notes_url = app
            .as_ref()
            .filter(|app| app.state == AppUpdateState::Behind)
            .and_then(|app| app.release.as_ref())
            .and_then(ReleaseUpdate::notes_url);
        let package = self.updates.read(cx).package;
        let installable = app
            .as_ref()
            .and_then(|app| app.installable_release())
            .is_some();
        let saved_package = package.zip(match (&install, &app) {
            (AppInstall::PackageSaved { version, path }, Some(app))
                if app.state == AppUpdateState::Behind
                    && app
                        .release
                        .as_ref()
                        .and_then(|release| release.latest_version.as_ref())
                        == Some(version) =>
            {
                Some(path)
            }
            _ => None,
        });
        let control = match (app.as_ref().map(|app| app.state), &install, saved_package) {
            (_, _, Some((package, path))) => {
                let path = path.clone();
                let label = match package {
                    UpdatePackage::WindowsInstaller => "Show installer",
                    UpdatePackage::DebianPackage => "Show package",
                };
                web_button(
                    "desktop-settings-show-update-package",
                    WebButtonVariant::Outline,
                    size,
                    ButtonState::Enabled,
                )
                .debug_selector(|| "desktop-settings-show-update-package".into())
                .aria_label(label)
                .child(label)
                .map(|el| {
                    on_press_view(el, cx, move |this, _, cx| {
                        if path.is_file() {
                            cx.reveal_path(&path);
                            return;
                        }
                        this.updates.update(cx, |updates, cx| {
                            let AppInstall::PackageSaved { version, path: saved } = &updates.install else {
                                return;
                            };
                            if saved == &path {
                                updates.install = AppInstall::Failed {
                                    version: version.clone(),
                                    error: "The downloaded file was moved or deleted. Download it again.".into(),
                                    at: std::time::Instant::now(),
                                };
                                cx.notify();
                            }
                        });
                    })
                })
                .into_any_element()
            }
            (_, AppInstall::Ready { .. }, _) if self.updates.read(cx).combined.is_some() => {
                meta("Desktop update ready")
                    .id("desktop-combined-release-ready")
                    .role(Role::Status)
                    .into_any_element()
            }
            (_, AppInstall::Ready { .. }, _) => web_button(
                "desktop-settings-restart-update",
                WebButtonVariant::Primary,
                size,
                ButtonState::Enabled,
            )
            .debug_selector(|| "desktop-settings-restart-update".to_string())
            .aria_label("Restart to update")
            .track_focus(&self.modal_focus.restart_row)
            .child(RESTART_CONFIRM_LABEL)
            .map(|el| {
                on_press_view(el, cx, |this, window, cx| {
                    this.open_restart_confirm(window, cx)
                })
            })
            .into_any_element(),
            (_, AppInstall::Staging { .. }, _) => {
                meta(install.progress_label().unwrap_or_default())
                    .id("desktop-settings-update-progress")
                    .debug_selector(|| "desktop-settings-update-progress".into())
                    .role(Role::Status)
                    .text_color(theme::rambutan_300())
                    .into_any_element()
            }
            (Some(AppUpdateState::Behind), _, _)
                if self.updates.read(cx).bundle.is_some() && installable =>
            {
                let label = if matches!(install, AppInstall::Failed { .. }) {
                    "Retry download"
                } else {
                    "Download"
                };
                let button = web_button(
                    "desktop-settings-stage-update",
                    WebButtonVariant::Outline,
                    size,
                    ButtonState::Enabled,
                )
                .debug_selector(|| "desktop-settings-stage-update".into())
                .aria_label(label)
                .child(label);
                on_press_view(button, cx, |this, _, cx| {
                    this.updates
                        .update(cx, |updates, cx| updates.stage_app_update(true, cx));
                })
                .into_any_element()
            }
            (Some(AppUpdateState::Behind), _, _) if package.is_some() && installable => {
                let label = match (package, &install) {
                    (_, AppInstall::Failed { .. }) => "Retry download",
                    (Some(UpdatePackage::WindowsInstaller), _) => "Download installer",
                    _ => "Download package",
                };
                web_button(
                    "desktop-settings-download-package",
                    WebButtonVariant::Outline,
                    size,
                    ButtonState::Enabled,
                )
                .debug_selector(|| "desktop-settings-download-package".into())
                .aria_label(label)
                .child(label)
                .map(|el| {
                    on_press_view(el, cx, |this, _, cx| {
                        this.updates
                            .update(cx, |updates, cx| updates.download_app_package(cx));
                    })
                })
                .into_any_element()
            }
            (Some(AppUpdateState::Behind), _, _) if release_url.is_some() => {
                let url = release_url.clone().unwrap_or_default();
                web_button(
                    "desktop-settings-release-download",
                    WebButtonVariant::Outline,
                    size,
                    ButtonState::Enabled,
                )
                .debug_selector(|| "desktop-settings-release-download".to_string())
                .child("Open release page")
                .map(|el| on_press_view(el, cx, move |_, _, cx| cx.open_url(&url)))
                .into_any_element()
            }
            _ if version.is_some() => {
                let checking = self.updates.read(cx).checking;
                let label = if checking {
                    "Checking…"
                } else {
                    "Check for updates"
                };
                let button = web_button(
                    "desktop-about-check-update",
                    WebButtonVariant::Outline,
                    size,
                    ButtonState::disabled_if(checking),
                )
                .debug_selector(|| "desktop-about-check-update".into())
                .aria_label(label)
                .child(label);
                on_press_view(button, cx, |this, _, cx| {
                    this.updates.update(cx, |updates, cx| updates.check_now(cx));
                })
                .into_any_element()
            }
            (Some(AppUpdateState::UpToDate), _, _) => up_to_date_badge(),
            _ => div().into_any_element(),
        };
        // "Release notes" opens this version's entry on bruhs.ai/changelog.
        let control = match notes_url {
            Some(url) => div()
                .flex()
                .flex_wrap()
                .max_w_full()
                .items_center()
                .gap(px(8.0))
                .child(
                    web_button(
                        "desktop-settings-release-notes",
                        WebButtonVariant::Ghost,
                        size,
                        ButtonState::Enabled,
                    )
                    .debug_selector(|| "desktop-settings-release-notes".to_string())
                    .aria_label("Release notes")
                    .child("Release notes")
                    .map(|el| on_press_view(el, cx, move |_, _, cx| cx.open_url(&url))),
                )
                .child(control)
                .into_any_element(),
            None => control,
        };
        let control = if let Some(version) = version {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(control)
                .child(copy_version_button(
                    version.to_owned(),
                    self.updates
                        .read(cx)
                        .copied
                        .is_shown("desktop-settings-copy-version"),
                    cx,
                ))
                .into_any_element()
        } else {
            control
        };
        let brand = || {
            gpui::img(assets::BRAND_LOGO_PATH)
                .size(px(theme::ICON_PX))
                .flex_none()
        };
        let row = match location {
            UpdateRow::Confirmation
                if matches!(install, AppInstall::Idle)
                    && app
                        .as_ref()
                        .is_some_and(|app| app.state == AppUpdateState::UpToDate) =>
            {
                let label = app
                    .as_ref()
                    .and_then(|app| app.release.as_ref())
                    .map_or_else(
                        || "Bruhs".to_owned(),
                        |release| format!("Bruhs v{}", release.current_version),
                    );
                div()
                    .px(px(12.0))
                    .py(px(9.0))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(SETTINGS_ROW_TITLE_TEXT_SIZE_PX))
                            .text_color(theme::rambutan_100())
                            .child(brand())
                            .child(label),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(icon_svg(
                                assets::CHECK_ICON_PATH,
                                theme::ICON_XS_PX,
                                theme::pandan_400(),
                            ))
                            .child(meta("Up to date")),
                    )
                    .into_any_element()
            }
            UpdateRow::Confirmation => self.stacked_settings_row(
                "desktop-settings-row-update-app",
                "Bruhs",
                brand().into_any_element(),
                line,
                control,
            ),
            UpdateRow::About(version) => {
                let description = match app.as_ref() {
                    Some(app) if app.release.is_none() => match app.state {
                        AppUpdateState::UpToDate => format!("Version {version}").into(),
                        AppUpdateState::Behind => "Update available".into(),
                        AppUpdateState::RebuildNeeded => "Rebuild to update".into(),
                        AppUpdateState::Unknown | AppUpdateState::Unavailable => {
                            "Unable to check for updates".into()
                        }
                    },
                    Some(app) if app.state == AppUpdateState::UpToDate => app
                        .release
                        .as_ref()
                        .map(|r| format!("Version {}", r.current_version))
                        .unwrap_or_default()
                        .into(),
                    _ => line,
                };
                self.settings_row(
                    "desktop-settings-about-version",
                    "Bruhs",
                    description,
                    control,
                )
            }
        };
        let mut rows = vec![row];
        if let Some((package, path)) = saved_package {
            let instruction = match package {
                UpdatePackage::WindowsInstaller => "Installer saved to Downloads. Quit Bruhs, then run the installer.".to_owned(),
                UpdatePackage::DebianPackage => format!(
                    "Package saved to Downloads. Quit Bruhs, then run sudo apt install ./{} from the download folder.",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ),
            };
            rows.push(
                meta(instruction)
                    .id("desktop-update-package-saved")
                    .role(Role::Status)
                    .px(px(16.0))
                    .pb(px(12.0))
                    .into_any_element(),
            );
        }
        if self.updates.read(cx).translated && self.updates.read(cx).bundle.is_some() {
            let detail = match &install {
                AppInstall::Ready { .. } => "Restart to switch to the downloaded Apple silicon build.",
                AppInstall::Staging { .. } => "Preparing the native Apple silicon update.",
                _ if app.as_ref().is_some_and(|app| app.state == AppUpdateState::Behind) =>
                    "Update to run natively on this Mac.",
                _ => "The next desktop update will switch this Mac to the native Apple silicon build.",
            };
            rows.push(
                div()
                    .id("desktop-update-architecture")
                    .debug_selector(|| "desktop-update-architecture".into())
                    .role(Role::Status)
                    .px(px(16.0))
                    .py_2()
                    .child(
                        div()
                            .text_size(px(SETTINGS_ROW_TITLE_TEXT_SIZE_PX))
                            .text_color(theme::persimmon_200())
                            .child("Intel build on Apple silicon"),
                    )
                    .child(meta(detail))
                    .into_any_element(),
            );
        }
        if let AppInstall::Failed { error, .. }
        | AppInstall::Ready {
            restart_error: Some(error),
            ..
        } = &install
        {
            rows.push(
                div()
                    .px(px(16.0))
                    .pb(px(12.0))
                    .text_size(px(SETTINGS_META_TEXT_SIZE_PX))
                    .text_color(theme::lychee_200())
                    .id("desktop-settings-update-error")
                    .debug_selector(|| "desktop-settings-update-error".into())
                    .role(Role::Alert)
                    .child(error.clone())
                    .when_some(
                        release_url.filter(|_| matches!(install, AppInstall::Failed { .. })),
                        |el, url| {
                            let button = web_button(
                                "desktop-settings-manual-download",
                                WebButtonVariant::Ghost,
                                WebButtonSize::Small,
                                ButtonState::Enabled,
                            )
                            .aria_label("Open release page")
                            .child("Open release page");
                            el.child(on_press_view(button, cx, move |_, _, cx| cx.open_url(&url)))
                        },
                    )
                    .into_any_element(),
            );
        }
        if let Some(command) = app.and_then(|app| app.command) {
            rows.push(
                div()
                    .px(px(16.0))
                    .pb(px(12.0))
                    .text_size(px(SETTINGS_META_TEXT_SIZE_PX))
                    .child(
                        div()
                            .mb(px(6.0))
                            .text_color(theme::rambutan_500())
                            .child("bruhs runs from this checkout, so it does not pull for you. Run this in a terminal, then relaunch:"),
                    )
                    .child(
                        div()
                            .debug_selector(|| "desktop-settings-update-command".to_string())
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .rounded(px(8.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .bg(theme::longan_950())
                            .border_1()
                            .border_color(gpui::white().opacity(0.10))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_family(crate::theme::FontFace::Code.with_default(SETTINGS_CODE_FONT_FAMILY))
                                    .text_color(theme::rambutan_200())
                                    .child(command.clone()),
                            )
                            .child(copy_button(
                                "desktop-settings-update-copy",
                                command,
                                "Copy update command",
                                self.updates
                                    .read(cx)
                                    .copied
                                    .is_shown("desktop-settings-update-copy"),
                                cx,
                            )),
                    )
                    .into_any_element(),
            );
        }
        vec![div().flex().flex_col().children(rows).into_any_element()]
    }
}

pub(super) fn copy_button(
    id: &'static str,
    text: String,
    label: &'static str,
    copied: bool,
    cx: &Context<'_, Workspace>,
) -> bruhs_ui::press::Control {
    web_button(
        id,
        WebButtonVariant::Ghost,
        WebButtonSize::IconSmall,
        ButtonState::Enabled,
    )
    // A row action, like the web's copy button (`size-control-xs`).
    .min_w(px(theme::CONTROL_XS_PX))
    .min_h(px(theme::CONTROL_XS_PX))
    .size(px(theme::CONTROL_XS_PX))
    .debug_selector(move || id.to_string())
    .aria_label(label)
    .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
    // Web: a green check for a moment after copying.
    .child(if copied {
        icon_svg(assets::CHECK_ICON_PATH, theme::ICON_PX, theme::pandan_400())
    } else {
        icon_svg(
            assets::COPY_ICON_PATH,
            theme::ICON_PX,
            theme::rambutan_500(),
        )
    })
    .on_click(cx.listener(move |this, _, _, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
        this.updates.update(cx, |updates, cx| {
            crate::views::copy_feedback::CopyFeedback::show(
                updates,
                |updates| &mut updates.copied,
                id,
                cx,
            );
        });
    }))
}

/// About's "Copy version", labelled so it reads without a tooltip.
fn copy_version_button(
    version: String,
    copied: bool,
    cx: &Context<'_, Workspace>,
) -> bruhs_ui::press::Control {
    const ID: &str = "desktop-settings-copy-version";
    web_button(
        ID,
        WebButtonVariant::Outline,
        WebButtonSize::Default,
        ButtonState::Enabled,
    )
    .debug_selector(|| ID.to_string())
    .aria_label("Copy version")
    .child(if copied { "Copied" } else { "Copy version" })
    .on_click(cx.listener(move |this, _, _, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(version.clone()));
        this.updates.update(cx, |updates, cx| {
            crate::views::copy_feedback::CopyFeedback::show(
                updates,
                |updates| &mut updates.copied,
                ID,
                cx,
            );
        });
    }))
}

fn confirm_details_toggle(
    id: &'static str,
    label: &'static str,
    expanded: bool,
    cx: &Context<'_, Workspace>,
) -> Div {
    // Theme `disclosure` summary: caret before the words, turning as it opens.
    let button =
        bruhs_ui::disclosure::disclosure_summary(id, label, expanded, Interactivity::Enabled)
            .child(bruhs_ui::disclosure::DisclosureCaret::new(
                format!("{id}-caret"),
                expanded,
            ))
            .child(label);
    div().flex().child(on_press_view(button, cx, |ws, _, cx| {
        if let Some(Overlay::UpdateConfirm { details_open, .. }) = &mut ws.overlay {
            *details_open = !*details_open;
            cx.notify();
        }
    }))
}

fn confirm_update_checkbox(
    id: impl std::fmt::Display,
    name: &str,
    choice: UpdateChoice,
    toggled: &HashSet<UpdateChoice>,
    cx: &Context<'_, Workspace>,
) -> bruhs_ui::checkbox::Checkbox {
    let id = format!("desktop-update-select-{id}");
    let workspace = cx.entity().downgrade();
    bruhs_ui::checkbox::Checkbox::new(SharedString::from(id.clone()))
        .debug_selector(id)
        .aria_label(format!("Include {name} update"))
        .checked(choice.selected(toggled))
        .on_click(move |checked, _, cx| {
            let _ = workspace.update(cx, |workspace, cx| {
                if let Some(Overlay::UpdateConfirm { toggled, .. }) = &mut workspace.overlay {
                    if *checked == matches!(choice, UpdateChoice::Bruhs) {
                        toggled.insert(choice.clone());
                    } else {
                        toggled.remove(&choice);
                    }
                    cx.notify();
                }
            });
        })
}

fn confirm_cli_provider_row(
    update: &ProviderUpdate,
    expanded: bool,
    last: bool,
    toggled: &HashSet<UpdateChoice>,
    cx: &Context<'_, Workspace>,
) -> Div {
    let provider = update.provider;
    let id = provider.as_str();
    let name = provider_cli_label(provider);
    let installed = update.installed.clone().unwrap_or_default();
    let latest = update.latest.clone().unwrap_or_default();
    let version_pair = format!("{installed} to {latest}");
    let header = confirm_provider_header(
        assets::provider_logo_path(provider),
        name,
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(6.0))
            .child(meta(installed))
            .child(meta("→"))
            .child(meta(latest).text_color(theme::rambutan_100())),
    );
    let choice = confirm_update_checkbox(id, name, UpdateChoice::Provider(provider), toggled, cx);
    let Some(command) = update.command_line() else {
        return div()
            .flex()
            .items_center()
            .px(px(12.0))
            .py(px(9.0))
            .gap(px(12.0))
            .child(choice)
            .child(header.min_w_0().flex_1());
    };
    // The header fits inside the list's 1px border at its outer corners.
    let inner_radius = px(UPDATE_PROVIDER_LIST_RADIUS_PX) - gpui::px(1.0);
    let toggle = focusable_control(
        div()
            .id(SharedString::from(format!("update-confirm-provider-{id}")))
            .debug_selector(move || format!("desktop-update-confirm-provider-{id}"))
            .min_w_0()
            .flex_1()
            .pl(px(11.0))
            .pr(px(11.0))
            .py(px(8.0))
            // Theme `disclosure`: the caret before the words, turning as it opens.
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(bruhs_ui::disclosure::DISCLOSURE_GAP_PX))
                    .child(bruhs_ui::disclosure::DisclosureCaret::new(
                        format!("update-confirm-provider-{id}-caret"),
                        expanded,
                    ))
                    .child(header.min_w_0().flex_1()),
            ),
        Role::Button,
        format!("{name} update command"),
        Interactivity::Enabled,
    )
    .aria_description(version_pair)
    .aria_expanded(expanded);
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .id(SharedString::from(format!("update-confirm-header-{id}")))
                .flex()
                .items_center()
                .pl(px(12.0))
                .when(last && !expanded, |el| el.rounded_b(inner_radius))
                .hover(|style| style.bg(theme::fill_hover()))
                .child(choice)
                .child(on_press_view(toggle, cx, move |ws, _, cx| {
                    if let Some(Overlay::UpdateConfirm {
                        expanded_commands, ..
                    }) = &mut ws.overlay
                    {
                        if !expanded_commands.remove(&provider) {
                            expanded_commands.insert(provider);
                        }
                        cx.notify();
                    }
                })),
        )
        .when(expanded, |row| {
            row.child(
                div()
                    .debug_selector(move || format!("desktop-update-confirm-command-{id}"))
                    .pl(px(72.0))
                    .pr(px(12.0))
                    .py(px(8.0))
                    .font_family(
                        crate::theme::FontFace::Code.with_default(SETTINGS_CODE_FONT_FAMILY),
                    )
                    .text_size(px(SETTINGS_META_TEXT_SIZE_PX))
                    .text_color(theme::rambutan_200())
                    .whitespace_normal()
                    .child(command),
            )
        })
}

fn confirm_provider_header(icon: &'static str, name: impl Into<SharedString>, version: Div) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(icon_svg(icon, theme::ICON_PX, theme::rambutan_300()).flex_shrink_0())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(SETTINGS_ROW_TITLE_TEXT_SIZE_PX))
                .text_color(theme::rambutan_100())
                .child(name.into()),
        )
        .child(version.max_w(relative(0.65)))
}

fn registry_status(row: &registry::Installed) -> String {
    match &row.state {
        registry::State::Update(agent) => format!("{} → {}", row.version(), agent.version),
        registry::State::Repair(_) => {
            format!("{} — Launcher missing or unavailable", row.version())
        }
        registry::State::Current => "Up to date".into(),
        registry::State::Installed => "Installed".into(),
        registry::State::Unavailable => "Unavailable on this device".into(),
        registry::State::Ahead => "Ahead of registry".into(),
        registry::State::UnknownVersion => "Versions could not be compared".into(),
    }
}

fn up_to_date_badge() -> AnyElement {
    bruhs_ui::badge::Badge::new("Up to date", bruhs_ui::badge::BadgeTone::Success)
        .icon(bruhs_ui::icons::CHECK)
        .inline()
        .into_any_element()
}

#[cfg(test)]
mod restart_tests {
    use super::{release, AppInstall, DesktopUpdates, UpdateTrack};
    use gpui::AppContext as _;

    #[gpui::test]
    fn failed_restart_skips_background_download_until_retry_or_a_new_version(
        cx: &mut gpui::TestAppContext,
    ) {
        // Staging reports progress from the desktop Tokio runtime to GPUI.
        cx.executor().allow_parking();
        let dir = bruhs_os::temp::tempdir().unwrap();
        let record = dir.path().join("update.install");
        std::fs::write(&record, "0.5.0\n0.6.0\nreplace\n").unwrap();
        cx.update(|cx| cx.set_global(crate::app_state::DesktopState::new().unwrap()));
        for (offered, retry) in [("0.6.0", false), ("0.6.0", true), ("0.7.0", false)] {
            let updates = cx.new(|cx| DesktopUpdates::new(UpdateTrack::Stable, cx));
            updates.update(cx, |updates, cx| {
                updates.bundle = Some(dir.path().join("Bruhs.app"));
                updates.last_restart_failure = release::FailedRestart::read(&record, "0.5.0");
                updates.report = Some(serde_json::from_value(serde_json::json!({
                    "checked_at": 0, "providers": [], "app": {
                        "state": "behind", "release": {
                            "current_version": "0.5.0", "latest_version": offered,
                            "download_url": "http://127.0.0.1:0/update.zip", "sha256": "0".repeat(64)
                        }
                    }
                })).unwrap());
                updates.stage_app_update(false, cx);
                if offered == "0.6.0" {
                    assert!(matches!(&updates.install, AppInstall::Failed { error, .. } if error.contains("Finder")));
                }
                if retry {
                    updates.stage_app_update(true, cx);
                }
                assert_eq!(matches!(updates.install, AppInstall::Staging { .. }), retry || offered == "0.7.0");
            });
        }
    }
}
