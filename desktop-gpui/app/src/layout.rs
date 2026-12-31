use crate::{
    design::{Type, Typography, radius, size, space},
    ui::tool,
    workbench::Workbench,
    workspace::{
        model::{self, Action},
        stage::Cascade,
    },
};
use gpui::{prelude::*, *};
use qterm_core::domain::workspace::{LayoutNode as Node, SplitDirection};

pub struct Divider {
    pub id: String,
    pub horizontal: bool,
    pub bounds: Bounds<Pixels>,
}

impl Workbench {
    /// The terminal and its overlays share the same origin inside the native window.
    pub(crate) fn content_bounds(&self, window: &Window) -> Bounds<Pixels> {
        let bounds = Bounds::new(Point::default(), window.viewport_size());
        if self.owner.is_some() {
            bounds.inset(crate::platform::window::floating_inset(window))
        } else {
            bounds
        }
    }

    // Follow a press through redraws, occluding panels and releases outside
    // the original hitbox. Don't forward the gesture to a terminal underneath.
    fn track_pointer(view: &Entity<Self>, window: &mut Window) {
        let moving = view.clone();
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && moving.read(cx).tracking_pointer() {
                moving.update(cx, |v, cx| {
                    if e.pressed_button != Some(MouseButton::Left) {
                        v.cancel_pointer();
                        cx.notify();
                    } else {
                        v.track_press(e.position, false, cx);
                    }
                });
                cx.stop_propagation();
            }
        });
        let release = view.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture
                && e.button == MouseButton::Left
                && release.read(cx).tracking_pointer()
            {
                release.update(cx, |v, cx| v.track_press(e.position, true, cx));
                cx.stop_propagation();
            }
        });
        let exit = view.clone();
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && exit.read(cx).password_reveal.is_some() {
                exit.update(cx, |v, cx| {
                    v.password_reveal = None;
                    cx.notify();
                });
            }
        });
    }

    fn tracking_pointer(&self) -> bool {
        self.tab_ui.pressed() || self.field_drag.is_some() || self.password_reveal.is_some()
    }

    fn track_press(&mut self, position: Point<Pixels>, release: bool, cx: &mut Context<Self>) {
        if let Some(held) = &self.password_reveal {
            if release || !held.reveal_bounds().is_some_and(|b| b.contains(&position)) {
                self.password_reveal = None;
                cx.notify();
            }
        } else if self.tab_ui.pressed() {
            self.track_tab(position, release, cx);
        } else {
            self.extend_field_selection(position.x, release, cx);
        }
    }

    pub(crate) fn overlay_layer(
        id: u64,
        frame: crate::ui::transition::Frame,
        content: impl IntoElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        let layer = div().id(("overlay", id)).absolute().inset_0().occlude();
        if !frame.closing {
            return frame.apply(layer.child(content)).into_any_element();
        }

        // Text controls publish the IME caret during prepaint. Preserve the
        // focused surface's geometry while painting a retired subtree.
        let view = cx.entity();
        let mut surface = div().size_full().child(content).into_any_element();
        let outgoing = canvas(
            move |bounds, window, cx| {
                let caret = view.read(cx).caret;
                surface.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                view.update(cx, |view, _| view.caret = caret);
                surface
            },
            |_, mut surface, window, cx| surface.paint(window, cx),
        )
        .absolute()
        .inset_0();
        frame.apply(layer.child(outgoing)).into_any_element()
    }

    pub fn layout(
        &mut self,
        node: &Node,
        wave: Option<Cascade>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let body = match node {
            Node::Split {
                id,
                direction,
                ratio,
                first,
                second,
            } => {
                let horizontal = *direction == SplitDirection::Horizontal;
                let split = id.clone();
                let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
                let measured = bounds.clone();
                let (leading, trailing) = Cascade::branches(wave);
                let a = self.layout(first, leading, window, cx);
                let b = self.layout(second, trailing, window, cx);
                return div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .flex()
                    .when(!horizontal, |d| d.flex_col())
                    .child(
                        canvas(move |b, _, _| measured.set(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(
                        div()
                            .min_h_0()
                            .min_w_0()
                            .overflow_hidden()
                            .flex_shrink_0()
                            .flex_basis(relative(*ratio as f32))
                            .child(a),
                    )
                    .child({
                        let dragging_this = self.divider.as_ref().is_some_and(|d| d.id == *id);
                        div()
                            .id(SharedString::from(format!("divider-{id}")))
                            .when_some(trailing, |d, wave| d.opacity(wave.incoming().opacity))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(horizontal, |d| d.w(px(5.)).h_full().cursor_col_resize())
                            .when(!horizontal, |d| d.h(px(5.)).w_full().cursor_row_resize())
                            .when(dragging_this, |d| d.bg(rgb(t.accent_bg)))
                            .hover(move |s| s.bg(rgb(t.accent_bg)))
                            .child(
                                div()
                                    .when(horizontal, |d| d.w(px(1.)).h_full())
                                    .when(!horizontal, |d| d.h(px(1.)).w_full())
                                    .bg(rgb(if dragging_this { t.accent } else { t.subtle })),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                                    if e.click_count >= 2 {
                                        v.change(Action::Resize(split.clone(), 0.5), cx)
                                    } else {
                                        v.divider = Some(Divider {
                                            id: split.clone(),
                                            horizontal,
                                            bounds: bounds.get(),
                                        });
                                    }
                                    cx.stop_propagation();
                                }),
                            )
                    })
                    .child(
                        div()
                            .min_h_0()
                            .min_w_0()
                            .overflow_hidden()
                            .flex_1()
                            .child(b),
                    )
                    .into_any_element();
            }
            Node::Terminal {
                block_id,
                profile_id,
                ..
            } => {
                if let Some(handle) = self.env.panes.get(block_id).and_then(|p| p.floating) {
                    return self.floating_placeholder(block_id, profile_id, handle, cx);
                }
                let body = self.terminal_view(block_id, profile_id, wave, window, cx);
                return self.drop_panel(block_id, body, cx);
            }
            Node::Web { block_id, .. } => {
                let id = block_id.clone();
                div()
                    .size_full()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(t.block_border))
                    .bg(rgb(t.surface))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(t.muted))
                    .child("内嵌浏览器已移除")
                    .child(
                        tool(format!("retired-{id}"), "close", "关闭面板", t, false).on_click(
                            cx.listener(move |v, _, _, cx| v.change(Action::Close(id.clone()), cx)),
                        ),
                    )
                    .into_any_element()
            }
            _ => {
                let body = self.auxiliary_panel(node, cx);
                self.drop_panel(model::key(node), body, cx)
            }
        };
        match wave {
            Some(wave) => wave.arrive_tool(body, node, self, t),
            None => body,
        }
    }

    pub fn move_pointer(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if let Some(drag) = &self.divider {
            if event.pressed_button != Some(MouseButton::Left) {
                self.divider = None;
                return;
            }
            let b = drag.bounds;
            let pos = event.position - b.origin;
            let ratio = if drag.horizontal {
                pos.x / b.size.width
            } else {
                pos.y / b.size.height
            };
            if ratio.is_finite() {
                self.change(Action::Resize(drag.id.clone(), f64::from(ratio)), cx);
            }
        } else {
            self.motion(event, cx)
        }
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.finish_close(window, cx);
        // The focused element publishes its measured caret during this frame.
        // Never reuse geometry from a pane or password dialog that lost focus.
        let previous_caret = self.caret.take();
        let previous_scale = self.caret_scale;
        self.caret_scale = window.scale_factor();
        // Keep last_pointer fresh even while an occluded modal dialog is open.
        if self.popover.is_none() && window.is_window_active() {
            let pos = window.mouse_position();
            if pos.x > px(0.) || pos.y > px(0.) {
                self.last_pointer = pos;
            }
        }
        self.release_images(window, cx);
        #[cfg(target_os = "macos")]
        self.display
            .sync_window_appearance(self.app_settings.appearance.theme, cx);
        let t = self.theme();
        self.sync_terminal_palette(t.terminal_palette());
        let content = self.content_bounds(window);
        let inset = content.left();
        // Keep tab order and the stage animation index current even with the drawer shut.
        let sidebar = if self.owner.is_none() {
            self.workspace_sidebar(window.viewport_size(), cx)
        } else {
            None
        };
        let sidebar_inset = self.tab_ui.sidebar_visual_inset();
        let mut root = div()
            .id("workbench")
            .role(Role::Application)
            .aria_label(crate::APP_TITLE)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            // In a floating window the rounded terminal is the only background.
            .when(self.owner.is_none(), |root| root.bg(rgb(t.canvas)))
            .when(inset > px(0.) && !self.env.locked, |root| {
                root.rounded(crate::platform::window::floating_corner_radius(window))
                    .shadow(t.floating_window_shadow())
            })
            .font(crate::theme::ui_font())
            .text_color(rgb(t.text))
            .typo(Type::BODY)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|v, e, w, cx| v.key(e, w, cx)))
            .on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, _, cx| {
                v.last_pointer = e.position;
                v.move_pointer(e, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e: &MouseDownEvent, _, cx| {
                    v.last_pointer = e.position;
                    v.last_input = std::time::Instant::now();
                    v.touch_owner(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, e: &MouseDownEvent, _, _| {
                    v.last_pointer = e.position;
                }),
            )
            .when(self.owner.is_none(), |d| d.child(self.titlebar(window, cx)));
        root = crate::platform::window::bind_menu(root, cx);
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            root = root.on_mouse_up(
                button,
                cx.listener(|v, e, _, cx| {
                    v.divider = None;
                    v.editor_selection = None;
                    v.up(e, cx);
                }),
            );
        }
        if self.owner.is_some() {
            if !self.env.locked {
                let node = model::block(&self.env.doc).clone();
                if let Node::Terminal {
                    block_id,
                    profile_id,
                    ..
                } = node
                {
                    root = root.child(self.terminal_view(&block_id, &profile_id, None, window, cx));
                }
            }
        } else {
            let reduced = cx.reduce_motion();
            let show_lock_card = self.env.locked && self.dialogs.is_empty();
            let lock_frame =
                self.lock_transition
                    .frame(show_lock_card, crate::ui::transition::DIALOG, reduced);
            let backdrop_frame =
                self.lock_backdrop
                    .frame(self.env.locked, crate::ui::transition::SCRIM, reduced);

            let stage_base = if self.env.locked {
                self.focus_ring.cancel();
                self.stage_motion.cancel();
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .bg(rgb(t.canvas))
                    .into_any_element()
            } else {
                let now = std::time::Instant::now();
                crate::workspace::stage::StageMotion::sync_from_workbench(self, reduced, now);
                self.focus_ring.sync(
                    self.env.id,
                    &self.env.doc.active_workspace_id,
                    self.env.active(),
                    reduced
                        || self.divider.is_some()
                        || cx.has_active_drag()
                        || self.stage_motion.is_animating(),
                    now,
                );
                let node = model::current(&self.env.doc).layout.clone();
                let layout = self.layout(&node, self.stage_motion.cascade(), window, cx);
                let layout = self.focus_ring.wrap(layout, self.env.active(), t, cx);
                let layout = self.stage_motion.wrap(layout);
                let left_radius =
                    px((sidebar_inset / size::WORKSPACE_SIDEBAR).clamp(0., 1.) * radius::MD);
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .bg(rgb(t.canvas))
                    .rounded_tl(left_radius)
                    .rounded_bl(left_radius)
                    .rounded_tr(px(radius::MD))
                    .rounded_br(px(radius::MD))
                    .shadow(t.stage_well_shadow())
                    .p(px(size::STAGE_GUTTER))
                    .child(layout)
                    .into_any_element()
            };

            let mut stage = div()
                .relative()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .child(stage_base);

            if !self.env.locked
                && let Some(bf) = backdrop_frame
            {
                let mut bg = rgb(t.canvas);
                bg.a = bf.opacity;
                let moving = bf.moving;
                stage = stage.child(
                    canvas(
                        move |_, window, _| {
                            if moving {
                                window.request_animation_frame();
                            }
                        },
                        move |bounds, (), window, _| {
                            window.paint_quad(fill(bounds, bg));
                        },
                    )
                    .absolute()
                    .inset_0(),
                );
            }

            if let Some(lf) = lock_frame {
                let content = div()
                    .absolute()
                    .size_full()
                    .top(px(lf.offset))
                    .left_0()
                    .child(self.lock_overlay(cx));
                stage = stage.child(Self::overlay_layer(u64::MAX - 1, lf, content, cx));
            }

            root = root.child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .bg(t.sidebar_bg())
                    .pl(px(sidebar_inset))
                    .child(stage)
                    .child(self.rail(window.viewport_size().height.into(), cx))
                    .children(sidebar),
            );
        }
        if !self.env.locked
            && let Some((text, frame)) = self.notice_motion.frame(
                self.notice.clone(),
                crate::ui::transition::TOAST,
                cx.reduce_motion(),
            )
        {
            let seq = self.notice_seq;
            let notice_card =
                div()
                    .id(("notice-bar", seq))
                    .min_h(px(size::NOTICE_HEIGHT))
                    .flex()
                    .items_center()
                    .gap(px(space::LG))
                    .px(px(space::LG))
                    .py(px(space::SM))
                    .bg(t.floating_bg())
                    .border_1()
                    .border_color(t.floating_border())
                    .rounded(px(radius::LG))
                    .shadow(t.tooltip_shadow())
                    .on_hover(cx.listener(|v, hovered: &bool, _, cx| {
                        v.notice_hovered = *hovered;
                        if !*hovered && v.notice.is_some() {
                            v.schedule_notice_dismiss(
                                v.notice_seq,
                                crate::design::motion::NOTICE_HOVER_GRACE_MS,
                                cx,
                            );
                        }
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .typo(Type::BODY)
                            .text_color(rgb(t.text_strong))
                            .child(text.clone()),
                    )
                    .when(
                        self.env.queue.as_ref().is_some_and(|q| q.error.is_some()),
                        |d| {
                            d.child(tool("retry", "save", "重试保存", t, true).on_click(
                                cx.listener(|v, _, _, cx| {
                                    v.save();
                                    v.dismiss_notice(cx);
                                }),
                            ))
                        },
                    )
                    .child(
                        tool("notice-close", "close", "", t, false)
                            .on_click(cx.listener(|v, _, _, cx| v.dismiss_notice(cx))),
                    );
            root = root.child(
                frame.apply(
                    div()
                        .absolute()
                        .bottom(px(space::LG - frame.offset))
                        .left(px(sidebar_inset + space::LG))
                        .right(px(if self.owner.is_some() {
                            space::LG
                        } else {
                            size::RAIL_WIDTH + space::LG
                        }))
                        .child(notice_card),
                ),
            );
        }
        let (below, above) = self.popover_layers(content, cx);
        root = root
            .children(below)
            .children(self.dialog_layers(content.size, window.is_a11y_active(), cx))
            .children(above);
        root = root.child(self.hover_tip.clone());
        if self.owner.is_some()
            && let Decorations::Client { tiling } = window.window_decorations()
            && crate::platform::window::floating_corner_radius(window) > px(0.)
        {
            root = root.children(crate::platform::window::floating_resize_handles(tiling));
        }
        for env in std::iter::once(&mut self.env).chain(&mut self.parked) {
            let visible = model::all(&model::current(&env.doc).layout);
            for (id, t) in &mut env.tools {
                if env.locked || !visible.iter().any(|n| model::key(n) == id) {
                    t.git.pause()
                }
            }
        }
        self.sync_drafts(cx);
        let view = cx.entity();
        let focus = self.focus.clone();
        let refresh_input = self.marked.take_refresh();
        let root = root.child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    Self::track_pointer(&view, window);
                    let caret = view.read(cx).input_caret(None);
                    window.handle_input(&focus, ElementInputHandler::new(bounds, view), cx);
                    if refresh_input
                        || (caret.is_some()
                            && (caret != previous_caret || window.scale_factor() != previous_scale))
                    {
                        window.invalidate_character_coordinates();
                    }
                },
            )
            .absolute()
            .inset_0(),
        );
        if inset > px(0.) {
            div().size_full().p(inset).child(root).into_any_element()
        } else {
            root.into_any_element()
        }
    }
}
