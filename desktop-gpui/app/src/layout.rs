use crate::{
    ui::{icon, tool},
    workbench::Workbench,
    workspace::model::{self, Action},
};
use gpui::{prelude::*, *};
use qterm_core::domain::workspace::{LayoutNode as Node, SplitDirection};

pub struct Divider {
    pub id: String,
    pub horizontal: bool,
    pub bounds: Bounds<Pixels>,
}
impl Workbench {
    pub fn layout(
        &mut self,
        node: &Node,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        match node {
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
                let a = self.layout(first, window, cx);
                let b = self.layout(second, window, cx);
                div()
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
                    .child(
                        div()
                            .id(SharedString::from(format!("divider-{id}")))
                            .flex_shrink_0()
                            .when(horizontal, |d| d.w(px(4.)).h_full().cursor_col_resize())
                            .when(!horizontal, |d| d.h(px(4.)).w_full().cursor_row_resize())
                            .hover(move |s| s.bg(rgb(t.accent)))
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
                            ),
                    )
                    .child(
                        div()
                            .min_h_0()
                            .min_w_0()
                            .overflow_hidden()
                            .flex_1()
                            .child(b),
                    )
                    .into_any_element()
            }
            Node::Terminal {
                block_id,
                profile_id,
                ..
            } => {
                let body = self.terminal_view(block_id, profile_id, window, cx);
                self.drop_panel(block_id, body, cx)
            }
            Node::Web { block_id, .. } => {
                let id = block_id.clone();
                div()
                    .size_full()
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

    fn titlebar(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let mut row = div()
            .flex()
            .items_center()
            .h(px(40.))
            .flex_shrink_0()
            .bg(rgb(t.chrome))
            .px_2()
            .gap_1()
            .when(cfg!(target_os = "macos"), |d| d.pl(px(82.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .text_color(rgb(t.accent))
                    .font_weight(FontWeight::BOLD)
                    .child(icon("terminal", 19., t.accent))
                    .child("Qterm"),
            );
        let origin = self.env.remote.is_some() || !self.parked.is_empty();
        let tabs = &self.env.doc.workspaces;
        let active = tabs
            .iter()
            .position(|w| w.id == self.env.doc.active_workspace_id)
            .unwrap_or(0);
        let strip = crate::workspace::tabs::Strip::new(width, origin, tabs.len(), active);
        if origin {
            row = row.child(
                tool(
                    "environments",
                    "server",
                    if strip.compact_origin {
                        String::new()
                    } else {
                        self.env.title()
                    },
                    t,
                    self.env.remote.is_some(),
                )
                .aria_label(format!("服务环境 · {}", self.env.title()))
                .max_w(px(210.))
                .overflow_hidden()
                .on_click(cx.listener(|v, _, _, cx| v.servers(cx))),
            );
        }
        for w in &tabs[strip.visible.clone()] {
            let current = self.env.doc.active_workspace_id == w.id;
            let unread = model::all(&w.layout)
                .iter()
                .any(|n| self.env.panes.get(model::key(n)).is_some_and(|p| p.unread));
            let id = w.id.clone();
            let menu = id.clone();
            let drop_tab = id.clone();
            let name = if self.env.locked {
                "已锁定".to_owned()
            } else {
                w.name.clone()
            };
            row =
                row.child(
                    div()
                        .id(SharedString::from(format!("tab-{id}")))
                        .role(Role::Tab)
                        .aria_label(name.clone())
                        .aria_selected(current)
                        .when(!self.env.locked, |d| {
                            d.on_drag(self.drag(&id, &name, true), |item, _, _, cx| {
                                cx.new(|_| item.clone())
                            })
                            .drag_over::<crate::workspace::drag::Item>(move |s, _, _, _| {
                                s.bg(rgb(t.accent_bg))
                            })
                            .on_drop(cx.listener(
                                move |v, item: &crate::workspace::drag::Item, _, cx| {
                                    v.drop_tab(item, &drop_tab, cx)
                                },
                            ))
                        })
                        .flex()
                        .items_center()
                        .gap_2()
                        .justify_between()
                        .min_w_0()
                        .w(px(strip.tab_width))
                        .h(px(32.))
                        .px_3()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(rgb(if current { t.raised } else { t.chrome }))
                        .text_color(rgb(if current { t.text } else { t.muted }))
                        .hover(move |s| s.bg(rgb(t.hover)))
                        .child(div().size(px(6.)).rounded_full().flex_shrink_0().bg(rgb(
                            if unread {
                                t.danger
                            } else if current {
                                t.accent
                            } else {
                                t.dim
                            },
                        )))
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .when(current, |d| d.child(icon("chevronDown", 12., t.muted)))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if v.env.locked {
                                return;
                            }
                            if current {
                                v.tab_menu(id.clone(), cx)
                            } else {
                                v.change(Action::Switch(id.clone()), cx)
                            }
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |v, _, _, cx| {
                                if !v.env.locked {
                                    v.tab_menu(menu.clone(), cx)
                                }
                            }),
                        ),
                );
        }
        if !self.env.locked && strip.visible.len() < tabs.len() {
            row = row.child(
                tool("all-tabs", "more", "", t, false)
                    .aria_label("切换工作区")
                    .on_click(cx.listener(|v, _, _, cx| v.workspace_picker(cx))),
            );
        }
        if !self.env.locked && self.env.doc.workspaces.len() < 10 {
            row = row.child(
                tool("add-tab", "plus", "", t, false)
                    .on_click(cx.listener(|v, _, _, cx| v.change(Action::Add, cx))),
            );
        }
        row = row.child(div().flex_1().h_full().on_mouse_down(
            MouseButton::Left,
            |e, window, _| {
                if e.click_count >= 2 {
                    window.zoom_window()
                } else {
                    window.start_window_move()
                }
            },
        ));
        if cfg!(windows) {
            row = row
                .child(
                    tool("win-min", "windowMinimize", "", t, false)
                        .on_click(|_, w, _| w.minimize_window()),
                )
                .child(
                    tool("win-max", "windowMaximize", "", t, false)
                        .on_click(|_, w, _| w.zoom_window()),
                )
                .child(
                    tool("win-close", "close", "", t, false).on_click(cx.listener(
                        |v, _, w, cx| {
                            if v.request_close(w, cx) {
                                w.remove_window()
                            }
                        },
                    )),
                );
        }
        row.into_any_element()
    }

    fn rail(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let mut rail = div()
            .flex()
            .flex_col()
            .items_center()
            .flex_shrink_0()
            .w(px(54.))
            .gap(px(3.))
            .py_1()
            .bg(rgb(t.chrome));
        for (name, label) in [
            ("connect", "连接"),
            ("files", "文件"),
            ("git", "Git"),
            ("network", "网络"),
            ("server", "服务"),
            ("key", "凭证"),
            ("lock", "锁定"),
            ("settings", "设置"),
        ] {
            if name == "lock" {
                rail = rail.child(div().flex_1());
            }
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("rail-{name}")))
                    .role(Role::Button)
                    .aria_label(label)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .items_center()
                    .justify_center()
                    .w(px(46.))
                    .h(px(((height - 80.) / 8.).clamp(39., 49.)))
                    .rounded_md()
                    .cursor_pointer()
                    .text_size(px(11.))
                    .text_color(rgb(t.muted))
                    .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.accent)))
                    .child(icon(name, 18., t.muted))
                    .child(label)
                    .on_click(cx.listener(move |v, _, _, cx| match name {
                        "connect" => v.connections(cx),
                        "settings" => v.settings(cx),
                        "lock" => v.lock(cx),
                        "key" => v.credentials(cx),
                        _ => v.open_tool(name, cx),
                    })),
            );
        }
        rail.into_any_element()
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
        self.release_images(window, cx);
        let t = self.theme();
        let mut root = div()
            .id("workbench")
            .role(Role::Application)
            .aria_label("Qterm GPUI")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(rgb(t.canvas))
            .text_color(rgb(t.text))
            .text_size(px(13.))
            .line_height(px(19.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|v, e, w, cx| v.key(e, w, cx)))
            .on_mouse_move(cx.listener(|v, e, _, cx| v.move_pointer(e, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, _| v.last_input = std::time::Instant::now()),
            )
            .child(self.titlebar(window.viewport_size().width.into(), cx));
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
        if self.env.locked {
            root = root.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(icon("lock", 30., t.accent))
                    .child(self.server_status())
                    .child(
                        tool(
                            "unlock",
                            "unlock",
                            if self
                                .env
                                .remote
                                .as_ref()
                                .is_none_or(|r| r.access == qterm_client::Access::Locked)
                            {
                                "解锁"
                            } else {
                                "重新连接"
                            },
                            t,
                            true,
                        )
                        .on_click(cx.listener(|v, _, _, cx| v.unlock(cx))),
                    ),
            );
        } else {
            let node = model::current(&self.env.doc).layout.clone();
            let layout = self.layout(&node, window, cx);
            root = root.child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(div().flex_1().min_w_0().p(px(4.)).child(layout))
                    .child(self.rail(window.viewport_size().height.into(), cx)),
            );
        }
        if self.dialogs.is_empty()
            && !self.env.locked
            && let Some(text) = &self.notice
        {
            root = root.child(
                div()
                    .absolute()
                    .bottom_3()
                    .left_3()
                    .right(px(70.))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .bg(rgb(t.raised))
                    .border_1()
                    .border_color(rgb(t.border))
                    .rounded_md()
                    .shadow_md()
                    .child(div().flex_1().text_color(rgb(t.text)).child(text.clone()))
                    .when(
                        self.env.queue.as_ref().is_some_and(|q| q.error.is_some()),
                        |d| {
                            d.child(tool("retry", "save", "重试保存", t, true).on_click(
                                cx.listener(|v, _, _, cx| {
                                    v.save();
                                    v.notice = None;
                                    cx.notify();
                                }),
                            ))
                        },
                    )
                    .child(
                        tool("notice-close", "close", "", t, false).on_click(cx.listener(
                            |v, _, _, cx| {
                                v.notice = None;
                                cx.notify();
                            },
                        )),
                    ),
            );
        }
        if !self.dialogs.is_empty() {
            root = root.child(self.dialog_view(window.is_a11y_active(), cx));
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
        root.child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    let caret = view.read(cx).caret;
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
        )
    }
}
