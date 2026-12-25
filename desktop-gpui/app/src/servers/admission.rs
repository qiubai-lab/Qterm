use super::env_menu::EnvMenu;
use crate::{
    design::{Type, Typography, radius, size, space},
    dialogs::{Dialog, Field},
    theme::mono,
    ui::{ButtonTone, HoverTipExt, action_button, feedback_slot, icon, status_badge},
    workbench::Workbench,
};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, MouseButton, Role, canvas, div, fill, prelude::*,
    px, rgb, transparent_black,
};
use qterm_client::{Access, Client, Error};
use std::sync::Arc;
use uuid::Uuid;
use zeroize::Zeroizing;

pub struct ServerLoginDialog {
    pub address_locked: bool,
    pub reveal_password: bool,
}

impl Workbench {
    pub fn servers(&mut self, cx: &mut Context<Self>) {
        if self.dialogs.last().is_some_and(|d| d.env_menu.is_some()) {
            self.dialogs.pop();
            cx.notify();
            return;
        }
        if !self.device_unlocked() {
            self.show(
                Dialog::new("切换运行环境").env_menu(EnvMenu { saved: Vec::new() }),
                cx,
            );
            return;
        }
        self.io(
            cx,
            |host| host.saved_servers(),
            |v, saved, cx| {
                v.show(Dialog::new("切换运行环境").env_menu(EnvMenu { saved }), cx);
            },
        );
    }

    pub(super) fn confirm_reload_server_workspace(&mut self, cx: &mut Context<Self>) {
        self.show(
            Dialog::new("重新加载工作区？")
                .subtitle(self.env.title())
                .description("会丢弃本地尚未保存的布局，服务器上的终端仍会保留。")
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .primary_action("refresh", "重新加载", |v, _, _, cx| {
                    if v.env
                        .queue
                        .as_ref()
                        .is_some_and(|q| q.pending() && q.error.is_none())
                    {
                        v.message("正在保存工作区，请稍后重试", cx);
                        return;
                    }
                    if v.env
                        .tools
                        .values()
                        .any(|t| t.files.dirty() || t.files.unsent())
                    {
                        return v.message("请先保存或放弃文件修改并确认草稿已同步", cx);
                    }
                    v.access_epoch = v.access_epoch.wrapping_add(1);
                    v.pasting = None;
                    v.env.locked = true;
                    v.env.panes.clear();
                    v.env.pause_tools();
                    v.load_server(v.env.id, true, cx);
                }),
            cx,
        );
    }

    pub(super) fn login_form(&mut self, address: String, cx: &mut Context<Self>) {
        let address_locked = !address.is_empty();
        let mut dialog = Dialog::new("连接 Qterm Server")
            .subtitle("验证访问密码以接入远程工作台")
            .server_login_dialog(ServerLoginDialog {
                address_locked,
                reveal_password: false,
            })
            .footer();
        let initial_focus = usize::from(address_locked);
        dialog
            .fields
            .push(Field::new("服务器地址", address, false).required());
        dialog
            .fields
            .push(Field::new("登录密码", String::new(), true).required());
        self.show(
            dialog
                .initial(initial_focus)
                .action("close", "取消", |_, _, _, _| {})
                .primary_action("connect", "登录", |v, f, _, cx| {
                    let address = f[0].take();
                    let password = Zeroizing::new(f[1].take());
                    match qterm_client::endpoint(&address, false) {
                        Ok(_) => v.initialize_server(address, password, false, cx),
                        Err(Error::Unencrypted) => v.show(
                            Dialog::new("连接未加密的服务器？")
                                .subtitle(address.clone())
                                .description(
                                    "HTTP 将明文传送密码和会话凭证。仅在已确认安全的网络使用。",
                                )
                                .footer()
                                .action("close", "取消", |_, _, _, _| {})
                                .danger_filled_action(
                                    "connect",
                                    "继续使用 HTTP",
                                    move |v, _, _, cx| {
                                        v.initialize_server(address, password, true, cx)
                                    },
                                ),
                            cx,
                        ),
                        Err(e) => v.message(e.to_string(), cx),
                    }
                }),
            cx,
        )
    }

