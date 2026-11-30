use std::sync::Arc;

use bruhs_models::{
    agent::AgentProvider,
    logic::{
        context_meter::format_tokens,
        usage_dashboard::{dollars, Metric},
    },
    num::{ToFloatLossy as _, ToIntSaturating as _},
};
use leptos::{html, prelude::*};
use wasm_bindgen::JsCast as _;

use super::Bucket;

#[derive(Clone)]
pub(super) struct Series {
    pub provider: AgentProvider,
    pub points: Vec<(Option<f64>, String)>,
}

pub(super) fn swatch(provider: AgentProvider) -> &'static str {
    match provider {
        AgentProvider::Claude => "bg-lychee-400",
        AgentProvider::Codex => "bg-blueberry-400",
        AgentProvider::Cursor => "bg-rambutan-400",
        AgentProvider::Antigravity => "bg-mangosteen-400",
        AgentProvider::Grok => "bg-pandan-400",
        AgentProvider::OpenCode => "bg-durian-400",
        AgentProvider::Acp => "bg-dragonfruit-400",
    }
}

fn colors(provider: AgentProvider) -> &'static str {
    match provider {
        AgentProvider::Claude => "#f06b65",
        AgentProvider::Codex => "#5b9adf",
        AgentProvider::Cursor => "#c3afa1",
        AgentProvider::Antigravity => "#a87fcc",
        AgentProvider::Grok => "#5ab44a",
        AgentProvider::OpenCode => "#e9aa1e",
        AgentProvider::Acp => "#e864a3",
    }
}

const WIDTH: f64 = 760.;
const HEIGHT: f64 = 180.;

fn x_at(index: usize, count: usize) -> f64 {
    if count < 2 {
        WIDTH / 2.
    } else {
        index.to_f64_lossy() / (count - 1).to_f64_lossy() * WIDTH
    }
}

fn draw(element: &web_sys::HtmlCanvasElement, series: &[Series], max: f64) {
    let Some(ctx) = element
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|context| context.dyn_into::<web_sys::CanvasRenderingContext2d>().ok())
    else {
        return;
    };
    ctx.set_line_width(2.);
    ctx.set_line_join("round");
    ctx.set_line_cap("round");
    ctx.clear_rect(0., 0., WIDTH, HEIGHT);
    let cursor_color = window()
        .get_computed_style(element)
        .ok()
        .flatten()
        .and_then(|style| style.get_property_value("--bruhs-rambutan-400").ok())
        .filter(|value| !value.trim().is_empty())
        .map(|value| format!("rgb({value})"));
    for line in series {
        let color = if line.provider == AgentProvider::Cursor {
            cursor_color
                .as_deref()
                .unwrap_or_else(|| colors(line.provider))
        } else {
            colors(line.provider)
        };
        ctx.set_stroke_style_str(color);
        ctx.set_fill_style_str(color);
        let points: Vec<_> = line
            .points
            .iter()
            .enumerate()
            .map(|(index, (value, _))| {
                value.map(|value| {
                    let x = x_at(index, line.points.len()).clamp(1., WIDTH - 1.);
                    let y = HEIGHT - 2. - (value / max) * (HEIGHT - 4.);
                    (x, y)
                })
            })
            .collect();
        for run in points.split(Option::is_none) {
            let mut points = run.iter().flatten().copied();
            let Some((start_x, start_y)) = points.next() else {
                continue;
            };
            ctx.begin_path();
            ctx.move_to(start_x, start_y);
            let mut previous = (start_x, start_y);
            for (x, y) in points {
                let midpoint = f64::midpoint(previous.0, x);
                ctx.bezier_curve_to(midpoint, previous.1, midpoint, y, x, y);
                previous = (x, y);
            }
            if run.len() == 1 {
                ctx.line_to(start_x + 0.5, start_y);
            }
            ctx.stroke();
            ctx.line_to(previous.0, HEIGHT - 2.);
            ctx.line_to(start_x, HEIGHT - 2.);
            ctx.close_path();
            ctx.set_global_alpha(0.11);
            ctx.fill();
            ctx.set_global_alpha(1.);
        }
    }
}

