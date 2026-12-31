//! Reusable compact GPUI controls for the System Settings dialog.
use crate::ui::HoverTipExt;
use crate::{
    dialogs::Field,
    theme::{Theme, mono},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

const SWITCH_SPRING: SpringConfig = SpringConfig::new(620.0, 46.0, 1.0);

pub(crate) fn spring_switch(
    id: impl Into<ElementId>,
    on: bool,
    muted: bool,
    t: Theme,
) -> AnyElement {
    let off_bg = t.border;
    let on_bg = if muted { t.accent_bg } else { t.primary_action };
    let off_knob = t.muted;
    let on_knob = if muted {
        t.accent
    } else {
        t.primary_action_contrast
    };
    div()
        .relative()
        .w(px(crate::design::size::SWITCH_WIDTH))
        .h(px(crate::design::size::SWITCH_HEIGHT))
        .rounded_full()
        .flex_shrink_0()
        .with_spring(
            id,
            SpringAnimation::new(SWITCH_SPRING)
                .to(on)
                .with_epsilon(0.01),
            move |el, phase| {
                let p = phase.interpolate_clamped(0.0_f32, 1.0_f32);
                let x = phase.interpolate_clamped(2.0_f32, 15.0_f32);
                el.bg(crate::theme::blend_rgb(off_bg, on_bg, p)).child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .left(px(x))
                        .size(px(13.))
                        .rounded_full()
                        .bg(crate::theme::blend_rgb(off_knob, on_knob, p)),
                )
            },
        )
        .into_any_element()
}

impl Workbench {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn toggle_setting_row(
        &self,
        id: &'static str,
        title: &'static str,
        tag: Option<&'static str>,
        subtitle: &'static str,
        on: bool,
        muted: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let t = self.theme();
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(format!(
                "{} · {}",
                title,
                if on { "已开启" } else { "已关闭" }
            ))
            .aria_toggled(on.into())
            .cursor_pointer()
            .px(px(10.))
            .py(px(8.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .hover(move |s| s.bg(rgb(t.hover)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(if muted { t.muted } else { t.text_strong }))
                                    .child(title),
                            )
                            .when_some(tag, |row, text| {
                                row.child(
                                    div()
                                        .px(px(5.))
                                        .py(px(0.5))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(rgb(t.warning))
                                        .text_size(px(9.))
                                        .text_color(rgb(t.warning))
                                        .child(text),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .text_color(rgb(t.muted))
                            .child(subtitle),
                    ),
            )
            .child(spring_switch(
                SharedString::from(format!("{id}-sw")),
                on,
                muted,
                t,
            ))
            .on_click(on_click)
            .into_any_element()
    }

    pub(super) fn compact_numeric_input(
        &self,
        index: usize,
        field: &Field,
        active: bool,
        width: f32,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let mut line = self.field_line(field, active);
        line.centered = true;
        if !active {
            line.placeholder = "留空";
        }
        let content = line.render(cx);
        div()
            .id(("settings-num", index))
            .role(Role::TextInput)
            .aria_label(field.label.clone())
            .when(a11y, |d| d.aria_value(field.value().to_owned()))
            .when(active, |d| d.aria_active_descendant())
            .w(px(width))
            .h_full()
            .px(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_text()
            .font_family(mono())
            .font_features(crate::theme::tabular_figures())
            .text_size(px(11.))
            .text_color(rgb(t.text_strong))
            .child(content)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e, _, cx| {
                    if let Some(ed) = v
                        .dialogs
                        .last_mut()
                        .and_then(|d| d.settings_editor.as_mut())
                    {
                        ed.active_field = Some(index);
                        ed.clear_feedback();
                    }
                    v.press_dialog_field(e, cx);
                }),
            )
            .into_any_element()
    }

    pub(super) fn compact_path_input(
        &self,
        index: usize,
        field: &Field,
        active: bool,
        editable: bool,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let content = self.field_line(field, active && editable).render(cx);
        div()
            .id(("settings-path-input", index))
            .role(Role::TextInput)
            .aria_label(field.label.clone())
            .when(a11y, |d| d.aria_value(field.value().to_owned()))
            .when(active && editable, |d| d.aria_active_descendant())
            .hover_tip(field.value().to_owned(), t)
            .flex_1()
            .min_w_0()
            .h(px(crate::design::size::CONTROL_MD))
            .px(px(crate::design::space::MD))
            .rounded(px(crate::design::radius::MD))
            .bg(rgb(t.control_bg()))
            .border_1()
            .border_color(rgb(if active && editable {
                t.focus
            } else {
                t.border
            }))
            .when(active && editable, |d| d.shadow(t.input_focus_shadow()))
            .flex()
            .items_center()
            .font_family(mono())
            .text_size(px(11.))
            .text_color(rgb(if editable { t.text_strong } else { t.muted }))
            .when(editable, |d| {
                d.cursor_text().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, e, _, cx| {
                        if let Some(ed) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.settings_editor.as_mut())
                        {
                            ed.active_field = Some(index);
                            ed.clear_feedback();
                        }
                        v.press_dialog_field(e, cx);
                    }),
                )
            })
            .child(content)
            .into_any_element()
    }
}
