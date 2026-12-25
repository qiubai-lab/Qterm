//! Mapping from stored UTF-8 offsets to the line drawn by GPUI. A tab
//! occupies up to four columns. Neither its spaces nor the IME preedit
//! belong to the file, undo log, or a selection copied to the clipboard.
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
pub(super) struct Mapping {
    tabs: Vec<(usize, Range<usize>)>,
    composition: Range<usize>,
}

impl Mapping {
    pub fn prepare(raw: &str, cursor: usize, marked: &str) -> (String, Self) {
        let mut map = Self::default();
        let mut value = String::with_capacity(raw.len() + marked.len());
        if !raw.contains('\t') {
            value.push_str(raw);
        } else {
            let mut col = 0;
            for (index, g) in raw.grapheme_indices(true) {
                if g == "\t" {
                    let width = 4 - col % 4;
                    map.tabs.push((index, value.len()..value.len() + width));
                    value.push_str(&"    "[..width]);
                    col += width;
                } else {
                    col += g.width();
                    value.push_str(g);
                }
            }
        }
        let x = map.display(cursor);
        map.composition = x..x + marked.len();
        value.insert_str(x, marked);
        (value, map)
    }

    pub fn display(&self, source: usize) -> usize {
        let tabs = self.tabs.partition_point(|(i, _)| *i < source);
        self.tabs[..tabs]
            .last()
            .map_or(source, |(i, span)| span.end + (source - i - 1))
    }

    pub fn source(&self, display: usize) -> usize {
        let marked = &self.composition;
        let x = display - (display.clamp(marked.start, marked.end) - marked.start);
        let n = self.tabs.partition_point(|(_, span)| span.start < x);
        self.tabs[..n].last().map_or(x, |(i, span)| {
            if x < span.end {
                i + usize::from(x - span.start >= span.end - x)
            } else {
                i + 1 + (x - span.end)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clicks_map_back_to_the_same_bytes_through_multibyte_text_and_tabs() {
        let raw = "\t中e\u{301}\t🧑‍💻\tend";
        let cursor = raw.find('🧑').unwrap();
        let (display, map) = Mapping::prepare(raw, cursor, "预编辑");
        assert_eq!(display, "    中e\u{301} 预编辑🧑‍💻  end");
        assert_eq!(map.source(1), 0);
        assert_eq!(map.source(3), 1);
        assert_eq!(map.source(display.find('编').unwrap()), cursor);
        for (at, _) in raw.char_indices().chain([(raw.len(), '\0')]) {
            let index = map.display(at) + if at > cursor { "预编辑".len() } else { 0 };
            assert_eq!(map.source(index), at);
        }
    }
}
