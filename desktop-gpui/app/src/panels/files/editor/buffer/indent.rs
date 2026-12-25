use super::{Buffer, MAX_TEXT_FILE_BYTES, Selection};

impl Buffer {
    pub fn insert_line_break(&mut self) -> Result<(), &'static str> {
        let at = self.range().start;
        let line = &self.text[self.lines[self.row_at(at)]..at];
        let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
        self.replace(&format!("{}{indent}", self.newline()))
    }

    /// Commit a linewise edit as one undo step. This must bypass the paste
    /// normalizer so a mixed LF/CRLF document retains every original ending.
    pub fn indent_lines(&mut self, outdent: bool) -> Result<(), &'static str> {
        let selected = self.range();
        let first = self.row_at(selected.start);
        // A selection ending exactly at column zero excludes that line.
        let last = self.row_at(
            selected
                .end
                .saturating_sub(usize::from(!selected.is_empty())),
        );
        let start = self.lines[first];
        let end = self.lines.get(last + 1).copied().unwrap_or(self.text.len());
        if !outdent && self.text.len() + (last - first + 1) > MAX_TEXT_FILE_BYTES as usize {
            return Err("编辑内容最多为 2 MiB");
        }

        let mut block = String::with_capacity(end - start);
        let mut after = Selection {
            cursor: self.cursor,
            anchor: self.anchor,
        };
        for row in first..=last {
            let line = self.lines[row];
            let next = self.lines.get(row + 1).copied().unwrap_or(end);
            let raw = &self.text[line..next];
            let removed = if !outdent {
                0
            } else if raw.starts_with('\t') {
                1
            } else {
                raw.bytes().take(4).take_while(|&b| b == b' ').count()
            };
            let inserted = if outdent { "" } else { "\t" };
            let offset = start + block.len();
            for (position, dest) in [
                (self.anchor, &mut after.anchor),
                (self.cursor, &mut after.cursor),
            ] {
                if position < line || (position >= next && row < last) {
                    continue;
                }
                *dest = if !selected.is_empty() && position == start {
                    // A whole-line selection should also cover its new indent.
                    start
                } else {
                    offset + inserted.len() + (position - line).saturating_sub(removed)
                };
            }
            block.push_str(inserted);
            block.push_str(&raw[removed..]);
        }
        if block == self.text[start..end] {
            return Ok(());
        }
        self.record(start..end, &block, after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_lines_round_trip_mixed_endings_and_both_selection_directions() {
        let text = "前一行\n  文🧑‍💻\r\n\tx\n未选中\r\n";
        for reverse in [false, true] {
            let mut b = Buffer::new(text.into());
            let start = b.lines[1];
            let end = b.lines[3];
            let before = if reverse { (end, start) } else { (start, end) };
            (b.anchor, b.cursor) = before;
            b.indent_lines(false).unwrap();
            assert_eq!(b.text, "前一行\n\t  文🧑‍💻\r\n\t\tx\n未选中\r\n");
            assert_eq!(&b.text[b.range()], "\t  文🧑‍💻\r\n\t\tx\n");
            assert_eq!(b.cursor < b.anchor, reverse);
            let after = (b.anchor, b.cursor);
            b.undo(false);
            assert_eq!(b.text, text);
            assert_eq!((b.anchor, b.cursor), before);
            b.undo(true);
            assert_eq!((b.anchor, b.cursor), after);
            b.indent_lines(true).unwrap();
            assert_eq!(b.text, text);
            assert_eq!((b.anchor, b.cursor), before);
        }
    }

    #[test]
    fn partial_selection_and_caret_follow_removed_spaces_and_tabs() {
        let mut b = Buffer::new("      文\n\tabc\n".into());
        b.anchor = 2;
        b.cursor = b.lines[1] + 2;
        b.indent_lines(true).unwrap();
        assert_eq!(b.text, "  文\nabc\n");
        assert_eq!(&b.text[b.range()], "  文\na");
        b.set(1, false);
        b.indent_lines(true).unwrap();
        assert_eq!(b.text, "文\nabc\n");
        assert_eq!(b.range(), 0..0);
        let version = b.version;
        b.indent_lines(true).unwrap();
        assert_eq!(b.version, version);
        b.set(b.text.len(), false);
        b.indent_lines(false).unwrap();
        assert!(b.text.ends_with("\n\t"));
        assert_eq!(b.cursor, b.text.len());
    }

    #[test]
    fn oversized_indent_fails_without_touching_the_selection_or_history() {
        let mut b = Buffer::new("X".repeat(MAX_TEXT_FILE_BYTES as usize));
        b.set(1, true);
        assert!(b.indent_lines(false).is_err());
        assert!(!b.dirty());
        assert_eq!(b.range(), 0..1);
        assert_eq!(b.version, 0);
    }

    #[test]
    fn enter_inherits_only_the_indentation_before_the_caret() {
        let mut b = Buffer::new("\t  rust\r\nnext".into());
        b.set(7, false);
        b.insert_line_break().unwrap();
        assert_eq!(b.text, "\t  rust\r\n\t  \r\nnext");
        b.undo(false);
        b.set(1, false);
        b.insert_line_break().unwrap();
        assert_eq!(b.text, "\t\r\n\t  rust\r\nnext");
    }
}
