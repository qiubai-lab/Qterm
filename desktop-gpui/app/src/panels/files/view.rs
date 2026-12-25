use super::{Target, Workbench, browser::Column};
use crate::{
    theme::mono,
    ui::{HoverTipExt, icon, tool, tool_with_hint},
};
use gpui::{prelude::*, *};
use std::ops::Range;

pub(super) fn bytes(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{:.1} KiB", n as f64 / 1024.),
        1_048_576..=1_073_741_823 => format!("{:.1} MiB", n as f64 / 1_048_576.),
        _ => format!("{:.1} GiB", n as f64 / 1_073_741_824.),
    }
}

pub(super) fn format_mode(mode: u32) -> String {
    let bits = mode & 0o777;
    let triad = |shift: u32| {
        let v = (bits >> shift) & 7;
        format!(
            "{}{}{}",
            if v & 4 != 0 { 'r' } else { '-' },
            if v & 2 != 0 { 'w' } else { '-' },
            match (mode & (0o1000 << (shift / 3)) != 0, v & 1 != 0, shift) {
                (true, true, 0) => 't',
                (true, false, 0) => 'T',
                (true, true, _) => 's',
                (true, false, _) => 'S',
                (false, true, _) => 'x',
                _ => '-',
            },
        )
    };
    format!("{}{}{}", triad(6), triad(3), triad(0))
}

pub(super) fn modified(timestamp: Option<u64>) -> String {
    timestamp
        .and_then(|n| i64::try_from(n).ok())
        .and_then(|n| chrono::DateTime::from_timestamp(n, 0))
        .map_or_else(
            || "—".into(),
            |dt| {
                dt.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            },
        )
}

fn column(key: Column, size: f32) -> Div {
    let width = match key {
        Column::Name => return div().flex_1().min_w(relative(0.27)).truncate(),
        Column::Size => 6.,
        Column::Modified => 10.,
        Column::Permissions => 5.8,
    };
    div()
        .w(px(size * width))
        .min_w_0()
        .flex_shrink(1.)
        .truncate()
        .text_right()
}

