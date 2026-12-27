//! Appearance presets and live previews for workspace transitions and typography.
use super::editor::{FONT_ROWS, SettingsEditor};
use crate::{
    design::{Type, Typography, radius, size, space},
    theme::{FontPreset, Theme, mono},
    ui::icon,
    workbench::Workbench,
    workspace::stage::{Cascade, SwitchEffect},
};
use gpui::{prelude::*, *};
use qterm_core::domain::settings::AppTheme;

const SEGMENT_SPRING: SpringConfig = SpringConfig::new(580.0, 44.0, 1.0);
const TONE_SPRING: SpringConfig = SpringConfig::new(480.0, 42.0, 1.0);
const PREVIEW_LEADING: f32 = 1.25;
const PREVIEW_MIN_HEIGHT: f32 = FONT_ROWS[0].max as f32 * PREVIEW_LEADING;

impl Workbench {
    pub(super) fn settings_appearance_stage(
        &self,
        ed: &SettingsEditor,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let heading = |label: &'static str| {
            div()
                .typo(Type::CAPTION.weight(FontWeight::SEMIBOLD))
                .text_color(rgb(t.muted))
                .child(label)
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(space::XS))
            .child(heading("主题预设"))
            .child(self.theme_preset_row(ed, cx))
            .child(
                div()
                    .mt(px(space::MD))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(heading("工作区标签切换动画"))
                    .child(div().typo(Type::CAPTION).text_color(rgb(t.dim)).child(
                        if cx.reduce_motion() {
                            "减少动态效果已开启"
                        } else {
                            "点击预览，保存后生效"
                        },
                    )),
            )
            .child(self.switch_effect_row(ed, cx))
            .into_any_element()
    }

    fn switch_effect_row(&self, ed: &SettingsEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut row = div().flex().gap(px(space::MD)).flex_1().min_h_0();
        for (i, (effect, label)) in [
            (SwitchEffect::Slide, "左右滑动"),
            (SwitchEffect::Float, "瀑布式浮沉"),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = ed.switch_effect == effect;
            let replay = if selected && !cx.reduce_motion() {
                ed.switch_preview
            } else {
                0
            };
            let preview = switch_sample(effect, replay, t);
            row = row.child(
                appearance_card(("settings-switch-effect", i), label, selected, preview, t)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(ed) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.settings_editor.as_mut())
                        {
                            ed.switch_effect = effect;
                            ed.switch_preview = if cx.reduce_motion() {
                                0
                            } else {
                                ed.switch_preview + 1
                            };
                            ed.clear_feedback();
                        }
                        cx.notify();
                    })),
            );
        }
        row
    }

    pub(super) fn settings_typography_stage(
        &self,
        ed: &SettingsEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(space::SM))
            .child(self.font_preset_grid(ed, cx))
            .child(self.font_segment_bar(ed, cx))
            .child(self.font_live_preview_card(ed, a11y, cx))
            .into_any_element()
    }

    fn font_preset_grid(&self, ed: &SettingsEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let active_preset = ed.font_preset;
        let active_border = if t.kind() == AppTheme::Cyberpunk {
            t.selection_marker
        } else {
            t.accent
        };

        // Share spare height evenly between the two preset rows and the live preview.
        let mut grid = div().flex().flex_col().gap(px(space::SM)).flex_grow(2.);
        for row_presets in FontPreset::ALL.chunks(2) {
            let mut row = div().flex().flex_grow(1.).gap(px(space::MD));
            for &preset in row_presets {
                let selected = active_preset == preset;
                row = row.child(
                    div()
                        .id(("font-preset-card", preset.as_u8() as usize))
                        .role(Role::Button)
                        .aria_label(format!("{} · {}", preset.label(), preset.pair_tag()))
                        .aria_selected(selected)
                        .relative()
                        .overflow_hidden()
                        .flex_1()
                        .min_w_0()
                        .px(px(space::MD))
                        .py(px(space::XXS))
                        .rounded(px(radius::LG))
                        .cursor_pointer()
                        .border_1()
                        .border_color(rgb(if selected { active_border } else { t.border }))
                        .when(selected, |el| el.bg(t.active_row_bg()))
                        .when(!selected, |el| {
                            el.bg(rgb(t.panel_bg())).hover(move |s| s.bg(rgb(t.hover)))
                        })
                        .flex()
                        .flex_col()
                        .justify_evenly()
                        .gap(px(space::XXS))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(space::XS))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(space::SM))
                                        .min_w_0()
                                        .child(
                                            div()
                                                .typo(Type::LABEL)
                                                .flex_shrink_0()
                                                .text_color(rgb(if selected {
                                                    t.readable(t.text_strong, t.selection_surface)
                                                } else {
                                                    t.text
                                                }))
                                                .child(preset.label()),
                                        )
                                        .child(
                                            div()
                                                .typo(Type::MICRO)
                                                .text_color(rgb(if selected {
                                                    t.readable(t.dim, t.selection_surface)
                                                } else {
                                                    t.dim
                                                }))
                                                .truncate()
                                                .child(preset.pair_tag()),
                                        ),
                                )
                                .child(
                                    div()
                                        .size(px(size::ICON_SM))
                                        .rounded_full()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(selected, |dot| {
                                            dot.bg(rgb(active_border)).child(icon(
                                                "check",
                                                9.,
                                                t.primary_action_contrast,
                                            ))
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .px(px(space::SM))
                                .flex_grow(0.4)
                                .rounded(px(radius::SM))
                                .bg(rgb(t.canvas))
                                .border_1()
                                .border_color(rgb(t.subtle))
                                .flex()
                                .flex_col()
                                .justify_evenly()
                                .child(
                                    div()
                                        .font(preset.ui_font())
                                        .typo(Type::CAPTION)
                                        .text_color(rgb(t.text_strong))
                                        .truncate()
                                        .child("工作区 · prod-api-01"),
                                )
                                .child(
                                    div()
                                        .font(preset.mono_font())
                                        .typo(Type::MICRO)
                                        .text_color(rgb(t.accent))
                                        .truncate()
                                        .child("ssh root@10.0.4.12 -p 22"),
                                ),
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if let Some(ed) = v
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.settings_editor.as_mut())
                            {
                                ed.font_preset = preset;
                                ed.clear_feedback();
                            }
                            cx.notify();
                        })),
                );
            }
            grid = grid.child(row);
        }
        grid
    }

    fn theme_preset_row(&self, ed: &SettingsEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut row = div().flex().gap(px(9.)).flex_shrink_0();
        for (i, (theme, label)) in [
            (AppTheme::Dark, "深色"),
            (AppTheme::Light, "亮色"),
            (AppTheme::Cyberpunk, "赛博霓虹"),
        ]
        .into_iter()
        .enumerate()
        {
            let sample = Theme::from(theme);
            let selected = ed.theme == theme;
            let tab_bar_accent = if theme == AppTheme::Cyberpunk {
                sample.selection_marker
            } else {
                sample.accent
            };
            let rail_icon_color = if theme == AppTheme::Light {
                sample.dim
            } else {
                sample.muted
            };
            let dot_color = if theme == AppTheme::Light {
                0x9aa4a0_u32
            } else {
                0x545b66_u32
            };

            // Explicit matching corner radii on top/bottom children prevent GPUI's rectangular
            // overflow clip from ever letting square inner corners bleed outside rounded borders.
            let preview = div()
                .rounded(px(6.))
                .bg(rgb(sample.canvas))
                .border_1()
                .border_color(rgb(sample.border))
                .flex()
                .flex_col()
                .child(
                    div()
                        .rounded_t(px(5.))
                        .h(px(12.))
                        .px(px(6.))
                        .bg(rgb(sample.chrome))
                        .border_b_1()
                        .border_color(rgb(sample.subtle))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .child(div().flex().items_center().gap(px(2.5)).children(
                            (0..3).map(|_| div().size(px(3.5)).rounded_full().bg(rgb(dot_color))),
                        ))
                        .child(
                            div()
                                .w(px(24.))
                                .h(px(3.5))
                                .rounded_full()
                                .bg(rgb(tab_bar_accent))
                                .opacity(0.65),
                        ),
                )
                .child(
                    div()
                        .rounded_b(px(5.))
                        .h(px(44.))
                        .flex()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .rounded_bl(px(5.))
                                .bg(rgb(sample.canvas))
                                .px(px(6.))
                                .py(px(5.))
                                .flex()
                                .flex_col()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .font_family(mono())
                                                .text_size(px(9.))
                                                .line_height(px(8.))
                                                .text_color(rgb(tab_bar_accent))
                                                .child("›"),
                                        )
                                        .child(
                                            div()
                                                .w(px(62.))
                                                .h(px(3.))
                                                .rounded_full()
                                                .bg(rgb(sample.muted))
                                                .opacity(0.72),
                                        ),
                                )
                                .child(
                                    div()
                                        .ml(px(7.))
                                        .w(px(44.))
                                        .h(px(3.))
                                        .rounded_full()
                                        .bg(rgb(sample.accent))
                                        .opacity(0.85),
                                )
                                .child(
                                    div()
                                        .ml(px(7.))
                                        .w(px(30.))
                                        .h(px(3.))
                                        .rounded_full()
                                        .bg(rgb(sample.dim))
                                        .opacity(0.75),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .font_family(mono())
                                                .text_size(px(9.))
                                                .line_height(px(8.))
                                                .text_color(rgb(sample.dim))
                                                .child("›"),
                                        )
                                        .child(
                                            div()
                                                .w(px(4.))
                                                .h(px(5.5))
                                                .rounded(px(1.))
                                                .bg(rgb(tab_bar_accent)),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .w(px(17.))
                                .flex_shrink_0()
                                .rounded_br(px(5.))
                                .bg(rgb(sample.chrome))
                                .border_l_1()
                                .border_color(rgb(sample.subtle))
                                .py(px(6.))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(6.))
                                .child(icon("terminal", 8., sample.accent))
                                .child(icon("files", 8., rail_icon_color)),
                        ),
                );

            row = row.child(
                appearance_card(("settings-theme-card", i), label, selected, preview, t).on_click(
                    cx.listener(move |v, _, _, cx| {
                        if let Some(ed) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.settings_editor.as_mut())
                        {
                            ed.theme = theme;
                            ed.clear_feedback();
                        }
                        cx.notify();
                    }),
                ),
            );
        }
        row
    }

    fn font_segment_bar(&self, ed: &SettingsEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let muted = Hsla::from(rgb(t.muted));
        let active_fg = Hsla::from(rgb(t.segmented_thumb_fg()));
        let segments = [("terminal", "终端"), ("files", "文件管理"), ("git", "Git")];

        let mut track = div()
            .relative()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(relative(1.0 / 3.0))
                    .rounded(px(crate::design::radius::MD))
                    .bg(t.segmented_thumb_bg())
                    .border_1()
                    .border_color(rgb(t.selection_border()))
                    .shadow(t.button_surface_shadow(false))
                    .with_spring(
                        "typography-font-tab-pill",
                        SpringAnimation::new(SEGMENT_SPRING)
                            .to(ed.font_tab as f32)
                            .with_epsilon(0.005),
                        |el, pos| el.left(relative(pos / 3.0)),
                    ),
            );

        for (i, (glyph, label)) in segments.into_iter().enumerate() {
            let selected = ed.font_tab == i;
            track = track.child(
                div()
                    .id(("typography-font-tab", i))
                    .role(Role::Tab)
                    .aria_label(label)
                    .aria_selected(selected)
                    .flex_1()
                    .h_full()
                    .rounded(px(crate::design::radius::MD))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .child(icon(
                        glyph,
                        13.,
                        if selected {
                            t.segmented_thumb_fg()
                        } else {
                            t.muted
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label)
                            .with_spring(
                                ("typography-font-tab-tone", i),
                                SpringAnimation::new(TONE_SPRING)
                                    .to(selected)
                                    .with_epsilon(0.01),
                                move |el, phase| {
                                    el.text_color(phase.interpolate_clamped(muted, active_fg))
                                },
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
                                ed.select_font_tab(i);
                            }
                            v.marked.abandon();
                            cx.notify();
                        }),
                    ),
            );
        }

        div()
            .h(px(size::CONTROL_MD))
            .flex_shrink_0()
            .p(px(space::XXS))
            .rounded(px(radius::LG))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.subtle))
            .flex()
            .items_center()
            .child(track)
    }

    fn font_live_preview_card(
        &self,
        ed: &SettingsEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let row = ed.font_tab.min(FONT_ROWS.len() - 1);
        let spec = &FONT_ROWS[row];
        let field = &ed.fields[row];
        let active = ed.active_field == Some(row);
        let input = field.value().trim().parse::<u8>().ok();
        let current_num = input.unwrap_or(spec.default).clamp(10, spec.max);
        let is_default = input == Some(spec.default);
        let can_dec = current_num > 10;
        let can_inc = current_num < spec.max;
        let preview_px = f32::from(current_num);

        let controls = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(space::XS))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(size::CONTROL_MD))
                    .flex_shrink_0()
                    .rounded(px(radius::MD))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(if active { t.focus } else { t.border }))
                    .when(active, |d| d.shadow(t.input_focus_shadow()))
                    .child(
                        div()
                            .id(("font-dec", row))
                            .role(Role::Button)
                            .aria_label(format!("减小{}", spec.label))
                            .w(px(size::CONTROL_SM))
                            .h_full()
                            .rounded_l(px(5.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_r_1()
                            .border_color(rgb(t.subtle))
                            .text_size(px(12.))
                            .text_color(rgb(if can_dec { t.text } else { t.text_disabled }))
                            .when(can_dec, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(rgb(t.hover)))
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        if let Some(ed) = v
                                            .dialogs
                                            .last_mut()
                                            .and_then(|d| d.settings_editor.as_mut())
                                        {
                                            ed.step_font(row, -1);
                                            ed.clear_feedback();
                                        }
                                        cx.notify();
                                    }))
                            })
                            .child("−"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h_full()
                            .pr(px(space::XS))
                            .child(self.compact_numeric_input(
                                row,
                                field,
                                active,
                                size::CONTROL_LG,
                                a11y,
                                cx,
                            ))
                            .child(
                                div()
                                    .font_family(mono())
                                    .text_size(px(10.))
                                    .text_color(rgb(t.dim))
                                    .child("px"),
                            ),
                    )
                    .child(
                        div()
                            .id(("font-inc", row))
                            .role(Role::Button)
                            .aria_label(format!("增大{}", spec.label))
                            .w(px(size::CONTROL_SM))
                            .h_full()
                            .rounded_r(px(5.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_l_1()
                            .border_color(rgb(t.subtle))
                            .text_size(px(12.))
                            .text_color(rgb(if can_inc { t.text } else { t.text_disabled }))
                            .when(can_inc, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(rgb(t.hover)))
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        if let Some(ed) = v
                                            .dialogs
                                            .last_mut()
                                            .and_then(|d| d.settings_editor.as_mut())
                                        {
                                            ed.step_font(row, 1);
                                            ed.clear_feedback();
                                        }
                                        cx.notify();
                                    }))
                            })
                            .child("+"),
                    ),
            )
            .child(
                div()
                    .id(("font-reset", row))
                    .role(Role::Button)
                    .aria_label(format!("恢复{}默认", spec.label))
                    .h(px(size::CONTROL_MD))
                    .flex_shrink_0()
                    .px(px(space::XS))
                    .rounded(px(radius::MD))
                    .flex()
                    .items_center()
                    .gap(px(space::XS))
                    .typo(Type::BODY_SM)
                    .text_color(rgb(if is_default { t.text_disabled } else { t.muted }))
                    .when(!is_default, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text_strong)))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(ed) = v
                                    .dialogs
                                    .last_mut()
                                    .and_then(|d| d.settings_editor.as_mut())
                                {
                                    ed.reset_font(row);
                                    ed.clear_feedback();
                                }
                                cx.notify();
                            }))
                    })
                    .child(icon(
                        "refresh",
                        11.,
                        if is_default { t.text_disabled } else { t.muted },
                    ))
                    .child("恢复默认"),
            );

        // Full-width rows wrap into a clipped second column when space is tight.
        // This keeps only complete lines visible, even at the largest terminal size.
        let preview = div()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .flex_wrap()
            .content_start()
            .justify_center()
            .gap(px(space::XS))
            .typo(Type::new(
                preview_px,
                (preview_px * PREVIEW_LEADING).ceil(),
                FontWeight::NORMAL,
            ));
        let preview_body = match row {
            0 => preview
                .font(ed.font_preset.mono_font())
                .child(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(space::SM))
                        .child(div().text_color(rgb(t.accent)).child("~"))
                        .child(div().text_color(rgb(t.focus)).child("$"))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(rgb(t.text_strong))
                                .child("echo \"你好, Qterm\""),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .text_color(rgb(t.text))
                        .child("你好, Qterm"),
                ),
            1 => preview
                .font(ed.font_preset.ui_font())
                .child(preview_file_row(
                    ed.font_preset,
                    "src/",
                    "目录",
                    t.accent,
                    t,
                ))
                .child(preview_file_row(
                    ed.font_preset,
                    "Cargo.toml",
                    "2.4 KB",
                    t.muted,
                    t,
                ))
                .child(preview_file_row(
                    ed.font_preset,
                    "README.md",
                    "8.1 KB",
                    t.muted,
                    t,
                )),
            _ => preview
                .font(ed.font_preset.mono_font())
                .child(preview_git_row(
                    "M",
                    "desktop-gpui/app/src/settings/appearance_view.rs",
                    t.warning,
                    t,
                ))
                .child(preview_git_row(
                    "A",
                    "desktop-gpui/app/src/workspace/stage.rs",
                    t.accent,
                    t,
                ))
                .child(preview_git_row(
                    "D",
                    "desktop-gpui/app/src/settings.rs",
                    t.danger,
                    t,
                )),
        };

        div()
            .rounded(px(radius::XL))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_col()
            .flex_grow(1.)
            .flex_basis(px(size::ROW_DETAIL + PREVIEW_MIN_HEIGHT + 2.))
            .min_h_0()
            .child(
                div()
                    .h(px(size::ROW_DETAIL))
                    .flex_shrink_0()
                    .px(px(space::MD))
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(space::XS))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .typo(Type::BODY_STRONG)
                                    .truncate()
                                    .text_color(rgb(t.text_strong))
                                    .child(spec.label),
                            )
                            .child(
                                div()
                                    .font_family(mono())
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.dim))
                                    .child(spec.range),
                            ),
                    )
                    .child(controls),
            )
            .child(
                div()
                    .rounded_b(px(radius::LG))
                    .flex_1()
                    .min_h_0()
                    .px(px(space::LG))
                    .bg(rgb(t.canvas))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .child(preview_body),
            )
    }
}

