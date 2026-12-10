//! Launch-check hooks driven by `BRUHS_DESKTOP_*SMOKE*` environment
//! variables (see `src/smoke.rs`). Debug builds only: a release build has no
//! way to auto-drive the window.

use super::*;
use bruhs_ui::zoom::px;

/// One key press after another, each once the window has drawn the last
/// one's effect, as typing gives it: a key down, then the key up that
/// clicks a focused button.
fn press_keys(keys: Vec<Keystroke>, window: &mut Window, cx: &mut App) {
    let mut keys = keys.into_iter();
    let Some(keystroke) = keys.next() else {
        return;
    };
    window.dispatch_keystroke(keystroke.clone(), cx);
    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
    let rest: Vec<Keystroke> = keys.collect();
    if !rest.is_empty() {
        window.on_next_frame(move |window, _cx| {
            window.on_next_frame(move |window, cx| press_keys(rest, window, cx));
        });
    }
}

impl Workspace {
    /// `BRUHS_DESKTOP_COMMANDS_SMOKE`: a fresh project-less chat, made
    /// active. Returns its view.
    pub fn smoke_new_chat(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<Entity<ChatView>> {
        self.new_general_thread(window, cx);
        self.smoke_active_chat()
    }

    /// The active thread's chat view and id.
    pub fn smoke_active_chat(&self) -> Option<Entity<ChatView>> {
        self.active_thread().map(|thread| thread.chat.clone())
    }

    /// The active thread's id.
    pub fn smoke_active_id(&self) -> Option<String> {
        self.active_thread_id.clone()
    }

    /// `BRUHS_DESKTOP_THREADS_SMOKE`: never ask, so a message between threads
    /// needs no click.
    pub fn smoke_bypass_permissions(&mut self, cx: &mut Context<'_, Self>) {
        self.set_permission_mode(PermissionMode::BypassPermissions, cx);
    }

    /// `BRUHS_DESKTOP_THREADS_SMOKE`: a role for the agent to start a thread
    /// with, as Settings would save it.
    pub fn smoke_add_role(
        &mut self,
        name: &str,
        model: &str,
        instructions: &str,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(id) = self.roles.add(name) {
            self.roles.update(&id, |role| {
                role.model = Some(model.to_string());
                role.instructions = instructions.to_string();
            });
            self.stamp_run_prefs_on_threads(cx);
        }
    }

    /// `BRUHS_DESKTOP_THREADS_SMOKE`: the chat of the thread titled `title`.
    pub fn smoke_chat_titled(&self, title: &str, cx: &App) -> Option<Entity<ChatView>> {
        self.threads
            .iter()
            .map(|thread| &thread.chat)
            .find(|chat| chat.read(cx).thread_title == title)
            .cloned()
    }

    /// Id of the active terminal session (`BRUHS_DESKTOP_TERMINAL_SMOKE`).
    pub fn terminal_active_id(&self, cx: &App) -> Option<String> {
        self.terminal_panel.read(cx).active_id().map(str::to_string)
    }

    /// `BRUHS_DESKTOP_TERMINAL_SMOKE`: show the Settings page.
    pub fn smoke_open_settings(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.open_settings(&OpenSettings, window, cx);
    }

    /// End of a smoke run: drop the fixture thread a scene created.
    pub fn smoke_cleanup(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(id) = self.smoke_thread_id.take() {
            self.delete_thread_by_id(&id, cx);
            if let Some(previous) = self.smoke_previous_active_id.take() {
                if self.threads.iter().any(|thread| thread.id == previous) {
                    self.active_thread_id = Some(previous);
                    self.persist_and_notify(cx);
                }
            }
        }
    }

    /// Thread of the last card in the sidebar list, folds included.
    fn smoke_bottom_card_id(&self, cx: &App) -> Option<String> {
        let shelves = self.sidebar_shelves(cx);
        let bottom = [
            (&shelves.settled, self.sidebar_settled_open),
            (&shelves.snoozed, self.sidebar_snoozed_open),
            (&shelves.working, self.sidebar_working_open),
            (&shelves.active, true),
            (&shelves.pinned, true),
        ]
        .into_iter()
        .find_map(|(threads, open)| open.then(|| threads.last()).flatten())
        .map(|thread| thread.id.clone());
        bottom
    }

    /// The crew page on screen: view, page agent and shown name.
    pub fn smoke_crew_report(&self, cx: &App) -> String {
        let panel = self.reactive_automations.read(cx);
        format!(
            "view={:?} page={:?} name={:?}",
            self.active_view,
            panel.bruh_page_agent(),
            panel.smoke_bruh_name(),
        )
    }

    /// `import-export-ready`: a read of ChatGPT and Grok chats, as the web's
    /// `task-10-check` captures show it. Its id is no batch id, so closing
    /// the dialog sends nothing.
    fn smoke_export_fixture(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        use bruhs_models::imports::{BatchCounts, ImportBatch, ImportJob, ImportJobState};
        use bruhs_models::logic::portable::{ImportCandidate, ImportSource};
        const WEEK_MS: i64 = 7 * 86_400_000;
        let now = EpochMs::now().as_millis();
        let row = |source, id: &str, title: &str, weeks: i64| ImportCandidate {
            source,
            id: id.into(),
            title: title.into(),
            cwd: None,
            updated_at: EpochMs::saturating_from_i64(now - weeks * WEEK_MS),
            provider: None,
            session_id: None,
            model: None,
        };
        let batch = ImportBatch {
            id: "smoke-export-fixture".into(),
            candidates: vec![
                row(ImportSource::Grok, "g1", "Read this file please.", 28),
                row(ImportSource::Grok, "g2", "Looping parents", 28),
                row(ImportSource::Grok, "g3", "Bread starter", 29),
                row(ImportSource::Grok, "g4", "Weekend in Lisbon", 29),
                row(ImportSource::ChatGpt, "c1", "Kitchen layout", 52),
                row(ImportSource::ChatGpt, "c2", "Balcony herbs", 53),
                row(ImportSource::ChatGpt, "c3", "Tax questions", 60),
                row(ImportSource::ChatGpt, "c4", "Rocket notes", 61),
            ],
            counts: BatchCounts {
                conversations: 8,
                skipped_empty: 1,
                skipped_unknown: 1,
                dropped_branches: 3,
                ..BatchCounts::default()
            },
            warnings: vec![bruhs_models::imports::GROK_BEST_EFFORT.to_owned()],
            best_effort: true,
            ..ImportBatch::default()
        };
        // Its chats come in from the fixture itself, so Import all runs
        // (`import-export-ready;key:tab tab enter`) with no server.
        let rows = std::rc::Rc::new(batch.candidates.clone());
        self.import_picker.export.calls = Some(import_ui::export_tab::ExportCalls {
            read: std::rc::Rc::new(|_paths: Vec<String>, _cx: &App| {
                Task::ready(Err(bruhs_models::imports::IMPORT_FAILED.to_owned()))
            }),
            job: std::rc::Rc::new(|_id: String, _cx: &App| {
                Task::ready(Err(bruhs_models::imports::IMPORT_GONE.to_owned()))
            }),
            thread: std::rc::Rc::new(
                move |(source, _batch, id): (ImportSource, String, String), _cx: &App| {
                    let row = rows.iter().find(|row| row.source == source && row.id == id);
                    Task::ready(
                        row.map(|row| {
                            bruhs_models::logic::portable::ImportedThread::new(
                                row.clone(),
                                Vec::new(),
                            )
                        })
                        .ok_or_else(|| bruhs_models::imports::IMPORT_GONE.to_owned()),
                    )
                },
            ),
            discard: std::rc::Rc::new(|_id: String| {}),
        });
        self.import_picker.export.job = Some(ImportJob {
            id: batch.id.clone(),
            state: ImportJobState::Ready {
                batch: Box::new(batch),
            },
        });
        self.focus_export_control(import_ui::export_tab::ExportFocus::Search, window, cx);
        cx.notify();
    }

    fn smoke_sidebar_pin(&self, window: &Window, release: bool) -> bool {
        let viewport = self.sidebar_viewport.borrow();
        let (Some(first), Some(second)) = (
            viewport.list.bounds_for_item(0),
            viewport.list.bounds_for_item(1),
        ) else {
            return false;
        };
        let from = second.center();
        let to = point(first.center().x, first.top() + px(4.));
        window.on_next_frame(move |window, cx| {
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    position: from,
                    modifiers: Modifiers::default(),
                    button: MouseButton::Left,
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            let move_pointer = |position| {
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    modifiers: Modifiers::default(),
                    pressed_button: Some(MouseButton::Left),
                })
            };
            window.dispatch_event(move_pointer(point(from.x + px(8.), from.y)), cx);
            window.on_next_frame(move |window, cx| {
                if !cx.has_active_drag() {
                    eprintln!("sidebar smoke: drag did not start at {from:?}");
                    return;
                }
                window.dispatch_event(move_pointer(to), cx);
                if release {
                    window.dispatch_event(
                        PlatformInput::MouseUp(MouseUpEvent {
                            position: to,
                            modifiers: Modifiers::default(),
                            button: MouseButton::Left,
                            click_count: 1,
                        }),
                        cx,
                    );
                }
                eprintln!("sidebar smoke: from={from:?} to={to:?} released={release}");
            });
        });
        true
    }

    /// `inbox-fixture`: sample Inbox accounts with no server or keychain.
    /// Sample Inbox conversations for the `inbox-sample` scene.
    fn smoke_inbox_sample(&mut self) {
        use bruhs_models::{InboxConversation, InboxMessage, InboxParticipant, InboxSource};
        let now = EpochMs::now().as_millis();
        let minute = 60_000;
        let samples: [(InboxSource, &str, &str, &str, &str, i64); 8] = [
            (
                InboxSource::Email,
                "Ada Lovelace",
                "ada@example.com",
                "Notes on the analytical engine",
                "I wrote up the notes on Menabrea's paper. Could you read the section on loops before Friday?",
                5,
            ),
            (
                InboxSource::Slack,
                "Grace Hopper",
                "#compilers",
                "Standup moved to 10:30",
                "Heads up: standup is at 10:30 tomorrow, the room is booked before that.",
                42,
            ),
            (
                InboxSource::Email,
                "Margaret Hamilton",
                "margaret@example.com",
                "Re: Priority display review for the landing software, with the restart cases and the alarm table attached",
                "The 1202 alarm table is attached. The restart cases still need a second pair of eyes.",
                180,
            ),
            (
                InboxSource::IMessage,
                "Alan Turing",
                "+44 20 7946 0000",
                "",
                "Dinner Thursday?",
                600,
            ),
            (
                InboxSource::Discord,
                "Katherine Johnson",
                "orbits",
                "Trajectory check",
                "Ran the numbers by hand, they match the machine output.",
                1_500,
            ),
            (
                InboxSource::X,
                "Linus",
                "@linus",
                "",
                "Shipped the patch, thanks for the review.",
                3_000,
            ),
            (
                InboxSource::Email,
                "Barbara Liskov",
                "barbara@example.com",
                "Substitution examples",
                "Here are three examples for the talk.",
                6_000,
            ),
            (
                InboxSource::Import,
                "Dennis Ritchie",
                "dmr",
                "Old thread about C",
                "Imported from an old archive.",
                20_000,
            ),
        ];
        for (n, (source, name, address, subject, body, ago)) in samples.into_iter().enumerate() {
            let at = now - ago * minute;
            let mut conversation = InboxConversation::new(
                source,
                subject,
                vec![InboxParticipant {
                    id: format!("sample-participant-{n}"),
                    display_name: name.into(),
                    address: address.into(),
                    person_id: None,
                }],
                at,
            );
            conversation.receive(InboxMessage::incoming(name, body, at));
            match n {
                1 | 4 | 6 => conversation.mark_read(true),
                _ => {}
            }
            if n == 2 {
                conversation.upsert_draft("Thanks, I'll look at the restart cases today.", at);
            }
            if n == 5 {
                conversation.snoozed_until_ms = Some(now + 600 * minute);
            }
            if n == 7 {
                conversation.archived = true;
            }
            self.inbox_conversations.push(conversation);
        }
    }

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

    /// `BRUHS_DESKTOP_SMOKE_SCENE`: put the window in one named state for a
    /// comparison screenshot. Returns false for an unknown scene.
    pub fn smoke_scene(
        &mut self,
        scene: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        match scene {
            // Ready tasks, then Plan my day: Calendar's review, or (a few
            // seconds later, once the view change is saved) the applied plan
            // with Keep and Undo.
            "plan-day" | "plan-day-applied" => {
                let task = |id: &str, title: &str, priority| DesktopWorkItem {
                    source: None,
                    id: id.into(),
                    project_id: None,
                    title: title.into(),
                    description: None,
                    status: DesktopWorkItemStatus::Todo,
                    priority,
                    due_date: None,
                    planning: WorkItemPlanning::default(),
                    updated_at: EpochMs::now(),
                };
                self.work_items = vec![
                    task("p1", "Draft the launch post", DesktopPriority::Urgent),
                    task("p2", "Review the onboarding PR", DesktopPriority::High),
                    task("p3", "Tidy the roadmap", DesktopPriority::Medium),
                ];
                self.plan_my_day(window, cx);
                if scene == "plan-day-applied" {
                    cx.spawn(async move |workspace, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(3))
                            .await;
                        let _ = workspace.update(cx, |workspace, cx| {
                            workspace.apply_desktop_day_plan(cx);
                        });
                    })
                    .detach();
                }
            }
            // Overdue and waiting work: Tasks' Overdue or Waiting on view.
            "tasks-overdue" | "tasks-waiting" => {
                let today = Zoned::now().date();
                let due = |days: i64| {
                    (today - Span::days(days))
                        .format(DESKTOP_DATE_FORMAT)
                        .to_string()
                };
                let task = |id: &str, title: &str, due: Option<String>, waiting: Option<&str>| {
                    DesktopWorkItem {
                        source: None,
                        id: id.into(),
                        project_id: None,
                        title: title.into(),
                        description: None,
                        status: DesktopWorkItemStatus::Todo,
                        priority: DesktopPriority::Medium,
                        due_date: due,
                        planning: WorkItemPlanning {
                            waiting_on: waiting.map(Into::into),
                            ..WorkItemPlanning::default()
                        },
                        updated_at: EpochMs::now(),
                    }
                };
                self.work_items = vec![
                    task("o1", "Send the invoice", Some(due(3)), None),
                    task("o2", "Renew the domain", Some(due(1)), None),
                    task("o3", "Book the venue", Some(due(-4)), None),
                    task("w1", "Sign off the logo", None, Some("Grace")),
                    task("w2", "Merge the API change", None, Some("Ada's review")),
                ];
                self.activate_primary_view(AppView::Tasks, window, cx);
                let view = if scene == "tasks-overdue" {
                    tasks_sidebar_ui::TaskView::Overdue
                } else {
                    tasks_sidebar_ui::TaskView::WaitingOn
                };
                self.select_task_view(view, cx);
            }
            // Meetings with summaries and people with follow ups: Meetings'
            // Follow ups or Decisions view.
            "meetings-follow-ups" | "meetings-decisions" => {
                use bruhs_models::{
                    Meeting, MeetingSummary, ObservationKind, PersonObservation, PersonProfile,
                };
                let now_ms = EpochMs::now().as_f64();
                let meeting = |id: &str, title: &str, hours_ago: f64, decisions: &[&str]| {
                    let mut meeting = Meeting::new(title, now_ms - hours_ago * 3_600_000.0);
                    meeting.id = id.into();
                    meeting.status = bruhs_models::MeetingStatus::Ended;
                    meeting.summary = Some(MeetingSummary {
                        tldr: String::new(),
                        action_items: vec![],
                        decisions: decisions.iter().map(|d| (*d).into()).collect(),
                        topics: vec![],
                        generated_by: "smoke".into(),
                        generated_at: 1,
                    });
                    meeting
                };
                let person = |id: &str, name: &str, at: &str, hours_ago: f64, text: &str| {
                    let mut person = PersonProfile::new(name);
                    person.id = id.into();
                    person.observations.push(PersonObservation {
                        at_meeting_id: at.into(),
                        kind: ObservationKind::ActionItemOwner,
                        text: text.into(),
                        created_at: EpochMs::saturating_from_f64(now_ms - hours_ago * 3_600_000.0)
                            .as_millis(),
                    });
                    person
                };
                self.meetings_hub.update(cx, |hub, _| {
                    hub.meetings = vec![
                        meeting(
                            "m1",
                            "Roadmap review",
                            2.0,
                            &["Ship the beta on Friday", "Drop the legacy importer"],
                        ),
                        meeting("m2", "Design crit", 30.0, &["Keep the mono type scale"]),
                    ];
                    hub.people = vec![
                        person("ada", "Ada", "m1", 2.0, "Send the launch notes").into(),
                        person("grace", "Grace", "m2", 30.0, "Share the icon set").into(),
                    ];
                });
                self.meetings_view = if scene == "meetings-follow-ups" {
                    meetings_sidebar_ui::MeetingsView::FollowUps
                } else {
                    meetings_sidebar_ui::MeetingsView::Decisions
                };
                self.active_view = AppView::Meetings;
                cx.notify();
            }
            "knowledge" => self.activate_sidebar_view(AppView::Knowledge, window, cx),
            "crew" => self.activate_sidebar_view(AppView::Crew, window, cx),
            "automations" => self.activate_sidebar_view(AppView::Automations, window, cx),
            "sidebar-pin-preview" | "sidebar-pin-drop" => {
                return self.smoke_sidebar_pin(window, scene == "sidebar-pin-drop");
            }
            "sidebar-card-hover" => {
                let Some(row) = self.sidebar_viewport.borrow().list.bounds_for_item(1) else {
                    return false;
                };
                let position = row.center();
                window.on_next_frame(move |window, cx| {
                    window.dispatch_event(
                        PlatformInput::MouseMove(MouseMoveEvent {
                            position,
                            modifiers: Modifiers::default(),
                            pressed_button: None,
                        }),
                        cx,
                    );
                    eprintln!("sidebar smoke: hover={position:?}");
                });
            }
            "tasks" => self.activate_primary_view(AppView::Tasks, window, cx),
            // Projects with open tasks, one chosen: the Tasks sidebar's
            // rows and counts.
            "tasks-projects" => {
                let project = |id: &str, name: &str| DesktopProject {
                    id: id.into(),
                    name: name.into(),
                };
                self.projects = vec![
                    project("launch", "Launch"),
                    project("site", "Marketing site"),
                    project("research", "Transcription research"),
                ];
                let task = |id: &str, title: &str, project: &str, status| DesktopWorkItem {
                    source: None,
                    id: id.into(),
                    project_id: Some(project.into()),
                    title: title.into(),
                    description: None,
                    status,
                    priority: DesktopPriority::None,
                    due_date: None,
                    planning: WorkItemPlanning::default(),
                    updated_at: EpochMs::now(),
                };
                self.work_items = vec![
                    task(
                        "t1",
                        "Write release notes",
                        "launch",
                        DesktopWorkItemStatus::Todo,
                    ),
                    task(
                        "t2",
                        "Record the demo",
                        "launch",
                        DesktopWorkItemStatus::InProgress,
                    ),
                    task(
                        "t3",
                        "Ship the build",
                        "launch",
                        DesktopWorkItemStatus::Done,
                    ),
                    task("t4", "Hero copy", "site", DesktopWorkItemStatus::Todo),
                    task(
                        "t5",
                        "Benchmark whisper",
                        "research",
                        DesktopWorkItemStatus::Backlog,
                    ),
                ];
                self.selected_project_id = Some("launch".into());
                self.activate_primary_view(AppView::Tasks, window, cx);
            }
            "calendar" => self.activate_primary_view(AppView::Calendar, window, cx),
            "calendar-week" | "calendar-day" => {
                self.activate_primary_view(AppView::Calendar, window, cx);
                let mode = if scene == "calendar-week" {
                    DesktopCalendarMode::Week
                } else {
                    DesktopCalendarMode::Day
                };
                self.set_calendar_mode(mode, cx);
            }
            "terminal" => self.activate_primary_view(AppView::Terminal, window, cx),
            "command-bar" => self.focus_command_bar(&FocusCommandBar, window, cx),
            "model-picker" => self.toggle_model_picker(&ToggleModelPicker, window, cx),
            "project-picker" => self.open_project_picker(&OpenProjectPicker, window, cx),
            "import-thread" => self.open_import_thread(&ImportThread, window, cx),
            // The Export file tab: its start, and a ready read with Grok's
            // best-effort note (a fixture; nothing reaches the server).
            "import-export" | "import-export-ready" => {
                self.open_import_thread(&ImportThread, window, cx);
                self.set_import_tab(import_ui::ImportTab::Export, window, cx);
                if scene == "import-export-ready" {
                    self.smoke_export_fixture(window, cx);
                }
            }
            "task-create" => self.open_task_create(window, cx),
            "event-create" => self.open_event_create(None, window, cx),
            "meetings" => self.open_meetings_list(cx),
            // Folders, notes and meetings, with the calendar's next events:
            // the Meetings sidebar and a folder's page.
            "meetings-folders" | "meetings-all" | "meeting-folder-menu" | "meeting-note-bar" => {
                let now_ms = EpochMs::now().as_millis();
                let meeting = |id: &str, title: &str, ago_hours: i64| {
                    let start = now_ms - ago_hours * 3_600_000;
                    let mut meeting = bruhs_models::Meeting::new(
                        title,
                        bruhs_models::num::ToFloatLossy::to_f64_lossy(start),
                    );
                    meeting.id = id.into();
                    meeting.status = bruhs_models::MeetingStatus::Ended;
                    meeting.ended_at_ms = Some(bruhs_models::num::ToFloatLossy::to_f64_lossy(
                        start + 1_800_000,
                    ));
                    meeting
                };
                self.meetings_hub.update(cx, |hub, _| {
                    hub.meetings = vec![
                        meeting("m1", "Design review", 2),
                        meeting("m2", "Launch sync", 26),
                        meeting("m3", "1:1 with Sam", 50),
                    ];
                });
                let note = |id: &str, title: &str| bruhs_models::MeetingNote {
                    id: id.into(),
                    title: title.into(),
                    body: "Follow up on the open questions.".into(),
                    created_at: now_ms,
                    updated_at: now_ms,
                    recording_id: None,
                };
                self.meeting_notes = vec![
                    note("n1", "Design review follow-ups"),
                    note("n2", "Hiring loop"),
                ];
                let mut design = bruhs_models::MeetingFolder::new("design", "Design");
                design.toggle(bruhs_models::MeetingFolderItem::Meeting("m1".into()));
                design.toggle(bruhs_models::MeetingFolderItem::Note("n1".into()));
                let mut launch = bruhs_models::MeetingFolder::new("launch", "Launch");
                launch.toggle(bruhs_models::MeetingFolderItem::Meeting("m2".into()));
                self.meeting_folders = vec![design, launch];
                let now = Zoned::now().datetime();
                let event =
                    |id: &str, title: &str, start: DateTime, minutes: i64| DesktopCalendarEvent {
                        id: id.into(),
                        title: title.into(),
                        start_at: start,
                        end_at: start + Span::minutes(minutes),
                        ..Default::default()
                    };
                self.calendar_events = vec![
                    event("e1", "Standup", now - Span::minutes(10), 30),
                    event("e2", "Customer call", now + Span::hours(2), 45),
                    event(
                        "e3",
                        "Planning",
                        at_hour(now.date() + Span::days(1), 10),
                        60,
                    ),
                ];
                self.meetings_view = if scene == "meetings-folders" {
                    meetings_sidebar_ui::MeetingsView::Folder("design".into())
                } else {
                    meetings_sidebar_ui::MeetingsView::All
                };
                self.active_view = AppView::Meetings;
                if scene == "meeting-folder-menu" {
                    self.open_meeting_detail("m1".into(), cx);
                    self.meeting_folder_menu_open = true;
                }
                if scene == "meeting-note-bar" {
                    self.open_local_meeting_note("n1".into(), window, cx);
                }
                cx.notify();
            }
            "meeting-detail" => {
                // The first meeting the hub has loaded, else the list.
                let first = self
                    .meetings_hub
                    .read(cx)
                    .meetings
                    .first()
                    .map(|m| m.id.clone());
                match first {
                    Some(id) => self.open_meeting_detail(id, cx),
                    None => self.open_meetings_list(cx),
                }
            }
            "people" => self.activate_sidebar_view(AppView::People, window, cx),
            "codex-login" => {
                if let Some(chat) = self.active_thread().map(|thread| thread.chat.clone()) {
                    chat.update(cx, |chat, cx| chat.smoke_start_codex_login(cx));
                }
            }
            "codex-report" => {
                if let Some(chat) = self.active_thread().map(|thread| thread.chat.clone()) {
                    eprintln!(
                        "BRUHS_DESKTOP_SMOKE codex {}",
                        chat.read(cx).smoke_codex_auth()
                    );
                }
            }
            // The first profile opened, as a click on its name does.
            "person-expand" => {
                self.activate_sidebar_view(AppView::People, window, cx);
                if let Some(id) = self
                    .meetings_hub
                    .read(cx)
                    .people
                    .first()
                    .map(|p| p.id.clone())
                {
                    self.expanded_person_id = Some(id.clone());
                    self.load_relationship_inputs(&id, window, cx);
                }
            }
            // Life opens on Finance; this is its Health tab, to compare with
            // the web's.
            "whiteboards" => {
                self.activate_sidebar_view(AppView::Whiteboards { board_id: None }, window, cx);
            }
            "life-health" => {
                self.activate_sidebar_view(AppView::Life, window, cx);
                self.life_tab = DesktopLifeTab::Health;
                cx.notify();
            }
            "meeting-suggestions" => {
                self.open_meetings_list(cx);
                self.smoke_meeting_suggestions(cx);
            }
            "updates" => {
                self.open_settings(&OpenSettings, window, cx);
                self.set_settings_section(SettingsSection::Updates, cx);
            }
            "settings-about" => {
                self.open_settings(&OpenSettings, window, cx);
                self.set_settings_section(SettingsSection::About, cx);
            }
            "search" => self.activate_sidebar_view(AppView::Search, window, cx),
            // Agent workflows with the MCP connection on, to compare with the
            // web (PARITY-05); a client then connects through its file.
            "workbench" => self.activate_sidebar_view(AppView::Workbench, window, cx),
            // Verification's Use in composer pressed inside the embedded
            // Workbench page (PARITY-04): the draft must reach the composer
            // through the page's own `window.ipc` relay.
            "workbench-use-draft" => {
                let script = r#"(() => {
  location.hash = '#verification';
  const deadline = Date.now() + 20000;
  (function step() {
    const doc = document.getElementById('panel').contentDocument;
    const box = doc && doc.getElementById('draft');
    const use = doc && doc.getElementById('use-draft');
    if (box && use && !use.hidden) {
      box.value = 'Ship the launch post on Friday.';
      use.click();
      return;
    }
    if (Date.now() < deadline) setTimeout(step, 200);
  })();
})();"#;
                let result = self
                    .workbench_panel
                    .as_ref()
                    .ok_or_else(|| "Workbench is not open".to_string())
                    .and_then(|panel| panel.read(cx).smoke_evaluate(script, cx));
                eprintln!("BRUHS_DESKTOP_SMOKE workbench-use-draft {result:?}");
            }
            // A change that must be saved, and the save strip's Retry: for the
            // failed-save comparison (PARITY-04).
            "smoke-edit" => {
                let on = self.automation_state.permissions.allows(
                    bruhs_models::AgentDomain::Tasks,
                    bruhs_models::AgentAccess::Write,
                );
                self.automation_state.permissions.set(
                    bruhs_models::AgentDomain::Tasks,
                    bruhs_models::AgentAccess::Write,
                    !on,
                );
                self.persist_and_notify(cx);
            }
            "retry-save" => self.persist_and_notify(cx),
            // `toggle-grant:Calendar`: flip a domain's Write grant and save.
            scene if scene.starts_with("toggle-grant:") => {
                let label = scene.trim_start_matches("toggle-grant:");
                if let Some(domain) = bruhs_models::AgentDomain::ALL
                    .into_iter()
                    .find(|domain| domain.label() == label)
                {
                    let access = bruhs_models::AgentAccess::Write;
                    let on = self.automation_state.permissions.allows(domain, access);
                    self.automation_state.permissions.set(domain, access, !on);
                    self.persist_and_notify(cx);
                }
            }

            "save-report" => eprintln!(
                "BRUHS_DESKTOP_SMOKE save status={:?} tasks_write={}",
                self.save_status,
                self.automation_state.permissions.allows(
                    bruhs_models::AgentDomain::Tasks,
                    bruhs_models::AgentAccess::Write
                )
            ),
            "composer-report" => {
                let text = self
                    .smoke_active_chat()
                    .map(|chat| chat.read(cx).input_state.read(cx).value().to_string());
                eprintln!(
                    "BRUHS_DESKTOP_SMOKE composer view={:?} text={text:?}",
                    self.active_view
                );
            }
            // The foot of Agent workflows' cards (jobs, audit, safety and
            // history) where the web page ends, above desktop's Phone access.
            "automations-grid-bottom" => {
                let scroll = &self.automations_scroll;
                let grid = if self.automation_error.is_some() {
                    3
                } else {
                    2
                };
                // From the page's foot, back up past Phone access and its gap.
                if let Some(mobile) = scroll.bounds_for_item(grid + 1) {
                    let max = scroll.max_offset();
                    let up = mobile.size.height + px(12.0);
                    scroll.set_offset(point(px(0.0), -(max.y - up).max(px(0.0))));
                    cx.notify();
                }
            }
            "mcp-off" => {
                self.activate_sidebar_view(AppView::Automations, window, cx);
                self.automations_scroll.scroll_to_top_of_item(1);
            }
            #[cfg(unix)]
            "mcp-copied" => {
                self.activate_sidebar_view(AppView::Automations, window, cx);
                self.smoke_mcp_copied(cx);
                self.automations_scroll.scroll_to_top_of_item(1);
            }
            #[cfg(unix)]
            "mcp-undo-requested" => {
                self.activate_sidebar_view(AppView::Automations, window, cx);
                self.smoke_mcp_undo_requested(cx);
                self.automations_scroll.scroll_to_top_of_item(1);
            }
            #[cfg(unix)]
            "mcp-connected" => {
                self.activate_sidebar_view(AppView::Automations, window, cx);
                self.enable_mcp_bridge(cx);
                // The panel is the page's second item, after the crew. Repeat
                // the scene (`mcp-connected;mcp-connected`) once the crew has
                // loaded, since that moves the panel down.
                self.automations_scroll.scroll_to_top_of_item(1);
            }
            "search-query" => {
                self.activate_sidebar_view(AppView::Search, window, cx);
                self.search_query_input
                    .update(cx, |input, cx| input.set_value("fix", window, cx));
                self.meetings_hub
                    .update(cx, |hub, cx| hub.ensure_search_cache(cx));
            }
            "event-picker" => {
                self.open_event_create(None, window, cx);
                self.toggle_date_picker(date_picker_ui::DatePickerTarget::EventStart, window, cx);
            }
            "settings" => self.open_settings(&OpenSettings, window, cx),
            // Calendar's Plan my day, Apply plan and Undo (TODAY-01), and
            // what they left: the plan, its Undo receipt, the focus blocks
            // and the tasks' links.
            "today-plan" => self.draft_desktop_day_plan(cx),
            "today-apply" => self.apply_desktop_day_plan(cx),
            "today-undo" => self.undo_desktop_day_plan(cx),
            "today-report" => {
                let blocks = self.calendar_events.len();
                let links: Vec<(String, usize)> = self
                    .work_items
                    .iter()
                    .map(|task| (task.title.clone(), task.planning.time_block_event_ids.len()))
                    .collect();
                eprintln!(
                    "BRUHS_DESKTOP_SMOKE today proposal={:?} applied={} events={blocks} links={links:?} error={:?} busy={} save={:?}",
                    self.day_plan_proposal.as_ref().map(|plan| plan.blocks.len()),
                    self.day_plan_undo.is_some(),
                    self.day_plan_error,
                    self.day_plan_busy(),
                    self.save_status,
                );
            }
            // Inbox (INBOX-06, INBOX-11): the list, the import form, a reply
            // draft saved as Save draft does, the delete dialog, and focus
            // in the search field or the reply box.
            "inbox" => self.open_inbox_view(window, cx),
            // INBOX-12: conversations with a long sender and subject, then
            // the first one opened; `zoom:2` sets 200% text.
            "inbox-long" => {
                let long = |id: &str, subject: &str, sender: &str, at: i64| {
                    let mut conversation = bruhs_models::InboxConversation::new(
                        bruhs_models::InboxSource::Email,
                        subject,
                        vec![bruhs_models::InboxParticipant {
                            id: format!("participant-{id}"),
                            display_name: sender.into(),
                            address: String::new(),
                            person_id: None,
                        }],
                        at,
                    );
                    conversation.id = id.into();
                    conversation.receive(bruhs_models::InboxMessage::incoming(
                        sender,
                        format!("{subject}? Could you send the totals by Friday."),
                        at,
                    ));
                    conversation
                };
                let now = EpochMs::now().as_millis();
                self.inbox_conversations = vec![
                    long(
                        "long",
                        "Re: Re: Fwd: the quarterly reconciliation of every outstanding \
                         invoice across all four regional offices",
                        "Maximiliana Wolfeschlegelsteinhausenbergerdorff of Accounts Receivable",
                        now,
                    ),
                    long("brief", "The brief", "Grace", now.saturating_sub(60_000)),
                ];
                self.open_inbox_view(window, cx);
            }
            // Spreads the conversations over accounts, after `inbox-long`.
            "inbox-accounts" => {
                let accounts = [
                    (bruhs_models::InboxSource::Email, "work@example.com"),
                    (bruhs_models::InboxSource::Email, "home@example.com"),
                    (bruhs_models::InboxSource::Slack, ""),
                ];
                let now = EpochMs::now().as_millis();
                for (index, (source, label)) in accounts.into_iter().enumerate() {
                    let at = now.saturating_sub(120_000 * i64::try_from(index).unwrap_or(0));
                    let mut conversation = bruhs_models::InboxConversation::new(
                        source,
                        "Weekly sync",
                        vec![bruhs_models::InboxParticipant {
                            id: format!("participant-sync-{index}"),
                            display_name: "Lin".into(),
                            address: String::new(),
                            person_id: None,
                        }],
                        at,
                    );
                    conversation.id = format!("sync-{index}");
                    conversation.account_label = label.into();
                    conversation.receive(bruhs_models::InboxMessage::incoming(
                        "Lin",
                        "Moving the sync to Thursday.",
                        at,
                    ));
                    self.inbox_conversations.push(conversation);
                }
                if let Some(first) = self.inbox_conversations.first_mut() {
                    first.account_label = "work@example.com".into();
                }
                self.open_inbox_view(window, cx);
            }
            "inbox-open-first" => {
                if let Some(id) = self.inbox_conversations.first().map(|c| c.id.clone()) {
                    self.select_inbox_conversation(&id, window, cx);
                }
            }
            scene if scene.starts_with("zoom:") => {
                if let Ok(zoom) = scene.trim_start_matches("zoom:").parse::<f32>() {
                    self.set_zoom(zoom, window, cx);
                }
            }
            "inbox-import" => self.start_inbox_import(window, cx),
            // The import form after Import was pressed with it empty.
            "inbox-import-submit" => self.save_inbox_import(window, cx),
            "inbox-delete" => self.request_record_delete(window, cx),
            "inbox-focus-search" => {
                let input = self.inbox_search_input.clone();
                input.update(cx, |input, cx| input.focus(window, cx));
            }
            "inbox-focus-reply" => {
                let input = self.inbox_reply_input.clone();
                input.update(cx, |input, cx| input.focus(window, cx));
            }
            scene if scene.starts_with("inbox-draft:") => {
                let text = scene.trim_start_matches("inbox-draft:").to_string();
                self.inbox_reply_input
                    .update(cx, |input, cx| input.set_value(text, window, cx));
                self.save_inbox_draft(cx);
            }
            // The open conversation with the text after the colon logged
            // as a reply.
            scene if scene.starts_with("inbox-log:") => {
                let text = scene.trim_start_matches("inbox-log:").to_string();
                self.inbox_reply_input
                    .update(cx, |input, cx| input.set_value(text, window, cx));
                self.send_inbox_draft(window, cx);
            }
            // The open conversation's sender added to People and linked.
            "inbox-link-person" => {
                let name = match &self.active_view {
                    AppView::ConversationDetail { conversation_id } => self
                        .inbox_conversations
                        .iter()
                        .find(|conversation| conversation.id == *conversation_id)
                        .and_then(|conversation| conversation.participants.first())
                        .map(|participant| participant.display_name.clone()),
                    _ => None,
                };
                if let Some(name) = name {
                    let person = bruhs_models::PersonProfile::new(name);
                    let id = person.id.clone();
                    self.meetings_hub.update(cx, |hub, _| {
                        hub.people.push(std::sync::Arc::new(person));
                    });
                    self.link_current_conversation_person(&id, cx);
                }
            }
            "inbox-report" => {
                let draft = match &self.active_view {
                    AppView::ConversationDetail { conversation_id } => self
                        .inbox_conversations
                        .iter()
                        .find(|conversation| conversation.id == *conversation_id)
                        .map(|conversation| conversation.draft_body().to_string()),
                    _ => None,
                };
                eprintln!(
                    "BRUHS_DESKTOP_SMOKE inbox view={:?} draft={draft:?} reply={:?} save={:?}",
                    self.active_view,
                    self.inbox_reply_input.read(cx).value(),
                    self.save_status,
                );
            }
            // `key:shift-tab`: key presses delivered through gpui's own
            // dispatch, inside this window (no OS event), as if typed: Tab
            // moves focus and shows its ring, Enter on a button presses it
            // (gpui clicks on the key up).
            scene if scene.starts_with("key:") => {
                let keys: Vec<Keystroke> = scene
                    .trim_start_matches("key:")
                    .split_whitespace()
                    .filter_map(|key| Keystroke::parse_with_os(key, keybindings_ui::host_os()).ok())
                    .collect();
                window.defer(cx, move |window, cx| press_keys(keys, window, cx));
            }
            // The crew: a bruh's page on its Chat or Settings tab, and the
            // New bruh dialog (web-vs-desktop crew comparison).
            "bruh-create" => self.open_create_bruh_dialog(window, cx),
            // Move in on a fixture scan, By prompt with an export's memory,
            // and the Proposed memory card (`-stale` once the memory has
            // changed since); nothing reaches the server.
            "move-in" | "move-in-many" | "move-in-prompt" => {
                self.reactive_automations
                    .update(cx, |panel, cx| panel.smoke_memory_fixture(false, cx));
                let more = if scene == "move-in-many" { 8 } else { 0 };
                self.move_in.scan = Some(move_in_ui::smoke_scan(more));
                let start = if scene != "move-in-prompt" {
                    move_in_ui::MoveInStart {
                        tab: move_in_ui::MoveInTab::OpenClaw,
                        text: None,
                        from: None,
                    }
                } else {
                    move_in_ui::MoveInStart {
                        tab: move_in_ui::MoveInTab::ByPrompt,
                        text: Some("Likes short answers.\nWorks on Bruhs & friends.".into()),
                        from: Some(bruhs_models::imports::export_memory_from(
                            bruhs_models::logic::portable::ImportSource::ClaudeAi,
                        )),
                    }
                };
                self.open_move_in(start, window, cx);
            }
            "bruh-memory-proposed" | "bruh-memory-proposed-stale" => {
                let stale = scene.ends_with("-stale");
                let agent_id = self
                    .reactive_automations
                    .update(cx, |panel, cx| panel.smoke_memory_fixture(stale, cx));
                self.activate_sidebar_view(
                    AppView::Bruh {
                        agent_id: agent_id.clone(),
                    },
                    window,
                    cx,
                );
                self.reactive_automations
                    .update(cx, |panel, cx| panel.smoke_show_bruh_memory(&agent_id, cx));
            }
            // A room's page, New room and a room's settings (web-vs-desktop
            // room page and dialog).
            "room-new" => self.open_room_dialog(None, window, cx),
            scene if scene.starts_with("room:") => {
                let room_id = scene.trim_start_matches("room:").to_string();
                self.activate_sidebar_view(AppView::Room { room_id }, window, cx);
            }
            // Text typed into the open room's composer (the `@` list).
            scene if scene.starts_with("room-draft:") => {
                let text = scene.trim_start_matches("room-draft:").to_string();
                self.reactive_automations
                    .update(cx, |panel, cx| panel.smoke_room_draft(&text, window, cx));
            }
            scene if scene.starts_with("room-settings:") => {
                let room_id = scene.trim_start_matches("room-settings:").to_string();
                self.open_room_dialog(Some(room_id), window, cx);
            }
            // The Computer tab, and with `-held` the owner holding control.
            scene
                if scene.starts_with("bruh:")
                    || scene.starts_with("bruh-settings:")
                    || scene.starts_with("bruh-computer:")
                    || scene.starts_with("bruh-computer-held:") =>
            {
                let (kind, agent_id) = scene.split_once(':').unwrap_or_default();
                self.activate_sidebar_view(
                    AppView::Bruh {
                        agent_id: agent_id.to_string(),
                    },
                    window,
                    cx,
                );
                match kind {
                    "bruh-settings" => self
                        .reactive_automations
                        .update(cx, |panel, cx| panel.smoke_show_bruh_settings(agent_id, cx)),
                    "bruh-computer" | "bruh-computer-held" => {
                        self.reactive_automations.update(cx, |panel, cx| {
                            panel.smoke_show_bruh_computer(
                                agent_id,
                                kind == "bruh-computer-held",
                                cx,
                            );
                        });
                    }
                    _ => {}
                }
            }
            "notice" => self
                .meetings_hub
                .update(cx, |hub, cx| hub.smoke_post_notice(cx)),
            "export-reply" => {
                let Some(chat) = self.smoke_active_chat() else {
                    return false;
                };
                return chat.update(cx, |chat, cx| chat.smoke_open_export_panel(cx));
            }
            // The active card's menu, or the bottom card's (opens upward).
            "thread-menu" | "thread-menu-last" => {
                let id = if scene == "thread-menu" {
                    self.active_thread_id.clone()
                } else {
                    self.smoke_bottom_card_id(cx)
                };
                let Some(id) = id else {
                    return false;
                };
                self.toggle_thread_menu(&id, window, cx);
            }
            "composer-context" => {
                let Some(chat) = self.smoke_active_chat() else {
                    return false;
                };
                chat.update(cx, |chat, cx| chat.smoke_open_context_menu(window, cx));
            }
            // The thread menu's "Custom…" snooze dialog (web "Snooze until").
            "snooze-custom" => {
                let Some(id) = self.active_thread_id.clone() else {
                    return false;
                };
                self.open_snooze_custom(&id, window, cx);
            }
            "settings-roles" => {
                // The role editor with a role open, scrolled into view, for
                // a comparison with the web's. Use a scratch state file: the
                // fixture role is saved.
                self.open_settings(&OpenSettings, window, cx);
                self.set_settings_section(SettingsSection::Updates, cx);
                if self.roles.is_empty() {
                    self.smoke_add_role(
                        "Writer",
                        "claude-sonnet-4-6",
                        "End every reply with the token ROLE-MARK-2885.",
                        cx,
                    );
                }
                let first = self.roles.roles.first().map(|role| role.id.clone());
                self.select_role(first, window, cx);
                let down = std::env::var("BRUHS_DESKTOP_SMOKE_SCROLL_PX")
                    .ok()
                    .and_then(|value| value.parse::<f32>().ok())
                    .unwrap_or(0.0);
                if down == 0.0 {
                    self.reveal_settings_row("desktop-settings-row-roles".into(), cx);
                } else {
                    self.settings_scroll.set_offset(point(px(0.0), px(-down)));
                }
            }
            // `chat-send:<text>`: a new project-less chat sends `text` (live
            // checks with a stand-in CLI), and `secret-use-saved` presses
            // Use saved on its credential form.
            scene if scene.starts_with("chat-send:") => {
                let text = scene.trim_start_matches("chat-send:").to_string();
                let Some(chat) = self.smoke_new_chat(window, cx) else {
                    return false;
                };
                chat.update(cx, |chat, cx| chat.smoke_enter(&text, window, cx));
            }
            "secret-use-saved" => {
                let Some(chat) = self.smoke_active_chat() else {
                    return false;
                };
                return chat.update(cx, |chat, cx| chat.smoke_use_saved(window, cx));
            }
            // Settings, Vault with New entry open on a Saved or a 1Password
            // login (run after `settings-vault`, once the listing is in).
            "vault-new" | "vault-new-1password" => {
                let source = if scene == "vault-new" {
                    bruhs_models::vault::FormSource::Saved
                } else {
                    bruhs_models::vault::FormSource::OnePassword
                };
                return self
                    .vault_settings
                    .update(cx, |vault, cx| vault.smoke_open_new(source, window, cx));
            }
            // Settings, Apps with sample accounts (run after `settings-apps`).
            "apps-fixture" => {
                self.apps_settings
                    .update(cx, |apps, cx| apps.smoke_fixture(cx));
            }
            // Settings, Inbox with two Google accounts (one with mail and two
            // calendars, one calendar only) and a Microsoft mailbox (run
            // after `settings-inbox`).
            "inbox-fixture" => self.smoke_inbox_fixture(cx),
            // Inbox with sample conversations: unread, read, a draft, a long
            // subject, a snoozed and an archived one, across sources.
            "inbox-sample" => {
                self.smoke_inbox_sample();
                self.open_inbox_view(window, cx);
            }
            // The Inbox list searched for the text after the colon.
            scene if scene.starts_with("inbox-search:") => {
                let text = scene.trim_start_matches("inbox-search:").to_string();
                self.inbox_search_input
                    .update(cx, |input, cx| input.set_value(text, window, cx));
            }
            // Every conversation archived: the Inbox view is empty while
            // All is not.
            "inbox-archive-all" => {
                for conversation in &mut self.inbox_conversations {
                    conversation.set_archived(true);
                }
            }
            // The Inbox list on the view named after the colon ("Unread").
            scene if scene.starts_with("inbox-view:") => {
                let label = scene.trim_start_matches("inbox-view:");
                if let Some(filter) = bruhs_models::InboxFilter::ALL
                    .into_iter()
                    .find(|filter| filter.label() == label)
                {
                    self.inbox_filter = filter;
                    self.inbox_page = 0;
                }
            }
            // The Nth conversation (newest first) opened in detail.
            scene if scene.starts_with("inbox-open:") => {
                let index = scene
                    .trim_start_matches("inbox-open:")
                    .parse::<usize>()
                    .unwrap_or(0);
                let mut ids: Vec<_> = self
                    .inbox_conversations
                    .iter()
                    .map(|conversation| (conversation.updated_at_ms, conversation.id.clone()))
                    .collect();
                ids.sort_by(|a, b| b.cmp(a));
                if let Some((_, id)) = ids.get(index) {
                    let id = id.clone();
                    self.select_inbox_conversation(&id, window, cx);
                }
            }
            // Settings, Inbox asking whether to disconnect the first account
            // (run after `inbox-fixture`).
            // Settings, Inbox with the second Google account's calendar
            // paused (run after `inbox-fixture`).
            "inbox-paused" => {
                self.meetings_hub.update(cx, |hub, cx| {
                    if let Some(state) = hub.google_accounts.get_mut(1) {
                        state.paused = true;
                    }
                    cx.notify();
                });
            }
            "inbox-asking" => {
                self.apps_settings.update(cx, |apps, cx| {
                    let first = apps.inbox_ids(cx).into_iter().next();
                    if let Some(key) = first {
                        apps.ask_inbox_disconnect(key, window, cx);
                    }
                });
            }
            // Settings, Apps with an app's Connect form open (run after
            // `settings-apps`, once the listing is in).
            scene if scene.starts_with("apps-connect:") => {
                let app = scene.trim_start_matches("apps-connect:").to_string();
                return self
                    .apps_settings
                    .update(cx, |apps, cx| apps.smoke_open_connect(&app, window, cx));
            }
            // `bruh-routine:<agent id>:<subscription id>`: that routine's
            // editor on the bruh's Routines tab.
            scene if scene.starts_with("bruh-routine:") => {
                let rest = scene.trim_start_matches("bruh-routine:");
                let Some((agent_id, subscription_id)) = rest.split_once(':') else {
                    return false;
                };
                let (agent_id, subscription_id) =
                    (agent_id.to_string(), subscription_id.to_string());
                self.activate_sidebar_view(
                    AppView::Bruh {
                        agent_id: agent_id.clone(),
                    },
                    window,
                    cx,
                );
                return self.reactive_automations.update(cx, |panel, cx| {
                    panel.smoke_edit_routine(&agent_id, &subscription_id, window, cx)
                });
            }
            // `settings-scroll:<px>`: Settings scrolled down by `px` from where
            // it is, after a section scene has settled (same-size captures).
            scene if scene.starts_with("settings-scroll:") => {
                let Ok(down) = scene.trim_start_matches("settings-scroll:").parse::<f32>() else {
                    return false;
                };
                let at = self.settings_scroll.offset();
                self.settings_scroll
                    .set_offset(point(at.x, at.y - px(down)));
                cx.notify();
            }
            "theme-css-expanded" => self.smoke_expand_theme_css(window, cx),
            "settings-add-theme" => {
                self.open_settings(&OpenSettings, window, cx);
                self.set_settings_section(SettingsSection::Appearance, cx);
                self.open_add_theme(window, cx);
            }
            // Archive with three threads of its own in it.
            "settings-archived-fixture" => {
                for (project, title) in [
                    ("bruhs-server", "Stream calendar sync over SSE"),
                    ("bruhs-core", "Ledger CSV import: negative amounts"),
                    ("bruhs-core", "Fix flaky auth test"),
                ] {
                    let thread = Self::create_thread_with_title(
                        project.into(),
                        format!("/tmp/{project}"),
                        self.current_model.clone(),
                        self.permission_mode,
                        title,
                        window,
                        cx,
                    );
                    let id = thread.id.clone();
                    self.threads.push(thread);
                    self.archive_thread(&id, cx);
                }
                self.open_settings(&OpenSettings, window, cx);
                self.set_settings_section(SettingsSection::Archived, cx);
            }
            "settings-backup-job" | "settings-backup-preview" => {
                self.open_settings(&OpenSettings, window, cx);
                self.set_settings_section(SettingsSection::Backup, cx);
                let preview = scene == "settings-backup-preview";
                self.backup_settings
                    .update(cx, |backup, cx| backup.smoke_fixture(preview, cx));
            }
            scene if scene.starts_with("settings-") => {
                let Some(section) = scene
                    .strip_prefix("settings-")
                    .and_then(SettingsSection::from_id)
                else {
                    return false;
                };
                self.open_settings(&OpenSettings, window, cx);
                self.set_settings_section(section, cx);
            }
            "linked-thread-hero" => self.smoke_seed_linked_thread(false, window, cx),
            "linked-thread-conversation" => self.smoke_seed_linked_thread(true, window, cx),
            "sidebar-apps-menu" => {
                self.sidebar_visible = true;
                self.sidebar_apps_open = true;
                cx.notify();
            }
            "transcript"
            | "transcript-prose"
            | "transcript-diff"
            | "transcript-tasks"
            | "transcript-preview"
            | "transcript-rich"
            | "transcript-rich-save" => {
                // A throwaway thread, so the fixture never lands in a real one.
                self.smoke_previous_active_id = self.active_thread_id.clone();
                self.new_general_thread(window, cx);
                self.smoke_thread_id = self.active_thread_id.clone();
                if let Some(chat) = self.active_thread().map(|thread| thread.chat.clone()) {
                    chat.update(cx, |chat, cx| {
                        if scene.starts_with("transcript-rich") {
                            chat.smoke_seed_rich_response(cx);
                        } else if scene == "transcript-prose" {
                            chat.smoke_seed_prose(cx);
                        } else {
                            chat.smoke_seed_transcript(cx);
                        }
                    });
                }
                match scene {
                    "transcript-diff" => self.toggle_diff(&ToggleDiff, window, cx),
                    "transcript-tasks" => self.toggle_tasks(&ToggleTasks, window, cx),
                    "transcript-preview" => self.toggle_preview(&TogglePreview, window, cx),
                    _ => {}
                }
                if scene == "transcript-rich-save" {
                    self.persist_and_notify(cx);
                    self.smoke_thread_id = None;
                }
            }
            "transcript-rich-reopen" => {
                let Some(id) = self
                    .threads
                    .iter()
                    .find(|thread| {
                        thread.chat.read(cx).messages.iter().any(|message| {
                            message.content.contains("tag:'bruhs-rich-response-smoke'")
                        })
                    })
                    .map(|thread| thread.id.clone())
                else {
                    return false;
                };
                self.select_thread_by_id(&id, cx);
                self.active_view = AppView::Chat;
                self.smoke_thread_id = Some(id);
                cx.notify();
            }
            _ => return false,
        }
        true
    }

    /// `BRUHS_DESKTOP_TERMINAL_SMOKE`: ⌘J without going through the keymap.
    pub fn smoke_toggle_terminal(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.toggle_terminal(&ToggleTerminal, window, cx);
    }

    /// `BRUHS_DESKTOP_TERMINAL_SMOKE`: show the Preview surface on `url`.
    pub fn preview_smoke_go(&mut self, url: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.active_view != AppView::Chat {
            self.open_chat_view(&OpenChatView, window, cx);
        }
        self.set_preview_panel_visible(true, cx);
        self.preview_panel
            .update(cx, |panel, cx| panel.go_to(url, window, cx));
    }

    /// `BRUHS_DESKTOP_TERMINAL_SMOKE`: force the native page view to exist.
    pub fn preview_smoke_place(
        &mut self,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        self.preview_panel
            .update(cx, |panel, cx| panel.smoke_place(window, cx))
    }

    /// One-line diagnostic for `BRUHS_DESKTOP_TERMINAL_SMOKE`: the preview's
    /// visibility, URL, whether the native view exists, and any host error.
    pub fn preview_smoke_report(&self, cx: &App) -> String {
        let panel = self.preview_panel.read(cx);
        format!(
            "visible={} shown={} attempts={} view={:?} overlay={} url={:?} live={} error={:?}",
            self.preview_panel_visible,
            panel.is_shown(),
            panel.place_attempts(),
            self.active_view,
            self.overlay_open(),
            panel.url(),
            panel.host_is_live(),
            panel.host_error()
        )
    }

    /// One-line diagnostic for `BRUHS_DESKTOP_TERMINAL_SMOKE`: the active
    /// session's status, grid size, cursor and non-empty rows.
    pub fn terminal_smoke_report(&self, cx: &App) -> String {
        let panel = self.terminal_panel.read(cx);
        let Some(view) = panel.active_session(cx) else {
            return format!(
                "no terminal session (drawer_open={} view={:?} sessions={} error={:?})",
                self.terminal_drawer_open,
                self.active_view,
                panel.has_sessions(),
                panel.last_error()
            );
        };
        let view = view.read(cx);
        let (rows, cursor) = view.snapshot(cx);
        let lines: Vec<&str> = rows
            .iter()
            .filter(|row| !row.text.is_empty())
            .map(|row| row.text.as_str())
            .collect();
        format!(
            "id={} status={} size={}x{} cursor={:?} rows={:?}",
            view.info.id,
            view.status().label(),
            view.size().cols,
            view.size().rows,
            cursor.map(|c| (c.row, c.col)),
            lines
        )
    }
}
