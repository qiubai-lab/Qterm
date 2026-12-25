use crate::{dialogs::Dialog, workbench::Workbench};
use chrono::{DateTime, Utc};
use gpui::Context;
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
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    entries: Vec<Entry>,
    next_cursor: Option<Uuid>,
    recording_healthy: bool,
    dropped_events: u64,
}
#[derive(Deserialize)]
struct Source {
    ip: Option<String>,
    browser: Option<String>,
    session: Option<String>,
}
#[derive(Deserialize)]
struct Entry {
    timestamp: i64,
    kind: String,
    success: bool,
    reason: String,
    source: Source,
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
                let mut message = format!("本页 {} 条 · UTC", page.entries.len());
                if !page.recording_healthy || page.dropped_events > 0 {
                    message.push_str(&format!(
                        "\n记录可能不完整，已丢弃 {} 条",
                        page.dropped_events
                    ))
                }
                let mut reset = filter.clone();
                reset.before = None;
                let mut menu = Dialog::new("服务器访问记录")
                    .description(message)
                    .action("search", "筛选与时间范围", move |v, _, _, cx| {
                        v.log_filter(reset, cx)
                    })
                    .action("refresh", "显示最新记录", |v, _, _, cx| {
                        v.access_log(Filter::default(), cx)
                    });
                for row in page.entries {
                    let kind = KINDS
                        .iter()
                        .find(|p| p.0 == row.kind)
                        .map_or(row.kind.as_str(), |p| p.1);
                    let outcome = if row.success { "成功" } else { "失败" };
                    let title = format!("{kind} · {outcome}");
                    let label = format!(
                        "{}   {title}   {}",
                        time(row.timestamp),
                        row.source.ip.as_deref().unwrap_or("—")
                    );
                    let back = filter.clone();
                    menu = menu.action(
                        if row.success {
                            "checkCircle"
                        } else {
                            "alertCircle"
                        },
                        label,
                        move |v, _, _, cx| {
                            let source = row.source;
                            let text = format!(
                                "{} UTC\n来源 · {}\n客户端 · {}\n会话 · {}\n结果 · {}",
                                time(row.timestamp),
                                source.ip.as_deref().unwrap_or("—"),
                                source.browser.as_deref().unwrap_or("—"),
                                source.session.as_deref().unwrap_or("—"),
                                row.reason
                            );
                            let cancel = back.clone();
                            v.show(
                                Dialog::new(title)
                                    .description(text)
                                    .action("back", "返回", move |v, _, _, cx| {
                                        v.access_log(back, cx)
                                    })
                                    .cancel(move |v, _, _, cx| v.access_log(cancel, cx)),
                                cx,
                            )
                        },
                    )
                }
                if let Some(next) = page.next_cursor {
                    let next = Filter {
                        before: Some(next),
                        ..filter
                    };
                    menu = menu.action("forward", "更早的记录", move |v, _, _, cx| {
                        v.access_log(next, cx)
                    });
                }
                v.show(menu.cancel(|v, _, _, cx| v.servers(cx)), cx)
            },
        )
    }
    fn log_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let mut menu = Dialog::new("筛选访问记录")
            .description("UTC 时间使用 YYYY-MM-DD HH:mm:ss，留空表示不限。")
            .field("开始", filter.from.map(time).unwrap_or_default())
            .field("结束", filter.to.map(time).unwrap_or_default());
        for (success, label) in [
            (None, "全部结果"),
            (Some(false), "仅失败"),
            (Some(true), "仅成功"),
        ] {
            menu = menu.action("search", label, move |v, f, _, cx| {
                let (Ok(from), Ok(to)) = (read_time(f[0].value()), read_time(f[1].value())) else {
                    return v.message("时间格式不正确", cx);
                };
                if from.zip(to).is_some_and(|(a, b)| a > b) {
                    return v.message("开始时间应早于结束时间", cx);
                }
                let filter = Filter {
                    from,
                    to,
                    success,
                    ..Default::default()
                };
                let all = filter.clone();
                let mut kinds = Dialog::new("事件类型").action(
                    "history",
                    "全部类型",
                    move |v, _, _, cx| v.access_log(all, cx),
                );
                for &(kind, title) in KINDS {
                    let next = Filter {
                        kind: Some(kind),
                        ..filter.clone()
                    };
                    kinds =
                        kinds.action("history", title, move |v, _, _, cx| v.access_log(next, cx))
                }
                v.show(kinds, cx)
            })
        }
        self.show(menu.cancel(move |v, _, _, cx| v.access_log(filter, cx)), cx)
    }
}
