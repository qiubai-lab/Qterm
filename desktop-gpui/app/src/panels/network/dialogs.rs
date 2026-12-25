//! Tauri-faithful Network modal dialogs: NetworkRuleTypeDialog & NetworkAccessDialog
//! (`src/network/NetworkRuleTypeDialog.tsx` and `NetworkAccessDialog.tsx`).
use super::{Kind, Row, endpoint};
use crate::{
    dialogs::{Dialog, Field},
    theme::mono,
    ui::{icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use std::time::Duration;

pub enum NetworkDialog {
    ChooseType {
        block_id: String,
        profile_id: String,
    },
    EditRule(Box<NetworkRuleEditor>),
    Access(Box<NetworkAccessState>),
}

pub struct NetworkRuleEditor {
    pub block_id: String,
    pub row: Row,
    pub fields: Vec<Field>,
    pub active_field: usize,
    pub can_go_back: bool,
    pub validation: Option<String>,
}

impl NetworkRuleEditor {
    pub fn new(block_id: String, row: Row, can_go_back: bool) -> Self {
        let mut fields = vec![
            Field::new("名称", row.name.clone(), false).required(),
            Field::new("监听地址", row.bind.clone(), false).required(),
            Field::new("监听端口", row.port.clone(), false).required(),
        ];
        if row.kind != Kind::Socks {
            fields.push(Field::new("目标地址", row.host.clone(), false).required());
            fields.push(Field::new("目标端口", row.target.clone(), false).required());
        }
        Self {
            block_id,
            row,
            fields,
            active_field: 0,
            can_go_back,
            validation: None,
        }
    }

    pub fn draft(&self) -> Row {
        let mut row = self.row.clone();
        row.name = self.fields[0].value().to_owned();
        row.bind = self.fields[1].value().trim().to_owned();
        row.port = self.fields[2].value().trim().to_owned();
        if row.kind != Kind::Socks {
            row.host = self.fields[3].value().trim().to_owned();
            row.target = self.fields[4].value().trim().to_owned();
        }
        row.exposed = !is_loopback(&row.bind);
        row
    }

    pub fn current_field_mut(&mut self) -> Option<&mut Field> {
        self.fields.get_mut(self.active_field)
    }

    pub fn cycle_field(&mut self, reverse: bool) {
        let len = self.fields.len();
        if len == 0 {
            return;
        }
        self.active_field = if reverse {
            (self.active_field + len - 1) % len
        } else {
            (self.active_field + 1) % len
        };
    }
}

pub struct NetworkAccessState {
    pub rule: Row,
    pub ssh_host: String,
    pub running: bool,
    pub status_message: Option<(String, bool)>,
}

impl NetworkAccessState {
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let host = match self.rule.bind.as_str() {
            "0.0.0.0" | "::" if self.rule.kind == Kind::Remote => self.ssh_host.as_str(),
            "0.0.0.0" => "127.0.0.1",
            "::" => "::1",
            other => other,
        };
        let addr = endpoint(host, &self.rule.port);
        match self.rule.kind {
            Kind::Socks => vec![
                ("SOCKS5 代理地址", format!("socks5://{addr}")),
                ("主机与端口", addr),
            ],
            Kind::Local | Kind::Remote => vec![("访问地址", addr)],
        }
    }
}

impl NetworkDialog {
    pub fn current_field_mut(&mut self) -> Option<&mut Field> {
        match self {
            Self::EditRule(ed) => ed.current_field_mut(),
            _ => None,
        }
    }
}

fn is_loopback(host: &str) -> bool {
    let v = host.trim().to_ascii_lowercase();
    v == "localhost"
        || v == "127.0.0.1"
        || v == "::1"
        || v.starts_with("127.")
        || v.parse::<std::net::IpAddr>().is_ok_and(|a| a.is_loopback())
}

pub(super) fn rule_type_title(kind: Kind) -> &'static str {
    match kind {
        Kind::Socks => "SOCKS5 动态代理",
        Kind::Local => "本地端口转发",
        Kind::Remote => "远程端口转发",
    }
}

impl Workbench {
    pub(crate) fn network_dialog_view(
        &self,
        d: &Dialog,
        nd: &NetworkDialog,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match nd {
            NetworkDialog::ChooseType {
                block_id,
                profile_id,
            } => self.network_type_dialog_view(block_id, profile_id, cx),
            NetworkDialog::EditRule(ed) => self.network_rule_dialog_view(d, ed, a11y, cx),
            NetworkDialog::Access(state) => self.network_access_dialog_view(state, cx),
        }
    }