fn appearance_card(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    preview: impl IntoElement,
    t: Theme,
) -> Stateful<Div> {
    let accent = if t.kind() == AppTheme::Cyberpunk {
        t.selection_marker
    } else {
        t.accent
    };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(selected)
        .flex_1()
        .min_w_0()
        .cursor_pointer()
        .rounded(px(radius::LG))
        .p(px(space::SM))
        .bg(rgb(if selected {
            t.selection_surface
        } else {
            t.surface
        }))
        .border_1()
        .border_color(rgb(if selected { accent } else { t.border }))
        .when(!selected, |d| d.hover(move |s| s.bg(rgb(t.hover))))
        .flex()
        .flex_col()
        .gap(px(space::XS))
        .child(preview)
        .child(
            div()
                .h(px(Type::BODY_SM.line))
                .flex_shrink_0()
                .px(px(space::XXS))
                .flex()
                .items_center()
                .justify_between()
                .typo(Type::LABEL)
                .text_color(rgb(if selected {
                    t.readable(t.text_strong, t.selection_surface)
                } else {
                    t.text
                }))
                .child(label)
                .when(selected, |d| {
                    d.child(
                        div()
                            .size(px(size::ICON_SM))
                            .rounded_full()
                            .bg(rgb(accent))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("check", Type::MICRO.size, t.primary_action_contrast)),
                    )
                }),
        )
}

