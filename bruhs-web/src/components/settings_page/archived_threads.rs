//! Settings → Archived threads (desktop `render_archived_threads`): each
//! archived thread with when it was archived, Restore and Delete. Delete
//! asks first unless Settings turned the question off.

use bruhs_models::logic::sidebar::{
    archived_timing, thread_delete_question, ARCHIVED_DELETE_DETAIL, ARCHIVED_THREADS_EMPTY,
    THREAD_DELETE_LABEL,
};
use bruhs_models::time::{format_relative_ms, RelativeTimeStyle};
use leptos::prelude::*;

use crate::state::{now_epoch_ms, ArchivedThreadsSignal, ConfirmThreadDeleteSignal, Thread};
use crate::thread_catalog::ThreadCatalog;
use crate::ui::{button_class, Button, ButtonSize, ButtonVariant, Dialog};

/// The row's second line: its project (when it has one) and timing.
fn detail(thread: &Thread, now: bruhs_models::EpochMs) -> String {
    let at = thread.archived_at.unwrap_or(thread.updated_at);
    let age = format_relative_ms(at, now, RelativeTimeStyle::Compact);
    let timing = archived_timing(thread.archived_at.is_some(), &age);
    if thread.project_name.is_empty() {
        timing
    } else {
        format!("{} ({timing})", thread.project_name)
    }
}

fn title(thread: &Thread) -> String {
    bruhs_models::logic::text::plain_title(&thread.title).into_owned()
}

#[component]
pub fn ArchivedThreads() -> impl IntoView {
    let ArchivedThreadsSignal(archived) = expect_context::<ArchivedThreadsSignal>();
    let catalog = expect_context::<ThreadCatalog>();
    let confirm = use_context::<ConfirmThreadDeleteSignal>()
        .map_or_else(|| RwSignal::new(true), |signal| signal.0);
    let pending = RwSignal::new(None::<(String, String)>);
    let delete = move |id: String, title: String| {
        if confirm.get_untracked() {
            pending.set(Some((id, title)));
        } else {
            catalog.forget_archived(&id);
        }
    };

    view! {
        <div data-archived-threads>
            <Show
                when=move || archived.with(|rows| !rows.is_empty())
                fallback=|| view! {
                    <p class="px-4 py-3.5 text-label-sm text-rambutan-400">{ARCHIVED_THREADS_EMPTY}</p>
                }
            >
                <ul role="list" class="divide-y divide-longan-800/70">
                    <For
                        each=move || archived.get()
                        key=|thread| (thread.id.clone(), thread.archived_at)
                        children=move |thread| {
                            let id = thread.id.clone();
                            let delete_id = thread.id.clone();
                            let row_id = thread.id.clone();
                            let name = title(&thread);
                            let delete_name = name.clone();
                            let line = detail(&thread, now_epoch_ms());
                            view! {
                                <li data-archived-thread=row_id class="flex items-center gap-3 px-4 py-3">
                                    <div class="flex min-w-0 flex-1 flex-col">
                                        <span class="truncate text-label text-rambutan-100">{name.clone()}</span>
                                        <span class="truncate text-label-sm text-rambutan-400">{line}</span>
                                    </div>
                                    <button
                                        type="button"
                                        aria-label=format!("Restore {name}")
                                        class=button_class(ButtonVariant::Outline, ButtonSize::Small, "shrink-0 cursor-pointer")
                                        on:click=move |_| catalog.restore(&id)
                                    >
                                        "Restore"
                                    </button>
                                    <button
                                        type="button"
                                        aria-label=format!("Delete archived thread {delete_name}")
                                        class=button_class(ButtonVariant::Outline, ButtonSize::Small, "shrink-0 cursor-pointer")
                                        on:click=move |_| delete(delete_id.clone(), delete_name.clone())
                                    >
                                        "Delete"
                                    </button>
                                </li>
                            }
                        }
                    />
                </ul>
            </Show>
        </div>
        <Dialog
            open=Signal::derive(move || pending.get().is_some())
            on_close=Callback::new(move |_| pending.set(None))
            max_width="max-w-sm"
            label=THREAD_DELETE_LABEL
        >
            <div data-archived-delete-confirm class="space-y-4 p-4">
                <h2 class="text-body text-rambutan-100">
                    {move || pending.get().map(|(_, title)| thread_delete_question(&title)).unwrap_or_default()}
                </h2>
                // rambutan-300 clears WCAG AA on the modal surface.
                <p class="text-label-sm text-rambutan-300">{ARCHIVED_DELETE_DETAIL}</p>
                <div class="flex justify-end gap-2">
                    <Button
                        variant=ButtonVariant::Ghost
                        size=ButtonSize::Small
                        on_click=Callback::new(move |_| pending.set(None))
                    >
                        "Cancel"
                    </Button>
                    <Button
                        variant=ButtonVariant::Destructive
                        size=ButtonSize::Small
                        on_click=Callback::new(move |_| {
                            if let Some((id, _)) = pending.get_untracked() {
                                pending.set(None);
                                catalog.forget_archived(&id);
                            }
                        })
                    >
                        "Delete"
                    </Button>
                </div>
            </div>
        </Dialog>
    }
}
