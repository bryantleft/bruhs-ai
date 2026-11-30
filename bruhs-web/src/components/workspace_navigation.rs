//! Unified single-row workspace top bar: carries the sidebar toggle and,
//! in Chat view, merges the active thread breadcrumb and right-panel controls
//! directly into the same 44px bar.

use leptos::prelude::*;

use crate::components::chat_header::ChatHeader;
use crate::state::{ActiveThreadId, ActiveView, AppView, SetSidebarOpen, SidebarOpen};
use crate::ui::Icon;

#[component]
pub fn WorkspaceNavigation() -> impl IntoView {
    let SidebarOpen(sidebar_open) = expect_context::<SidebarOpen>();
    let SetSidebarOpen(set_sidebar_open) = expect_context::<SetSidebarOpen>();
    let ActiveView(active_view) = expect_context::<ActiveView>();
    let ActiveThreadId(active_thread_id) = expect_context::<ActiveThreadId>();

    view! {
        <header aria-label="Workspace" class="relative flex h-11 shrink-0 items-center gap-2 px-3">
            <span aria-hidden="true" class="pointer-events-none absolute inset-x-0 bottom-0 h-px bg-longan-800/50"></span>
            <button type="button" aria-label="Toggle sidebar (⌘B)"
                title="Toggle sidebar (⌘B)"
                aria-expanded=move || sidebar_open.get().to_string()
                class="bruhs-control inline-flex size-control-sm shrink-0 items-center justify-center rounded-grape text-rambutan-400 hover:bg-longan-800/50 hover:text-rambutan-100 cursor-pointer"
                on:click=move |_| set_sidebar_open.set(!sidebar_open.get_untracked())>
                <Icon name="panel-left" size=16 />
            </button>
            {move || {
                (active_view.get() == AppView::Chat)
                    .then(|| active_thread_id.get())
                    .flatten()
                    .map(|thread_id| view! { <ChatHeader thread_id=thread_id /> })
            }}
        </header>
    }
}
