//! General section of System Settings: inline root directory controls, merge trigger,
//! status banner, and derived storage path breakdown.
use super::editor::SettingsEditor;
use crate::ui::HoverTipExt;
use crate::{theme::mono, ui::icon, workbench::Workbench};
use gpui::{prelude::*, *};
use std::path::Path;

fn join_subpath(root: &str, child: &str) -> String {
    if root == "/data" || root.ends_with('/') {
        format!("{}/{child}", root.trim_end_matches('/'))
    } else {
        Path::new(root).join(child).display().to_string()
    }
}

impl Workbench {
    pub(super) fn settings_general_stage(
        &self,
        ed: &SettingsEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let editable = ed.can_edit_root();
        let can_merge = ed.local && ed.pending_root.is_none();
        let can_reset = editable
            && ed
                .default_root
                .as_deref()
                .is_some_and(|def| ed.fields[5].value().trim() != def);
        let default_target = ed.default_root.clone();
        let display_root = ed.display_root();
        let field = &ed.fields[5];
        let active = ed.active_field == Some(5);

        let root_card = div()
            .rounded(px(8.))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text_strong))
                                    .child("Qterm 配置目录"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .line_height(px(13.))
                                    .text_color(rgb(t.dim))
                                    .child("全部配置、设备状态与缓存的根目录"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .h(px(21.))
                                    .px(px(8.))
                                    .rounded_full()
                                    .bg(rgb(t.accent_bg))
                                    .border_1()
                                    .border_color(rgb(t.group_heading_border()))
                                    .flex()
                                    .items_center()
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(t.accent))
                                    .child("重启后更新"),
                            )
                            .child(
                                div()
                                    .id("settings-merge-config")
                                    .role(Role::Button)
                                    .aria_label("合并配置")
                                    .h(px(23.))
                                    .px(px(8.))
                                    .rounded(px(6.))
                                    .bg(rgb(t.raised))
                                    .border_1()
                                    .border_color(rgb(t.border))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .text_size(px(10.))
                                    .text_color(rgb(if can_merge {
                                        t.text
                                    } else {
                                        t.text_disabled
                                    }))
                                    .when(can_merge, |d| {
                                        d.cursor_pointer()
                                            .hover(move |s| s.bg(rgb(t.hover)))
                                            .on_click(
                                                cx.listener(|v, _, _, cx| v.open_merge_wizard(cx)),
                                            )
                                    })
                                    .child(icon(
                                        "download",
                                        11.,
                                        if can_merge { t.icon } else { t.text_disabled },
                                    ))
                                    .child("合并配置"),
                            ),
                    ),
            )
            .child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .child(self.compact_path_input(5, field, active, editable, a11y, cx))
                    .child(
                        div()
                            .h(px(30.))
                            .rounded(px(6.))
                            .bg(rgb(t.raised))
                            .border_1()
                            .border_color(rgb(t.border))
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .id("settings-pick-root")
                                    .role(Role::Button)
                                    .aria_label("选择目录")
                                    .h_full()
                                    .px(px(9.))
                                    .rounded_l(px(5.))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .border_r_1()
                                    .border_color(rgb(t.subtle))
                                    .text_size(px(11.))
                                    .text_color(rgb(if editable {
                                        t.text
                                    } else {
                                        t.text_disabled
                                    }))
                                    .when(editable, |d| {
                                        d.cursor_pointer()
                                            .hover(move |s| s.bg(rgb(t.hover)))
                                            .on_click(cx.listener(|v, _, _, cx| {
                                                v.pick_settings_config_root(cx)
                                            }))
                                    })
                                    .child(icon(
                                        "files",
                                        11.5,
                                        if editable { t.icon } else { t.text_disabled },
                                    ))
                                    .child("选择目录"),
                            )
                            .child(
                                div()
                                    .id("settings-reset-root")
                                    .role(Role::Button)
                                    .aria_label("恢复默认")
                                    .h_full()
                                    .px(px(9.))
                                    .rounded_r(px(5.))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .text_size(px(11.))
                                    .text_color(rgb(if can_reset {
                                        t.text
                                    } else {
                                        t.text_disabled
                                    }))
                                    .when(can_reset, |d| {
                                        d.cursor_pointer()
                                            .hover(move |s| s.bg(rgb(t.hover)))
                                            .on_click(cx.listener(move |v, _, _, cx| {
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
                                    })
                                    .child(icon(
                                        "refresh",
                                        11.,
                                        if can_reset { t.icon } else { t.text_disabled },
                                    ))
                                    .child("恢复默认"),
                            ),
                    ),
            );

        let notice_text = if !ed.local {
            Some("数据目录由服务启动配置指定".to_owned())
        } else if !ed.location_managed {
            Some("当前目录由 --config-dir 启动参数指定".to_owned())
        } else {
            ed.pending_root
                .as_ref()
                .map(|next| format!("已保存新目录，重启后将切换至 {next}"))
        };

        let subpaths = [
            (
                "核心数据",
                if ed.local {
                    "连接、网络规则与加密凭证"
                } else {
                    "连接、凭证、安全与终端设置"
                },
                join_subpath(&display_root, "data"),
            ),
            (
                "设备数据",
                if ed.local {
                    "本机设置、主机信任与工作区"
                } else {
                    "主机信任与工作区"
                },
                join_subpath(&display_root, "device"),
            ),
            (
                "缓存",
                "可安全重新生成的运行数据",
                join_subpath(&display_root, "cache"),
            ),
        ];

        let mut paths_card = div()
            .rounded(px(8.))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(12.))
                    .py(px(7.))
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text_strong))
                            .child("配置路径"),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .line_height(px(13.))
                            .text_color(rgb(t.dim))
                            .child("随配置目录整体切换"),
                    ),
            );

        for (i, (label, desc, path)) in subpaths.into_iter().enumerate() {
            paths_card = paths_card.child(
                div()
                    .when(i > 0, |d| d.border_t_1().border_color(rgb(t.subtle)))
                    .px(px(12.))
                    .py(px(6.5))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .w(px(178.))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(t.text_strong))
                                    .child(label),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .line_height(px(14.))
                                    .text_color(rgb(t.dim))
                                    .child(desc),
                            ),
                    )
                    .child(
                        div()
                            .id(("settings-subpath", i))
                            .hover_tip(path.clone(), t)
                            .flex_1()
                            .min_w_0()
                            .font_family(mono())
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .text_color(rgb(t.text))
                            .truncate()
                            .child(path),
                    ),
            );
        }

        let mut col = div().flex().flex_col().gap(px(8.)).child(root_card);
        if let Some(text) = notice_text {
            col = col.child(
                div()
                    .h(px(30.))
                    .px(px(12.))
                    .rounded(px(7.))
                    .bg(rgb(t.warning_bg))
                    .border_1()
                    .border_color(rgb(t.warning))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .child(icon("help", 12., t.warning))
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .text_color(rgb(t.warning))
                            .truncate()
                            .child(text),
                    ),
            );
        }
        col.child(paths_card).into_any_element()
    }
}
