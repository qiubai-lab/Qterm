use crate::{
    design::{Type, Typography, radius, size, space},
    dialogs::Dialog,
    popover::Popover,
    theme::{mono, tabular_figures},
    ui::{ButtonTone, HoverTipExt, action_button, icon, status_badge, tool},
    workbench::Workbench,
};
use chrono::{DateTime, Utc};
use gpui::{prelude::*, *};
use serde::Deserialize;
use uuid::Uuid;

const KINDS: &[(&str, &str)] = &[
    ("login", "登录"),
    ("resume", "恢复访问"),
    ("takeover", "接管"),
    ("logout", "退出"),
    ("connected", "已连接"),
    ("disconnected", "已断开"),
    ("revoked", "撤销访问"),
    ("vaultUnlock", "解锁凭证库"),
    ("vaultLock", "锁定凭证库"),
    ("vaultInitialize", "创建凭证库"),
    ("vaultPasswordChange", "更改主密码"),
    ("vaultReset", "重设主密码"),
    ("vaultClear", "清除凭证库"),
    ("workbenchUnlock", "解锁工作区"),
    ("workbenchLock", "锁定工作区"),
    ("accessDenied", "拒绝访问"),
];

#[derive(Default, Clone)]
pub(super) struct Filter {
    before: Option<Uuid>,
    kind: Option<&'static str>,
    success: Option<bool>,
    from: Option<i64>,
    to: Option<i64>,
}

impl Filter {
    fn path(&self) -> String {
        let mut fields = Vec::new();
        if let Some(id) = self.before {
            fields.push(format!("before={id}"))
        }
        if let Some(kind) = self.kind {
            fields.push(format!("kind={kind}"))
        }
        if let Some(success) = self.success {
            fields.push(format!("success={success}"))
        }
        if let Some(from) = self.from {
            fields.push(format!("from={from}"))
        }
        if let Some(to) = self.to {
            fields.push(format!("to={to}"))
        }
        if fields.is_empty() {
            "/access-log".into()
        } else {
            format!("/access-log?{}", fields.join("&"))
        }
    }

