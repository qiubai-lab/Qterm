mod deck;
mod view;

use crate::{
    dialogs::{Dialog, Field},
    workbench::{Environment, Workbench},
    workspace::model::{self, Action},
};
use gpui::{prelude::*, *};
use qterm_client::Access;
use std::time::Instant;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
struct TabKey {
    env: Uuid,
    id: String,
}

struct Rename {
    key: TabKey,
    field: Field,
    caret: Option<Bounds<Pixels>>,
}

#[derive(Default)]
pub struct TabUi {
    pub pinned: bool,
    order: Vec<Uuid>,
    keys: Vec<TabKey>,
    active: Option<TabKey>,
    active_index: usize,
    hover: Option<TabKey>,
    dragging: Option<TabKey>,
    reveal_hover: bool,
    rename: Option<Rename>,
    offset: f32,
    width: f32,
    motion: deck::Motion,
}

impl TabUi {
    pub fn editing(&self) -> bool {
        self.rename.is_some()
    }
    pub fn cancel_edit(&mut self) {
        self.rename = None;
    }
    pub fn caret(&self) -> Option<Bounds<Pixels>> {
        self.rename.as_ref()?.caret
    }
    pub fn active_index(&self) -> usize {
        self.active_index
    }

    // Switching swaps env with a parked environment; never use that physical
    // order as the visual order or as the keyboard navigation order.
    fn sync_order(&mut self, ids: &[Uuid]) {
        self.order.retain(|id| ids.contains(id));
        for id in ids {
            if !self.order.contains(id) {
                self.order.push(*id);
            }
        }
    }
}

fn origin_status(access: Option<Access>, locked: bool) -> (&'static str, &'static str) {
    match (access, locked) {
        (None, false) => ("workspace", "当前设备"),
        (None, true) | (Some(Access::Locked), _) => ("lock", "已锁定"),
        (Some(Access::Ready), false) => ("server", "已连接"),
        (Some(Access::Ready | Access::Checking), _) => ("server", "正在加载"),
        (Some(Access::Offline), _) => ("server", "重连中"),
        (Some(Access::Replaced), _) => ("lock", "已被接管"),
        (Some(Access::Occupied), _) => ("lock", "等待接管"),
        _ => ("lock", "需要登录"),
    }
}

fn clean_name(draft: &str) -> String {
    draft.trim().chars().take(80).collect()
}

impl Workbench {
    fn origins(&self) -> Vec<&Environment> {
        let mut envs: Vec<_> = std::iter::once(&self.env).chain(&self.parked).collect();
        envs.sort_by_key(|e| {
            (
                e.remote.is_some(),
                self.tab_ui
                    .order
                    .iter()
                    .position(|id| *id == e.id)
                    .unwrap_or(usize::MAX),
            )
        });
        envs
    }

    fn tab_keys(&self) -> Vec<TabKey> {
        self.origins()
            .into_iter()
            .flat_map(|e| {
                e.doc.workspaces.iter().map(move |w| TabKey {
                    env: e.id,
                    id: w.id.clone(),
                })
            })
            .collect()
    }

    fn activate_tab(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        if !self.dialogs.is_empty() || self.popover.is_some() {
            return;
        }
        if !self
            .environment(key.env)
            .is_some_and(|env| env.doc.workspaces.iter().any(|w| w.id == key.id))
        {
            return;
        }
        self.switch(key.env, cx);
        if self.env.id == key.env && self.env.doc.active_workspace_id != key.id {
            self.change(Action::Switch(key.id.clone()), cx);
        }
    }

    pub fn cycle_workspace(&mut self, reverse: bool, cx: &mut Context<Self>) {
        let keys = self.tab_keys();
        if let Some(i) = keys
            .iter()
            .position(|k| k.env == self.env.id && k.id == self.env.doc.active_workspace_id)
        {
            let step = if reverse { keys.len() - 1 } else { 1 };
            self.activate_tab(&keys[(i + step) % keys.len()], cx);
        }
    }

    pub fn select_workspace_number(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(key) = self.tab_keys().get(index) {
            self.activate_tab(key, cx);
        }
    }

    pub fn new_workspace(&mut self, cx: &mut Context<Self>) {
        if self.tab_ui.editing() || !self.dialogs.is_empty() || self.popover.is_some() {
            return;
        }
        if self.parked.is_empty() {
            if !self.env.locked {
                self.change(Action::Add, cx);
            }
            return;
        }
        let mut dialog = Dialog::new("选择工作区来源");
        let mut unavailable = Vec::new();
        let mut choices = 0;
        for env in self.origins() {
            let id = env.id;
            let count = env.doc.workspaces.len();
            let (_, status) = origin_status(env.remote.as_ref().map(|r| r.access), env.locked);
            if env.locked || count >= 10 {
                let why = if env.locked { status } else { "已达上限" };
                unavailable.push(format!("{} · {why}", env.title()));
                continue;
            }
            if id == self.env.id {
                dialog.selected = choices;
            }
            let icon = if env.remote.is_some() {
                "server"
            } else {
                "computer"
            };
            dialog = dialog.action(
                icon,
                format!("{} · {status}    {count} / 10", env.title()),
                move |v, _, _, cx| {
                    v.switch(id, cx);
                    if v.env.id == id && !v.env.locked {
                        v.change(Action::Add, cx);
                    }
                },
            );
            choices += 1;
        }
        if choices == 0 {
            dialog = dialog.action("back", "返回", |_, _, _, _| {});
        }
        self.show(dialog.description(unavailable.join("\n")), cx);
    }

