mod sync;
mod view;

use crate::{
    design::{Type, Typography, radius, size, space},
    dialogs::Dialog,
    popover::Popover,
    theme::{mono, tabular_figures},
    ui::{ButtonTone, HoverTipExt, action_button, icon},
    workbench::Workbench,
};
use chrono::{DateTime, Utc};
use gpui::{prelude::*, *};
use serde::Deserialize;
use sync::SyncLog;
use uuid::Uuid;

const KINDS: &[(&str, &str)] = &[
    ("login", "登录"),
    ("loginPasswordChange", "修改连接密码"),
    ("loginPasswordReset", "重置连接密码"),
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

#[derive(Default, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum LogTab {
    #[default]
    Access,
    Sync,
}

#[derive(Default)]
pub(crate) struct LogDialog {
    pub(crate) tab: LogTab,
    pages: crate::ui::transition::Switch<LogTab>,
    access: AccessLog,
    sync: SyncLog,
}

#[derive(Default)]
struct AccessLog {
    filter: Filter,
    page: Page,
    request: u64,
    loading: bool,
    error: Option<String>,
    cursor: Cursor,
}

#[derive(Default)]
struct Cursor {
    selected: usize,
    scroll: ScrollHandle,
}

impl LogDialog {
    pub(crate) fn access_ready(&self) -> bool {
        !self.access.loading && self.access.error.is_none() && !self.access.page.entries.is_empty()
    }

    pub(crate) fn move_selection(&mut self, up: bool) {
        let (count, cursor) = match self.tab {
            LogTab::Access => (self.access.page.entries.len(), &mut self.access.cursor),
            LogTab::Sync => (self.sync.visible().count(), &mut self.sync.cursor),
        };
        if count == 0 {
            return;
        }
        cursor.selected = if up {
            cursor.selected.saturating_sub(1)
        } else {
            (cursor.selected + 1).min(count - 1)
        };
        cursor.scroll.scroll_to_item(cursor.selected);
    }

    pub(crate) fn sync_records(
        &self,
    ) -> impl Iterator<Item = &qterm_core::domain::configuration_sync::History> {
        self.sync.visible()
    }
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
    pub(crate) fn show_logs(&mut self, cx: &mut Context<Self>) {
        if self.env.locked
            || !self
                .env
                .remote
                .as_ref()
                .is_some_and(|r| r.client.access() == qterm_client::Access::Ready)
        {
            return;
        }
        self.show(Dialog::new("日志记录").log_dialog(LogDialog::default()), cx);
        self.access_log(Filter::default(), cx);
    }

