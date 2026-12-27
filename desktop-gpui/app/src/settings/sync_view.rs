//! Compact bidirectional sync entry and shared shell for the per-operation wizard.
mod preview;
use super::sync::{Step, Wizard};
use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    dialogs::Dialog,
    theme::Theme,
    ui::{
        ButtonTone, HoverTipExt, action_button, dialog_shell, feedback_slot, ghost_icon_button,
        icon, list_row, primary_progress, tool,
    },
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_core::domain::configuration_sync::{Action, Direction, History, Kind};

const SYNC_WIDTH: f32 = 532.;
const SYNC_HEIGHT: f32 = 324.;
const FORM_ROW: f32 = size::ROW_DETAIL + space::MD;

fn timestamp(record: &History) -> String {
    chrono::DateTime::from_timestamp(record.time as i64, 0)
        .map(|t| t.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_default()
}

fn symbol(glyph: &'static str, t: Theme) -> Div {
    div()
        .size(px(size::CONTROL_MD))
        .flex_shrink_0()
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(t.group_heading_border()))
        .bg(rgb(t.accent_bg))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph, size::ICON_MD, t.accent))
}

fn sync_check(on: bool, t: Theme) -> Div {
    div()
        .size(px(size::ICON_SM))
        .flex_shrink_0()
        .rounded(px(radius::XS))
        .border_1()
        .border_color(rgb(if on { t.accent } else { t.border }))
        .bg(rgb(if on { t.accent } else { t.control_bg() }))
        .flex()
        .items_center()
        .justify_center()
        .when(on, |b| {
            b.child(icon("check", size::ICON_XS, t.accent_contrast))
        })
}

fn stepper(step: Step, t: Theme) -> Div {
    let active = match step {
        Step::Types => 0,
        Step::Verify => 1,
        Step::Preview => 2,
        Step::Done | Step::History => 3,
    };
    let mut line = div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(px(space::SM));
    for (index, label) in ["选择内容", "身份验证", "确认同步"].into_iter().enumerate() {
        let current = index == active;
        let complete = index < active;
        let fg = if current { t.accent } else { t.muted };
        let circle = div()
            .size(px(size::CONTROL_XS))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(rgb(if current {
                t.accent
            } else if complete {
                t.group_heading_border()
            } else {
                t.border
            }))
            .bg(rgb(if current {
                t.accent
            } else if complete {
                t.accent_bg
            } else {
                t.surface
            }))
            .text_color(rgb(if current { t.accent_contrast } else { t.muted }))
            .typo(Type::LABEL)
            .when(complete, |c| {
                c.child(icon("check", size::ICON_XS, t.accent))
            })
            .when(!complete, |c| c.child((index + 1).to_string()));
        line = line
            .when(index > 0, |l| {
                l.child(div().w(px(space::LG)).h(px(1.)).bg(rgb(if index <= active {
                    t.group_heading_border()
                } else {
                    t.border
                })))
            })
            .child(circle)
            .child(div().typo(Type::LABEL).text_color(rgb(fg)).child(label));
    }
    line
}

fn route(w: &Wizard, t: Theme) -> Div {
    let upload = w.direction == Direction::Upload;
    let endpoint = |local: bool| {
        let target = local != upload;
        let color = if target { t.accent } else { t.text };
        let label = if local {
            "本机".to_owned()
        } else {
            w.origin.clone()
        };
        div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(space::SM))
            .typo(Type::BODY_SM)
            .text_color(rgb(color))
            .when(local, |d| d.flex_shrink_0())
            .child(icon(
                if local { "computer" } else { "server" },
                size::ICON_SM,
                color,
            ))
            .child(
                div()
                    .id(if local { "sync-machine" } else { "sync-server" })
                    .truncate()
                    .when(!local && label.chars().count() > 40, |d| {
                        d.hover_tip(label.clone(), t)
                    })
                    .child(label),
            )
    };
    div()
        .h(px(size::CONTROL_LG))
        .flex_shrink_0()
        .px(px(space::XL))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(space::LG))
        .bg(rgb(t.surface))
        .border_b_1()
        .border_color(rgb(t.subtle))
        .child(endpoint(upload))
        .child(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .child(div().w(px(space::XXL)).h(px(1.)).bg(rgb(t.accent)))
                .child(
                    div()
                        .ml(px(-space::MD))
                        .child(icon("forward", size::ICON_XS, t.accent)),
                ),
        )
        .child(endpoint(!upload))
}

