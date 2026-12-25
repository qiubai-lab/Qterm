//! The input context belongs to the window. A platform may still send the
//! rest of a composition after focus has moved to a different terminal, form,
//! or locked environment. Never let those bytes reach the new recipient.
use super::byte_index;
use std::ops::{Deref, Range};
use zeroize::Zeroizing;

#[derive(Default, PartialEq)]
enum Discard {
    #[default]
    None,
    // Suppress further preedit updates, even ones containing partial secrets.
    Pending,
    // XIM may send an empty preedit immediately before the commit. A regular
    // key or new preedit after cancellation starts fresh input instead.
    Ended,
}

#[derive(Default)]
pub struct Preedit {
    visible: Zeroizing<String>,
    discard: Discard,
    refresh: bool,
    #[cfg(windows)]
    pub(super) listener: std::rc::Weak<super::windows::Listener>,
}

impl Deref for Preedit {
    type Target = str;
    fn deref(&self) -> &str {
        &self.visible
    }
}

impl Preedit {
    pub fn as_str(&self) -> &str {
        self
    }

    pub fn take_refresh(&mut self) -> bool {
        std::mem::take(&mut self.refresh)
    }

    pub fn abandon(&mut self) {
        #[cfg(target_os = "linux")]
        if qterm_xim::invalidate_focus() {
            self.refresh = true;
            self.visible = Zeroizing::default();
            self.discard = Discard::None;
            return;
        }
        if !self.visible.is_empty() {
            self.discard = Discard::Pending;
            #[cfg(windows)]
            if let Some(listener) = self.listener.upgrade() {
                listener.cancel();
            }
            self.visible = Zeroizing::default();
        }
    }

    pub fn ordinary_key(&mut self) {
        if self.discard == Discard::Ended {
            self.discard = Discard::None;
        }
    }

    pub(super) fn update(&mut self, range: Option<Range<usize>>, text: &str) {
        if self.discard != Discard::None {
            if text.is_empty() {
                self.discard = Discard::Ended;
                return;
            }
            if self.discard == Discard::Pending {
                return;
            }
            self.discard = Discard::None;
        }
        if let Some(range) = range {
            let start = byte_index(self, range.start);
            let end = byte_index(self, range.end).max(start);
            self.visible.replace_range(start..end, text);
        } else {
            self.visible = Zeroizing::new(text.to_owned());
        }
    }

    pub(super) fn unmark(&mut self) {
        self.visible = Zeroizing::default();
        if self.discard == Discard::Pending {
            self.discard = Discard::Ended;
        }
    }

    pub(super) fn accept_commit(&mut self) -> bool {
        let accept = self.discard == Discard::None;
        self.discard = Discard::None;
        self.visible = Zeroizing::default();
        accept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_candidate_after_a_focus_change_is_not_replayed() {
        for empty_preedit in [false, true] {
            let mut input = Preedit::default();
            input.update(None, "ni");
            input.abandon();
            input.abandon();
            assert!(input.is_empty());
            input.update(Some(0..2), "nihao");
            assert!(input.is_empty());
            if empty_preedit {
                input.update(None, "");
            }
            assert!(!input.accept_commit());
            assert!(input.accept_commit());
        }
    }

    #[test]
    fn cancelled_preedit_allows_a_fresh_key_or_new_composition() {
        for fresh_key in [false, true] {
            let mut input = Preedit::default();
            input.update(None, "n");
            input.abandon();
            input.unmark();
            if fresh_key {
                input.ordinary_key();
            } else {
                input.update(None, "你🚀好");
                input.update(Some(1..3), "们");
                assert_eq!(input.as_str(), "你们好");
            }
            assert!(input.accept_commit());
            assert!(input.is_empty());
        }
    }
}
