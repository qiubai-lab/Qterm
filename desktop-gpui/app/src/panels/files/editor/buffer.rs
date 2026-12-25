use qterm_core::domain::files::MAX_TEXT_FILE_BYTES;
use std::{collections::VecDeque, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

mod indent;

const HISTORY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy)]
struct Selection {
    cursor: usize,
    anchor: usize,
}
impl Selection {
    fn caret(at: usize) -> Self {
        Self {
            cursor: at,
            anchor: at,
        }
    }
}

struct Edit {
    at: usize,
    removed: String,
    inserted: String,
    before: Selection,
    after: Selection,
}
impl Edit {
    fn size(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }
}

pub struct Buffer {
    pub text: String,
    pub original: String,
    pub cursor: usize,
    pub anchor: usize,
    pub lines: Vec<usize>,
    undo: VecDeque<Edit>,
    redo: Vec<Edit>,
    history_bytes: usize,
    pub version: u64,
}
impl Buffer {
    pub fn new(text: String) -> Self {
        let mut b = Self {
            text: text.clone(),
            original: text,
            cursor: 0,
            anchor: 0,
            lines: Vec::new(),
            undo: Default::default(),
            redo: vec![],
            history_bytes: 0,
            version: 0,
        };
        b.reindex();
        b
    }
    fn reindex(&mut self) {
        self.lines.clear();
        self.lines.push(0);
        self.lines
            .extend(self.text.match_indices('\n').map(|(i, _)| i + 1));
    }
    pub fn dirty(&self) -> bool {
        self.text != self.original
    }
    pub fn range(&self) -> Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }
    fn row_at(&self, at: usize) -> usize {
        self.lines.partition_point(|&n| n <= at) - 1
    }
    pub fn row(&self) -> usize {
        self.row_at(self.cursor)
    }
    pub fn line(&self, i: usize) -> Range<usize> {
        let start = self.lines[i];
        let end = match self.lines.get(i + 1) {
            None => self.text.len(),
            Some(next) => {
                let lf = next - 1;
                if lf > start && self.text.as_bytes()[lf - 1] == b'\r' {
                    lf - 1
                } else {
                    lf
                }
            }
        };
        start..end
    }
    pub fn newline(&self) -> &'static str {
        if self
            .text
            .split_once('\n')
            .or_else(|| self.original.split_once('\n'))
            .is_some_and(|(left, _)| left.ends_with('\r'))
        {
            "\r\n"
        } else {
            "\n"
        }
    }
    pub fn set(&mut self, to: usize, extend: bool) {
        self.cursor = self.text.floor_char_boundary(to.min(self.text.len()));
        if !extend {
            self.anchor = self.cursor
        }
    }
    fn previous(&self) -> usize {
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(at, _)| at)
    }
    fn next(&self) -> usize {
        self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }
    // Keep word deletion inside the line. At its edge, remove just the
    // newline (including both bytes of a CRLF) as a single grapheme.
    fn word_boundary(&self, forward: bool) -> usize {
        let line = self.line(self.row());
        if forward {
            if self.cursor >= line.end {
                return self.next();
            }
            self.text[self.cursor..line.end]
                .split_word_bound_indices()
                .find(|(_, part)| !part.trim().is_empty())
                .map_or(line.end, |(offset, part)| self.cursor + offset + part.len())
        } else {
            if self.cursor <= line.start {
                return self.previous();
            }
            self.text[line.start..self.cursor]
                .split_word_bound_indices()
                .rev()
                .find(|(_, part)| !part.trim().is_empty())
                .map_or(line.start, |(offset, _)| line.start + offset)
        }
    }

    pub fn navigate(&mut self, key: &str, extend: bool, accelerated: bool) {
        let row = self.row();
        let line = self.line(row);
        let to = match key {
            "home" if accelerated => 0,
            "end" if accelerated => self.text.len(),
            "home" => line.start,
            "end" => line.end,
            "left" if !extend && self.cursor != self.anchor => self.range().start,
            "right" if !extend && self.cursor != self.anchor => self.range().end,
            "left" | "right" if accelerated => self.word_boundary(key == "right"),
            "left" => self.previous(),
            "right" => self.next(),
            "up" | "down" | "pageup" | "pagedown" => {
                let amount = if key.starts_with("page") { 18 } else { 1 };
                let target = if key.ends_with("up") {
                    row.saturating_sub(amount)
                } else {
                    (row + amount).min(self.lines.len() - 1)
                };
                let col = self.text[line.start..self.cursor].graphemes(true).count();
                let next = self.line(target);
                self.text[next.clone()]
                    .grapheme_indices(true)
                    .nth(col)
                    .map_or(next.end, |(i, _)| next.start + i)
            }
            _ => return,
        };
        self.set(to, extend)
    }
    pub fn point(&mut self, to: usize, extend: bool, clicks: usize) {
        self.set(to, extend);
        if clicks < 2 {
            return;
        }
        let line = self.line(self.row());
        if clicks == 2 && !line.is_empty() {
            let local = (self.cursor - line.start).min(line.len() - 1);
            if let Some((at, word)) = self.text[line.clone()]
                .split_word_bound_indices()
                .find(|(i, word)| local < i + word.len())
            {
                self.anchor = line.start + at;
                self.cursor = self.anchor + word.len();
                return;
            }
        }
        self.anchor = line.start;
        self.cursor = line.end;
    }

    pub fn replace(&mut self, value: &str) -> Result<(), &'static str> {
        let range = self.range();
        if value.is_empty() && range.is_empty() {
            return Ok(());
        }
        // Preserve a document's EOL when pasting across OS boundaries.
        // A new single-line buffer takes the first paste's own convention.
        if value.len() > 2 * MAX_TEXT_FILE_BYTES as usize {
            return Err("编辑内容最多为 2 MiB");
        }
        let normalized;
        let value =
            if value.contains('\n') && (self.lines.len() > 1 || self.original.contains('\n')) {
                normalized = if self.newline() == "\r\n" {
                    value.replace("\r\n", "\n").replace('\n', "\r\n")
                } else {
                    value.replace("\r\n", "\n")
                };
                normalized.as_str()
            } else {
                value
            };
        self.record(
            range.clone(),
            value,
            Selection::caret(range.start + value.len()),
        )
    }

    fn record(
        &mut self,
        range: Range<usize>,
        value: &str,
        after: Selection,
    ) -> Result<(), &'static str> {
        if self.text.len() - range.len() + value.len() > MAX_TEXT_FILE_BYTES as usize {
            return Err("编辑内容最多为 2 MiB");
        }
        let edit = Edit {
            at: range.start,
            removed: self.text[range.clone()].to_owned(),
            inserted: value.to_owned(),
            before: Selection {
                cursor: self.cursor,
                anchor: self.anchor,
            },
            after,
        };
        self.apply(&edit, false);
        self.redo.clear();
        self.history_bytes += edit.size();
        self.undo.push_back(edit);
        while self.history_bytes > HISTORY_BYTES || self.undo.len() > 4096 {
            self.history_bytes -= self.undo.pop_front().unwrap().size()
        }
        Ok(())
    }
    fn apply(&mut self, e: &Edit, undo: bool) {
        let (old, new) = if undo {
            (&e.inserted, &e.removed)
        } else {
            (&e.removed, &e.inserted)
        };
        self.text.replace_range(e.at..e.at + old.len(), new);
        let selection = if undo { e.before } else { e.after };
        self.anchor = selection.anchor;
        self.cursor = selection.cursor;
        self.reindex();
        self.version = self.version.wrapping_add(1);
    }
    pub fn backspace(&mut self, forward: bool, by_word: bool) {
        let mut range = self.range();
        if range.is_empty() {
            let to = if by_word {
                self.word_boundary(forward)
            } else if forward {
                self.next()
            } else {
                self.previous()
            };
            range = self.cursor.min(to)..self.cursor.max(to);
        }
        if !range.is_empty() {
            let caret = Selection::caret(range.start);
            let _ = self.record(range, "", caret);
        }
    }
    pub fn undo(&mut self, redo: bool) {
        if redo {
            if let Some(e) = self.redo.pop() {
                self.apply(&e, false);
                self.history_bytes += e.size();
                self.undo.push_back(e);
            }
        } else if let Some(e) = self.undo.pop_back() {
            self.apply(&e, true);
            self.history_bytes -= e.size();
            self.redo.push(e);
        }
    }
    pub fn find(&mut self, query: &str, reverse: bool) -> bool {
        if query.is_empty() {
            return false;
        }
        let selected = self.range();
        let next = if reverse {
            self.text[..selected.start]
                .rfind(query)
                .or_else(|| self.text.rfind(query))
        } else {
            self.text[selected.end..]
                .find(query)
                .map(|i| i + selected.end)
                .or_else(|| self.text.find(query))
        };
        if let Some(at) = next {
            self.anchor = at;
            self.cursor = at + query.len();
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grapheme_edits_round_trip_with_original_line_endings() {
        let mut b = Buffer::new("a文e\u{301}🧑‍💻\r\n二\r\n".into());
        assert_eq!(b.lines.len(), 3);
        assert_eq!(b.newline(), "\r\n");
        b.navigate("end", false, false);
        b.backspace(false, false);
        b.backspace(false, false);
        assert_eq!(b.text, "a文\r\n二\r\n");
        b.navigate("right", false, false);
        assert_eq!(b.row(), 1);
        b.backspace(false, false);
        assert_eq!(b.text, "a文二\r\n");
        for _ in 0..3 {
            b.undo(false)
        }
        assert!(!b.dirty());
        b.undo(true);
        assert!(!b.text.contains("🧑"));
    }
    #[test]
    fn pointer_selects_words_lines_and_reverses_across_graphemes() {
        let mut b = Buffer::new("foo_bar 中文\t🧑‍💻\r\nsecond".into());
        b.point(2, false, 2);
        assert_eq!(&b.text[b.range()], "foo_bar");
        b.point(b.text.find('🧑').unwrap(), false, 2);
        assert_eq!(&b.text[b.range()], "🧑‍💻");
        b.point(b.text.len(), false, 3);
        assert_eq!(&b.text[b.range()], "second");
        b.point(8, true, 1);
        assert_eq!(&b.text[b.range()], "中文\t🧑‍💻\r\n");
        b.replace("一\n二\r\n").unwrap();
        assert_eq!(b.text, "foo_bar 一\r\n二\r\nsecond");
        b.undo(false);
        assert!(!b.dirty());
    }

    #[test]
    fn multiline_pastes_follow_known_eol_without_modifying_untouched_bytes() {
        for nl in ["\r\n", "\n"] {
            let mut b = Buffer::new(format!("original{nl}end"));
            b.set(b.text.len(), true);
            b.replace("new").unwrap();
            b.replace("\n二\r\n三").unwrap();
            assert_eq!(b.text, format!("new{nl}二{nl}三"));
        }
        let mut b = Buffer::new(String::new());
        b.replace("first\r\n").unwrap();
        assert_eq!(b.text, "first\r\n");
    }

    #[test]
    fn replace_search_wrap_and_refuse_oversized_pastes() {
        let mut b = Buffer::new("one二one".into());
        assert!(b.find("one", true));
        assert_eq!(b.range(), 6..9);
        assert!(b.find("one", false));
        assert_eq!(b.range(), 0..3);
        b.replace("一").unwrap();
        assert!(
            b.replace(&"x".repeat(MAX_TEXT_FILE_BYTES as usize))
                .is_err()
        );
        assert_eq!(b.text, "一二one");
        b.undo(false);
        assert!(!b.dirty());
    }

    #[test]
    fn word_movement_and_deletion_keep_graphemes_and_line_boundaries_intact() {
        let mut b = Buffer::new("foo_bar   🧑‍💻\r\ne\u{301} end".into());
        b.navigate("right", false, true);
        assert_eq!(b.cursor, 7);
        b.navigate("right", true, true);
        assert_eq!(&b.text[b.range()], "   🧑‍💻");
        let selected = (b.cursor, b.anchor);
        b.backspace(false, true);
        assert_eq!(b.text, "foo_bar\r\ne\u{301} end");
        b.undo(false);
        assert_eq!((b.cursor, b.anchor), selected);
        b.set(b.cursor, false);
        b.backspace(true, true);
        assert_eq!(b.text, "foo_bar   🧑‍💻e\u{301} end");
        b.undo(false);
        b.set(b.text.len(), false);
        b.navigate("left", false, true);
        assert_eq!(&b.text[b.cursor..], "end");
        b.backspace(false, true);
        assert_eq!(b.text, "foo_bar   🧑‍💻\r\nend");
        b.backspace(false, true);
        assert_eq!(b.text, "foo_bar   🧑‍💻end");
    }
}