pub(super) fn trend(
    heading: &'static str,
    buckets: &[Bucket],
    series: Vec<Series>,
    metric: Metric,
) -> impl IntoView {
    let empty = series.is_empty() || buckets.is_empty();
    let max = series
        .iter()
        .flat_map(|series| series.points.iter())
        .filter_map(|(value, _)| *value)
        .filter(|value| value.is_finite())
        .fold(0., f64::max);
    let ceiling = if max > 0. { max } else { 1. };
    let count = buckets.len();
    let day_labels: Vec<String> = buckets.iter().map(|bucket| bucket.label.clone()).collect();
    let ticks: Vec<_> = [0, count.saturating_sub(1) / 2, count.saturating_sub(1)]
        .into_iter()
        .map(|idx| {
            buckets
                .get(idx)
                .map_or_else(String::new, |bucket| bucket.axis.clone())
        })
        .collect();
    let units = |value: f64| {
        if metric == Metric::Cost {
            dollars(value)
        } else {
            format_tokens(value.to_u64_saturating())
        }
    };
    let series = Arc::new(series);
    let canvas = NodeRef::<html::Canvas>::new();
    let draw_series = series.clone();
    canvas.on_load(move |element| draw(&element, &draw_series, ceiling));
    let missing = metric == Metric::Cost
        && series
            .iter()
            .any(|line| line.points.iter().any(|(value, _)| value.is_none()));
    let hover = RwSignal::new(None::<usize>);
    let move_cursor = move |event: web_sys::PointerEvent| {
        let Ok(target) = event
            .current_target()
            .ok_or(())
            .and_then(|el| el.dyn_into::<web_sys::Element>().map_err(|_| ()))
        else {
            return;
        };
        let bounds = target.get_bounding_client_rect();
        if count > 0 && bounds.width() > 0. {
            let x = (f64::from(event.client_x()) - bounds.left()) / bounds.width();
            let index = (x.clamp(0., 1.) * count.saturating_sub(1).to_f64_lossy())
                .round()
                .to_usize_saturating();
            hover.set(Some(index));
        }
    };
    view! {
        <section class="min-w-0" aria-label=heading>
            <h2 class="mb-2 text-label font-semibold text-rambutan-100">{heading}</h2>
            {if empty {
                view! { <p class="py-12 text-center text-label-sm text-rambutan-400">"No activity in this period."</p> }.into_any()
            } else {
                view! {
                    <div class="grid grid-cols-[auto_1fr] gap-x-2">
                        <div aria-hidden="true" class="flex h-[180px] flex-col justify-between pb-1 text-right text-label-sm tabular-nums text-rambutan-400">
                            <span>{units(max)}</span><span>{units(max / 2.)}</span><span>{units(0.)}</span>
                        </div>
                        <div>
                            <div
                                tabindex="0"
                                role="group"
                                aria-label=format!("{heading}. Use the arrow keys to inspect intervals.")
                                class="relative h-[180px] rounded-seed focus-visible:outline-2 focus-visible:outline-blueberry-400"
                                on:pointermove=move_cursor
                                on:pointerleave=move |_| hover.set(None)
                                on:blur=move |_| hover.set(None)
                                on:keydown=move |event| {
                                    let step = match event.key().as_str() {
                                        "ArrowRight" => true, "ArrowLeft" => false, _ => return,
                                    };
                                    event.prevent_default();
                                    let current = hover.get_untracked().unwrap_or(0);
                                    hover.set(Some(if step { (current + 1).min(count - 1) } else { current.saturating_sub(1) }));
                                }
                            >
                                <div aria-hidden="true" class="pointer-events-none absolute inset-0 flex flex-col justify-between">
                                    <span class="border-t border-longan-700"></span>
                                    <span class="border-t border-longan-800"></span>
                                    <span class="border-t border-longan-700"></span>
                                </div>
                                <canvas node_ref=canvas width="760" height="180" class="pointer-events-none relative h-full w-full" aria-hidden="true"></canvas>
                                {move || hover.get().map(|index| {
                                    let ratio = x_at(index, count) / WIDTH;
                                    let label = day_labels[index].clone();
                                    let indicators = series.iter().map(|line| {
                                        let value = line.points[index].1.clone();
                                        view! {
                                            <div class="flex items-center justify-between gap-4">
                                                <span class="flex items-center gap-2"><span class=format!("size-2 rounded-full {}", swatch(line.provider))></span>{line.provider.label()}</span>
                                                <span class="tabular-nums text-rambutan-100">{value}</span>
                                            </div>
                                        }
                                    }).collect_view();
                                    view! {
                                        <div class="pointer-events-none absolute inset-y-0 w-px bg-rambutan-400/60" style:left=format!("{}%", ratio*100.)></div>
                                        <div role="status" class={if ratio > 0.5 {
                                            "pointer-events-none absolute top-2 right-3 z-10 min-w-40 rounded-grape bg-longan-700 p-2.5 text-label-sm text-rambutan-200 inset-ring inset-ring-white/15"
                                        } else {
                                            "pointer-events-none absolute top-2 left-3 z-10 min-w-40 rounded-grape bg-longan-700 p-2.5 text-label-sm text-rambutan-200 inset-ring inset-ring-white/15"
                                        }}>
                                            <div class="mb-1 font-semibold text-rambutan-100">{format!("{label} UTC")}</div>
                                            {indicators}
                                        </div>
                                    }
                                })}
                            </div>
                            <div aria-hidden="true" class="mt-2 flex justify-between text-label-sm text-rambutan-400">
                                {ticks.into_iter().map(|tick| view! { <span>{tick}</span> }).collect_view()}
                            </div>
                        </div>
                    </div>
                    {missing.then(|| view! { <p class="mt-2 text-label-sm text-rambutan-400">"Gaps indicate missing model prices."</p> })}
                }.into_any()
            }}
        </section>
    }
}