    pub(crate) fn server_login_dialog_view(
        &self,
        d: &Dialog,
        login: &ServerLoginDialog,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let addr_value = d
            .fields
            .first()
            .map(|f| f.value().to_owned())
            .unwrap_or_default();
        let is_https = addr_value.trim().starts_with("https://");

        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .px(px(space::XL))
            .py(px(space::LG + 2.))
            .rounded_t(px(radius::XL - 1.))
            .bg(t.dialog_header_bg(false))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .min_w_0()
                    .child(
                        div()
                            .size(px(30.))
                            .flex_shrink_0()
                            .rounded(px(radius::MD))
                            .bg(rgb(t.accent_bg))
                            .border_1()
                            .border_color(rgb(t.group_heading_border()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("server", size::ICON_MD, t.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .min_w_0()
                            .child(
                                div()
                                    .typo(Type::TITLE)
                                    .text_color(rgb(t.text_strong))
                                    .child(d.title.clone()),
                            )
                            .child(
                                div()
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child("验证访问密码以接入远程工作台"),
                            ),
                    ),
            )
            .child(
                div()
                    .id("server-login-close")
                    .role(Role::Button)
                    .aria_label("关闭")
                    .hover_tip("关闭 (Esc)", t)
                    .size(px(size::CONTROL_SM))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                    .child(icon("close", size::ICON_SM, t.muted))
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            );

        let address_block: AnyElement = if login.address_locked {
            let (proto_label, proto_fg, proto_bg, proto_border, proto_icon) = if is_https {
                (
                    "HTTPS",
                    t.accent,
                    t.accent_bg,
                    t.group_heading_border(),
                    "lock",
                )
            } else {
                ("HTTP", t.warning, t.warning_bg, t.warning, "unlock")
            };
            div()
                .flex()
                .flex_col()
                .gap(px(space::XS))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .typo(Type::LABEL)
                                .text_color(rgb(t.muted))
                                .child("服务器地址"),
                        )
                        .child(
                            div()
                                .typo(Type::MICRO)
                                .text_color(rgb(t.dim))
                                .child("已锁定"),
                        ),
                )
                .child(
                    div()
                        .h(px(34.))
                        .px(px(space::MD + 2.))
                        .rounded(px(radius::MD))
                        .bg(rgb(t.raised))
                        .border_1()
                        .border_color(rgb(t.subtle))
                        .flex()
                        .items_center()
                        .gap(px(space::MD))
                        .child(icon(proto_icon, size::ICON_XS, proto_fg))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_family(mono())
                                .typo(Type::BODY)
                                .text_color(rgb(t.text_strong))
                                .child(addr_value),
                        )
                        .child(status_badge(
                            proto_label,
                            None,
                            proto_fg,
                            proto_bg,
                            proto_border,
                        )),
                )
                .into_any_element()
        } else {
            self.render_login_input(
                0,
                &d.fields[0],
                "server",
                "https://server.example.com",
                d.selected == 0,
                false,
                a11y,
                cx,
            )
        };

        let password_block = self.render_login_input(
            1,
            &d.fields[1],
            "key",
            "输入访问密码",
            d.selected == 1,
            login.reveal_password,
            a11y,
            cx,
        );

