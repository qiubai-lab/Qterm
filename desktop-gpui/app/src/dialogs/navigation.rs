//! Keyboard navigation shared by forms and confirmation dialogs.
use super::Dialog;
use crate::ui::{ButtonTone, ReadOnlyText};

impl Dialog {
    pub(super) fn copy_target(&self) -> Option<&ReadOnlyText> {
        self.link_target.as_ref().or_else(|| {
            self.save_failure
                .as_ref()
                .map(|failure| failure.copy_target())
        })
    }

    pub(super) fn picker_selected(&self) -> bool {
        (self.key_algorithm.is_some() || self.server_color.is_some())
            && self.selected == self.fields.len() + self.choices.len()
    }

    pub(crate) fn require_explicit_choice(mut self, required: bool) -> Self {
        self.awaiting_choice = required;
        self
    }

    pub(super) fn focused_choice(&self) -> Option<usize> {
        if self.awaiting_choice {
            return None;
        }
        self.selected.checked_sub(self.fields.len())
    }

    pub(super) fn enter_choice(&self) -> Option<usize> {
        if self.selected < self.fields.len() {
            return Some(
                self.choices
                    .iter()
                    .position(|c| c.tone == ButtonTone::Primary)
                    .unwrap_or(0),
            );
        }
        self.focused_choice()
    }

    pub(super) fn navigate_picker(&mut self, key: &str) -> bool {
        if self.picker_selected() && matches!(key, "up" | "down" | "left" | "right") {
            if let Some(picker) = &self.key_algorithm {
                picker.navigate(key);
            } else {
                self.step_preset(matches!(key, "left" | "up"));
            }
            return true;
        }
        false
    }

    pub(super) fn navigate(&mut self, key: &str, shift: bool, notice: bool) -> bool {
        let previous = match key {
            "tab" => shift,
            "up" => true,
            "down" => false,
            "left" | "right" if self.save_failure.is_some() => key == "left",
            _ => return false,
        };
        // The picker group is one tab stop before the first text field.
        let picker = self.key_algorithm.is_some() || self.server_color.is_some();
        let count = self.fields.len() + self.choices.len() + usize::from(picker);
        if count == 0 {
            return false;
        }
        self.selected = if self.awaiting_choice {
            self.awaiting_choice = false;
            if previous { count - 1 } else { 0 }
        } else {
            (self.selected + if previous { count - 1 } else { 1 }) % count
        };
        if picker {
            if self.picker_selected() {
                self.scroll.scroll_to_item(0);
            } else if self.selected < self.fields.len() {
                self.scroll.scroll_to_item(self.selected + 1);
            }
        } else if self.save_failure.is_none() {
            let offset = usize::from(!self.description.is_empty())
                + usize::from(self.detail_card.is_some() || self.link_target.is_some())
                + usize::from(
                    self.selected >= self.fields.len() && (self.error.is_some() || notice),
                );
            self.scroll.scroll_to_item(self.selected + offset);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Dialog;
    use crate::terminal::paste::confirmation_dialog;
    use uuid::Uuid;

    #[test]
    fn multiline_paste_waits_for_keyboard_selection() {
        for text in ["one\ntwo", "one\r\ntwo", "one\r", "one\n"] {
            let mut dialog = confirmation_dialog(Uuid::nil(), text.to_owned().into());
            assert_eq!(dialog.focused_choice(), None);
            assert_eq!(dialog.enter_choice(), None);
            assert!(dialog.navigate("tab", false, false));
            assert_eq!(dialog.focused_choice(), Some(0));
            assert_eq!(dialog.choices[dialog.enter_choice().unwrap()].label, "取消");
            assert!(dialog.navigate("tab", false, false));
            assert_eq!(
                dialog.choices[dialog.enter_choice().unwrap()].label,
                "粘贴到终端"
            );
        }
    }

    #[test]
    fn reverse_navigation_starts_at_the_last_choice() {
        let mut dialog = confirmation_dialog(Uuid::nil(), "one\ntwo".to_owned().into());
        assert!(dialog.navigate("tab", true, false));
        assert_eq!(dialog.focused_choice(), Some(1));
        assert_eq!(dialog.enter_choice(), Some(1));
    }

    #[test]
    fn single_line_paste_and_forms_keep_their_default_actions() {
        let dialog = confirmation_dialog(Uuid::nil(), "x".repeat(1001).into());
        assert_eq!(dialog.enter_choice(), Some(0));
        let form = Dialog::new("重命名")
            .field("名称", "")
            .action("close", "取消", |_, _, _, _| {})
            .primary_action("check", "确定", |_, _, _, _| {});
        assert_eq!(form.focused_choice(), None);
        assert_eq!(form.enter_choice(), Some(1));
    }
}