impl Workbench {
    pub(super) fn sync_card(
        &self,
        ed: &super::editor::SettingsEditor,
        compact: bool,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let hint = match &self.env.remote {
            _ if ed.local => Some("连接服务端后可同步配置"),
            Some(s) if !self.env.locked && s.client.access() == qterm_client::Access::Ready => {
                (!s.client.sync_available()).then_some("请使用 HTTPS 或回环地址")
            }
            _ => Some("请先连接并解锁工作区"),
        };
        let enabled = hint.is_none();
        let status = hint.map(str::to_owned).unwrap_or_else(|| {
            ed.sync_history
                .first()
                .map(|h| format!("上次同步  {}", timestamp(h)))
                .unwrap_or_else(|| "增量同步连接、凭证和网络规则".into())
        });
        let card = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(if narrow { space::XS } else { space::MD }))
            .h(px(if compact {
                size::ROW_DETAIL
            } else {
                size::DIALOG_FOOTER + space::XXS
            }))
            .px(px(if narrow { space::MD } else { space::LG }))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(rgb(t.subtle))
            .bg(rgb(t.surface))
            .when(!narrow, |d| d.child(symbol("sync", t)))
            .child(
                div()
                    .id("sync-last")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .typo(Type::BODY_STRONG)
                            .text_color(rgb(t.text_strong))
                            .truncate()
                            .child("配置同步"),
                    )
                    .when(compact, |d| d.hover_tip(status.clone(), t))
                    .when(!compact, |d| {
                        d.child(
                            div()
                                .typo(Type::CAPTION)
                                .text_color(rgb(t.muted))
                                .truncate()
                                .child(status),
                        )
                    }),
            )
            .child(
                ghost_icon_button("sync-log", "history", "同步历史", t)
                    .size(px(size::CONTROL_SM))
                    .when(enabled, |b| {
                        b.on_click(
                            cx.listener(|v, _, _, cx| v.open_sync(Direction::Download, true, cx)),
                        )
                    })
                    .when(!enabled, |b| b.cursor_default().opacity(opacity::DISABLED)),
            );
        let mut actions = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(size::CONTROL_MD))
            .bg(rgb(t.raised))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(t.border))
            .overflow_hidden();
        for (id, glyph, label, short_label, direction) in [
            (
                "sync-get",
                "download",
                "同步到本机",
                "到本机",
                Direction::Download,
            ),
            (
                "sync-send",
                "upload",
                "同步到服务端",
                "到服务端",
                Direction::Upload,
            ),
        ] {
            actions = actions.child(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .h_full()
                    .flex_shrink_0()
                    .px(px(if narrow { space::SM } else { space::MD }))
                    .flex()
                    .items_center()
                    .gap(px(space::XS))
                    .typo(Type::BODY_SM)
                    .text_color(rgb(if enabled {
                        t.text_strong
                    } else {
                        t.text_disabled
                    }))
                    .when(direction == Direction::Upload, |d| {
                        d.border_l_1().border_color(rgb(t.border))
                    })
                    .when(enabled, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.accent_bg)))
                            .active(|s| s.opacity(opacity::PRESSED))
                            .on_click(
                                cx.listener(move |v, _, _, cx| v.open_sync(direction, false, cx)),
                            )
                    })
                    .when_some(hint, |d, hint| d.hover_tip(hint, t))
                    .child(icon(
                        glyph,
                        size::ICON_SM,
                        if enabled { t.accent } else { t.text_disabled },
                    ))
                    .child(if narrow { short_label } else { label }),
            );
        }
        card.child(actions)
    }

    pub(crate) fn sync_view(
        &self,
        d: &Dialog,
        w: &Wizard,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let history = w.step == Step::History;
        let head = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(size::DIALOG_FOOTER))
            .px(px(space::LG))
            .gap(px(space::MD))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(symbol(if history { "history" } else { "sync" }, t))
            .child(
                div()
                    .typo(Type::TITLE)
                    .flex_shrink_0()
                    .text_color(rgb(t.text_strong))
                    .child(d.title.clone()),
            )
            .child(div().flex_1().min_w_0().when(history, |c| {
                c.child(
                    div()
                        .truncate()
                        .typo(Type::BODY_SM)
                        .text_color(rgb(t.muted))
                        .child(w.origin.clone()),
                )
            }))
            .when(!history, |h| h.child(stepper(w.step, t)))
            .child(
                tool("sync-close", "close", "", t, false)
                    .when(!d.persistent, |b| {
                        b.on_click(cx.listener(|v, _, window, cx| v.dismiss(window, cx)))
                    })
                    .when(d.persistent, |b| {
                        b.opacity(opacity::DISABLED).cursor_default()
                    }),
            );
        // Keep the entire flow fixed while stepping through it. History opens separately.
        let height = if history && !w.history.is_empty() {
            2. * size::DIALOG_FOOTER
                + size::ROW
                + 2. * space::MD
                + 2.
                + size::ROW_DETAIL * w.history.len().clamp(2, 5) as f32
        } else {
            SYNC_HEIGHT
        };
        let mut panel = dialog_shell("sync-dialog", d.title.clone(), SYNC_WIDTH, t)
            .h(px(height))
            .typo(Type::BODY)
            .text_color(rgb(t.text))
            .child(head)
            .when(!history, |p| p.child(route(w, t)));
        let body = div()
            .id("sync-body")
            .track_scroll(&w.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(space::SM))
            .px(px(space::XL))
            .py(px(space::MD));
        panel = match w.step {
            Step::Types => panel.child(body.child(self.sync_types(w, cx))),
            Step::Verify => panel.child(body.child(self.sync_passwords(d, a11y, cx))),
            Step::Preview => panel
                .when_some(w.session.as_ref(), |p, s| {
                    p.child(self.sync_preview(w, s, cx))
                })
                .when(w.session.is_none(), |p| {
                    p.child(
                        body.items_center()
                            .justify_center()
                            .child("正在提交已确认的变更…"),
                    )
                }),
            Step::Done => panel.child(body.child(self.sync_result_view(w))),
            Step::History => panel.child(body.child(self.sync_history_view(w))),
        };
        let error = w.error.as_deref().or_else(|| {
            w.session
                .as_ref()
                .filter(|s| !s.available())
                .map(|_| "授权已失效，请返回上一步重新验证")
        });
        let hint = match w.step {
            Step::Types if !w.can_next() => "请选择至少一种数据。",
            Step::Types => "验证后可逐条选择。只同步新增和修改的记录，保留目标端的其他数据。",
            Step::Verify => "本机主密码仅在本机验证。三项密码仅用于本次同步，授权有效期为 5 分钟。",
            Step::Preview => match w.session.as_ref() {
                Some(s) if s.preview.rows.iter().any(|r| r.action == Action::Conflict) => {
                    "未处理的冲突将保留目标端的配置。"
                }
                Some(s) if s.preview.rows.is_empty() => "请勾选要同步的记录，或返回调整数据类型。",
                Some(s) if s.preview.changes.is_empty() => "当前选择不会写入任何配置。",
                _ => "仅写入已勾选的新增和更新记录，保留目标端的其他数据。",
            },
            Step::History => "仅显示当前服务端最近 30 次成功同步。",
            Step::Done if w.options.network => "同步的网络规则需要手动启动。",
            Step::Done => "可在同步历史中查看本次记录。",
        };
        let feedback = div()
            .h(px(size::ROW))
            .flex_shrink_0()
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::SM))
            .child(icon(
                if error.is_some() {
                    "alertCircle"
                } else if w.step == Step::Verify {
                    "lock"
                } else {
                    "help"
                },
                size::ICON_XS,
                if error.is_some() { t.danger } else { t.muted },
            ))
            .child(feedback_slot(Some(error.unwrap_or(hint)), error.is_some(), t).flex_1())
            .id("sync-feedback")
            .when_some(error, |d, text| d.hover_tip(text.to_owned(), t));
        self.dialog_backdrop(
            d,
            panel.child(feedback).child(self.sync_footer(d, w, cx)),
            cx,
        )
    }

    fn sync_footer(&self, d: &Dialog, w: &Wizard, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let done = matches!(w.step, Step::Done | Step::History);
        let next = match w.step {
            Step::Types => "下一步",
            Step::Verify => "验证并预览",
            Step::Preview => "确认同步",
            _ => "完成",
        };
        let enabled = !d.persistent && w.can_next();
        div()
            .h(px(size::DIALOG_FOOTER))
            .flex_shrink_0()
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::MD))
            .bg(rgb(t.panel_bg()))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .when(!done, |f| {
                f.child(
                    action_button("sync-cancel", "", "取消", ButtonTone::Default, t, false)
                        .when(!d.persistent, |b| {
                            b.on_click(cx.listener(|v, _, win, cx| v.dismiss(win, cx)))
                        })
                        .when(d.persistent, |b| {
                            b.opacity(opacity::DISABLED).cursor_default()
                        }),
                )
            })
            .child(div().flex_1())
            .when(matches!(w.step, Step::Verify | Step::Preview), |f| {
                f.child(
                    action_button("sync-back", "back", "上一步", ButtonTone::Default, t, false)
                        .when(!d.persistent, |b| {
                            b.on_click(cx.listener(|v, _, _, cx| v.sync_back(cx)))
                        })
                        .when(d.persistent, |b| {
                            b.opacity(opacity::DISABLED).cursor_default()
                        }),
                )
            })
            .child(
                action_button(
                    "sync-next",
                    if matches!(w.step, Step::Preview | Step::Done) {
                        "check"
                    } else {
                        ""
                    },
                    next,
                    ButtonTone::Primary,
                    t,
                    false,
                )
                .min_w(px(88.))
                .when(enabled, |b| {
                    b.on_click(cx.listener(|v, _, _, cx| v.sync_next(cx)))
                })
                .when(d.persistent, |b| {
                    primary_progress(
                        b,
                        if w.step == Step::Verify {
                            "验证中"
                        } else {
                            "同步中"
                        },
                        t,
                        cx,
                    )
                })
                .when(!enabled && !d.persistent, |b| {
                    b.opacity(opacity::DISABLED).cursor_default()
                }),
            )
    }

    fn sync_types(&self, w: &Wizard, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut list = div().flex().flex_col().flex_shrink_0().gap(px(space::SM));
        for (i, (kind, glyph, title, hint, on)) in [
            (
                Kind::Profile,
                "server",
                "连接配置",
                "SSH 连接、分组和跳板机路径",
                w.options.connections,
            ),
            (
                Kind::Credential,
                "key",
                "凭证",
                "已保存的密码、私钥及口令，在目标端重新加密",
                w.options.credentials,
            ),
            (
                Kind::Network,
                "network",
                "网络规则",
                "本地转发、远程转发和 SOCKS5，同步后保持停止",
                w.options.network,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            list = list.child(
                list_row(("sync-type", i), on, true, t)
                    .role(Role::Button)
                    .aria_label(title)
                    .aria_selected(on)
                    .h(px(FORM_ROW))
                    .px(px(space::LG))
                    .gap(px(space::LG))
                    .when(!on, |b| b.bg(rgb(t.surface)).border_color(rgb(t.subtle)))
                    .when(on, |b| {
                        b.child(
                            div()
                                .absolute()
                                .left_0()
                                .w(px(space::XXS))
                                .h(px(size::CONTROL_MD))
                                .rounded_full()
                                .bg(rgb(t.selection_marker)),
                        )
                    })
                    .child(icon(
                        glyph,
                        size::ICON_MD,
                        if on { t.accent } else { t.icon },
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .typo(Type::BODY_STRONG)
                                    .text_color(rgb(t.text_strong))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .typo(Type::BODY_SM)
                                    .truncate()
                                    .text_color(rgb(t.muted))
                                    .child(hint),
                            ),
                    )
                    .child(sync_check(on, t))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.sync_edit(cx, |w| {
                            let flag = match kind {
                                Kind::Profile | Kind::Group => &mut w.options.connections,
                                Kind::Credential => &mut w.options.credentials,
                                Kind::Network => &mut w.options.network,
                            };
                            *flag = !*flag;
                        })
                    })),
            );
        }
        list
    }

    fn sync_passwords(&self, d: &Dialog, a11y: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut form = div().flex().flex_col().flex_shrink_0().py(px(space::XXS));
        for (i, field) in d.fields.iter().enumerate() {
            let active = d.selected == i && !d.persistent;
            let input = self
                .field_line(field, active)
                .input(("field", i), None, a11y, cx)
                .flex_1()
                .min_w_0()
                .when(!d.persistent, |b| {
                    b.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, event, _, cx| {
                            if let Some(d) = v.dialogs.last_mut() {
                                d.selected = i;
                            }
                            v.press_dialog_field(event, cx);
                        }),
                    )
                });
            form = form.child(
                div()
                    .h(px(FORM_ROW))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(space::LG))
                    .child(
                        div()
                            .w(px(118.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(space::MD))
                            .child(icon(
                                ["computer", "server", "key"][i],
                                size::ICON_SM,
                                if active { t.accent } else { t.icon },
                            ))
                            .child(
                                div()
                                    .typo(Type::BODY_STRONG)
                                    .text_color(rgb(t.text_strong))
                                    .child(field.label.clone()),
                            ),
                    )
                    .child(input),
            );
            if i == 0 {
                form = form.child(div().my(px(space::XS)).h(px(1.)).bg(rgb(t.subtle)));
            }
        }
        form
    }

    fn sync_result_view(&self, w: &Wizard) -> Div {
        let t = self.theme();
        let mut body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(space::SM));
        let Some(h) = w.history.first() else {
            return body;
        };
        let mut totals = div()
            .mt(px(space::SM))
            .w_full()
            .h(px(size::ROW_DETAIL))
            .flex_shrink_0()
            .flex()
            .items_center()
            .rounded(px(radius::MD))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.subtle));
        for (index, (name, value)) in [("新增", h.added), ("更新", h.updated), ("跳过", h.skipped)]
            .into_iter()
            .enumerate()
        {
            totals = totals.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(space::MD))
                    .when(index > 0, |e| e.border_l_1().border_color(rgb(t.border)))
                    .child(
                        div()
                            .typo(Type::BODY_SM)
                            .text_color(rgb(t.muted))
                            .child(name),
                    )
                    .child(
                        div()
                            .typo(Type::TITLE)
                            .text_color(rgb(t.text_strong))
                            .child(value.to_string()),
                    ),
            );
        }
        body = body
            .child(icon("checkCircle", size::CONTROL_MD, t.accent))
            .child(
                div()
                    .typo(Type::TITLE)
                    .text_color(rgb(t.text_strong))
                    .child(if h.added + h.updated == 0 {
                        "没有需要写入的变更"
                    } else {
                        "配置同步完成"
                    }),
            )
            .child(
                div()
                    .typo(Type::CAPTION)
                    .text_color(rgb(t.muted))
                    .child(timestamp(h)),
            )
            .child(totals);
        body
    }

    fn sync_history_view(&self, w: &Wizard) -> Div {
        let t = self.theme();
        if w.history.is_empty() {
            return crate::ui::empty_state(
                "history",
                "暂无同步记录",
                "同步完成后，记录会显示在这里。",
                t,
            );
        }
        let mut list = div().flex().flex_col().flex_shrink_0();
        for h in w.history.iter().take(30) {
            let upload = h.direction == Direction::Upload;
            let mut row = div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .h(px(size::ROW_DETAIL))
                .border_b_1()
                .border_color(rgb(t.subtle))
                .gap(px(space::MD))
                .child(icon(
                    if upload { "upload" } else { "download" },
                    size::ICON_SM,
                    t.accent,
                ))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(div().typo(Type::BODY_STRONG).child(if upload {
                            "本机 → 服务端"
                        } else {
                            "服务端 → 本机"
                        }))
                        .child(
                            div()
                                .typo(Type::CAPTION)
                                .text_color(rgb(t.muted))
                                .child(timestamp(h)),
                        ),
                );
            for (text, count) in [("新增", h.added), ("更新", h.updated), ("跳过", h.skipped)]
            {
                row = row.child(
                    div()
                        .w(px(64.))
                        .flex()
                        .items_center()
                        .gap(px(space::XS))
                        .typo(Type::BODY_SM)
                        .child(div().text_color(rgb(t.muted)).child(text))
                        .child(count.to_string()),
                );
            }
            list = list.child(row);
        }
        list
    }
}
