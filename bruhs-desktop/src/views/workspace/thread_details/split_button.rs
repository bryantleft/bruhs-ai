use super::*;
use bruhs_ui::dropdown::{Dropdown, Listbox, ToggleHandler};

impl Workspace {
    pub(super) fn detail_picker_state(
        &self,
        picker: DetailPicker,
        cx: &Context<'_, Self>,
    ) -> (Listbox, ToggleHandler) {
        let open = self.details.picker == Some(picker) && !self.overlay_open();
        let owner = cx.weak_entity();
        let toggle = Rc::new(move |_: &mut Window, cx: &mut App| {
            let _ = owner.update(cx, |this, cx| {
                this.details.toggle_picker(picker, !open);
                cx.notify();
            });
        });
        (
            if open {
                Listbox::Popover
            } else {
                Listbox::Closed
            },
            toggle,
        )
    }
}

pub(super) fn split_button(
    id: &'static str,
    label: String,
    mark: AnyElement,
    picker: Option<Dropdown>,
    cx: &Context<'_, Workspace>,
    run: impl Fn(&mut Workspace, &mut Window, &mut Context<'_, Workspace>) + 'static,
) -> AnyElement {
    let primary = web_button(
        id,
        WebButtonVariant::Ghost,
        WebButtonSize::Small,
        ButtonState::Enabled,
    )
    .debug_selector(move || id.to_owned())
    .aria_label(label.clone())
    .h(px(28.))
    .min_w_0()
    .flex_1()
    .px_2()
    .justify_start()
    .gap_2()
    .text_size(px(12.5))
    .child(mark)
    .child(div().min_w_0().truncate().child(label));
    div()
        .w_full()
        .flex()
        .items_center()
        .rounded(px(6.))
        .bg(theme::longan_800())
        .child(on_press_view(primary, cx, run))
        .when_some(picker, |row, picker| {
            row.child(
                div()
                    .border_l_1()
                    .border_color(theme::ring_floating())
                    .child(picker),
            )
        })
        .into_any_element()
}
