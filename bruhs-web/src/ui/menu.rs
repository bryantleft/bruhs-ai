//! Floating menu primitive (bruhs "floating" tone: longan-700 + white/15
//! ring). A transparent full-screen backdrop closes it on outside click;
//! Escape closes it too.

use bruhs_models::logic::menu::menu_step;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuAlign {
    #[default]
    Start,
    End,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuSide {
    #[default]
    Bottom,
    Top,
}

#[component]
pub fn Menu(
    /// Open state, owned by the caller so triggers elsewhere can toggle it.
    open: RwSignal<bool>,
    #[prop(optional)] align: MenuAlign,
    #[prop(optional)] side: MenuSide,
    /// Extra classes on the popup (e.g. `min-w-[16rem]`).
    #[prop(optional, into)]
    class: String,
    /// Accessible name for the menu.
    #[prop(optional, into)]
    label: String,
    /// The trigger control; the caller wires its `on:click` to `open`.
    #[prop(into)]
    trigger: ViewFn,
    #[prop(optional)] focus_trigger: Option<NodeRef<leptos::html::Button>>,
    children: ChildrenFn,
) -> impl IntoView {
    let pos = match (align, side) {
        (MenuAlign::Start, MenuSide::Bottom) => "left-0 top-full mt-1",
        (MenuAlign::End, MenuSide::Bottom) => "right-0 top-full mt-1",
        (MenuAlign::Start, MenuSide::Top) => "left-0 bottom-full mb-1",
        (MenuAlign::End, MenuSide::Top) => "right-0 bottom-full mb-1",
    };
    let popup_class = format!(
        "absolute z-50 min-w-[12rem] max-w-[22rem] rounded-grape bg-longan-700 inset-ring inset-ring-white/15 p-1 {pos} {class}"
    );

    let popup = NodeRef::<leptos::html::Div>::new();
    let close = move || {
        open.set(false);
        if let Some(trigger) = focus_trigger.and_then(|node| node.get_untracked()) {
            let _ = trigger.focus();
        }
    };
    if focus_trigger.is_some() {
        Effect::new(move |_| {
            if open.get() {
                if let Some(first) = popup
                    .get()
                    .and_then(|el| menu_buttons(&el).into_iter().next())
                {
                    let _ = first.focus();
                }
            }
        });
    }
    let escape =
        leptos::leptos_dom::helpers::window_event_listener(leptos::ev::keydown, move |event| {
            if event.key() == "Escape" && open.try_get_untracked().unwrap_or(false) {
                close();
            }
        });
    on_cleanup(move || escape.remove());

    view! {
        <div class="relative inline-flex">
            {trigger.run()}
            <Show when=move || open.get() fallback=|| ()>
                <div
                    class="fixed inset-0 z-40 cursor-default"
                    aria-hidden="true"
                    on:click=move |_| close()
                />
                <div node_ref=popup class=popup_class.clone() role="menu" aria-label=label.clone()
                    on:keydown=move |event: web_sys::KeyboardEvent| {
                        if focus_trigger.is_none() {
                            return;
                        }
                        match event.key().as_str() {
                            "Escape" => {
                                event.prevent_default();
                                event.stop_propagation();
                                close();
                            }
                            "Tab" => close(),
                            key => {
                                let Some(popup) = popup.get_untracked() else { return };
                                let items = menu_buttons(&popup);
                                let active = document().active_element();
                                let current = items.iter().position(|item| item.is_same_node(active.as_deref()));
                                if let Some(next) = menu_step(current, items.len(), key) {
                                    event.prevent_default();
                                    event.stop_propagation();
                                    let _ = items[next].focus();
                                }
                            }
                        }
                    }>
                    {children()}
                </div>
            </Show>
        </div>
    }
}

fn menu_buttons(menu: &web_sys::HtmlDivElement) -> Vec<web_sys::HtmlElement> {
    let Ok(items) = menu.query_selector_all("button[role=menuitem]:not([disabled])") else {
        return Vec::new();
    };
    (0..items.length())
        .filter_map(|index| items.item(index)?.dyn_into().ok())
        .collect()
}

pub struct MenuAction {
    pub label: &'static str,
    pub icon: &'static str,
    pub run: Callback<()>,
    pub disabled: Signal<bool>,
    pub destructive: bool,
}

impl MenuAction {
    pub fn new(
        label: &'static str,
        icon: &'static str,
        run: impl Fn(()) + Send + Sync + 'static,
    ) -> Self {
        Self {
            label,
            icon,
            run: Callback::new(run),
            disabled: Signal::derive(|| false),
            destructive: false,
        }
    }
}

#[component]
pub fn ActionMenu(
    #[prop(into)] id: String,
    #[prop(into)] label: String,
    actions: Vec<MenuAction>,
    /// The trigger waits, as the row's other controls do.
    #[prop(optional, into)]
    disabled: Signal<bool>,
) -> impl IntoView {
    use super::{button_class, ButtonSize, ButtonVariant, Icon};

    let open = RwSignal::new(false);
    let trigger = NodeRef::<leptos::html::Button>::new();
    let id = StoredValue::new(id);
    let name = StoredValue::new(label.clone());
    view! {
        <Menu open align=MenuAlign::End label focus_trigger=trigger
            trigger=move || view! {
                <button
                    node_ref=trigger id=id.get_value() type="button"
                    class=button_class(ButtonVariant::Ghost, ButtonSize::IconDefault, "")
                    aria-label=name.get_value() title=name.get_value() aria-haspopup="menu" aria-expanded=move || open.get().to_string()
                    disabled=move || disabled.get()
                    on:click=move |_| open.update(|open| *open = !*open)
                    on:keydown=move |event| {
                        if event.key() == "ArrowDown" {
                            event.prevent_default();
                            open.set(true);
                        }
                    }
                ><Icon name="ellipsis" size=16 /></button>
            }
        >
            {actions.iter().map(|action| {
                let MenuAction { label, icon, run, disabled, destructive } = *action;
                view! {
                    {destructive.then(|| view! { <MenuSeparator /> })}
                    <button
                        type="button" role="menuitem" tabindex="-1"
                        class=format!("bruhs-control flex min-h-control w-full items-center gap-2 rounded-seed px-2 py-1.5 text-left text-label-sm focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-persimmon-400 disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer {}", if destructive { "text-lychee-300 hover:bg-lychee-500/10" } else { "text-rambutan-200 hover:bg-longan-800/60 hover:text-rambutan-100" })
                        disabled=move || disabled.get()
                        on:click=move |_| {
                            open.set(false);
                            if let Some(trigger) = trigger.get_untracked() {
                                let _ = trigger.focus();
                            }
                            run.run(());
                            // A command can update the record and recreate its toolbar.
                            request_animation_frame(move || {
                                if document().active_element().is_none_or(|el| el.tag_name() == "BODY") {
                                    if let Some(button) = id.try_get_value().and_then(|id| document().get_element_by_id(&id)).and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
                                        let _ = button.focus();
                                    }
                                }
                            });
                        }
                    ><Icon name=icon />{label}</button>
                }
            }).collect_view()}
        </Menu>
    }
}

