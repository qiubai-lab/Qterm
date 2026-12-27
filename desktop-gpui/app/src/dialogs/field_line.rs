//! A single shaped line drives painting, hit testing and IME geometry.
use super::Field;
use crate::{
    design::{Type, size},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use std::{cell::RefCell, ops::Range, rc::Rc, sync::Arc, time::Duration};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Default)]
pub(crate) struct FieldLayout(Rc<RefCell<Option<Measured>>>);

struct Measured {
    line: Arc<LineLayout>,
    bounds: Bounds<Pixels>,
    origin: Pixels,
    scroll: Pixels,
    caret: Bounds<Pixels>,
    masked: bool,
    preedit: Option<(Range<usize>, usize)>,
}

impl FieldLayout {
    pub fn caret(&self) -> Option<Bounds<Pixels>> {
        Some(self.0.borrow().as_ref()?.caret)
    }

    fn hit(&self, x: Pixels, field: &Field, extending: bool) -> Option<usize> {
        let measured = self.0.borrow();
        let m = measured.as_ref()?;
        let edge = x.clamp(m.bounds.left(), m.bounds.right());
        let x = if extending && x != edge {
            // Advance at least one glyph even just beyond the visible edge.
            let distance = (x - edge)
                .abs()
                .clamp(m.line.font_size, m.line.font_size * 3.);
            if x < edge {
                edge - distance
            } else {
                edge + distance
            }
        } else {
            edge
        };
        let mut index = m.line.closest_index_for_x(x - m.origin);
        if let Some((marked, original_end)) = &m.preedit {
            if index >= marked.end {
                index = original_end + (index - marked.end);
            } else if index > marked.start {
                index = marked.start;
            }
        }
        Some(source_index(field.value(), index, m.masked))
    }
}

fn source_index(text: &str, index: usize, masked: bool) -> usize {
    let index = if masked {
        text.char_indices()
            .nth(index / '•'.len_utf8())
            .map_or(text.len(), |(i, _)| i)
    } else {
        index.min(text.len())
    };
    if index == text.len() || text.is_ascii() {
        return index;
    }
    text.grapheme_indices(true)
        .take_while(|(i, _)| *i <= index)
        .last()
        .map_or(0, |(i, _)| i)
}

type FieldOwner = fn(&mut Workbench) -> Option<&mut Field>;

pub(crate) struct FieldDrag {
    owner: FieldOwner,
    layout: FieldLayout,
    last_x: Pixels,
    moved: bool,
}

impl Workbench {
    pub(crate) fn press_dialog_field(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) {
        self.press_field(e, |v| v.dialogs.last_mut()?.current_field(), cx);
    }

    pub(crate) fn press_field(
        &mut self,
        e: &MouseDownEvent,
        owner: FieldOwner,
        cx: &mut Context<Self>,
    ) {
        self.marked.abandon();
        self.cancel_pointer();
        self.last_input = std::time::Instant::now();
        cx.notify();
        let Some(field) = owner(self) else { return };
        if e.click_count >= 2 {
            field.anchor = 0;
            field.cursor = field.value().len();
        } else if let Some(index) = field.layout.hit(e.position.x, field, false) {
            field.cursor = index;
            if !e.modifiers.shift {
                field.anchor = index;
            }
            self.field_drag = Some(FieldDrag {
                owner,
                layout: field.layout.clone(),
                last_x: e.position.x,
                moved: false,
            });
        }
    }

    pub(crate) fn extend_field_selection(
        &mut self,
        x: Pixels,
        release: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(mut drag) = self.field_drag.take() else {
            return;
        };
        let Some(field) = (drag.owner)(self) else {
            return;
        };
        // A replacement input or another focused field must never inherit the drag.
        if !Rc::ptr_eq(&drag.layout.0, &field.layout.0) {
            return;
        }
        // The path editor can be narrower than its preview. A stationary
        // press should only place the caret, even after that width changes.
        drag.moved |= x != drag.last_x;
        if drag.moved
            && (!release || x != drag.last_x)
            && let Some(index) = drag.layout.hit(x, field, true)
            && field.cursor != index
        {
            field.cursor = index;
            cx.notify();
        }
        if !release {
            drag.last_x = x;
            self.field_drag = Some(drag);
        }
    }

