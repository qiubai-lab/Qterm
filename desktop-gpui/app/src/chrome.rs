//! Top chrome bar, right utility rail, and workspace lock overlay.
use crate::{
    design::{Type, Typography, radius, size, space},
    platform::window::{bind_maximize, titlebar_drag_region},
    ui::{ButtonTone, action_button, icon, tip},
    workbench::Workbench,
    workspace::model,
};
use gpui::{prelude::*, *};
use qterm_core::domain::workspace::SplitDirection;

impl Workbench {
    pub(crate) fn titlebar(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let width = f32::from(window.viewport_size().width);
        let t = self.theme();
        let mac = cfg!(target_os = "macos");
        let brand = if mac { 154. } else { 88. };
        let controls = if cfg!(windows) { 164. } else { 48. };
        // On Windows at minimum width, keep the history action in the server menu
        // so the selected workspace can still expand between both arrows.
        let history = !self.parked.is_empty() && (!cfg!(windows) || width >= 552.);
        let log_enabled = !self.env.locked
            && self
                .env
                .remote
                .as_ref()
                .is_some_and(|r| r.access == qterm_client::Access::Ready);
        let server_width = 28.;
        let environment_controls = if history { 58. } else { 28. };
        let available = width - brand - controls - environment_controls - 28. - 10.;
        let tabs = self.workspace_tabs(available, cx);
        let server = self.env.title();
        let status = if self.env.locked {
            self.server_status()
        } else {
            "服务环境".into()
        };
        let mut buttons = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .w(px(controls))
            .pl(px(space::MD))
            .pr(px(space::XS))
            .gap(px(space::XXS));
        let pinned = self.tab_ui.pinned;
        let maximize = if cfg!(windows) && window.is_maximized() {
            ("win-max", "windowRestore", "还原窗口")
        } else {
            ("win-max", "windowMaximize", "最大化窗口")
        };
        for (id, glyph, label) in [
            (
                "win-pin",
                "pin",
                if pinned {
                    "取消窗口置顶"
                } else {
                    "置顶窗口"
                },
            ),
            ("win-min", "windowMinimize", "最小化窗口"),
            maximize,
            ("win-close", "close", "关闭窗口"),
        ] {
            // Linux keeps the system's decorated title bar.
            if id != "win-pin" && !cfg!(windows) {
                continue;
            }
            let active = pinned && id == "win-pin";
            buttons = buttons.child(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .tooltip(tip(label, t))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(size::WINDOW_BUTTON_WIDTH))
                    .h(px(size::TAB))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(if active {
                        rgb(t.accent).into()
                    } else {
                        transparent_black()
                    })
                    .cursor_pointer()
                    .when(id == "win-pin", |d| d.aria_toggled(active.into()))
                    .when(active, |d| d.bg(rgb(t.accent_bg)))
                    .hover(move |s| {
                        s.bg(rgb(if id == "win-close" {
                            t.danger_bg
                        } else {
                            t.hover
                        }))
                    })
                    .child(icon(
                        glyph,
                        if id == "win-max" {
                            size::ICON_XS
                        } else {
                            size::ICON_SM
                        },
                        if active { t.accent } else { t.icon },
                    ))
                    .when_else(id == "win-max", bind_maximize, |button| {
                        button.on_click(cx.listener(move |v, _, w, cx| match id {
                            "win-pin" => v.toggle_pin(w, cx),
                            "win-min" => w.minimize_window(),
                            "win-close" if v.request_close(w, cx) => w.remove_window(),
                            _ => {}
                        }))
                    }),
            );
        }
        div()
            .flex()
            .items_center()
            .h(px(size::TITLEBAR))
            .flex_shrink_0()
            .bg(rgb(t.chrome))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                titlebar_drag_region()
                    .w(px(brand))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::SM))
                            .when(mac, |d| {
                                d.h(px(size::TAB))
                                    .ml(px(space::SM))
                                    .pl(px(72.))
                                    .pr(px(space::MD))
                                    .rounded(px(radius::MD))
                                    .bg(t.brand_plate_bg())
                                    .border_1()
                                    .border_color(t.brand_plate_border())
                            })
                            .when(!mac, |d| d.px(px(space::LG)))
                            .text_color(rgb(if mac { t.muted } else { t.text_strong }))
                            .typo(Type::BODY_STRONG.weight(FontWeight::SEMIBOLD))
                            .child(icon("terminal", size::ICON_SM, t.signature))
                            .child("Qterm"),
                    ),
            )
            .child(tabs)
            .child(titlebar_drag_region().flex_1())
            .when(history, |bar| {
                bar.child(
                    div()
                        .id("access-log")
                        .role(Role::Button)
                        .aria_label("访问记录")
                        .tooltip(tip(
                            if log_enabled {
                                "访问记录"
                            } else {
                                "连接服务器后可查看访问记录"
                            },
                            t,
                        ))
                        .w(px(server_width))
                        .h(px(size::TAB))
                        .rounded(px(radius::MD))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            "history",
                            size::ICON_SM,
                            if log_enabled { t.icon } else { t.text_disabled },
                        ))
                        .when(log_enabled, |d| {
                            d.cursor_pointer()
                                .hover(move |s| s.bg(rgb(t.hover)))
                                .on_click(cx.listener(|v, _, _, cx| v.show_access_log(cx)))
                        }),
                )
            })
            .child(
                div()
                    .id("environments")
                    .role(Role::Button)
                    .aria_label(format!("服务环境 · {server}"))
                    .tooltip(tip(format!("{status} · {server}"), t))
                    .w(px(server_width))
                    .h(px(size::TAB))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(if self.env.remote.is_some() {
                        rgb(t.group_heading_border()).into()
                    } else {
                        transparent_black()
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(self.env.remote.is_some(), |d| d.bg(rgb(t.accent_bg)))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(icon(
                        "server",
                        size::ICON_SM,
                        if self.env.remote.is_some() {
                            t.accent
                        } else {
                            t.icon
                        },
                    ))
                    .on_click(cx.listener(|v, _, _, cx| v.servers(cx))),
            )
            .child(buttons)
            .into_any_element()
    }

    pub(crate) fn rail(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let locked = self.env.locked;
        let mut rail = div()
            .flex()
            .flex_col()
            .items_center()
            .flex_shrink_0()
            .w(px(size::RAIL_WIDTH))
            .gap(px(space::XS))
            .py(px(space::MD))
            .bg(rgb(t.chrome))
            .border_l_1()
            .border_color(rgb(t.subtle));
        // Keep rail buttons at a steady compact height across normal window
        // sizes; only compress when the viewport gets very short.
        let item_height = ((height - 84.) / 9.).clamp(size::RAIL_ITEM_MIN, size::RAIL_ITEM_MAX);
        for (id, icon_name, label) in [
            ("connect", "computer", "连接管理"),
            ("key", "key", "凭证管理"),
            ("files", "files", "文件管理"),
            ("network", "network", "网络管理"),
            ("git", "git", "Git 管理"),
            ("terminal", "terminal", "打开终端"),
            ("lock", "lock", "锁定终端"),
            ("settings", "settings", "系统设置"),
            ("about", "help", "关于"),
        ] {
            if id == "lock" {
                rail = rail.child(div().flex_1());
            }
            let active = !locked && self.rail_active(id);
            let button_color = if locked {
                t.text_disabled
            } else if active {
                t.accent
            } else {
                t.muted
            };
            let icon_color = if locked {
                t.text_disabled
            } else if active {
                t.accent
            } else {
                t.icon
            };
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("rail-{id}")))
                    .role(Role::Button)
                    .aria_label(label)
                    .aria_toggled(active.into())
                    .tooltip(tip(if locked { "解锁后可用" } else { label }, t))
                    .border_1()
                    .border_color(if active {
                        rgb(t.workspace_tab_active_border).into()
                    } else {
                        transparent_black()
                    })
                    .when(active, |d| d.bg(rgb(t.accent_bg)))
                    .flex()
                    .flex_col()
                    .gap(px(space::XS))
                    .items_center()
                    .justify_center()
                    .w(px(size::RAIL_ITEM_WIDTH))
                    .h(px(item_height))
                    .rounded(px(radius::LG))
                    .when(!locked, |d| {
                        d.cursor_pointer().hover(move |s| {
                            if active {
                                s.bg(rgb(t.accent_bg))
                            } else {
                                s.bg(rgb(t.hover)).text_color(rgb(t.text_strong))
                            }
                        })
                    })
                    .typo(Type::MICRO)
                    .text_color(rgb(button_color))
                    .child(icon(icon_name, size::ICON_LG, icon_color))
                    .child(label)
                    .when(!locked, |d| {
                        d.on_click(cx.listener(move |v, _, _, cx| match id {
                            "connect" => v.manage_profiles(cx),
                            "key" => v.credentials(cx),
                            "terminal" => v.open_terminal(cx),
                            "lock" => v.lock(cx),
                            "settings" => v.settings(cx),
                            "about" => v.about(cx),
                            _ => v.open_tool(id, cx),
                        }))
                    }),
            );
        }
        rail.into_any_element()
    }

    fn rail_active(&self, id: &str) -> bool {
        use qterm_core::domain::workspace::LayoutNode;
        if let Some(dialog) = self.dialogs.first() {
            return match id {
                "connect" => {
                    dialog.connection_editor.is_some() || dialog.title.starts_with("连接管理")
                }
                "key" => dialog.credential_manager.is_some() || dialog.title.contains("凭证"),
                "settings" => dialog.settings_editor.is_some() || dialog.title == "系统设置",
                "about" => dialog.title.starts_with("关于"),
                _ => false,
            };
        }
        matches!(
            (id, model::block(&self.env.doc)),
            ("files", LayoutNode::Files { .. })
                | ("git", LayoutNode::Git { .. })
                | ("network", LayoutNode::Network { .. })
        )
    }

    pub(crate) fn open_terminal(&mut self, cx: &mut Context<Self>) {
        self.split(SplitDirection::Horizontal, cx);
    }

    pub(crate) fn lock_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let is_locked = self
            .env
            .remote
            .as_ref()
            .is_none_or(|r| r.access == qterm_client::Access::Locked);
        let title = if is_locked {
            "终端已锁定"
        } else {
            "服务连接已中断"
        };
        let subtitle = if is_locked {
            "输入主密码以同时解锁终端和凭证库"
        } else {
            "请重新验证并恢复服务器工作区"
        };
        let button_label = if is_locked {
            "解锁终端和凭证"
        } else {
            "重新连接"
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(t.canvas))
            .child(
                div()
                    .w(px(400.))
                    .max_w(relative(0.92))
                    .rounded(px(radius::XL))
                    .bg(t.floating_bg())
                    .border_1()
                    .border_color(t.floating_border())
                    .shadow(t.floating_shadow())
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(space::XL))
                            .py(px(space::LG))
                            .border_b_1()
                            .border_color(rgb(t.subtle))
                            .flex()
                            .flex_col()
                            .gap(px(space::XXS))
                            .child(
                                div()
                                    .typo(Type::TITLE)
                                    .text_color(rgb(t.text_strong))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .typo(Type::BODY_SM)
                                    .text_color(rgb(t.dim))
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .p(px(space::XL))
                            .flex()
                            .flex_col()
                            .gap(px(space::LG))
                            .child(
                                div()
                                    .p(px(space::LG))
                                    .rounded(px(radius::LG))
                                    .bg(rgb(t.panel_bg()))
                                    .border_1()
                                    .border_color(rgb(t.subtle))
                                    .flex()
                                    .items_center()
                                    .gap(px(space::LG))
                                    .child(
                                        div()
                                            .size(px(34.))
                                            .rounded(px(radius::MD))
                                            .bg(rgb(t.accent_bg))
                                            .border_1()
                                            .border_color(rgb(t.group_heading_border()))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .flex_shrink_0()
                                            .child(icon("lock", size::ICON_MD, t.accent)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(space::XXS))
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .typo(Type::BODY_STRONG)
                                                    .text_color(rgb(t.text_strong))
                                                    .child(self.server_status()),
                                            )
                                            .child(
                                                div()
                                                    .typo(Type::CAPTION)
                                                    .text_color(rgb(t.muted))
                                                    .child("顶部工作区与窗口控制仍可使用；终端和文件会话继续在后台运行。"),
                                            ),
                                    ),
                            )
                            .child(
                                div().flex().justify_end().child(
                                    action_button(
                                        "unlock",
                                        "unlock",
                                        button_label,
                                        ButtonTone::Primary,
                                        t,
                                        false,
                                    )
                                    .on_click(cx.listener(|v, _, _, cx| v.unlock(cx))),
                                ),
                            ),
                    ),
            )
            .into_any_element()
    }
}
