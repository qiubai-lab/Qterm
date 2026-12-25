use super::paint::{GridBox, Paint};
use crate::{
    ui::{icon, tool},
    workbench::Workbench,
    workspace::model::Action,
};
use gpui::{prelude::*, *};
use qterm_core::domain::workspace::SplitDirection;
use qterm_runtime::{Challenge, Phase, Session};
use std::sync::Arc;

impl Workbench {
    pub fn terminal_view(
        &mut self,
        id: &str,
        profile: &Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let active = self.env.active() == id;
        let focused = active && window.is_window_active() && self.dialogs.is_empty();
        let label = self.env.label(profile);
        let accessible = label.clone();
        let mut frame = None;
        let mut search = None;
        let mut results = (0, 0);
        let mut phase = Phase::Connecting("正在启动".into());
        let mut cwd = None;
        if let Some(p) = self.env.panes.get_mut(id) {
            if let Some(session) = &p.session {
                if (p.damaged || p.frame.is_none())
                    && let Some(latest) = {
                        #[cfg(feature = "frame-profile")]
                        let frame =
                            crate::smoke::profile::Stage::Copy.timed(|| session.try_frame());
                        #[cfg(not(feature = "frame-profile"))]
                        let frame = session.try_frame();
                        frame
                    }
                {
                    p.frame = Some(Arc::new(latest));
                    p.damaged = false;
                }
                let status = session.status();
                results = status.search;
                phase = status.phase;
                cwd = status.cwd;
            }
            if let Some(error) = &p.error {
                phase = Phase::Failed(error.clone());
            }
            frame = p.frame.clone();
            search = p.search.clone();
        }
        let width = self
            .env
            .panes
            .get(id)
            .and_then(|p| p.grid)
            .map_or(320., |g| f32::from(g.bounds.size.width));
        let mut actions = div().flex().flex_shrink_0().gap(px(1.));
        for (name, index) in [
            ("search", 0),
            ("splitHorizontal", 1),
            ("splitVertical", 2),
            ("more", 3),
            ("close", 4),
        ] {
            // Compact headers keep the target and the menu. Search and split
            // remain available in the same menu and via their shortcuts.
            if (index == 0 && width < 178.)
                || (matches!(index, 1 | 2) && width < 248.)
                || (index == 4 && width < 118.)
            {
                continue;
            }
            let id = id.to_owned();
            actions = actions.child(
                tool(
                    format!("{id}-{name}"),
                    name,
                    "",
                    t,
                    index == 0 && search.is_some(),
                )
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.change(Action::Focus(id.clone()), cx);
                    match index {
                        0 => view.toggle_search(cx),
                        1 => view.split(SplitDirection::Horizontal, cx),
                        2 => view.split(SplitDirection::Vertical, cx),
                        3 => view.context_menu(cx),
                        _ => view.close_panel(cx),
                    }
                })),
            );
        }
        let block = id.to_owned();
        let header = div()
            .id(SharedString::from(format!("drag-{id}")))
            .on_drag(self.drag(id, &label, false), |item, _, _, cx| {
                cx.new(|_| item.clone())
            })
            .h(px(34.))
            .px_1()
            .bg(rgb(t.surface))
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_1()
            .child(
                tool(
                    format!("{id}-target"),
                    if profile.is_some() {
                        "connect"
                    } else {
                        "terminal"
                    },
                    "",
                    t,
                    active,
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.change(Action::Focus(block.clone()), cx);
                    v.connections(cx)
                })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(px(12.))
                            .max_w(if width >= 325. {
                                relative(0.7)
                            } else {
                                relative(1.)
                            })
                            .flex_shrink_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .text_color(rgb(if active { t.text } else { t.muted }))
                            .child(label),
                    )
                    .when_some(cwd.filter(|_| width >= 325.), |row, cwd| {
                        row.child(
                            div()
                                .min_w_0()
                                .text_size(px(11.))
                                .text_color(rgb(t.dim))
                                .truncate()
                                .child(cwd),
                        )
                    }),
            )
            .child(actions);

        let view = cx.weak_entity();
        let font_size = self.env.settings.appearance.terminal_font_size.pixels();
        let block = id.to_owned();
        let terminal_focus = focused && search.is_none();
        let marked = if terminal_focus {
            self.marked.to_string()
        } else {
            String::new()
        };
        let cursor = frame.as_ref().and_then(|f| f.cursor);
        // Only materialize rendered cells when the platform has an active
        // accessibility client. No scrollback, unfocused panes or dialogs.
        let accessible_value =
            if active && self.dialogs.is_empty() && !self.env.locked && window.is_a11y_active() {
                frame.as_deref().map(accessible_text)
            } else {
                None
            };
        let measuring = self.smoke && active;
        let grid = canvas(
            move |bounds, _, cx| {
                let grid = GridBox::new(bounds, font_size, cx);
                let _ = view.update(cx, |v, cx| {
                    if terminal_focus && let Some((p, _)) = cursor {
                        v.caret = Some(grid.cell(p, 1));
                    }
                    v.measured(&block, grid, cx);
                });
                grid
            },
            move |_, grid, window, cx| {
                if let Some(frame) = frame {
                    Paint {
                        grid,
                        theme: t,
                        frame: &frame,
                        focused,
                        marked: &marked,
                    }
                    .draw(window, cx);
                    if measuring {
                        crate::smoke::metrics::painted(&frame);
                    }
                }
            },
        )
        .size_full();
        let block = id.to_owned();
        let mut body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .py(px(5.))
            .px(px(8.))
            .cursor_text()
            .child(grid)
            .on_scroll(cx.listener(move |v, e, _, cx| v.wheel(&block, e, cx)));
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            let block = id.to_owned();
            body = body.on_mouse_down(
                button,
                cx.listener(move |v, e, w, cx| v.down(&block, e, w, cx)),
            );
        }
        let block = id.to_owned();
        let paste_id = id.to_owned();
        let mut panel = div()
            .id(SharedString::from(format!("terminal-{id}")))
            .role(Role::Terminal)
            .aria_label(accessible)
            .when_some(accessible_value, |d, text| d.aria_value(text))
            .when(focused, |d| d.aria_active_descendant())
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .border_1()
            .border_color(rgb(if active { t.accent } else { t.border }))
            .bg(rgb(t.canvas))
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.border_color(rgb(t.focus)))
            .on_drop(cx.listener(move |v, paths: &ExternalPaths, _, cx| {
                v.change(Action::Focus(paste_id.clone()), cx);
                if v.env.active() == paste_id {
                    v.paste_paths(Some(paths.paths().to_vec()), cx)
                }
            }))
            .child(header);
        if active && let Some(f) = &self.pasting {
            body = body.child(
                tool("paste-progress", "close", f.label(), t, true)
                    .absolute()
                    .bottom_1()
                    .right_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.pasting = None;
                        cx.notify()
                    })),
            );
        }
        if let Some(query) = search {
            let block = id.to_owned();
            let search_view = cx.weak_entity();
            body = body.child(
                div()
                    .absolute()
                    .top(px(3.))
                    .right(px(6.))
                    .w(px(370.))
                    .max_w(relative(0.96))
                    .border_1()
                    .border_color(rgb(t.border))
                    .rounded_md()
                    .shadow_md()
                    .occlude()
                    .cursor_default()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(34.))
                    .flex_shrink_0()
                    .bg(rgb(t.raised))
                    .child(icon("search", 14., t.muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .child(div().min_w_0().truncate().child(if focused {
                                format!("{}{}", query, self.marked.as_str())
                            } else {
                                query
                            }))
                            .when(focused, |row| {
                                row.child(
                                    canvas(
                                        move |bounds, _, cx| {
                                            let _ = search_view
                                                .update(cx, |v, _| v.caret = Some(bounds));
                                        },
                                        move |bounds, _, window, _| {
                                            window.paint_quad(fill(bounds, rgb(t.accent)));
                                        },
                                    )
                                    .w(px(1.))
                                    .h(px(16.))
                                    .flex_shrink_0(),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(format!("{} / {}", results.0, results.1)),
                    )
                    .children(
                        [("back", -1), ("forward", 1), ("close", 0)].map(|(name, d)| {
                            let block = block.clone();
                            tool(format!("search-{block}-{name}"), name, "", t, false).on_click(
                                cx.listener(move |v, _, _, cx| {
                                    v.change(Action::Focus(block.clone()), cx);
                                    if d == 0 {
                                        v.toggle_search(cx)
                                    } else {
                                        v.find(d)
                                    }
                                }),
                            )
                        }),
                    ),
            );
        }
        if phase != Phase::Ready {
            panel = panel.child(self.phase_view(id, phase, cx));
        }
        panel
            .child(body)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, _, cx| v.change(Action::Focus(block.clone()), cx)),
            )
            .into_any_element()
    }

    pub(crate) fn inspect_key(&mut self, id: String, prompt: Challenge, cx: &mut Context<Self>) {
        let mut dialog = crate::dialogs::Dialog::new("首次连接 · 核对主机密钥")
            .wide()
            .description(format!(
                "{}\n{}\n{}\n\n请向管理员核对完整指纹，确认一致后再信任。",
                prompt.host, prompt.algorithm, prompt.fingerprint
            ));
        for (accept, label, icon) in [
            (false, "拒绝并断开", "close"),
            (true, "已核对，信任主机", "check"),
        ] {
            let block = id.clone();
            dialog = dialog.action(icon, label, move |v, _, _, cx| {
                if !v
                    .env
                    .panes
                    .get(&block)
                    .and_then(|p| p.session.as_ref())
                    .is_some_and(|s: &Session| s.decide(prompt.nonce, accept))
                {
                    v.message("确认已失效", cx);
                }
            });
        }
        self.show(dialog, cx);
    }

    pub(crate) fn phase_view(&self, id: &str, phase: Phase, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let error = matches!(phase, Phase::Failed(_));
        let ended = phase.ended();
        let mut bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .bg(rgb(t.raised))
            .text_size(px(12.))
            .text_color(rgb(if error { t.danger } else { t.muted }));
        match phase {
            Phase::Verify(prompt) => {
                let block = id.to_owned();
                bar = bar.child(
                    tool(format!("verify-{id}"), "key", "核对主机密钥", t, true).on_click(
                        cx.listener(move |v, _, _, cx| {
                            v.change(Action::Focus(block.clone()), cx);
                            v.inspect_key(block.clone(), prompt.clone(), cx);
                        }),
                    ),
                );
            }
            Phase::Closed => bar = bar.child("会话已结束"),
            Phase::Failed(message) | Phase::Connecting(message) => bar = bar.child(message),
            Phase::Ready => {}
        }
        let block = id.to_owned();
        bar.child(
            tool(
                format!("{id}-reconnect"),
                if ended { "refresh" } else { "disconnect" },
                if ended { "重连" } else { "取消" },
                t,
                false,
            )
            .on_click(cx.listener(move |v, _, _, cx| {
                v.change(Action::Focus(block.clone()), cx);
                if ended {
                    v.restart(cx)
                } else {
                    v.cancel_connection(cx);
                }
            })),
        )
        .into_any_element()
    }
}

fn accessible_text(frame: &qterm_terminal::Frame) -> String {
    const LIMIT: usize = 64 * 1024;
    let mut result = String::new();
    for row in 0..frame.size.rows {
        let text = frame.text(row);
        let text = text.trim_end();
        if result.len() + text.len() + 1 > LIMIT {
            break;
        }
        if row > 0 && !frame.wrapped[row - 1] {
            result.push('\n');
        }
        result.push_str(text);
    }
    result.truncate(result.trim_end().len());
    result
}