#[component]
pub fn MenuItem(
    #[prop(optional)] on_select: Option<Callback<()>>,
    #[prop(optional, into)] selected: Signal<bool>,
    /// Secondary line under the label.
    #[prop(optional, into)]
    description: String,
    #[prop(optional)] destructive: bool,
    #[prop(optional, into)] class: String,
    children: Children,
) -> impl IntoView {
    let tone = if destructive {
        "text-lychee-300 hover:bg-lychee-500/10"
    } else {
        "text-rambutan-200 hover:bg-longan-800/60 hover:text-rambutan-100"
    };
    let base = format!(
        "flex min-h-control w-full flex-col items-start justify-center gap-0.5 rounded-seed px-2 py-1.5 text-left text-label-sm transition-colors cursor-pointer {tone} {class}"
    );
    let base_selected = format!("{base} bg-longan-800/60 text-rambutan-100");
    let has_description = !description.is_empty();
    view! {
        <button
            type="button"
            role="menuitem"
            aria-checked=move || selected.get().to_string()
            class=move || if selected.get() { base_selected.clone() } else { base.clone() }
            on:click=move |_| {
                if let Some(cb) = on_select {
                    cb.run(());
                }
            }
        >
            <span class="flex w-full items-center gap-2">{children()}</span>
            {has_description.then(|| view! {
                <span class="text-label-sm text-rambutan-400">{description.clone()}</span>
            })}
        </button>
    }
}

/// Hairline between menu groups.
#[component]
pub fn MenuSeparator() -> impl IntoView {
    view! { <div role="separator" class="my-1 h-px bg-white/10" /> }
}
