//! Anchored floating popover menus for target pickers, tab menus, and terminal context menus.
use crate::{
    design::{Type, Typography, motion, radius, size, space},
    theme::mono,
    ui::icon,
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use std::time::Instant;

type Callback = Box<dyn FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>)>;

pub struct PopoverItem {
    pub icon: &'static str,
    pub label: String,
    pub secondary: Option<String>,
    pub shortcut: Option<&'static str>,
    pub danger: bool,
    pub divider_before: bool,
    pub section_before: Option<String>,
    pub run: Callback,
}

pub struct Popover {
    pub picker: Option<crate::picker::ConnectionPicker>,
    pub title: Option<String>,
    pub anchor: Point<Pixels>,
    pub width: f32,
    pub items: Vec<PopoverItem>,
    pub selected: usize,
    scroll: ScrollHandle,
}

impl Popover {
    pub fn new(anchor: Point<Pixels>) -> Self {
        Self {
            picker: None,
            title: None,
            anchor,
            width: 212.,
            items: Vec::new(),
            selected: 0,
            scroll: Default::default(),
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn item(
        mut self,
        icon: &'static str,
        label: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.items.push(PopoverItem {
            icon,
            label: label.into(),
            secondary: None,
            shortcut: None,
            danger: false,
            divider_before: false,
            section_before: None,
            run: Box::new(run),
        });
        self
    }

    pub fn detail_item(
        mut self,
        icon: &'static str,
        label: impl Into<String>,
        secondary: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.items.push(PopoverItem {
            icon,
            label: label.into(),
            secondary: Some(secondary.into()),
            shortcut: None,
            danger: false,
            divider_before: false,
            section_before: None,
            run: Box::new(run),
        });
        self
    }

    pub fn with_shortcut(mut self, shortcut: &'static str) -> Self {
        if let Some(last) = self.items.last_mut() {
            last.shortcut = Some(shortcut);
        }
        self
    }

    pub fn danger(mut self) -> Self {
        if let Some(last) = self.items.last_mut() {
            last.danger = true;
        }
        self
    }

    pub fn divider(mut self) -> Self {
        if let Some(last) = self.items.last_mut() {
            last.divider_before = true;
        }
        self
    }

    pub fn section(mut self, title: impl Into<String>) -> Self {
        if let Some(last) = self.items.last_mut() {
            last.section_before = Some(title.into());
        }
        self
    }

    pub fn estimated_height(&self) -> f32 {
        let header = if self.title.is_some() {
            size::MENU_HEADER
        } else {
            0.
        };
        let rows: f32 = self
            .items
            .iter()
            .map(|item| {
                let h = if item.secondary.is_some() {
                    size::MENU_ROW_DETAIL
                } else {
                    size::MENU_ROW
                };
                let sep = if item.section_before.is_some() {
                    28.
                } else if item.divider_before {
                    size::MENU_DIVIDER
                } else {
                    0.
                };
                h + sep + 1.
            })
            .sum();
        (header + rows + size::MENU_PADDING * 2. + 2.).min(size::MENU_MAX_HEIGHT)
    }
}

pub fn clamp_origin(
    anchor: Point<Pixels>,
    menu_width: f32,
    menu_height: f32,
    viewport: Size<Pixels>,
) -> Point<Pixels> {
    let gutter = 8.;
    let vw = f32::from(viewport.width).max(menu_width + gutter * 2.);
    let vh = f32::from(viewport.height).max(menu_height + gutter * 2.);
    let x = f32::from(anchor.x)
        .min(vw - menu_width - gutter)
        .max(gutter);
    let y = f32::from(anchor.y)
        .min(vh - menu_height - gutter)
        .max(gutter);
    point(px(x), px(y))
}

impl Workbench {
    pub fn open_popover(&mut self, popover: Popover, cx: &mut Context<Self>) {
        if self.env.locked || (popover.items.is_empty() && popover.picker.is_none()) {
            return;
        }
        self.marked.abandon();
        self.cancel_pointer();
        self.tab_ui.cancel_edit();
        self.report_focus(false);
        crate::ui::clear_hover_tip(cx);
        self.closing_popover = None;
        self.popover = Some(popover);
        cx.notify();
    }

    pub fn close_popover(&mut self, cx: &mut Context<Self>) {
        if let Some(pop) = self.popover.take() {
            self.marked.abandon();
            self.report_focus(self.active);
            if !cx.reduce_motion() {
                self.closing_popover_seq = self.closing_popover_seq.wrapping_add(1);
                let seq = self.closing_popover_seq;
                self.closing_popover = Some((seq, pop));
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(
                            crate::design::motion::POPOVER_EXIT,
                        ))
                        .await;
                    let _ = this.update(cx, |v, cx| {
                        if v.closing_popover.as_ref().is_some_and(|(id, _)| *id == seq) {
                            v.closing_popover = None;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            cx.notify();
        }
    }

    fn execute_popover(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut pop) = self.popover.take() else {
            return;
        };
        self.marked.abandon();
        self.report_focus(self.active);
        if index < pop.items.len() {
            let run = pop.items.remove(index).run;
            run(self, window, cx);
        }
        self.last_input = Instant::now();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn popover_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pop) = self.popover.as_mut() else {
            return false;
        };
        if pop.picker.is_some() {
            return self.picker_key(e, cx);
        }
        let count = pop.items.len();
        match e.keystroke.key.as_str() {
            "escape" => self.close_popover(cx),
            "enter" | "return" => {
                let selected = pop.selected;
                self.execute_popover(selected, window, cx);
            }
            "up" | "down" | "tab" if count > 0 => {
                let prev = e.keystroke.key == "up"
                    || (e.keystroke.key == "tab" && e.keystroke.modifiers.shift);
                pop.selected = (pop.selected + if prev { count - 1 } else { 1 }) % count;
                pop.scroll.scroll_to_item(pop.selected);
                cx.notify();
            }
            _ => return false,
        }
        true
    }

    pub fn popover_view(&self, viewport: Size<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let Some(pop) = &self.popover else {
            return div().into_any_element();
        };
        self.render_popover(pop, viewport, cx)
    }

    pub fn closing_popover_view(
        &self,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((seq, pop)) = &self.closing_popover else {
            return div().into_any_element();
        };
        let reduced = cx.reduce_motion();
        let exit_id = SharedString::from(format!("popover-exit-{seq}"));
        let content = self.render_popover(pop, viewport, cx);
        crate::ui::animate_popover_panel(
            div().absolute().inset_0().child(content),
            exit_id,
            true,
            -3.0,
            reduced,
        )
        .into_any_element()
    }

    fn render_popover(
        &self,
        pop: &Popover,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        if let Some(picker) = &pop.picker {
            return self.picker_view(picker, pop.anchor, viewport, cx);
        }
        let height = pop.estimated_height().min(f32::from(viewport.height) - 16.);
        let origin = clamp_origin(pop.anchor, pop.width, height, viewport);

        let mut list = div()
            .id("popover-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&pop.scroll)
            .flex()
            .flex_col()
            .p(px(size::MENU_PADDING))
            .gap(px(1.));

        for (i, item) in pop.items.iter().enumerate() {
            if let Some(section) = &item.section_before {
                list = list.child(
                    div()
                        .h(px(24.))
                        .flex_shrink_0()
                        .mt(px(if i > 0 { 4. } else { 2. }))
                        .px(px(space::MD))
                        .flex()
                        .items_center()
                        .gap(px(space::MD))
                        .child(
                            div()
                                .flex_shrink_0()
                                .typo(Type::MICRO.weight(FontWeight::SEMIBOLD))
                                .font_features(crate::theme::tabular_figures())
                                .text_color(rgb(t.accent))
                                .child(section.clone()),
                        )
                        .child(div().flex_1().h(px(1.)).bg(rgb(t.border))),
                );
            } else if item.divider_before {
                list = list.child(
                    div()
                        .h(px(1.))
                        .flex_shrink_0()
                        .my(px(3.))
                        .mx(px(space::SM))
                        .bg(rgb(t.subtle)),
                );
            }
            let active = pop.selected == i;
            let danger = item.danger;
            let fg = if danger {
                t.danger
            } else if active {
                t.text_strong
            } else {
                t.text
            };
            list = list.child(
                div()
                    .id(("popover-item", i))
                    .role(Role::MenuItem)
                    .aria_label(item.label.clone())
                    .relative()
                    .overflow_hidden()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(7.))
                    .h(px(if item.secondary.is_some() {
                        size::MENU_ROW_DETAIL
                    } else {
                        size::MENU_ROW
                    }))
                    .pl(px(space::MD))
                    .pr(px(7.))
                    .rounded(px(radius::SM))
                    .border_1()
                    .border_color(if active {
                        if danger {
                            rgb(t.danger).into()
                        } else {
                            t.active_row_border().into()
                        }
                    } else {
                        transparent_black()
                    })
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(if danger {
                            rgb(t.danger_bg).into()
                        } else {
                            t.active_row_bg()
                        })
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(5.))
                                .bottom(px(5.))
                                .w(px(2.))
                                .rounded_r(px(2.))
                                .bg(rgb(if danger { t.danger } else { t.selection_marker })),
                        )
                    })
                    .hover(move |s| {
                        if danger {
                            s.bg(rgb(t.danger_bg))
                                .border_color(rgb(t.danger))
                                .text_color(rgb(t.danger))
                        } else if active {
                            s.bg(t.active_row_bg())
                                .border_color(t.active_row_border())
                                .text_color(rgb(t.text_strong))
                        } else {
                            s.bg(t.row_hover_bg())
                                .border_color(t.row_hover_border())
                                .text_color(rgb(t.text_strong))
                        }
                    })
                    .child(icon(
                        item.icon,
                        size::ICON_XS,
                        if danger {
                            t.danger
                        } else if active {
                            t.selection_marker
                        } else {
                            t.icon
                        },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                                    .text_color(rgb(fg))
                                    .truncate()
                                    .child(item.label.clone()),
                            )
                            .when_some(item.secondary.clone(), |col, sec| {
                                col.child(
                                    div()
                                        .typo(Type::CAPTION)
                                        .font_family(mono())
                                        .text_color(rgb(t.dim))
                                        .truncate()
                                        .child(sec),
                                )
                            }),
                    )
                    .when_some(item.shortcut, |row, sc| {
                        row.child(
                            div()
                                .ml(px(space::MD))
                                .typo(Type::MICRO)
                                .font_family(mono())
                                .font_features(crate::theme::tabular_figures())
                                .text_color(rgb(t.dim))
                                .flex_shrink_0()
                                .child(sc),
                        )
                    })
                    .on_click(cx.listener(move |v, _, w, cx| {
                        cx.stop_propagation();
                        v.execute_popover(i, w, cx);
                    })),
            );
        }