    fn is_filtered(&self) -> bool {
        self.before.is_some()
            || self.kind.is_some()
            || self.success.is_some()
            || self.from.is_some()
            || self.to.is_some()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    entries: Vec<Entry>,
    next_cursor: Option<Uuid>,
    recording_healthy: bool,
    dropped_events: u64,
}

#[derive(Clone, Deserialize)]
pub struct Source {
    pub ip: Option<String>,
    pub browser: Option<String>,
    pub session: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct Entry {
    pub timestamp: i64,
    pub kind: String,
    pub success: bool,
    pub reason: String,
    pub source: Source,
}

pub struct AccessLogDialog {
    filter: Filter,
    pub entries: Vec<Entry>,
    next_cursor: Option<Uuid>,
    recording_healthy: bool,
    dropped_events: u64,
    pub selected: usize,
    pub scroll: ScrollHandle,
}

fn kind_label(kind: &str) -> &str {
    KINDS.iter().find(|p| p.0 == kind).map_or(kind, |p| p.1)
}

fn time(t: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(t)
        .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

fn read_time(raw: &str) -> Result<Option<i64>, ()> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    chrono::NaiveDateTime::parse_from_str(raw.trim(), "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|s| s.and_utc().timestamp_millis())
        .filter(|v| *v >= 0)
        .map(Some)
        .ok_or(())
}

impl Workbench {
    pub(super) fn access_log(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let path = filter.path();
        self.api(
            cx,
            move |c| {
                Box::pin(async move {
                    serde_json::from_value::<Page>(c.get(&path).await?)
                        .map_err(|_| qterm_client::Error::Protocol)
                })
            },
            move |v, page, cx| {
                let state = AccessLogDialog {
                    filter,
                    entries: page.entries,
                    next_cursor: page.next_cursor,
                    recording_healthy: page.recording_healthy,
                    dropped_events: page.dropped_events,
                    selected: 0,
                    scroll: Default::default(),
                };
                if let Some(top) = v.dialogs.last_mut()
                    && top.access_log_dialog.is_some()
                {
                    top.access_log_dialog = Some(state);
                    cx.notify();
                    return;
                }
                v.show(Dialog::new("服务器访问记录").access_log_dialog(state), cx);
            },
        )
    }

    fn open_log_kind_menu(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let base = Filter {
            before: None,
            kind: None,
            ..filter.clone()
        };
        let mut menu = Popover::new(self.last_pointer)
            .title("按事件类型筛选")
            .width(196.)
            .item("history", "全部类型", move |v, _, cx| {
                v.access_log(base, cx)
            });
        for &(kind, title) in KINDS {
            let next = Filter {
                before: None,
                kind: Some(kind),
                ..filter.clone()
            };
            menu = menu.item("history", title, move |v, _, cx| v.access_log(next, cx));
        }
        self.open_popover(menu, cx);
    }

    fn log_time_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let current = filter.clone();
        let dialog = Dialog::new("设置时间范围")
            .subtitle("UTC 时间格式：YYYY-MM-DD HH:mm:ss，留空表示不限")
            .field("开始时间", filter.from.map(time).unwrap_or_default())
            .field("结束时间", filter.to.map(time).unwrap_or_default())
            .footer()
            .action("close", "取消", |_, _, _, _| {})
            .primary_action("search", "应用筛选", move |v, f, _, cx| {
                let (Ok(from), Ok(to)) = (read_time(f[0].value()), read_time(f[1].value())) else {
                    return v.message("时间格式应为 YYYY-MM-DD HH:mm:ss", cx);
                };
                if from.zip(to).is_some_and(|(a, b)| a > b) {
                    return v.message("开始时间应早于结束时间", cx);
                }
                v.access_log(
                    Filter {
                        before: None,
                        from,
                        to,
                        ..current
                    },
                    cx,
                );
            });
        self.show(dialog, cx);
    }

    pub(crate) fn access_log_dialog_view(
        &self,
        d: &Dialog,
        log: &AccessLogDialog,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let filter = log.filter.clone();
        let healthy = log.recording_healthy && log.dropped_events == 0;

        // 1. Header with health/count badge + inline quick filters
        let mut outcome_bar = div()
            .h(px(size::CONTROL_SM))
            .p(px(2.))
            .rounded(px(radius::MD))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.subtle))
            .flex()
            .items_center()
            .gap(px(2.));
        for (i, (opt, label)) in [(None, "全部"), (Some(true), "成功"), (Some(false), "失败")]
            .into_iter()
            .enumerate()
        {
            let active = filter.success == opt;
            let next = Filter {
                before: None,
                success: opt,
                ..filter.clone()
            };
            outcome_bar = outcome_bar.child(
                div()
                    .id(("log-outcome", i))
                    .role(Role::Tab)
                    .aria_selected(active)
                    .h_full()
                    .px(px(space::MD))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                    .when(active, |el| {
                        el.bg(t.segmented_thumb_bg())
                            .text_color(rgb(t.segmented_thumb_fg()))
                    })
                    .when(!active, |el| {
                        el.text_color(rgb(t.muted))
                            .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text)))
                    })
                    .child(label)
                    .on_click(cx.listener(move |v, _, _, cx| v.access_log(next.clone(), cx))),
            );
        }

        let kind_text = filter.kind.map(kind_label).unwrap_or("全部类型");
        let kind_filter = filter.clone();
        let kind_btn = div()
            .id("log-kind-trigger")
            .role(Role::Button)
            .h(px(size::CONTROL_SM))
            .px(px(space::MD))
            .rounded(px(radius::MD))
            .bg(rgb(if filter.kind.is_some() {
                t.accent_bg
            } else {
                t.raised
            }))
            .border_1()
            .border_color(rgb(if filter.kind.is_some() {
                t.group_heading_border()
            } else {
                t.border
            }))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
            .text_color(rgb(if filter.kind.is_some() {
                t.accent
            } else {
                t.text
            }))
            .hover(move |s| s.bg(rgb(t.hover)))
            .child(kind_text)
            .child(icon("chevronDown", 10., t.muted))
            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                v.last_pointer = point(e.position().x, e.position().y + px(6.));
                v.open_log_kind_menu(kind_filter.clone(), cx);
            }));

        let has_time = filter.from.is_some() || filter.to.is_some();
        let time_filter = filter.clone();
        let time_btn = div()
            .id("log-time-trigger")
            .role(Role::Button)
            .h(px(size::CONTROL_SM))
            .px(px(space::MD))
            .rounded(px(radius::MD))
            .bg(rgb(if has_time { t.accent_bg } else { t.raised }))
            .border_1()
            .border_color(rgb(if has_time {
                t.group_heading_border()
            } else {
                t.border
            }))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
            .text_color(rgb(if has_time { t.accent } else { t.text }))
            .hover(move |s| s.bg(rgb(t.hover)))
            .child(icon(
                "search",
                11.,
                if has_time { t.accent } else { t.icon },
            ))
            .child("时间范围")
            .on_click(cx.listener(move |v, _, _, cx| v.log_time_filter(time_filter.clone(), cx)));

        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .px(px(space::XL))
            .py(px(space::LG))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .min_w_0()
                    .child(
                        div()
                            .size(px(28.))
                            .rounded(px(radius::MD))
                            .bg(rgb(t.accent_bg))
                            .border_1()
                            .border_color(rgb(t.group_heading_border()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon("history", size::ICON_SM, t.accent)),
                    )
                    .child(
                        div()
                            .typo(Type::TITLE)
                            .text_color(rgb(t.text_strong))
                            .child("服务器访问记录"),
                    )
                    .child(
                        status_badge(
                            if healthy {
                                format!("本页 {} 条 · UTC", log.entries.len())
                            } else {
                                format!("已丢弃 {} 条", log.dropped_events)
                            },
                            Some(if healthy { t.accent } else { t.warning }),
                            if healthy { t.accent } else { t.warning },
                            if healthy { t.accent_bg } else { t.warning_bg },
                            if healthy {
                                t.group_heading_border()
                            } else {
                                t.warning
                            },
                        )
                        .font_family(mono())
                        .font_features(tabular_figures()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .flex_shrink_0()
                    .child(outcome_bar)
                    .child(kind_btn)
                    .child(time_btn)
                    .child(
                        tool("dialog-dismiss", "close", "", t, false)
                            .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
                    ),
            );

        // 2. Left Audit Table
        let table_head = div()
            .h(px(26.))
            .px(px(space::LG))
            .bg(rgb(t.panel_bg()))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(space::MD))
            .typo(Type::MICRO)
            .text_color(rgb(t.dim))
            .child(div().w(px(126.)).flex_shrink_0().child("时间 (UTC)"))
            .child(div().flex_1().min_w_0().child("事件"))
            .child(div().w(px(58.)).flex_shrink_0().child("结果"))
            .child(
                div()
                    .w(px(106.))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .child("来源 IP"),
            );

        let mut rows = div()
            .id("access-log-rows")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&log.scroll)
            .flex()
            .flex_col()
            .p(px(space::XS))
            .gap(px(1.));

        if log.entries.is_empty() {
            rows = rows.child(
                div()
                    .flex_1()
                    .py(px(48.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(space::SM))
                    .child(icon("history", size::ICON_LG, t.dim))
                    .child(
                        div()
                            .typo(Type::BODY_SM)
                            .text_color(rgb(t.muted))
                            .child("当前筛选条件下暂无访问记录"),
                    ),
            );
        } else {
            for (i, entry) in log.entries.iter().enumerate() {
                let active = log.selected == i;
                let ip = entry.source.ip.as_deref().unwrap_or("—").to_owned();
                let ts = time(entry.timestamp);
                let ev = kind_label(&entry.kind).to_owned();
                let ok = entry.success;
                rows = rows.child(
                    div()
                        .id(("log-row", i))
                        .role(Role::ListItem)
                        .aria_selected(active)
                        .relative()
                        .overflow_hidden()
                        .h(px(28.))
                        .px(px(space::MD))
                        .rounded(px(radius::SM))
                        .cursor_pointer()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(space::MD))
                        .border_1()
                        .border_color(if active {
                            rgb(if ok { t.selection_border() } else { t.danger }).into()
                        } else {
                            transparent_black()
                        })
                        .when(active, |r| r.bg(t.active_row_bg()))
                        .hover(move |s| if active { s } else { s.bg(rgb(t.hover)) })
                        .child(
                            div()
                                .w(px(126.))
                                .flex_shrink_0()
                                .font_family(mono())
                                .font_features(tabular_figures())
                                .typo(Type::CAPTION)
                                .text_color(rgb(if active { t.text_strong } else { t.muted }))
                                .child(ts),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                                .text_color(rgb(if active { t.text_strong } else { t.text }))
                                .truncate()
                                .child(ev),
                        )
                        .child(div().w(px(58.)).flex_shrink_0().flex().child(status_badge(
                            if ok { "成功" } else { "失败" },
                            Some(if ok { t.accent } else { t.danger }),
                            if ok { t.accent } else { t.danger },
                            if ok { t.accent_bg } else { t.danger_bg },
                            if ok {
                                t.group_heading_border()
                            } else {
                                t.danger
                            },
                        )))
                        .child(
                            div()
                                .w(px(106.))
                                .flex_shrink_0()
                                .flex()
                                .justify_end()
                                .font_family(mono())
                                .font_features(tabular_figures())
                                .typo(Type::CAPTION)
                                .text_color(rgb(t.dim))
                                .truncate()
                                .child(ip),
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if let Some(state) = v
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.access_log_dialog.as_mut())
                            {
                                state.selected = i;
                                cx.notify();
                            }
                        })),
                );
            }
        }

        let table_pane = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(table_head)
            .child(rows);

        // 3. Right Fixed-Width Detail Inspector (224px, zero layout shift)
        let detail_row = |label: &'static str, value: String, is_mono: bool| {
            div()
                .flex()
                .flex_col()
                .gap(px(space::XXS))
                .child(div().typo(Type::MICRO).text_color(rgb(t.dim)).child(label))
                .child(
                    div()
                        .when(is_mono, |el| {
                            el.font_family(mono()).font_features(tabular_figures())
                        })
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.text_strong))
                        .child(value),
                )
        };

        let inspector = div()
            .w(px(224.))
            .flex_shrink_0()
            .min_h_0()
            .bg(rgb(t.panel_bg()))
            .border_l_1()
            .border_color(rgb(t.subtle))
            .p(px(space::LG))
            .flex()
            .flex_col()
            .gap(px(space::LG))
            .when_some(log.entries.get(log.selected), |col, entry| {
                let ok = entry.success;
                let ip = entry.source.ip.as_deref().unwrap_or("—").to_owned();
                let browser = entry.source.browser.as_deref().unwrap_or("—").to_owned();
                let session = entry.source.session.as_deref().unwrap_or("—").to_owned();
                let reason = if entry.reason.is_empty() {
                    "—".to_owned()
                } else {
                    entry.reason.clone()
                };
                col.child(
                    div()
                        .pb(px(space::MD))
                        .border_b_1()
                        .border_color(rgb(t.subtle))
                        .flex()
                        .flex_col()
                        .gap(px(space::SM))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(space::SM))
                                .child(
                                    div()
                                        .typo(Type::TITLE_SM)
                                        .text_color(rgb(t.text_strong))
                                        .truncate()
                                        .child(kind_label(&entry.kind).to_owned()),
                                )
                                .child(status_badge(
                                    if ok { "成功" } else { "失败" },
                                    Some(if ok { t.accent } else { t.danger }),
                                    if ok { t.accent } else { t.danger },
                                    if ok { t.accent_bg } else { t.danger_bg },
                                    if ok {
                                        t.group_heading_border()
                                    } else {
                                        t.danger
                                    },
                                )),
                        )
                        .child(
                            div()
                                .font_family(mono())
                                .font_features(tabular_figures())
                                .typo(Type::CAPTION)
                                .text_color(rgb(t.muted))
                                .child(format!("{} UTC", time(entry.timestamp))),
                        ),
                )
                .child(detail_row("来源 IP", ip, true))
                .child(detail_row("客户端", browser, false))
                .child(detail_row("会话标识", session, true))
                .child(
                    div()
                        .id("log-reason-detail")
                        .when(reason.len() > 28, |d| d.hover_tip(reason.clone(), t))
                        .child(detail_row("结果详情", reason, false)),
                )
            })
            .when(log.entries.get(log.selected).is_none(), |col| {
                col.items_center().justify_center().child(
                    div()
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.dim))
                        .child("选择左侧记录查看详情"),
                )
            });

        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(table_pane)
            .child(inspector);

        // 4. Clean 48px Footer
        let has_next = log.next_cursor.is_some();
        let next_filter = log.next_cursor.map(|cursor| Filter {
            before: Some(cursor),
            ..filter.clone()
        });
        let filtered = filter.is_filtered();
        let footer = div()
            .h(px(size::DIALOG_FOOTER))
            .px(px(space::XL))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .child(
                        div()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.dim))
                            .child("↑↓ 浏览记录 · 点击行查看右侧详情"),
                    )
                    .when(filtered, |bar| {
                        bar.child(
                            action_button(
                                "log-reset-filter",
                                "clear",
                                "重置筛选",
                                ButtonTone::Default,
                                t,
                                false,
                            )
                            .on_click(
                                cx.listener(|v, _, _, cx| v.access_log(Filter::default(), cx)),
                            ),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .when(has_next, |bar| {
                        let next = next_filter.clone().unwrap();
                        bar.child(
                            action_button(
                                "log-next-page",
                                "forward",
                                "更早的记录",
                                ButtonTone::Default,
                                t,
                                false,
                            )
                            .on_click(
                                cx.listener(move |v, _, _, cx| v.access_log(next.clone(), cx)),
                            ),
                        )
                    })
                    .child(
                        action_button(
                            "log-refresh",
                            "refresh",
                            "最新记录",
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .on_click(cx.listener(|v, _, _, cx| v.access_log(Filter::default(), cx))),
                    )
                    .child(
                        action_button("log-close", "check", "关闭", ButtonTone::Primary, t, true)
                            .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
                    ),
            );

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(d.title.clone())
            .flex()
            .flex_col()
            .w(px(740.))
            .h(px(520.))
            .max_w(relative(0.92))
            .max_h(relative(0.86))
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(body)
            .child(footer);

        let reduced = cx.reduce_motion();
        let closing = d.closing;
        crate::ui::animate_backdrop(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(t.scrim_bg())
                .occlude()
                .when(!closing, |el| {
                    el.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
                    )
                })
                .child(crate::ui::animate_modal_panel(
                    panel,
                    if closing {
                        "access-log-out"
                    } else {
                        "access-log-in"
                    },
                    closing,
                    reduced,
                )),
            if closing {
                "access-log-scrim-out"
            } else {
                "access-log-scrim-in"
            },
            closing,
            reduced,
        )
        .into_any_element()
    }
}
