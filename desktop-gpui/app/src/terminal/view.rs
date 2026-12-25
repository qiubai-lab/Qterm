use super::paint::{GridBox, Paint};
use crate::design::{self, Header};
use crate::ui::HoverTipExt;
use crate::{
    theme::mono,
    ui::{icon, tool, transition},
    workbench::Workbench,
    workspace::model::Action,
};
use gpui::{prelude::*, *};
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
        let focused = active
            && window.is_window_active()
            && self.dialogs.is_empty()
            && self.popover.is_none()
            && !self.tab_ui.editing();
        let label = self.env.label(profile);
        let accessible = label.clone();
        let mut frame = None;
        let mut search = None;
        let mut results = (0, 0);
        let mut phase = Phase::Connecting("正在启动".into());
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
            }
            if let Some(error) = &p.error {
                phase = Phase::Failed(error.clone());
            }
            frame = p.frame.clone();
            search = p.search.as_ref().map(|f| (f.value().to_owned(), f.range()));
        }
        let width = self
            .env
            .panes
            .get(id)
            .and_then(|p| p.grid)
            .map_or(320., |g| f32::from(g.bounds.size.width));
        let width = width + 2. * design::TERMINAL_PADDING;
        let layout = Header::new(width);
        let actions = self.header_actions(id, layout.compact, search.is_some(), cx);
        let status_dot = match &phase {
            Phase::Ready => 0x59d8bd,
            Phase::Connecting(_) | Phase::Verify(_) => 0xe7b65e,
            Phase::Failed(_) => t.danger,
            Phase::Closed => t.dim,
        };
        let endpoint_meta = match profile {
            Some(pid) => self
                .env
                .profiles
                .iter()
                .find(|p| p.id().as_str() == pid)
                .map(|p| format!("{}@{}:{}", p.username(), p.host(), p.port()))
                .unwrap_or_else(|| "SSH".to_owned()),
            None if self.env.remote.is_some() => "服务器".to_owned(),
            None => "本机".to_owned(),
        };
        let remote_connected = profile.is_some() && phase == Phase::Ready;
        let directory = self
            .env
            .panes
            .get(id)
            .and_then(|p| p.session.as_ref())
            .and_then(|s| s.status().cwd);
        let osc_enabled = self.env.settings.terminal.remote_shell_integration_enabled;
        let notifications_enabled = self.notifications.preferences.enabled;
        let history_free = self.env.settings.terminal.history_free_bash_enabled;
        let trigger_color = if active { t.selection_marker } else { t.text };
        let endpoint_color = if active && remote_connected {
            t.block_active_endpoint_text
        } else {
            t.dim
        };
        let block = id.to_owned();
        let header = div()
            .id(SharedString::from(format!("drag-{id}")))
            .on_drag(self.drag(id, &label, false), |item, _, _, cx| {
                cx.new(|_| item.clone())
            })
            .h(px(design::HEADER_HEIGHT))
            .pl(px(8.))
            .pr(px(5.))
            .bg(t.block_header_background(active))
            .border_b_1()
            .border_color(rgb(if active {
                t.block_header_active_border
            } else {
                t.subtle
            }))
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(5.))
            .child(
                div()
                    .size(px(6.))
                    .rounded_full()
                    .flex_shrink_0()
                    .bg(rgb(status_dot)),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{id}-target")))
                    .role(Role::Button)
                    .aria_label("选择终端连接")
                    .children(self.guide_anchor("connection", active))
                    .flex()
                    .items_center()
                    .gap(px(design::space::XS))
                    .h(px(design::size::CONTROL_XS + 2.))
                    .px(px(design::space::XS))
                    .rounded(px(design::radius::SM))
                    .cursor_pointer()
                    .min_w_0()
                    .max_w(px(if layout.compact {
                        (width - 90.).clamp(52., 190.)
                    } else {
                        (width - 235.).clamp(53., 190.)
                    }))
                    .overflow_hidden()
                    .hover(move |s| s.bg(rgb(t.selection_surface)))
                    .child(icon(
                        if profile.is_some() {
                            "connect"
                        } else {
                            "terminal"
                        },
                        design::size::ICON_XS,
                        trigger_color,
                    ))
                    .child(
                        div()
                            .text_size(px(design::Type::BODY_SM.size))
                            .line_height(px(design::Type::BODY_SM.line))
                            .min_w_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .text_color(rgb(trigger_color))
                            .child(label),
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
                    .gap(px(design::space::XS))
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .when(width >= 260., |row| {
                        if let Some(pid) = profile.clone() {
                            let info_block = id.to_owned();
                            row.child(
                                div()
                                    .id(SharedString::from(format!("{id}-endpoint")))
                                    .role(Role::Button)
                                    .aria_label("查看主机概要")
                                    .hover_tip("查看主机概要并复制地址", t)
                                    .h(px(20.))
                                    .px(px(5.))
                                    .rounded(px(design::radius::SM))
                                    .border_1()
                                    .border_color(if active && remote_connected {
                                        rgb(t.subtle).into()
                                    } else {
                                        transparent_black()
                                    })
                                    .flex()
                                    .items_center()
                                    .max_w(px(178.))
                                    .min_w_0()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .font_family(mono())
                                            .font_features(crate::theme::tabular_figures())
                                            .text_size(px(design::Type::CAPTION.size))
                                            .line_height(px(design::Type::CAPTION.line))
                                            .text_color(rgb(endpoint_color))
                                            .child(endpoint_meta),
                                    )
                                    .on_click(cx.listener(move |v, e: &ClickEvent, window, cx| {
                                        cx.stop_propagation();
                                        v.open_host_info(
                                            info_block.clone(),
                                            pid.clone(),
                                            e.position(),
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                        } else {
                            row.child(
                                div()
                                    .max_w(px(170.))
                                    .min_w_0()
                                    .truncate()
                                    .font_family(mono())
                                    .font_features(crate::theme::tabular_figures())
                                    .text_size(px(design::Type::CAPTION.size))
                                    .line_height(px(design::Type::CAPTION.line))
                                    .text_color(rgb(endpoint_color))
                                    .child(endpoint_meta),
                            )
                        }
                    })
                    .when(layout.show_protocol && phase == Phase::Ready, |row| {
                        let ready = !osc_enabled || directory.is_some();
                        let tag_border = if ready {
                            t.osc_tag_border(active)
                        } else {
                            t.border
                        };
                        let tag_text = if ready { t.osc_tag_text(active) } else { t.dim };
                        let cwd_for_tip = directory.clone();
                        row.child(
                            div()
                                .flex_shrink_0()
                                .id(SharedString::from(format!("osc-{id}")))
                                .hover_tip_view(move |_, cx| {
                                    cx.new(|_| super::protocol::ProtocolTooltip {
                                        osc7_enabled: osc_enabled,
                                        directory: cwd_for_tip.clone(),
                                        notifications_enabled,
                                        theme: t,
                                    })
                                    .into()
                                })
                                .h(px(14.))
                                .px(px(design::space::XS))
                                .rounded(px(design::radius::XS))
                                .border_1()
                                .border_color(rgb(tag_border))
                                .when(ready && active, |d| d.bg(rgb(t.selection_surface)))
                                .hover(move |s| {
                                    s.bg(rgb(t.selection_surface))
                                        .border_color(rgb(t.osc_tag_border(true)))
                                        .text_color(rgb(t.osc_tag_text(true)))
                                })
                                .flex()
                                .items_center()
                                .font_family(mono())
                                .text_size(px(design::Type::MICRO.size))
                                .line_height(px(design::Type::MICRO.line))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(tag_text))
                                .child("OSC"),
                        )
                    })
                    .when(history_free && width >= 470., |row| {
                        row.child(
                            div()
                                .flex_shrink_0()
                                .h(px(14.))
                                .px(px(design::space::XS))
                                .rounded(px(design::radius::XS))
                                .border_1()
                                .border_color(rgb(t.border))
                                .flex()
                                .items_center()
                                .font_family(mono())
                                .text_size(px(design::Type::MICRO.size))
                                .line_height(px(design::Type::MICRO.line))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(t.warning))
                                .child("NOHIST"),
                        )
                    }),
            )
            .child(actions.children(self.guide_anchor("actions", active)));

        let view = cx.weak_entity();
        let font_size = self.env.settings.appearance.terminal_font_size.pixels();
        let block = id.to_owned();
        let terminal_focus = focused && search.is_none();
        let marked = if terminal_focus {
            self.marked.to_string()
        } else {
            String::new()
        };
        let cursor_visible = !terminal_focus
            || self.smoke
            || cx.reduce_motion()
            || !marked.is_empty()
            || (self.last_input.elapsed().as_millis() / 530).is_multiple_of(2);
        let cursor = frame.as_ref().and_then(|f| f.cursor);
        // Only materialize rendered cells when the platform has an active
        // accessibility client. No scrollback, unfocused panes or dialogs.
        let accessible_value =
            if active && self.dialogs.is_empty() && !self.env.locked && window.is_a11y_active() {
                frame.as_deref().map(accessible_text)
            } else {
                None
            };
        let scroll_metrics = frame.as_ref().and_then(|f| {
            if f.history == 0 {
                return None;
            }
            let rows = f.size.rows as f32;
            let history = f.history as f32;
            Some(crate::ui::ScrollMetrics::Fractional {
                ratio: rows / (history + rows),
                progress: 1.0 - (f.offset as f32 / history),
                active: f.offset > 0,
            })
        });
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
                        cursor_visible,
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
        let scroll_reveal = self
            .env
            .panes
            .get(id)
            .map(|p| p.scroll_reveal)
            .unwrap_or_default();
        let reduced = cx.reduce_motion();
        let block = id.to_owned();
        let mut body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .py(px(5.))
            .px(px(design::TERMINAL_PADDING))
            .cursor_text()
            .child(grid)
            .when_some(scroll_metrics, |d, metrics| {
                d.child(crate::ui::overlay_scrollbar(
                    format!("term-{id}"),
                    metrics,
                    scroll_reveal,
                    t,
                    reduced,
                ))
            })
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
        let static_ring = active && !self.focus_ring.is_animating();
        let panel = div()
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
            .rounded(px(design::BLOCK_RADIUS))
            .border_1()
            .border_color(rgb(if static_ring {
                t.block_border_active
            } else {
                t.block_border
            }))
            .when(static_ring, |d| d.shadow(t.block_active_shadow()))
            .bg(rgb(t.canvas))
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.border_color(rgb(t.focus)))
            .on_drop(cx.listener(move |v, paths: &ExternalPaths, _, cx| {
                v.change(Action::Focus(paste_id.clone()), cx);
                if v.env.active() == paste_id {
                    v.paste_paths(Some(paths.paths().to_vec()), cx)
                }
            }))
            .child(header);
        let pane = self.env.panes.get(id);
        let reduced = cx.reduce_motion();
        let paste = self.pasting.as_ref().filter(|_| active).map(|f| f.label());
        if let Some((label, motion)) =
            pane.and_then(|p| p.paste_motion.frame(paste, transition::BANNER, reduced))
        {
            body = body.child(
                motion.apply(
                    tool("paste-progress", "close", label, t, true)
                        .absolute()
                        .bottom(px(4. - motion.offset))
                        .right_1()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.pasting = None;
                            cx.notify()
                        })),
                ),
            );
        }
        if let Some(((query, range, results), motion)) = pane.and_then(|p| {
            p.search_motion.frame(
                search.map(|(text, range)| (text, range, results)),
                transition::PICKER,
                reduced,
            )
        }) {
            let focused = focused && !motion.closing;
            let block = id.to_owned();
            let search_view = cx.weak_entity();
            let focus_search = block.clone();
            let search_width = design::SEARCH_WIDTH.min((width - 16.).max(0.));
            body = body.child(
                motion.apply(
                    div()
                        .id(SharedString::from(format!("search-box-{id}")))
                        .role(Role::TextInput)
                        .aria_label("搜索终端输出")
                        .aria_value(query.clone())
                        .absolute()
                        .top(px(5. - motion.offset))
                        .left(px((width - search_width) / 2.))
                        .w(px(search_width))
                        .border_1()
                        .border_color(rgb(if focused { t.focus } else { t.border }))
                        .rounded(px(8.))
                        .shadow(t.floating_shadow())
                        .occlude()
                        .cursor_text()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                v.change(Action::Focus(focus_search.clone()), cx);
                                cx.stop_propagation()
                            }),
                        )
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .px_2()
                        .text_size(px(11.))
                        .h(px(design::SEARCH_HEIGHT))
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
                                .child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .flex()
                                        .justify_end()
                                        .child(query[..range.start].to_owned()),
                                )
                                .child(
                                    div()
                                        .when(focused, |d| d.bg(rgb(t.selection)))
                                        .child(query[range.clone()].to_owned()),
                                )
                                .when(focused, |d| {
                                    d.child(
                                        div()
                                            .text_color(rgb(t.accent))
                                            .child(self.marked.to_string()),
                                    )
                                })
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
                                })
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .child(query[range.end..].to_owned()),
                                )
                                .when(
                                    query.is_empty() && (!focused || self.marked.is_empty()),
                                    |d| {
                                        d.child(
                                            div()
                                                .text_color(rgb(t.muted))
                                                .truncate()
                                                .child("查找终端输出"),
                                        )
                                    },
                                ),
                        )
                        .when(layout.show_count, |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(format!("{}/{}", results.0, results.1)),
                            )
                        })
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
                ),
            );
        }
        let status = match pane {
            Some(p) => p.phase_motion.frame(
                (phase != Phase::Ready).then_some(phase),
                transition::BANNER,
                reduced,
            ),
            None => Some((phase, transition::Frame::VISIBLE)),
        };
        if let Some((phase, motion)) = status {
            body = body.child(self.phase_view(id, phase, motion, cx));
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
        let block_reject = id.clone();
        let block_accept = id;
        let nonce_reject = prompt.nonce;
        let nonce_accept = prompt.nonce;
        let dialog = crate::dialogs::Dialog::new("首次连接 · 核对主机密钥")
            .wide()
            .subtitle(prompt.host)
            .description("请通过可信渠道向管理员核对当前节点的主机密钥指纹，确认一致后再信任。")
            .detail_card(format!("{}\n{}", prompt.algorithm, prompt.fingerprint))
            .footer()
            .danger_action("close", "拒绝并断开", move |v, _, _, cx| {
                if !v
                    .env
                    .panes
                    .get(&block_reject)
                    .and_then(|p| p.session.as_ref())
                    .is_some_and(|s: &Session| s.decide(nonce_reject, false))
                {
                    v.message("确认已失效", cx);
                }
            })
            .primary_action("check", "已核对，信任主机", move |v, _, _, cx| {
                if !v
                    .env
                    .panes
                    .get(&block_accept)
                    .and_then(|p| p.session.as_ref())
                    .is_some_and(|s: &Session| s.decide(nonce_accept, true))
                {
                    v.message("确认已失效", cx);
                }
            });
        self.show(dialog, cx);
    }

    pub(crate) fn phase_view(
        &self,
        id: &str,
        phase: Phase,
        motion: transition::Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let ended = phase.ended();
        let (tone, glyph, message, verify_prompt) = match phase {
            Phase::Verify(prompt) => (
                crate::ui::BannerTone::Warning,
                "key",
                "需要核对远端主机密钥指纹".to_owned(),
                Some(prompt),
            ),
            Phase::Closed => (
                crate::ui::BannerTone::Info,
                "terminal",
                "会话已结束".to_owned(),
                None,
            ),
            Phase::Failed(message) => (crate::ui::BannerTone::Danger, "alertCircle", message, None),
            Phase::Connecting(message) => (crate::ui::BannerTone::Info, "refresh", message, None),
            Phase::Ready => (crate::ui::BannerTone::Info, "terminal", String::new(), None),
        };
        let mut bar = crate::ui::block_banner(tone, glyph, message, t);
        if let Some(prompt) = verify_prompt {
            let block = id.to_owned();
            bar = bar.child(
                tool(format!("verify-{id}"), "key", "核对主机密钥", t, true).on_click(cx.listener(
                    move |v, _, _, cx| {
                        v.change(Action::Focus(block.clone()), cx);
                        v.inspect_key(block.clone(), prompt.clone(), cx);
                    },
                )),
            );
        }
        let block = id.to_owned();
        motion
            .apply(
                bar.bottom(px(design::space::MD - motion.offset)).child(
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
                ),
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