    fn network_type_dialog_view(
        &self,
        block_id: &str,
        profile_id: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let options = [
            (
                Kind::Socks,
                "SOCKS5",
                "SOCKS5 动态代理",
                ("computer", "本地"),
                ("server", "服务器网络"),
                "在本地启动 SOCKS5 代理。浏览器或应用连接后，会通过服务器访问网站或内网服务。",
            ),
            (
                Kind::Local,
                "LOCAL",
                "本地端口转发",
                ("computer", "本地"),
                ("server", "服务器"),
                "在本地开放端口。连接后，流量会通过服务器转发到服务器能够访问的目标服务。",
            ),
            (
                Kind::Remote,
                "REMOTE",
                "远程端口转发",
                ("server", "服务器"),
                ("computer", "本地"),
                "在服务器开放端口。连接后，流量会通过 SSH 转发到本地能够访问的目标服务。",
            ),
        ];

        let mut grid = div().flex().gap(px(9.)).p(px(16.));
        for (idx, (kind, badge_text, title, (src_icon, src_label), (dst_icon, dst_label), desc)) in
            options.into_iter().enumerate()
        {
            let bid = block_id.to_owned();
            let pid = profile_id.to_owned();
            grid = grid.child(
                div()
                    .id(("net-type-opt", idx))
                    .role(Role::Button)
                    .flex_1()
                    .min_w_0()
                    .min_h(px(164.))
                    .p(px(14.))
                    .rounded(px(8.))
                    .bg(rgb(t.panel_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.accent)))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .size(px(32.))
                            .rounded(px(7.))
                            .bg(rgb(t.accent_bg))
                            .border_1()
                            .border_color(rgb(t.group_heading_border()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("network", 18., t.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .child(
                                div()
                                    .font_family(mono())
                                    .text_size(px(9.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(t.dim))
                                    .child(badge_text),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text_strong))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .text_size(px(9.))
                                    .text_color(rgb(t.muted))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.))
                                            .child(icon(src_icon, 12., t.muted))
                                            .child(src_label),
                                    )
                                    .child(div().text_color(rgb(t.dim)).child("→"))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.))
                                            .child(icon(dst_icon, 12., t.muted))
                                            .child(dst_label),
                                    ),
                            )
                            .child(
                                div()
                                    .mt(px(2.))
                                    .text_size(px(9.))
                                    .line_height(px(14.))
                                    .text_color(rgb(t.dim))
                                    .child(desc),
                            ),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.dialogs.pop();
                        v.open_network_rule_dialog(
                            bid.clone(),
                            Row::new(kind, pid.clone()),
                            true,
                            cx,
                        );
                    })),
            );
        }

        let panel = self
            .network_modal_shell(
                "选择网络模式",
                "选择用途后，再填写监听端口和目标地址",
                None,
                660.,
                cx,
            )
            .child(grid);

        self.modal_backdrop("net-type-in", panel)
    }

    fn network_access_dialog_view(
        &self,
        state: &NetworkAccessState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let is_socks = state.rule.kind == Kind::Socks;
        let is_remote = state.rule.kind == Kind::Remote;
        let subtitle = if self.env.remote.is_some() {
            "端点位于服务主机或 SSH 远端；容器端口需按部署配置映射"
        } else if is_socks {
            "复制代理地址供浏览器或命令行工具使用"
        } else {
            "复制转发端点，或手动选择地址"
        };
        let desc = match state.rule.kind {
            Kind::Remote if state.rule.exposed => {
                "远程监听范围取决于 SSH GatewayPorts 和服务器防火墙策略。"
            }
            Kind::Remote => "请从 SSH 目标主机本地访问以下回环地址。",
            Kind::Socks => "启动后可将应用或浏览器的 SOCKS5 代理指向下方地址。",
            Kind::Local if self.env.remote.is_some() => {
                "本地端点运行在当前 Qterm 服务主机上，请在该主机访问。"
            }
            Kind::Local if state.rule.exposed => {
                "监听地址面向外部网卡，其他设备可能通过局域网访问。"
            }
            Kind::Local => "启动后可在本机浏览器或客户端访问以下转发地址。",
        };

        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .px(px(18.))
            .py(px(14.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .p(px(9.))
                    .rounded(px(7.))
                    .bg(rgb(t.panel_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .child(icon(
                        if is_remote { "server" } else { "computer" },
                        14.,
                        t.accent,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .text_color(rgb(t.muted))
                            .child(desc),
                    ),
            );

        for (i, (label, value)) in state.fields().into_iter().enumerate() {
            let copy_label = label.to_owned();
            let copy_val = value.clone();
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.dim))
                            .child(label),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(32.))
                                    .px(px(10.))
                                    .rounded(px(6.))
                                    .bg(rgb(t.control_bg()))
                                    .border_1()
                                    .border_color(rgb(t.border))
                                    .flex()
                                    .items_center()
                                    .font_family(mono())
                                    .text_size(px(11.))
                                    .text_color(rgb(t.text_strong))
                                    .truncate()
                                    .child(value),
                            )
                            .child(
                                div()
                                    .id(("net-access-copy", i))
                                    .role(Role::Button)
                                    .aria_label(format!("复制{copy_label}"))
                                    .size(px(32.))
                                    .flex_shrink_0()
                                    .rounded(px(6.))
                                    .bg(rgb(t.control_bg()))
                                    .border_1()
                                    .border_color(rgb(t.border))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.accent)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon("copy", 13., t.text))
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_val.clone(),
                                        ));
                                        if let Some(NetworkDialog::Access(s)) = v
                                            .dialogs
                                            .last_mut()
                                            .and_then(|d| d.network_dialog.as_mut())
                                        {
                                            s.status_message =
                                                Some((format!("{copy_label}已复制"), false));
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }

        if state.rule.exposed {
            content = content.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(7.))
                    .p(px(8.))
                    .rounded(px(6.))
                    .bg(rgb(t.warning_bg))
                    .border_1()
                    .border_color(rgb(t.warning))
                    .text_size(px(9.))
                    .line_height(px(14.))
                    .text_color(rgb(t.warning))
                    .child(icon("network", 13., t.warning))
                    .child("当前规则监听非回环地址，请核对局域网与防火墙访问策略。"),
            );
        }

        let (foot_text, foot_is_status, foot_is_err) =
            if let Some((msg, err)) = &state.status_message {
                (msg.clone(), true, *err)
            } else if !state.running {
                (
                    "规则当前已停止，请先在网络管理中打开开关启动实例。".to_owned(),
                    false,
                    false,
                )
            } else if is_socks {
                (
                    "停止 SOCKS5 实例后，使用该代理的应用将无法继续访问网络。".to_owned(),
                    false,
                    false,
                )
            } else {
                (
                    "实例正在运行，可直接复制上方地址使用。".to_owned(),
                    false,
                    false,
                )
            };

        content = content.child(
            div()
                .mt(px(2.))
                .min_h(px(30.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(6.))
                .bg(rgb(if foot_is_err {
                    t.danger_bg
                } else if foot_is_status {
                    t.accent_bg
                } else {
                    t.panel_bg()
                }))
                .border_1()
                .border_color(rgb(if foot_is_err {
                    t.danger
                } else if foot_is_status {
                    t.group_heading_border()
                } else {
                    t.border
                }))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .text_size(px(9.))
                .text_color(rgb(if foot_is_err {
                    t.danger
                } else if foot_is_status {
                    t.accent
                } else {
                    t.muted
                }))
                .child(icon(
                    if foot_is_status {
                        "checkCircle"
                    } else {
                        "network"
                    },
                    12.,
                    if foot_is_err { t.danger } else { t.accent },
                ))
                .child(foot_text),
        );

        let panel = self
            .network_modal_shell(
                &format!("访问 {}", state.rule.name),
                subtitle,
                is_socks.then_some("实验性"),
                500.,
                cx,
            )
            .child(content);

        self.modal_backdrop("net-access-in", panel)
    }

    pub(super) fn network_modal_shell(
        &self,
        title: &str,
        subtitle: &str,
        tag: Option<&'static str>,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme();
        let mut right = div().flex().items_center().gap(px(6.));
        if let Some(tag) = tag {
            right = right.child(
                div()
                    .px(px(7.))
                    .py(px(2.))
                    .rounded_full()
                    .bg(rgb(t.warning_bg))
                    .border_1()
                    .border_color(rgb(t.warning))
                    .text_size(px(9.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(t.warning))
                    .child(tag),
            );
        }
        right = right.child(
            tool("dialog-dismiss", "close", "", t, false)
                .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
        );

        div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(title.to_owned())
            .flex()
            .flex_col()
            .w(px(width))
            .max_w(relative(0.92))
            .overflow_hidden()
            .rounded(px(10.))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .px(px(18.))
                    .py(px(13.))
                    .border_b_1()
                    .border_color(rgb(t.border))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(14.))
                                    .text_color(rgb(t.text_strong))
                                    .truncate()
                                    .child(title.to_owned()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child(subtitle.to_owned()),
                            ),
                    )
                    .child(right),
            )
    }

    pub(super) fn modal_backdrop(&self, id: &'static str, panel: Stateful<Div>) -> AnyElement {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(self.theme().scrim_bg())
            .occlude()
            .child(
                panel.with_animation(
                    id,
                    Animation::new(Duration::from_millis(crate::design::motion::DIALOG))
                        .with_easing(crate::design::motion::ease_out_cubic),
                    |el, p| {
                        el.relative().top(px(6.0 * (1.0 - p))).opacity(
                            crate::design::opacity::ENTER_FROM
                                + (1. - crate::design::opacity::ENTER_FROM) * p,
                        )
                    },
                ),
            )
            .into_any_element()
    }
}
