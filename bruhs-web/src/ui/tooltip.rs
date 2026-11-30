use leptos::prelude::*;

/// A pure-CSS tooltip that reveals `tip` on hover or focus.
///
/// Uses `group` + `group-hover` Tailwind utilities — works without JS positioning.
#[component]
pub fn Tooltip(
    /// Tooltip text to display.
    #[prop(into)]
    tip: String,
    /// ID for a trigger's `aria-describedby`.
    #[prop(optional)]
    id: Option<&'static str>,
    /// Align below the nearest positioned container and fit within its width.
    #[prop(optional)]
    below_container: bool,
    #[prop(optional, into)] class: String,
    children: Children,
) -> impl IntoView {
    let (wrapper_position, bubble_position) = if below_container {
        ("", "left-0 top-full mt-1.5 max-w-[min(20rem,100%)]")
    } else {
        (
            "relative",
            "left-1/2 -translate-x-1/2 bottom-full mb-1.5 max-w-[min(20rem,calc(100vw-1rem))]",
        )
    };

    let wrapper_class = format!("{wrapper_position} inline-flex group {class}");
    let bubble_class = format!(
        "pointer-events-none absolute {bubble_position} z-50 w-max whitespace-normal break-words rounded-grape bg-longan-700 inset-ring inset-ring-white/15 px-2 py-1 text-label-sm text-rambutan-100 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 transition-opacity"
    );

    view! {
        <span class=wrapper_class>
            {children()}
            <span id=id class=bubble_class role="tooltip">
                {tip}
            </span>
        </span>
    }
}