        let body = div()
            .flex()
            .flex_col()
            .gap(px(space::LG))
            .px(px(space::XL))
            .py(px(space::XL - 2.))
            .child(address_block)
            .child(password_block)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .typo(Type::CAPTION)
                    .text_color(rgb(t.dim))
                    .child(icon("lock", 11., t.dim))
                    .child("登录密码仅用于当前会话认证，不会保存在服务器列表中。"),
            );

        let footer = div()
            .h(px(size::DIALOG_FOOTER))
            .flex_shrink_0()
            .px(px(space::XL))
            .rounded_b(px(radius::XL - 1.))
            .bg(rgb(t.raised))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(feedback_slot(d.error.as_deref(), true, t)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .child(
                        action_button(
                            "server-login-cancel",
                            "close",
                            "取消",
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .h(px(30.))
                        .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
                    )
                    .child(
                        action_button(
                            "server-login-submit",
                            "connect",
                            "登录",
                            ButtonTone::Primary,
                            t,
                            false,
                        )
                        .h(px(30.))
                        .px(px(14.))
                        .on_click(cx.listener(|v, _, w, cx| v.submit_top_dialog(w, cx))),
                    ),
            );

        let card = div()
            .id("server-login-card")
            .role(Role::Dialog)
            .aria_label(d.title.clone())
            .w(px(388.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(body)
            .child(footer);

        let reduced = cx.reduce_motion();
        let closing = d.closing;
        crate::ui::animate_backdrop(
            div()
                .id("server-login-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(t.scrim_bg())
                .when(!closing, |el| {
                    el.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
                    )
                })
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|v, _, _, cx| {
                        if let Some(login) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.server_login_dialog.as_mut())
                            && login.reveal_password
                        {
                            login.reveal_password = false;
                            cx.notify();
                        }
                    }),
                )
                .child(crate::ui::animate_modal_panel(
                    card,
                    if closing {
                        "server-login-exit"
                    } else {
                        "server-login-enter"
                    },
                    closing,
                    reduced,
                )),
            if closing {
                "server-login-scrim-out"
            } else {
                "server-login-scrim-in"
            },
            closing,
            reduced,
        )
        .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_login_input(
        &self,
        index: usize,
        field: &Field,
        icon_name: &'static str,
        placeholder: &'static str,
        active: bool,
        reveal: bool,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let range = field.range();
        let empty = field.text.is_empty() && (!active || self.marked.is_empty());
        let masked = field.secret && !reveal;
        let show_slice = |r: std::ops::Range<usize>| {
            if masked {
                field.visible(r)
            } else {
                field.text[r].to_owned()
            }
        };
        let mut content = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap();
        if active {
            let pre = show_slice(0..range.start);
            let marked = if masked {
                "•".repeat(self.marked.chars().count())
            } else {
                self.marked.to_string()
            };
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
                    d.child(div().bg(rgb(t.selection)).child(show_slice(range.clone())))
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
                    .w(px(1.5))
                    .h(px(16.))
                    .flex_shrink_0(),
                )
                .child(show_slice(range.end..field.text.len()))
                .when(empty, |d| {
                    d.child(div().ml(px(2.)).text_color(rgb(t.dim)).child(placeholder))
                });
        } else if empty {
            content = content.child(div().text_color(rgb(t.dim)).child(placeholder));
        } else {
            content = content.child(show_slice(0..field.text.len()));
        }

        let reveal_button = field.secret.then(|| {
            div()
                .id("server-login-reveal-password")
                .role(Role::Button)
                .aria_label("按住显示明文密码")
                .hover_tip("按住显示明文密码", t)
                .size(px(24.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::SM))
                .cursor_pointer()
                .when(reveal, |d| d.bg(rgb(t.accent_bg)))
                .hover(move |s| s.bg(rgb(t.hover)))
                .child(icon(
                    "contrast",
                    size::ICON_XS,
                    if reveal { t.accent } else { t.muted },
                ))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(login) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.server_login_dialog.as_mut())
                        {
                            login.reveal_password = true;
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|v, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(login) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.server_login_dialog.as_mut())
                        {
                            login.reveal_password = false;
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|v, _, _, cx| {
                        if let Some(login) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.server_login_dialog.as_mut())
                            && login.reveal_password
                        {
                            login.reveal_password = false;
                            cx.notify();
                        }
                    }),
                )
        });

        div()
            .flex()
            .flex_col()
            .gap(px(space::XS))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::XXS))
                    .typo(Type::LABEL)
                    .text_color(rgb(t.muted))
                    .child(
                        div()
                            .typo(Type::LABEL.weight(FontWeight::BOLD))
                            .text_color(rgb(t.danger))
                            .child("∗"),
                    )
                    .child(field.label.clone()),
            )
            .child(
                div()
                    .id(("server-login-field", index))
                    .role(if field.secret {
                        Role::PasswordInput
                    } else {
                        Role::TextInput
                    })
                    .aria_label(field.label.clone())
                    .when(a11y && !field.secret, |d| {
                        d.aria_value(field.value().to_owned())
                    })
                    .when(active, |d| d.aria_active_descendant())
                    .h(px(34.))
                    .pl(px(space::MD + 2.))
                    .pr(px(if field.secret {
                        space::SM
                    } else {
                        space::MD + 2.
                    }))
                    .rounded(px(radius::MD))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(if active { t.focus } else { t.border }))
                    .when(active, |d| d.shadow(t.input_focus_shadow()))
                    .cursor_text()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .typo(Type::BODY)
                    .text_color(rgb(t.text_strong))
                    .when(!masked, |d| d.font_family(mono()))
                    .child(icon(
                        icon_name,
                        size::ICON_SM,
                        if active { t.accent } else { t.muted },
                    ))
                    .child(content)
                    .when_some(reveal_button, |d, btn| d.child(btn))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _, _, cx| {
                            if let Some(d) = view.dialogs.last_mut() {
                                d.selected = index;
                            }
                            view.marked.abandon();
                            cx.notify();
                        }),
                    ),
            )
            .into_any_element()
    }
    fn initialize_server(
        &mut self,
        address: String,
        password: Zeroizing<String>,
        cleartext_confirmed: bool,
        cx: &mut Context<Self>,
    ) {
        // Reading the OS trust store may block. The ordinary IO guard also
        // drops the temporary secret if this environment locks or switches.
        self.io(
            cx,
            move |_| Client::new(&address, cleartext_confirmed).map_err(|e| e.to_string()),
            move |view, client, cx| view.admission(client, Some(password), cx),
        );
    }

    pub(crate) fn admission(
        &mut self,
        client: Arc<Client>,
        password: Option<Zeroizing<String>>,
        cx: &mut Context<Self>,
    ) {
        if std::iter::once(&self.env).chain(&self.parked).any(|e| {
            e.remote.as_ref().is_some_and(|r| {
                r.client.origin() == client.origin()
                    && !matches!(
                        r.access,
                        Access::Expired | Access::Replaced | Access::Closed
                    )
            })
        }) {
            self.message("此服务已连接，请从服务环境切换", cx);
            return;
        }
        let connecting = client.clone();
        let epoch = self.access_epoch;
        let task = self.host.handle.spawn(async move {
            if let Some(password) = password {
                connecting.login(password).await
            } else {
                connecting.takeover().await
            }
        });
        self.message("正在验证服务器与登录权限…", cx);
        cx.spawn(async move |view, cx| {
            let outcome = task.await.unwrap_or(Err(Error::Disconnected));
            let _ = view.update(cx, |v, cx| {
                if epoch != v.access_epoch {
                    client.disconnect();
                    return;
                }
                match outcome {
                    Ok(Access::Occupied) => {
                        let origin = client.origin();
                        v.show(
                            Dialog::new("已有客户端在线")
                                .subtitle(origin.clone())
                                .description(format!(
                                    "接管 {origin} 会立即撤销另一客户端的访问权，保留服务器会话。"
                                ))
                                .footer()
                                .action("close", "取消", |_, _, _, _| {})
                                .primary_action("connect", "确认接管", move |v, _, _, cx| {
                                    v.admission(client, None, cx)
                                }),
                            cx,
                        )
                    }
                    Ok(Access::Ready | Access::Locked) => v.use_client(client, cx),
                    Ok(_) => v.message("服务器登录状态已变化，请重试", cx),
                    Err(error) => {
                        v.login_form(client.origin(), cx);
                        v.message(error.to_string(), cx);
                    }
                }
            });
        })
        .detach();
    }

    pub fn leave_server(&mut self, discard: bool, cx: &mut Context<Self>) {
        let Some(client) = self.remote_client() else {
            return;
        };
        if !discard
            && self
                .env
                .tools
                .values()
                .any(|t| t.files.dirty() || t.files.unsent())
        {
            if self.env.locked {
                self.show(
                    Dialog::new("仍有本机草稿")
                        .subtitle(self.env.title())
                        .description("断开后，未能同步到服务器的草稿将丢失。")
                        .footer()
                        .action("back", "取消", |_, _, _, _| {})
                        .danger_filled_action(
                            "logout",
                            "放弃本机更改并断开",
                            |v, _, _, cx| v.leave_server(true, cx),
                        ),
                    cx,
                );
            } else {
                self.message("请先保存文件或在编辑器中放弃修改，等待草稿同步完成", cx);
            }
            return;
        }
        if !discard && let Some(q) = self.env.queue.as_ref().filter(|q| q.pending()) {
            if q.error.is_some() {
                self.show(
                    Dialog::new("有未保存的工作区更改")
                        .subtitle(self.env.title())
                        .description("断开后将丢弃未保存的本地更改。")
                        .footer()
                        .primary_action("save", "重试保存", |v, _, _, _| v.save())
                        .danger_filled_action("logout", "丢弃并断开", |v, _, _, cx| {
                            v.leave_server(true, cx)
                        }),
                    cx,
                );
            } else {
                self.message("工作区仍在保存，请稍后重试", cx)
            }
            return;
        }
        let id = self.env.id;
        if let Some(local) = self.parked.iter().find(|e| e.remote.is_none()) {
            self.switch(local.id, cx);
        }
        self.parked.retain(|e| e.id != id);
        self.host.handle.spawn(async move {
            if matches!(client.access(), Access::Ready | Access::Locked) {
                let _ = client.logout().await;
            } else {
                client.disconnect()
            }
        });
    }

    pub fn server_lock(&mut self, client: Arc<Client>, cx: &mut Context<Self>) {
        let id = self.env.id;
        self.env.locked = true;
        self.cancel_pointer();
        self.dialogs.clear();
        self.marked.abandon();
        cx.notify();
        let task = self.host.handle.spawn(async move { client.lock().await });
        cx.spawn(async move |view, cx| {
            let result = task.await.unwrap_or(Err(Error::Disconnected));
            if let Err(error) = result {
                let _ = view.update(cx, |v, cx| {
                    if v.env.id == id {
                        v.message(format!("锁定失败 · {error}"), cx)
                    }
                });
            }
        })
        .detach();
    }

    pub fn server_unlock(&mut self, client: Arc<Client>, cx: &mut Context<Self>) {
        match client.access() {
            Access::Locked => self.show(
                Dialog::new("解锁服务端工作区")
                    .subtitle(client.origin())
                    .description("输入主密码以同时解锁终端和凭证库。终端和文件会话继续在后台运行。")
                    .secret("服务器凭证库主密码")
                    .footer()
                    .action("close", "取消", |_, _, _, _| {})
                    .primary_action("key", "解锁", move |v, f, _, cx| {
                        let password = Zeroizing::new(f[0].take());
                        let job = v
                            .host
                            .handle
                            .spawn(async move { client.unlock(password).await });
                        let id = v.env.id;
                        cx.spawn(async move |view, cx| {
                            if let Err(error) = job.await.unwrap_or(Err(Error::Disconnected)) {
                                let _ = view.update(cx, |v, cx| {
                                    if v.env.id == id {
                                        v.unlock(cx);
                                        v.message(error.to_string(), cx)
                                    }
                                });
                            }
                        })
                        .detach();
                    }),
                cx,
            ),
            Access::Ready => self.load_server(self.env.id, false, cx),
            Access::Expired | Access::Closed | Access::Replaced => {
                let address = client.origin();
                self.leave_server(false, cx);
                if self.env.remote.is_none() {
                    self.login_form(address, cx);
                }
            }
            _ => self.servers(cx),
        }
    }

    pub fn api<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        run: impl FnOnce(
            Arc<Client>,
        )
            -> std::pin::Pin<Box<dyn Future<Output = qterm_client::Result<T>> + Send>>
        + Send
        + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let Some(client) = self.remote_client() else {
            return;
        };
        let Ok(scope) = client.scope() else { return };
        let epoch = self.access_epoch;
        let id: Uuid = self.env.id;
        let job = self.host.handle.spawn(run(client));
        cx.spawn(async move |view, cx| {
            let result = job.await.unwrap_or(Err(Error::Disconnected));
            let _ = view.update(cx, |v, cx| {
                if id != v.env.id || v.access_epoch != epoch || scope.is_cancelled() {
                    return;
                }
                match result {
                    Ok(value) => done(v, value, cx),
                    Err(error) => v.message(error.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
