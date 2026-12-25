//! Top chrome bar, right utility rail, and workspace lock overlay aligned with Tauri UI spec.
use crate::{
    ui::{ButtonTone, action_button, icon, tool},
    workbench::Workbench,
    workspace::model::{self, Action},
};
use gpui::{prelude::*, *};
use qterm_core::domain::workspace::SplitDirection;

impl Workbench {
    pub(crate) fn titlebar(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let mut row = div()
            .flex()
            .items_center()
            .h(px(40.))
            .flex_shrink_0()
            .bg(rgb(t.chrome))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .px_2()
            .gap(px(5.))
            .when(cfg!(target_os = "macos"), |d| d.pl(px(78.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(26.))
                    .px(px(8.))
                    .rounded(px(6.))
                    .bg(t.brand_plate_bg())
                    .border_1()
                    .border_color(t.brand_plate_border())
                    .text_color(rgb(t.text_strong))
                    .text_size(px(12.))
                    .font_weight(FontWeight::BOLD)
                    .child(icon("terminal", 14., t.signature))
                    .child("Qterm"),
            );
        let tabs = &self.env.doc.workspaces;
        let active = tabs
            .iter()
            .position(|w| w.id == self.env.doc.active_workspace_id)
            .unwrap_or(0);
        let has_remote = self.env.remote.is_some() || !self.parked.is_empty();
        let strip = crate::workspace::tabs::Strip::new(width, has_remote, tabs.len(), active);
        let tab_icon_name = if self.env.remote.is_some() {
            "server"
        } else {
            "workspace"
        };
        for w in &tabs[strip.visible.clone()] {
            let current = self.env.doc.active_workspace_id == w.id;
            let unread = model::all(&w.layout)
                .iter()
                .any(|n| self.env.panes.get(model::key(n)).is_some_and(|p| p.unread));
            let id = w.id.clone();
            let menu = id.clone();
            let drop_tab = id.clone();
            let name = w.name.clone();
            let tab_w = strip.tab_width.min(132.);
            row = row.child(
                div()
                    .id(SharedString::from(format!("tab-{id}")))
                    .role(Role::Tab)
                    .aria_label(name.clone())
                    .aria_selected(current)
                    .relative()
                    .when(!self.env.locked, |d| {
                        d.on_drag(self.drag(&id, &name, true), |item, _, _, cx| {
                            cx.new(|_| item.clone())
                        })
                        .drag_over::<crate::workspace::drag::Item>(move |s, _, _, _| {
                            s.bg(rgb(t.accent_bg))
                        })
                        .on_drop(cx.listener(
                            move |v, item: &crate::workspace::drag::Item, _, cx| {
                                v.drop_tab(item, &drop_tab, cx)
                            },
                        ))
                    })
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w_0()
                    .w(px(tab_w))
                    .h(px(28.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .border_1()
                    .border_color(rgb(if current {
                        t.workspace_tab_active_border
                    } else if unread {
                        t.danger
                    } else {
                        t.chrome
                    }))
                    .bg(rgb(if current {
                        t.workspace_tab_active_bg
                    } else {
                        t.chrome
                    }))
                    .when(current, |d| d.shadow(t.tab_active_shadow()))
                    .text_size(px(11.))
                    .font_weight(if current {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if current { t.text_strong } else { t.muted }))
                    .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text_strong)))
                    .child(icon(
                        tab_icon_name,
                        12.,
                        if unread {
                            t.danger
                        } else if current {
                            t.accent
                        } else {
                            t.dim
                        },
                    ))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .when(unread && !current, |d| {
                        d.child(
                            div()
                                .size(px(5.))
                                .rounded_full()
                                .flex_shrink_0()
                                .bg(rgb(t.danger)),
                        )
                    })
                    .when(current, |d| {
                        d.child(
                            div()
                                .absolute()
                                .bottom(px(1.))
                                .left(px(18.))
                                .right(px(18.))
                                .h(px(1.5))
                                .rounded_full()
                                .bg(rgb(t.tab_indicator_color())),
                        )
                    })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if current {
                            if !v.env.locked {
                                v.tab_menu(id.clone(), cx)
                            }
                        } else {
                            v.change(Action::Switch(id.clone()), cx)
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, _, _, cx| {
                            if !v.env.locked {
                                v.tab_menu(menu.clone(), cx)
                            }
                        }),
                    ),
            );
        }
        // Surface parked environments right next to active tabs like Tauri's remote runtime tabs.
        for env in &self.parked {
            let env_id = env.id;
            let env_title = env.title();
            let remote = env.remote.is_some();
            row = row.child(
                div()
                    .id(SharedString::from(format!("env-tab-{env_id}")))
                    .role(Role::Tab)
                    .aria_label(env_title.clone())
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .h(px(28.))
                    .max_w(px(124.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_size(px(10.5))
                    .text_color(rgb(t.muted))
                    .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text_strong)))
                    .child(icon(
                        if remote { "server" } else { "workspace" },
                        12.,
                        if remote { t.accent } else { t.dim },
                    ))
                    .child(div().min_w_0().truncate().child(env_title))
                    .on_click(cx.listener(move |v, _, _, cx| v.switch(env_id, cx))),
            );
        }
        if strip.visible.len() < tabs.len() {
            row = row.child(
                tool("all-tabs", "more", "", t, false)
                    .aria_label("切换工作区")
                    .on_click(cx.listener(|v, _, _, cx| v.workspace_picker(cx))),
            );
        }
        if self.env.doc.workspaces.len() < 10 {
            row = row.child(
                tool("add-tab", "plus", "", t, false)
                    .on_click(cx.listener(|v, _, _, cx| v.change(Action::Add, cx))),
            );
        }
        row = row.child(div().flex_1().h_full().on_mouse_down(
            MouseButton::Left,
            |e, window, _| {
                if e.click_count >= 2 {
                    window.zoom_window()
                } else {
                    window.start_window_move()
                }
            },
        ));
        let server_label = if self.env.remote.is_some() && !strip.compact_origin {
            self.env.title()
        } else {
            String::new()
        };
        row = row.child(
            tool(
                "environments",
                "server",
                server_label,
                t,
                self.env.remote.is_some(),
            )
            .aria_label(format!("服务环境 · {}", self.env.title()))
            .max_w(px(184.))
            .overflow_hidden()
            .on_click(cx.listener(|v, _, _, cx| v.servers(cx))),
        );
        if cfg!(windows) {
            row = row
                .child(
                    tool("win-min", "windowMinimize", "", t, false)
                        .on_click(|_, w, _| w.minimize_window()),
                )
                .child(
                    tool("win-max", "windowMaximize", "", t, false)
                        .on_click(|_, w, _| w.zoom_window()),
                )
                .child(
                    tool("win-close", "close", "", t, false).on_click(cx.listener(
                        |v, _, w, cx| {
                            if v.request_close(w, cx) {
                                w.remove_window()
                            }
                        },
                    )),
                );
        }
        row.into_any_element()
    }

    pub(crate) fn rail(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let locked = self.env.locked;
        let mut rail = div()
            .flex()
            .flex_col()
            .items_center()
            .flex_shrink_0()
            .w(px(62.))
            .gap(px(1.))
            .py(px(6.))
            .bg(rgb(t.chrome))
            .border_l_1()
            .border_color(rgb(t.subtle));
        let item_height = ((height - 96.) / 9.).clamp(36., 46.);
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
            let button_color = if locked { t.text_disabled } else { t.muted };
            let icon_color = if locked { t.text_disabled } else { t.icon };
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("rail-{id}")))
                    .role(Role::Button)
                    .aria_label(label)
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .items_center()
                    .justify_center()
                    .w(px(54.))
                    .h(px(item_height))
                    .rounded(px(7.))
                    .when(!locked, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text_strong)))
                    })
                    .text_size(px(8.5))
                    .line_height(px(10.))
                    .text_color(rgb(button_color))
                    .child(icon(icon_name, 16., icon_color))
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

    pub(crate) fn open_terminal(&mut self, cx: &mut Context<Self>) {
        self.change(
            Action::Split(model::terminal(None, None), SplitDirection::Horizontal),
            cx,
        );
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
                    .w(px(420.))
                    .max_w(relative(0.92))
                    .rounded(px(13.))
                    .bg(t.floating_bg())
                    .border_1()
                    .border_color(t.floating_border())
                    .shadow(t.floating_shadow())
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px_5()
                            .pt_4()
                            .pb_3()
                            .border_b_1()
                            .border_color(rgb(t.border))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text_strong))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(t.dim))
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .p_5()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .p_3()
                                    .rounded(px(8.))
                                    .bg(rgb(t.panel_bg()))
                                    .border_1()
                                    .border_color(rgb(t.border))
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .size(px(36.))
                                            .rounded(px(8.))
                                            .bg(rgb(t.accent_bg))
                                            .border_1()
                                            .border_color(rgb(t.group_heading_border()))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .flex_shrink_0()
                                            .child(icon("lock", 17., t.accent)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.))
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(t.text_strong))
                                                    .child(self.server_status()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(9.5))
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