    pub(crate) fn field_line<'a>(&'a self, field: &'a Field, active: bool) -> FieldLine<'a> {
        FieldLine {
            view: self,
            field,
            active,
            placeholder: field.placeholder.unwrap_or_default(),
            centered: false,
            masked: field.secret,
            height: Type::BODY_SM.line,
            caret_color: self.theme().accent,
            show_caret: active,
            blink: None,
        }
    }
}

pub(crate) struct FieldLine<'a> {
    view: &'a Workbench,
    field: &'a Field,
    active: bool,
    pub placeholder: &'a str,
    pub centered: bool,
    pub masked: bool,
    pub height: f32,
    pub caret_color: u32,
    pub show_caret: bool,
    pub blink: Option<SharedString>,
}

// Keep the previous viewport until the caret actually crosses an edge.
// Re-centering on every move would change the character under the pointer.
fn scroll_for_caret(previous: Pixels, caret: Pixels, width: Pixels, line: Pixels) -> Pixels {
    let visible = (width - px(size::CARET_WIDTH)).max(px(0.));
    previous
        .min(caret)
        .max(caret - visible)
        .min((line - visible).max(px(0.)))
}

impl FieldLine<'_> {
    pub fn render(self, cx: &Context<Workbench>) -> Div {
        let t = self.view.theme();
        let field = self.field;
        let masked = self.masked;
        let visible = |s: &str| {
            if masked {
                "•".repeat(s.chars().count())
            } else {
                s.replace(['\r', '\n'], " ")
            }
        };
        let offset = |i| {
            if masked {
                field.value()[..i].chars().count() * '•'.len_utf8()
            } else {
                i
            }
        };
        let mut value = visible(field.value());
        let mut cursor = offset(field.cursor);
        let anchor = offset(field.anchor);
        let mut range = if self.active {
            anchor.min(cursor)..anchor.max(cursor)
        } else {
            0..0
        };
        let mut preedit = None;
        if self.active && !self.view.marked.is_empty() {
            let marked = visible(&self.view.marked);
            value.replace_range(range.clone(), &marked);
            cursor = range.start + marked.len();
            preedit = Some((range.start..cursor, range.end));
            range.end = cursor;
        }
        let empty = value.is_empty();
        if empty {
            value = self.placeholder.to_owned();
        }
        let entity = cx.weak_entity();
        let layout = field.layout.clone();
        let dragging = self
            .view
            .field_drag
            .as_ref()
            .filter(|d| d.moved && Rc::ptr_eq(&d.layout.0, &layout.0))
            .map(|d| d.last_x);
        let line = canvas(
            move |bounds, window, cx| {
                let style = window.text_style();
                let font_size = style.font_size.to_pixels(window.rem_size());
                let mut runs = Vec::with_capacity(3);
                if !range.is_empty() {
                    if range.start != 0 {
                        runs.push(style.to_run(range.start));
                    }
                    let mut selected = style.to_run(range.len());
                    selected.color = rgb(if preedit.is_some() {
                        t.accent
                    } else {
                        t.selection_foreground
                    })
                    .into();
                    runs.push(selected);
                }
                if range.end < value.len() || runs.is_empty() {
                    let mut tail = style.to_run(if range.is_empty() {
                        value.len()
                    } else {
                        value.len() - range.end
                    });
                    if empty {
                        tail.color = rgb(t.dim).into();
                    }
                    runs.push(tail);
                }
                let line = window
                    .text_system()
                    .shape_line(value.into(), font_size, &runs, None);
                let caret = line.x_for_index(cursor);
                let width = bounds.size.width;
                let scroll = if self.active && !empty {
                    let prev = layout.0.borrow().as_ref().map_or(px(0.), |m| m.scroll);
                    scroll_for_caret(prev, caret, width, line.width())
                } else {
                    px(0.)
                };
                let padding = if self.centered {
                    ((width - line.width()) / 2.).max(px(0.))
                } else {
                    px(0.)
                };
                let origin = bounds.left() + padding - scroll;
                let rect = Bounds::new(
                    point(origin + caret, bounds.top()),
                    size(px(size::CARET_WIDTH), bounds.size.height),
                );
                if self.active {
                    let _ = entity.update(cx, |v, _| v.caret = Some(rect));
                    if let Some(x) = dragging
                        && ((x < bounds.left() && scroll > px(0.))
                            || (x > bounds.right() && origin + line.width() > bounds.right()))
                    {
                        // Repeat after the new viewport is measured, even with a stationary mouse.
                        window.on_next_frame(move |_, cx| {
                            let _ = entity.update(cx, |v, cx| {
                                if v.field_drag
                                    .as_ref()
                                    .is_some_and(|d| d.moved && d.last_x == x)
                                {
                                    v.extend_field_selection(x, false, cx);
                                }
                            });
                        });
                    }
                }
                let highlight = (!range.is_empty() && preedit.is_none()).then(|| {
                    Bounds::from_corners(
                        point(origin + line.x_for_index(range.start), bounds.top()),
                        point(origin + line.x_for_index(range.end), bounds.bottom()),
                    )
                });
                *layout.0.borrow_mut() = Some(Measured {
                    line: Arc::clone(&line),
                    bounds,
                    origin,
                    scroll,
                    caret: rect,
                    masked,
                    preedit,
                });
                (line, origin, highlight)
            },
            move |bounds, (line, x, highlight), w, cx| {
                w.with_content_mask(Some(ContentMask { bounds }), |w| {
                    if let Some(rect) = highlight {
                        w.paint_quad(fill(rect, rgb(t.selection)));
                    }
                    let _ = line.paint(
                        point(x, bounds.top()),
                        bounds.size.height,
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                });
            },
        )
        .size_full();
        let mut content = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(self.height))
            .overflow_hidden()
            .child(line);
        if self.show_caret {
            let layout = field.layout.clone();
            let caret = canvas(
                |_, _, _| (),
                move |_, _, w, _| {
                    if let Some(rect) = layout.caret() {
                        w.paint_quad(fill(rect, rgb(self.caret_color)));
                    }
                },
            )
            .absolute()
            .inset_0();
            if let Some(id) = self.blink.filter(|_| !cx.reduce_motion()) {
                content = content.child(caret.with_animation(
                    id,
                    Animation::new(Duration::from_millis(1060)).repeat(),
                    |el, delta| el.opacity(if delta < 0.54 { 1. } else { 0. }),
                ));
            } else {
                content = content.child(caret);
            }
        }
        content
    }
}

#[cfg(test)]
mod tests {
    use super::{scroll_for_caret, source_index};
    use gpui::px;

    #[test]
    fn hit_offsets_keep_graphemes_and_masked_unicode_intact() {
        let text = "C:\\资料\\e\u{301}🔒";
        let e = text.find('e').unwrap();
        assert_eq!(source_index(text, e + 1, false), e);
        assert_eq!(source_index(text, e + 2, false), e);
        assert_eq!(source_index(text, 4 * '•'.len_utf8(), true), "C:\\资".len());
        assert_eq!(source_index(text, usize::MAX, false), text.len());
        assert_eq!(source_index("", 10, false), 0);
    }

    #[test]
    fn dragging_backwards_in_a_long_path_does_not_shift_visible_text() {
        let scroll = |prev, x| scroll_for_caret(px(prev), px(x), px(101.), px(300.));
        assert_eq!(scroll(0., 300.), px(200.));
        assert_eq!(scroll(200., 245.), px(200.));
        assert_eq!(scroll(200., 190.), px(190.));
        assert_eq!(scroll(190., 297.), px(197.));
    }
}