        let mut card = div()
            .id("popover-menu")
            .role(Role::Menu)
            .absolute()
            .left(origin.x)
            .top(origin.y)
            .w(px(pop.width))
            .max_h(px(height))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(radius::LG))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.tooltip_shadow())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

        if let Some(title) = &pop.title {
            card = card.child(
                div()
                    .h(px(size::MENU_HEADER))
                    .px(px(space::MD))
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .typo(Type::MICRO)
                    .text_color(rgb(t.dim))
                    .truncate()
                    .child(title.clone()),
            );
        }
        card = card.child(list);

        let reduced = cx.reduce_motion();
        let enter_duration = motion::duration(motion::POPOVER, reduced);
        let top_y = origin.y;
        div()
            .id("popover-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| v.close_popover(cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, _, _, cx| v.close_popover(cx)),
            )
            .child(card.with_animation(
                "menu-in",
                Animation::new(enter_duration).with_easing(motion::ease_out_cubic),
                move |d, p| {
                    let lift = if reduced { 0. } else { -5.0 * (1. - p) };
                    d.top(top_y + px(lift)).opacity(p)
                },
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::clamp_origin;
    use gpui::{point, px, size};

    #[test]
    fn popover_clamps_inside_viewport_with_gutter() {
        let vp = size(px(800.), px(600.));
        let inside = clamp_origin(point(px(120.), px(80.)), 240., 180., vp);
        assert_eq!(inside, point(px(120.), px(80.)));

        let bottom_right = clamp_origin(point(px(760.), px(570.)), 240., 180., vp);
        assert_eq!(bottom_right, point(px(552.), px(412.)));

        let negative = clamp_origin(point(px(-20.), px(-10.)), 240., 180., vp);
        assert_eq!(negative, point(px(8.), px(8.)));
    }
}
