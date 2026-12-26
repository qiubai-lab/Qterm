//! Device-local workspace icon color. The dialog edits a draft in the server
//! manager, so leaving either dialog without applying it never changes a tab.
use super::Dialog;
use crate::{
    design::{radius, size, space},
    servers::manager::ServerManager,
    theme::{SERVER_ICON_PRESETS, Theme},
    ui::{HoverTipExt, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

pub(super) fn parse_color(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

#[derive(Clone, Copy)]
struct Hsv {
    hue: f32,
    saturation: f32,
    value: f32,
}

impl Hsv {
    fn from_rgb(color: u32) -> Self {
        let rgb = rgb(color);
        let max = rgb.r.max(rgb.g).max(rgb.b);
        let min = rgb.r.min(rgb.g).min(rgb.b);
        Self {
            hue: Hsla::from(rgb).h,
            saturation: if max == 0. { 0. } else { 1. - min / max },
            value: max,
        }
    }

    fn rgb(self) -> u32 {
        let pure = hsla(self.hue, 1., 0.5, 1.).to_rgb();
        let channel =
            |c: f32| (255. * self.value * (1. - self.saturation * (1. - c))).round() as u32;
        channel(pure.r) << 16 | channel(pure.g) << 8 | channel(pure.b)
    }
}

#[derive(Clone, Copy)]
enum Track {
    Hue,
    SaturationValue,
}

pub(super) struct ServerColor {
    // Keep unquantized coordinates, including the chosen hue at white or black.
    hsv: Hsv,
    drag: Option<(Track, Bounds<Pixels>)>,
}

impl ServerColor {
    fn coordinates(&self, field: &str) -> Hsv {
        match parse_color(field) {
            Some(rgb) if rgb != self.hsv.rgb() => Hsv::from_rgb(rgb),
            _ => self.hsv,
        }
    }
}

impl Dialog {
    pub(super) fn invalid_server_color(&self) -> bool {
        self.server_color.is_some() && parse_color(self.fields[0].value()).is_none()
    }

    fn set_color(&mut self, hsv: Hsv) {
        let Some(picker) = &mut self.server_color else {
            return;
        };
        picker.hsv = hsv;
        let field = &mut self.fields[0];
        field.take();
        field.insert(&format!("#{:06X}", hsv.rgb()));
        field.anchor = 0;
    }

    pub(super) fn step_preset(&mut self, reverse: bool) {
        let presets = SERVER_ICON_PRESETS;
        let current = parse_color(self.fields[0].value());
        let i = presets.iter().position(|&(_, c)| Some(c) == current);
        let next = match (i, reverse) {
            (Some(i), true) => (i + presets.len() - 1) % presets.len(),
            (Some(i), false) => (i + 1) % presets.len(),
            (None, true) => presets.len() - 1,
            (None, false) => 0,
        };
        self.set_color(Hsv::from_rgb(presets[next].1));
    }

    fn drag_color(&mut self, position: Point<Pixels>, release: bool) -> bool {
        let Some(picker) = &mut self.server_color else {
            return false;
        };
        let Some((track, bounds)) = picker.drag else {
            return false;
        };
        if release {
            picker.drag = None;
        }
        let mut hsv = picker.coordinates(self.fields[0].value());
        let x = ((position.x - bounds.left()) / bounds.size.width).clamp(0., 1.);
        let y = ((position.y - bounds.top()) / bounds.size.height).clamp(0., 1.);
        match track {
            Track::Hue => hsv.hue = y,
            Track::SaturationValue => {
                hsv.saturation = x;
                hsv.value = 1. - y;
            }
        }
        self.set_color(hsv);
        true
    }
}

impl Workbench {
    pub(crate) fn open_server_color_picker(&mut self, cx: &mut Context<Self>) {
        let Some(manager) = self.dialogs.last().and_then(|d| d.server_manager.as_ref()) else {
            return;
        };
        if manager.busy {
            return;
        }
        let color = manager.icon_color.unwrap_or(self.theme().signature);
        let mut dialog = Dialog::new("工作区标签图标颜色")
            .field("自定义颜色（HEX）", format!("#{color:06X}"))
            .footer()
            .action("", "恢复默认", |v, _, _, _| v.apply_server_color(None))
            .action("", "取消", |_, _, _, _| {})
            .primary_action("check", "应用", |v, fields, _, _| {
                v.apply_server_color(parse_color(fields[0].value()));
            });
        dialog.server_color = Some(ServerColor {
            hsv: Hsv::from_rgb(color),
            drag: None,
        });
        dialog.fields[0].anchor = 0;
        self.show(dialog, cx);
    }

    fn apply_server_color(&mut self, color: Option<u32>) {
        if let Some(manager) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.server_manager.as_mut())
        {
            manager.icon_color = color;
            manager.active_field = ServerManager::COLOR_FIELD;
            manager.status = None;
        }
    }

    pub(super) fn server_color_controls(
        &self,
        dialog: &Dialog,
        picker: &ServerColor,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let text = dialog.fields[0].value();
        let color = parse_color(text);
        let hsv = picker.coordinates(text);
        let group_index = dialog.fields.len() + dialog.choices.len();
        let focused = dialog.selected == group_index;
        let mut presets = div()
            .id("server-color-presets")
            .role(Role::RadioGroup)
            .aria_label("预设颜色")
            .flex()
            .flex_shrink_0()
            .justify_between()
            .rounded(px(radius::MD))
            .when(focused, |el| el.shadow(t.input_focus_shadow()));
        for (i, (label, value)) in SERVER_ICON_PRESETS.into_iter().enumerate() {
            let selected = color == Some(value);
            let title = format!("{label} · #{value:06X}");
            presets = presets.child(
                div()
                    .id(("server-color", i))
                    .role(Role::RadioButton)
                    .aria_label(title.clone())
                    .aria_toggled(selected.into())
                    .when(focused && selected, |el| el.aria_active_descendant())
                    .hover_tip(title, t)
                    .cursor_pointer()
                    .size(px(size::CONTROL_MD))
                    .flex_shrink_0()
                    .rounded_full()
                    .border_1()
                    .border_color(if selected {
                        rgb(t.focus).into()
                    } else {
                        transparent_black()
                    })
                    .hover(move |s| s.border_color(rgb(t.text)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(px(size::CONTROL_XS))
                            .rounded_full()
                            .bg(rgb(value))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(selected, |el| {
                                el.child(icon("check", size::ICON_SM, Theme::swatch_mark(value)))
                            }),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(d) = v.dialogs.last_mut() {
                            d.selected = group_index;
                            d.set_color(Hsv::from_rgb(value));
                            v.marked.abandon();
                            cx.notify();
                        }
                    })),
            );
        }

        let gradient = |angle, a, b| {
            linear_gradient(angle, linear_color_stop(a, 0.), linear_color_stop(b, 1.))
        };
        let plane = div()
            .absolute()
            .inset_0()
            .rounded(px(radius::MD))
            .bg(gradient(90., white(), hsla(hsv.hue, 1., 0.5, 1.)))
            .child(div().size_full().rounded(px(radius::MD)).bg(gradient(
                180.,
                transparent_black(),
                black(),
            )));
        let hue = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(radius::SM))
            .children((0..6).map(|i| {
                let stop = |n: usize| hsla(n as f32 / 6., 1., 0.5, 1.);
                div().flex_1().bg(gradient(180., stop(i), stop(i + 1)))
            }));
        let track = |kind, id, label, background: Div, x, y| {
            let bounds = Rc::new(Cell::new(Bounds::default()));
            let measured = bounds.clone();
            let marker = size::ICON_XS;
            div()
                .on_children_prepainted(move |children, _, _| measured.set(children[0]))
                .id(id)
                .role(Role::Slider)
                .aria_label(label)
                .aria_value(format!("#{:06X}", hsv.rgb()))
                .cursor(CursorStyle::Crosshair)
                .relative()
                .h(px(size::COLOR_PLANE_HEIGHT))
                .flex_shrink_0()
                .child(background)
                .child(
                    div()
                        .absolute()
                        .left(relative(x))
                        .top(relative(y))
                        .ml(px(-marker / 2.))
                        .mt(px(-marker / 2.))
                        .size(px(marker))
                        .rounded_full()
                        .border_1()
                        .border_color(black())
                        .child(
                            div()
                                .size_full()
                                .rounded_full()
                                .border_2()
                                .border_color(white()),
                        ),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                        if let Some(d) = v.dialogs.last_mut()
                            && let Some(picker) = &mut d.server_color
                        {
                            picker.drag = Some((kind, bounds.get()));
                            d.selected = 0;
                            d.drag_color(e.position, false);
                            v.marked.abandon();
                            cx.notify();
                        }
                    }),
                )
        };
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(space::MD))
            .child(presets)
            .child(
                div()
                    .flex()
                    .gap(px(space::LG))
                    .child(
                        track(
                            Track::SaturationValue,
                            "server-sv",
                            "饱和度与亮度",
                            plane,
                            hsv.saturation,
                            1. - hsv.value,
                        )
                        .flex_1(),
                    )
                    .child(
                        track(Track::Hue, "server-hue", "色相", hue, 0.5, hsv.hue)
                            .w(px(size::CONTROL_XS)),
                    ),
            )
    }

    pub(super) fn server_color_drag_layer(layer: Div, cx: &Context<Self>) -> Div {
        let release = || {
            cx.listener(|v, e: &MouseUpEvent, _, cx| {
                if v.dialogs
                    .last_mut()
                    .is_some_and(|d| d.drag_color(e.position, true))
                {
                    cx.notify();
                }
            })
        };
        layer
            .on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left)
                    && v.dialogs
                        .last_mut()
                        .is_some_and(|d| d.drag_color(e.position, false))
                {
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, release())
            .on_mouse_up_out(MouseButton::Left, release())
    }
}