    pub fn workspace_picker(&mut self, cx: &mut Context<Self>) {
        let mut dialog = Dialog::new("切换工作区");
        for env in self.origins() {
            for w in &env.doc.workspaces {
                let key = TabKey {
                    env: env.id,
                    id: w.id.clone(),
                };
                let icon = if env.id == self.env.id && w.id == env.doc.active_workspace_id {
                    "check"
                } else if env.locked {
                    "lock"
                } else if env.remote.is_some() {
                    "server"
                } else {
                    "workspace"
                };
                let label = if self.parked.is_empty() {
                    w.name.clone()
                } else {
                    format!("{} · {}", w.name, env.title())
                };
                dialog = dialog.action(icon, label, move |v, _, _, cx| v.activate_tab(&key, cx));
            }
        }
        self.show(dialog, cx)
    }

    pub fn rename_tab(&mut self, id: String, cx: &mut Context<Self>) {
        if self.env.locked || !self.dialogs.is_empty() {
            return;
        }
        let Some(w) = self.env.doc.workspaces.iter().find(|w| w.id == id) else {
            return;
        };
        let mut field = Field::new("工作区名称", w.name.clone(), false);
        field.anchor = 0;
        self.marked.abandon();
        self.cancel_pointer();
        self.report_focus(false);
        self.tab_ui.rename = Some(Rename {
            key: TabKey {
                env: self.env.id,
                id,
            },
            field,
            caret: None,
        });
        cx.notify();
    }

    pub(crate) fn blur_tab_rename(&mut self, cx: &mut Context<Self>) {
        self.finish_rename(true, cx);
    }

    fn finish_rename(&mut self, commit: bool, cx: &mut Context<Self>) {
        let Some(edit) = self.tab_ui.rename.take() else {
            return;
        };
        self.marked.abandon();
        self.report_focus(self.active);
        let name = clean_name(edit.field.value());
        if commit && !name.is_empty() && !self.env.locked && self.env.id == edit.key.env {
            self.change(Action::Rename(edit.key.id, name), cx);
        }
        cx.notify();
    }

    pub fn tab_rename_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(edit) = &mut self.tab_ui.rename else {
            return false;
        };
        match event.keystroke.key.as_str() {
            "escape" => self.finish_rename(false, cx),
            "enter" | "return" | "tab" => self.finish_rename(true, cx),
            key if !event.prefer_character_input
                && edit.field.key(key, event.keystroke.modifiers, cx) =>
            {
                cx.notify()
            }
            _ => return false,
        }
        true
    }

    pub fn tab_rename_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(edit) = &mut self.tab_ui.rename else {
            return false;
        };
        if !self.env.locked && self.env.id == edit.key.env {
            edit.field.insert(text);
            cx.notify();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Access, TabKey, TabUi, Uuid, clean_name, origin_status};

    #[test]
    fn environment_switch_does_not_renumber_tabs_or_alias_equal_ids() {
        let [a, b, c] = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
        let mut ui = TabUi::default();
        ui.sync_order(&[a, b, c]);
        ui.sync_order(&[c, b, a]);
        assert_eq!(ui.order, [a, b, c]);
        ui.sync_order(&[c, a]);
        assert_eq!(ui.order, [a, c]);
        assert_ne!(
            TabKey {
                env: a,
                id: "1".into()
            },
            TabKey {
                env: b,
                id: "1".into()
            }
        );
    }

    #[test]
    fn disconnected_tabs_show_the_correct_recovery_state() {
        assert_eq!(origin_status(None, false), ("workspace", "当前设备"));
        assert_eq!(
            origin_status(Some(Access::Ready), false),
            ("server", "已连接")
        );
        assert_eq!(
            origin_status(Some(Access::Offline), true),
            ("server", "重连中")
        );
        assert_eq!(
            origin_status(Some(Access::Replaced), true),
            ("lock", "已被接管")
        );
        assert_eq!(
            origin_status(Some(Access::Locked), true),
            ("lock", "已锁定")
        );
    }

    #[test]
    fn inline_rename_limits_characters_without_splitting_unicode() {
        assert_eq!(clean_name("  中文  "), "中文");
        assert!(clean_name("   ").is_empty());
        assert_eq!(clean_name(&"🚀".repeat(90)), "🚀".repeat(80));
    }
}
