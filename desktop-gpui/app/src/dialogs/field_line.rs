//! A single shaped line drives painting, hit testing and IME geometry.
use super::Field;
use crate::{
    design::{Type, Typography, radius, size, space},
    theme::mono,
    ui::{HoverTipExt, clear_hover_tip, icon},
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
    reveal_bounds: Option<Bounds<Pixels>>,
    masked: bool,
    preedit: Option<(Range<usize>, usize)>,
}

impl FieldLayout {
    pub fn caret(&self) -> Option<Bounds<Pixels>> {
        Some(self.0.borrow().as_ref()?.caret)
    }

    pub fn reveal_bounds(&self) -> Option<Bounds<Pixels>> {
        self.0.borrow().as_ref()?.reveal_bounds
    }

    pub fn is_masked(&self) -> bool {
        self.0.borrow().as_ref().is_some_and(|line| line.masked)
    }

    fn same_field(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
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
        if !drag.layout.same_field(&field.layout) {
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
    /// Shared frame for form fields, including the lock screen and compact wizard.
    pub fn input(
        self,
        id: impl Into<ElementId>,
        leading_icon: Option<&'static str>,
        a11y: bool,
        cx: &Context<Workbench>,
    ) -> Stateful<Div> {
        let t = self.view.theme();
        let field = self.field;
        let active = self.active;
        div()
            .id(id.into())
            .role(if field.secret {
                Role::PasswordInput
            } else {
                Role::TextInput
            })
            .aria_label(field.label.clone())
            .when(a11y && !field.secret, |d| {
                d.aria_value(field.value().to_owned())
            })
            // An outgoing form can still paint its focus ring while the
            // underlying input has already reclaimed accessibility focus.
            .when(a11y && active, |d| d.aria_active_descendant())
            .flex()
            .items_center()
            .gap(px(space::MD))
            .h(px(size::CONTROL_LG))
            .flex_shrink_0()
            .px(px(space::MD + space::XXS))
            .when(field.secret, |d| d.pr(px(space::SM)))
            .rounded(px(radius::MD))
            .bg(rgb(t.control_bg()))
            .border_1()
            .border_color(rgb(if active { t.focus } else { t.border }))
            .when(active, |d| d.shadow(t.input_focus_shadow()))
            .cursor_text()
            .typo(Type::BODY)
            .text_color(rgb(t.text_strong))
            .when_some(leading_icon, |d, name| {
                d.child(icon(
                    name,
                    size::ICON_SM,
                    if active { t.accent } else { t.muted },
                ))
            })
            .child(self.render(cx))
    }

    pub fn render(self, cx: &Context<Workbench>) -> Div {
        let field = self.field;
        if !field.secret {
            return self.render_line(false, cx);
        }

        let t = self.view.theme();
        let revealed = self
            .view
            .password_reveal
            .as_ref()
            .is_some_and(|held| held.same_field(&field.layout));
        let target = field.layout.clone();
        let measured = target.clone();
        let button = div()
            .id("password-reveal")
            .role(Role::Button)
            .aria_label(format!("按住显示{}", field.label))
            .size(px(size::CONTROL_SM))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::SM))
            .cursor_pointer()
            .when(revealed, |d| d.bg(rgb(t.accent_bg)))
            .when(!revealed, |d| {
                d.hover_tip("按住显示密码，松开隐藏", t)
                    .hover(move |s| s.bg(rgb(t.hover)))
            })
            .child(icon(
                if revealed { "eyeOff" } else { "eye" },
                size::ICON_MD,
                if revealed { t.accent } else { t.icon },
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    clear_hover_tip(cx);
                    v.cancel_pointer();
                    v.last_input = std::time::Instant::now();
                    v.password_reveal = Some(target.clone());
                    cx.notify();
                }),
            );
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(space::SM))
            .child(self.render_line(revealed, cx))
            .child(button)
            .on_children_prepainted(move |children, window, _| {
                if let Some(line) = measured.0.borrow_mut().as_mut() {
                    line.reveal_bounds = Some(children[1].intersect(&window.content_mask().bounds));
                }
            })
    }

    fn render_line(self, revealed: bool, cx: &Context<Workbench>) -> Div {
        let t = self.view.theme();
        let field = self.field;
        // Only change the painted line. Clipboard, accessibility and exit
        // snapshots must still treat a visible password as a secret.
        let masked = field.secret && !revealed;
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
            .filter(|d| d.moved && d.layout.same_field(&layout))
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
                    reveal_bounds: None,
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
            .when(revealed && !empty, |d| d.font_family(mono()))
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
