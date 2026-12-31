use crate::{
    design::{Type, Typography, radius, size, space},
    dialogs::Dialog,
    settings::controls::spring_switch,
    theme::{Theme, mono, tabular_figures},
    ui::{ButtonTone, HoverTipExt, action_button, icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

const GITHUB_REPO: &str = "qiubai-lab/Qterm";
const GITHUB_REPO_URL: &str = "https://github.com/qiubai-lab/Qterm";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum UpdateCheckState {
    #[default]
    Idle,
    Checking,
    Latest,
    Available {
        version: String,
        url: String,
    },
    Error(String),
}

impl Workbench {
    pub(crate) fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if matches!(self.update_check, UpdateCheckState::Checking) {
            return;
        }
        self.update_check_seq = self.update_check_seq.wrapping_add(1);
        let seq = self.update_check_seq;
        self.update_check = UpdateCheckState::Checking;
        cx.notify();

        let current = env!("CARGO_PKG_VERSION").to_owned();
        let user_agent = format!("Qterm-Desktop/{current}");
        let job = self.host.handle.spawn(async move {
            qterm_client::latest_github_release(GITHUB_REPO, &user_agent).await
        });
        cx.spawn(async move |this, cx| {
            let result = match job.await {
                Ok(inner) => inner,
                Err(_) => Err("检查任务被取消".to_owned()),
            };
            let _ = this.update(cx, |v, cx| {
                if v.update_check_seq != seq {
                    return;
                }
                v.update_check = match result {
                    Ok(release) => {
                        if qterm_client::is_newer_version(&current, &release.tag_name) {
                            UpdateCheckState::Available {
                                version: release.tag_name,
                                url: release.html_url,
                            }
                        } else {
                            UpdateCheckState::Latest
                        }
                    }
                    Err(err) => UpdateCheckState::Error(err),
                };
                cx.notify();
            });
        })
        .detach();
    }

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
        let dialog = Dialog::new(format!("关于 {}  v{version}", crate::APP_TITLE))
            .about_mode()
            .footer()
            .action("refresh", "重新引导", |v, _, _, cx| v.guide(cx))
            .action("settings", "系统设置", |v, _, _, cx| v.settings(cx))
            .primary_action("check", "关闭", |_, _, _, _| {})
            .initial(2);
        self.show(dialog, cx);
    }

    pub(crate) fn about_dialog_view(&self, d: &Dialog, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let version = env!("CARGO_PKG_VERSION");
        let auto_check = self.app_settings.updates.auto_check_on_startup;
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
                .bg(rgb(t.canvas))
                .border_1()
                .border_color(rgb(t.subtle))
                .font_family(mono())
                .font_features(tabular_figures())
                .typo(Type::MICRO)
                .text_color(rgb(t.text))
                .child(text)
        };

        let shortcut_cell = |label: &'static str, keys: &[&'static str], t: Theme| {
            let mut kbd_row = div()
                .flex()
                .items_center()
                .gap(px(space::XXS))
                .flex_shrink_0();
            for &k in keys {
                kbd_row = kbd_row.child(keycap(k, t));
            }
            div()
                .flex_1()
                .min_w_0()
                .h(px(24.))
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

        // 1. Brand Hero Header (Scheme 1)
        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::LG))
            .px(px(space::XL))
            .py(px(space::LG + 2.))
            .bg(t.dialog_header_bg(false))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::LG))
                    .min_w_0()
                    .child(
                        div()
                            .size(px(40.))
                            .rounded(px(radius::LG))
                            .bg(t.sidebar_active_pill_bg())
                            .border_1()
                            .border_color(t.sidebar_active_pill_border())
                            .shadow(t.sidebar_active_row_shadow())
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon("terminalPrompt", 18., t.text_strong)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(space::XXS))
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
                                        div()
                                            .h(px(18.))
                                            .px(px(space::SM))
                                            .rounded(px(radius::SM))
                                            .bg(rgb(t.canvas))
                                            .border_1()
                                            .border_color(rgb(t.subtle))
                                            .flex()
                                            .items_center()
                                            .font_family(mono())
                                            .font_features(tabular_figures())
                                            .typo(Type::MICRO)
                                            .text_color(rgb(t.muted))
                                            .child(format!("v{version}")),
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
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(space::SM))
                    .child(
                        div()
                            .id("about-replay")
                            .role(Role::Button)
                            .h(px(size::CONTROL_MD))
                            .px(px(space::MD + 2.))
                            .rounded(px(radius::MD))
                            .border_1()
                            .border_color(rgb(if d.selected == 0 { t.focus } else { t.subtle }))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                            .text_color(rgb(t.muted))
                            .hover(move |s| {
                                s.bg(t.sidebar_hover_pill_bg())
                                    .text_color(rgb(t.text_strong))
                            })
                            .child("重新引导")
                            .on_click(cx.listener(|v, _, w, cx| v.finish(Some(0), w, cx))),
                    )
                    .child(
                        tool("dialog-dismiss", "close", "", t, false)
                            .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
                    ),
            );

        // 2. Software Update Hub Card (zero-shift status line + C-scheme Check Updates button)
        let checking = matches!(self.update_check, UpdateCheckState::Checking);
        let check_label = match &self.update_check {
            UpdateCheckState::Checking => "检查中…",
            UpdateCheckState::Error(_) => "重试检查",
            _ => "检查更新",
        };
        let status_line: AnyElement = match &self.update_check {
            UpdateCheckState::Idle => div()
                .typo(Type::CAPTION)
                .text_color(rgb(t.dim))
                .child(format!("当前版本 v{version} · 点击右侧立即检查"))
                .into_any_element(),
            UpdateCheckState::Checking => div()
                .flex()
                .items_center()
                .gap(px(space::SM))
                .typo(Type::CAPTION)
                .text_color(rgb(t.muted))
                .child(icon("spinner", size::ICON_XS, t.muted))
                .child("正在检查 GitHub Releases…")
                .into_any_element(),
            UpdateCheckState::Latest => div()
                .flex()
                .items_center()
                .gap(px(space::SM))
                .typo(Type::CAPTION)
                .text_color(rgb(t.success_ink()))
                .child(
                    div()
                        .size(px(6.))
                        .rounded_full()
                        .bg(rgb(t.success_ink()))
                        .flex_shrink_0(),
                )
                .child(format!("当前已是最新版本 (v{version})"))
                .into_any_element(),
            UpdateCheckState::Available {
                version: latest,
                url,
            } => {
                let open_url = url.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::SM))
                            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                            .text_color(rgb(t.segmented_thumb_fg()))
                            .child(
                                div()
                                    .size(px(6.))
                                    .rounded_full()
                                    .bg(rgb(t.segmented_thumb_fg()))
                                    .flex_shrink_0(),
                            )
                            .child(format!("发现新版本 {latest}")),
                    )
                    .child(
                        div()
                            .id("about-open-release")
                            .role(Role::Link)
                            .h(px(20.))
                            .px(px(space::MD))
                            .rounded_full()
                            .bg(rgb(t.surface))
                            .border_1()
                            .border_color(rgb(t.border))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(space::XS))
                            .typo(Type::MICRO)
                            .text_color(rgb(t.text_strong))
                            .hover(move |s| s.bg(t.sidebar_hover_pill_bg()))
                            .child(icon("upgradeCircle", 11., t.text_strong))
                            .child("前往下载")
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.open_url(&open_url);
                            })),
                    )
                    .into_any_element()
            }
            UpdateCheckState::Error(err) => div()
                .id("about-update-error")
                .flex()
                .items_center()
                .gap(px(space::SM))
                .typo(Type::CAPTION)
                .text_color(rgb(t.danger))
                .hover_tip(err.clone(), t)
                .child(
                    div()
                        .size(px(6.))
                        .rounded_full()
                        .bg(rgb(t.danger))
                        .flex_shrink_0(),
                )
                .child(err.clone())
                .into_any_element(),
        };

        let check_btn = div()
            .id("about-check-update")
            .role(Role::Button)
            .h(px(size::CONTROL_MD))
            .px(px(space::LG))
            .rounded(px(radius::MD))
            .bg(t.segmented_thumb_bg())
            .border_1()
            .border_color(t.segmented_thumb_border())
            .shadow(t.segmented_thumb_shadow())
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(space::SM))
            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
            .text_color(rgb(t.segmented_thumb_fg()))
            .when(checking, |el| el.opacity(0.72))
            .when(!checking, |el| {
                el.cursor_pointer()
                    .hover(move |s| s.opacity(0.9))
                    .on_click(cx.listener(|v, _, _, cx| v.check_for_updates(cx)))
            })
            .child(icon(
                if checking { "spinner" } else { "refresh" },
                size::ICON_XS,
                t.segmented_thumb_fg(),
            ))
            .child(check_label);

        let update_card = div()
            .rounded(px(radius::LG))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.subtle))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(space::LG + 2.))
                    .py(px(space::MD + 2.))
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(space::MD))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(space::XXS))
                            .child(
                                div()
                                    .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                                    .text_color(rgb(t.text_strong))
                                    .child("软件更新"),
                            )
                            .child(div().h(px(20.)).flex().items_center().child(status_line)),
                    )
                    .child(check_btn),
            )
            .child(
                div()
                    .id("about-update-toggle")
                    .h(px(36.))
                    .px(px(space::LG + 2.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(space::MD))
                    .when(is_local, |row| {
                        row.cursor_pointer()
                            .hover(move |s| s.bg(t.sidebar_hover_pill_bg()))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                let next = !v.app_settings.updates.auto_check_on_startup;
                                v.save_update_preference(next, cx);
                            }))
                    })
                    .child(
                        div()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.muted))
                            .child("启动时自动检查更新"),
                    )
                    .when(is_local, |row| {
                        row.child(spring_switch("about-auto-update-sw", auto_check, false, t))
                    }),
            );

        // 3. Project Metadata (3-col) & Config Directory Unified Card
        let meta_cell = |label: &'static str, value: AnyElement, border_right: bool| {
            div()
                .flex_1()
                .min_w_0()
                .px(px(space::LG + 2.))
                .py(px(space::MD + 2.))
                .when(border_right, |el| {
                    el.border_r_1().border_color(rgb(t.subtle))
                })
                .flex()
                .flex_col()
                .gap(px(space::XXS))
                .child(div().typo(Type::MICRO).text_color(rgb(t.dim)).child(label))
                .child(value)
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
            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
            .text_color(rgb(t.segmented_thumb_fg()))
            .hover(|s| s.underline())
            .child("GitHub")
            .child(icon("circleArrow", 11., t.segmented_thumb_fg()))
            .on_click(cx.listener(|_, _, _, cx| {
                cx.open_url(GITHUB_REPO_URL);
            }));

        let path_for_reveal = root_path.clone();
        let path_for_copy = root_display.clone();
        let config_row = div()
            .h(px(38.))
            .px(px(space::LG + 2.))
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
                    .child(
                        div()
                            .flex_shrink_0()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.dim))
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
                            .text_color(rgb(t.text))
                            .truncate()
                            .child(root_display),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("about-copy-path")
                            .role(Role::Button)
                            .h(px(22.))
                            .px(px(space::MD))
                            .rounded_full()
                            .bg(rgb(t.surface))
                            .border_1()
                            .border_color(rgb(t.subtle))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(space::XS))
                            .typo(Type::MICRO)
                            .text_color(rgb(t.muted))
                            .hover(move |s| {
                                s.bg(t.sidebar_hover_pill_bg())
                                    .text_color(rgb(t.text_strong))
                            })
                            .child(icon("copy", 10., t.muted))
                            .child("复制")
                            .on_click(cx.listener(move |v, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    path_for_copy.clone(),
                                ));
                                if let Some(top) = v.dialogs.last_mut() {
                                    top.error = Some("已复制配置目录路径".into());
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id("about-open-path")
                            .role(Role::Button)
                            .aria_label("在文件管理器中打开")
                            .h(px(22.))
                            .px(px(space::MD))
                            .rounded_full()
                            .bg(rgb(t.surface))
                            .border_1()
                            .border_color(rgb(t.border))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(space::XS))
                            .typo(Type::MICRO)
                            .text_color(rgb(t.text_strong))
                            .hover(move |s| s.bg(t.sidebar_hover_pill_bg()))
                            .hover_tip("在文件管理器中打开", t)
                            .child(icon("upgradeCircle", 11., t.text_strong))
                            .child("打开")
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.reveal_path(&path_for_reveal);
                            })),
                    ),
            );

        let project_config_card = div()
            .rounded(px(radius::LG))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.subtle))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .child(meta_cell(
                        "作者",
                        div()
                            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                            .text_color(rgb(t.text_strong))
                            .child("秋白")
                            .into_any_element(),
                        true,
                    ))
                    .child(meta_cell(
                        "开源许可",
                        div()
                            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                            .text_color(rgb(t.text_strong))
                            .child("GNU GPL v3.0")
                            .into_any_element(),
                        true,
                    ))
                    .child(meta_cell("项目主页", repo_link.into_any_element(), false)),
            )
            .child(config_row);

        // 4. Shortcuts 2-Column Keycap Grid (no heading title)
        let mut shortcuts_grid = div().flex().flex_col().gap(px(space::SM));
        for pair in shortcuts.chunks(2) {
            let mut row = div().flex().items_center().gap(px(space::XL));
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
            .px(px(space::LG + 2.))
            .py(px(space::MD + 2.))
            .child(shortcuts_grid);

        let body = div()
            .flex()
            .flex_col()
            .px(px(space::XL))
            .py(px(space::LG + 2.))
            .gap(px(space::MD))
            .child(update_card)
            .child(project_config_card)
            .child(shortcuts_card);

        // 5. Quiet 48px Footer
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
                    .font_family(mono())
                    .typo(Type::CAPTION)
                    .text_color(rgb(if status_note.is_some() {
                        t.success_ink()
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
                            d.selected == 1,
                        )
                        .on_click(cx.listener(|v, _, w, cx| v.finish(Some(1), w, cx))),
                    )
                    .child(
                        action_button(
                            "about-close",
                            "close",
                            "关闭",
                            ButtonTone::Default,
                            t,
                            d.selected == 2,
                        )
                        .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
                    ),
            );

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(d.title.clone())
            .flex()
            .flex_col()
            .w(px(520.))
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

        let closing = d.closing;
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .when(!closing, |el| {
                el.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
                )
            })
            .child(panel)
            .into_any_element()
    }
}