fn switch_sample(effect: SwitchEffect, replay: usize, t: Theme) -> Div {
    let sample = div().relative().w(relative(0.72)).h(relative(0.72));
    let id = ("switch-preview", replay);
    let stage = match (effect, replay) {
        (SwitchEffect::Slide, 0) => sample.child(slide_sample(t, t.accent)).into_any_element(),
        (SwitchEffect::Slide, _) => sample
            .with_spring(id, SwitchEffect::preview_spring(), move |el, p| {
                el.child(SwitchEffect::slide(
                    p,
                    1.,
                    slide_sample(t, t.accent),
                    || Some(slide_sample(t, t.muted)),
                ))
            })
            .into_any_element(),
        (SwitchEffect::Float, 0) => sample.child(cascade_sample(t, 1.)).into_any_element(),
        (SwitchEffect::Float, _) => sample
            .with_animation(
                id,
                Animation::new(crate::design::motion::duration(Cascade::DURATION_MS, false)),
                move |el, p| el.child(cascade_sample(t, p)),
            )
            .into_any_element(),
    };
    div()
        .flex_1()
        .min_h_0()
        .rounded(px(radius::MD))
        .bg(rgb(t.canvas))
        .border_1()
        .border_color(rgb(t.border))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .when(effect == SwitchEffect::Slide, |d| {
            d.typo(Type::TITLE)
                .font_family(mono())
                .text_color(rgb(t.muted))
                .child("←")
        })
        .child(stage)
        .when(effect == SwitchEffect::Slide, |d| d.child("→"))
}

