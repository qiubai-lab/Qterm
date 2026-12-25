//! Network forwarding panel state, modal dialog orchestration, and runtime commands.
pub mod dialogs;
mod rule_dialog;
mod view;
use super::{Dialog, Workbench};
use crate::popover::Popover;
use dialogs::{NetworkAccessState, NetworkDialog, NetworkRuleEditor};
use gpui::{Context, KeyDownEvent};
use qterm_protocol::network::{NetworkRuleDto as Rule, NetworkRuleInputDto as Input};
use qterm_runtime::tools::network::Command;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Local,
    Remote,
    Socks,
}

impl Kind {
    pub(crate) fn name(self) -> &'static str {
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
pub(crate) struct Row {
    pub(crate) kind: Kind,
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    pub(crate) profile: String,
    pub(crate) bind: String,
    pub(crate) port: String,
    pub(crate) host: String,
    pub(crate) target: String,
    pub(crate) exposed: bool,
}

impl Row {
    pub(crate) fn new(kind: Kind, profile: String) -> Self {
        Self {
            kind,
            id: None,
            name: String::new(),
            profile,
            bind: "127.0.0.1".into(),
            port: if kind == Kind::Socks { "1080" } else { "8080" }.into(),
            host: "localhost".into(),
            target: "80".into(),
            exposed: false,
        }
    }

