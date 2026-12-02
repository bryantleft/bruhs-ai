//! Past-meeting recap and speaker-labeled transcript.

use leptos::prelude::*;

use crate::ui::{button_class, ActionMenu, Button, ButtonSize, ButtonVariant, Icon, MenuAction};
use wasm_bindgen::JsCast;
use web_sys::{HtmlInputElement, KeyboardEvent};

use crate::api;
use crate::state::{
    AppView, ColorIndex, Meeting, MeetingsSignal, PeopleSignal, PersonalitySettingsSignal,
    SetActiveView, SetMeetingsSignal, Speaker, SpeakerIdentity, TranscriptSegment,
};

#[cfg(test)]
mod grouping_tests;
mod transcript_projection;
mod transcript_view;

// ── MeetingDetailPage ─────────────────────────────────────────────────────────

/// Full-width routed detail page for a single meeting. Accessed via
/// `AppView::MeetingDetail { meeting_id }`. Replaces the 420px fixed
/// sidebar overlay from previous phases.
#[component]
pub fn MeetingDetailPage(meeting_id: String) -> impl IntoView {
    let MeetingsSignal(meetings) = expect_context::<MeetingsSignal>();
    let set_active_thread_id = expect_context::<crate::state::SetActiveThreadId>().0;
    let SetActiveView(set_active_view) = expect_context::<SetActiveView>();
    let PersonalitySettingsSignal(personality) = expect_context::<PersonalitySettingsSignal>();
    let meeting_actions = expect_context::<crate::meeting_actions::MeetingActions>();
    let note_executor = expect_context::<crate::workflow_executor::WorkflowExecutor>();

    let mid = StoredValue::new(meeting_id);
    let crate::state::MeetingSegmentsSignal(segments) =
        expect_context::<crate::state::MeetingSegmentsSignal>();
    let transcript_sync = expect_context::<crate::transcript_sync::TranscriptSync>();
    Effect::new(move |_| transcript_sync.refresh(mid.get_value()));
    let transcript_status = Memo::new(move |_| transcript_sync.status(&mid.get_value()));
    let action_status = Memo::new(move |_| meeting_actions.status(&mid.get_value()));
    let actions_disabled = Memo::new(move |_| {
        let status = action_status.get();
        status.busy || status.recovery
    });

    let current: Memo<Option<Meeting>> = Memo::new(move |_| {
        let id = mid.get_value();
        meetings.with(|meetings| meetings.iter().find(|m| m.id == id).cloned())
    });
    // Summary/setting receipts must not recreate speaker editors or disturb
    // an in-progress transcript selection when the transcript itself is unchanged.
    let transcript_identity = Memo::new(move |_| {
        current.with(|meeting| {
            meeting
                .as_ref()
                .map(|meeting| (meeting.id.clone(), meeting.speakers.clone()))
        })
    });

    let generate_summary = move || {
        meeting_actions.generate(
            mid.get_value(),
            personality.get_untracked().extract_observations,
            false,
        );
    };
    let open_chat = move |_: web_sys::MouseEvent| {
        let id = mid.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            match api::create_or_get_meeting_chat(&id).await {
                Ok(thread) => {
                    set_active_thread_id.set(Some(thread.id.into_inner()));
                    set_active_view.set(AppView::Chat);
                }
                Err(e) => log::warn!("create_or_get_meeting_chat failed: {e}"),
            }
        });
    };
    let has_summary =
        Memo::new(move |_| current.with(|m| m.as_ref().is_some_and(|m| m.summary.is_some())));
    let skip_observations =
        Memo::new(move |_| current.with(|m| m.as_ref().is_some_and(|m| m.skip_observations)));
    let menu_actions = move || {
        let blocked = Signal::derive(move || actions_disabled.get());
        let mut check_requests =
            MenuAction::new("Check server requests", "refresh-cw", move |_| {
                meeting_actions.discover_pending(mid.get_value());
            });
        check_requests.disabled = Signal::derive(move || action_status.get().busy);
        let mut skip = MenuAction::new(
            if skip_observations.get() {
                "Allow observation extraction"
            } else {
                "Skip observation extraction"
            },
            "settings",
            move |_| meeting_actions.set_skip(mid.get_value(), !skip_observations.get_untracked()),
        );
        skip.disabled = blocked;
        let mut actions = Vec::new();
        if has_summary.get() {
            let mut regenerate = MenuAction::new("Re-summarize", "clipboard-list", move |_| {
                generate_summary()
            });
            regenerate.disabled = blocked;
            actions.push(regenerate);
        }
        actions.push(check_requests);
        actions.push(skip);
        if has_summary.get()
            && personality.with(|settings| settings.extract_observations)
            && !skip_observations.get()
        {
            let mut extract =
                MenuAction::new("Extract observations again", "list-checks", move |_| {
                    meeting_actions.generate(
                        mid.get_value(),
                        personality.get_untracked().extract_observations,
                        true,
                    );
                });
            extract.disabled = blocked;
            actions.push(extract);
        }
        actions
    };

    view! {
        <div class="flex flex-col h-full bg-longan-950 text-rambutan-300 overflow-auto">
            <div class="max-w-3xl mx-auto w-full px-4 pt-3 pb-8 sm:px-6">
                <header class="space-y-3 pb-3">
                    <div class="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
                        <div class="flex flex-wrap items-center gap-1">
                            <button type="button" aria-label="Back to Meetings"
                                class=button_class(ButtonVariant::Ghost, ButtonSize::Default, "cursor-pointer")
                                on:click=move |_| set_active_view.set(AppView::Meetings)>
                                "← Meetings"
                            </button>
                            <crate::components::people_page::BackToPeople />
                        </div>
                        <Show when=move || current.with(Option::is_some)>
                            <div class="ml-auto flex flex-wrap items-center gap-1" role="group" aria-label="Meeting toolbar">
                                <Button variant=ButtonVariant::Ghost class="cursor-pointer"
                                    disabled=Signal::derive(move || !note_executor.ready.get())
                                    on_click=Callback::new(move |_| {
                                        note_executor.note_editor.begin_linked(mid.get_value());
                                        set_active_view.set(AppView::Meetings);
                                    })>
                                    "New linked note"
                                </Button>
                                <button type="button" aria-label="Chat with this meeting"
                                    class=button_class(ButtonVariant::Outline, ButtonSize::Default, "cursor-pointer")
                                    on:click=open_chat>
                                    <Icon name="message-square" />
                                    "Chat"
                                </button>
                                {move || view! { <ActionMenu id="meeting-more-actions" label="More meeting actions" actions=menu_actions() /> }}
                            </div>
                        </Show>
                    </div>
                    <h1 class="text-h2 leading-snug text-rambutan-100 [overflow-wrap:anywhere]">
                        {move || current.get().map_or_else(|| "Meeting".into(), |m| m.title)}
                    </h1>
                    {move || current.with(|meeting| meeting.as_ref().map(|m| {
                        let start = super::meetings_page::format_started_at(m.started_at_ms);
                        let duration = m.ended_at_ms.map(|end| super::meetings_page::format_duration(end - m.started_at_ms));
                        view! {
                            <p class="flex flex-wrap items-center gap-x-3 gap-y-1 text-label-sm text-rambutan-400">
                                <Icon name="calendar" />
                                <span>{start}</span>
                                {duration.map(|duration| view! { <span class="tabular-nums">{duration}</span> })}
                            </p>
                        }
                    }))}
                </header>

                <nav aria-label="Meeting sections" class="sticky top-0 z-20 mb-4 flex flex-wrap gap-1 border-b border-longan-800 bg-longan-950 py-1.5">
                    <Button variant=ButtonVariant::Ghost class="cursor-pointer"
                        on_click=Callback::new(move |_| super::record_focus::focus_record("meeting-detail-summary".into()))>"Summary"</Button>
                    <Button variant=ButtonVariant::Ghost class="cursor-pointer"
                        on_click=Callback::new(move |_| super::record_focus::focus_record("meeting-detail-transcript".into()))>"Transcript"</Button>
                </nav>

                // ── Summary ────────────────────────────────────────────────
                {move || action_status.get().message.map(|message| view! {
                    <section aria-label=move || if action_status.get().recovery { "Meeting recovery" } else { "Meeting operation status" }
                        class="mb-4 space-y-2 rounded-grape bg-longan-900 p-3 inset-ring inset-ring-longan-800">
                        // Native announces recovery as an alert; keep the same semantics here.
                        <p role=move || if action_status.get().recovery { "alert" } else { "status" } class="text-body-sm text-rambutan-300">{message}</p>
                        <Show when=move || action_status.get().recovery>
                            <button type="button" class="bruhs-control rounded-grape bg-longan-800 px-3 py-2 min-h-control-xs text-label-sm cursor-pointer disabled:opacity-40"
                                disabled=move || action_status.get().busy on:click=move |_| meeting_actions.retry(mid.get_value())>"Load latest meeting"</button>
                        </Show>
                        <Show when=move || action_status.get().cancellable>
                            <button type="button" class="bruhs-control rounded-grape bg-longan-800 px-3 py-2 min-h-control-xs text-label-sm cursor-pointer disabled:opacity-40"
                                disabled=move || action_status.get().busy on:click=move |_| meeting_actions.cancel_generation(mid.get_value())>"Cancel saved generation"</button>
                        </Show>
                        <Show when=move || action_status.get().foreign_pending>
                            <button type="button" class="bruhs-control rounded-grape bg-longan-800 px-3 py-2 min-h-control-xs text-label-sm cursor-pointer disabled:opacity-40"
                                disabled=move || action_status.get().busy on:click=move |_| meeting_actions.cancel_foreign(mid.get_value())>"Cancel unresolved server request"</button>
                        </Show>
                    </section>
                })}
                <section id="meeting-detail-summary" tabindex="-1"
                    class="scroll-mt-16 space-y-4 rounded-grape border border-longan-800 bg-longan-900/40 p-4 sm:p-5">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <h2 class="text-h3 text-rambutan-100">"Summary"</h2>
                        <Show when=move || current.with(Option::is_some) && !has_summary.get()>
                            <Button class="cursor-pointer"
                                disabled=Signal::derive(move || actions_disabled.get())
                                on_click=Callback::new(move |_| generate_summary())>"Generate summary"</Button>
                        </Show>
                    </div>
                    {move || {
                        let Some(m) = current.get() else { return ().into_any(); };
                        match m.summary {
                            None => view! {
                                <p class="text-body text-rambutan-400">
                                    {move || if action_status.get().busy { "Working on this meeting…" } else { "Generate a summary from the saved transcript." }}
                                </p>
                            }.into_any(),
                            Some(s) => view! {
                                <div class="space-y-5">
                                    <p class="whitespace-pre-wrap text-body-lg leading-relaxed text-rambutan-200 [overflow-wrap:anywhere]">{s.tldr}</p>
                                    {(!s.decisions.is_empty()).then(|| view! {
                                        <div>
                                            <h3 class="mb-1 text-label font-semibold text-rambutan-100">"Decisions"</h3>
                                            <ul role="list" class="divide-y divide-longan-800">
                                                {s.decisions.into_iter().map(|decision| {
                                                    view! {
                                                        <li class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1 py-2">
                                                            <span class="min-w-0 flex-1 text-body text-rambutan-200 [overflow-wrap:anywhere]">{decision.clone()}</span>
                                                            {move || segments.with(|all| {
                                                                let rows = all.get(&mid.get_value())?;
                                                                let (_, source) = TranscriptSegment::find_excerpt(rows, &decision)?;
                                                                let target = format!("transcript-segment-{}", source.id);
                                                                let time = source.time_label();
                                                                let label = format!("Go to transcript at {time}");
                                                                Some(view! {
                                                                    <button type="button"
                                                                        class="bruhs-control inline-flex min-h-control items-center gap-1.5 rounded-grape bg-blueberry-500/10 px-2 text-label-sm tabular-nums text-blueberry-300 hover:bg-blueberry-500/20 focus-visible:outline-2 focus-visible:outline-blueberry-400 cursor-pointer"
                                                                        aria-label=label
                                                                        on:click=move |_| super::record_focus::focus_record(target.clone())>
                                                                        <Icon name="list-checks" size=12 />
                                                                        {time}
                                                                    </button>
                                                                })
                                                            })}
                                                        </li>
                                                    }
                                                }).collect_view()}
                                            </ul>
                                        </div>
                                    })}
                                    {(!s.action_items.is_empty()).then(|| view! {
                                        <div>
                                            <h3 class="mb-1 text-label font-semibold text-rambutan-100">"Action items"</h3>
                                            <ul role="list" class="divide-y divide-longan-800">
                                                {s.action_items.into_iter().map(|item| view! {
                                                    <li class="space-y-0.5 py-2 text-body text-rambutan-200 [overflow-wrap:anywhere]">
                                                        <p>{item.text}</p>
                                                        {item.due_hint.filter(|due| !due.trim().is_empty()).map(|due| view! {
                                                            <p class="text-label-sm text-rambutan-400">{due}</p>
                                                        })}
                                                    </li>
                                                }).collect_view()}
                                            </ul>
                                        </div>
                                    })}
                                    {(!s.topics.is_empty()).then(|| view! {
                                        <div>
                                            <h3 class="mb-2 text-label font-semibold text-rambutan-100">"Topics"</h3>
                                            <div class="space-y-3">
                                                {s.topics.into_iter().map(|topic| view! {
                                                    <div class="[overflow-wrap:anywhere]">
                                                        <h4 class="text-label text-rambutan-200">{topic.title}</h4>
                                                        <ul role="list" class="ml-4 list-disc space-y-0.5 text-body-sm text-rambutan-400">
                                                            {topic.bullets.into_iter().map(|bullet| view! { <li>{bullet}</li> }).collect_view()}
                                                        </ul>
                                                    </div>
                                                }).collect_view()}
                                            </div>
                                        </div>
                                    })}
                                </div>
                            }.into_any(),
                        }
                    }}
                </section>

                <MeetingTasks meeting_id=mid.get_value() />

                <section id="meeting-detail-transcript" tabindex="-1" class="mt-6 scroll-mt-16">
                    <h2 class="mb-3 text-h3 text-rambutan-100">"Transcript"</h2>
                    <Show when=move || transcript_status.get().loading>
                        <p role="status" aria-label="Transcript loading" class="text-label-sm text-rambutan-400 mb-2">"Loading transcript… Saved content remains available."</p>
                    </Show>
                    {move || transcript_status.get().warning.map(|warning| view! {
                        <section aria-label="Transcript recovery" class="rounded-grape bg-longan-900 p-3 mb-2 inset-ring inset-ring-longan-800 space-y-2">
                            <p role="status" class="text-body-sm text-rambutan-300">{warning}</p>
                            <button type="button" class="bruhs-control rounded-grape bg-longan-800 px-3 py-2 min-h-control-xs text-label-sm cursor-pointer disabled:opacity-40" disabled=move || transcript_status.get().loading on:click=move |_| transcript_sync.refresh(mid.get_value())>"Retry loading transcript"</button>
                        </section>
                    })}
                    <Show when=move || transcript_identity.with(Option::is_some)>
                        <transcript_view::TranscriptContents
                            meeting_id=mid.get_value()
                            speakers=Memo::new(move |_| transcript_identity.with(|identity| {
                                identity.as_ref().map(|(_, speakers)| speakers.clone()).unwrap_or_default()
                            }))
                            empty_label=Signal::derive(move || {
                                if transcript_status.get().loading {
                                    "Loading transcript…"
                                } else if transcript_status.get().warning.is_some() {
                                    "Transcript is unavailable. Use Retry loading transcript to try again."
                                } else {
                                    "No transcript yet. Segments appear after Stop while Whisper processes the audio."
                                }
                            })
                        />
                    </Show>
                </section>

            </div>
        </div>
    }
}

