use super::{Editor, Kind, Row, Workbench};
use crate::ui::{icon, tool};
use gpui::{prelude::*, *};

impl Workbench {
    fn edit_rule_view(
        &self,
        id: &str,
        ed: &Editor,
        draft: Row,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let busy = self.env.tools[id].running.is_some();
        let mut body = div()
            .id(SharedString::from(format!("rule-form-{id}")))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&ed.scroll)
            .p_3()
            .text_size(px(12.))
            .child(div().text_color(rgb(t.accent)).child(format!(
                "{} · {}",
                if draft.id.is_none() {
                    "新建规则"
                } else {
                    "编辑规则"
                },
                draft.kind.name()
            )));
        for (i, field) in ed.fields.iter().enumerate() {
            let active = self.env.active() == id
                && ed.focus == i
                && !busy
                && self.dialogs.is_empty()
                && !self.tab_ui.editing()
                && self.popover.is_none();
            let key = id.to_owned();
            let mut value = div()
                .id(SharedString::from(format!("net-field-{id}-{i}")))
                .role(Role::TextInput)
                .aria_label(field.label.clone())
                .aria_value(field.value().to_owned())
                .bg(rgb(t.control_bg()))
                .border_1()
                .border_color(rgb(if active { t.focus } else { t.border }))
                .rounded_md()
                .h(px(30.))
                .px_2()
                .flex()
                .items_center()
                .cursor_text()
                .whitespace_nowrap()
                .overflow_hidden()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, _, _, cx| {
                        if let Some(t) = v.env.tools.get_mut(&key) {
                            t.network_editor.focus = i;
                        }
                        v.marked.abandon();
                        cx.notify()
                    }),
                );
            if active {
                let r = field.range();
                let entity = cx.weak_entity();
                value = value
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .min_w_0()
                            .overflow_hidden()
                            .child(field.visible(0..r.start)),
                    )
                    .child(div().bg(rgb(t.selection)).child(field.visible(r.clone())))
                    .child(
                        div()
                            .text_color(rgb(t.accent))
                            .child(self.marked.to_string()),
                    )
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                let _ = entity.update(cx, |v, _| v.caret = Some(bounds));
                            },
                            move |bounds, _, w, _| w.paint_quad(fill(bounds, rgb(t.accent))),
                        )
                        .flex_shrink_0()
                        .w(px(1.))
                        .h(px(15.)),
                    )
                    .child(field.visible(r.end..field.value().len()));
            } else {
                value = value.child(field.value().to_owned())
            }
            body = body.child(
                div()
                    .mt_2()
                    .child(
                        div()
                            .text_color(rgb(t.muted))
                            .mb_1()
                            .child(field.label.clone()),
                    )
                    .child(value),
            );
        }
        let key = id.to_owned();
        let save = id.to_owned();
        body.child(div().mt_3().child(draft.route()))
            .child(
                div()
                    .mt_1()
                    .text_color(rgb(if draft.exposed { t.warning } else { t.muted }))
                    .child(if draft.exposed {
                        "其他设备可能访问该端口，请核对监听范围和防火墙。"
                    } else {
                        "仅监听回环地址。保存后需手动启动。"
                    }),
            )
            .child(
                div()
                    .mt_3()
                    .flex()
                    .gap_2()
                    .child(
                        tool(format!("net-cancel-{id}"), "close", "取消", t, false)
                            .on_click(cx.listener(move |v, _, _, cx| v.cancel_rule(&key, cx))),
                    )
                    .child(
                        tool(
                            format!("net-save-{id}"),
                            "save",
                            if busy { "处理中…" } else { "保存规则" },
                            t,
                            true,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| v.save_rule(&save, cx))),
                    ),
            )
            .into_any_element()
    }
    pub(crate) fn network_view(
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
        let ed = &self.env.tools[id].network_editor;
        if let Some(row) = ed.draft() {
            return self.edit_rule_view(id, ed, row, cx);
        }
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
                        .child(format!(
                            "{} 条配置 · {count} 条运行中",
                            rules.map_or(0, |r| r.rows.len())
                        )),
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
            let elsewhere = self.env.tools.iter().any(|(other, tool)| {
                other != id
                    && tool
                        .network
                        .as_ref()
                        .is_some_and(|r| r.running.contains(rule_id))
            });
            let busy = self.env.tools[id].running.is_some();
            let pending = ed.pending.as_ref().filter(|(r, _)| busy && r == rule_id);
            let status = pending.map_or(
                if elsewhere {
                    "其他面板运行中"
                } else if running {
                    "运行中"
                } else {
                    "已停止"
                },
                |(_, s)| *s,
            );
            let editable = !running && !elsewhere && !busy;
            let key = id.to_owned();
            let start = row.clone();
            let access = row.clone();
            let context = row.clone();
            let menu_id = id.to_owned();
            let menu_row = row.clone();
            let menu_key = id.to_owned();
            let active = running || elsewhere;
            let mut bar = div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().size(px(7.)).rounded_full().bg(rgb(if active {
                    t.accent
                } else {
                    t.dim
                })))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(row.name.clone()),
                )
                .child(
                    tool(
                        format!("{id}-{rule_id}-access"),
                        "copy",
                        if row.kind == Kind::Socks {
                            "代理"
                        } else {
                            "复制"
                        },
                        t,
                        false,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.network_access(access.clone(), cx))),
                );
            if editable {
                let edit = row.clone();
                let edit_id = id.to_owned();
                bar = bar.child(
                    tool(format!("{id}-{rule_id}-edit"), "edit", "", t, false).on_click(
                        cx.listener(move |v, _, _, cx| {
                            v.rule_form(edit_id.clone(), edit.clone(), cx)
                        }),
                    ),
                );
            }
            if !elsewhere {
                bar = bar.child(
                    div()
                        .id(SharedString::from(format!("{id}-{rule_id}-toggle")))
                        .role(Role::Button)
                        .aria_label(format!(
                            "{} {}",
                            if running { "停止" } else { "启动" },
                            row.name
                        ))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .px_1()
                        .w(px(49.))
                        .h(px(21.))
                        .rounded_full()
                        .bg(rgb(if running { t.primary_action } else { t.raised }))
                        .border_1()
                        .border_color(rgb(if running { t.primary_action } else { t.border }))
                        .text_size(px(10.))
                        .text_color(rgb(if running {
                            t.primary_action_contrast
                        } else {
                            t.muted
                        }))
                        .when(busy, |d| d.opacity(0.55))
                        .when(!busy, |d| {
                            d.cursor_pointer().on_click(cx.listener(move |v, _, _, cx| {
                                v.toggle_rule(key.clone(), start.clone(), running, cx)
                            }))
                        })
                        .when(running, |d| d.child("ON"))
                        .child(div().size(px(13.)).rounded_full().bg(rgb(if running {
                            t.primary_action_contrast
                        } else {
                            t.muted
                        })))
                        .when(!running, |d| d.child("OFF")),
                );
            }
            body = body.child(
                div()
                    .id(SharedString::from(format!("{id}-rule-{rule_id}")))
                    .role(Role::ListItem)
                    .aria_label(format!("{}，{status}", row.name))
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.last_pointer = e.position;
                            v.network_menu(menu_id.clone(), context.clone(), editable, cx);
                        }),
                    )
                    .child(bar.child(
                        tool(format!("{id}-{rule_id}-more"), "more", "", t, false).on_click(
                            cx.listener(move |v, _, _, cx| {
                                v.network_menu(menu_key.clone(), menu_row.clone(), editable, cx)
                            }),
                        ),
                    ))
                    .child(
                        div()
                            .font_family(crate::theme::mono())
                            .truncate()
                            .child(row.route()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(if row.exposed { t.warning } else { t.muted }))
                            .child(format!(
                                "{} · {status} · {}",
                                row.kind.name(),
                                if row.exposed {
                                    "对外监听"
                                } else {
                                    "仅回环地址"
                                }
                            )),
                    ),
            );
        }
        body.into_any_element()
    }
}