    pub(crate) fn select_log_tab(&mut self, tab: LogTab, cx: &mut Context<Self>) {
        let Some(log) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.log_dialog.as_deref_mut())
        else {
            return;
        };
        log.tab = tab;
        if tab == LogTab::Sync && !log.sync.loaded {
            self.refresh_sync_log(cx);
        }
        cx.notify();
    }

    fn access_log(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let Some(d) = self.dialogs.last_mut() else {
            return;
        };
        let layer = d.layer_id;
        let Some(log) = d.log_dialog.as_mut() else {
            return;
        };
        let path = filter.path();
        let access = &mut log.access;
        access.request += 1;
        let request = access.request;
        access.loading = true;
        access.error = None;
        cx.notify();
        self.api(
            cx,
            move |c| {
                Box::pin(async move {
                    // Keep failures in the access tab so local sync records remain available.
                    Ok(c.get(&path).await.and_then(|value| {
                        serde_json::from_value::<Page>(value)
                            .map_err(|_| qterm_client::Error::Protocol)
                    }))
                })
            },
            move |v, result, _| {
                let Some(log) = v
                    .dialogs
                    .iter_mut()
                    .find(|d| d.layer_id == layer)
                    .and_then(|d| d.log_dialog.as_mut())
                else {
                    return;
                };
                let access = &mut log.access;
                if access.request != request {
                    return;
                }
                access.loading = false;
                match result {
                    Ok(page) => {
                        access.page = page;
                        access.filter = filter;
                        access.cursor = Cursor::default();
                    }
                    Err(error) => access.error = Some(error.to_string()),
                }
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

    fn access_log_controls(&self, log: &AccessLog, cx: &mut Context<Self>) -> view::Controls {
        let t = self.theme();
        let filter = log.filter.clone();
        let page = &log.page;
        let healthy = page.recording_healthy && page.dropped_events == 0;

        let outcome_bar = self.log_segments(
            "log-outcome",
            ["全部", "成功", "失败"],
            match filter.success {
                None => 0,
                Some(true) => 1,
                Some(false) => 2,
            },
            {
                let filter = filter.clone();
                move |v, i, cx| {
                    v.access_log(
                        Filter {
                            before: None,
                            success: [None, Some(true), Some(false)][i],
                            ..filter.clone()
                        },
                        cx,
                    )
                }
            },
            cx,
        );
        let kind_text = filter.kind.map(kind_label).unwrap_or("全部类型");
        let kind_active = filter.kind.is_some();
        let kind_filter = filter.clone();
        let kind_btn = div()
            .id("log-kind-trigger")
            .role(Role::Button)
            .h(px(size::CONTROL_SM))
            .px(px(space::MD))
            .rounded(px(radius::MD))
            .border_1()
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
            .when(kind_active, |el| {
                el.bg(t.segmented_thumb_bg())
                    .border_color(t.segmented_thumb_border())
                    .text_color(rgb(t.segmented_thumb_fg()))
            })
            .when(!kind_active, |el| {
                el.bg(rgb(t.surface))
                    .border_color(rgb(t.subtle))
                    .text_color(rgb(t.muted))
                    .hover(move |s| s.bg(t.sidebar_hover_pill_bg()).text_color(rgb(t.text)))
            })
            .child(kind_text)
            .child(icon(
                "chevronDown",
                10.,
                if kind_active {
                    t.segmented_thumb_fg()
                } else {
                    t.muted
                },
            ))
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
            .border_1()
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
            .when(has_time, |el| {
                el.bg(t.segmented_thumb_bg())
                    .border_color(t.segmented_thumb_border())
                    .text_color(rgb(t.segmented_thumb_fg()))
            })
            .when(!has_time, |el| {
                el.bg(rgb(t.surface))
                    .border_color(rgb(t.subtle))
                    .text_color(rgb(t.muted))
                    .hover(move |s| s.bg(t.sidebar_hover_pill_bg()).text_color(rgb(t.text)))
            })
            .child(icon(
                "search",
                11.,
                if has_time {
                    t.segmented_thumb_fg()
                } else {
                    t.muted
                },
            ))
            .child("时间范围")
            .on_click(cx.listener(move |v, _, _, cx| v.log_time_filter(time_filter.clone(), cx)));

        let filters = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .child(outcome_bar)
                    .child(kind_btn),
            )
            .child(time_btn);
        let mut actions = div().flex().items_center().gap(px(space::MD));
        if filter.is_filtered() {
            actions = actions.child(
                action_button(
                    "log-reset-filter",
                    "clear",
                    "重置筛选",
                    ButtonTone::Default,
                    t,
                    false,
                )
                .on_click(cx.listener(|v, _, _, cx| v.access_log(Filter::default(), cx))),
            );
        }
        if let Some(before) = page.next_cursor {
            let next = Filter {
                before: Some(before),
                ..filter
            };
            actions = actions.child(
                action_button(
                    "log-next-page",
                    "forward",
                    "更早的记录",
                    ButtonTone::Default,
                    t,
                    false,
                )
                .on_click(cx.listener(move |v, _, _, cx| v.access_log(next.clone(), cx))),
            );
        }
        view::Controls {
            filters,
            actions,
            status: if log.loading {
                "加载中…".into()
            } else if log.error.is_some() {
                "读取失败".into()
            } else if healthy {
                format!("本页 {} 条", page.entries.len())
            } else {
                format!("已丢弃 {} 条", page.dropped_events)
            },
            warning: log.error.is_some() || (!log.loading && !healthy),
            hint: log
                .error
                .clone()
                .unwrap_or_else(|| "↑↓ 浏览记录 · 点击行查看右侧详情".into()),
        }
    }

    fn access_log_body(&self, log: &AccessLog, narrow: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let page = &log.page;
        let ok_ink = t.success_ink();

        // Access table
        let table_head = div()
            .h(px(28.))
            .px(px(space::LG))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(space::MD))
            .typo(Type::MICRO)
            .text_color(rgb(t.dim))
            .child(div().w(px(132.)).flex_shrink_0().child("时间 (UTC)"))
            .child(div().flex_1().min_w_0().child("事件"))
            .child(div().w(px(58.)).flex_shrink_0().child("结果"))
            .when(!narrow, |head| {
                head.child(
                    div()
                        .w(px(110.))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .child("来源 IP"),
                )
            });

        let mut rows = div()
            .id("access-log-rows")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&log.cursor.scroll)
            .flex()
            .flex_col()
            .p(px(space::SM))
            .gap(px(space::XXS));

        if page.entries.is_empty() {
            rows = rows.child(
                crate::ui::empty_state(
                    "history",
                    if log.loading {
                        "正在加载访问日志…"
                    } else if log.error.is_some() {
                        "无法加载访问日志"
                    } else {
                        "暂无访问日志"
                    },
                    log.error.clone().unwrap_or_else(|| {
                        if !log.loading && log.filter.is_filtered() {
                            "试试其他筛选条件".into()
                        } else {
                            String::new()
                        }
                    }),
                    t,
                )
                .p(px(space::SM)),
            );
        } else {
            for (i, entry) in page.entries.iter().enumerate() {
                let active = log.cursor.selected == i;
                let selected_ink = (active && t.high_contrast).then_some(t.selection_foreground);
                let ip = entry.source.ip.as_deref().unwrap_or("—").to_owned();
                let ts = time(entry.timestamp);
                let ev = kind_label(&entry.kind).to_owned();
                let ok = entry.success;
                let dot_ink = if ok { ok_ink } else { t.danger };
                let bar_ink = if ok { t.selection_marker } else { t.danger };

                rows = rows.child(
                    div()
                        .id(("log-row", i))
                        .role(Role::ListItem)
                        .aria_selected(active)
                        .relative()
                        .overflow_hidden()
                        .h(px(30.))
                        .px(px(space::MD))
                        .rounded(px(radius::MD))
                        .cursor_pointer()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(space::MD))
                        .border_1()
                        .border_color(if active {
                            t.sidebar_active_pill_border().into()
                        } else {
                            transparent_black()
                        })
                        .when(active, |r| {
                            r.bg(t.sidebar_active_pill_bg())
                                .shadow(t.sidebar_active_row_shadow())
                                .child(
                                    div()
                                        .absolute()
                                        .left(px(2.))
                                        .top(px(6.))
                                        .bottom(px(6.))
                                        .w(px(2.))
                                        .rounded_full()
                                        .bg(rgb(bar_ink)),
                                )
                        })
                        .when(!active, |r| {
                            r.hover(move |s| s.bg(t.sidebar_hover_pill_bg()))
                        })
                        .child(
                            div()
                                .w(px(132.))
                                .pl(px(space::XS))
                                .flex_shrink_0()
                                .font_family(mono())
                                .font_features(tabular_figures())
                                .typo(Type::CAPTION)
                                .text_color(rgb(if active {
                                    selected_ink.unwrap_or(t.text_strong)
                                } else {
                                    t.muted
                                }))
                                .child(ts),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                                .text_color(rgb(if active {
                                    selected_ink.unwrap_or(t.text_strong)
                                } else {
                                    t.text
                                }))
                                .truncate()
                                .child(ev),
                        )
                        .child(
                            div()
                                .w(px(58.))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(space::SM))
                                .child(
                                    div()
                                        .size(px(6.))
                                        .rounded_full()
                                        .flex_shrink_0()
                                        .bg(rgb(dot_ink)),
                                )
                                .child(
                                    div()
                                        .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                                        .text_color(rgb(if !ok {
                                            selected_ink.unwrap_or(t.danger)
                                        } else if active {
                                            selected_ink.unwrap_or(t.text)
                                        } else {
                                            t.muted
                                        }))
                                        .child(if ok { "成功" } else { "失败" }),
                                ),
                        )
                        .when(!narrow, |row| {
                            row.child(
                                div()
                                    .w(px(110.))
                                    .flex_shrink_0()
                                    .flex()
                                    .justify_end()
                                    .font_family(mono())
                                    .font_features(tabular_figures())
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(selected_ink.unwrap_or(t.dim)))
                                    .truncate()
                                    .child(ip),
                            )
                        })
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if let Some(state) =
                                v.dialogs.last_mut().and_then(|d| d.log_dialog.as_mut())
                            {
                                state.access.cursor.selected = i;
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

        // Structured right-side inspector
        let inspector = div()
            .id("log-inspector")
            .overflow_y_scroll()
            .w(px(if narrow { 200. } else { 280. }))
            .flex_shrink_0()
            .min_h_0()
            .bg(rgb(t.panel_bg()))
            .border_l_1()
            .border_color(rgb(t.subtle))
            .p(px(space::XL))
            .flex()
            .flex_col()
            .gap(px(space::LG))
            .when_some(page.entries.get(log.cursor.selected), |col, entry| {
                let ok = entry.success;
                let dot_ink = if ok { ok_ink } else { t.danger };
                let ip_raw = entry.source.ip.clone();
                let ip = ip_raw.as_deref().unwrap_or("—").to_owned();
                let browser = entry.source.browser.as_deref().unwrap_or("—").to_owned();
                let session_raw = entry.source.session.clone();
                let session = session_raw.as_deref().unwrap_or("—").to_owned();
                let reason = if entry.reason.is_empty() {
                    "—".to_owned()
                } else {
                    entry.reason.clone()
                };

                let copy_btn = |id: &'static str, value: String, label: &'static str| {
                    div()
                        .id(id)
                        .role(Role::Button)
                        .aria_label(label)
                        .size(px(size::CONTROL_XS))
                        .rounded(px(radius::SM))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.sidebar_hover_pill_bg()))
                        .hover_tip(label, t)
                        .child(icon("copy", size::ICON_XS, t.muted))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                            v.message("已复制", cx);
                        }))
                };

                let kv_card = div()
                    .rounded(px(radius::LG))
                    .bg(rgb(t.surface))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(space::LG))
                            .py(px(space::MD))
                            .flex()
                            .flex_col()
                            .gap(px(space::XXS))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .typo(Type::MICRO)
                                            .text_color(rgb(t.dim))
                                            .child("来源 IP"),
                                    )
                                    .when_some(ip_raw, |row, val| {
                                        row.child(copy_btn("log-copy-ip", val, "复制来源 IP"))
                                    }),
                            )
                            .child(
                                div()
                                    .font_family(mono())
                                    .font_features(tabular_figures())
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.text_strong))
                                    .child(ip),
                            ),
                    )
                    .child(div().h(px(1.)).bg(rgb(t.subtle)))
                    .child(
                        div()
                            .px(px(space::LG))
                            .py(px(space::MD))
                            .flex()
                            .flex_col()
                            .gap(px(space::XXS))
                            .child(
                                div()
                                    .typo(Type::MICRO)
                                    .text_color(rgb(t.dim))
                                    .child("客户端"),
                            )
                            .child(
                                div()
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.text))
                                    .child(browser),
                            ),
                    )
                    .child(div().h(px(1.)).bg(rgb(t.subtle)))
                    .child(
                        div()
                            .px(px(space::LG))
                            .py(px(space::MD))
                            .flex()
                            .flex_col()
                            .gap(px(space::XXS))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .typo(Type::MICRO)
                                            .text_color(rgb(t.dim))
                                            .child("会话标识"),
                                    )
                                    .when_some(session_raw, |row, val| {
                                        row.child(copy_btn("log-copy-session", val, "复制会话标识"))
                                    }),
                            )
                            .child(
                                div()
                                    .font_family(mono())
                                    .font_features(tabular_figures())
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.muted))
                                    .child(session),
                            ),
                    );

                col.child(
                    div()
                        .pb(px(space::MD))
                        .border_b_1()
                        .border_color(rgb(t.subtle))
                        .flex()
                        .flex_col()
                        .gap(px(space::XS))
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
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(space::XS))
                                        .flex_shrink_0()
                                        .child(div().size(px(6.)).rounded_full().bg(rgb(dot_ink)))
                                        .child(
                                            div()
                                                .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                                                .text_color(rgb(dot_ink))
                                                .child(if ok { "成功" } else { "失败" }),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .font_family(mono())
                                .font_features(tabular_figures())
                                .typo(Type::CAPTION)
                                .text_color(rgb(t.dim))
                                .child(format!("{} UTC", time(entry.timestamp))),
                        ),
                )
                .child(kv_card)
                .child(
                    div()
                        .id("log-reason-detail")
                        .flex()
                        .flex_col()
                        .gap(px(space::SM))
                        .when(reason.len() > 28, |d| d.hover_tip(reason.clone(), t))
                        .child(
                            div()
                                .typo(Type::MICRO)
                                .text_color(rgb(t.dim))
                                .child("结果详情"),
                        )
                        .child(
                            div()
                                .p(px(space::MD))
                                .rounded(px(radius::LG))
                                .bg(rgb(t.canvas))
                                .border_1()
                                .border_color(rgb(t.subtle))
                                .font_family(mono())
                                .typo(Type::CAPTION)
                                .text_color(rgb(if ok { t.text } else { t.danger }))
                                .child(reason),
                        ),
                )
            })
            .when(page.entries.get(log.cursor.selected).is_none(), |col| {
                col.items_center().justify_center().child(
                    div()
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.dim))
                        .child("选择左侧记录查看详情"),
                )
            });

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(table_pane)
            .child(inspector)
    }
}