impl Workbench {
    pub fn file_view(&self, id: &str, path: &str, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let state = &self.env.tools[id];
        let files = &state.files;
        if let Some(editor) = &files.editor {
            return div()
                .flex()
                .flex_col()
                .min_h_0()
                .flex_1()
                .children(self.progress_view(id, cx))
                .child(self.editor_view(id, editor, cx))
                .into_any_element();
        }
        if let Some(preview) = &files.image {
            return div()
                .flex()
                .flex_col()
                .min_h_0()
                .flex_1()
                .children(self.progress_view(id, cx))
                .child(self.preview_view(id, preview, cx))
                .into_any_element();
        }
        let block = id.to_owned();
        let mut bar = div()
            .h(px(34.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .px(px(6.))
            .gap(px(4.))
            .bg(t.block_header_background(false))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .children(files.navigation.buttons(
                &format!("{id}/"),
                path,
                state.running.is_some(),
                t,
                cx,
                move |v, path, cx| v.browse(&block, path, cx),
            ));
        let size = self.env.settings.appearance.file_browser_font_size.pixels() as f32;
        for (name, hint) in [
            ("edit", "单击编辑路径"),
            ("filePlus", "创建文件"),
            ("folderPlus", "创建文件夹"),
            ("search", "筛选当前目录"),
        ] {
            if name == "edit"
                && let Some(input) = files.input.as_ref().filter(|i| i.target == Target::Path)
            {
                bar = bar.child(self.file_input(id, input, cx));
                continue;
            }
            if name == "edit" {
                let block = id.to_owned();
                let folder = path.to_owned();
                let line_h = (size * 1.35).ceil().max(16.);
                bar = bar.child(
                    div()
                        .id(SharedString::from(format!("{id}/{name}")))
                        .role(Role::Button)
                        .aria_label(hint)
                        .hover_tip(hint, t)
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(crate::design::space::SM))
                        .h(px(26.))
                        .pl(px(crate::design::space::MD))
                        .pr(px(crate::design::space::MD))
                        .rounded(px(crate::design::radius::MD))
                        .bg(rgb(t.control_bg()))
                        .border_1()
                        .border_color(rgb(t.border))
                        .cursor_text()
                        .hover(move |s| s.border_color(rgb(t.focus)))
                        .child(icon("files", crate::design::size::ICON_XS, t.icon))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h(px(line_h))
                                .flex()
                                .items_center()
                                .truncate()
                                .font_family(mono())
                                .text_size(px(size))
                                .line_height(px(line_h))
                                .text_color(rgb(t.text))
                                .child(path.to_owned()),
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.file_command(block.clone(), folder.clone(), name, cx)
                        })),
                );
                continue;
            }
            let block = id.to_owned();
            let folder = path.to_owned();
            let active = name == "search"
                && (!files.filter.is_empty()
                    || files
                        .input
                        .as_ref()
                        .is_some_and(|i| i.target == Target::Filter));
            bar = bar.child(
                tool_with_hint(format!("{id}/{name}"), name, "", t, active, hint).on_click(
                    cx.listener(move |v, _, _, cx| {
                        v.file_command(block.clone(), folder.clone(), name, cx)
                    }),
                ),
            );
        }
        let upload = self.supports_transfer(id);
        let key = id.to_owned();
        let folder = path.to_owned();
        if upload {
            bar = bar.child(
                tool_with_hint(
                    format!("upload-{id}"),
                    "upload",
                    "",
                    t,
                    false,
                    "上传到当前目录",
                )
                .on_click(cx.listener(move |v, ev: &ClickEvent, _, cx| {
                    v.last_pointer = ev.position();
                    v.select_upload(key.clone(), folder.clone(), cx)
                })),
            );
        }
        let refresh_id = id.to_owned();
        let refresh_path = path.to_owned();
        bar = bar.child(
            tool_with_hint(
                format!("refresh-{id}"),
                "refresh",
                "",
                t,
                false,
                "刷新文件夹",
            )
            .on_click(cx.listener(move |v, _, _, cx| {
                v.file_command(refresh_id.clone(), refresh_path.clone(), "refresh", cx)
            })),
        );
        let key = id.to_owned();
        let folder = path.to_owned();
        let mut view = div()
            .id(SharedString::from(format!("file-drop-{id}")))
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(bar)
            .when(upload, |d| {
                d.drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(rgb(t.accent_bg)))
                    .on_drop(cx.listener(move |v, paths: &ExternalPaths, _, cx| {
                        v.confirm_upload(key.clone(), folder.clone(), paths.paths().to_vec(), cx)
                    }))
            });
        if let Some(input) = files.input.as_ref().filter(|i| i.target == Target::Filter) {
            view = view.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .p_1()
                    .child(self.file_input(id, input, cx)),
            );
        } else if !files.filter.is_empty() {
            let key = id.to_owned();
            view = view.child(
                tool(
                    format!("filter-{id}"),
                    "close",
                    format!("筛选 · {}", files.filter),
                    t,
                    true,
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(state) = v.env.tools.get_mut(&key) {
                        state.files.filter.clear();
                        state.files.rebuild();
                        cx.notify()
                    }
                })),
            );
        }
        let Some(dir) = &files.listing else {
            return view.children(self.progress_view(id, cx)).into_any_element();
        };
        let mut head = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(25.))
            .pl(px(13.))
            .pr(px(9.))
            .gap_2()
            .bg(rgb(t.block_header_bg))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .text_size(px(11.));
        for (key, label) in [
            (Column::Name, "名称"),
            (Column::Size, "大小"),
            (Column::Permissions, "权限"),
            (Column::Modified, "修改时间"),
        ] {
            let block = id.to_owned();
            let direction = files.sort.filter(|(k, _)| *k == key).map(|(_, desc)| desc);
            let indicator = match direction {
                None => "↕",
                Some(false) => "↑",
                Some(true) => "↓",
            };
            head = head.child(
                column(key, size)
                    .id(SharedString::from(format!("sort-{id}-{label}")))
                    .role(Role::Button)
                    .aria_label(format!("{label} {indicator}"))
                    .cursor_pointer()
                    .text_color(rgb(if direction.is_some() {
                        t.accent
                    } else {
                        t.muted
                    }))
                    .hover(move |s| s.text_color(rgb(t.text_strong)))
                    .child(format!("{label} {indicator}"))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(state) = v.env.tools.get_mut(&block) {
                            state.files.sort_by(key);
                            cx.notify();
                        }
                    })),
            );
        }
        view = view.child(head.child(div().w(px(26.)).flex_shrink_0()));
        let count = files.rows.len();
        let total = dir.entries.len();
        let selected_count = files.selected.len();

        let block = id.to_owned();
        if count == 0 {
            view = view.child(
                div()
                    .flex_1()
                    .p_4()
                    .text_color(rgb(t.muted))
                    .child(if total == 0 {
                        "空目录"
                    } else {
                        "没有匹配的文件"
                    }),
            );
        } else {
            let list = uniform_list(
                SharedString::from(format!("listing-{id}")),
                count,
                cx.processor(move |v, range: Range<usize>, _, cx| {
                    let Some(files) = v.env.tools.get(&block).map(|s| &s.files) else {
                        return vec![];
                    };
                    let Some(dir) = files.listing.as_ref() else {
                        return vec![];
                    };
                    let selected_set = &files.selected;
                    range
                        .filter(|&index| index < files.rows.len())
                        .map(|index| {
                            let entry_idx = files.rows[index];
                            let entry = &dir.entries[entry_idx];
                            let meta = files.row_meta.get(entry_idx);
                            let folder = entry.is_directory;
                            let is_selected = selected_set.contains(&entry.path);
                            let id = block.clone();
                            let more = block.clone();
                            let right = block.clone();

                            let click = entry.clone();
                            let menu = entry.clone();
                            let context = entry.clone();
                            let fg = if is_selected {
                                t.file_selection_fg
                            } else {
                                t.text
                            };
                            let secondary_fg = if is_selected {
                                t.file_selection_secondary_fg
                            } else {
                                t.dim
                            };
                            let icon_col = if is_selected {
                                t.file_selection_marker
                            } else if folder {
                                t.file_active_marker
                            } else {
                                t.icon
                            };
                            let row_bg = if is_selected {
                                t.file_selection_surface
                            } else {
                                t.canvas
                            };
                            let row_border = if is_selected {
                                t.file_selection_marker
                            } else {
                                t.canvas
                            };
                            let hover_bg = if is_selected {
                                t.file_selection_surface
                            } else {
                                t.file_active_surface
                            };
                            let name_text: SharedString = meta
                                .map(|m| m.name.clone())
                                .unwrap_or_else(|| entry.name.clone().into());
                            let tooltip_text: SharedString = meta
                                .map(|m| m.tooltip.clone())
                                .unwrap_or_else(|| entry.name.clone().into());
                            let size_text: SharedString =
                                meta.map(|m| m.size.clone()).unwrap_or_else(|| "—".into());
                            let mode_text: SharedString =
                                meta.map(|m| m.mode.clone()).unwrap_or_else(|| "—".into());
                            let mod_text: SharedString = meta
                                .map(|m| m.modified.clone())
                                .unwrap_or_else(|| "—".into());
                            div()
                                .id(SharedString::from(format!("row-{block}-{index}")))
                                .role(Role::ListItem)
                                .aria_selected(is_selected)
                                .aria_label(name_text.clone())
                                .when(name_text.len() > 26 || entry.is_symlink, |d| {
                                    d.hover_tip(tooltip_text, t)
                                })
                                .h(px(size + 16.))
                                .w_full()
                                .px(px(4.))
                                .py(px(1.))
                                .child(
                                    div()
                                        .size_full()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .pl_2()
                                        .pr_1()
                                        .rounded(px(4.))
                                        .cursor_pointer()
                                        .bg(rgb(row_bg))
                                        .border_1()
                                        .border_color(rgb(row_border))
                                        .text_size(px(size))
                                        .text_color(rgb(fg))
                                        .hover(move |s| s.bg(rgb(hover_bg)))
                                        .child(
                                            column(Column::Name, size)
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(icon(
                                                    if folder { "files" } else { "file" },
                                                    14.,
                                                    icon_col,
                                                ))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .child(name_text),
                                                )
                                                .when(entry.is_symlink, |d| {
                                                    d.child(
                                                        div()
                                                            .px(px(4.))
                                                            .py(px(1.))
                                                            .rounded(px(4.))
                                                            .bg(rgb(t.raised))
                                                            .border_1()
                                                            .border_color(rgb(t.border))
                                                            .text_size(px(9.))
                                                            .text_color(rgb(secondary_fg))
                                                            .child("链接"),
                                                    )
                                                }),
                                        )
                                        .children(
                                            [
                                                (Column::Size, size_text),
                                                (Column::Permissions, mode_text),
                                                (Column::Modified, mod_text),
                                            ]
                                            .into_iter()
                                            .map(
                                                |(key, text)| {
                                                    column(key, size)
                                                        .font_family(mono())
                                                        .text_size(px((size - 1.).max(9.5)))
                                                        .text_color(rgb(secondary_fg))
                                                        .child(text)
                                                },
                                            ),
                                        )
                                        .child(
                                            tool(
                                                format!("more-{block}-{index}"),
                                                "more",
                                                "",
                                                t,
                                                false,
                                            )
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation()
                                            })
                                            .on_click(
                                                cx.listener(move |v, ev: &ClickEvent, _, cx| {
                                                    cx.stop_propagation();
                                                    v.file_menu(
                                                        more.clone(),
                                                        menu.clone(),
                                                        ev.position(),
                                                        cx,
                                                    )
                                                }),
                                            ),
                                        ),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                                        v.file_menu(right.clone(), context.clone(), e.position, cx)
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                                        v.click_file(&id, &click, e, cx)
                                    }),
                                )
                        })
                        .collect()
                }),
            )
            .track_scroll(&files.scroll)
            .flex_1()
            .min_h_0();
            let scroll_block = id.to_owned();
            let reduced = cx.reduce_motion();
            view = view.child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .on_scroll(cx.listener(move |v, _, _, cx| {
                        v.poke_scroll(
                            scroll_block.clone(),
                            crate::workbench::ScrollSlot::Files,
                            cx,
                        )
                    }))
                    .child(list)
                    .child(crate::ui::overlay_scrollbar(
                        format!("files-{id}"),
                        crate::ui::ScrollMetrics::UniformList(files.scroll.clone()),
                        files.scroll_reveal,
                        t,
                        reduced,
                    )),
            );
        }
        let folder_count = files.folder_count;
        let file_count = total.saturating_sub(folder_count);
        let summary = if selected_count > 1 {
            format!("{selected_count} 项已选择")
        } else if total != count {
            format!("筛选 {count} / {total} 项（{folder_count} 个文件夹 · {file_count} 个文件）")
        } else {
            format!("{folder_count} 个文件夹 · {file_count} 个文件")
        };
        view.child(
            div()
                .h(px(26.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .px(px(10.))
                .bg(rgb(t.block_header_bg))
                .border_t_1()
                .border_color(rgb(t.subtle))
                .text_size(px(10.))
                .text_color(rgb(t.dim))
                .child(summary),
        )
        .children(self.progress_view(id, cx))
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::format_mode;

    #[test]
    fn formats_unix_permission_bits() {
        assert_eq!(format_mode(0o100644), "rw-r--r--");
        assert_eq!(format_mode(0o040755), "rwxr-xr-x");
        assert_eq!(format_mode(0o600), "rw-------");
        assert_eq!(format_mode(0o7744), "rwsr-Sr-T");
    }
}
