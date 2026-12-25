use super::{Editor, Workbench, display::Mapping, syntax};
use crate::{
    theme::{mono, tabular_figures},
    ui::tool,
    workspace::model::Action,
};
use gpui::{prelude::*, *};
use std::{rc::Rc, time::Duration};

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
                ("close", "取消编辑")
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
                    "edit" | "close" => v.toggle_editing(&key, cx),
                    "save" => v.save_document(&key, cx),
                    _ => v.close_document(key.clone(), false, cx),
                })),
            );
        }
        let block = id.to_owned();
        let font_px = self.env.settings.appearance.file_browser_font_size.pixels();
        doc.sync_scroll(font_px);
        let owner = cx.weak_entity();
        let code_list = list(doc.scroll.clone(), move |i, _, cx| {
            owner
                .upgrade()
                .map(|entity| {
                    entity.update(cx, |v, cx| {
                        let Some(doc) = v
                            .env
                            .tools
                            .get(&block)
                            .and_then(|t| t.files.editor.as_ref())
                        else {
                            return div().into_any_element();
                        };
                        if i >= doc.buffer.lines.len() {
                            return div().into_any_element();
                        }
                        v.editor_line(&block, doc, i, cx)
                    })
                })
                .unwrap_or_else(|| div().into_any_element())
        })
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
            .child({
                let scroll_block = id.to_owned();
                let reduced = cx.reduce_motion();
                let editor_reveal = self.env.tools[id].files.editor_scroll_reveal;
                let editor_scroll = doc.scroll.clone();
                let is_code = doc.markdown.is_none();
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .on_scroll(cx.listener(move |v, _, _, cx| {
                        v.poke_scroll(
                            scroll_block.clone(),
                            crate::workbench::ScrollSlot::Editor,
                            cx,
                        )
                    }))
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
                        None => code_list.into_any_element(),
                    })
                    .when(is_code, |d| {
                        d.child(crate::ui::overlay_scrollbar(
                            format!("editor-{id}"),
                            crate::ui::ScrollMetrics::List(editor_scroll),
                            editor_reveal,
                            t,
                            reduced,
                        ))
                    })
            })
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
        let font_px = f32::from(self.env.settings.appearance.file_browser_font_size.pixels()) + 2.;
        let font_size = px(font_px);
        let row_height = font_size + px(8.);
        let gutter_w = editor_gutter_width(b.lines.len(), font_px);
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
        let has_selection = !selected.is_empty();
        let full_line_selected =
            has_selection && selected.start <= line.start && selected.end > line.end;
        let from = map.display(selected.start.clamp(start, end) - start);
        let to = map.display(selected.end.clamp(start, end) - start);
        let marked = composition.len();
        let cursor = map.display(cursor);
        let language = e.language;
        let mut runs = syntax::runs(language, &value, t);
        if marked > 0 {
            runs = syntax::apply_run_background(
                runs,
                cursor..cursor + marked,
                rgb(t.accent_bg).into(),
            );
        } else if !full_line_selected && to > from {
            runs = syntax::apply_run_background(runs, from..to, rgb(t.selection).into());
        }
        let styled = StyledText::new(value).with_runs(runs);
        let layout = styled.layout().clone();
        let caret_index = cursor + marked;
        let caret_layout = layout.clone();
        let reduced_motion = cx.reduce_motion();
        let caret_overlay = focused.then(|| {
            let weak = cx.weak_entity();
            let caret_color = t.file_active_marker;
            let blink_id = SharedString::from(format!(
                "editor-caret-{id}-{index}-{}-{}",
                e.buffer.cursor, e.buffer.version
            ));
            div()
                .absolute()
                .inset_0()
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            let pos = caret_layout
                                .position_for_index(caret_index)
                                .unwrap_or(bounds.origin);
                            let rect = Bounds::new(pos, size(px(2.), row_height));
                            let _ = weak.update(cx, |v, _| v.caret = Some(rect));
                            rect
                        },
                        move |_, caret, w, _| {
                            w.paint_quad(fill(caret, rgb(caret_color)));
                        },
                    )
                    .size_full(),
                )
                .with_animation(
                    blink_id,
                    Animation::new(Duration::from_millis(1060)).repeat(),
                    move |el, delta| {
                        let visible = reduced_motion || delta < 0.54;
                        el.opacity(if visible { 1.0 } else { 0.0 })
                    },
                )
        });
        let position = Rc::new(move |pt: Point<Pixels>| {
            let offset = layout.index_for_position(pt).unwrap_or_else(|at| at);
            start + map.source(offset).min(end - start)
        });
        let begin = position.clone();
        let key = id.to_owned();
        let file = e.id;
        let show_active_line = current && e.editing && !has_selection;
        let show_active_gutter = current && (e.editing || has_selection);
        div()
            .id(SharedString::from(format!("editor-{id}-{index}")))
            .flex()
            .min_h(row_height)
            .items_stretch()
            .w_full()
            .cursor_text()
            .when(show_active_line, |d| d.bg(rgb(t.surface)))
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(gutter_w))
                    .flex()
                    .items_stretch()
                    .bg(rgb(if show_active_gutter && e.editing {
                        t.raised
                    } else {
                        t.surface
                    }))
                    .border_r_1()
                    .border_color(rgb(t.subtle))
                    .child(
                        div()
                            .w(px(2.))
                            .flex_shrink_0()
                            .when(show_active_gutter, |d| d.bg(rgb(t.file_active_marker))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .pr(px(6.))
                            .font_family(mono())
                            .font_features(tabular_figures())
                            .text_size(px(11.))
                            .line_height(row_height)
                            .text_right()
                            .text_color(rgb(if show_active_gutter {
                                t.file_active_marker
                            } else {
                                t.dim
                            }))
                            .child((index + 1).to_string()),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h(row_height)
                    .pl(px(8.))
                    .flex()
                    .items_stretch()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .min_h(row_height)
                            .pr_2()
                            .when(full_line_selected, |d| d.bg(rgb(t.selection)))
                            .font_family(mono())
                            .text_size(font_size)
                            .line_height(row_height)
                            .child(styled)
                            .when_some(caret_overlay, |d, overlay| d.child(overlay)),
                    ),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, ev: &MouseDownEvent, _, cx| {
                    let at = begin(ev.position);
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
                if ev.pressed_button == Some(MouseButton::Left) && v.editor_selection == Some(file)
                {
                    let at = position(ev.position);
                    if let Some(doc) = v.editor_mut().filter(|doc| doc.id == file)
                        && doc.buffer.cursor != at
                    {
                        doc.buffer.set(at, true);
                        cx.notify();
                    }
                }
            }))
            .into_any_element()
    }
}

fn editor_gutter_width(line_count: usize, font_px: f32) -> f32 {
    let digits = line_count.max(1).ilog10() as usize + 1;
    (digits.max(2) as f32 * (font_px * 0.56).max(6.5) + 16.)
        .round()
        .clamp(30., 62.)
}
