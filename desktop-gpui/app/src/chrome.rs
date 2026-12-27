//! Top chrome bar, right utility rail, and workspace lock overlay.
use crate::{
    design::{Type, Typography, radius, size, space},
    platform::window::{bind_maximize, titlebar_drag_region},
    theme::Theme,
    ui::{ButtonTone, HoverTipExt, action_button, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_core::domain::workspace::SplitDirection;

fn brand_plate(t: Theme) -> Div {
    let right_padding = if cfg!(qterm_dev) {
        space::SM
    } else {
        space::MD
    };
    let wordmark = div()
        .flex()
        .items_center()
        .gap(px(space::XXS))
        .child("Qterm")
        .when(cfg!(qterm_dev), |d| {
            d.child(
                div()
                    .flex_shrink_0()
                    .h(px(Type::MICRO.line))
                    .px(px(space::XXS))
                    .rounded(px(radius::XS))
                    .bg(t.brand_dev_bg())
                    .text_color(rgb(t.signature))
                    .typo(Type::MICRO.weight(FontWeight::SEMIBOLD))
                    .child("DEV"),
            )
        });
    div()
        .flex()
        .items_center()
        .gap(px(space::SM))
        .text_color(rgb(t.text_strong))
        .typo(Type::BODY_STRONG.weight(FontWeight::BOLD))
        .when_else(
            cfg!(any(windows, target_os = "macos")),
            |d| {
                d.h(px(size::TAB))
                    .w(px(size::TITLEBAR_BRAND_WIDTH - space::SM - space::XS))
                    .flex_shrink_0()
                    .justify_center()
                    .ml(px(space::SM))
                    // Center against the full titlebar like the workspace tabs.
                    .when(cfg!(windows), |d| d.mt(px(size::TITLEBAR_DIVIDER)))
                    .pl(px(space::SM + size::TRAFFIC_LIGHT_SPACE))
                    .pr(px(right_padding))
                    .rounded(px(radius::LG))
                    .bg(t.brand_plate_bg())
                    .border_1()
                    .border_color(t.brand_plate_border())
                    .shadow(t.brand_plate_shadow())
            },
            |d| d.px(px(space::LG)),
        )
        .child(icon("terminal", size::ICON_MD, t.signature))
        .child(wordmark)
}

impl Workbench {
    pub(crate) fn titlebar(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let width = f32::from(window.viewport_size().width);
        let t = self.theme();
        let brand = size::TITLEBAR_BRAND_WIDTH;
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
                    .hover_tip(label, t)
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
            .border_b(px(size::TITLEBAR_DIVIDER))
            .border_color(rgb(t.subtle))
            .child(
                titlebar_drag_region()
                    .w(px(brand))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .child(brand_plate(t)),
            )
            .child(tabs)
            .child(titlebar_drag_region().flex_1())
            .when(history, |bar| {
                bar.child(
                    div()
                        .id("access-log")
                        .role(Role::Button)
                        .aria_label("访问记录")
                        .hover_tip(
                            if log_enabled {
                                "访问记录"
                            } else {
                                "连接服务器后可查看访问记录"
                            },
                            t,
                        )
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
                    .hover_tip(format!("{status} · {server}"), t)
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
                            self.server_icon_color(&server).unwrap_or(t.accent)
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
                    .children(self.guide_anchor(id, true))
                    .when(locked, |d| d.hover_tip("解锁后可用", t))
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
        let Some(dialog) = self.dialogs.first() else {
            return false;
        };
        match id {
            "connect" => dialog.connection_editor.is_some() || dialog.title.starts_with("连接管理"),
            "key" => dialog.credential_manager.is_some() || dialog.title.contains("凭证"),
            "settings" => dialog.settings_editor.is_some() || dialog.title == "系统设置",
            "about" => dialog.about_dialog || dialog.title.starts_with("关于"),
            _ => false,
        }
    }

    pub(crate) fn open_terminal(&mut self, cx: &mut Context<Self>) {
        self.split(SplitDirection::Horizontal, cx);
    }

    pub(crate) fn lock_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        // When an unlock/login modal dialog is active, render only the clean canvas
        // backdrop so two lock cards never stack or offset behind the modal.
        if !self.dialogs.is_empty() {
            return div().flex_1().bg(rgb(t.canvas)).into_any_element();
        }
        let is_locked = self
            .env
            .remote
            .as_ref()
            .is_none_or(|r| r.access == qterm_client::Access::Locked);
        let remote_origin = self.env.remote.as_ref().map(|r| r.client.origin());
        let http_unlock = is_locked
            && remote_origin
                .as_deref()
                .is_some_and(|s| s.starts_with("http://"));
        let title = if is_locked {
            "终端已锁定"
        } else {
            "服务连接已中断"
        };
        let subtitle = if let Some(origin) = remote_origin {
            origin
        } else if is_locked {
            "输入主密码以同时解锁终端和凭证库".to_owned()
        } else {
            "请重新验证并恢复服务器工作区".to_owned()
        };
        let password_label = if self.env.remote.is_some() {
            "服务器凭证库主密码"
        } else {
            "主密码"
        };

        let header = div()
            .px(px(space::XL))
            .py(px(space::LG + 2.))
            .rounded_t(px(radius::XL - 1.))
            .bg(t.dialog_header_bg(!is_locked))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .flex()
            .items_center()
            .gap(px(space::MD))
            .child(
                div()
                    .size(px(30.))
                    .flex_shrink_0()
                    .rounded(px(radius::MD))
                    .bg(rgb(if is_locked { t.accent_bg } else { t.danger_bg }))
                    .border_1()
                    .border_color(rgb(if is_locked {
                        t.group_heading_border()
                    } else {
                        t.danger
                    }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(
                        if is_locked { "lock" } else { "disconnect" },
                        size::ICON_MD,
                        if is_locked { t.accent } else { t.danger },
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .typo(Type::TITLE)
                            .text_color(rgb(t.text_strong))
                            .child(title),
                    )
                    .child(
                        div()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.dim))
                            .truncate()
                            .child(subtitle),
                    ),
            );

        let mut body = div()
            .px(px(space::XL))
            .py(px(space::XL - 2.))
            .flex()
            .flex_col()
            .gap(px(space::LG))
            .child(
                div()
                    .typo(Type::BODY_SM)
                    .line_height(px(18.))
                    .text_color(rgb(if http_unlock { t.warning } else { t.muted }))
                    .child(if http_unlock {
                        crate::servers::admission::HTTP_UNLOCK_WARNING
                    } else if is_locked {
                        "输入主密码以同时解锁终端和凭证库；终端和文件会话继续在后台运行。"
                    } else {
                        "顶部工作区与窗口控制仍可使用；请重新验证并恢复服务器工作区。"
                    }),
            );

        if is_locked {
            let field = &self.lock_password;
            let active = self.active && self.popover.is_none();
            let range = field.range();
            let empty = field.text.is_empty() && (!active || self.marked.is_empty());
            let mut content = div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap();
            if active {
                let pre = field.visible(0..range.start);
                let marked = "•".repeat(self.marked.chars().count());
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
                            move |bounds, _, window, _| {
                                window.paint_quad(fill(bounds, rgb(t.accent)))
                            },
                        )
                        .w(px(1.5))
                        .h(px(16.))
                        .flex_shrink_0(),
                    )
                    .child(field.visible(range.end..field.text.len()))
                    .when(empty, |d| {
                        d.child(div().ml(px(2.)).text_color(rgb(t.dim)).child("输入主密码"))
                    });
            } else if empty {
                content = content.child(div().text_color(rgb(t.dim)).child("输入主密码"));
            } else {
                content = content.child(field.visible(0..field.text.len()));
            }
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::XS))
                    .child(
                        div()
                            .typo(Type::LABEL)
                            .text_color(rgb(t.muted))
                            .child(password_label),
                    )
                    .child(
                        div()
                            .id("lock-password-input")
                            .role(Role::PasswordInput)
                            .aria_label(password_label)
                            .h(px(34.))
                            .px(px(space::MD + 2.))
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
                            .child(icon(
                                "key",
                                size::ICON_SM,
                                if active { t.accent } else { t.muted },
                            ))
                            .child(content),
                    ),
            );
        }

        let footer = div()
            .h(px(50.))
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
            .child(div().flex_1().min_w_0().child(crate::ui::feedback_slot(
                self.lock_error.as_deref(),
                true,
                t,
            )))
            .child(
                action_button(
                    "unlock",
                    if is_locked { "unlock" } else { "connect" },
                    if is_locked { "解锁" } else { "重新连接" },
                    ButtonTone::Primary,
                    t,
                    false,
                )
                .h(px(30.))
                .px(px(14.))
                .on_click(cx.listener(move |v, _, _, cx| {
                    if is_locked {
                        v.submit_lock_unlock(cx);
                    } else {
                        v.unlock(cx);
                    }
                })),
            );

        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(t.canvas))
            .child(
                div()
                    .w(px(396.))
                    .max_w(relative(0.92))
                    .overflow_hidden()
                    .rounded(px(radius::XL))
                    .bg(t.floating_bg())
                    .border_1()
                    .border_color(t.floating_border())
                    .shadow(t.floating_shadow())
                    .flex()
                    .flex_col()
                    .child(header)
                    .child(body)
                    .child(footer),
            )
            .into_any_element()
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use super::{Theme, brand_plate, size, space};
    use gpui::{Styled, px};
    use qterm_core::domain::settings::AppTheme;

    #[test]
    fn custom_titlebar_wraps_brand_in_themed_plate() {
        for preset in [AppTheme::Dark, AppTheme::Light, AppTheme::Cyberpunk] {
            let theme = Theme::from(preset);
            for t in [theme, theme.contrasting(theme.contrast_palette())] {
                let mut plate = brand_plate(t);
                let style = plate.style();
                assert_eq!(style.background, Some(t.brand_plate_bg().into()));
                assert_eq!(style.border_color, Some(t.brand_plate_border().into()));
                assert_eq!(style.border_widths.top, Some(px(1.).into()));
                assert_eq!(
                    style.box_shadow.as_ref().unwrap().is_empty(),
                    t.high_contrast
                );
                assert_eq!(style.size.height, Some(px(size::TAB).into()));
                let width = if cfg!(qterm_dev) { 98. } else { 78. };
                assert_eq!(
                    style.size.width,
                    Some(px(width + size::TRAFFIC_LIGHT_SPACE).into())
                );
                assert_eq!(style.margin.left, Some(px(space::SM).into()));
                #[cfg(windows)]
                assert_eq!(style.padding.left, Some(px(space::SM).into()));
            }
        }
    }
}
