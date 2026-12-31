//! Compact GPUI shell, spring-animated sidebar, and footer for System Settings.
use super::editor::{SettingsEditor, SettingsTab};
use crate::{
    dialogs::Dialog,
    theme::mono,
    ui::{ButtonTone, action_button, icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

const NAV_PILL_SPRING: SpringConfig = SpringConfig::new(560.0, 44.0, 1.0);
const TONE_SPRING: SpringConfig = SpringConfig::new(480.0, 42.0, 1.0);

const NAV_GROUP_HEIGHT: f32 = 20.0;
const NAV_GROUP_GAP: f32 = 8.0;
const NAV_ROW_HEIGHT: f32 = 42.0;
const NAV_ROW_GAP: f32 = 4.0;

fn nav_row_tops(tabs: &[SettingsTab]) -> Vec<f32> {
    let mut y = 0.0;
    let mut tops = Vec::with_capacity(tabs.len());
    for (i, tab) in tabs.iter().enumerate() {
        if i == 0 {
            y += NAV_GROUP_HEIGHT;
        } else if tabs[i - 1].group_label() != tab.group_label() {
            y += NAV_GROUP_GAP + NAV_GROUP_HEIGHT;
        }
        tops.push(y);
        y += NAV_ROW_HEIGHT + NAV_ROW_GAP;
    }
    tops
}

impl Workbench {
    pub(crate) fn settings_dialog_view(
        &self,
        d: &Dialog,
        ed: &SettingsEditor,
        viewport: Size<Pixels>,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let shared = matches!(ed.tab, SettingsTab::Appearance | SettingsTab::Typography);
        let remote = !shared && self.env.remote.is_some();
        let scope = if shared {
            "本机 · 所有环境".to_owned()
        } else {
            self.env.title()
        };

        let header =
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .h(px(40.))
                .px(px(14.))
                .border_b_1()
                .border_color(rgb(t.subtle))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .child(
                            div()
                                .size(px(24.))
                                .rounded(px(6.))
                                .bg(rgb(t.accent_bg))
                                .border_1()
                                .border_color(rgb(t.group_heading_border()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .child(icon("settings", 13., t.accent)),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.text_strong))
                                .child(d.title.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .px(px(7.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(rgb(if remote { t.accent_bg } else { t.surface }))
                                .border_1()
                                .border_color(rgb(if remote {
                                    t.group_heading_border()
                                } else {
                                    t.subtle
                                }))
                                .child(div().size(px(5.)).rounded_full().bg(rgb(if remote {
                                    t.accent
                                } else {
                                    0x59d8bd
                                })))
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(if remote { t.accent } else { t.muted }))
                                        .truncate()
                                        .child(scope),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .px(px(5.))
                                .py(px(1.5))
                                .rounded(px(4.))
                                .bg(rgb(t.surface))
                                .border_1()
                                .border_color(rgb(t.subtle))
                                .font_family(mono())
                                .text_size(px(9.))
                                .text_color(rgb(t.dim))
                                .child("ESC"),
                        )
                        .when(!d.persistent, |bar| {
                            bar.child(tool("dialog-dismiss", "close", "", t, false).on_click(
                                cx.listener(|view, _, window, cx| view.dismiss(window, cx)),
                            ))
                        }),
                );

        let sidebar = self.settings_sidebar(ed, cx);
        let detail = self.settings_detail_panel(ed, viewport, a11y, cx);

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(d.title.clone())
            .flex()
            .flex_col()
            .w(px(708.))
            .max_w(relative(0.94))
            .h(px(452.))
            .max_h(relative(0.90))
            .overflow_hidden()
            .rounded(px(10.))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .child(header)
            .child(div().flex().flex_1().min_h_0().child(sidebar).child(detail));

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .child(panel)
            .into_any_element()
    }

    fn settings_sidebar(&self, ed: &SettingsEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let muted = t.muted;
        let active_fg = t.readable(t.text_strong, t.selection_surface);

        // Scale the navigation and its selection pill together above the version footer.
        let tabs = ed.tabs();
        let tops = nav_row_tops(&tabs);
        let height = tops[tabs.len() - 1] + NAV_ROW_HEIGHT;
        let fraction = move |y: f32| relative(y / height);
        let mut nav_rows = div().relative().h_full().max_h(px(height));
        nav_rows = nav_rows.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(fraction(NAV_ROW_HEIGHT))
                .rounded(px(crate::design::radius::MD))
                .overflow_hidden()
                .bg(t.active_row_bg())
                .border_1()
                .border_color(rgb(t.selection_border()))
                .with_spring(
                    "settings-nav-pill",
                    SpringAnimation::new(NAV_PILL_SPRING)
                        .to(tops[ed.tab_index()])
                        .with_epsilon(0.25),
                    move |el, y| el.top(fraction(y)),
                ),
        );

        for (i, &tab) in tabs.iter().enumerate() {
            let group = tab.group_label();
            if i == 0 || tabs[i - 1].group_label() != group {
                nav_rows = nav_rows.child(
                    div()
                        .absolute()
                        .top(fraction(tops[i] - NAV_GROUP_HEIGHT))
                        .h(fraction(NAV_GROUP_HEIGHT))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .text_size(px(10.))
                        .line_height(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.dim))
                        .child(group),
                );
            }
            let selected = ed.tab == tab;
            let (glyph, label, nav_sub, _, _) = tab.meta();
            nav_rows = nav_rows.child(
                div()
                    .id(("settings-tab", i))
                    .role(Role::Tab)
                    .aria_label(label)
                    .aria_selected(selected)
                    .absolute()
                    .w_full()
                    .top(fraction(tops[i]))
                    .h(fraction(NAV_ROW_HEIGHT))
                    .px(px(8.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .when(!selected, |d| d.hover(move |s| s.bg(rgb(t.hover))))
                    .child(
                        div()
                            .size(px(26.))
                            .rounded(px(6.))
                            .bg(rgb(if selected {
                                t.selection_surface
                            } else {
                                t.accent_bg
                            }))
                            .border_1()
                            .border_color(rgb(if selected {
                                t.selection_border()
                            } else {
                                t.group_heading_border()
                            }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon(
                                glyph,
                                13.,
                                if selected {
                                    t.readable(t.selection_marker, t.selection_surface)
                                } else {
                                    t.accent
                                },
                            )),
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
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(label)
                                    .with_spring(
                                        ("settings-tab-tone", i),
                                        SpringAnimation::new(TONE_SPRING)
                                            .to(selected)
                                            .with_epsilon(0.01),
                                        move |el, phase| {
                                            el.text_color(crate::theme::blend_rgb(
                                                muted,
                                                active_fg,
                                                phase.interpolate_clamped(0., 1.),
                                            ))
                                        },
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .line_height(px(12.))
                                    .text_color(rgb(if selected {
                                        t.readable(t.dim, t.selection_surface)
                                    } else {
                                        t.dim
                                    }))
                                    .truncate()
                                    .child(nav_sub),
                            ),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, _, cx| {
                            if let Some(ed) = v
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.settings_editor.as_mut())
                            {
                                ed.select_tab(tab);
                            }
                            v.marked.abandon();
                            cx.notify();
                        }),
                    ),
            );
        }

        div()
            .w(px(176.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(rgb(t.panel_bg()))
            .border_r_1()
            .border_color(rgb(t.subtle))
            .child(div().flex_1().min_h_0().p(px(9.)).child(nav_rows))
            .child(
                div()
                    .px(px(13.))
                    .py(px(9.))
                    .border_t_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_family(mono())
                            .text_size(px(10.))
                            .text_color(rgb(t.dim))
                            .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(rgb(t.dim))
                            .child("GPUI"),
                    ),
            )
    }

    fn settings_detail_panel(
        &self,
        ed: &SettingsEditor,
        viewport: Size<Pixels>,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let pages = ed.pages.pages(
            ed.tab,
            point(0., ed.prev_direction),
            cx.reduce_motion(),
            |tab, active| {
                let a11y = a11y && active;
                let (_, _, _, title, subtitle) = tab.meta();
                let content = match tab {
                    SettingsTab::General => {
                        return self.settings_general_stage(ed, viewport, a11y, cx);
                    }
                    SettingsTab::Appearance => {
                        self.settings_appearance_stage(ed, viewport.height, cx)
                    }
                    SettingsTab::Typography => self.settings_typography_stage(ed, a11y, cx),
                    SettingsTab::Security => self.settings_security_stage(ed, a11y, cx),
                    SettingsTab::Advanced => self.settings_advanced_stage(cx),
                    SettingsTab::About => self.settings_about_stage(cx),
                };
                div()
                    .flex()
                    .flex_col()
                    .when(
                        matches!(tab, SettingsTab::Typography | SettingsTab::Appearance),
                        |page| page.flex_1().min_h_0(),
                    )
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text_strong))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .line_height(px(14.))
                                    .text_color(rgb(t.muted))
                                    .child(subtitle),
                            ),
                    )
                    .child(content)
                    .into_any_element()
            },
        );

        let stage = div()
            .id("settings-detail-stage")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&ed.detail_scroll)
            .px(px(16.))
            .pt(px(11.))
            .pb(px(10.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(pages.when(
                matches!(ed.tab, SettingsTab::Typography | SettingsTab::Appearance),
                |pages| pages.flex_1().min_h_0(),
            ));

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(t.raised))
            .child(stage)
            .child(self.settings_footer(ed, cx))
    }

    fn settings_footer(&self, ed: &SettingsEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let (msg, is_error) = ed
            .feedback
            .clone()
            .or_else(|| {
                self.notice
                    .as_ref()
                    .map(|n| (n.clone(), !n.starts_with("已保存")))
            })
            .unwrap_or_default();

        let mut actions = div().flex().items_center().gap(px(7.));
        match ed.tab {
            SettingsTab::Appearance => {
                if self.display.system.is_none() {
                    let on = self.display.manual;
                    actions = actions.child(
                        div()
                            .id("settings-contrast-toggle")
                            .role(Role::Button)
                            .aria_label("高对比度模式")
                            .aria_toggled(on.into())
                            .cursor_pointer()
                            .h(px(28.))
                            .px(px(9.))
                            .rounded(px(6.))
                            .bg(rgb(if on { t.accent_bg } else { t.raised }))
                            .border_1()
                            .border_color(rgb(if on {
                                t.group_heading_border()
                            } else {
                                t.border
                            }))
                            .hover(move |s| s.bg(rgb(if on { t.accent_bg } else { t.hover })))
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(11.))
                            .text_color(rgb(if on { t.accent } else { t.muted }))
                            .child(icon("eye", 12., if on { t.accent } else { t.icon }))
                            .child("高对比度")
                            .on_click(cx.listener(|v, _, _, cx| v.toggle_contrast(cx))),
                    );
                }
                actions = actions.child(
                    action_button(
                        "settings-save-appearance",
                        "save",
                        "保存设置",
                        ButtonTone::Primary,
                        t,
                        false,
                    )
                    .h(px(28.))
                    .on_click(cx.listener(|v, _, _, cx| v.apply_settings_appearance(cx))),
                );
            }
            SettingsTab::Typography => {
                actions = actions
                    .child(
                        action_button(
                            "settings-reset-font-preset",
                            "refresh",
                            "恢复默认字体",
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .h(px(28.))
                        .on_click(cx.listener(|v, _, _, cx| {
                            if let Some(ed) = v
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.settings_editor.as_mut())
                            {
                                ed.font_preset = crate::theme::FontPreset::Modern;
                                ed.clear_feedback();
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        action_button(
                            "settings-save-typography",
                            "save",
                            "保存设置",
                            ButtonTone::Primary,
                            t,
                            false,
                        )
                        .h(px(28.))
                        .on_click(cx.listener(|v, _, _, cx| v.apply_settings_typography(cx))),
                    );
            }
            SettingsTab::Security => {
                let dirty = ed.security_dirty(self.env.settings.security);
                actions = actions.child(
                    action_button(
                        "settings-save-security",
                        "save",
                        if dirty {
                            "保存安全策略"
                        } else {
                            "保存策略"
                        },
                        ButtonTone::Primary,
                        t,
                        false,
                    )
                    .h(px(28.))
                    .on_click(cx.listener(|v, _, _, cx| v.apply_settings_security(cx))),
                );
            }
            SettingsTab::Advanced => {
                actions = actions.child(
                    div()
                        .text_size(px(10.))
                        .text_color(rgb(t.dim))
                        .child("开关切换即时生效"),
                );
            }
            SettingsTab::General => {
                if ed.local {
                    actions = actions
                        .child(
                            action_button(
                                "settings-reveal-root",
                                "externalLink",
                                "打开目录",
                                ButtonTone::Default,
                                t,
                                false,
                            )
                            .h(px(28.))
                            .on_click(cx.listener(|v, _, _, cx| cx.reveal_path(&v.host.root))),
                        )
                        .child(
                            action_button(
                                "settings-backup-config",
                                "save",
                                "创建备份",
                                ButtonTone::Default,
                                t,
                                false,
                            )
                            .h(px(28.))
                            .on_click(cx.listener(|v, _, _, cx| v.backup(cx))),
                        );
                    if ed.can_edit_root() {
                        let dirty = ed.root_dirty();
                        actions = actions.child(
                            action_button(
                                "settings-save-general",
                                "check",
                                if dirty {
                                    "保存设置"
                                } else {
                                    "保存目录"
                                },
                                ButtonTone::Primary,
                                t,
                                false,
                            )
                            .h(px(28.))
                            .on_click(cx.listener(|v, _, _, cx| v.apply_settings_general(cx))),
                        );
                    }
                } else {
                    actions = actions.child(
                        div()
                            .text_size(px(10.))
                            .text_color(rgb(t.dim))
                            .child("由服务端启动配置管理"),
                    );
                }
            }
            SettingsTab::About => {
                actions = actions.child(
                    action_button(
                        "settings-open-guide",
                        "help",
                        "查看使用指南",
                        ButtonTone::Default,
                        t,
                        false,
                    )
                    .h(px(28.))
                    .on_click(cx.listener(|v, _, _, cx| v.about(cx))),
                );
            }
        }

        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .h(px(40.))
            .px(px(16.))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .bg(rgb(t.panel_bg()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .when(!msg.is_empty(), |row| {
                        row.child(icon(
                            if is_error { "close" } else { "check" },
                            11.,
                            if is_error { t.danger } else { t.accent },
                        ))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(if is_error { t.danger } else { t.accent }))
                                .truncate()
                                .child(msg),
                        )
                    }),
            )
            .child(actions)
    }
}
