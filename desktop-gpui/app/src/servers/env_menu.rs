//! Compact floating EnvironmentMenu.
use crate::{
    design::{Type, Typography, radius, size, space},
    theme::mono,
    ui::{HoverTipExt, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_client::Access;
use qterm_runtime::servers::Entry;

pub struct EnvMenu {
    pub saved: Vec<Entry>,
}

fn access_status_label(access: Access, locked: bool) -> (&'static str, u8) {
    // tone: 0=muted, 1=accent(connected), 2=warning, 3=danger
    match access {
        Access::Ready if locked => ("已锁定", 2),
        Access::Ready => ("已连接", 1),
        Access::Locked => ("已锁定", 2),
        Access::Checking => ("连接中", 2),
        Access::Offline => ("重连中", 2),
        Access::Occupied | Access::Replaced => ("已被接管", 3),
        Access::Anonymous | Access::Expired | Access::Closed => ("已断开", 0),
    }
}

impl Workbench {
    pub(crate) fn connect_new_server(&mut self, cx: &mut Context<Self>) {
        self.close_top_dialog(cx);
        self.open_server_manager(true, None, cx);
    }

    pub(crate) fn env_menu_view(
        &self,
        closing: bool,
        menu: &EnvMenu,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let current_remote = self.env.remote.as_ref();
        let current_origin = current_remote.map(|r| r.client.origin());
        let current_saved_name = current_origin.as_deref().and_then(|o| {
            menu.saved
                .iter()
                .find(|e| e.origin == o)
                .map(|e| e.name.clone())
        });
        let (summary_title, summary_sub, status_text, status_tone) =
            if let Some(remote) = current_remote {
                let (label, tone) = access_status_label(remote.access, self.env.locked);
                (
                    current_saved_name.unwrap_or_else(|| remote.client.origin()),
                    remote.client.origin(),
                    label,
                    tone,
                )
            } else {
                (
                    "本机工作台".to_owned(),
                    "终端与文件在本机运行".to_owned(),
                    if self.env.locked {
                        "已锁定"
                    } else {
                        "本机"
                    },
                    if self.env.locked { 2 } else { 0 },
                )
            };
        let status_color = match status_tone {
            1 => t.accent,
            2 => t.warning,
            3 => t.danger,
            _ => t.muted,
        };
        let is_remote_active = current_remote.is_some();
        let is_locked =
            self.env.locked || current_remote.is_some_and(|r| r.access == Access::Locked);
        let leading_icon = if !is_remote_active {
            if is_locked { "lock" } else { "computer" }
        } else if is_locked {
            "lock"
        } else if status_tone == 1 {
            "serverSolid"
        } else {
            "server"
        };
        let (leading_color, leading_bg, leading_border) = if is_locked {
            (t.warning, t.warning_bg, t.warning)
        } else if let Some(origin) = &current_origin {
            self.server_icon_color(origin)
                .map(|ink| t.server_icon_badge(ink))
                .unwrap_or_else(|| (t.selection_marker, t.accent_bg, t.selection_border()))
        } else {
            (t.icon, t.control_bg(), t.subtle)
        };

        let summary = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(10.))
            .py(px(9.))
            .rounded(px(radius::MD))
            .when(is_remote_active, |d| {
                d.bg(t.active_row_bg())
                    .border_1()
                    .border_color(rgb(t.selection_border()))
            })
            .when(!is_remote_active, |d| {
                d.bg(rgb(t.raised)).border_1().border_color(rgb(t.subtle))
            })
            .child(
                div()
                    .id("env-summary-icon")
                    .when(is_locked, |d| d.hover_tip("当前环境已锁定", t))
                    .size(px(size::CONTROL_MD))
                    .flex_shrink_0()
                    .rounded(px(radius::SM))
                    .bg(rgb(leading_bg))
                    .border_1()
                    .border_color(rgb(leading_border))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(leading_icon, size::ICON_SM, leading_color)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .typo(Type::BODY_SM.weight(FontWeight::SEMIBOLD))
                            .text_color(rgb(if is_remote_active {
                                t.selection_marker
                            } else {
                                t.text_strong
                            }))
                            .truncate()
                            .child(summary_title),
                    )
                    .child(
                        div()
                            .font_family(mono())
                            .typo(Type::MICRO)
                            .text_color(rgb(if is_remote_active { t.muted } else { t.dim }))
                            .truncate()
                            .child(summary_sub),
                    ),
            )
            .when(is_remote_active, |d| {
                d.child(
                    div()
                        .id("env-disconnect")
                        .group("env-disconnect-btn")
                        .role(Role::Button)
                        .aria_label("断开当前服务")
                        .hover_tip(
                            if current_remote.is_some_and(|r| r.client.device_trusted()) {
                                "断开连接，保留设备信任"
                            } else {
                                "断开当前服务"
                            },
                            t,
                        )
                        .size(px(26.))
                        .flex_shrink_0()
                        .rounded(px(radius::SM))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(move |s| s.bg(rgb(t.danger_bg)))
                        .child(
                            svg()
                                .path("disconnect.svg")
                                .size(px(size::ICON_SM))
                                .flex_shrink_0()
                                .text_color(rgb(t.muted))
                                .group_hover("env-disconnect-btn", move |s| {
                                    s.text_color(rgb(t.danger))
                                }),
                        )
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.close_top_dialog(cx);
                            v.leave_server(false, cx);
                        })),
                )
            })
            .when(!is_remote_active && !is_locked, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(4.))
                        .typo(Type::MICRO)
                        .text_color(rgb(status_color))
                        .child(status_text),
                )
            });

        let mut card = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label("切换运行环境")
            .w(px(256.))
            .max_h(relative(0.84))
            .overflow_y_scroll()
            .p(px(8.))
            .rounded(px(radius::LG))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.tooltip_shadow())
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(summary);

        if let Some(remote) = current_remote
            && remote.access == Access::Ready
            && !is_locked
            && !remote.client.supports_terminal_palette()
        {
            card = card
                .child(
                    div()
                        .mt(px(space::SM))
                        .px(px(space::MD))
                        .typo(Type::BODY_SM)
                        .text_color(rgb(t.warning))
                        .child("服务端未同步终端配色，部分应用可能显示灰色。升级 Qterm Server 可自动同步。"),
                )
                .child(self.env_menu_row(
                    "env-copy-palette",
                    "copy",
                    "复制临时配色命令（Shell）",
                    false,
                    cx.listener(|v, _, _, cx| {
                        let palette = v.theme().terminal_palette();
                        let command = qterm_runtime::remote::legacy_palette_command(palette);
                        cx.write_to_clipboard(ClipboardItem::new_string(command));
                        v.close_top_dialog(cx);
                        v.message("已复制，请在目标终端的 Bash 或 Zsh 中执行，再启动应用", cx);
                    }),
                ));
        }

        // Open environments section (compact single-row entries)
        if !self.parked.is_empty() {
            let mut sec = div()
                .mt(px(6.))
                .pt(px(6.))
                .border_t_1()
                .border_color(rgb(t.subtle))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .px(px(8.))
                        .py(px(3.))
                        .typo(Type::MICRO)
                        .text_color(rgb(t.dim))
                        .child("已打开环境"),
                );
            for (idx, env) in self.parked.iter().enumerate() {
                let id = env.id;
                let (name, st, ok, color) = if let Some(remote) = &env.remote {
                    let origin = remote.client.origin();
                    let entry = menu.saved.iter().find(|e| e.origin == origin);
                    let (st, tone) = access_status_label(remote.access, env.locked);
                    (
                        entry.map_or(origin, |e| e.name.clone()),
                        st,
                        tone == 1,
                        entry.and_then(|e| e.icon_color),
                    )
                } else {
                    (
                        "本机工作台".to_owned(),
                        if env.locked { "已锁定" } else { "本机" },
                        false,
                        None,
                    )
                };
                sec = sec.child(
                    div()
                        .id(("env-switch", idx))
                        .role(Role::Button)
                        .h(px(30.))
                        .flex_shrink_0()
                        .px(px(8.))
                        .rounded(px(radius::SM))
                        .border_1()
                        .border_color(transparent_black())
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.row_hover_bg()).border_color(t.row_hover_border()))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon(
                            if env.remote.is_none() {
                                "computer"
                            } else if ok {
                                "serverSolid"
                            } else {
                                "server"
                            },
                            size::ICON_XS,
                            color.map_or(if ok { t.accent } else { t.icon }, |c| t.server_icon(c)),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                                .text_color(rgb(if ok { t.accent } else { t.text }))
                                .truncate()
                                .child(name),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .typo(Type::MICRO)
                                .text_color(rgb(if ok { t.accent } else { t.dim }))
                                .when(ok, |d| {
                                    d.child(div().size(px(4.)).rounded_full().bg(rgb(t.accent)))
                                })
                                .child(st),
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.close_top_dialog(cx);
                            v.switch(id, cx);
                        })),
                );
            }
            card = card.child(sec);
        }

        // Recent saved servers (not currently open)
        let recent: Vec<&Entry> = menu
            .saved
            .iter()
            .filter(|e| !self.server_origin_connected(&e.origin))
            .take(4)
            .collect();
        if !recent.is_empty() {
            let mut sec = div()
                .mt(px(6.))
                .pt(px(6.))
                .border_t_1()
                .border_color(rgb(t.subtle))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(8.))
                        .py(px(3.))
                        .typo(Type::MICRO)
                        .text_color(rgb(t.dim))
                        .child("最近服务器")
                        .child(recent.len().to_string()),
                );
            for (idx, entry) in recent.into_iter().enumerate() {
                let origin = entry.origin.clone();
                sec = sec.child(
                    div()
                        .id(("env-recent", idx))
                        .role(Role::Button)
                        .h(px(size::MENU_ROW_DETAIL))
                        .flex_shrink_0()
                        .px(px(8.))
                        .rounded(px(radius::SM))
                        .border_1()
                        .border_color(transparent_black())
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.row_hover_bg()).border_color(t.row_hover_border()))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon(
                            "server",
                            size::ICON_XS,
                            entry.icon_color.map_or(t.icon, |c| t.server_icon(c)),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .typo(Type::BODY_SM)
                                        .text_color(rgb(t.text))
                                        .truncate()
                                        .child(entry.name.clone()),
                                )
                                .child(
                                    div()
                                        .font_family(mono())
                                        .typo(Type::MICRO)
                                        .text_color(rgb(t.dim))
                                        .truncate()
                                        .child(entry.origin.clone()),
                                ),
                        )
                        .child(icon("forward", 11., t.dim))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.close_top_dialog(cx);
                            v.connect_saved_server(origin.clone(), cx);
                        })),
                );
            }
            card = card.child(sec);
        }

        // Active remote actions (only when server is ready)
        if let Some(remote) = current_remote
            && remote.access == Access::Ready
        {
            let mut sec = div()
                .mt(px(6.))
                .pt(px(6.))
                .border_t_1()
                .border_color(rgb(t.subtle))
                .flex()
                .flex_col()
                .gap(px(2.));
            if !self.env.locked {
                if remote.client.supports_password_change() {
                    sec = sec.child(self.env_menu_row(
                        "env-password",
                        "key",
                        "修改连接密码…",
                        false,
                        cx.listener(|v, _, _, cx| {
                            v.close_top_dialog(cx);
                            v.show_login_password_change(cx);
                        }),
                    ));
                }
                sec = sec.child(self.env_menu_row(
                    "env-log",
                    "history",
                    "日志记录",
                    false,
                    cx.listener(|v, _, _, cx| {
                        v.close_top_dialog(cx);
                        v.show_logs(cx);
                    }),
                ));
            }
            sec = sec.child(self.env_menu_row(
                "env-reload",
                "refresh",
                "重新加载服务端工作区",
                false,
                cx.listener(|v, _, _, cx| {
                    v.close_top_dialog(cx);
                    v.confirm_reload_server_workspace(cx);
                }),
            ));
            card = card.child(sec);
        }

        if current_remote.is_some_and(|remote| remote.client.device_trusted()) {
            card = card.child(self.env_menu_row(
                "env-forget-device",
                "logout",
                "退出登录并取消设备信任",
                true,
                cx.listener(|v, _, _, cx| {
                    v.close_top_dialog(cx);
                    v.exit_server(false, true, cx);
                }),
            ));
        }

        // Server actions footer section
        let actions = div()
            .mt(px(6.))
            .pt(px(6.))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(self.env_menu_row(
                "env-connect-new",
                "connect",
                "连接服务器…",
                false,
                cx.listener(|v, _, _, cx| v.connect_new_server(cx)),
            ))
            .child(self.env_menu_row(
                "env-manage",
                "settings",
                "管理服务器…",
                false,
                cx.listener(|v, _, _, cx| {
                    v.close_top_dialog(cx);
                    v.open_server_manager(false, None, cx);
                }),
            ));
        card = card.child(actions);

        div()
            .id("env-menu-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .when(!closing, |d| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
                )
            })
            .child(
                div()
                    .absolute()
                    .top(px(size::TITLEBAR + space::XS))
                    .right(px(space::MD))
                    .child(card),
            )
            .into_any_element()
    }

    fn env_menu_row(
        &self,
        id: &'static str,
        glyph: &'static str,
        label: &'static str,
        danger: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let t = self.theme();
        div()
            .id(id)
            .role(Role::Button)
            .h(px(30.))
            .flex_shrink_0()
            .px(px(8.))
            .rounded(px(radius::SM))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .hover(move |s| {
                if danger {
                    s.bg(rgb(t.danger_bg)).border_color(rgb(t.danger))
                } else {
                    s.bg(t.row_hover_bg()).border_color(t.row_hover_border())
                }
            })
            .flex()
            .items_center()
            .gap(px(6.))
            .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
            .text_color(rgb(if danger { t.danger } else { t.text }))
            .child(icon(
                glyph,
                size::ICON_XS,
                if danger { t.danger } else { t.icon },
            ))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(icon("forward", 11., t.dim))
            .on_click(on_click)
    }
}
