//! Custom date-and-time picker. Same calendar grid as `DatePicker`, with two
//! hour/minute fields below — replaces the browser-native `<input type=
//! "datetime-local">` UI. Value is `YYYY-MM-DDTHH:MM` (the wire format the
//! native input used), so callers don't change how they store datetimes.

use bruhs_models::calendar::picker::parse_iso_datetime;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::date_picker::{today, PickerCalendar};

fn time_part(event: web_sys::Event, max: u32) -> Option<u32> {
    let input = event
        .target()?
        .dyn_into::<web_sys::HtmlInputElement>()
        .ok()?;
    Some(input.value().parse::<u32>().ok()?.min(max))
}

#[component]
pub fn DateTimePicker(
    /// ISO `YYYY-MM-DDTHH:MM` value (may be empty).
    #[prop(optional, into)]
    value: Signal<String>,
    /// Fired with the chosen ISO `YYYY-MM-DDTHH:MM` string.
    #[prop(optional)]
    on_change: Option<Callback<String>>,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional, into)] class: String,
    /// The field's name ("Event start"). The trigger announces it with
    /// the chosen date, as the desktop's picker does; without it the
    /// trigger is named by its date alone.
    #[prop(optional, into)]
    label: Option<String>,
) -> impl IntoView {
    let open = RwSignal::new(false);

    // Initial calendar view + time. View follows the value's date when present,
    // else today. Time defaults to 09:00 when there's no value to parse.
    let parsed = parse_iso_datetime(&value.get_untracked());
    let initial = parsed.map_or_else(today, |(y, m, d, _, _)| (y, m, d));
    let month = RwSignal::new((initial.0, initial.1));
    let (init_h, init_m) = parsed.map_or((9, 0), |(_, _, _, h, mi)| (h, mi));
    let hour = RwSignal::new(init_h);
    let minute = RwSignal::new(init_m);

    // Helper: emit a fresh combined ISO. Uses the value's current date if it
    // parses, else falls back to today.
    let emit_with_time = move |h: u32, mi: u32| {
        let (y, m, d) = parse_iso_datetime(&value.get_untracked())
            .map_or_else(today, |(y, m, d, _, _)| (y, m, d));
        if let Some(cb) = on_change {
            cb.run(format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}"));
        }
    };

    let trigger_label = move || match parse_iso_datetime(&value.get()) {
        Some((y, m, d, h, mi)) => format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}"),
        None => "Select date & time".to_string(),
    };

    let final_class = format!(
        "bruhs-control inline-flex min-h-control items-center gap-2 rounded-grape bg-white/5 px-3 py-1 text-body text-rambutan-100 inset-ring inset-ring-white/10 hover:inset-ring-white/20 focus-visible:outline-2 -outline-offset-1 focus-visible:outline-persimmon-400 cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed {class}"
    );

    let selected =
        Signal::derive(move || parse_iso_datetime(&value.get()).map(|(y, m, d, _, _)| (y, m, d)));
    let on_pick = Callback::new(move |(y, m, d)| {
        let (h, mi) = (hour.get_untracked(), minute.get_untracked());
        if let Some(cb) = on_change {
            cb.run(format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}"));
        }
    });
    let on_hour_input = move |event| {
        if let Some(h) = time_part(event, 23) {
            hour.set(h);
            emit_with_time(h, minute.get_untracked());
        }
    };
    let on_minute_input = move |event| {
        if let Some(mi) = time_part(event, 59) {
            minute.set(mi);
            emit_with_time(hour.get_untracked(), mi);
        }
    };

    let time_field_class =
        "w-14 bg-longan-900 inset-ring inset-ring-longan-700 rounded-seed px-1.5 py-0.5 text-label text-rambutan-200 text-center focus-visible:outline-2 -outline-offset-1 focus-visible:outline-persimmon-400";

    view! {
        <div class="relative inline-block">
            <button
                type="button"
                class=final_class
                aria-label=move || label.clone().map(|label| format!("{label}, {}", trigger_label()))
                disabled=move || disabled.get()
                on:click=move |_| {
                    if !disabled.get_untracked() {
                        open.update(|o| *o = !*o);
                    }
                }
            >
                <crate::ui::Icon name="calendar" size=16 />
                <span>{trigger_label}</span>
            </button>

            <Show when=move || open.get() fallback=|| ()>
                <div class="fixed inset-0 z-40" on:click=move |_| open.set(false)></div>
                <div class="absolute left-0 top-full mt-1 z-50 w-64 rounded-grape bg-longan-900 inset-ring inset-ring-longan-700 p-3 shadow-none">
                    <PickerCalendar month=month selected=selected on_pick=on_pick />

                    // Time row — two number fields below the calendar grid.
                    <div class="mt-3 pt-3 border-t border-longan-800/60 flex items-center justify-center gap-1.5 text-label text-rambutan-400">
                        <span class="uppercase tracking-wide text-label-sm">"Time"</span>
                        <input
                            type="number"
                            min="0"
                            max="23"
                            class=time_field_class
                            prop:value=move || format!("{:02}", hour.get())
                            on:input=on_hour_input
                        />
                        <span>":"</span>
                        <input
                            type="number"
                            min="0"
                            max="59"
                            class=time_field_class
                            prop:value=move || format!("{:02}", minute.get())
                            on:input=on_minute_input
                        />
                    </div>
                </div>
            </Show>
        </div>
    }
}
