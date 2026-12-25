mod field;
pub mod manager;
mod manager_view;
mod view;
use crate::{ui::ButtonTone, workbench::Workbench};
pub use field::Field;
use gpui::{Context, KeyDownEvent, Window};
use std::time::Instant;

pub(super) type Callback =
    Box<dyn FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>)>;

pub struct Choice {
    pub(super) label: String,
    pub(super) icon: &'static str,
    pub(super) tone: ButtonTone,
    pub(super) run: Callback,
}

pub struct Dialog {
    scroll: gpui::ScrollHandle,
    pub title: String,
    pub(super) subtitle: Option<String>,
    pub(super) status_pill: Option<(String, bool)>,
    description: String,
    pub(super) detail_card: Option<String>,
    width: f32,
    pub(super) footer_mode: bool,
    pub fields: Vec<Field>,
    choices: Vec<Choice>,
    pub selected: usize,
    cancel: Option<Callback>,
    pub error: Option<String>,
    pub persistent: bool,
    pub close_after_save: bool,
    pub manager: Option<manager::Manager>,
    pub connection_editor: Option<crate::profiles::manager::ConnectionEditor>,
    pub settings_editor: Option<crate::settings::editor::SettingsEditor>,
}

impl Dialog {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            status_pill: None,
            description: String::new(),
            detail_card: None,
            width: 440.,
            footer_mode: false,
            fields: Vec::new(),
            choices: Vec::new(),
            selected: 0,
            cancel: None,
            error: None,
            persistent: false,
            close_after_save: false,
            manager: None,
            connection_editor: None,
            settings_editor: None,
            scroll: Default::default(),
        }
    }
    pub fn wide(mut self) -> Self {
        self.width = 540.;
        self
    }
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.subtitle = Some(text.into());
        self
    }
    pub fn status_pill(mut self, text: impl Into<String>, positive: bool) -> Self {
        self.status_pill = Some((text.into(), positive));
        self
    }
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = text.into();
        self
    }
    pub fn detail_card(mut self, text: impl Into<String>) -> Self {
        self.detail_card = Some(text.into());
        self
    }
    pub fn footer(mut self) -> Self {
        self.footer_mode = true;
        self
    }
    pub fn manager(mut self, mut manager: manager::Manager) -> Self {
        if let Some(item) = manager.items.get(manager.active)
            && !item.fields.is_empty()
        {
            manager.field_index = Some(0);
        }
        self.manager = Some(manager);
        self
    }
    pub fn connection_editor(mut self, editor: crate::profiles::manager::ConnectionEditor) -> Self {
        self.connection_editor = Some(editor);
        self
    }
    pub fn settings_editor(mut self, editor: crate::settings::editor::SettingsEditor) -> Self {
        self.settings_editor = Some(editor);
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
        self,
        icon: &'static str,
        label: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choice(icon, label, ButtonTone::Default, run)
    }
    pub fn primary_action(
        self,
        icon: &'static str,
        label: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choice(icon, label, ButtonTone::Primary, run)
    }
    pub fn danger_action(
        self,
        icon: &'static str,
        label: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choice(icon, label, ButtonTone::Danger, run)
    }
    pub fn danger_filled_action(
        self,
        icon: &'static str,
        label: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choice(icon, label, ButtonTone::DangerFilled, run)
    }
    fn choice(
        mut self,
        icon: &'static str,
        label: impl Into<String>,
        tone: ButtonTone,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choices.push(Choice {
            label: label.into(),
            icon,
            tone,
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
        if let Some(ed) = self.connection_editor.as_mut() {
            return ed.current_field_mut();
        }
        if let Some(ed) = self.settings_editor.as_mut() {
            return ed.current_field_mut();
        }
        if let Some(m) = self.manager.as_mut() {
            return m.current_field_mut();
        }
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
        self.popover = None;
        self.tab_ui.cancel_edit();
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
        if let Some(ed) = dialog.connection_editor.as_mut() {
            if ed.saving {
                return true;
            }
            match key {
                "f" if m.control || m.platform => {
                    ed.active_field = Some(4);
                    ed.filter.anchor = 0;
                    ed.filter.cursor = ed.filter.value().len();
                    self.marked.abandon();
                }
                "escape" if ed.active_field == Some(4) => {
                    ed.filter.take();
                    ed.active_field =
                        (ed.tab == crate::profiles::manager::EditorTab::Basic).then_some(0);
                }
                "enter" | "return" if ed.active_field == Some(4) => {
                    let query = ed.filter.value().trim().to_lowercase();
                    if let Some(profile) = ed
                        .directory
                        .profiles
                        .iter()
                        .find(|p| crate::picker::index_key(p).contains(&query))
                        .cloned()
                    {
                        ed.tab = crate::profiles::manager::EditorTab::Basic;
                        ed.load_profile(&profile);
                    }
                }
                "escape" => self.dismiss(window, cx),
                "enter" | "return" => {
                    self.save_inline_profile(cx);
                }
                "tab" => {
                    if ed.tab == crate::profiles::manager::EditorTab::Basic {
                        let cur = ed.active_field.unwrap_or(0);
                        ed.active_field = Some(if m.shift {
                            (cur + 4) % 5
                        } else {
                            (cur + 1) % 5
                        });
                        self.marked.abandon();
                    }
                }
                _ if !e.prefer_character_input => {
                    if !ed.current_field_mut().is_some_and(|f| f.key(key, m, cx)) {
                        return false;
                    }
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if let Some(ed) = dialog.settings_editor.as_mut() {
            use crate::settings::editor::SettingsTab;
            match key {
                "escape" => self.dismiss(window, cx),
                "enter" | "return" => match ed.tab {
                    SettingsTab::Appearance => self.apply_settings_appearance(cx),
                    SettingsTab::Security => self.apply_settings_security(cx),
                    SettingsTab::General => self.configuration(cx),
                    SettingsTab::About => self.about(cx),
                    _ => {}
                },
                "tab" => {
                    ed.cycle_field(m.shift);
                    self.marked.abandon();
                }
                "up" | "down" => {
                    ed.step_tab(if key == "up" { -1 } else { 1 });
                    self.marked.abandon();
                }
                _ if !e.prefer_character_input => {
                    if !ed.current_field_mut().is_some_and(|f| f.key(key, m, cx)) {
                        return false;
                    }
                    ed.clear_feedback();
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if let Some(mgr) = dialog.manager.as_mut() {
            match key {
                "escape" => self.dismiss(window, cx),
                "enter" | "return" => {
                    if let Some(item) = mgr.items.get(mgr.active)
                        && !item.actions.is_empty()
                    {
                        let idx = item
                            .actions
                            .iter()
                            .position(|a| a.tone == ButtonTone::Primary)
                            .unwrap_or(0);
                        self.trigger_manager_action(idx, window, cx);
                    }
                }
                "tab" => {
                    if let Some(item) = mgr.items.get(mgr.active)
                        && !item.fields.is_empty()
                    {
                        let len = item.fields.len();
                        let cur = mgr.field_index.unwrap_or(0);
                        mgr.field_index = Some(if m.shift {
                            (cur + len - 1) % len
                        } else {
                            (cur + 1) % len
                        });
                        self.marked.abandon();
                    }
                }
                "up" | "down" if !mgr.items.is_empty() => {
                    let len = mgr.items.len();
                    mgr.active = if key == "up" {
                        (mgr.active + len - 1) % len
                    } else {
                        (mgr.active + 1) % len
                    };
                    mgr.field_index = mgr
                        .items
                        .get(mgr.active)
                        .and_then(|it| (!it.fields.is_empty()).then_some(0));
                    mgr.sidebar_scroll.scroll_to_item(mgr.active);
                    self.marked.abandon();
                }
                _ if !e.prefer_character_input => {
                    if !mgr.current_field_mut().is_some_and(|f| f.key(key, m, cx)) {
                        return false;
                    }
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        let count = dialog.choices.len() + dialog.fields.len();
        match key {
            "escape" => self.dismiss(window, cx),
            "enter" | "return" => {
                let i = dialog
                    .selected
                    .checked_sub(dialog.fields.len())
                    .unwrap_or_else(|| {
                        dialog
                            .choices
                            .iter()
                            .position(|c| c.tone == ButtonTone::Primary)
                            .unwrap_or(0)
                    });
                self.finish(Some(i), window, cx);
            }
            "tab" | "up" | "down" if count > 0 => {
                let prev = key == "up" || key == "tab" && m.shift;
                dialog.selected = (dialog.selected + if prev { count - 1 } else { 1 }) % count;
                let offset = usize::from(!dialog.description.is_empty())
                    + usize::from(dialog.detail_card.is_some())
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
