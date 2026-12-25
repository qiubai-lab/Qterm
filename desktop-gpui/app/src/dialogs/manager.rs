//! Two-column manager dialog data model and action dispatch.
use super::{Callback, Choice, Field};
use crate::{ui::ButtonTone, workbench::Workbench};
use gpui::{Context, ScrollHandle, Window};

pub struct ManagerButton {
    pub icon: &'static str,
    pub label: String,
    pub tone: ButtonTone,
    pub run: Callback,
}

pub struct ManagerMeta {
    pub label: String,
    pub value: String,
    pub monospace: bool,
}

pub struct ManagerItem {
    pub group: Option<String>,
    pub icon: &'static str,
    pub label: String,
    pub secondary: Option<String>,
    pub badge: Option<String>,
    pub detail_title: String,
    pub detail_subtitle: Option<String>,
    pub detail_notice: Option<String>,
    pub meta: Vec<ManagerMeta>,
    pub fields: Vec<Field>,
    pub actions: Vec<Choice>,
}

impl ManagerItem {
    pub fn new(icon: &'static str, label: impl Into<String>) -> Self {
        let label = label.into();
        Self {
            group: None,
            icon,
            detail_title: label.clone(),
            label,
            secondary: None,
            badge: None,
            detail_subtitle: None,
            detail_notice: None,
            meta: Vec::new(),
            fields: Vec::new(),
            actions: Vec::new(),
        }
    }

    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    pub fn secondary(mut self, text: impl Into<String>) -> Self {
        self.secondary = Some(text.into());
        self
    }

    pub fn badge(mut self, text: impl Into<String>) -> Self {
        self.badge = Some(text.into());
        self
    }

    pub fn detail_title(mut self, text: impl Into<String>) -> Self {
        self.detail_title = text.into();
        self
    }

    pub fn detail_subtitle(mut self, text: impl Into<String>) -> Self {
        self.detail_subtitle = Some(text.into());
        self
    }

    pub fn detail_notice(mut self, text: impl Into<String>) -> Self {
        self.detail_notice = Some(text.into());
        self
    }

    pub fn meta(mut self, label: &str, value: impl Into<String>, monospace: bool) -> Self {
        self.meta.push(ManagerMeta {
            label: label.to_owned(),
            value: value.into(),
            monospace,
        });
        self
    }

    pub fn field(mut self, label: &str, value: impl Into<String>) -> Self {
        self.fields.push(Field::new(label, value.into(), false));
        self
    }

    pub fn action(
        mut self,
        icon: &'static str,
        label: impl Into<String>,
        tone: ButtonTone,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.actions.push(Choice {
            label: label.into(),
            icon,
            tone,
            run: Box::new(run),
        });
        self
    }
}

pub struct Manager {
    pub toolbar: Vec<ManagerButton>,
    pub sidebar_footer: Vec<ManagerButton>,
    pub items: Vec<ManagerItem>,
    pub active: usize,
    pub field_index: Option<usize>,
    pub empty_title: String,
    pub empty_body: String,
    pub sidebar_scroll: ScrollHandle,
    pub detail_scroll: ScrollHandle,
}

impl Manager {
    pub fn new(empty_title: impl Into<String>, empty_body: impl Into<String>) -> Self {
        Self {
            toolbar: Vec::new(),
            sidebar_footer: Vec::new(),
            items: Vec::new(),
            active: 0,
            field_index: None,
            empty_title: empty_title.into(),
            empty_body: empty_body.into(),
            sidebar_scroll: Default::default(),
            detail_scroll: Default::default(),
        }
    }

    pub fn toolbar_button(
        mut self,
        icon: &'static str,
        label: impl Into<String>,
        tone: ButtonTone,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.toolbar.push(ManagerButton {
            icon,
            label: label.into(),
            tone,
            run: Box::new(run),
        });
        self
    }

    pub fn footer_button(
        mut self,
        icon: &'static str,
        label: impl Into<String>,
        tone: ButtonTone,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.sidebar_footer.push(ManagerButton {
            icon,
            label: label.into(),
            tone,
            run: Box::new(run),
        });
        self
    }

    pub fn item(mut self, item: ManagerItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn initial_item(mut self, index: usize) -> Self {
        if index < self.items.len() {
            self.active = index;
        }
        self
    }

    pub fn current_field_mut(&mut self) -> Option<&mut Field> {
        let field_index = self.field_index?;
        self.items.get_mut(self.active)?.fields.get_mut(field_index)
    }
}

impl Workbench {
    pub(super) fn trigger_manager_toolbar(
        &mut self,
        index: usize,
        is_footer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut d) = self.dialogs.pop() else {
            return;
        };
        self.marked.abandon();
        let run = d.manager.as_mut().and_then(|m| {
            let list = if is_footer {
                &mut m.sidebar_footer
            } else {
                &mut m.toolbar
            };
            (index < list.len()).then(|| list.remove(index).run)
        });
        if let Some(run) = run {
            run(self, &mut [], window, cx);
        }
        window.focus(&self.focus, cx);
        if self.dialogs.is_empty() {
            self.clear_unread();
            self.report_focus(true);
        }
        cx.notify();
    }

    pub(super) fn trigger_manager_action(
        &mut self,
        action_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut d) = self.dialogs.pop() else {
            return;
        };
        self.marked.abandon();
        let mut fields = Vec::new();
        let run = d.manager.as_mut().and_then(|m| {
            let item = m.items.get_mut(m.active)?;
            if action_index >= item.actions.len() {
                return None;
            }
            fields = std::mem::take(&mut item.fields);
            Some(item.actions.remove(action_index).run)
        });
        if let Some(run) = run {
            run(self, &mut fields, window, cx);
        }
        window.focus(&self.focus, cx);
        if self.dialogs.is_empty() {
            self.clear_unread();
            self.report_focus(true);
        }
        cx.notify();
    }
}
