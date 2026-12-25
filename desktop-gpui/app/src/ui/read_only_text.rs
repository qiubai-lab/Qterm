//! Selectable, soft-wrapped output. The original string owns all selection offsets.
use crate::{
    design::{Type, Typography, radius, space},
    theme::{Theme, mono},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use std::{cell::Cell, ops::Range, rc::Rc};

#[derive(Clone, Copy)]
struct Selection {
    anchor: usize,
    cursor: usize,
    dragging: bool,
}

impl Selection {
    fn range(self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }
}

/// Create a fresh instance when the source changes, so an old selection or
/// scroll offset can never be applied to a different value.
#[derive(Clone)]
pub(crate) struct ReadOnlyText {
    text: SharedString,
    selection: Rc<Cell<Option<Selection>>>,
    pub(crate) scroll: ScrollHandle,
}

impl ReadOnlyText {
    pub(crate) fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            selection: Default::default(),
            scroll: Default::default(),
        }
    }

    pub(crate) fn value(&self) -> &str {
        &self.text
    }

    pub(crate) fn focused(&self) -> bool {
        self.selection.get().is_some()
    }

    pub(crate) fn selected_text(&self) -> Option<&str> {
        let range = self.selection.get()?.range();
        (!range.is_empty()).then(|| &self.text[range])
    }

    pub(crate) fn select_all(&self) {
        self.selection.set(Some(Selection {
            anchor: 0,
            cursor: self.text.len(),
            dragging: false,
        }));
    }

    pub(crate) fn blur(&self) {
        self.selection.set(None);
    }

    fn press(&self, index: usize, extend: bool, clicks: usize) {
        if clicks >= 3 {
            self.select_all();
            return;
        }
        // Keep punctuation such as '+' and '/' inside an OpenSSH payload.
        let mut anchor = index;
        let mut cursor = index;
        if clicks == 2 {
            anchor = self.text[..index]
                .trim_end_matches(|c: char| !c.is_whitespace())
                .len();
            cursor += self.text[index..]
                .find(char::is_whitespace)
                .unwrap_or(self.text.len() - index);
        } else if extend && let Some(previous) = self.selection.get() {
            anchor = previous.anchor;
        }
        self.selection.set(Some(Selection {
            anchor,
            cursor,
            dragging: clicks == 1,
        }));
    }

    fn drag(&self, hit: impl FnOnce() -> usize, released: bool) -> bool {
        let Some(mut selection) = self.selection.get().filter(|s| s.dragging) else {
            return false;
        };
        let index = hit();
        let changed = selection.cursor != index;
        selection.cursor = index;
        selection.dragging = !released;
        self.selection.set(Some(selection));
        changed
    }

    pub(crate) fn view(
        &self,
        id: &'static str,
        label: &'static str,
        t: Theme,
        cx: &mut Context<Workbench>,
    ) -> Stateful<Div> {
        let mut text = StyledText::new(self.text.clone());
        if let Some(range) = self
            .selection
            .get()
            .map(Selection::range)
            .filter(|r| !r.is_empty())
        {
            text = text.with_highlights([(
                range,
                HighlightStyle {
                    color: Some(rgb(t.selection_foreground).into()),
                    background_color: Some(rgb(t.selection).into()),
                    ..Default::default()
                },
            )]);
        }
        let layout = text.layout().clone();
        let hit = move |position: Point<Pixels>| {
            if position.y >= layout.bounds().bottom() {
                return layout.len();
            }
            layout.index_for_position(position).unwrap_or_else(|at| at)
        };
        let press = self.clone();
        let start = hit.clone();
        let drag = self.clone();
        let extend = hit.clone();
        let finish = || {
            let release = self.clone();
            let hit = hit.clone();
            cx.listener(move |_, event: &MouseUpEvent, _, cx| {
                if release.drag(|| hit(event.position), true) {
                    cx.notify();
                }
            })
        };
        let outside = self.clone();
        div()
            .when(self.selection.get().is_some_and(|s| s.dragging), |el| {
                let output = self.clone();
                let hit = hit.clone();
                el.on_children_prepainted(move |_, window, _| {
                    // Keep extending the selection while the pointer rests at an edge.
                    let pos = window.mouse_position();
                    let bounds = output.scroll.bounds();
                    let edge = px(space::MD);
                    let step = px(Type::BODY_SM.line / 4.);
                    let mut offset = output.scroll.offset();
                    let dy = if pos.y < bounds.top() + edge {
                        step
                    } else if pos.y > bounds.bottom() - edge {
                        -step
                    } else {
                        return;
                    };
                    let y = (offset.y + dy).clamp(-output.scroll.max_offset().y, px(0.));
                    if output.drag(|| hit(pos), false) || offset.y != y {
                        offset.y = y;
                        output.scroll.set_offset(offset);
                        window.request_animation_frame();
                    }
                })
            })
            .id(id)
            .role(Role::Label)
            .aria_label(label)
            .aria_value(self.text.clone())
            .when(self.focused(), |d| d.aria_active_descendant())
            .absolute()
            .inset_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(space::MD))
            .font_family(mono())
            .typo(Type::BODY_SM)
            .text_color(rgb(t.text))
            .cursor_text()
            .child(text)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    press.press(start(e.position), e.modifiers.shift, e.click_count);
                    v.marked.abandon();
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |_, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left)
                    && drag.drag(|| extend(e.position), false)
                {
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, finish())
            .on_mouse_up_out(MouseButton::Left, finish())
            .on_mouse_down_out(cx.listener(move |_, _, _, cx| {
                if outside.focused() {
                    outside.blur();
                    cx.notify();
                }
            }))
    }
}

pub(crate) fn read_only_frame(t: Theme, focused: bool) -> Div {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .rounded(px(radius::MD))
        .bg(rgb(t.canvas))
        .border_1()
        .border_color(rgb(if focused { t.focus } else { t.border }))
}

#[cfg(test)]
mod tests {
    use super::ReadOnlyText;

    #[test]
    fn reverse_drag_and_shift_click_preserve_source_characters() {
        let text = ReadOnlyText::new("prefix  一二\r\n+abc/==  end");
        let start = text.value().find('一').unwrap();
        let end = text.value().find("  end").unwrap();
        text.press(end, false, 1);
        text.drag(|| start, true);
        assert_eq!(text.selected_text(), Some("一二\r\n+abc/=="));
        assert!(!text.drag(|| 0, false));
        text.press(0, true, 1);
        assert_eq!(text.selected_text(), Some(&text.value()[..end]));
        text.press(start, false, 1);
        assert_eq!(text.selected_text(), None);
    }

    #[test]
    fn double_click_keeps_token_punctuation_and_triple_click_selects_all() {
        let text = ReadOnlyText::new("type ab+C/12= 测试");
        text.press(7, false, 2);
        assert_eq!(text.selected_text(), Some("ab+C/12="));
        text.press(0, false, 3);
        assert_eq!(text.selected_text(), Some(text.value()));
        text.blur();
        assert!(!text.focused());
        assert!(text.selected_text().is_none());
    }
}
