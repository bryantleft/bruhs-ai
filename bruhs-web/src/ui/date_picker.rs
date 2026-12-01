//! Custom calendar date picker — a button that opens a month-grid popover,
//! replacing the browser-native `<input type="date">` UI. Value is an ISO
//! `YYYY-MM-DD` string (same wire format the native input used), so callers
//! don't have to change how they store dates.

use bruhs_models::calendar::picker::{
    month_day_cells, parse_iso_date, step_month, MONTHS, WEEKDAYS,
};
use leptos::prelude::*;

/// Weekday (0=Sun..6=Sat) of the 1st of `month` (1-12) in `year`.
pub(crate) fn first_weekday(year: i32, month: u32) -> u32 {
    let d = js_sys::Date::new_with_year_month_day(
        crate::clock::year_arg(year),
        crate::clock::field(month) - 1,
        1,
    );
    d.get_day()
}

pub(super) fn today() -> (i32, u32, u32) {
    let now = js_sys::Date::new_0();
    (
        crate::clock::field(now.get_full_year()),
        now.get_month() + 1,
        now.get_date(),
    )
}

#[component]
pub(super) fn PickerCalendar(
    month: RwSignal<(i32, u32)>,
    selected: Signal<Option<(i32, u32, u32)>>,
    on_pick: Callback<(i32, u32, u32)>,
) -> impl IntoView {
    let step = move |delta| month.update(|(y, m)| (*y, *m) = step_month(*y, *m, delta));
    let grid = move || {
        let (y, m) = month.get();
        let selected = selected.get();
        month_day_cells(y, m, first_weekday(y, m) as usize)
            .map(|cell| match cell {
                None => view! { <div></div> }.into_any(),
                Some(day) => {
                    let is_selected = selected == Some((y, m, day));
                    let day_class = if is_selected {
                        "size-8 rounded-seed text-label bg-persimmon-500 text-longan-950"
                    } else {
                        "size-8 rounded-seed text-label text-rambutan-200 hover:bg-longan-800 transition-colors"
                    };
                    let pick = move |_| on_pick.run((y, m, day));
                    view! {
                        <button type="button" class=day_class on:click=pick>
                            {day.to_string()}
                        </button>
                    }
                    .into_any()
                }
            })
            .collect_view()
    };

    view! {
        <div class="flex items-center justify-between mb-2">
            <button
                type="button"
                class="size-7 rounded-seed text-rambutan-300 hover:bg-longan-800 transition-colors"
                on:click=move |_| step(-1)
            >
                "‹"
            </button>
            <span class="text-label text-rambutan-100">
                {move || {
                    let (y, m) = month.get();
                    format!("{} {}", MONTHS[(m - 1) as usize], y)
                }}
            </span>
            <button
                type="button"
                class="size-7 rounded-seed text-rambutan-300 hover:bg-longan-800 transition-colors"
                on:click=move |_| step(1)
            >
                "›"
            </button>
        </div>
        <div class="grid grid-cols-7 gap-0.5 mb-1">
            {WEEKDAYS
                .iter()
                .map(|d| {
                    view! {
                        <div class="size-8 grid place-items-center text-label-sm text-rambutan-500">
                            {*d}
                        </div>
                    }
                })
                .collect_view()}
        </div>
        <div class="grid grid-cols-7 gap-0.5 place-items-center">
            {grid}
        </div>
    }
}

#[component]
pub fn DatePicker(
    /// ISO `YYYY-MM-DD` value (may be empty).
    #[prop(optional, into)]
    value: Signal<String>,
    /// Fired with the chosen ISO `YYYY-MM-DD` string.
    #[prop(optional)]
    on_change: Option<Callback<String>>,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    let open = RwSignal::new(false);

    let initial = parse_iso_date(&value.get_untracked()).unwrap_or_else(today);
    let month = RwSignal::new((initial.0, initial.1));
    let selected = Signal::derive(move || parse_iso_date(&value.get()));
    let on_pick = Callback::new(move |(y, m, d)| {
        if let Some(cb) = on_change {
            cb.run(format!("{y:04}-{m:02}-{d:02}"));
        }
        open.set(false);
    });

    let trigger_label = move || {
        let v = value.get();
        if v.is_empty() {
            "Select date".to_string()
        } else {
            v
        }
    };

    let final_class = format!(
        "bruhs-control bruhs-field-trigger inline-flex min-h-control w-full items-center gap-2 rounded-grape bg-white/5 px-2.5 py-[5px] text-body text-rambutan-100 inset-ring inset-ring-white/10 hover:inset-ring-white/20 focus-visible:outline-2 -outline-offset-1 focus-visible:outline-persimmon-400 cursor-pointer {class}"
    );

    view! {
        <div class="relative min-w-0">
            <button
                type="button"
                class=final_class
                on:click=move |_| open.update(|o| *o = !*o)
            >
                <crate::ui::Icon name="calendar" size=16 />
                <span>{trigger_label}</span>
            </button>

            <Show when=move || open.get() fallback=|| ()>
                // Click-catcher backdrop closes the popover on outside click.
                <div
                    class="fixed inset-0 z-40"
                    on:click=move |_| open.set(false)
                ></div>
                <div class="absolute right-0 top-full mt-1 z-50 w-64 rounded-grape bg-longan-900 inset-ring inset-ring-longan-700 p-3 shadow-none">
                    <PickerCalendar month=month selected=selected on_pick=on_pick />
                </div>
            </Show>
        </div>
    }
}
