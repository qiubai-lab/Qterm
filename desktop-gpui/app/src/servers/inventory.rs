use crate::{
    dialogs::Dialog,
    panels::matches_retained,
    terminal::Pane,
    workbench::Workbench,
    workspace::model::{self, Action},
};
use gpui::Context;
use qterm_client::Retained;

impl Workbench {
    pub fn session_inventory(&mut self, cx: &mut Context<Self>) {
        self.api(
            cx,
            |c| Box::pin(async move { c.sessions().await }),
            |v, rows, cx| {
                let mut menu = Dialog::new("保留会话").description(if rows.is_empty() {
                    "服务器上没有保留会话。"
                } else {
                    "网络中断或断开环境会保留会话。结束会话将停止对应进程或转发。"
                });
                for item in rows {
                    let kind = match item.kind.as_str() {
                        "local" => "服务器终端",
                        "terminal" => "SSH 终端",
                        "network" => "端口转发",
                        "git" => "Git",
                        "files" => "文件",
                        _ => "未知用途",
                    };
                    let host = item
                        .profile_id
                        .as_ref()
                        .map_or_else(|| v.env.title(), |_| v.env.label(&item.profile_id));
                    let title = format!("{kind}  ·  {host}");
                    let state = match item.status.as_str() {
                        "connected" => "运行中",
                        "closed" => "已结束",
                        "failed" => "失败",
                        "connecting" => "连接中",
                        s => s,
                    };
                    let linked = item
                        .runtime_key
                        .as_deref()
                        .and_then(|k| model::lookup(&v.env.doc, k))
                        .is_some_and(|node| matches_retained(node, &item));
                    let label = format!(
                        "{title}    {state}{}",
                        if linked { "" } else { " · 无匹配面板" }
                    );
                    menu = menu.action("terminal", label, move |v, _, _, cx| {
                        v.retained_actions(title, item, cx)
                    })
                }
                v.show(
                    menu.action("refresh", "刷新", |v, _, _, cx| v.session_inventory(cx))
                        .cancel(|v, _, _, cx| v.servers(cx)),
                    cx,
                )
            },
        )
    }
    fn retained_actions(&mut self, title: String, item: Retained, cx: &mut Context<Self>) {
        let mut dialog = Dialog::new(title).description(format!(
            "{} × {}    {}",
            item.columns,
            item.rows,
            item.cwd.as_deref().unwrap_or("")
        ));
        if let Some(key) = item.runtime_key.clone()
            && let Some(tab) = self.env.doc.workspaces.iter().find(|tab| {
                model::all(&tab.layout)
                    .iter()
                    .any(|node| model::key(node) == key && matches_retained(node, &item))
            })
        {
            let tab_id = tab.id.clone();
            let attaching = item.clone();
            dialog = dialog.action(
                "workspace",
                format!("定位到「{}」", tab.name),
                move |v, _, _, cx| {
                    if let Some(active) = v.env.panes.get(&key).and_then(|p| p.session.as_ref()) {
                        if active.status().session_id.as_ref() != Some(&attaching.session_id) {
                            return v.message("面板已连接其他会话，请刷新清单", cx);
                        }
                    } else if !v.env.panes.get(&key).is_some_and(|p| p.stopping) {
                        v.env.panes.remove(&key);
                        if let Some(r) = &mut v.env.remote {
                            r.inventory.insert(key.clone(), attaching);
                        }
                    }
                    v.change(Action::Switch(tab_id), cx);
                    v.change(Action::Focus(key), cx);
                },
            )
        }
        self.show(
            dialog
                .action("disconnect", "结束会话…", move |v, _, _, cx| {
                    v.show(
                        Dialog::new("确认结束服务端会话？")
                            .description("对应终端进程或转发将停止，面板不会自动重启。")
                            .footer()
                            .action("close", "取消", |_, _, _, _| {})
                            .danger_filled_action(
                                "disconnect",
                                "结束会话",
                                move |v, _, _, cx| v.stop_retained(item, cx),
                            ),
                        cx,
                    )
                })
                .cancel(|v, _, _, cx| v.session_inventory(cx)),
            cx,
        )
    }
    fn stop_retained(&mut self, item: Retained, cx: &mut Context<Self>) {
        let key = item.runtime_key;
        if key
            .as_ref()
            .and_then(|key| self.env.tools.get(key))
            .is_some_and(|t| t.files.dirty() || t.files.unsent() || t.files.ticket.is_some())
        {
            return self.message("请先处理文件修改、草稿和传输任务", cx);
        }
        let id = item.session_id;
        let stop = id.clone();
        self.api(
            cx,
            move |c| Box::pin(async move { c.stop(&stop).await }),
            move |v, _, cx| {
                if let Some(r) = v.env.remote.as_mut() {
                    r.inventory.retain(|_, s| s.session_id != id)
                }
                if let Some(key) = key
                    && v.env
                        .panes
                        .get(&key)
                        .and_then(|p| p.session.as_ref())
                        .is_some_and(|s| s.status().session_id.as_ref() == Some(&id))
                {
                    v.env.panes.insert(
                        key,
                        Pane {
                            error: Some("已结束服务端会话".into()),
                            ..Default::default()
                        },
                    );
                }
                v.session_inventory(cx)
            },
        )
    }
}
