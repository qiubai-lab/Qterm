use crate::{Cell, Frame, Position, http_link};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkSource {
    Osc8,
    Text,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Link {
    pub uri: String,
    pub source: LinkSource,
    /// Half-open range in Frame::cells, including wide character spacers.
    pub cells: Range<usize>,
}

impl Frame {
    pub fn link_at(&self, pos: Position) -> Option<String> {
        self.link_span_at(pos).map(|link| link.uri)
    }

    /// Resolve the same target and visible cells for pointer feedback and activation.
    pub fn link_span_at(&self, pos: Position) -> Option<Link> {
        let cols = self.size.columns;
        if pos.col >= cols || pos.row >= self.size.rows {
            return None;
        }
        let hit = pos.row * cols + pos.col;
        let cell = &self.cells[hit];
        if let Some(uri) = cell.link.as_deref() {
            // An invalid OSC 8 destination must never fall through to the label.
            return Some(Link {
                uri: http_link(uri)?,
                source: LinkSource::Osc8,
                cells: self.span(hit, |c| c.link.as_deref() == Some(uri)),
            });
        }
        if !text_cell(cell) {
            return None;
        }
        let mut cells = self.span(hit, text_cell);
        // Exclude enclosing punctuation, keeping balanced brackets (IPv6, paths).
        if cells.end == self.cells.len() && self.wrapped[self.size.rows - 1] {
            // The rest of this token is below the viewport. Never offer a partial URL.
            return None;
        }
        while !cells.is_empty() {
            let first = &self.cells[cells.start];
            if !first.spacer && !"([{".contains(first.ch) {
                break;
            }
            cells.start += 1;
        }
        if cells.is_empty() || !self.cells[cells.start].ch.eq_ignore_ascii_case(&'h') {
            return None;
        }
        let mut word = String::new();
        let mut brackets = [0i32; 3];
        for c in &self.cells[cells.clone()] {
            if c.spacer {
                continue;
            }
            word.push(c.ch);
            if let Some(extra) = &c.extra {
                word.push_str(extra);
            }
            if let Some(i) = "([{".find(c.ch) {
                brackets[i] += 1;
            } else if let Some(i) = ")]}".find(c.ch) {
                brackets[i] -= 1;
            }
        }
        while let Some(last) = word.chars().next_back() {
            if let Some(i) = ")]}".find(last) {
                if brackets[i] >= 0 {
                    break;
                }
                brackets[i] += 1;
            } else if !".,;".contains(last) {
                break;
            }
            word.pop();
            cells.end -= 1;
        }
        if !cells.contains(&hit) {
            return None;
        }
        Some(Link {
            uri: http_link(&word)?,
            source: LinkSource::Text,
            cells,
        })
    }

    fn span(&self, hit: usize, matches: impl Fn(&Cell) -> bool) -> Range<usize> {
        let cols = self.size.columns;
        // Only soft wraps join adjacent rows, even if the preceding row is full.
        let joined = |i: usize| !i.is_multiple_of(cols) || self.wrapped[i / cols - 1];
        let mut start = hit;
        let mut end = hit + 1;
        while start > 0 && joined(start) && matches(&self.cells[start - 1]) {
            start -= 1;
        }
        while end < self.cells.len() && joined(end) && matches(&self.cells[end]) {
            end += 1;
        }
        start..end
    }
}

fn text_cell(cell: &Cell) -> bool {
    cell.link.is_none()
        && (cell.spacer || !(cell.ch.is_whitespace() || "<>\"'“”‘’，。；：（）".contains(cell.ch)))
}
