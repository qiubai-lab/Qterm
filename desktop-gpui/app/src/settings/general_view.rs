//! The General page has a denser layout when the settings window is constrained.
use super::editor::SettingsEditor;
use crate::{
    design::{Type, Typography, radius, size, space},
    theme::mono,
    ui::{HoverTipExt, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use std::path::Path;

fn join_subpath(root: &str, child: &str) -> String {
    if root == "/data" || root.ends_with('/') {
        format!("{}/{child}", root.trim_end_matches('/'))
    } else {
        Path::new(root).join(child).display().to_string()
    }
}

fn directory_notice(ed: &SettingsEditor) -> Option<String> {
    if !ed.local {
        Some("数据目录由服务启动配置指定".into())
    } else if !ed.location_managed {
        Some("当前目录由 --config-dir 启动参数指定".into())
    } else {
        ed.pending_root
            .as_ref()
            .map(|path| format!("已保存新目录，重启后将切换至 {path}"))
    }
}

impl Workbench {
    pub(super) fn settings_general_stage(
        &self,
        ed: &SettingsEditor,
        viewport: Size<Pixels>,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        // Settings occupies at most 90% of the window. Keep the full labels at
        // normal heights and collapse only secondary copy on short windows.
        let short = viewport.height < px(500.);
        let narrow = viewport.width < px(700.);
        let compact = viewport.height < px(460.) || viewport.width < px(610.);
        let gap = if short { space::SM } else { space::MD };
        let (_, _, _, title, subtitle) = super::editor::SettingsTab::General.meta();
        let heading = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(space::XXS))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .child(
                        div()
                            .flex_shrink_0()
                            .typo(Type::TITLE_SM)
                            .text_color(rgb(t.text_strong))
                            .child(title),
                    )
                    .when_some(directory_notice(ed), |row, message| {
                        row.child(
                            div()
                                .id("settings-root-notice")
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(space::XS))
                                .text_color(rgb(t.warning))
                                .typo(Type::CAPTION)
                                .child(icon("help", size::ICON_XS, t.warning))
                                .child(div().truncate().child(message.clone()))
                                .when(narrow || ed.pending_root.is_some(), |d| {
                                    d.hover_tip(message, t)
                                }),
                        )
                    }),
            )
            .when(!short, |d| {
                d.child(
                    div()
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.muted))
                        .child(subtitle),
                )
            });

        let editable = ed.can_edit_root();
        let can_merge = ed.local && ed.pending_root.is_none();
        let can_reset = editable
            && ed
                .default_root
                .as_deref()
                .is_some_and(|def| ed.fields[5].value().trim() != def);
        let default_target = ed.default_root.clone();
        let action = |id: &'static str, glyph: &'static str, label: &'static str, enabled: bool| {
            let color = if enabled { t.text } else { t.text_disabled };
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .h(px(size::CONTROL_MD))
                .flex_shrink_0()
                .px(px(if narrow { space::SM } else { space::MD }))
                .flex()
                .items_center()
                .gap(px(space::XS))
                .typo(Type::BODY_SM)
                .text_color(rgb(color))
                .when(enabled, |b| {
                    b.cursor_pointer().hover(move |s| s.bg(rgb(t.hover)))
                })
                .child(icon(
                    glyph,
                    size::ICON_XS,
                    if enabled { t.icon } else { color },
                ))
                .child(label)
        };
        let card = || {
            div()
                .rounded(px(radius::LG))
                .bg(rgb(t.surface))
                .border_1()
                .border_color(rgb(t.subtle))
                .flex()
                .flex_col()
                .flex_shrink_0()
        };
        let heading_row = |height| {
            div()
                .px(px(space::LG))
                .h(px(height))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(space::SM))
                .border_b_1()
                .border_color(rgb(t.subtle))
        };
        let root_title = "全部配置、设备状态与缓存的根目录";
        let root = card()
            .child(
                heading_row(if short {
                    size::CONTROL_LG
                } else {
                    size::ROW_DETAIL + space::XS
                })
                .child(
                    div()
                        .id("settings-root-title")
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .typo(Type::BODY_STRONG)
                                .text_color(rgb(t.text_strong))
                                .truncate()
                                .child("Qterm 配置目录"),
                        )
                        .when(short || narrow, |d| d.hover_tip(root_title, t))
                        .when(!short && !narrow, |d| {
                            d.child(
                                div()
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child(root_title),
                            )
                        }),
                )
                .when(!narrow, |row| {
                    row.child(
                        div()
                            .h(px(size::CONTROL_XS))
                            .flex_shrink_0()
                            .px(px(space::SM))
                            .rounded_full()
                            .bg(rgb(t.accent_bg))
                            .border_1()
                            .border_color(rgb(t.group_heading_border()))
                            .flex()
                            .items_center()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.accent))
                            .child("重启后更新"),
                    )
                })
                .child(
                    action("settings-merge-config", "download", "合并配置", can_merge)
                        .h(px(size::CONTROL_SM))
                        .rounded(px(radius::MD))
                        .bg(rgb(t.raised))
                        .border_1()
                        .border_color(rgb(t.border))
                        .when(can_merge, |button| {
                            button.on_click(cx.listener(|v, _, _, cx| v.open_merge_wizard(cx)))
                        }),
                ),
            )
            .child(
                div()
                    .px(px(space::LG))
                    .h(px(if short {
                        size::ROW_DETAIL
                    } else {
                        size::CONTROL_MD + space::XL
                    }))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .child(self.compact_path_input(
                        5,
                        &ed.fields[5],
                        ed.active_field == Some(5),
                        editable,
                        a11y,
                        cx,
                    ))
                    .child(
                        div()
                            .h(px(size::CONTROL_MD))
                            .rounded(px(radius::MD))
                            .overflow_hidden()
                            .bg(rgb(t.raised))
                            .border_1()
                            .border_color(rgb(t.border))
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .child(
                                action("settings-pick-root", "files", "选择目录", editable)
                                    .border_r_1()
                                    .border_color(rgb(t.subtle))
                                    .when(editable, |b| {
                                        b.on_click(cx.listener(|v, _, _, cx| {
                                            v.pick_settings_config_root(cx)
                                        }))
                                    }),
                            )
                            .child(
                                action("settings-reset-root", "refresh", "恢复默认", can_reset)
                                    .when(can_reset, |b| {
                                        b.on_click(cx.listener(move |v, _, _, cx| {
                                            if let Some(target) = &default_target
                                                && let Some(ed) = v
                                                    .dialogs
                                                    .last_mut()
                                                    .and_then(|d| d.settings_editor.as_mut())
                                            {
                                                ed.set_field_value(5, target);
                                                ed.clear_feedback();
                                            }
                                            v.marked.abandon();
                                            cx.notify();
                                        }))
                                    }),
                            ),
                    ),
            );

        let display_root = ed.display_root();
        let subpaths = [
            (
                "核心数据",
                if ed.local {
                    "连接、网络规则与加密凭证"
                } else {
                    "连接、凭证、安全与终端设置"
                },
                "data",
            ),
            (
                "设备数据",
                if ed.local {
                    "本机设置、主机信任与工作区"
                } else {
                    "主机信任与工作区"
                },
                "device",
            ),
            ("缓存", "可安全重新生成的运行数据", "cache"),
        ];
        let mut paths = card().child(
            heading_row(if compact {
                size::CONTROL_MD
            } else {
                size::CONTROL_LG
            })
            .child(
                div()
                    .typo(Type::BODY_STRONG)
                    .text_color(rgb(t.text_strong))
                    .child("配置路径"),
            )
            .child(
                div()
                    .typo(Type::CAPTION)
                    .text_color(rgb(t.dim))
                    .child("随配置目录整体切换"),
            ),
        );
        for (i, (label, desc, part)) in subpaths.into_iter().enumerate() {
            let path = join_subpath(&display_root, part);
            paths = paths.child(
                div()
                    .h(px(if compact { size::ROW } else { size::ROW_DETAIL }))
                    .flex_shrink_0()
                    .when(i > 0, |r| r.border_t_1().border_color(rgb(t.subtle)))
                    .px(px(space::LG))
                    .flex()
                    .items_center()
                    .gap(px(space::LG))
                    .child(
                        div()
                            .id(("settings-path-label", i))
                            .w(px(if compact {
                                64.
                            } else if narrow {
                                140.
                            } else {
                                178.
                            }))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .typo(Type::LABEL)
                                    .text_color(rgb(t.text_strong))
                                    .child(label),
                            )
                            .when(compact, |d| d.hover_tip(desc, t))
                            .when(!compact, |d| {
                                d.child(
                                    div().typo(Type::CAPTION).text_color(rgb(t.dim)).child(desc),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id(("settings-subpath", i))
                            .hover_tip(path.clone(), t)
                            .flex_1()
                            .min_w_0()
                            .font_family(mono())
                            .typo(Type::BODY_SM)
                            .text_color(rgb(t.text))
                            .truncate()
                            .child(path),
                    ),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(gap))
            .child(heading)
            .child(root)
            .child(self.sync_card(ed, compact, narrow, cx))
            .child(paths)
            .into_any_element()
    }
}
