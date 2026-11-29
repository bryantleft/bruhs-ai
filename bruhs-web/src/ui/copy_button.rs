//! Small copy-to-clipboard button: `copy` glyph, flips to a green `check`
//! for 1.5s after a click. Uses the async Clipboard API through `Reflect`
//! so no extra web-sys feature is needed.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::ui::Icon;

/// Write text and wait for the browser to confirm the copy.
pub async fn write_clipboard(text: &str) -> Result<(), ()> {
    let window = web_sys::window().ok_or(())?;
    let clipboard =
        js_sys::Reflect::get(&window.navigator(), &"clipboard".into()).map_err(|_| ())?;
    if clipboard.is_null() || clipboard.is_undefined() {
        return Err(());
    }
    let write_text = js_sys::Reflect::get(&clipboard, &"writeText".into()).map_err(|_| ())?;
    let write_text = write_text.dyn_into::<js_sys::Function>().map_err(|_| ())?;
    let result = write_text
        .call1(&clipboard, &wasm_bindgen::JsValue::from_str(text))
        .map_err(|_| ())?;
    let promise = result.dyn_into::<js_sys::Promise>().map_err(|_| ())?;
    wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .map(|_| ())
        .map_err(|_| ())
}

/// Write `text` to the system clipboard; silently no-ops when the API is
/// unavailable (insecure context, old browser).
pub fn copy_to_clipboard(text: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let navigator = window.navigator();
    let Ok(clipboard) = js_sys::Reflect::get(&navigator, &"clipboard".into()) else {
        return;
    };
    if clipboard.is_undefined() || clipboard.is_null() {
        return;
    }
    let Ok(write_text) = js_sys::Reflect::get(&clipboard, &"writeText".into()) else {
        return;
    };
    let Ok(write_text) = write_text.dyn_into::<js_sys::Function>() else {
        return;
    };
    let _ = write_text.call1(&clipboard, &wasm_bindgen::JsValue::from_str(text));
}

#[component]
pub fn CopyButton(
    /// Text placed on the clipboard.
    #[prop(into)]
    text: String,
    /// Accessible name / tooltip. Default "Copy".
    #[prop(optional, into)]
    label: String,
    /// Glyph displayed before copying.
    #[prop(default = "copy")]
    icon: &'static str,
    /// Extra classes for the button element.
    #[prop(optional, into)]
    class: String,
) -> impl IntoView {
    let (copied, set_copied) = signal(false);
    // A second click restarts the "copied" moment instead of being cut
    // short by the first click's reset.
    let reset = super::ResetTimer::new();
    let text = StoredValue::new(text);
    let label = if label.is_empty() {
        "Copy".to_string()
    } else {
        label
    };
    let title = label.clone();
    let on_click = move |ev: leptos::ev::MouseEvent| {
        ev.stop_propagation();
        copy_to_clipboard(&text.get_value());
        set_copied.set(true);
        reset.after(1_500, move || {
            set_copied.try_set(false);
        });
    };
    view! {
        <button
            type="button"
            class=format!(
                "inline-flex size-6 shrink-0 items-center justify-center rounded-seed text-rambutan-500 transition-colors hover:bg-longan-800/60 hover:text-rambutan-100 {class}"
            )
            aria-label=label
            title=title
            on:click=on_click
        >
            {move || {
                if copied.get() {
                    view! { <Icon name="check" size=16 class="text-pandan-400" /> }
                } else {
                    view! { <Icon name=icon size=16 /> }
                }
            }}
        </button>
    }
}