// Use proportions so the diagrams can follow the available height down to the
// minimum window size. No fixed-height text or controls inside the panes.
fn miniature(t: Theme, ink: u32) -> Div {
    let bar = |w, color| {
        div()
            .w(relative(w))
            .h(relative(0.09))
            .max_h(px(space::XS))
            .min_h(px(1.))
            .rounded_full()
            .bg(rgb(color))
    };
    div()
        .size_full()
        .rounded(px(radius::SM))
        .bg(rgb(t.accent_bg))
        .border_1()
        .border_color(rgb(ink))
        .flex()
        .flex_col()
        .justify_evenly()
        .px(relative(0.12))
        .child(bar(0.83, ink))
        .child(bar(0.55, t.muted))
        .child(bar(0.34, ink))
}

fn slide_sample(t: Theme, ink: u32) -> AnyElement {
    div()
        .relative()
        .size_full()
        .child(
            div()
                .absolute()
                .top(relative(0.12))
                .left(relative(0.07))
                .w(relative(0.69))
                .h(relative(0.84))
                .rounded(px(radius::SM))
                .border_1()
                .border_color(rgb(t.dim))
                .bg(rgb(t.surface)),
        )
        .child(
            div()
                .absolute()
                .top(relative(0.04))
                .right(relative(0.07))
                .w(relative(0.69))
                .h(relative(0.84))
                .child(miniature(t, ink)),
        )
        .into_any_element()
}

