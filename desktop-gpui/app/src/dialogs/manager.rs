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
    pub rename: Option<usize>,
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
            rename: None,
        }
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

    pub fn rename_action(
        mut self,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.rename = Some(self.actions.len());
        self.action("edit", "重命名", ButtonTone::Default, run)
    }
    fn begin_rename(&mut self, index: usize) {
        self.fields
            .push(Field::new("凭证名称", self.label.clone(), false));
        self.fields[0].anchor = 0;
        self.actions[index].tone = ButtonTone::Primary;
        self.actions[index].label = "保存名称".into();
        self.actions[index].icon = "save";
        for (i, action) in self.actions.iter_mut().enumerate() {
            if i != index && action.tone == ButtonTone::Primary {
                action.tone = ButtonTone::Default;
            }
        }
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
            self.sidebar_scroll.scroll_to_item(index);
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
        if let Some(d) = self.dialogs.last_mut()
            && let Some(m) = &mut d.manager
            && let Some(item) = m.items.get_mut(m.active)
            && item.rename == Some(action_index)
        {
            if item.fields.is_empty() {
                item.begin_rename(action_index);
                m.field_index = Some(0);
                d.error = None;
                self.marked.abandon();
                cx.notify();
                return;
            }
            let name = item.fields[0].value().trim();
            if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
                d.error = Some("请输入 1–80 个字符的名称".into());
                cx.notify();
                return;
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing_a_name_cannot_trigger_copy_on_enter() {
        let mut item = ManagerItem::new("key", "测试名称")
            .action("copy", "复制密码", ButtonTone::Primary, |_, _, _, _| {})
            .rename_action(|_, _, _, _| {});
        let index = item.rename.unwrap();
        item.begin_rename(index);
        assert_eq!(
            item.actions
                .iter()
                .position(|a| a.tone == ButtonTone::Primary),
            Some(index)
        );
        assert_eq!(item.fields.len(), 1);
        item.fields[0].insert("新名称");
        assert_eq!(item.fields[0].value(), "新名称");
    }
}
