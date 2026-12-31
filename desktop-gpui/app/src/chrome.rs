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

// Ultra-snappy critically damped spring (~45 ms settle) so hover boxes, icons,
// and labels respond immediately with a crisp micro-fade and zero perceived lag.
const RAIL_HOVER_SPRING: SpringConfig = SpringConfig::new(3200.0, 113.0, 1.0);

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
        let server_width = size::CONTROL_MD;
        let environment_controls = if history {
            server_width * 2. + space::XXS
        } else {
            server_width
        };
        let available = width - brand - controls - environment_controls - 28. - 10.;
        let tabs = if self.tab_ui.is_sidebar() {
            self.sidebar_title(available, window, cx)
        } else {
            self.workspace_tabs(available, cx)
        };
        let server = self.env.title();
        let status = if self.env.locked {
            self.server_status()
        } else {
            "服务环境".into()
        };
        let environments = div()
            .id("environments")
            .role(Role::Button)
            .aria_label(format!("服务环境 · {server}"))
            .hover_tip(format!("{status} · {server}"), t)
            .w(px(server_width))
            .h(px(size::TAB))
            .flex_shrink_0()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| s.bg(rgb(t.hover)))
            .on_click(cx.listener(|v, _, _, cx| v.servers(cx)))
            .child(icon("server", size::ICON_SM, t.icon))
            .into_any_element();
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
        let divider_left = self.tab_ui.sidebar_inset();
        div()
            .relative()
            .flex()
            .items_center()
            .h(px(size::TITLEBAR))
            .flex_shrink_0()
            .bg(t.chrome_bg())
            .shadow(t.chrome_top_shadow())
            .when(t.high_contrast, |d| {
                d.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left(px(divider_left))
                        .right(px(size::RAIL_WIDTH))
                        .h(px(size::TITLEBAR_DIVIDER))
                        .bg(rgb(t.subtle)),
                )
            })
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
                        .aria_label("日志记录")
                        .hover_tip(
                            if log_enabled {
                                "日志记录"
                            } else {
                                "连接服务器后可查看日志记录"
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
                                .on_click(cx.listener(|v, _, _, cx| v.show_logs(cx)))
                        }),
                )
            })
            .child(environments)
            .child(buttons)
            .into_any_element()
    }

    pub(crate) fn rail(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let locked = self.env.locked;
        let reduced = cx.reduce_motion();
        let mut rail = div()
            .flex()
            .flex_col()
            .items_center()
            .flex_shrink_0()
            .w(px(size::RAIL_WIDTH))
            .gap(px(space::XS))
            .py(px(space::MD))
            .bg(t.sidebar_bg())
            .when(t.high_contrast, |d| {
                d.border_l_1().border_color(rgb(t.subtle))
            });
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
            let hovered = !locked && self.rail_hover == Some(id);
            let base_text = if locked { t.text_disabled } else { t.muted };
            let base_icon = if locked { t.text_disabled } else { t.icon };
            let hover_accent = if locked {
                t.text_disabled
            } else {
                t.segmented_thumb_fg()
            };

            let hover_box = (!locked).then(|| {
                let plate = div()
                    .absolute()
                    .inset_0()
                    .rounded(px(radius::LG))
                    .bg(t.sidebar_hover_pill_bg())
                    .border_1()
                    .border_color(t.sidebar_hover_pill_border());
                if reduced {
                    plate
                        .opacity(if hovered { 1. } else { 0. })
                        .into_any_element()
                } else {
                    plate
                        .with_spring(
                            SharedString::from(format!("rail-hover-box-{id}")),
                            SpringAnimation::new(RAIL_HOVER_SPRING)
                                .to(hovered)
                                .with_epsilon(0.01),
                            |el, op| el.opacity(op.interpolate_clamped(0., 1.)),
                        )
                        .into_any_element()
                }
            });

            let icon_el = if locked || reduced {
                icon(
                    icon_name,
                    size::ICON_LG,
                    if hovered { hover_accent } else { base_icon },
                )
                .into_any_element()
            } else {
                svg()
                    .path(format!("{icon_name}.svg"))
                    .size(px(size::ICON_LG))
                    .flex_shrink_0()
                    .with_spring(
                        SharedString::from(format!("rail-icon-tone-{id}")),
                        SpringAnimation::new(RAIL_HOVER_SPRING)
                            .to(hovered)
                            .with_epsilon(0.01),
                        move |el, phase| {
                            el.text_color(crate::theme::blend_rgb(
                                base_icon,
                                hover_accent,
                                phase.interpolate_clamped(0., 1.),
                            ))
                        },
                    )
                    .into_any_element()
            };

            let label_el = if locked || reduced {
                div()
                    .typo(Type::MICRO)
                    .text_color(rgb(if hovered { hover_accent } else { base_text }))
                    .child(label)
                    .into_any_element()
            } else {
                div()
                    .typo(Type::MICRO)
                    .child(label)
                    .with_spring(
                        SharedString::from(format!("rail-tone-{id}")),
                        SpringAnimation::new(RAIL_HOVER_SPRING)
                            .to(hovered)
                            .with_epsilon(0.01),
                        move |el, phase| {
                            el.text_color(crate::theme::blend_rgb(
                                base_text,
                                hover_accent,
                                phase.interpolate_clamped(0., 1.),
                            ))
                        },
                    )
                    .into_any_element()
            };

            rail = rail.child(
                div()
                    .id(SharedString::from(format!("rail-{id}")))
                    .role(Role::Button)
                    .aria_label(label)
                    .relative()
                    .children(self.guide_anchor(id, true))
                    .children(hover_box)
                    .when(locked, |d| d.hover_tip("解锁后可用", t))
                    .border_1()
                    .border_color(transparent_black())
                    .flex()
                    .flex_col()
                    .gap(px(space::XS))
                    .items_center()
                    .justify_center()
                    .w(px(size::RAIL_ITEM_WIDTH))
                    .h(px(item_height))
                    .rounded(px(radius::LG))
                    .when(!locked, |d| {
                        d.cursor_pointer()
                            .active(|s| s.opacity(crate::design::opacity::PRESSED))
                            .on_hover(cx.listener(move |v, entering: &bool, _, cx| {
                                let changed = if *entering {
                                    let prev = v.rail_hover;
                                    v.rail_hover = Some(id);
                                    prev != Some(id)
                                } else if v.rail_hover == Some(id) {
                                    v.rail_hover = None;
                                    true
                                } else {
                                    false
                                };
                                if changed {
                                    cx.notify();
                                }
                            }))
                    })
                    .child(icon_el)
                    .child(label_el)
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
        self.split(SplitDirection::Horizontal, cx);
    }

    pub(crate) fn lock_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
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
        let loading = self.env.remote.as_ref().is_some_and(|r| r.loading);
        let disconnected = !is_locked && !loading;
        let (title, glyph) = if loading {
            ("正在加载服务端工作区", "server")
        } else if is_locked {
            ("终端已锁定", "lock")
        } else {
            ("服务连接已中断", "disconnect")
        };
        let progress = if loading {
            Some("加载中")
        } else {
            self.unlock_pending.then_some("解锁中")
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
            .bg(t.dialog_header_bg(disconnected))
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
                    .bg(rgb(if disconnected {
                        t.danger_bg
                    } else {
                        t.accent_bg
                    }))
                    .border_1()
                    .border_color(rgb(if disconnected {
                        t.danger
                    } else {
                        t.group_heading_border()
                    }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(
                        glyph,
                        size::ICON_MD,
                        if disconnected { t.danger } else { t.accent },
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
                    } else if loading {
                        "正在读取工作区布局、连接配置和终端会话。"
                    } else if is_locked {
                        "输入主密码以同时解锁终端和凭证库；终端和文件会话继续在后台运行。"
                    } else {
                        "工作区导航与窗口控制仍可使用，请重新验证并恢复服务器工作区。"
                    }),
            );

        if is_locked {
            let field = &self.lock_password;
            let active = self.active && self.lock_screen_accepts_password();
            let mut line = self.field_line(field, active);
            line.placeholder = "输入主密码";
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
                        line.input("lock-password-input", Some("key"), false, cx)
                            .aria_label(password_label)
                            .h(px(size::CONTROL_LG + space::XXS))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|v, e, _, cx| {
                                    v.press_field(e, |v| Some(&mut v.lock_password), cx);
                                }),
                            ),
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
                .when_some(progress, |b, status| {
                    crate::ui::primary_progress(b, status, t, cx)
                })
                .when(progress.is_none(), |b| {
                    b.on_click(cx.listener(move |v, _, _, cx| {
                        if is_locked {
                            v.submit_lock_unlock(cx);
                        } else {
                            v.unlock(cx);
                        }
                    }))
                }),
            );

        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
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
                    .child(footer)
                    .when(progress.is_some(), |card| {
                        card.child(
                            div()
                                .absolute()
                                .inset_0()
                                .occlude()
                                .cursor(CursorStyle::Arrow),
                        )
                    }),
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
