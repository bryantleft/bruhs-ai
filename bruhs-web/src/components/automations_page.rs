use bruhs_models::logic::workflow_review as review;
use bruhs_models::{
    focus_workflow_operations as focus_operations, AgentAccess, AgentDomain, WorkflowOperation,
    WorkflowPreview, WorkflowStatus, PROTECT_FOCUS_SUGGESTION_ID,
};
use leptos::prelude::*;

use crate::state::{
    AutomationStateSignal, CalendarEventsSignal, CapturesSignal, InboxConversationsSignal,
    KnowledgeDocumentsSignal, LifeContextSignal, ReviewedWorkflowSignal, WorkItemsSignal,
};
use crate::ui::{Button, ButtonSize, ButtonVariant};

#[component]
pub fn AutomationsPage() -> impl IntoView {
    let AutomationStateSignal(automation) = expect_context::<AutomationStateSignal>();
    let WorkItemsSignal(work_items) = expect_context::<WorkItemsSignal>();
    let CalendarEventsSignal(events) = expect_context::<CalendarEventsSignal>();
    let CapturesSignal(captures) = expect_context::<CapturesSignal>();
    let KnowledgeDocumentsSignal(documents) = expect_context::<KnowledgeDocumentsSignal>();
    let InboxConversationsSignal(conversations) = expect_context::<InboxConversationsSignal>();
    let LifeContextSignal(life) = expect_context::<LifeContextSignal>();
    let threads = expect_context::<crate::state::ThreadsSignal>().0;
    let meeting_notes =
        expect_context::<crate::workflow_executor::WorkflowExecutor>().meeting_notes;

    Effect::new(move |_| {
        if !automation.ready() {
            return;
        }
        // Tracked, so the suggestion appears once tasks load after the store.
        // Nothing to focus on yet: no suggestion (Today does the same). The
        // store is only written when the suggestion is actually added.
        let unfinished =
            work_items.with(|items| items.iter().filter(|item| !item.is_completed()).count());
        let exists = automation.with(|state| {
            state
                .suggestions
                .iter()
                .any(|suggestion| suggestion.id == PROTECT_FOCUS_SUGGESTION_ID)
        });
        if unfinished == 0 || exists {
            return;
        }
        // Shared with Today and desktop: the same wording and evidence.
        let entries = events.with_untracked(Vec::len);
        automation.update(|state| {
            state.offer_focus_suggestion(unfinished, entries, crate::clock::now_ms());
        });
    });

    let active_workflow = RwSignal::new(None::<String>);
    let ReviewedWorkflowSignal(reviewed) = expect_context();
    let preview = RwSignal::new(None::<WorkflowPreview>);
    let execution_error = RwSignal::new(None::<String>);

    // A workflow made from an agent's draft keeps the run it came from, so
    // the decision on it flows back to that agent (`crate::agent_updates`).
    let make_preview =
        move |operations: Vec<WorkflowOperation>, title: &str, run_id: Option<String>| {
            let now = crate::clock::now_ms();
            let mut workflow_id = String::new();
            let mut next_preview = None;
            automation.update(|state| {
                workflow_id = match run_id {
                    Some(run_id) => state.create_reactive_workflow(title, operations, run_id, now),
                    None => state.create_workflow(title, operations, now),
                };
                next_preview = state.preview(&workflow_id, now);
            });
            reviewed.set(Some(workflow_id.clone()));
            active_workflow.set(Some(workflow_id));
            preview.set(next_preview);
        };

    let recheck_preview = move |_| {
        let Some(id) = active_workflow.get_untracked() else {
            return;
        };
        let next = automation.try_update(|state| state.preview(&id, crate::clock::now_ms()));
        preview.set(next.flatten());
    };

    // A started workflow goes on show in the history, which carries its
    // Run, Pause and Undo controls, as desktop starts the workflow on show.
    let start_job = move |_| {
        let Some(id) = active_workflow.get_untracked() else {
            return;
        };
        let started = automation
            .try_update(|state| state.start_job(&id, crate::clock::now_ms()))
            .flatten();
        if started.is_some() {
            reviewed.set(Some(id));
        }
    };

    let decline_dry_run = move |_| {
        let Some(id) = active_workflow.get_untracked() else {
            return;
        };
        automation.update(|state| {
            let _ = state.decline_workflow(&id, crate::clock::now_ms());
        });
    };
    let executor = expect_context::<crate::workflow_executor::WorkflowExecutor>();
    // Controls that change records wait for the store, the executor and any
    // pending save.
    let locked = move || {
        !automation.editable()
            || matches!(
                automation.status.get(),
                crate::durable_metadata::SaveState::Saving
            )
            || !executor.ready.get()
    };

    view! {
        <section class="flex min-h-0 flex-1 flex-col bg-longan-950" aria-labelledby="automations-title">
            <header class="shrink-0 border-b border-longan-800/50 px-4 py-3 sm:px-6">
                <h1 id="automations-title" class="text-h3 text-rambutan-100">"Agent workflows"</h1>
                <p class="mt-0.5 text-body-sm text-rambutan-500">"Preview changes, grant only what is needed, and keep every action reversible."</p>
            </header>
            <super::metadata_status::MetadataStatus status=automation.status retry=Callback::new(move |_| automation.retry()) recovery=Signal::derive(move || automation.recovery_json()) />
            <Show when=move || !executor.ready.get()>
                <p role="status" class="px-4 py-2 text-body-sm text-rambutan-400">"Loading local workflow records…"</p>
                {move || executor.load_error.get().map(|message| view! {
                    <div class="px-4 py-2"><p role="alert">{message}</p><button type="button" class="py-2 text-label-sm text-persimmon-300" on:click=move |_| executor.load()>"Retry loading records"</button></div>
                })}
            </Show>
            <div class="flex-1 overflow-y-auto px-4 py-4 sm:px-6 sm:py-5">
                // Outside the fieldset: connecting does not wait on a workflow save.
                <div class="mx-auto mb-4 max-w-6xl">
                    <super::mcp_connection::McpConnectionPanel />
                </div>
                {move || execution_error.get().map(|message| view! {
                    <p role="alert" class="mx-auto mb-3 max-w-6xl rounded-grape bg-longan-900 px-3 py-2 text-body-sm text-lychee-300">{message}</p>
                })}
                <div class="mx-auto grid max-w-6xl gap-4 lg:grid-cols-[minmax(0,1fr)_22rem]">
                    <fieldset disabled=locked class="m-0 min-w-0 space-y-4 border-0 p-0">
                        <super::mcp_review::WorkflowReviews shown=Signal::derive(move || active_workflow.get()) error=execution_error />
                        <Show when=move || preview.get().is_some() && automation.with(|state| state.workflows.iter().any(|workflow| Some(&workflow.id) == active_workflow.get().as_ref() && workflow.status == WorkflowStatus::Previewed)) fallback=|| ()>
                            <section class="rounded-grape bg-longan-900/70 p-4 inset-ring inset-ring-longan-700/50" aria-labelledby="dry-run-title">
                                <div class="flex items-center justify-between gap-3">
                                    <div>
                                        <h2 id="dry-run-title" class="text-h4 text-rambutan-100">{review::PREVIEW_CHANGES}</h2>
                                        <p class="text-body-sm text-rambutan-500">{review::NOTHING_RUN_YET}</p>
                                    </div>
                                    <Button variant=ButtonVariant::Ghost size=ButtonSize::Small on_click=Callback::new(recheck_preview)>{review::RECHECK_GRANTS}</Button>
                                </div>
                                {move || automation.with(|state| state.workflows.iter().find(|workflow| Some(&workflow.id) == active_workflow.get().as_ref()).map(|workflow| {
                                    let operations = workflow.steps.iter().map(|step| step.operation.clone()).collect();
                                    view! { <super::workflow_payload::WorkflowPayload operations=operations /> }
                                }))}
                                <Show when=move || preview.get().is_some_and(|preview| !preview.allowed) fallback=|| ()>
                                    <p role="alert" class="mt-3 text-body-sm text-durian-300">{move || preview.get().and_then(|preview| review::grant_write_for(&preview.blocked_domains)).unwrap_or_default()}</p>
                                </Show>
                                <div class="mt-3 flex flex-wrap gap-2">
                                    <Button variant=ButtonVariant::Primary size=ButtonSize::Small disabled=Signal::derive(move || !preview.get().is_some_and(|preview| preview.allowed)) on_click=Callback::new(start_job)>
                                        {review::START_TRANSACTION}
                                    </Button>
                                    // A dry run you decide against is declined here, so it
                                    // never holds up an MCP client's proposal.
                                    <Button variant=ButtonVariant::Ghost size=ButtonSize::Small on_click=Callback::new(decline_dry_run)>
                                        {review::DECLINE_PROPOSAL}
                                    </Button>
                                </div>
                            </section>
                        </Show>

                        <section class="rounded-grape bg-longan-900/70 p-4 inset-ring inset-ring-longan-700/50" aria-labelledby="jobs-title">
                            <h2 id="jobs-title" class="text-h4 text-rambutan-100">{review::BACKGROUND_JOBS}</h2>
                            <p class="text-body-sm text-rambutan-500">{review::BACKGROUND_JOBS_NOTE}</p>
                            <div class="mt-3 space-y-2">
                                // A record of the newest jobs. Their controls are on the
                                // workflow on show in Workflow history, as on desktop.
                                {move || automation.with(|state| {
                                    let jobs = state.jobs.iter().rev().filter(|job| review::active_job(job.status))
                                        .chain(state.jobs.iter().rev().filter(|job| !review::active_job(job.status)));
                                    jobs.take(review::JOBS_SHOWN).map(|job| {
                                    let status = job.status;
                                    let next_step = job.next_step;
                                    let workflow = state.workflows.iter().find(|workflow| workflow.id == job.workflow_id);
                                    let total = workflow.map_or(0, |workflow| workflow.steps.len());
                                    let review_id = job.workflow_id.clone();
                                    let active = review::active_job(status);
                                    view! {
                                        <div class="flex flex-wrap items-center justify-between gap-3 rounded-grape bg-longan-950/60 px-3 py-2">
                                            <div>
                                                <p class="text-label text-rambutan-200">{workflow.map_or_else(|| "Workflow".to_owned(), |workflow| workflow.title.clone())}</p>
                                                <p class="text-label-sm text-rambutan-400"><span class="mr-2">{review::job_status(status, next_step)}</span><span>{review::job_progress(next_step, total)}</span></p>
                                            </div>
                                            {(!active).then(|| view! { <span class="text-label-sm text-pandan-300">{review::CHECKPOINTED}</span> })}
                                            <super::workflow_payload::WorkflowReview workflow_id=review_id />
                                        </div>
                                    }
                                    }).collect_view()
                                })}
                            </div>
                        </section>

                        <section class="rounded-grape bg-longan-900/70 p-4 inset-ring inset-ring-longan-700/50" aria-labelledby="audit-title">
                            <h2 id="audit-title" class="text-h4 text-rambutan-100">{review::AUDIT_TIMELINE}</h2>
                            <div class="mt-3 space-y-2">
                                {move || automation.with(|state| state.audit.iter().rev().take(review::AUDIT_SHOWN).cloned().map(|event| view! {
                                    <div class="border-l border-blueberry-500/30 pl-3">
                                        <p class="text-label-sm text-blueberry-300">{format!("{:?}", event.kind)}</p>
                                        <p class="text-body-sm text-rambutan-300">{event.message}</p>
                                    </div>
                                }).collect_view())}
                            </div>
                        </section>
                        <section class="rounded-grape bg-longan-900/70 p-4 inset-ring inset-ring-longan-700/50" aria-labelledby="suggestions-title">
                            <div class="flex items-center justify-between gap-3">
                                <div>
                                    <h2 id="suggestions-title" class="text-h4 text-rambutan-100">{bruhs_models::suggestion_copy::TITLE}</h2>
                                    <p class="text-body-sm text-rambutan-500">{bruhs_models::suggestion_copy::DESCRIPTION}</p>
                                </div>
                                <Button class="whitespace-nowrap" variant=ButtonVariant::Ghost size=ButtonSize::Small on_click=Callback::new(move |_| make_preview(focus_operations(crate::clock::now_ms()), "Protect focus", None))>
                                    {bruhs_models::suggestion_copy::NEW_DRY_RUN}
                                </Button>
                            </div>
                            <div class="mt-3 space-y-2">
                                {move || automation.with(|state| state.surfaceable_suggestions(crate::clock::now_ms()).into_iter().map(|suggestion| {
                                    let id = suggestion.id.clone();
                                    let id_for_preview = id.clone();
                                    let title = suggestion.title.clone();
                                    let workflow_title = title.clone();
                                    let operations = suggestion.operations.clone();
                                    let preview_label = bruhs_models::suggestion_copy::preview(operations.len());
                                    view! {
                                        <article class="rounded-grape bg-longan-950/70 p-3 inset-ring inset-ring-longan-700/40">
                                            <div class="flex items-start justify-between gap-3">
                                                <div class="min-w-0">
                                                    <h3 class="text-label text-rambutan-200">{title}</h3>
                                                    <p class="mt-1 text-body-sm text-rambutan-400">{suggestion.explanation.clone()}</p>
                                                    <p class="mt-2 text-label-sm text-blueberry-300">{bruhs_models::suggestion_copy::evidence(&suggestion.evidence)}</p>
                                                </div>
                                                <button type="button" class="shrink-0 text-label-sm text-rambutan-500 hover:text-rambutan-200 cursor-pointer" aria-label=bruhs_models::suggestion_copy::DISMISS_LABEL on:click=move |_| automation.update(|state| { let _ = state.dismiss_suggestion(&id, crate::clock::now_ms()); })>{bruhs_models::suggestion_copy::DISMISS}</button>
                                            </div>
                                            <button type="button" class="mt-3 rounded-grape bg-persimmon-500 px-3 py-1.5 text-label-sm text-longan-950 hover:bg-persimmon-400 cursor-pointer" on:click=move |_| {
                                                automation.update(|state| { let _ = state.mark_suggestion_surfaced(&id_for_preview, crate::clock::now_ms()); });
                                                make_preview(operations.clone(), &workflow_title, None);
                                            }>{preview_label}</button>
                                        </article>
                                    }
                                }).collect_view())}
                            </div>
                        </section>

                    </fieldset>

                    <aside class="space-y-4">
                        <fieldset disabled=locked class="m-0 min-w-0 border-0 p-0">
                        <section class="rounded-grape bg-longan-900/70 p-4 inset-ring inset-ring-longan-700/50" aria-labelledby="capabilities-title">
                            <h2 id="capabilities-title" class="text-h4 text-rambutan-100">{review::CAPABILITY_GRANTS}</h2>
                            <p class="text-body-sm text-rambutan-500">{review::CAPABILITY_GRANTS_NOTE}</p>
                            <div class="mt-3 space-y-2">
                                {AgentDomain::ALL.into_iter().map(|domain| view! {
                                    <div class="flex items-center justify-between gap-3">
                                        <span class="text-label-sm text-rambutan-300">{domain.label()}</span>
                                        <div class="flex gap-1">
                                            {[AgentAccess::Read, AgentAccess::Write].into_iter().map(|access| view! {
                                                <button
                                                    type="button"
                                                    aria-label=format!("Toggle {} {} access", domain.label(), match access { AgentAccess::Read => "Read", AgentAccess::Write => "Write" })
                                                    aria-pressed=move || automation.with(|state| state.permissions.allows(domain, access)).to_string()
                                                    class=move || if automation.with(|state| state.permissions.allows(domain, access)) { "rounded-grape bg-blueberry-500/15 px-2 py-1 text-label-sm text-blueberry-200 inset-ring inset-ring-blueberry-400/20 cursor-pointer" } else { "rounded-grape bg-longan-950/60 px-2 py-1 text-label-sm text-rambutan-400 inset-ring inset-ring-longan-700/40 cursor-pointer hover:text-rambutan-300" }
                                                    on:click=move |_| automation.update(|state| {
                                                        let allowed = state.permissions.allows(domain, access);
                                                        state.permissions.set(domain, access, !allowed);
                                                    })
                                                >{match access { AgentAccess::Read => "Read", AgentAccess::Write => "Write" }}</button>
                                            }).collect_view()}
                                        </div>
                                    </div>
                                }).collect_view()}
                            </div>
                        </section>
                        </fieldset>

                        <section class="rounded-grape bg-longan-900/70 p-4 inset-ring inset-ring-longan-700/50">
                            <p class="text-label-sm uppercase tracking-wide text-rambutan-400">{review::SAFETY_CONTRACT}</p>
                            <p class="mt-2 text-body-sm text-rambutan-300">{review::SAFETY_CONTRACT_NOTE}</p>
                            <p class="mt-2 text-label-sm text-pandan-300">{move || automation.with(|state| review::tools_and_workflows(bruhs_models::agent_tool_definitions().len(), state.workflows.len()))}</p>
                            <p class="mt-1 text-label-sm text-rambutan-400">{move || {
                                let count = meeting_notes.with(Vec::len) + threads.with(Vec::len) + work_items.with(Vec::len) + events.with(Vec::len) + captures.with(Vec::len) + documents.with(Vec::len) + conversations.with(Vec::len) + life.with(|life| life.finance.transactions.len() + life.health.workouts.len());
                                review::local_records(count)
                            }}</p>
                        </section>

                        // Browsing changes no record, so it never waits on a save;
                        // the controls of the workflow on show do.
                        <super::workflow_history::WorkflowHistory locked=Signal::derive(locked) error=execution_error />
                    </aside>
                </div>
                <super::reactive_automations::ReactiveAutomations on_preview=Callback::new(move |(title, operations, run_id): super::reactive_automations::DraftPreview| make_preview(operations, &title, Some(run_id))) />
            </div>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_preset_is_cross_domain_and_reversible_by_identity() {
        let operations = focus_operations(1_000);
        assert_eq!(operations.len(), 3);
        assert_eq!(operations[0].domain(), AgentDomain::Tasks);
        assert_eq!(operations[1].domain(), AgentDomain::Calendar);
        assert_eq!(operations[2].domain(), AgentDomain::Capture);
    }

    #[test]
    fn default_automation_state_keeps_sensitive_domains_off() {
        let state = bruhs_models::AutomationState::default();
        for domain in [AgentDomain::Finance, AgentDomain::Health] {
            assert!(!state.permissions.allows(domain, AgentAccess::Read));
            assert!(!state.permissions.allows(domain, AgentAccess::Write));
        }
    }
}
