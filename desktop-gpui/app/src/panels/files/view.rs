use super::Workbench;
use crate::{
    theme::mono,
    ui::{icon, tool},
};
use gpui::{prelude::*, *};
use std::ops::Range;

fn bytes(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{:.1} KiB", n as f64 / 1024.),
        _ => format!("{:.1} MiB", n as f64 / 1_048_576.),
    }
}

fn format_mode(mode: u32) -> String {
    let bits = mode & 0o777;
    let triad = |shift: u32| {
        let v = (bits >> shift) & 7;
        format!(
            "{}{}{}",
            if v & 4 != 0 { 'r' } else { '-' },
            if v & 2 != 0 { 'w' } else { '-' },
            if v & 1 != 0 { 'x' } else { '-' },
        )
    };
    format!("{}{}{}", triad(6), triad(3), triad(0))
}

impl Workbench {
    pub fn file_view(&self, id: &str, path: &str, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let files = &self.env.tools[id].files;
        if let Some(editor) = &files.editor {
            return self.editor_view(id, editor, cx);
        }
        if let Some(preview) = &files.image {
            return self.preview_view(id, preview, cx);
        }
        let mut bar = div()
            .h(px(34.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .px_1()
            .gap_1()
            .bg(rgb(t.block_header_bg))
            .border_b_1()
            .border_color(rgb(t.subtle));
        let size = self.env.settings.appearance.file_browser_font_size.pixels() as f32;
        for name in ["back", "edit", "search", "filePlus", "folderPlus"] {
            let block = id.to_owned();
            let folder = path.to_owned();
            let active = name == "search" && !files.filter.is_empty();
            bar = bar.child(
                tool(format!("{id}/{name}"), name, "", t, active)
                    .when(name == "edit", |d| {
                        d.flex_1().min_w_0().justify_start().child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_family(mono())
                                .text_size(px(size))
                                .child(path.to_owned()),
                        )
                    })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.file_command(block.clone(), folder.clone(), name, cx)
                    })),
            );
        }
        let upload = self.supports_transfer(id);
        let key = id.to_owned();
        let folder = path.to_owned();
        if upload {
            bar =
                bar.child(
                    tool(format!("upload-{id}"), "upload", "", t, false).on_click(cx.listener(
                        move |v, _, _, cx| v.select_upload(key.clone(), folder.clone(), cx),
                    )),
                );
        }
        let key = id.to_owned();
        let folder = path.to_owned();
        let mut view = div()
            .id(SharedString::from(format!("file-drop-{id}")))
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
            })
            .children(self.progress_view(id, cx));
        let Some(dir) = &files.listing else {
            return view.into_any_element();
        };
        let entries = dir
            .entries
            .iter()
            .enumerate()
            .filter_map(|(ix, row)| {
                (files.filter.is_empty() || row.name.to_lowercase().contains(&files.filter))
                    .then_some(ix)
            })
            .collect::<Vec<_>>();
        let count = entries.len();
        let total = dir.entries.len();
        let selected_count = files.selected.len();
        let dir = dir.clone();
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
                    let selected_set = &v.env.tools[&block].files.selected;
                    range
                        .map(|index| {
                            let entry = &dir.entries[entries[index]];
                            let folder = entry.is_directory;
                            let is_selected = selected_set.contains(&entry.path);
                            let id = block.clone();
                            let more = block.clone();
                            let right = block.clone();
                            let select_path = entry.path.clone();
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
                                t.surface
                            };
                            let row_border = if is_selected {
                                t.file_selection_marker
                            } else {
                                t.surface
                            };
                            let hover_bg = if is_selected {
                                t.file_selection_surface
                            } else {
                                t.file_active_surface
                            };
                            div()
                                .id(SharedString::from(format!("row-{block}-{index}")))
                                .role(Role::ListItem)
                                .aria_selected(is_selected)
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
                                                .font_weight(if is_selected {
                                                    FontWeight::MEDIUM
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .child(entry.name.clone()),
                                        )
                                        .when(entry.is_symlink, |d| {
                                            d.child(icon("externalLink", 12., secondary_fg))
                                        })
                                        .when_some(entry.permission_mode, |d, mode| {
                                            d.child(
                                                div()
                                                    .font_family(mono())
                                                    .text_size(px((size - 1.).max(9.5)))
                                                    .text_color(rgb(secondary_fg))
                                                    .flex_shrink_0()
                                                    .child(format_mode(mode)),
                                            )
                                        })
                                        .when(!folder, |d| {
                                            d.child(
                                                div()
                                                    .min_w(px(56.))
                                                    .text_right()
                                                    .font_family(mono())
                                                    .text_size(px((size - 0.5).max(10.)))
                                                    .text_color(rgb(secondary_fg))
                                                    .flex_shrink_0()
                                                    .child(bytes(entry.size)),
                                            )
                                        })
                                        .child(
                                            tool(
                                                format!("more-{block}-{index}"),
                                                "more",
                                                "",
                                                t,
                                                false,
                                            )
                                            .on_click(
                                                cx.listener(move |v, _, _, cx| {
                                                    cx.stop_propagation();
                                                    v.file_menu(more.clone(), menu.clone(), cx)
                                                }),
                                            ),
                                        ),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |v, _, _, cx| {
                                        v.select_file_row(&right, context.path.clone(), false, cx);
                                        v.file_menu(right.clone(), context.clone(), cx)
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                                        let multi = if cfg!(target_os = "macos") {
                                            e.modifiers.platform
                                        } else {
                                            e.modifiers.control
                                        };
                                        v.select_file_row(&id, select_path.clone(), multi, cx);
                                        if e.click_count >= 2 {
                                            v.open_entry(&id, click.clone(), cx);
                                        }
                                    }),
                                )
                        })
                        .collect()
                }),
            )
            .flex_1()
            .min_h_0();
            view = view.child(list);
        }
        let summary = match (total == count, selected_count) {
            (true, 0) => format!("{count} 项"),
            (true, n) => format!("已选 {n} 项 · 共 {count} 项"),
            (false, 0) => format!("显示 {count} / {total} 项"),
            (false, n) => format!("已选 {n} 项 · 显示 {count} / {total} 项"),
        };
        view.child(
            div()
                .text_size(px(11.))
                .px_2()
                .py_1()
                .border_t_1()
                .border_color(rgb(t.subtle))
                .text_color(rgb(t.muted))
                .child(summary),
        )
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
    }
}