#[component]
fn MeetingTasks(meeting_id: String) -> impl IntoView {
    use super::task_list::PAGE_SIZE;
    use super::task_pagination::{page_start, TaskPagination};

    let crate::state::WorkItemsSignal(tasks) = expect_context();
    let crate::state::SetSelectedWorkItem(set_selected) = expect_context();
    let crate::state::SetActiveView(set_active) = expect_context();
    let meeting_id = StoredValue::new(meeting_id);
    let page = RwSignal::new(0usize);
    let total = Signal::derive(move || {
        tasks.with(|tasks| {
            meeting_id.with_value(|meeting_id| {
                tasks
                    .iter()
                    .filter(|task| {
                        task.source
                            .as_ref()
                            .is_some_and(|source| source.is_meeting(meeting_id))
                    })
                    .count()
            })
        })
    });
    let related = Memo::new(move |_| {
        let start = page_start(total.get(), page.get(), PAGE_SIZE);
        tasks.with(|tasks| {
            meeting_id.with_value(|meeting_id| {
                tasks
                    .iter()
                    .filter(|task| {
                        task.source
                            .as_ref()
                            .is_some_and(|source| source.is_meeting(meeting_id))
                    })
                    .skip(start)
                    .take(PAGE_SIZE)
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    });
    view! {
        <Show when=move || { total.get() > 0 }>
            <section aria-label="Tasks from this meeting" data-testid="meeting-tasks">
                <h2 class="mb-2 text-label-sm text-rambutan-400">"Tasks from this meeting"</h2>
                <ul class="space-y-1">
                    <For each=move || related.get() key=|task| task.id.clone() let:task>
                        <li><button type="button" data-testid="meeting-linked-task"
                            class="bruhs-control min-h-11 sm:min-h-6 w-full rounded-grape px-2 py-1 text-left text-label-sm text-rambutan-200 hover:bg-longan-800 focus-visible:outline focus-visible:outline-2 focus-visible:outline-persimmon-400 [overflow-wrap:anywhere]"
                            on:click=move |_| {
                                set_selected.set(Some(task.id.clone()));
                                set_active.set(AppView::Tasks);
                            }>
                            <span>{task.title}</span><span class="ml-2 text-rambutan-400">{task.status.label()}</span>
                        </button></li>
                    </For>
                </ul>
                <TaskPagination total page page_size=PAGE_SIZE label="Meeting task pages" />
            </section>
        </Show>
    }
}

// ── helpers ───────────────────────────────────────────────────────────────────

/// Bruhs color tokens for each speaker slot. Returns `(text_class, ring_class)`.
///
/// Delegates the semantic classification to [`SpeakerIdentity::resolve`] and
/// only owns the palette mapping. The cluster palette cycles modulo 4 so
/// multi-speaker meetings stay visually distinct.
pub fn speaker_colors(speaker_id: Option<&str>) -> (&'static str, &'static str) {
    let identity = SpeakerIdentity::resolve(speaker_id, &[]);
    match identity.color_index {
        ColorIndex::Me => ("text-dragonfruit-300", "inset-ring-dragonfruit-700"),
        ColorIndex::Them => ("text-pandan-300", "inset-ring-pandan-700"),
        ColorIndex::Cluster(n) => match n % 4 {
            0 => ("text-pandan-300", "inset-ring-pandan-700"),
            1 => ("text-lychee-300", "inset-ring-lychee-700"),
            2 => ("text-blueberry-400", "inset-ring-blueberry-500"),
            _ => ("text-durian-300", "inset-ring-durian-700"),
        },
        ColorIndex::Unknown => ("text-rambutan-300", "inset-ring-longan-700"),
    }
}

/// Resolve a display label for a speaker id from the meeting's speakers list.
/// Delegates to [`SpeakerIdentity::resolve`] — the prefix grammar
/// (`me` / `them` / `them_N` / `name:X`) lives in `bruhs-models::speaker_id`.
pub fn speaker_label(speakers: &[Speaker], id: Option<&str>) -> String {
    SpeakerIdentity::resolve(id, speakers).display
}

/// Group a flat segment list into contiguous runs of the same speaker.
/// Each entry is `(speaker_id, Vec<TranscriptSegment>)`.
pub fn group_by_speaker(
    segments: impl IntoIterator<Item = TranscriptSegment>,
) -> Vec<(Option<String>, Vec<TranscriptSegment>)> {
    let mut groups: Vec<(Option<String>, Vec<TranscriptSegment>)> = Vec::new();
    for seg in segments {
        if let Some(last) = groups.last_mut() {
            if last.0 == seg.speaker_id {
                last.1.push(seg);
                continue;
            }
        }
        groups.push((seg.speaker_id.clone(), vec![seg]));
    }
    groups
}

// ── SpeakerChip ───────────────────────────────────────────────────────────────

/// A small clickable chip that shows a speaker label and switches to an inline
/// text editor on click. Commits via `api::update_speaker_label` with optimistic
/// update and revert on failure. Disabled (non-interactive) when `speaker_id`
/// is `None`.
///
/// Phase 3d: when interactive and speakers are clustered (them_N ids), a `▾`
/// menu icon appears. Clicking it reveals a "Link to person..." sub-list of
/// all PersonProfiles. Selecting one calls the POST link route and updates
/// the chip label optimistically.
#[component]
pub fn SpeakerChip(
    meeting_id: String,
    speaker_id: Option<String>,
    label: String,
    text_class: &'static str,
    ring_class: &'static str,
) -> impl IntoView {
    let (editing, set_editing) = signal(false);
    let (current_label, set_current_label) = signal(label.clone());
    let (draft, set_draft) = signal(label);
    // Phase 3d: link-to-person dropdown.
    let (menu_open, set_menu_open) = signal(false);

    let PeopleSignal(people) = expect_context::<PeopleSignal>();
    let SetMeetingsSignal(set_meetings) = expect_context::<SetMeetingsSignal>();
    let workflow_executor = expect_context::<crate::workflow_executor::WorkflowExecutor>();
    let transcript_sync = expect_context::<crate::transcript_sync::TranscriptSync>();

    // NodeRef so we can auto-focus the input when entering edit mode.
    let input_ref: NodeRef<leptos::html::Input> = NodeRef::new();
    // NodeRef for the dropdown container — used for outside-click detection.
    let menu_ref: NodeRef<leptos::html::Div> = NodeRef::new();

    // Auto-focus when the editing signal becomes true.
    Effect::new(move |_| {
        if editing.get() {
            if let Some(el) = input_ref.get() {
                let _ = el.focus();
                // Select all text so the user can immediately overtype.
                el.select();
            }
        }
    });

    // Outside-click: close the ▾ menu when the user clicks outside its container.
    // We store the raw JS function pointer so we can remove it on cleanup.
    {
        use std::cell::RefCell;
        use std::rc::Rc;
        use wasm_bindgen::closure::Closure;
        type MenuClosure = Closure<dyn FnMut(web_sys::MouseEvent)>;
        let shared: Rc<RefCell<Option<MenuClosure>>> = Rc::new(RefCell::new(None));
        let shared_cleanup = StoredValue::new_local(Rc::clone(&shared));
        let cl = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |ev: web_sys::MouseEvent| {
            if !menu_open.get_untracked() {
                return;
            }
            let inside = menu_ref
                .get_untracked()
                .and_then(|container| {
                    ev.target()
                        .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
                        .map(|node| container.contains(Some(&node)))
                })
                .unwrap_or(false);
            if !inside {
                set_menu_open.set(false);
            }
        });
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            let _ = doc.add_event_listener_with_callback("mousedown", cl.as_ref().unchecked_ref());
        }
        *shared.borrow_mut() = Some(cl);
        on_cleanup(move || {
            let rc = shared_cleanup.get_value();
            let cb_opt = rc.borrow();
            if let Some(cl) = cb_opt.as_ref() {
                if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                    let _ = doc.remove_event_listener_with_callback(
                        "mousedown",
                        cl.as_ref().unchecked_ref(),
                    );
                }
            }
        });
    }

    // Store meeting_id and speaker_id in StoredValue so event handlers can
    // clone them on every invocation without consuming the closure (Fn not
    // FnOnce requirement from the Leptos event-attribute macros).
    let mid_stored = StoredValue::new(meeting_id);
    let sid_stored = StoredValue::new(speaker_id.clone());

    let is_interactive = speaker_id.is_some();
    // Only show the link menu for clustered speaker ids (them_N pattern).
    let is_linkable = speaker_id
        .as_deref()
        .is_some_and(|id| id.starts_with("them_") || id == "them");

    let on_input = move |ev: web_sys::Event| {
        if let Some(target) = ev.target() {
            if let Ok(input) = target.dyn_into::<HtmlInputElement>() {
                set_draft.set(input.value());
            }
        }
    };

    // Commit a new label value: optimistic update → API call → revert on error.
    // Declared as a plain `move` closure that clones its StoredValues each call
    // so it implements `Fn` (not `FnOnce`).
    //
    // The re-entry guard (`!editing.get_untracked()`) prevents double-commits when
    // Enter → blur fires both commit_for_keydown and commit_for_blur, or when
    // Escape → blur fires similarly.
    let commit = move |new: String| {
        if !editing.try_get_untracked().unwrap_or(false) {
            return;
        }
        let mid = mid_stored.get_value();
        let sid = sid_stored.get_value();
        let new_clone = new.clone();
        let prev = current_label.get_untracked();
        set_current_label.set(new);
        set_editing.set(false);
        if let Some(sid) = sid {
            wasm_bindgen_futures::spawn_local(async move {
                match api::update_speaker_label(&mid, &sid, new_clone).await {
                    Ok(updated) => transcript_sync.cache_meeting(updated).await,
                    Err(e) => {
                        log::warn!("speaker rename failed: {e}");
                        let _ = set_current_label.try_set(prev);
                        transcript_sync.report(&mid, "Speaker rename could not be saved. The previous label was retained; retry when connected.".into());
                    }
                }
            });
        }
    };

    let commit_for_keydown = commit;
    let commit_for_blur = commit;

    let on_keydown = move |ev: KeyboardEvent| {
        match ev.key().as_str() {
            "Enter" => {
                ev.prevent_default();
                commit_for_keydown(draft.get_untracked());
            }
            "Escape" => {
                ev.prevent_default();
                // Revert draft to committed label and close editor.
                set_draft.set(current_label.get_untracked());
                set_editing.set(false);
            }
            _ => {}
        }
    };

    let on_blur = move |_: web_sys::FocusEvent| {
        // DOM removal can dispatch blur after this editor's reactive owner
        // was disposed. An unmounted editor must not read dead draft signals.
        if let Some(value) = draft.try_get_untracked() {
            commit_for_blur(value);
        }
    };

    // Phase 3d: link a speaker to a chosen PersonProfile.
    // All captures are Copy (signals/StoredValue), so this closure is Fn.
    let do_link = move |person_id: String, person_name: String| {
        let mid = mid_stored.get_value();
        let sid_opt = sid_stored.get_value();
        set_menu_open.set(false);
        // Optimistic label update.
        set_current_label.set(person_name);
        if let Some(sid) = sid_opt {
            wasm_bindgen_futures::spawn_local(async move {
                match api::link_speaker_to_person(&mid, &sid, &person_id).await {
                    Ok(updated_meeting) => {
                        // Update the meeting in the global signal.
                        set_meetings.update(|list| {
                            if let Some(slot) = list.iter_mut().find(|m| m.id == updated_meeting.id)
                            {
                                *slot = updated_meeting;
                            }
                        });
                        // Refresh people list (PeopleUpdated was emitted server-side).
                        workflow_executor.refresh_people().await;
                    }
                    Err(e) => {
                        log::warn!("link_speaker_to_person failed: {e}");
                    }
                }
            });
        }
    };

    view! {
        <Show
            when=move || editing.get()
            fallback=move || {
                let label_now = current_label.get();
                if is_interactive {
                    view! {
                        <div class="relative inline-flex items-center gap-0.5">
                            <button
                                type="button"
                                class=format!(
                                    "bruhs-control text-label {text_class} \
                                     inset-ring {ring_class} rounded-seed \
                                     px-2 py-0.5 min-h-control-xs min-w-control-xs cursor-pointer \
                                     hover:opacity-80 transition-opacity"
                                )
                                on:click=move |_| {
                                    set_menu_open.set(false);
                                    set_draft.set(current_label.get_untracked());
                                    set_editing.set(true);
                                }
                            >
                                {label_now}
                            </button>

                            // ▾ menu button (only for linkable speakers)
                            <Show when=move || is_linkable>
                                <button
                                    type="button"
                                    class=format!(
                                        "bruhs-control text-label-sm {text_class} opacity-60 \
                                         hover:opacity-100 transition-opacity px-0.5 min-h-control-xs min-w-control-xs cursor-pointer"
                                    )
                                    on:click=move |ev| {
                                        ev.stop_propagation();
                                        set_menu_open.update(|o| *o = !*o);
                                    }
                                    title="Link to person..."
                                >
                                    "▾"
                                </button>

                                // Dropdown
                                <Show when=move || menu_open.get()>
                                    <div
                                        node_ref=menu_ref
                                        class="absolute top-full left-0 mt-1 z-50 \
                                               min-w-[160px] rounded-grape \
                                               inset-ring inset-ring-longan-700 \
                                               bg-longan-900 py-1"
                                    >
                                        <div class="text-label-sm text-rambutan-500 px-2 pb-1">
                                            "Link to person..."
                                        </div>
                                        {move || {
                                            let ps = people.get();
                                            if ps.is_empty() {
                                                view! {
                                                    <div class="px-2 py-1 text-label text-rambutan-500">
                                                        "No profiles yet"
                                                    </div>
                                                }.into_any()
                                            } else {
                                                ps.into_iter().map(|p| {
                                                    let p_id = p.id.clone();
                                                    let p_name = p.display_name.clone();
                                                    let p_name_display = p.display_name;
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="bruhs-control w-full text-left px-2 py-1 min-h-control-xs \
                                                                   text-label text-rambutan-200 \
                                                                   hover:bg-longan-800 transition-colors"
                                                            on:click=move |_| {
                                                                do_link(p_id.clone(), p_name.clone());
                                                            }
                                                        >
                                                            {p_name_display}
                                                        </button>
                                                    }
                                                }).collect_view().into_any()
                                            }
                                        }}
                                        <button
                                            type="button"
                                            class="bruhs-control w-full text-left px-2 py-1 min-h-control-xs \
                                                   text-label text-rambutan-500 \
                                                   hover:bg-longan-800 transition-colors \
                                                   mt-1"
                                            on:click=move |_| set_menu_open.set(false)
                                        >
                                            "Cancel"
                                        </button>
                                    </div>
                                </Show>
                            </Show>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <span
                            class=format!(
                                "text-label {text_class} \
                                 inset-ring {ring_class} rounded-seed \
                                 px-2 py-0.5 opacity-60"
                            )
                        >
                            {label_now}
                        </span>
                    }.into_any()
                }
            }
        >
            <input
                type="text"
                node_ref=input_ref
                aria-label="Speaker name"
                class=format!(
                    "bruhs-control text-label {text_class} \
                     bg-transparent inset-ring {ring_class} rounded-seed \
                     px-2 py-0.5 min-h-control-xs outline-none min-w-0 w-[120px]"
                )
                prop:value=move || draft.get()
                on:input=on_input
                on:keydown=on_keydown
                on:blur=on_blur
            />
        </Show>
    }
}
