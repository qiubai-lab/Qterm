//! Only publish the preedit buffer to the system input service. Shell history
//! and credential fields are never exposed as a surrounding document.
use crate::workbench::Workbench;
use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window};
use std::{ops::Range, time::Instant};
mod preedit;
#[cfg(windows)]
pub(crate) mod windows;
pub use preedit::Preedit;

fn byte_index(text: &str, utf16: usize) -> usize {
    let mut offset = 0;
    for (i, c) in text.char_indices() {
        if offset + c.len_utf16() > utf16 {
            return i;
        }
        offset += c.len_utf16();
    }
    text.len()
}

impl Workbench {
    /// Use the same anchor for platform queries and coordinate invalidation.
    /// Inline fields keep their measured caret even between Workbench paints.
    pub(crate) fn input_caret(&self, fallback: Option<Bounds<Pixels>>) -> Option<Bounds<Pixels>> {
        let id = self.env.active();
        if self.panel_input_focused(id)
            && let Some(tool) = self.env.tools.get(id)
        {
            if tool.git.editing_text() {
                return tool.git.commit_field().layout.caret();
            }
            if let Some(field) = tool.files.input_field() {
                return field.layout.caret();
            }
            if tool.files.editing_text() {
                // The virtualized editor only measures the caret on a visible line.
                return self.caret;
            }
        }
        self.tab_ui.caret().or(self.caret).or(fallback)
    }
}

impl EntityInputHandler for Workbench {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let start = byte_index(&self.marked, range.start);
        let end = byte_index(&self.marked, range.end).max(start);
        *actual = Some(
            self.marked[..start].encode_utf16().count()..self.marked[..end].encode_utf16().count(),
        );
        Some(self.marked[start..end].to_owned())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.marked.encode_utf16().count();
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.marked.encode_utf16().count())
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked.unmark();
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let accept = self.marked.accept_commit();
        self.unmark_text(window, cx);
        self.last_input = Instant::now();
        self.touch_owner(cx);
        if !accept || text.is_empty() {
            return;
        }
        if let Some(pop) = self.popover.as_mut() {
            if let Some(picker) = &mut pop.picker {
                picker.insert(text);
                cx.notify();
            }
            return;
        }
        if let Some(dialog) = self.dialogs.last_mut() {
            if let Some(field) = dialog.current_field() {
                field.insert(text)
            }
        } else if self.lock_screen_accepts_password() {
            self.lock_password.insert(text);
            self.lock_error = None;
        } else if !self.env.locked {
            if self.tab_rename_text(text, cx)
                || self.network_text(text, cx)
                || self.edit_text(text, cx)
                || self.git_input_text(text, cx)
            {
                return;
            }
            if let Some(query) = self.search_query() {
                query.insert(text);
                self.find(0);
            } else {
                self.send(text, cx);
            }
        }
        cx.notify();
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if (self.dialogs.is_empty()
            && self.popover.is_none()
            && !self.tab_ui.editing()
            && !self.env.locked
            && self.env.pane().is_some_and(|p| p.floating.is_some()))
            || self.popover.as_ref().is_some_and(|p| p.picker.is_none())
            || self.dialogs.last().is_some_and(|d| d.is_submitting())
            || (self.env.locked && self.dialogs.is_empty() && !self.lock_screen_accepts_password())
        {
            return;
        }
        self.marked.update(range, text);
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.input_caret(Some(bounds))
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.marked.encode_utf16().count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn surrogate_pairs_are_never_split() {
        let text = "你🚀好";
        assert_eq!(byte_index(text, 2), 3);
        assert_eq!(byte_index(text, 3), 7);
        assert_eq!(byte_index(text, 6), text.len());
    }
}
