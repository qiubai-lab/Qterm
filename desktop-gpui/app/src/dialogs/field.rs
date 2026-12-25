use gpui::{App, ClipboardItem, Modifiers};
use unicode_segmentation::UnicodeSegmentation;
use zeroize::Zeroizing;

pub struct Field {
    pub label: String,
    pub text: Zeroizing<String>,
    pub secret: bool,
    pub required: bool,
    pub cursor: usize,
    pub anchor: usize,
}

impl Field {
    pub fn new(label: &str, text: String, secret: bool) -> Self {
        let len = text.len();
        Self {
            label: label.to_owned(),
            text: Zeroizing::new(text),
            secret,
            required: false,
            cursor: len,
            anchor: len,
        }
    }
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
    pub fn value(&self) -> &str {
        &self.text
    }
    pub fn take(&mut self) -> String {
        self.anchor = 0;
        self.cursor = 0;
        std::mem::take(&mut self.text)
    }
    pub fn range(&self) -> std::ops::Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }
    pub fn insert(&mut self, text: &str) {
        let range = self.range();
        if self.text.len() - range.len() + text.len() > 64 * 1024
            || text.contains(['\0', '\r', '\n'])
        {
            return;
        }
        self.cursor = range.start + text.len();
        self.anchor = self.cursor;
        self.text.replace_range(range, text);
    }
    fn prev(&self) -> usize {
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |p| p.0)
    }
    fn next(&self) -> usize {
        self.text[self.cursor..]
            .graphemes(true)
            .next()
            .map_or(self.cursor, |s| self.cursor + s.len())
    }

    pub fn key(&mut self, key: &str, m: Modifiers, cx: &mut App) -> bool {
        let command = m.control || m.platform;
        let range = self.range();
        match key {
            "a" if command => {
                self.anchor = 0;
                self.cursor = self.text.len();
            }
            "v" if command => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.insert(&Zeroizing::new(text));
                }
            }
            "c" | "x" if command => {
                if !self.secret && !range.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.text[range].to_owned()));
                    if key == "x" {
                        self.insert("")
                    }
                }
            }
            "backspace" | "delete" => {
                if range.is_empty() {
                    self.anchor = if key == "backspace" {
                        self.prev()
                    } else {
                        self.next()
                    };
                }
                self.insert("");
            }
            "left" | "right" | "home" | "end" => {
                self.cursor = match key {
                    "home" => 0,
                    "end" => self.text.len(),
                    "left" if !m.shift && !range.is_empty() => range.start,
                    "right" if !m.shift && !range.is_empty() => range.end,
                    "left" => self.prev(),
                    _ => self.next(),
                };
                if !m.shift {
                    self.anchor = self.cursor
                }
            }
            _ => return false,
        }
        true
    }
    pub fn visible(&self, range: std::ops::Range<usize>) -> String {
        if self.secret {
            "•".repeat(self.text[range].chars().count())
        } else {
            self.text[range].to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_keep_combining_marks_together_and_secrets_masked() {
        let mut f = Field::new("密码", "中文e\u{301}".into(), true);
        assert_eq!(f.prev(), 6);
        assert_eq!(f.visible(0..f.text.len()), "••••");
        f.anchor = 3;
        f.insert("测");
        assert_eq!(f.take(), "中测");
        assert!(f.value().is_empty());
    }
}
