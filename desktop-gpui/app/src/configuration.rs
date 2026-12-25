use crate::{
    design::{Type, Typography, radius, size, space},
    dialogs::Dialog,
    settings::controls::spring_switch,
    theme::{Theme, mono, tabular_figures},
    ui::{ButtonTone, HoverTipExt, action_button, badge, icon, status_badge, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

impl Workbench {
    pub(crate) fn backup(&mut self, cx: &mut Context<Self>) {
        self.show(
            Dialog::new("创建配置备份")
                .description("将连接、加密凭证库、已知主机、规则和设备设置复制到新目录。请选择受保护的位置。临时会话、草稿与缓存不包含在内。")
                .footer()
                .danger_action("close", "取消", |_, _, _, _| {})
                .primary_action("files", "选择备份位置", |v, _, _, cx| {
                    v.pick_paths(true, false, cx, |v, mut paths, cx| {
                        if v.env
                            .queue
                            .as_ref()
                            .is_none_or(|q| q.pending() || q.error.is_some())
                        {
                            return v.message("工作区尚未保存，请等待保存或处理错误", cx);
                        }
                        let parent = paths.remove(0);
                        v.io(
                            cx,
                            move |h| h.backup(&parent),
                            |v, path, cx| {
                                v.show(
                                    Dialog::new("已创建独立备份")
                                        .description(path.display().to_string())
                                        .footer()
                                        .action("close", "关闭", |_, _, _, _| {})
                                        .primary_action("files", "查看备份", move |_, _, _, cx| {
                                            cx.reveal_path(&path)
                                        }),
                                    cx,
                                )
                            },
                        )
                    })
                }),
            cx,
        )
    }

    pub fn about(&mut self, cx: &mut Context<Self>) {
        let version = env!("CARGO_PKG_VERSION");
        let dialog = Dialog::new(format!("关于 Qterm GPUI  v{version}"))
            .about_mode()
            .footer()
            .action("settings", "系统设置", |v, _, _, cx| v.settings(cx))
            .primary_action("check", "关闭", |_, _, _, _| {});
        self.show(dialog, cx);
    }

    pub(crate) fn about_dialog_view(&self, d: &Dialog, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let version = env!("CARGO_PKG_VERSION");
        let auto_check = self.env.settings.updates.auto_check_on_startup;
        let is_local = self.env.remote.is_none();
        let root_path = self.host.root.clone();
        let root_display = root_path.display().to_string();

        let keycap = |text: &'static str, t: Theme| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .h(px(18.))
                .px(px(5.))
                .rounded(px(radius::SM))
                .bg(rgb(t.raised))
                .border_1()
                .border_color(rgb(t.border))
                .shadow(t.button_surface_shadow(false))
                .font_family(mono())
                .font_features(tabular_figures())
                .typo(Type::MICRO)
                .text_color(rgb(t.text_strong))
                .child(text)
        };

        let shortcut_cell = |label: &'static str, keys: &[&'static str], t: Theme| {
            let mut kbd_row = div().flex().items_center().gap(px(2.)).flex_shrink_0();
            for &k in keys {
                kbd_row = kbd_row.child(keycap(k, t));
            }
            div()
                .flex_1()
                .min_w_0()
                .h(px(26.))
                .px(px(space::MD))
                .rounded(px(radius::SM))
                .bg(rgb(t.surface))
                .border_1()
                .border_color(rgb(t.subtle))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(space::SM))
                .child(
                    div()
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.muted))
                        .truncate()
                        .child(label),
                )
                .child(kbd_row)
        };

        let shortcuts: [(&'static str, &[&'static str]); 6] = if cfg!(target_os = "macos") {
            [
                ("新建工作区", &["⌘", "T"]),
                ("左右分屏", &["⌘", "D"]),
                ("关闭面板", &["⌘", "W"]),
                ("切换工作区", &["Ctrl", "Tab"]),
                ("终端菜单", &["⇧", "F10"]),
                ("系统设置", &["⌘", ","]),
            ]
        } else {
            [
                ("新建工作区", &["Ctrl", "Shift", "T"]),
                ("左右分屏", &["Ctrl", "Shift", "D"]),
                ("关闭面板", &["Ctrl", "W"]),
                ("切换工作区", &["Ctrl", "Tab"]),
                ("终端菜单", &["Shift", "F10"]),
                ("系统设置", &["Ctrl", ","]),
            ]
        };

        // 1. Clean Brand Header
        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::LG))
            .px(px(space::XL))
            .py(px(14.))
            .bg(rgb(t.surface))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD + 2.))
                    .min_w_0()
                    .child(
                        div()
                            .size(px(34.))
                            .rounded(px(radius::MD))
                            .bg(rgb(t.raised))
                            .border_1()
                            .border_color(rgb(t.border))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon("terminal", 17., t.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(space::SM))
                                    .child(
                                        div()
                                            .typo(Type::TITLE)
                                            .text_color(rgb(t.text_strong))
                                            .child("Qterm"),
                                    )
                                    .child(
                                        badge(format!("v{version}"), t.muted, t.raised, t.subtle)
                                            .font_family(mono())
                                            .font_features(tabular_figures()),
                                    ),
                            )
                            .child(
                                div()
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child("高性能原生桌面工作台 · SSH / SFTP / Git / 远程服务"),
                            ),
                    ),
            )
            .child(
                tool("dialog-dismiss", "close", "", t, false)
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            );

        // 2. Environment & Config Metadata Card
        let path_for_reveal = root_path.clone();
        let path_for_copy = root_display.clone();
        let config_row = div()
            .h(px(38.))
            .px(px(space::LG))
            .border_b_1()
            .border_color(rgb(t.subtle))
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
                    .child(icon("files", size::ICON_SM, t.icon))
                    .child(
                        div()
                            .flex_shrink_0()
                            .typo(Type::LABEL)
                            .text_color(rgb(t.muted))
                            .child("配置目录"),
                    )
                    .child(
                        div()
                            .id("about-config-path")
                            .hover_tip(root_display.clone(), t)
                            .min_w_0()
                            .flex_1()
                            .font_family(mono())
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.text_strong))
                            .truncate()
                            .child(root_display),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::XS))
                    .flex_shrink_0()
                    .child(
                        tool("about-copy-path", "copy", "", t, false).on_click(cx.listener(
                            move |v, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    path_for_copy.clone(),
                                ));
                                if let Some(top) = v.dialogs.last_mut() {
                                    top.error = Some("已复制配置目录路径".into());
                                }
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        crate::ui::tool_with_hint(
                            "about-open-path",
                            "externalLink",
                            "",
                            t,
                            false,
                            "在文件管理器中打开",
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.reveal_path(&path_for_reveal);
                        })),
                    ),
            );

        let update_row = div()
            .id("about-update-toggle")
            .h(px(38.))
            .px(px(space::LG))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .when(is_local, |row| {
                row.cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        let next = !v.env.settings.updates.auto_check_on_startup;
                        v.save_update_preference(next, cx);
                    }))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .child(icon("refresh", size::ICON_SM, t.icon))
                    .child(
                        div()
                            .typo(Type::LABEL)
                            .text_color(rgb(t.muted))
                            .child("启动检查更新"),
                    )
                    .child(status_badge(
                        if auto_check { "已开启" } else { "已关闭" },
                        Some(if auto_check { t.accent } else { t.dim }),
                        if auto_check { t.accent } else { t.muted },
                        if auto_check { t.accent_bg } else { t.raised },
                        if auto_check {
                            t.group_heading_border()
                        } else {
                            t.border
                        },
                    )),
            )
            .when(is_local, |row| {
                row.child(spring_switch("about-auto-update-sw", auto_check, false, t))
            });

        let meta_row = |label: &'static str, value: AnyElement, border_bottom: bool| {
            div()
                .h(px(34.))
                .px(px(space::LG))
                .when(border_bottom, |r| {
                    r.border_b_1().border_color(rgb(t.subtle))
                })
                .flex()
                .items_center()
                .gap(px(space::LG))
                .child(
                    div()
                        .w(px(64.))
                        .flex_shrink_0()
                        .typo(Type::LABEL)
                        .text_color(rgb(t.dim))
                        .child(label),
                )
                .child(div().flex_1().min_w_0().child(value))
        };

        let repo_link = div()
            .id("about-repo-link")
            .role(Role::Link)
            .aria_label("打开项目主页 github.com/qiubai-lab/Qterm")
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .font_family(mono())
            .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
            .text_color(rgb(t.accent))
            .hover(|s| s.underline())
            .child("github.com/qiubai-lab/Qterm")
            .child(icon("externalLink", 11., t.accent))
            .on_click(cx.listener(|_, _, _, cx| {
                cx.open_url("https://github.com/qiubai-lab/Qterm");
            }));

        let project_card = div()
            .rounded(px(radius::LG))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.subtle))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(meta_row(
                "作者",
                div()
                    .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                    .text_color(rgb(t.text_strong))
                    .child("秋白")
                    .into_any_element(),
                true,
            ))
            .child(meta_row("项目地址", repo_link.into_any_element(), true))
            .child(meta_row(
                "开源许可",
                div()
                    .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                    .text_color(rgb(t.text_strong))
                    .child("GNU GPL v3.0")
                    .into_any_element(),
                false,
            ));

        let info_card = div()
            .rounded(px(radius::LG))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.subtle))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(config_row)
            .child(update_row);

        // 3. Shortcuts 2-Column Keycap Grid
        let mut shortcuts_grid = div().flex().flex_col().gap(px(space::XS));
        for pair in shortcuts.chunks(2) {
            let mut row = div().flex().items_center().gap(px(space::SM));
            for &(label, keys) in pair {
                row = row.child(shortcut_cell(label, keys, t));
            }
            shortcuts_grid = shortcuts_grid.child(row);
        }

        let shortcuts_card = div()
            .rounded(px(radius::LG))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.subtle))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(space::SM))
            .child(
                div()
                    .px(px(space::XXS))
                    .typo(Type::MICRO)
                    .text_color(rgb(t.dim))
                    .child("常用快捷键"),
            )
            .child(shortcuts_grid);

        let body = div()
            .flex()
            .flex_col()
            .px(px(space::XL))
            .py(px(14.))
            .gap(px(space::MD))
            .child(project_card)
            .child(info_card)
            .child(shortcuts_card);

        // 4. Clean 48px Footer
        let status_note = d.error.as_deref();
        let footer = div()
            .h(px(size::DIALOG_FOOTER))
            .px(px(space::XL))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::LG))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(size::FEEDBACK_LINE))
                    .flex()
                    .items_center()
                    .typo(Type::CAPTION)
                    .text_color(rgb(if status_note.is_some() {
                        t.accent
                    } else {
                        t.dim
                    }))
                    .truncate()
                    .child(
                        status_note
                            .unwrap_or("GPUI 0.3 · Native Desktop")
                            .to_owned(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .child(
                        action_button(
                            "about-settings",
                            "settings",
                            "系统设置",
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .on_click(cx.listener(|v, _, w, cx| {
                            v.dismiss(w, cx);
                            v.settings(cx);
                        })),
                    )
                    .child(
                        action_button("about-close", "check", "关闭", ButtonTone::Primary, t, true)
                            .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
                    ),
            );

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(d.title.clone())
            .flex()
            .flex_col()
            .w(px(476.))
            .max_w(relative(0.92))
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
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(t.scrim_bg())
                .occlude()
                .when(!closing, |el| {
                    el.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
                    )
                })
                .child(crate::ui::animate_modal_panel(
                    panel,
                    if closing {
                        "about-dialog-out"
                    } else {
                        "about-dialog-in"
                    },
                    closing,
                    reduced,
                )),
            if closing {
                "about-scrim-out"
            } else {
                "about-scrim-in"
            },
            closing,
            reduced,
        )
        .into_any_element()
    }

    pub fn guide(&mut self, cx: &mut Context<Self>) {
        let modifier = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+Shift+"
        };
        let close = if cfg!(target_os = "macos") {
            "⌘W"
        } else {
            "Ctrl+W"
        };
        let version = env!("CARGO_PKG_VERSION");
        self.show(Dialog::new(format!("Qterm GPUI  {version}")).description(format!(
            "顶部标签切换工作区，右侧工具栏打开面板。拖动面板标题可以调整布局。\n\n{modifier}T    新建工作区\n{modifier}D    左右分屏\n{close}    关闭面板\nShift+F10    终端菜单\n\n本机和每台服务器独立保存连接、凭证与工作区。"))
            .action("terminal","进入工作区",|_,_,_,_|{})
            .action("connect","选择或添加 SSH 连接",|v,_,_,cx|v.connections(cx))
            .action("server","连接 Qterm 服务器",|v,_,_,cx|v.servers(cx))
            .action("key","管理凭证库",|v,_,_,cx|v.credentials(cx)),cx)
    }
}
