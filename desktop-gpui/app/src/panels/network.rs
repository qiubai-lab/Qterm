mod view;
use super::{Dialog, Workbench};
use crate::{dialogs::Field, popover::Popover};
use gpui::{ClipboardItem, Context, KeyDownEvent, ScrollHandle};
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
    row: Option<Row>,
    fields: Vec<Field>,
    focus: usize,
    pending: Option<(String, &'static str)>,
    scroll: ScrollHandle,
}

impl Editor {
    pub(crate) fn editing(&self) -> bool {
        self.row.is_some()
    }
}

fn endpoint(host: &str, port: &str) -> String {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

impl Row {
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

    fn input(&self) -> Result<Input, &'static str> {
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

impl Editor {
    fn new(row: Row) -> Self {
        let (listen, target) = row.kind.ports();
        let mut fields = vec![
            Field::new("规则名称", row.name.clone(), false),
            Field::new(&format!("{listen}监听地址"), row.bind.clone(), false),
            Field::new("监听端口", row.port.clone(), false),
        ];
        if row.kind != Kind::Socks {
            fields.push(Field::new(
                &format!("{target}目标地址"),
                row.host.clone(),
                false,
            ));
            fields.push(Field::new("目标端口", row.target.clone(), false));
        }
        Self {
            row: Some(row),
            fields,
            ..Default::default()
        }
    }
    fn draft(&self) -> Option<Row> {
        let mut row = self.row.clone()?;
        row.name = self.fields[0].value().into();
        row.bind = self.fields[1].value().trim().into();
        row.port = self.fields[2].value().into();
        if row.kind != Kind::Socks {
            row.host = self.fields[3].value().into();
            row.target = self.fields[4].value().into();
        }
        row.exposed = !row.bind.eq_ignore_ascii_case("localhost")
            && !row
                .bind
                .parse::<std::net::IpAddr>()
                .is_ok_and(|a| a.is_loopback());
        Some(row)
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
        let saving = matches!(command, Command::Save { .. });
        let changed = saving || matches!(command, Command::Delete(_));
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
                    if saving {
                        t.network_editor = Editor::default();
                    }
                }
            },
        )
    }
    fn rule_form(&mut self, id: String, row: Row, cx: &mut Context<Self>) {
        if let Some(t) = self.env.tools.get_mut(&id)
            && t.running.is_none()
        {
            t.network_editor = Editor::new(row);
            t.error = None;
            self.marked.abandon();
            self.change(super::Action::Focus(id), cx);
            cx.notify()
        }
    }
    fn save_rule(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(t) = self.env.tools.get_mut(id) else {
            return;
        };
        let Some(row) = t.network_editor.draft() else {
            return;
        };
        match row.input() {
            Err(msg) => {
                t.error = Some(msg.into());
                cx.notify()
            }
            Ok(input) => self.network_request(id, Command::Save { input, id: row.id }, cx),
        }
    }
    fn cancel_rule(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(t) = self.env.tools.get_mut(id)
            && t.running.is_none()
        {
            t.network_editor = Editor::default();
            t.error = None;
            self.marked.abandon();
            cx.notify();
        }
    }
    pub(crate) fn network_field(&mut self) -> Option<&mut Field> {
        let id = self.env.active().to_owned();
        let tool = self.env.tools.get_mut(&id)?;
        if tool.running.is_some() {
            return None;
        }
        let ed = &mut tool.network_editor;
        ed.fields.get_mut(ed.focus)
    }
    pub(crate) fn network_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(field) = self.network_field() else {
            return false;
        };
        field.insert(text);
        cx.notify();
        true
    }
    pub(crate) fn network_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let id = self.env.active().to_owned();
        let Some(t) = self.env.tools.get_mut(&id) else {
            return false;
        };
        let ed = &mut t.network_editor;
        if ed.row.is_none() || t.running.is_some() {
            return false;
        }
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        match key {
            "escape" => self.cancel_rule(&id, cx),
            "enter" | "return" => self.save_rule(&id, cx),
            "tab" | "up" | "down" => {
                let len = ed.fields.len();
                ed.focus = (ed.focus
                    + if key == "up" || key == "tab" && m.shift {
                        len - 1
                    } else {
                        1
                    })
                    % len;
                ed.scroll.scroll_to_item(ed.focus + 1);
                self.marked.abandon()
            }
            _ => {
                if !ed.fields[ed.focus].key(key, m, cx) {
                    return false;
                }
            }
        }
        cx.notify();
        true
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
    fn network_menu(&mut self, id: String, row: Row, can_edit: bool, cx: &mut Context<Self>) {
        let access = row.clone();
        let mut menu = Popover::new(self.last_pointer)
            .title(row.name.clone())
            .item("copy", "访问地址…", move |v, _, cx| {
                v.network_access(access, cx)
            });
        if can_edit {
            let edit = row.clone();
            let key = id.clone();
            menu = menu
                .item("edit", "编辑规则", move |v, _, cx| {
                    v.rule_form(key, edit, cx)
                })
                .item("trash", "删除规则…", move |v, _, cx| {
                    v.delete_rule(id, row, cx)
                })
                .danger();
        }
        self.open_popover(menu, cx)
    }

    fn network_access(&mut self, row: Row, cx: &mut Context<Self>) {
        let Some(profile) = self
            .env
            .profiles
            .iter()
            .find(|p| p.id().as_str() == row.profile)
        else {
            return self.message("连接已不可用", cx);
        };
        let address = row.access(profile.host());
        let hint = match row.kind {
            Kind::Remote if row.exposed => "远程监听范围取决于 SSH GatewayPorts 和防火墙设置。",
            Kind::Remote => "请从 SSH 主机访问此回环地址。",
            _ if self.env.remote.is_some() => "本地端点在 Qterm 服务主机上，请在该主机访问。",
            _ if row.exposed => "其他设备可能通过本机网络地址访问该端口。",
            _ => "请在本机访问。",
        };
        self.show(
            Dialog::new(if row.kind == Kind::Socks {
                "SOCKS5 代理地址"
            } else {
                "访问地址"
            })
            .subtitle(row.name)
            .description(format!("启动规则后可用。{hint}"))
            .detail_card(address.clone())
            .footer()
            .primary_action("copy", "复制地址", move |v, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(address));
                v.message("已复制访问地址", cx)
            })
            .action("close", "关闭", |_, _, _, _| {}),
            cx,
        )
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
                .danger_filled_action("trash", "删除", move |v, _, _, cx| {
                    v.network_request(&id, Command::Delete(rule), cx)
                }),
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Editor, Field, Input, Kind, Row};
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
        let mut ed = Editor::new(Row::new(Kind::Socks, "ssh".into()));
        assert_eq!(ed.fields.len(), 3);
        ed.fields[0].insert(" proxy ");
        ed.fields[2] = Field::new("port", "65536".into(), false);
        assert!(ed.draft().unwrap().input().is_err());
        ed.fields[2] = Field::new("port", "9000".into(), false);
        assert!(
            matches!(ed.draft().unwrap().input(),Ok(Input::Socks5{bind_port:9000,name,..}) if name=="proxy")
        );
        let mut row = Row::new(Kind::Local, "ssh".into());
        row.name = "forward".into();
        row.target = "0".into();
        assert!(row.input().is_err());
    }
}
