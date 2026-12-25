mod field;
mod view;
use crate::workbench::Workbench;
pub use field::Field;
use gpui::{Context, KeyDownEvent, Window};
use std::time::Instant;

type Callback = Box<dyn FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>)>;

pub struct Choice {
    label: String,
    icon: &'static str,
    run: Callback,
}
pub struct Dialog {
    scroll: gpui::ScrollHandle,
    pub title: String,
    description: String,
    width: f32,
    pub fields: Vec<Field>,
    choices: Vec<Choice>,
    pub selected: usize,
    cancel: Option<Callback>,
    pub error: Option<String>,
    pub persistent: bool,
    pub close_after_save: bool,
}
impl Dialog {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: String::new(),
            width: 430.,
            fields: Vec::new(),
            choices: Vec::new(),
            selected: 0,
            cancel: None,
            error: None,
            persistent: false,
            close_after_save: false,
            scroll: Default::default(),
        }
    }
    pub fn wide(mut self) -> Self {
        self.width = 530.;
        self
    }
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = text.into();
        self
    }
    pub fn field(mut self, label: &str, value: impl Into<String>) -> Self {
        self.fields.push(Field::new(label, value.into(), false));
        self
    }
    pub fn secret(mut self, label: &str) -> Self {
        self.fields.push(Field::new(label, String::new(), true));
        self
    }
    pub fn action(
        mut self,
        icon: &'static str,
        label: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choices.push(Choice {
            label: label.into(),
            icon,
            run: Box::new(run),
        });
        self
    }
    pub fn cancel(
        mut self,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.cancel = Some(Box::new(run));
        self
    }
    pub fn current_field(&mut self) -> Option<&mut Field> {
        self.fields.get_mut(self.selected)
    }
    pub fn initial(mut self, pos: usize) -> Self {
        self.selected = pos;
        self
    }
}

impl Workbench {
    pub fn show(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        if self.dialogs.is_empty() {
            self.report_focus(false)
        }
        self.marked.abandon();
        self.caret = None;
        self.cancel_pointer();
        self.notice = None;
        self.dialogs.push(dialog);
        cx.notify();
    }
    pub fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialogs.last().is_some_and(|d| d.persistent) {
            return;
        }
        self.finish(None, window, cx);
    }
    fn finish(&mut self, selected: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut d) = self.dialogs.pop() else {
            return;
        };
        self.marked.abandon();
        let run = match selected {
            Some(index) if index < d.choices.len() => Some(d.choices.remove(index).run),
            Some(_) => None,
            None => d.cancel,
        };
        if let Some(run) = run {
            run(self, &mut d.fields, window, cx)
        }
        self.last_input = Instant::now();
        window.focus(&self.focus, cx);
        if self.dialogs.is_empty() {
            self.clear_unread();
            self.report_focus(true);
        }
        cx.notify();
    }
    pub fn dialog_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(dialog) = self.dialogs.last_mut() else {
            return false;
        };
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        let count = dialog.choices.len() + dialog.fields.len();
        match key {
            "escape" => self.dismiss(window, cx),
            "enter" | "return" => {
                let i = dialog.selected.saturating_sub(dialog.fields.len());
                self.finish(Some(i), window, cx);
            }
            "tab" | "up" | "down" if count > 0 => {
                let prev = key == "up" || key == "tab" && m.shift;
                dialog.selected = (dialog.selected + if prev { count - 1 } else { 1 }) % count;
                let offset = usize::from(!dialog.description.is_empty())
                    + usize::from(
                        dialog.selected >= dialog.fields.len()
                            && (dialog.error.is_some() || self.notice.is_some()),
                    );
                dialog.scroll.scroll_to_item(dialog.selected + offset);
                self.marked.abandon();
            }
            _ if !e.prefer_character_input => {
                if !dialog.current_field().is_some_and(|f| f.key(key, m, cx)) {
                    return false;
                }
                window.notify_text_input_changed(&self.focus);
            }
            _ => return false,
        }
        cx.notify();
        true
    }
}
