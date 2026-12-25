//! Tauri-faithful floating EnvironmentMenu (`src/remoteRuntime/EnvironmentMenu.tsx` + `runtimeMenu.css`).
use crate::{
    design::{Type, Typography, motion, opacity, radius, size, space},
    theme::mono,
    ui::icon,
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

impl Workbench {
    pub(crate) fn env_menu_view(&self, menu: &EnvMenu, cx: &mut Context<Self>) -> AnyElement {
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
        let connected_summary = current_remote.is_some() && status_tone == 1;

        let summary = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(7.))
            .py(px(7.))
            .child(
                div()
                    .size(px(26.))
                    .flex_shrink_0()
                    .rounded(px(6.))
                    .bg(rgb(if connected_summary {
                        t.accent_bg
                    } else {
                        t.control_bg()
                    }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(
                        if current_remote.is_none() {
                            "computer"
                        } else if connected_summary {
                            "serverSolid"
                        } else {
                            "server"
                        },
                        14.,
                        if connected_summary { t.accent } else { t.icon },
                    )),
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
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if connected_summary {
                                t.accent
                            } else {
                                t.text_strong
                            }))
                            .truncate()
                            .child(summary_title),
                    )
                    .child(
                        div()
                            .font_family(mono())
                            .text_size(px(9.))
                            .text_color(rgb(t.dim))
                            .truncate()
                            .child(summary_sub),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(9.))
                    .text_color(rgb(status_color))
                    .child(div().size(px(5.)).rounded_full().bg(rgb(status_color)))
                    .child(status_text),
            );

        let mut card = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label("切换运行环境")
            .w(px(244.))
            .max_h(relative(0.84))
            .overflow_hidden()
            .p(px(size::MENU_PADDING))
            .rounded(px(radius::LG))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.tooltip_shadow())
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(summary);

        // Connected / open environments section (when there are parked environments or a remote is open)
        let mut envs: Vec<(Uuid, String, &'static str, bool, bool)> = Vec::new();
        for env in std::iter::once(&self.env).chain(&self.parked) {
            if env.id == self.env.id {
                continue;
            }
            if let Some(remote) = &env.remote {
                let origin = remote.client.origin();
                let name = menu
                    .saved
                    .iter()
                    .find(|e| e.origin == origin)
                    .map_or_else(|| origin.clone(), |e| e.name.clone());
                let (st, tone) = access_status_label(remote.access, env.locked);
                envs.push((env.id, name, st, true, tone == 1));
            } else {
                envs.push((
                    env.id,
                    "本机工作台".to_owned(),
                    if env.locked { "已锁定" } else { "本机" },
                    false,
                    false,
                ));
            }
        }

        if !envs.is_empty() {
            let mut sec = div()
                .mt(px(4.))
                .pt(px(4.))
                .border_t_1()
                .border_color(rgb(t.border))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .px(px(7.))
                        .py(px(3.))
                        .text_size(px(9.))
                        .text_color(rgb(t.dim))
                        .child("已打开环境"),
                );
            for (idx, (id, name, st, is_remote, ok)) in envs.into_iter().enumerate() {
                sec = sec.child(
                    div().flex().items_center().gap(px(2.)).child(
                        div()
                            .id(("env-switch", idx))
                            .role(Role::Button)
                            .flex_1()
                            .min_w_0()
                            .min_h(px(30.))
                            .px(px(7.))
                            .py(px(4.))
                            .rounded(px(5.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(icon(
                                if !is_remote {
                                    "computer"
                                } else if ok {
                                    "serverSolid"
                                } else {
                                    "server"
                                },
                                13.,
                                if ok { t.accent } else { t.icon },
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .text_color(rgb(if ok { t.accent } else { t.text }))
                                            .truncate()
                                            .child(name),
                                    )
                                    .child(
                                        div().text_size(px(9.)).text_color(rgb(t.dim)).child(st),
                                    ),
                            )
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.dialogs.pop();
                                v.switch(id, cx);
                            })),
                    ),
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
                .mt(px(4.))
                .pt(px(4.))
                .border_t_1()
                .border_color(rgb(t.border))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(7.))
                        .py(px(3.))
                        .text_size(px(9.))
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
                        .min_h(px(30.))
                        .px(px(7.))
                        .py(px(4.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgb(t.hover)))
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .child(icon("server", 12., t.icon))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(rgb(t.text))
                                        .truncate()
                                        .child(entry.name.clone()),
                                )
                                .child(
                                    div()
                                        .font_family(mono())
                                        .text_size(px(9.))
                                        .text_color(rgb(t.dim))
                                        .truncate()
                                        .child(entry.origin.clone()),
                                ),
                        )
                        .child(icon("forward", 11., t.dim))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.dialogs.pop();
                            v.login_form(origin.clone(), cx);
                        })),
                );
            }
            card = card.child(sec);
        }

        // Active remote actions (if currently connected to a remote server)
        if let Some(remote) = current_remote {
            let mut sec = div()
                .mt(px(4.))
                .pt(px(4.))
                .border_t_1()
                .border_color(rgb(t.border))
                .flex()
                .flex_col()
                .gap(px(2.));
            if remote.access == Access::Ready {
                if !self.env.locked {
                    sec = sec
                        .child(self.env_menu_row(
                            "env-sessions",
                            "terminal",
                            "保留会话",
                            false,
                            cx.listener(|v, _, _, cx| {
                                v.dialogs.pop();
                                v.session_inventory(cx);
                            }),
                        ))
                        .child(self.env_menu_row(
                            "env-log",
                            "history",
                            "访问记录",
                            false,
                            cx.listener(|v, _, _, cx| {
                                v.dialogs.pop();
                                v.access_log(Default::default(), cx);
                            }),
                        ));
                }
                sec = sec.child(self.env_menu_row(
                    "env-reload",
                    "refresh",
                    "重新加载服务端工作区",
                    false,
                    cx.listener(|v, _, _, cx| {
                        v.dialogs.pop();
                        v.confirm_reload_server_workspace(cx);
                    }),
                ));
            }
            sec = sec.child(self.env_menu_row(
                "env-disconnect",
                "disconnect",
                "断开当前服务",
                true,
                cx.listener(|v, _, _, cx| {
                    v.dialogs.pop();
                    v.leave_server(false, cx);
                }),
            ));
            card = card.child(sec);
        }

        // Server actions footer section
        let actions = div()
            .mt(px(4.))
            .pt(px(4.))
            .border_t_1()
            .border_color(rgb(t.border))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(self.env_menu_row(
                "env-connect-new",
                "connect",
                "连接服务器…",
                false,
                cx.listener(|v, _, _, cx| {
                    v.dialogs.pop();
                    v.open_server_manager(true, None, cx);
                }),
            ))
            .child(self.env_menu_row(
                "env-manage",
                "settings",
                "管理服务器…",
                false,
                cx.listener(|v, _, _, cx| {
                    v.dialogs.pop();
                    v.open_server_manager(false, None, cx);
                }),
            ));
        card = card.child(actions);

        let reduced = cx.reduce_motion();
        let enter_duration = motion::duration(motion::POPOVER, reduced);
        div()
            .id("env-menu-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(size::TITLEBAR + space::XS))
                    .right(px(space::MD))
                    .child(card.with_animation(
                        "env-menu-in",
                        Animation::new(enter_duration).with_easing(ease_out_quint()),
                        move |el, p| {
                            let lift = if reduced { 0. } else { -3.0 * (1.0 - p) };
                            el.top(px(lift))
                                .opacity(opacity::ENTER_FROM + (1. - opacity::ENTER_FROM) * p)
                        },
                    )),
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
            .h(px(size::MENU_ROW))
            .px(px(space::MD))
            .rounded(px(radius::SM))
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(if danger { t.danger_bg } else { t.hover })))
            .flex()
            .items_center()
            .gap(px(7.))
            .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
            .text_color(rgb(if danger { t.danger } else { t.text }))
            .child(icon(
                glyph,
                size::ICON_XS,
                if danger { t.danger } else { t.icon },
            ))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(icon("forward", size::ICON_XS, t.dim))
            .on_click(on_click)
    }
}
