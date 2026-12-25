//! Inline Connection Manager tab panels: Basic info, Authentication, and Jump-host route.
use super::manager::ConnectionEditor;
use crate::{
    dialogs::Field,
    theme::mono,
    ui::{ButtonTone, action_button, icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_core::domain::profile::{AuthPreference as Auth, MAX_JUMP_PROFILES};

impl Workbench {
    pub(super) fn connection_basic_tab(
        &self,
        ed: &ConnectionEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let name_field =
            self.render_connection_field(0, &ed.fields[0], ed.active_field == Some(0), a11y, cx);
        let host_field =
            self.render_connection_field(1, &ed.fields[1], ed.active_field == Some(1), a11y, cx);
        let port_field =
            self.render_connection_field(2, &ed.fields[2], ed.active_field == Some(2), a11y, cx);
        let user_field =
            self.render_connection_field(3, &ed.fields[3], ed.active_field == Some(3), a11y, cx);

        let group_selector = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.muted))
                    .child("分组"),
            )
            .child(
                div()
                    .id("conn-group-select")
                    .role(Role::Button)
                    .h(px(32.))
                    .px(px(9.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .text_size(px(11.))
                    .text_color(rgb(t.text))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(ed.group_name().to_owned())
                    .child(icon("chevronDown", 12., t.muted))
                    .on_click(cx.listener(|v, _, _, cx| v.pick_inline_group(cx))),
            );

        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(name_field)
            .child(group_selector)
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(div().flex_1().min_w_0().child(host_field))
                    .child(div().w(px(96.)).flex_shrink_0().child(port_field)),
            )
            .child(user_field)
    }

    pub(super) fn connection_auth_tab(&self, ed: &ConnectionEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut list = div().flex().flex_col().gap(px(8.));
        let modes = [
            (
                Auth::Manual,
                "手动输入密码",
                "每次连接时由弹窗输入一次性密码，不持久化",
            ),
            (
                Auth::Password,
                "已存密码凭证",
                "从加密凭证库引用可复用的 SSH 密码",
            ),
            (
                Auth::PrivateKey,
                "已存私钥凭证",
                "从加密凭证库引用 Ed25519 / ECDSA / RSA 私钥",
            ),
            (
                Auth::SshAgent,
                "系统 SSH Agent",
                "通过本机 SSH_AUTH_SOCK 或 OpenSSH Agent 签名",
            ),
        ];
        for (mode, title, desc) in modes {
            if mode == Auth::SshAgent && self.env.remote.is_some() {
                continue;
            }
            let selected = ed.mode == mode;
            list = list.child(
                div()
                    .id(("conn-auth", mode as usize))
                    .role(Role::Tab)
                    .aria_selected(selected)
                    .p(px(9.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .bg(rgb(if selected {
                        t.selection_surface
                    } else {
                        t.panel_bg()
                    }))
                    .border_1()
                    .border_color(rgb(if selected {
                        t.selection_border()
                    } else {
                        t.border
                    }))
                    .hover(move |s| {
                        s.bg(rgb(if selected {
                            t.selection_surface
                        } else {
                            t.hover
                        }))
                    })
                    .child(
                        div()
                            .size(px(8.))
                            .rounded_full()
                            .flex_shrink_0()
                            .bg(rgb(if selected {
                                t.selection_marker
                            } else {
                                t.border
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(if selected { t.text_strong } else { t.text }))
                                    .child(title),
                            )
                            .child(div().text_size(px(9.)).text_color(rgb(t.dim)).child(desc)),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(editor) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.connection_editor.as_mut())
                        {
                            editor.mode = mode;
                            if matches!(mode, Auth::Manual | Auth::SshAgent) {
                                editor.credential_id = None;
                            }
                            cx.notify();
                        }
                    })),
            );
        }

        if matches!(ed.mode, Auth::Password | Auth::PrivateKey) {
            let mut cred_box = div()
                .mt(px(4.))
                .p(px(10.))
                .rounded(px(7.))
                .bg(rgb(t.panel_bg()))
                .border_1()
                .border_color(rgb(t.border))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(9.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.muted))
                                .child("引用凭证"),
                        )
                        .child(
                            action_button(
                                "conn-open-vault",
                                "key",
                                "管理凭证",
                                ButtonTone::Default,
                                t,
                                false,
                            )
                            .h(px(24.))
                            .px_2()
                            .on_click(cx.listener(|v, _, _, cx| v.credentials(cx))),
                        ),
                );
            if let Some(items) = &ed.directory.credentials {
                let matching: Vec<_> = items.iter().filter(|c| c.mode == ed.mode).collect();
                if matching.is_empty() {
                    cred_box = cred_box.child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(t.dim))
                            .child("当前类型下暂无凭证，请先在凭证管理中添加。"),
                    );
                } else {
                    for (ci, c) in matching.into_iter().enumerate() {
                        let cid = c.id.clone();
                        let picked = ed.credential_id.as_deref() == Some(cid.as_str());
                        cred_box = cred_box.child(
                            div()
                                .id(("conn-cred", ci))
                                .h(px(28.))
                                .px(px(8.))
                                .rounded(px(5.))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_2()
                                .bg(rgb(if picked {
                                    t.selection_surface
                                } else {
                                    t.control_bg()
                                }))
                                .border_1()
                                .border_color(rgb(if picked {
                                    t.selection_border()
                                } else {
                                    t.subtle
                                }))
                                .text_size(px(10.5))
                                .text_color(rgb(if picked { t.selection_marker } else { t.text }))
                                .child(icon(
                                    if picked { "check" } else { "key" },
                                    12.,
                                    if picked { t.selection_marker } else { t.icon },
                                ))
                                .child(c.name.clone())
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    if let Some(editor) = v
                                        .dialogs
                                        .last_mut()
                                        .and_then(|d| d.connection_editor.as_mut())
                                    {
                                        editor.credential_id = Some(cid.clone());
                                        cx.notify();
                                    }
                                })),
                        );
                    }
                }
            } else {
                cred_box = cred_box.child(
                    div()
                        .text_size(px(9.5))
                        .text_color(rgb(t.warning))
                        .child("凭证库当前已锁定，请点击右上角或「管理凭证」解锁后选择。"),
                );
            }
            list = list.child(cred_box);
        }
        list
    }

    pub(super) fn connection_jump_tab(&self, ed: &ConnectionEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let route_text = if ed.jumps.is_empty() {
            "本机 → 直连目标".to_owned()
        } else {
            let hops: Vec<&str> = ed
                .jumps
                .iter()
                .map(|id| {
                    ed.directory
                        .profiles
                        .iter()
                        .find(|p| p.id() == id)
                        .map_or("已失效", |p| p.name())
                })
                .collect();
            format!("本机 → {} → 目标", hops.join(" → "))
        };
        let mut col = div().flex().flex_col().gap(px(10.)).child(
            div()
                .p(px(10.))
                .rounded(px(8.))
                .bg(rgb(t.panel_bg()))
                .border_1()
                .border_color(rgb(t.border))
                .flex()
                .flex_col()
                .gap(px(5.))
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
                                .child("多跳路由预览"),
                        )
                        .child(
                            div()
                                .text_size(px(8.5))
                                .text_color(rgb(t.dim))
                                .child(format!("{}/{MAX_JUMP_PROFILES} 跳", ed.jumps.len())),
                        ),
                )
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(10.))
                        .text_color(rgb(t.accent))
                        .child(route_text),
                ),
        );

        for (ji, hop_id) in ed.jumps.iter().enumerate() {
            let hop_name = ed
                .directory
                .profiles
                .iter()
                .find(|p| p.id() == hop_id)
                .map(|p| format!("{} ({}@{}:{})", p.name(), p.username(), p.host(), p.port()))
                .unwrap_or_else(|| "已失效节点".to_owned());
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(9.))
                    .h(px(34.))
                    .rounded(px(6.))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .child(
                        div()
                            .text_size(px(9.))
                            .text_color(rgb(t.accent))
                            .child(format!("第 {} 跳", ji + 1)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(10.))
                            .text_color(rgb(t.text))
                            .child(hop_name),
                    )
                    .child(
                        tool(format!("rm-hop-{ji}"), "close", "", t, false).on_click(cx.listener(
                            move |v, _, _, cx| {
                                if let Some(editor) = v
                                    .dialogs
                                    .last_mut()
                                    .and_then(|d| d.connection_editor.as_mut())
                                    && ji < editor.jumps.len()
                                {
                                    editor.jumps.remove(ji);
                                    cx.notify();
                                }
                            },
                        )),
                    ),
            );
        }

        let candidates = ed.available_jumps(self.env.remote.is_some());
        if ed.jumps.len() < MAX_JUMP_PROFILES {
            let mut picker = div().flex().flex_col().gap(px(5.)).child(
                div()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.muted))
                    .child("添加中间跳板（仅展示已配置凭证或 Agent 的合法节点）"),
            );
            if candidates.is_empty() {
                picker = picker.child(
                    div()
                        .text_size(px(9.))
                        .text_color(rgb(t.dim))
                        .child("暂无可追加的跳板节点。"),
                );
            } else {
                for (ci, p) in candidates.into_iter().enumerate() {
                    let pid = p.id().clone();
                    let label = format!(
                        "{}  ·  {}@{}:{}",
                        p.name(),
                        p.username(),
                        p.host(),
                        p.port()
                    );
                    picker = picker.child(
                        div()
                            .id(("add-hop", ci))
                            .h(px(30.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap_2()
                            .bg(rgb(t.panel_bg()))
                            .border_1()
                            .border_color(rgb(t.border))
                            .text_size(px(10.))
                            .text_color(rgb(t.text))
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .child(icon("plus", 12., t.accent))
                            .child(div().flex_1().min_w_0().truncate().child(label))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(editor) = v
                                    .dialogs
                                    .last_mut()
                                    .and_then(|d| d.connection_editor.as_mut())
                                    && editor.jumps.len() < MAX_JUMP_PROFILES
                                {
                                    editor.jumps.push(pid.clone());
                                    cx.notify();
                                }
                            })),
                    );
                }
            }
            col = col.child(picker);
        }
        col
    }

    fn render_connection_field(
        &self,
        i: usize,
        field: &Field,
        active: bool,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let range = field.range();
        let mut content = div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap();
        if active {
            let pre = field.visible(0..range.start);
            let marked = self.marked.to_string();
            let entity = cx.weak_entity();
            content = content
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .justify_end()
                        .child(pre),
                )
                .when(!range.is_empty(), |d| {
                    d.child(
                        div()
                            .bg(rgb(t.selection))
                            .child(field.visible(range.clone())),
                    )
                })
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(rgb(t.accent))
                        .child(marked),
                )
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            let _ = entity.update(cx, |view, _| view.caret = Some(bounds));
                        },
                        move |bounds, _, window, _| window.paint_quad(fill(bounds, rgb(t.accent))),
                    )
                    .w(px(1.))
                    .h(px(15.))
                    .flex_shrink_0(),
                )
                .child(field.visible(range.end..field.text.len()));
        } else {
            content = content.child(field.visible(0..field.text.len()));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.muted))
                    .when(field.required, |row| {
                        row.child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(t.danger))
                                .child("∗"),
                        )
                    })
                    .child(field.label.clone()),
            )
            .child(
                div()
                    .id(("conn-field", i))
                    .role(Role::TextInput)
                    .aria_label(field.label.clone())
                    .when(a11y, |d| d.aria_value(field.value().to_owned()))
                    .when(active, |d| d.aria_active_descendant())
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .px(px(9.))
                    .rounded(px(6.))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(if active { t.focus } else { t.border }))
                    .cursor_text()
                    .text_size(px(11.))
                    .text_color(rgb(t.text_strong))
                    .child(content)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _, _, cx| {
                            if let Some(editor) = view
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.connection_editor.as_mut())
                            {
                                editor.active_field = Some(i);
                            }
                            view.marked.abandon();
                            cx.notify();
                        }),
                    ),
            )
            .into_any_element()
    }
}
