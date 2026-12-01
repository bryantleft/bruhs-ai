use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// Move keyboard focus after route rendering, without an animated scroll delay.
pub(super) fn focus_record(id: String) {
    leptos::prelude::request_animation_frame(move || {
        if let Some(element) = document().get_element_by_id(&id) {
            if let Some(element) = element.dyn_ref::<web_sys::HtmlElement>() {
                let _ = element.focus();
                let options = web_sys::ScrollIntoViewOptions::new();
                options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                options.set_inline(web_sys::ScrollLogicalPosition::Nearest);
                element.scroll_into_view_with_scroll_into_view_options(&options);
            }
        }
    });
}

/// Keep the same list position when a route remounts its browser pane.
pub(super) fn restore_scroll(node: NodeRef<leptos::html::Div>, position: StoredValue<i32>) {
    Effect::new(move |_| {
        if let Some(node) = node.get() {
            node.set_scroll_top(position.get_value());
        }
    });
}

pub(super) fn remember_scroll(event: &web_sys::Event, position: StoredValue<i32>) {
    if let Some(node) = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
    {
        if node.client_height() > 0 {
            position.set_value(node.scroll_top());
        }
    }
}