    fn route(&self) -> String {
        let (from, to) = self.kind.ports();
        let address = format!("{from} {}", endpoint(&self.bind, &self.port));
        if self.kind == Kind::Socks {
            format!("{address}  →  SOCKS5")
        } else {
            format!("{address}  →  {to} {}", endpoint(&self.host, &self.target))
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

#[derive(Default)]
pub struct Editor {
    pending: Option<(String, &'static str)>,
    pub(super) scroll: gpui::ScrollHandle,
    pub(crate) scroll_reveal: crate::ui::ScrollReveal,
}

impl Editor {
    pub(crate) fn editing(&self) -> bool {
        false
    }
}

pub(crate) fn endpoint(host: &str, port: &str) -> String {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

impl Row {
    #[cfg(test)]
    fn access(&self, ssh_host: &str) -> String {
        let host = match self.bind.as_str() {
            "0.0.0.0" | "::" if self.kind == Kind::Remote => ssh_host,
            "0.0.0.0" => "127.0.0.1",
            "::" => "::1",
            other => other,
        };
        let address = endpoint(host, &self.port);
        if self.kind == Kind::Socks {
            format!("socks5://{address}")
        } else {
            address
        }
    }

    pub(crate) fn input(&self) -> Result<Input, &'static str> {
        let profile_id = self.profile.clone();
        let name = self.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return Err("请输入 1–80 个字符的规则名称");
        }
        let port = |s: &str| {
            s.trim()
                .parse::<u16>()
                .ok()
                .filter(|p| *p > 0)
                .map(u32::from)
                .ok_or("端口须为 1–65535 的整数")
        };
        let bind_host = self.bind.trim().to_owned();
        let bind_port = port(&self.port)?;
        let input = if self.kind == Kind::Socks {
            Input::Socks5 {
                profile_id,
                name,
                bind_host,
                bind_port,
            }
        } else {
            let target_host = self.host.trim().to_owned();
            let target_port = port(&self.target)?;
            if self.kind == Kind::Remote {
                Input::Remote {
                    profile_id,
                    name,
                    bind_host,
                    bind_port,
                    target_host,
                    target_port,
                }
            } else {
                Input::Local {
                    profile_id,
                    name,
                    bind_host,
                    bind_port,
                    target_host,
                    target_port,
                }
            }
        };
        qterm_core::application::network_service::NetworkRuleInput::try_from(input.clone())
            .map_err(|_| "请检查监听地址和目标地址，地址内不能有空格")?;
        Ok(input)
    }
}

impl Workbench {
    pub(super) fn network_request(&mut self, id: &str, command: Command, cx: &mut Context<Self>) {
        let Some(tool) = self.env.tools.get_mut(id) else {
            return;
        };
        if tool.running.is_some() {
            return;
        }
        let changed = matches!(command, Command::Save { .. } | Command::Delete(_));
        tool.network_editor.pending = match &command {
            Command::Start(rule) => Some((rule.clone(), "启动中…")),
            Command::Stop(rule) => Some((rule.clone(), "停止中…")),
            _ => None,
        };
        self.perform(
            id,
            cx,
            move |e| async move { e.network(command).await },
            move |env, id, rules| {
                if changed {
                    let profile =
                        super::model::lookup(&env.doc, id).and_then(|n| super::binding(n).0);
                    for (other, t) in &mut env.tools {
                        if other != id
                            && let Some(list) = &mut t.network
                            && super::model::lookup(&env.doc, other)
                                .and_then(|n| super::binding(n).0)
                                == profile
                        {
                            list.rows = rules.rows.clone();
                        }
                    }
                }
                if let Some(t) = env.tools.get_mut(id) {
                    t.network = Some(rules);
                    t.network_editor.pending = None;
                }
            },
        )
    }

    pub(crate) fn open_network_rule_dialog(
        &mut self,
        block_id: String,
        row: Row,
        can_go_back: bool,
        cx: &mut Context<Self>,
    ) {
        let title = if row.id.is_some() {
            "编辑网络规则"
        } else {
            "创建网络规则"
        };
        let editor = NetworkRuleEditor::new(block_id, row, can_go_back);
        self.show(
            Dialog::new(title).network_dialog(NetworkDialog::EditRule(Box::new(editor))),
            cx,
        );
    }

    pub(crate) fn submit_network_rule_dialog(&mut self, cx: &mut Context<Self>) {
        let parsed = {
            let Some(NetworkDialog::EditRule(ed)) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.network_dialog.as_mut())
            else {
                return;
            };
            let draft = ed.draft();
            match draft.input() {
                Ok(input) => Ok((ed.block_id.clone(), draft.id, input)),
                Err(msg) => {
                    ed.validation = Some(msg.to_owned());
                    Err(())
                }
            }
        };
        match parsed {
            Ok((block_id, id, input)) => {
                self.close_top_dialog(cx);
                self.network_request(&block_id, Command::Save { input, id }, cx);
            }
            Err(()) => cx.notify(),
        }
    }

    pub(crate) fn network_text(&mut self, _text: &str, _cx: &mut Context<Self>) -> bool {
        false
    }

    pub(crate) fn network_key(&mut self, _e: &KeyDownEvent, _cx: &mut Context<Self>) -> bool {
        false
    }

    pub(crate) fn new_rule(&mut self, id: String, profile: String, cx: &mut Context<Self>) {
        self.show(
            Dialog::new("选择网络模式").network_dialog(NetworkDialog::ChooseType {
                block_id: id,
                profile_id: profile,
            }),
            cx,
        );
    }

    fn network_menu(&mut self, id: String, row: Row, can_edit: bool, cx: &mut Context<Self>) {
        let access = row.clone();
        let active = !can_edit;
        let mut menu = Popover::new(self.last_pointer).width(160.).item(
            "copy",
            "访问地址…",
            move |v, _, cx| v.network_access(access, active, cx),
        );
        if can_edit {
            let edit = row.clone();
            let key = id.clone();
            menu = menu
                .item("edit", "编辑规则", move |v, _, cx| {
                    v.open_network_rule_dialog(key, edit, false, cx)
                })
                .item("trash", "删除规则", move |v, _, cx| {
                    v.delete_rule(id, row, cx)
                })
                .divider()
                .danger();
        }
        self.open_popover(menu, cx)
    }

    fn network_access(&mut self, row: Row, running: bool, cx: &mut Context<Self>) {
        let ssh_host = self
            .env
            .profiles
            .iter()
            .find(|p| p.id().as_str() == row.profile)
            .map(|p| p.host().to_owned())
            .unwrap_or_else(|| row.bind.clone());
        let title = format!("访问 {}", row.name);
        self.show(
            Dialog::new(title).network_dialog(NetworkDialog::Access(Box::new(
                NetworkAccessState {
                    rule: row,
                    ssh_host,
                    running,
                    status_message: None,
                },
            ))),
            cx,
        )
    }

    fn toggle_rule(&mut self, id: String, row: Row, running: bool, cx: &mut Context<Self>) {
        let Some(rule) = row.id.clone() else { return };
        if running {
            return self.network_request(&id, Command::Stop(rule), cx);
        }
        if !row.exposed {
            return self.network_request(&id, Command::Start(rule), cx);
        }
        let host = if row.kind == Kind::Remote {
            "SSH 目标主机".into()
        } else {
            self.env.title()
        };
        self.show(
            Dialog::new(format!("启动 {}？", row.name))
                .subtitle(format!("监听位置 · {host}"))
                .description(format!(
                    "{}\n此地址可能允许其他设备访问该端口，请核对监听范围和防火墙策略。",
                    row.route()
                ))
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .primary_action("connect", "确认启动", move |v, _, _, cx| {
                    v.network_request(&id, Command::Start(rule), cx)
                }),
            cx,
        )
    }

    fn delete_rule(&mut self, id: String, row: Row, cx: &mut Context<Self>) {
        let Some(rule) = row.id else { return };
        self.show(
            Dialog::new("删除网络规则？")
                .subtitle("将移除持久化配置")
                .description(format!(
                    "将删除“{}”。此操作无法撤销，但不会删除连接配置。",
                    row.name
                ))
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .danger_filled_action("trash", "删除规则", move |v, _, _, cx| {
                    v.network_request(&id, Command::Delete(rule), cx)
                }),
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Input, Kind, NetworkRuleEditor, Row};
    use crate::dialogs::Field;
    #[test]
    fn accessible_endpoints_respect_listener_side_and_ipv6() {
        let mut row = Row::new(Kind::Socks, "ssh".into());
        row.bind = "::".into();
        assert_eq!(row.access("example.org"), "socks5://[::1]:1080");
        row.kind = Kind::Remote;
        assert_eq!(row.access("example.org"), "example.org:1080");
        row.bind = "::1".into();
        assert_eq!(row.access("example.org"), "[::1]:1080");
        row.bind = "0.0.0.0".into();
        row.kind = Kind::Local;
        assert_eq!(row.access("example.org"), "127.0.0.1:1080");
    }

    #[test]
    fn invalid_drafts_are_retained_and_socks_has_no_target() {
        let mut ed =
            NetworkRuleEditor::new("blk".into(), Row::new(Kind::Socks, "ssh".into()), true);
        assert_eq!(ed.fields.len(), 3);
        ed.fields[0].insert(" proxy ");
        ed.fields[2] = Field::new("port", "65536".into(), false);
        assert!(ed.draft().input().is_err());
        ed.fields[2] = Field::new("port", "9000".into(), false);
        assert!(
            matches!(ed.draft().input(), Ok(Input::Socks5{bind_port:9000,name,..}) if name=="proxy")
        );
        let mut row = Row::new(Kind::Local, "ssh".into());
        row.name = "forward".into();
        row.target = "0".into();
        assert!(row.input().is_err());
    }
}
