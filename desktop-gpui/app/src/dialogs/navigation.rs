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

    pub(super) fn enter_choice(&self) -> usize {
        self.selected
            .checked_sub(self.fields.len())
            .unwrap_or_else(|| {
                self.choices
                    .iter()
                    .position(|c| c.tone == ButtonTone::Primary)
                    .unwrap_or(0)
            })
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
        self.selected = (self.selected + if previous { count - 1 } else { 1 }) % count;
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
