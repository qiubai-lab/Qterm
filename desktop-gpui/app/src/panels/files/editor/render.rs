use super::{Editor, Workbench, display::Mapping, syntax};
use crate::{ui::tool, workspace::model::Action};
use gpui::{prelude::*, *};
use std::{cell::RefCell, ops::Range, rc::Rc};

impl Workbench {
    pub fn editor_view(&self, id: &str, doc: &Editor, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let mut bar = div()
            .flex()
            .items_center()
            .px_1()
            .gap_1()
            .h(px(43.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(t.border));
        let dirty = doc.buffer.dirty();
        for (icon, label) in [
            ("back", ""),
            ("identity", doc.entry.name.as_str()),
            ("search", ""),
            if doc.editing {
                ("file", "预览")
            } else {
                ("edit", "编辑")
            },
            (
                "save",
                if self.env.tools[id].running.is_some() {
                    "处理中"
                } else if dirty {
                    "保存"
                } else {
                    "已保存"
                },
            ),
        ] {
            let key = id.to_owned();
            if icon == "identity" {
                bar = bar.child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .text_size(px(12.))
                        .text_color(rgb(if dirty { t.accent } else { t.text }))
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("{}{label}", if dirty { "●  " } else { "" })),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(10.))
                                .text_color(rgb(t.muted))
                                .child(doc.entry.path.clone()),
                        ),
                );
                continue;
            }
            if icon == "save" && !doc.editing {
                continue;
            }
            bar = bar.child(
                tool(
                    format!("{id}-editor-{icon}"),
                    icon,
                    label.to_owned(),
                    t,
                    icon == "save" && dirty,
                )
                .on_click(cx.listener(move |v, _, _, cx| match icon {
                    "search" => v.editor_search(key.clone(), false, cx),
                    "edit" | "file" => v.toggle_editing(&key, cx),
                    "save" => v.save_document(&key, cx),
                    _ => v.close_document(key.clone(), false, cx),
                })),
            );
        }
        let block = id.to_owned();
        let list = uniform_list(
            SharedString::from(format!("editor-{id}")),
            doc.buffer.lines.len(),
            cx.processor(move |v, range: Range<usize>, _, cx| {
                let Some(doc) = v
                    .env
                    .tools
                    .get(&block)
                    .and_then(|t| t.files.editor.as_ref())
                else {
                    return vec![];
                };
                range
                    .filter(|&i| i < doc.buffer.lines.len())
                    .map(|i| v.editor_line(&block, doc, i, cx))
                    .collect()
            }),
        )
        .track_scroll(&doc.scroll)
        .flex_1()
        .min_h_0();
        let b = &doc.buffer;
        let row = b.row();
        let col = b.text[b.lines[row]..b.cursor].chars().count() + 1;
        let eol = if b.newline() == "\r\n" { "CRLF" } else { "LF" };
        let compare = id.to_owned();
        let jump = id.to_owned();
        let menu = id.to_owned();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .bg(rgb(t.canvas))
            .child(bar)
            .when_some(self.env.tools[id].files.input.as_ref(), |d, input| {
                d.child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .p_1()
                        .child(self.file_input(id, input, cx)),
                )
            })
            .when(
                !doc.editing
                    && doc.kind() == "markdown"
                    && doc.markdown.is_none()
                    && !doc.buffer.text.is_empty(),
                |d| {
                    d.child(
                        div()
                            .px_2()
                            .text_size(px(11.))
                            .text_color(rgb(t.muted))
                            .child("此文档使用只读源码预览"),
                    )
                },
            )
            .when(doc.conflict.is_some(), |d| {
                d.child(
                    tool(
                        format!("compare-{id}"),
                        "mergeConflict",
                        "比较与处理冲突",
                        t,
                        true,
                    )
                    .on_click(
                        cx.listener(move |v, _, _, cx| v.compare_document(compare.clone(), cx)),
                    ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.document_menu(&menu, e.position, cx)
                        }),
                    )
                    .child(match &doc.markdown {
                        Some(md) => md.render(
                            id,
                            doc.id,
                            t,
                            f32::from(self.env.settings.appearance.file_browser_font_size.pixels())
                                + 2.,
                            cx,
                        ),
                        None => list.into_any_element(),
                    }),
            )
            .when(doc.markdown.is_none(), |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .bg(rgb(t.chrome))
                        .text_size(px(11.))
                        .text_color(rgb(t.muted))
                        .child(
                            tool(
                                format!("goto-{id}"),
                                "",
                                format!("{} 行，{} 列", row + 1, col),
                                t,
                                false,
                            )
                            .on_click(cx.listener(
                                move |v, _, _, cx| v.editor_search(jump.clone(), true, cx),
                            )),
                        )
                        .child(format!("UTF-8    {eol}    {} B", b.text.len())),
                )
            })
            .into_any_element()
    }

    fn editor_line(
        &self,
        id: &str,
        e: &Editor,
        index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let b = &e.buffer;
        let t = self.theme();
        let current = b.row() == index;
        let focused = e.editing
            && !self.tab_ui.editing()
            && self.popover.is_none()
            && self.env.tools[id].files.input.is_none()
            && current
            && self.env.active() == id
            && self.active
            && self.dialogs.is_empty();
        let font_size =
            px(f32::from(self.env.settings.appearance.file_browser_font_size.pixels()) + 2.);
        let row_height = font_size + px(8.);
        let line = b.line(index);
        // Bound shaping work for a minified document on a single line.
        let start = if current {
            b.text
                .ceil_char_boundary(line.start.max(b.cursor.saturating_sub(4096)))
        } else {
            line.start
        };
        let end = b.text.floor_char_boundary(line.end.min(start + 8192));
        let cursor = b.cursor.clamp(start, end) - start;
        let composition = if focused { self.marked.as_str() } else { "" };
        let (value, map) = Mapping::prepare(&b.text[start..end], cursor, composition);
        let selected = b.range();
        let from = map.display(selected.start.clamp(start, end) - start);
        let to = map.display(selected.end.clamp(start, end) - start);
        let marked = composition.len();
        let cursor = map.display(cursor);
        let language = e.language;
        let hit = Rc::new(RefCell::new(None::<(Pixels, ShapedLine)>));
        let measured = hit.clone();
        let weak = cx.weak_entity();
        let canvas = canvas(
            move |bounds, w, cx| {
                let runs = syntax::runs(language, &value, t);
                let line = w
                    .text_system()
                    .shape_line(value.into(), font_size, &runs, None);
                let caret = line.x_for_index(cursor + marked);
                let offset = if current {
                    (caret + px(6.) - bounds.size.width).max(px(0.))
                } else {
                    px(0.)
                };
                let x = bounds.left() - offset;
                let rect = Bounds::new(
                    point(x + caret, bounds.top()),
                    size(px(1.5), bounds.size.height),
                );
                if focused {
                    let _ = weak.update(cx, |v, _| v.caret = Some(rect));
                }
                *measured.borrow_mut() = Some((x, line.clone()));
                (line, x, rect)
            },
            move |bounds, (line, x, caret), w, cx| {
                w.with_content_mask(Some(ContentMask { bounds }), |w| {
                    let span = |a, b| {
                        Bounds::from_corners(
                            point(x + line.x_for_index(a), bounds.top()),
                            point(x + line.x_for_index(b), bounds.bottom()),
                        )
                    };
                    if marked > 0 {
                        w.paint_quad(fill(span(cursor, cursor + marked), rgb(t.accent_bg)))
                    } else if to > from {
                        w.paint_quad(fill(span(from, to), rgb(t.selection)))
                    }
                    let _ = line.paint(
                        point(x, bounds.top()),
                        bounds.size.height,
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                    if focused {
                        w.paint_quad(fill(caret, rgb(t.cursor)))
                    }
                });
            },
        )
        .size_full();
        let position = Rc::new(move |x: Pixels| {
            let hit = hit.borrow();
            let (left, shaped) = hit.as_ref()?;
            let offset = shaped.closest_index_for_x(x - *left);
            Some(start + map.source(offset).min(end - start))
        });
        let begin = position.clone();
        let key = id.to_owned();
        let file = e.id;
        div()
            .id(SharedString::from(format!("editor-{id}-{index}")))
            .flex()
            .h(row_height)
            .items_center()
            .w_full()
            .cursor_text()
            .when(current, |d| d.bg(rgb(t.surface)))
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(55.))
                    .pr_2()
                    .text_size(px(11.))
                    .text_right()
                    .text_color(rgb(if current { t.accent } else { t.dim }))
                    .child((index + 1).to_string()),
            )
            .child(div().flex_1().min_w_0().h_full().child(canvas))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, ev: &MouseDownEvent, _, cx| {
                    let Some(at) = begin(ev.position.x) else {
                        return;
                    };
                    if v.env.locked || !v.dialogs.is_empty() {
                        return;
                    }
                    v.change(Action::Focus(key.clone()), cx);
                    v.marked.abandon();
                    if let Some(state) = v.env.tools.get_mut(&key) {
                        state.files.input = None;
                    }
                    if let Some(doc) = v.editor_mut().filter(|doc| doc.id == file) {
                        doc.buffer.point(at, ev.modifiers.shift, ev.click_count);
                        v.editor_selection = (ev.click_count == 1).then_some(file);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |v, ev: &MouseMoveEvent, _, cx| {
                if ev.pressed_button == Some(MouseButton::Left)
                    && v.editor_selection == Some(file)
                    && let Some(at) = position(ev.position.x)
                    && let Some(doc) = v.editor_mut().filter(|doc| doc.id == file)
                    && doc.buffer.cursor != at
                {
                    doc.buffer.set(at, true);
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}
