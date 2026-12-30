//! A placeholder never measures a terminal grid or subscribes to its output.
use super::Handle;
use crate::{
    design::{BLOCK_RADIUS, Type, Typography, radius, size, space},
    theme::Theme,
    ui::{self, ButtonTone},
    workbench::Workbench,
    workspace::model::Action,
};
use gpui::{prelude::*, *};

/// A small diagram of the layout leaf and its floating terminal. The two
/// surfaces use the same palette as the real panel, including high contrast.
fn preview(t: Theme) -> Div {
    let back = div()
        .absolute()
        .top_0()
        .left_0()
        .right(px(space::XL))
        .bottom(px(space::LG))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(rgb(t.border))
        .bg(rgb(t.surface))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .h(px(space::XL))
                .px(px(space::MD))
                .gap(px(space::XS))
                .border_b_1()
                .border_color(rgb(t.subtle))
                .children(
                    [t.dim, t.border, t.border]
                        .map(|ink| div().size(px(space::XS)).rounded_full().bg(rgb(ink))),
                ),
        )
        .child(
            div()
                .p(px(space::MD))
                .flex()
                .flex_col()
                .gap(px(space::XS))
                .children([space::XXXL, space::XL].map(|width| {
                    div()
                        .h(px(space::XXS))
                        .w(px(width))
                        .rounded_full()
                        .bg(rgb(t.border))
                })),
        );
    let front = div()
        .absolute()
        .bottom_0()
        .right_0()
        .w(px(size::FLOAT_PREVIEW_WIDTH / 2.))
        .h(px(size::CONTROL_LG))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(t.accent_bg))
        .border_1()
        .border_color(rgb(t.accent))
        .rounded(px(radius::MD))
        .shadow(t.tooltip_shadow())
        .child(ui::icon("terminalPrompt", size::ICON_LG, t.accent));
    div()
        .relative()
        .flex_shrink_0()
        .w(px(size::FLOAT_PREVIEW_WIDTH))
        .h(px(size::FLOAT_PREVIEW_HEIGHT))
        .child(back)
        .child(front)
}

impl Workbench {
    pub(in crate::terminal) fn dock_floating_terminal(&self, cx: &mut Context<Self>) {
        if let Some(handle) = self.env.pane().and_then(|pane| pane.floating) {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    pub(crate) fn floating_placeholder(
        &self,
        id: &str,
        profile: &Option<String>,
        handle: Handle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let active = self.env.active() == id;
        let ring = active && !self.focus_ring.is_animating();
        let record = self.focus_ring.recorder(id);
        let block = id.to_owned();
        let label = self.env.label(profile);
        let glyph = if profile.is_some() {
            "connect"
        } else {
            "terminal"
        };
        let locate_id = SharedString::from(format!("locate-{id}"));
        let dock_id = SharedString::from(format!("dock-{id}"));
        let view = cx.entity();
        let toolbar_id = id.to_owned();
        let restore = cx.listener(move |v, _: &ClickEvent, _, cx| {
            v.change(Action::Focus(block.clone()), cx);
            if v.env.active() == block {
                v.dock_floating_terminal(cx);
            }
        });
        div()
            .id(SharedString::from(format!("floating-{id}")))
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .rounded(px(BLOCK_RADIUS))
            .border_1()
            .border_color(rgb(if ring {
                t.block_border_active
            } else {
                t.block_border
            }))
            .when(ring, |d| d.shadow(t.block_active_shadow()))
            .bg(rgb(t.canvas))
            .child(
                canvas(move |b, _, _| record(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(container_query(move |bounds, _, cx| {
                let wide = bounds.width >= px(size::FLOAT_ACTIONS_WIDTH);
                let stack = bounds.width < px(2. * size::CONTROL_MD + space::MD);
                let actions_height = if stack {
                    2. * size::CONTROL_MD + space::MD
                } else {
                    size::CONTROL_MD
                };
                let header = bounds.height >= px(size::BLOCK_HEADER + actions_height + space::XL);
                let available =
                    f32::from(bounds.height) - if header { size::BLOCK_HEADER } else { 0. };
                let title = bounds.width >= px(size::FLOAT_PREVIEW_WIDTH)
                    && available >= actions_height + Type::TITLE.line + 2. * space::XL;
                let illustration = title
                    && available
                        >= size::FLOAT_PREVIEW_HEIGHT
                            + Type::TITLE.line
                            + actions_height
                            + 4. * space::XL;
                let button = |id: SharedString, icon, label, tone| {
                    if wide {
                        ui::action_button(id, icon, label, tone, t, false)
                    } else {
                        ui::ghost_icon_button(id, icon, label, t)
                    }
                };
                let actions = div()
                    .flex()
                    .when(stack, |d| d.flex_col())
                    .gap(px(space::MD))
                    .child(
                        button(locate_id, "locate", "定位小窗", ButtonTone::Default).on_click(
                            move |_, _, cx| {
                                let _ = handle.update(cx, |_, w, _| w.activate_window());
                            },
                        ),
                    )
                    .child(
                        button(
                            dock_id,
                            "exitPictureInPicture",
                            "还原终端",
                            ButtonTone::Primary,
                        )
                        .on_click(restore),
                    );
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .when(header, |d| {
                        let toolbar = bounds.width
                            >= px(space::LG
                                + size::ICON_SM
                                + 2. * space::SM
                                + 3. * size::CONTROL_SM
                                + size::BLOCK_HEADER_END_PADDING);
                        d.child(
                            div()
                                .h(px(size::BLOCK_HEADER))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .pl(px(space::LG))
                                .pr(px(size::BLOCK_HEADER_END_PADDING))
                                .gap(px(space::SM))
                                .bg(t.block_header_background(active))
                                .rounded_t(px(BLOCK_RADIUS - 1.))
                                .border_b_1()
                                .border_color(rgb(if active {
                                    t.block_header_active_border
                                } else {
                                    t.subtle
                                }))
                                .text_color(rgb(if active { t.selection_marker } else { t.muted }))
                                .child(ui::icon(
                                    glyph,
                                    size::ICON_SM,
                                    if active { t.selection_marker } else { t.icon },
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .typo(Type::LABEL)
                                        .child(label),
                                )
                                .when(toolbar, |bar| {
                                    bar.child(view.update(cx, |v, cx| {
                                        v.header_actions(&toolbar_id, !wide, false, cx)
                                    }))
                                }),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(space::XL))
                            .when(illustration, |d| d.child(preview(t)))
                            .when(title, |d| {
                                d.child(
                                    div()
                                        .typo(Type::TITLE)
                                        .text_color(rgb(t.text_strong))
                                        .child("终端已悬浮"),
                                )
                            })
                            .child(actions),
                    )
            }))
            .into_any_element()
    }
}