fn cascade_sample(t: Theme, progress: f32) -> Div {
    let (left, right) = Cascade::new(progress, true).split();
    let (upper, lower) = right.split();
    let pane = |wave: Cascade| {
        let old = wave.outgoing();
        let new = wave.incoming();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .when(old.opacity > 0.01, |d| {
                d.child(old.overlay(miniature(t, t.muted)))
            })
            .child(new.overlay(miniature(t, t.accent)))
    };
    div()
        .size_full()
        .flex()
        .gap(px(space::XS))
        .child(pane(left))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(space::XS))
                .child(pane(upper))
                .child(pane(lower)),
        )
}

fn preview_file_row(
    preset: FontPreset,
    name: &'static str,
    size: &'static str,
    icon_color: u32,
    t: Theme,
) -> Div {
    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .min_w_0()
                .child(icon("files", size::ICON_XS, icon_color))
                .child(div().text_color(rgb(t.text)).truncate().child(name)),
        )
        .child(
            div()
                .font(preset.mono_font())
                .text_color(rgb(t.dim))
                .child(size),
        )
}

fn preview_git_row(status: &'static str, path: &'static str, color: u32, t: Theme) -> Div {
    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_w_0()
        .child(
            div()
                .w(px(14.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(color))
                .child(status),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(rgb(t.text))
                .truncate()
                .child(path),
        )
}
