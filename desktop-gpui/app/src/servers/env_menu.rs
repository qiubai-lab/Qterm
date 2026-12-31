//! Compact floating Remote Server Connection Hub (`EnvMenu`).
//! Always lists all connected remote servers regardless of whether the active
//! workspace is local or remote, with monochrome server icons and direct per-server
//! inline actions (logs, reload, password, disconnect).
use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    theme::{mono, tabular_figures},
    ui::{HoverTipExt, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_client::Access;
use qterm_runtime::servers::Entry;
use uuid::Uuid;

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

fn display_host(origin: &str) -> String {
    let host = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
        .unwrap_or(origin)
        .trim_end_matches('/');
    if host.is_empty() {
        origin.to_owned()
    } else {
        host.to_owned()
    }
}

struct ConnectedServer {
    env_id: Uuid,
    name: String,
    host: String,
    status: &'static str,
    tone: u8,
    is_locked: bool,
    can_log: bool,
    can_reload: bool,
    can_password: bool,
    trusted: bool,
    legacy_palette: bool,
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
        let local_parked_id = self
            .parked
            .iter()
            .find(|e| e.remote.is_none())
            .map(|e| e.id);

        let connected: Vec<ConnectedServer> = std::iter::once(&self.env)
            .chain(&self.parked)
            .filter_map(|env| {
                let remote = env.remote.as_ref()?;
                let origin = remote.client.origin();
                let saved_name = menu
                    .saved
                    .iter()
                    .find(|e| e.origin == origin)
                    .map(|e| e.name.trim())
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let host = display_host(&origin);
                let name = saved_name.unwrap_or_else(|| host.clone());
                let (status, tone) = access_status_label(remote.access, env.locked);
                let is_locked = env.locked || remote.access == Access::Locked;
                let ready = remote.access == Access::Ready;
                Some(ConnectedServer {
                    env_id: env.id,
                    name,
                    host,
                    status,
                    tone,
                    is_locked,
                    can_log: ready && !env.locked,
                    can_reload: ready,
                    can_password: ready && !env.locked && remote.client.supports_password_change(),
                    trusted: remote.client.device_trusted(),
                    legacy_palette: ready
                        && !is_locked
                        && !remote.client.supports_terminal_palette(),
                })
            })
            .collect();

        let connected_count = connected.len();
        let header = div()
            .px(px(14.))
            .pt(px(space::LG))
            .pb(px(space::MD))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .child(
                        div()
                            .typo(Type::LABEL)
                            .text_color(rgb(t.muted))
                            .child("远程服务"),
                    )
                    .child(
                        div()
                            .h(px(18.))
                            .px(px(space::SM))
                            .rounded_full()
                            .bg(t.sidebar_hover_pill_bg())
                            .border_1()
                            .border_color(rgb(t.subtle))
                            .flex()
                            .items_center()
                            .justify_center()
                            .typo(Type::MICRO)
                            .font_features(tabular_figures())
                            .text_color(rgb(t.dim))
                            .child(if connected_count > 0 {
                                format!("{connected_count} 已连接")
                            } else {
                                "未连接".to_owned()
                            }),
                    ),
            )
            .when_some(local_parked_id, |d, local_id| {
                d.child(
                    div()
                        .id("env-back-local")
                        .role(Role::Button)
                        .h(px(20.))
                        .px(px(space::SM))
                        .rounded(px(radius::SM))
                        .border_1()
                        .border_color(transparent_black())
                        .cursor_pointer()
                        .hover(move |s| {
                            s.bg(t.sidebar_hover_pill_bg())
                                .border_color(t.sidebar_hover_pill_border())
                        })
                        .flex()
                        .items_center()
                        .gap(px(space::XS))
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.muted))
                        .child(icon("computer", 11., t.icon))
                        .child("切回本机")
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.close_top_dialog(cx);
                            v.switch(local_id, cx);
                        })),
                )
            });

        let mut connected_list = div()
            .id("env-connected-list")
            .px(px(10.))
            .pb(px(10.))
            .max_h(px(300.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(space::MD));

        if connected.is_empty() {
            connected_list = connected_list.child(
                div()
                    .px(px(space::LG))
                    .py(px(space::LG))
                    .rounded(px(radius::LG))
                    .bg(rgb(t.surface))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(space::SM))
                    .typo(Type::CAPTION)
                    .text_color(rgb(t.dim))
                    .child(icon("server", size::ICON_XS, t.dim))
                    .child("尚未连接远程服务器"),
            );
        } else {
            for (idx, item) in connected.into_iter().enumerate() {
                let env_id = item.env_id;
                let dot_color = match item.tone {
                    1 => t.accent,
                    2 => t.warning,
                    3 => t.danger,
                    _ => t.dim,
                };
                let status_color = match item.tone {
                    2 => t.warning,
                    3 => t.danger,
                    _ => t.muted,
                };
                let disconnect_tip = if item.trusted {
                    "断开连接，保留设备信任"
                } else {
                    "断开当前服务"
                };

                let top_row = div()
                    .id(("env-card-select", idx))
                    .role(Role::Button)
                    .px(px(space::LG))
                    .py(px(9.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.sidebar_hover_pill_bg()))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .size(px(size::CONTROL_MD))
                            .flex_shrink_0()
                            .rounded(px(radius::MD))
                            .bg(rgb(t.surface))
                            .border_1()
                            .border_color(rgb(t.subtle))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(
                                if item.is_locked { "lock" } else { "server" },
                                size::ICON_SM,
                                if item.is_locked { t.warning } else { t.icon },
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(space::XXS))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(space::SM))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .typo(Type::BODY_STRONG)
                                            .text_color(rgb(t.text_strong))
                                            .truncate()
                                            .child(item.name),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(space::XS))
                                            .child(
                                                div()
                                                    .size(px(5.))
                                                    .rounded_full()
                                                    .bg(rgb(dot_color)),
                                            )
                                            .child(
                                                div()
                                                    .typo(Type::CAPTION)
                                                    .text_color(rgb(status_color))
                                                    .child(item.status),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family(mono())
                                    .typo(Type::MICRO)
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child(item.host),
                            ),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.close_top_dialog(cx);
                        v.switch(env_id, cx);
                    }));

                let action_cell = |id: SharedString,
                                   glyph: &'static str,
                                   label: &'static str,
                                   tip: &'static str,
                                   enabled: bool,
                                   danger: bool,
                                   left_border: bool| {
                    div()
                        .id(id)
                        .role(Role::Button)
                        .flex_1()
                        .h(px(size::CONTROL_MD))
                        .when(left_border, |d| d.border_l_1().border_color(rgb(t.subtle)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(space::XS))
                        .typo(Type::CAPTION)
                        .text_color(rgb(if danger { t.danger } else { t.muted }))
                        .when(!enabled, |d| d.opacity(opacity::DISABLED))
                        .when(enabled, |d| {
                            d.cursor_pointer().hover_tip(tip, t).hover(move |s| {
                                if danger {
                                    s.bg(rgb(t.danger_bg))
                                } else {
                                    s.bg(t.sidebar_hover_pill_bg())
                                        .text_color(rgb(t.text_strong))
                                }
                            })
                        })
                        .child(icon(glyph, 11., if danger { t.danger } else { t.icon }))
                        .child(label)
                };

                let bar = div()
                    .border_t_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .child(
                        action_cell(
                            SharedString::from(format!("env-log-{idx}")),
                            "history",
                            "日志",
                            "日志记录",
                            item.can_log,
                            false,
                            false,
                        )
                        .when(item.can_log, |d| {
                            d.on_click(cx.listener(move |v, _, _, cx| {
                                v.close_top_dialog(cx);
                                v.switch(env_id, cx);
                                v.show_logs(cx);
                            }))
                        }),
                    )
                    .child(
                        action_cell(
                            SharedString::from(format!("env-reload-{idx}")),
                            "refresh",
                            "重载",
                            "重新加载服务端工作区",
                            item.can_reload,
                            false,
                            true,
                        )
                        .when(item.can_reload, |d| {
                            d.on_click(cx.listener(move |v, _, _, cx| {
                                v.close_top_dialog(cx);
                                v.switch(env_id, cx);
                                v.confirm_reload_server_workspace(cx);
                            }))
                        }),
                    )
                    .child(
                        action_cell(
                            SharedString::from(format!("env-password-{idx}")),
                            "key",
                            "密码",
                            "修改连接密码…",
                            item.can_password,
                            false,
                            true,
                        )
                        .when(item.can_password, |d| {
                            d.on_click(cx.listener(move |v, _, _, cx| {
                                v.close_top_dialog(cx);
                                v.switch(env_id, cx);
                                v.show_login_password_change(cx);
                            }))
                        }),
                    )
                    .child(
                        action_cell(
                            SharedString::from(format!("env-disconnect-{idx}")),
                            "disconnect",
                            "断开",
                            disconnect_tip,
                            true,
                            true,
                            true,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.close_top_dialog(cx);
                            v.switch(env_id, cx);
                            v.leave_server(false, cx);
                        })),
                    );

                let mut server_card = div()
                    .rounded(px(radius::LG))
                    .overflow_hidden()
                    .bg(t.sidebar_active_pill_bg())
                    .border_1()
                    .border_color(t.sidebar_active_pill_border())
                    .shadow(t.sidebar_active_row_shadow())
                    .flex()
                    .flex_col()
                    .child(top_row)
                    .child(bar);

                if item.trusted {
                    server_card = server_card.child(
                        div()
                            .id(("env-forget-device", idx))
                            .role(Role::Button)
                            .h(px(26.))
                            .px(px(space::LG))
                            .border_t_1()
                            .border_color(rgb(t.subtle))
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.danger_bg)).text_color(rgb(t.danger)))
                            .flex()
                            .items_center()
                            .justify_between()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.muted))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(space::SM))
                                    .child(icon("logout", 11., t.danger))
                                    .child("退出登录并取消设备信任"),
                            )
                            .child(icon("forward", 10., t.dim))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.close_top_dialog(cx);
                                v.switch(env_id, cx);
                                v.exit_server(false, true, cx);
                            })),
                    );
                }

                if item.legacy_palette {
                    server_card = server_card.child(
                        div()
                            .id(("env-copy-palette", idx))
                            .role(Role::Button)
                            .px(px(space::LG))
                            .py(px(space::SM))
                            .border_t_1()
                            .border_color(rgb(t.subtle))
                            .cursor_pointer()
                            .hover(move |s| s.bg(t.sidebar_hover_pill_bg()))
                            .flex()
                            .items_center()
                            .gap(px(space::SM))
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.warning))
                            .child(icon("copy", 11., t.warning))
                            .child("复制临时配色命令（旧版服务端）")
                            .on_click(cx.listener(|v, _, _, cx| {
                                let palette = v.theme().terminal_palette();
                                let command =
                                    qterm_runtime::remote::legacy_palette_command(palette);
                                cx.write_to_clipboard(ClipboardItem::new_string(command));
                                v.close_top_dialog(cx);
                                v.message(
                                    "已复制，请在目标终端的 Bash 或 Zsh 中执行，再启动应用",
                                    cx,
                                );
                            })),
                    );
                }

                connected_list = connected_list.child(server_card);
            }
        }

        let mut card = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label("远程服务")
            .w(px(300.))
            .max_h(relative(0.84))
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(connected_list);

        // Quick connect saved servers (not currently connected)
        let recent: Vec<&Entry> = menu
            .saved
            .iter()
            .filter(|e| !self.server_origin_connected(&e.origin))
            .take(4)
            .collect();
        if !recent.is_empty() {
            let mut sec = div()
                .px(px(10.))
                .pt(px(space::MD))
                .pb(px(space::MD))
                .border_t_1()
                .border_color(rgb(t.subtle))
                .flex()
                .flex_col()
                .gap(px(space::XXS))
                .child(
                    div()
                        .px(px(space::SM))
                        .pb(px(space::XXS))
                        .typo(Type::MICRO)
                        .text_color(rgb(t.dim))
                        .child("快速连接"),
                );
            for (idx, entry) in recent.into_iter().enumerate() {
                let origin = entry.origin.clone();
                let host = entry
                    .origin
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .to_owned();
                sec = sec.child(
                    div()
                        .id(("env-recent", idx))
                        .role(Role::Button)
                        .h(px(size::MENU_ROW_DETAIL))
                        .flex_shrink_0()
                        .px(px(space::MD))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(transparent_black())
                        .cursor_pointer()
                        .hover(move |s| {
                            s.bg(t.sidebar_hover_pill_bg())
                                .border_color(t.sidebar_hover_pill_border())
                        })
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(space::MD))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(space::MD))
                                .min_w_0()
                                .flex_1()
                                .child(icon("server", size::ICON_SM, t.dim))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w_0()
                                        .flex_1()
                                        .gap(px(1.))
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
                                                .child(host),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .typo(Type::CAPTION)
                                .text_color(rgb(t.dim))
                                .child("连接"),
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.close_top_dialog(cx);
                            v.connect_saved_server(origin.clone(), cx);
                        })),
                );
            }
            card = card.child(sec);
        }

        // Split 2-column footer
        let footer = div()
            .p(px(space::MD))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .items_center()
            .gap(px(space::SM))
            .child(
                div()
                    .id("env-connect-new")
                    .role(Role::Button)
                    .flex_1()
                    .h(px(size::CONTROL_MD))
                    .rounded(px(radius::MD))
                    .bg(t.sidebar_hover_pill_bg())
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(space::SM))
                    .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                    .text_color(rgb(t.text))
                    .child(icon("plus", size::ICON_XS, t.icon))
                    .child("连接服务器")
                    .on_click(cx.listener(|v, _, _, cx| v.connect_new_server(cx))),
            )
            .child(
                div()
                    .id("env-manage")
                    .role(Role::Button)
                    .flex_1()
                    .h(px(size::CONTROL_MD))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .cursor_pointer()
                    .hover(move |s| {
                        s.bg(t.sidebar_hover_pill_bg())
                            .border_color(t.sidebar_hover_pill_border())
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(space::SM))
                    .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                    .text_color(rgb(t.muted))
                    .child(icon("settings", size::ICON_XS, t.icon))
                    .child("管理服务器")
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.close_top_dialog(cx);
                        v.open_server_manager(false, None, cx);
                    })),
            );
        card = card.child(footer);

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
}
