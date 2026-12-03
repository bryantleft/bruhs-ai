//! Spotlight the uses of a selected color family.
use super::*;
use crate::views::theme_regions;
use gpui::{Bounds, Pixels};

#[derive(Default)]
pub(super) struct Inspector {
    pub(super) selected: Option<&'static str>,
    count: usize,
}

fn family(role: &str) -> Option<&'static color_families::Family> {
    GROUPS
        .iter()
        .flat_map(|(_, group)| group.iter())
        .find(|f| f.roles.split_whitespace().any(|r| r == role))
}
fn label(role: &'static str, advanced: bool) -> &'static str {
    if !advanced && role == "accent" {
        "Accent"
    } else {
        family(role).map_or(role, |f| f.label)
    }
}

impl Workspace {
    fn inspected_draft(&mut self) -> Option<&mut Draft> {
        let Some(Overlay::ThemeEditor(e)) = &mut self.overlay else {
            return None;
        };
        e.draft.as_mut()
    }
    pub(in crate::views::workspace) fn inspection_frame(
        &self,
        begin: bool,
        cx: &App,
    ) -> Option<AnyElement> {
        let Some(Overlay::ThemeEditor(ThemeEditor { draft: Some(d), .. })) = &self.overlay else {
            return None;
        };
        Some(theme_regions::boundary(d.panel.read(cx).capture.clone(), begin).into_any_element())
    }
    pub(super) fn select_theme_usage(
        &mut self,
        role: &'static str,
        toggle: bool,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(d) = self.inspected_draft() else {
            return;
        };
        d.panel.update(cx, |p, cx| {
            let selected = if toggle && p.inspector.selected == Some(role) {
                None
            } else {
                Some(role)
            };
            if selected == p.inspector.selected {
                return;
            }
            p.inspector = Inspector {
                selected,
                ..Default::default()
            };
            cx.notify()
        });
    }
}
pub(super) fn status(panel: &panel::Panel, advanced: bool) -> String {
    let inspector = &panel.inspector;
    if let Some(role) = inspector.selected {
        format!(
            "{} ({} {})",
            label(role, advanced),
            inspector.count,
            if inspector.count == 1 { "use" } else { "uses" }
        )
    } else {
        String::new()
    }
}

fn spotlight(viewport: Bounds<Pixels>, boxes: &[Bounds<Pixels>], w: &mut Window) {
    if boxes.is_empty() {
        return;
    }
    let mut shade = vec![viewport];
    for &hole in boxes {
        shade = shade
            .into_iter()
            .flat_map(|r| theme_regions::outside(r, hole))
            .collect();
    }
    for r in shade {
        w.paint_quad(gpui::fill(r, gpui::black().opacity(0.48)));
    }
    for &r in boxes {
        w.paint_quad(gpui::outline(r, theme::persimmon_400(), BorderStyle::Solid));
    }
}

pub(super) fn layer(d: &Draft, cx: &Context<'_, Workspace>) -> Option<AnyElement> {
    let p = d.panel.read(cx);
    let inspector = &p.inspector;
    let role = inspector.selected?;
    let capture = p.capture.clone();
    let mut roles = Vec::new();
    if d.advanced {
        if let Some(f) = family(role) {
            roles.extend(f.roles.split_ascii_whitespace());
        }
    } else {
        roles.push(role);
        if let Some(colors) = d.file.colors_for(d.mode) {
            if let Some(value) = colors.get(role) {
                roles.extend(
                    colors
                        .iter()
                        .filter(|(k, v)| k.as_str() != role && v.eq_ignore_ascii_case(value))
                        .map(|(k, _)| k.as_str()),
                );
            }
        }
    }
    let roles = roles.into_iter().map(str::to_owned).collect::<Vec<_>>();
    let state = d.panel.clone();
    let drawing = canvas(
        move |_, _, cx| {
            let roles = roles.iter().map(String::as_str).collect::<Vec<_>>();
            let (count, matched) = capture.borrow().matches(&roles);
            if state.read(cx).inspector.count != count {
                state.update(cx, |p, cx| {
                    p.inspector.count = count;
                    cx.notify()
                });
            }
            matched
        },
        move |viewport, boxes, w, _| spotlight(viewport, &boxes, w),
    )
    .absolute()
    .inset_0();
    Some(drawing.into_any_element())
}
