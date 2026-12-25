//! Tauri-faithful NetworkRuleDialog (`src/network/NetworkRuleDialog.tsx`):
//! live 3-node `NetworkRuleFlow` topology preview, 2-column endpoint form, and exposure note.
use super::{
    Kind,
    dialogs::{NetworkRuleEditor, rule_type_title},
};
use crate::{
    dialogs::Dialog,
    theme::mono,
    ui::{ButtonTone, action_button, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

impl Workbench {
    pub(super) fn network_rule_dialog_view(
        &self,
        d: &Dialog,
        ed: &NetworkRuleEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let draft = ed.draft();
        let editing = draft.id.is_some();
        let kind = draft.kind;
        let listener_icon = if kind == Kind::Remote {
            "server"
        } else {
            "computer"
        };
        let target_icon = if kind == Kind::Remote {
            "computer"
        } else {
            "server"
        };
        let listener_device = if kind == Kind::Remote {
            "服务器"
        } else {
            "本机"
        };
        let target_device = if kind == Kind::Remote {
            "本机"
        } else {
            "服务器侧"
        };
        let source_label = if kind == Kind::Socks {
            "本机应用"
        } else {
            "浏览器 / 应用"
        };
        let listener_val = format!(
            "{}:{}",
            if draft.bind.is_empty() {
                "未填写地址"
            } else {
                &draft.bind
            },
            if draft.port.is_empty() {
                "未填写端口"
            } else {
                &draft.port
            }
        );
        let target_val = if kind == Kind::Socks {
            "服务器可访问的网络".to_owned()
        } else {
            format!(
                "{}:{}",
                if draft.host.is_empty() {
                    "未填写地址"
                } else {
                    &draft.host
                },
                if draft.target.is_empty() {
                    "未填写端口"
                } else {
                    &draft.target
                }
            )
        };

        let flow_node = |glyph: &'static str, label: String, val: String| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .max_w(px(160.))
                .child(
                    div()
                        .size(px(27.))
                        .flex_shrink_0()
                        .rounded(px(6.))
                        .bg(rgb(t.accent_bg))
                        .border_1()
                        .border_color(rgb(t.group_heading_border()))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(glyph, 15., t.accent)),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .child(
                            div()
                                .text_size(px(8.))
                                .text_color(rgb(t.dim))
                                .truncate()
                                .child(label),
                        )
                        .child(
                            div()
                                .font_family(mono())
                                .text_size(px(8.5))
                                .text_color(rgb(t.muted))
                                .truncate()
                                .child(val),
                        ),
                )
        };
        let connector = || {
            div()
                .flex_1()
                .min_w(px(18.))
                .h(px(1.))
                .bg(rgb(t.group_heading_border()))
        };

        let flow = div()
            .p(px(10.))
            .rounded(px(7.))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.border))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .child(rule_type_title(kind)),
                    )
                    .child(
                        div()
                            .text_size(px(8.5))
                            .text_color(rgb(t.dim))
                            .child(if editing {
                                "规则类型不可修改"
                            } else {
                                "参数流向预览"
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(flow_node(
                        "browser",
                        source_label.to_owned(),
                        if kind == Kind::Socks {
                            "连接代理".to_owned()
                        } else {
                            "发起访问".to_owned()
                        },
                    ))
                    .child(connector())
                    .child(flow_node(
                        listener_icon,
                        if kind == Kind::Socks {
                            "本机 SOCKS5".to_owned()
                        } else {
                            format!("{listener_device}监听地址")
                        },
                        listener_val,
                    ))
                    .child(connector())
                    .child(flow_node(
                        if kind == Kind::Socks {
                            "server"
                        } else {
                            target_icon
                        },
                        if kind == Kind::Socks {
                            "服务器网络".to_owned()
                        } else {
                            format!("{target_device}目标地址")
                        },
                        target_val,
                    )),
            );

        let exposure_note = if draft.exposed {
            if kind == Kind::Remote {
                "该监听地址可能向服务器网络中的其他设备暴露服务；请确认网络与防火墙策略。"
            } else {
                "该监听地址可能向本机所在网络的其他设备暴露服务；请确认网络与防火墙策略。"
            }
        } else if kind == Kind::Remote {
            "当前监听地址仅允许服务器本机访问。"
        } else {
            "当前监听地址仅允许本机访问。"
        };

        let mut form = div()
            .flex()
            .flex_col()
            .gap(px(11.))
            .px(px(18.))
            .py(px(14.))
            .child(flow)
            .child(self.render_dialog_field(
                0,
                &ed.fields[0],
                ed.active_field == 0,
                a11y,
                false,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(div().flex_1().min_w_0().child(self.render_dialog_field(
                        1,
                        &ed.fields[1],
                        ed.active_field == 1,
                        a11y,
                        false,
                        cx,
                    )))
                    .child(
                        div()
                            .w(px(105.))
                            .flex_shrink_0()
                            .child(self.render_dialog_field(
                                2,
                                &ed.fields[2],
                                ed.active_field == 2,
                                a11y,
                                false,
                                cx,
                            )),
                    ),
            );
        if kind != Kind::Socks {
            form = form.child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(div().flex_1().min_w_0().child(self.render_dialog_field(
                        3,
                        &ed.fields[3],
                        ed.active_field == 3,
                        a11y,
                        false,
                        cx,
                    )))
                    .child(
                        div()
                            .w(px(105.))
                            .flex_shrink_0()
                            .child(self.render_dialog_field(
                                4,
                                &ed.fields[4],
                                ed.active_field == 4,
                                a11y,
                                false,
                                cx,
                            )),
                    ),
            );
        }
        form = form.child(
            div()
                .p(px(9.))
                .rounded(px(6.))
                .bg(rgb(if draft.exposed {
                    t.warning_bg
                } else {
                    t.accent_bg
                }))
                .border_1()
                .border_color(rgb(if draft.exposed {
                    t.warning
                } else {
                    t.group_heading_border()
                }))
                .text_size(px(9.5))
                .line_height(px(14.5))
                .text_color(rgb(if draft.exposed { t.warning } else { t.muted }))
                .child(exposure_note),
        );

        let err = ed.validation.as_ref().or(d.error.as_ref()).cloned();
        let can_back = ed.can_go_back;
        let back_block = ed.block_id.clone();
        let back_profile = ed.row.profile.clone();

        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .px(px(18.))
            .py(px(12.))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(9.5))
                    .text_color(rgb(t.danger))
                    .truncate()
                    .child(err.unwrap_or_default()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        action_button(
                            "net-rule-cancel",
                            if can_back { "back" } else { "close" },
                            if can_back { "返回选择" } else { "取消" },
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .h(px(30.))
                        .on_click(cx.listener(move |v, _, w, cx| {
                            if can_back {
                                v.dialogs.pop();
                                v.new_rule(back_block.clone(), back_profile.clone(), cx);
                            } else {
                                v.dismiss(w, cx);
                            }
                        })),
                    )
                    .child(
                        action_button(
                            "net-rule-save",
                            "save",
                            "保存规则",
                            ButtonTone::Primary,
                            t,
                            false,
                        )
                        .h(px(30.))
                        .on_click(cx.listener(|v, _, _, cx| v.submit_network_rule_dialog(cx))),
                    ),
            );

        let panel = self
            .network_modal_shell(
                if editing {
                    "编辑网络规则"
                } else {
                    "创建网络规则"
                },
                "配置只保存非敏感端点，启动状态不会持久化",
                None,
                560.,
                cx,
            )
            .child(form)
            .child(footer);

        self.modal_backdrop("net-rule-in", panel)
    }
}
