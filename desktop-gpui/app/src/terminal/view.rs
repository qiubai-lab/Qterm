use super::{
    GRID_PADDING_Y,
    header::Heading,
    paint::{GridBox, Paint},
};
use crate::{
    design,
    ui::{HoverTipExt, icon, tool, transition},
    workbench::Workbench,
    workspace::{model::Action, stage::Cascade},
};
use gpui::{prelude::*, *};
use qterm_runtime::{Challenge, Phase};
use std::sync::Arc;

impl Workbench {
    pub fn terminal_view(
        &mut self,
        id: &str,
        profile: &Option<String>,
        wave: Option<Cascade>,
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
        let mut directory = None;
        let mut frame = None;
        let mut search = None;
        let mut results = (0, 0);
        let mut phase = Phase::Connecting("正在启动".into());
        if let Some(p) = self.env.panes.get_mut(id) {
            if let Some(session) = p.viewer() {
                let status = session.status();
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
                results = status.search;
                directory = status.cwd;
                phase = status.phase;
            }
            if let Some(error) = &p.error {
                phase = Phase::Failed(error.clone());
            }
            frame = p.frame.clone();
            search = p.search.as_ref().map(|f| f.value().to_owned());
        }
        let heading = Heading::new(
            &self.env,
            id,
            profile,
            active,
            &phase,
            directory.is_some(),
            t,
        );
        let accessible = heading.label.clone();
        let width = heading.width;
        let layout = &heading.layout;
        let radius = if self.owner.is_some() {
            let radius = crate::platform::window::floating_corner_radius(window);
            window.set_client_corner_radii(Corners::all(radius));
            radius
        } else {
            px(design::BLOCK_RADIUS)
        };
        let osc_enabled = self.env.settings.terminal.remote_shell_integration_enabled;
        let notifications_enabled = self.notifications.preferences.enabled;
        let workspace = self.app_settings.workspace;
        let block = id.to_owned();
        let connection = heading
            .connection(t)
            .id(SharedString::from(format!("{id}-target")))
            .role(Role::Button)
            .aria_label("选择终端连接")
            .children(self.guide_anchor("connection", active))
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(t.selection_surface)))
            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                v.change(Action::Focus(block.clone()), cx);
                if v.env.active() == block {
                    v.last_pointer = e.position();
                    v.connections(cx);
                }
            }));
        let metadata = heading
            .metadata()
            .when_some(heading.endpoint(t), |row, endpoint| {
                let Some(pid) = profile.clone() else {
                    return row.child(endpoint);
                };
                let info_block = id.to_owned();
                row.child(
                    endpoint
                        .id(SharedString::from(format!("{id}-endpoint")))
                        .role(Role::Button)
                        .aria_label("查看主机概要")
                        .hover_tip("查看主机概要并复制地址", t)
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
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
            })
            .when_some(heading.protocol(t), |row, tag| {
                row.child(
                    tag.id(SharedString::from(format!("osc-{id}")))
                        .hover_tip_view(move |_, cx| {
                            cx.new(|_| super::protocol::ProtocolTooltip {
                                osc7_enabled: osc_enabled,
                                directory: directory.clone(),
                                notifications_enabled,
                                workspace,
                                theme: t,
                            })
                            .into()
                        })
                        .hover(move |s| {
                            s.bg(rgb(t.selection_surface))
                                .border_color(rgb(t.osc_tag_border(true)))
                                .text_color(rgb(t.osc_tag_text(true)))
                        }),
                )
            })
            .children(heading.history(t));
        let bar = heading
            .bar(t)
            .id(SharedString::from(format!("drag-{id}")))
            .on_mouse_down(MouseButton::Right, {
                let id = id.to_owned();
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    v.change(Action::Focus(id.clone()), cx);
                    if v.env.active() == id {
                        v.last_pointer = e.position;
                        v.context_menu(cx);
                    }
                    cx.stop_propagation();
                })
            })
            .child(connection)
            .child(metadata.when(self.owner.is_some(), |row| row.flex_initial()));
        let header = if self.owner.is_some() {
            // Match GPUI's device-pixel stroke at fractional display scales.
            let border = window.pixel_snap(px(design::TERMINAL_BORDER));
            self.floating_header(bar, window, cx)
                .rounded_t((radius - border).max(px(0.)))
        } else {
            let actions = self.header_actions(id, layout.compact, search.is_some(), cx);
            bar.on_drag(self.drag(id, &heading.label), |item, _, _, cx| {
                cx.new(|_| item.clone())
            })
            .child(actions.children(self.guide_anchor("actions", active)))
        };

        let view = cx.weak_entity();
        let font_size = self.app_settings.appearance.terminal_font_size.pixels();
        let block = id.to_owned();
        let terminal_focus = focused && search.is_none();
        let marked = if terminal_focus {
            self.marked.to_string()
        } else {
            String::new()
        };
        let cursor_visible = !terminal_focus || self.cursor_blink_visible(cx);
        let cursor_position = frame.as_ref().and_then(|f| f.cursor_position);
        let background = frame.as_ref().map_or(t.canvas, |f| f.colors.background);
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
            let generation = self.env.panes.get(id)?.generation()?;
            let block = id.to_owned();
            let workbench = cx.weak_entity();
            Some(crate::ui::ScrollMetrics::Terminal {
                rows: f.size.rows,
                history: f.history,
                offset: f.offset,
                seek: std::rc::Rc::new(move |offset, cx| {
                    let _ = workbench.update(cx, |v, _| {
                        if !v.env.locked
                            && v.dialogs.is_empty()
                            && let Some(pane) = v.env.panes.get_mut(&block)
                            && let Some(session) = pane.viewer()
                            && session.generation == generation
                        {
                            session.edit(qterm_runtime::Edit::ScrollTo(offset));
                            pane.scroll = 0.;
                        }
                    });
                }),
            })
        });
        let measuring = self.smoke && active;
        let interactive =
            self.dialogs.is_empty() && self.popover.is_none() && self.selection.is_none();
        let measure = move |grid: GridBox, cx: &mut App| {
            let _ = view.update(cx, |v, cx| {
                if terminal_focus && let Some(p) = cursor_position {
                    v.caret = Some(grid.cell(p, 1));
                }
                v.measured(&block, grid, cx);
            });
        };
        // During a rise only the viewport moves. Keep the PTY and IME at the
        // final grid bounds while painting the same header, glyphs and cursor
        // as a settled terminal. No snapshot-to-live swap on the last frame.
        let depth = wave.map(Cascade::incoming);
        let (on_grid, on_pane) = if depth.is_some() {
            (None, Some(measure))
        } else {
            (Some(measure), None)
        };
        let grid = canvas(
            move |bounds, window, cx| {
                let grid = GridBox::new(bounds, font_size, cx);
                if let Some(measure) = on_grid {
                    measure(grid, cx);
                }
                let hitbox =
                    interactive.then(|| window.insert_hitbox(bounds, HitboxBehavior::Normal));
                (grid, hitbox)
            },
            move |_, (grid, hitbox), window, cx| {
                if let Some(frame) = frame {
                    let hovered_link = hitbox
                        .map(|h| super::links::hover(grid, &frame, h, window))
                        .unwrap_or_default();
                    Paint {
                        grid,
                        hovered_link,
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
            .py(px(GRID_PADDING_Y))
            .px(px(design::TERMINAL_PADDING))
            .cursor_text()
            .child(grid)
            .when_some(scroll_metrics, |d, metrics| {
                // Keep the thumb clear of the larger bottom-right window arc.
                let inset = (radius - px(design::BLOCK_RADIUS)).max(px(0.));
                d.child(
                    crate::ui::overlay_scrollbar(format!("term-{id}"), metrics, scroll_reveal, t)
                        .bottom(inset),
                )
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
            .rounded(radius)
            .border(px(design::TERMINAL_BORDER))
            .border_color(rgb(if static_ring {
                t.block_border_active
            } else {
                t.block_border
            }))
            .when(static_ring && self.owner.is_none(), |d| {
                d.shadow(t.block_active_shadow())
            })
            .bg(rgb(background))
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.border_color(rgb(t.focus)))
            .on_drop(cx.listener(move |v, paths: &ExternalPaths, _, cx| {
                v.change(Action::Focus(paste_id.clone()), cx);
                if v.env.active() == paste_id {
                    v.paste_paths(Some(paths.paths().to_vec()), cx)
                }
            }))
            .child(header);
        let pane = self.env.panes.get(id);
        if let Some((status, motion)) = pane.and_then(|p| {
            p.paste_motion
                .frame(p.paste_status.clone(), transition::TOAST, reduced)
        }) {
            body = body.child(status.view(id, width, motion, t, cx));
        }
        if let Some(((query, results), motion)) = pane.and_then(|p| {
            p.search_motion.frame(
                search.map(|text| (text, results)),
                transition::PICKER,
                reduced,
            )
        }) {
            let focused = focused && !motion.closing;
            let block = id.to_owned();
            let search_line = if let Some(field) = pane.and_then(|p| p.search.as_ref()) {
                let mut line = self.field_line(field, focused);
                line.placeholder = "查找终端输出";
                let owner = block.clone();
                line.render(cx).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, e, _, cx| {
                        v.change(Action::Focus(owner.clone()), cx);
                        v.press_field(e, Self::search_query, cx);
                        cx.stop_propagation();
                    }),
                )
            } else {
                div().flex_1().min_w_0().truncate().child(query.clone())
            };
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
                        .child(search_line)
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
        let panel = panel.child(body).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |v, _, _, cx| v.change(Action::Focus(block.clone()), cx)),
        );
        let (Some(depth), Some(measure)) = (depth, on_pane) else {
            return panel.into_any_element();
        };
        let horizontal = px(design::TERMINAL_BORDER + design::TERMINAL_PADDING);
        let vertical = px(design::TERMINAL_BORDER + GRID_PADDING_Y);
        div()
            .relative()
            .size_full()
            .child(
                canvas(
                    move |bounds, _, cx| measure(GridBox::new(bounds, font_size, cx), cx),
                    |_, _, _, _| {},
                )
                .absolute()
                .left(horizontal)
                .right(horizontal)
                .top(vertical + px(design::HEADER_HEIGHT))
                .bottom(vertical),
            )
            .child(depth.overlay(panel))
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
                    .and_then(|p| p.viewer())
                    .is_some_and(|s| s.decide(nonce_reject, false))
                {
                    v.message("确认已失效", cx);
                }
            })
            .primary_action("check", "已核对，信任主机", move |v, _, _, cx| {
                if !v
                    .env
                    .panes
                    .get(&block_accept)
                    .and_then(|p| p.viewer())
                    .is_some_and(|s| s.decide(nonce_accept, true))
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
        if self.env.panes.get(id).is_some_and(|p| p.stopping) {
            return motion
                .apply(bar.bottom(px(design::space::MD - motion.offset)))
                .into_any_element();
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
