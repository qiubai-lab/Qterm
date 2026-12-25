use super::{Dialog, Workbench};
use crate::ui::{icon, tool};
use gpui::{prelude::*, *};
use qterm_protocol::network::{NetworkRuleDto as Rule, NetworkRuleInputDto as Input};
use qterm_runtime::tools::network::Command;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Local,
    Remote,
    Socks,
}
impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Local => "本地转发",
            Self::Remote => "远程转发",
            Self::Socks => "SOCKS5",
        }
    }
    fn ports(self) -> (&'static str, &'static str) {
        if self == Self::Remote {
            ("SSH 端", "客户端")
        } else {
            ("客户端", "SSH 端")
        }
    }
}

#[derive(Clone)]
struct Row {
    kind: Kind,
    id: Option<String>,
    name: String,
    profile: String,
    bind: String,
    port: String,
    host: String,
    target: String,
    exposed: bool,
}
impl Row {
    fn new(kind: Kind, profile: String) -> Self {
        Self {
            kind,
            id: None,
            name: String::new(),
            profile,
            bind: "127.0.0.1".into(),
            port: String::new(),
            host: "127.0.0.1".into(),
            target: String::new(),
            exposed: false,
        }
    }
    fn route(&self) -> String {
        let address = format!("{}:{}", self.bind, self.port);
        if self.kind == Kind::Socks {
            format!("{address}  →  SOCKS5")
        } else {
            format!("{address}  →  {}:{}", self.host, self.target)
        }
    }
}
impl From<&Rule> for Row {
    fn from(rule: &Rule) -> Self {
        let (kind, host, target) = match rule {
            Rule::Local {
                target_host,
                target_port,
                ..
            } => (Kind::Local, target_host.clone(), target_port.to_string()),
            Rule::Remote {
                target_host,
                target_port,
                ..
            } => (Kind::Remote, target_host.clone(), target_port.to_string()),
            Rule::Socks5 { .. } => (Kind::Socks, String::new(), String::new()),
        };
        match rule {
            Rule::Local {
                id,
                name,
                profile_id,
                bind_host,
                bind_port,
                exposed,
                ..
            }
            | Rule::Remote {
                id,
                name,
                profile_id,
                bind_host,
                bind_port,
                exposed,
                ..
            }
            | Rule::Socks5 {
                id,
                name,
                profile_id,
                bind_host,
                bind_port,
                exposed,
            } => Self {
                kind,
                id: Some(id.clone()),
                profile: profile_id.clone(),
                name: name.clone(),
                bind: bind_host.clone(),
                port: bind_port.to_string(),
                host,
                target,
                exposed: *exposed,
            },
        }
    }
}
impl Workbench {
    pub(super) fn network_request(&mut self, id: &str, command: Command, cx: &mut Context<Self>) {
        self.perform(
            id,
            cx,
            move |e| async move { e.network(command).await },
            |env, id, rules| {
                if let Some(t) = env.tools.get_mut(id) {
                    t.network = Some(rules)
                }
            },
        )
    }
    fn new_rule(&mut self, id: String, profile: String, cx: &mut Context<Self>) {
        let mut dialog = Dialog::new("新建网络规则").description(if self.env.remote.is_some() {
            "客户端是当前 Qterm 服务器。客户端监听的端口位于服务器上。"
        } else {
            "客户端是这台电脑。已保存的规则需要手动启动。"
        });
        for kind in [Kind::Local, Kind::Remote, Kind::Socks] {
            let key = id.clone();
            let row = Row::new(kind, profile.clone());
            dialog = dialog.action("network", kind.name(), move |v, _, _, cx| {
                v.rule_form(key, row, cx)
            });
        }
        self.show(dialog, cx)
    }
    fn rule_form(&mut self, id: String, row: Row, cx: &mut Context<Self>) {
        let (listen, target) = row.kind.ports();
        let mut dialog = Dialog::new(row.kind.name())
            .field("名称", row.name)
            .field(&format!("{listen}监听地址"), row.bind)
            .field("监听端口", row.port);
        if row.kind != Kind::Socks {
            dialog = dialog
                .field(&format!("{target}目标地址"), row.host)
                .field("目标端口", row.target)
        }
        self.show(
            dialog.action("save", "保存规则", move |v, f, _, cx| {
                let profile_id = row.profile;
                let name = f[0].take();
                let bind_host = f[1].take();
                let bind_port = f[2].value().parse().unwrap_or(0);
                let input = match row.kind {
                    Kind::Socks => Input::Socks5 {
                        profile_id,
                        name,
                        bind_host,
                        bind_port,
                    },
                    Kind::Local => Input::Local {
                        profile_id,
                        name,
                        bind_host,
                        bind_port,
                        target_host: f[3].take(),
                        target_port: f[4].value().parse().unwrap_or(0),
                    },
                    Kind::Remote => Input::Remote {
                        profile_id,
                        name,
                        bind_host,
                        bind_port,
                        target_host: f[3].take(),
                        target_port: f[4].value().parse().unwrap_or(0),
                    },
                };
                v.network_request(&id, Command::Save { input, id: row.id }, cx)
            }),
            cx,
        );
    }
    fn toggle_rule(&mut self, id: String, row: Row, running: bool, cx: &mut Context<Self>) {
        let Some(rule) = row.id.clone() else { return };
        if running {
            return self.network_request(&id, Command::Stop(rule), cx);
        }
        let host = if row.kind == Kind::Remote {
            "SSH 目标主机".into()
        } else {
            self.env.title()
        };
        let warning = if row.exposed {
            "\n此地址可能允许其他设备访问该端口，请核对监听范围。"
        } else {
            ""
        };
        self.show(
            Dialog::new(format!("启动 {}？", row.name))
                .description(format!("监听位置 · {host}\n{}{warning}", row.route()))
                .action("close", "取消", |_, _, _, _| {})
                .action("connect", "确认启动", move |v, _, _, cx| {
                    v.network_request(&id, Command::Start(rule), cx)
                }),
            cx,
        )
    }
    fn delete_rule(&mut self, id: String, row: Row, cx: &mut Context<Self>) {
        let Some(rule) = row.id else { return };
        self.show(
            Dialog::new(format!("删除规则「{}」？", row.name))
                .action("close", "取消", |_, _, _, _| {})
                .action("trash", "删除", move |v, _, _, cx| {
                    v.network_request(&id, Command::Delete(rule), cx)
                }),
            cx,
        )
    }
    pub(super) fn network_view(
        &self,
        id: &str,
        profile: &Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let key = id.to_owned();
        let mut body = div()
            .id(SharedString::from(format!("network-{id}")))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .text_size(px(12.));
        let Some(profile) = profile.clone() else {
            return body
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_3()
                        .pt_8()
                        .child(icon("network", 26., t.muted))
                        .child("使用 SSH 连接建立端口转发")
                        .child(
                            tool(format!("{id}-select"), "connect", "选择连接", t, true).on_click(
                                cx.listener(move |v, _, _, cx| v.tool_target(key.clone(), cx)),
                            ),
                        ),
                )
                .into_any_element();
        };
        let rules = self.env.tools[id].network.as_ref();
        let count = rules.map_or(0, |r| r.running.len());
        body = body.child(
            div()
                .flex()
                .items_center()
                .p_1()
                .pl_3()
                .border_b_1()
                .border_color(rgb(t.border))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_color(rgb(t.muted))
                        .child(format!("{count} 条运行中")),
                )
                .child(
                    tool(format!("{id}-new"), "plus", "新建规则", t, true).on_click(
                        cx.listener(move |v, _, _, cx| {
                            v.new_rule(key.clone(), profile.clone(), cx)
                        }),
                    ),
                ),
        );
        let Some(rules) = rules else {
            return body.into_any_element();
        };
        if rules.rows.is_empty() {
            body = body.child(
                div()
                    .p_3()
                    .text_color(rgb(t.muted))
                    .child("还没有转发规则。可添加本地转发、远程转发或 SOCKS5。"),
            )
        }
        for rule in &rules.rows {
            let row = Row::from(rule);
            let rule_id = row.id.as_ref().unwrap();
            let running = rules.running.contains(rule_id);
            let (tag, label) = if running {
                ("disconnect", "停止")
            } else {
                ("connect", "启动")
            };
            let key = id.to_owned();
            let start = row.clone();
            let mut bar = div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().flex_1().min_w_0().truncate().child(row.name.clone()))
                .child(
                    tool(format!("{id}-{rule_id}-toggle"), tag, label, t, running).on_click(
                        cx.listener(move |v, _, _, cx| {
                            v.toggle_rule(key.clone(), start.clone(), running, cx)
                        }),
                    ),
                );
            if !running {
                let edit = row.clone();
                let del = row.clone();
                let key = id.to_owned();
                let key2 = key.clone();
                bar = bar
                    .child(
                        tool(format!("{id}-{rule_id}-edit"), "edit", "", t, false).on_click(
                            cx.listener(move |v, _, _, cx| {
                                v.rule_form(key.clone(), edit.clone(), cx)
                            }),
                        ),
                    )
                    .child(
                        tool(format!("{id}-{rule_id}-delete"), "trash", "", t, false).on_click(
                            cx.listener(move |v, _, _, cx| {
                                v.delete_rule(key2.clone(), del.clone(), cx)
                            }),
                        ),
                    );
            }
            body = body.child(
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .child(bar)
                    .child(
                        div()
                            .truncate()
                            .text_color(rgb(if row.exposed { t.danger } else { t.muted }))
                            .child(format!(
                                "{}  ·  {}{}",
                                row.kind.name(),
                                row.route(),
                                if row.exposed {
                                    "  ·  对外监听"
                                } else {
                                    ""
                                }
                            )),
                    ),
            );
        }
        body.into_any_element()
    }
}