#[cfg(test)]
mod tests {
    use super::{Dialog, Hsv, SERVER_ICON_PRESETS, ServerColor, Track, parse_color};
    use gpui::{Bounds, point, px, size};

    #[test]
    fn accepts_six_hex_digits_with_an_optional_hash_only() {
        assert_eq!(parse_color(" #00fFaA "), Some(0x00ffaa));
        assert_eq!(parse_color("000000"), Some(0));
        for invalid in [
            "",
            "fff",
            "#12345678",
            "+00001",
            "##123456",
            "abcdeg",
            "颜色",
        ] {
            assert_eq!(parse_color(invalid), None);
        }
    }

    #[test]
    fn round_trips_presets_and_keeps_hue_when_dragging_through_black() {
        for (_, color) in SERVER_ICON_PRESETS {
            assert_eq!(Hsv::from_rgb(color).rgb(), color);
        }
        let mut d = Dialog::new("color").field("hex", "#FF0000");
        let bounds = Bounds::new(point(px(10.), px(20.)), size(px(60.), px(60.)));
        d.server_color = Some(ServerColor {
            hsv: Hsv::from_rgb(0xff0000),
            drag: Some((Track::SaturationValue, bounds)),
        });
        assert!(d.drag_color(point(px(90.), px(90.)), true));
        assert_eq!(d.fields[0].value(), "#000000");
        assert!(!d.drag_color(point(px(70.), px(20.)), false));
        d.server_color.as_mut().unwrap().drag = Some((Track::Hue, bounds));
        d.drag_color(point(px(70.), px(60.)), true);
        d.server_color.as_mut().unwrap().drag = Some((Track::SaturationValue, bounds));
        d.drag_color(point(px(70.), px(10.)), true);
        assert_eq!(d.fields[0].value(), "#0000FF");
    }
}
