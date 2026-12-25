//! Inline Connection Manager state: collapsible groups + 3-tab profile editor.
use crate::{dialogs::Field, workbench::Workbench};
use gpui::Context;
use qterm_core::{
    application::profile_service::{ProfileInput, build_profile},
    domain::profile::{
        AuthPreference as Auth, ConnectionProfile, MAX_JUMP_PROFILES, ProfileId,
        evaluate_jump_candidate,
    },
};
use qterm_runtime::account::profiles::{Directory, Edit};
use std::{collections::HashSet, rc::Rc};

pub const UNGROUPED_KEY: &str = "__ungrouped__";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EditorTab {
    #[default]
    Basic,
    Auth,
    Jump,
}

pub struct ConnectionEditor {
    pub directory: Rc<Directory>,
    pub editing_id: Option<String>,
    pub tab: EditorTab,
    pub fields: [Field; 4], // 0: name, 1: host, 2: port, 3: username
    pub active_field: Option<usize>,
    pub filter: Field,
    pub saving: bool,
    pub instance: uuid::Uuid,
    pub group_id: Option<String>,
    pub mode: Auth,
    pub credential_id: Option<String>,
    pub jumps: Vec<ProfileId>,
    pub collapsed: HashSet<String>,
    pub sidebar_scroll: gpui::ScrollHandle,
    pub detail_scroll: gpui::ScrollHandle,
}

impl ConnectionEditor {
    pub fn open(directory: Rc<Directory>, selected_id: Option<&str>) -> Self {
        let initial = selected_id
            .and_then(|id| directory.profiles.iter().find(|p| p.id().as_str() == id))
            .or_else(|| directory.profiles.first());
        let mut editor = Self {
            directory: directory.clone(),
            editing_id: None,
            tab: EditorTab::Basic,
            fields: blank_fields(),
            active_field: Some(0),
            filter: Field::new("查找连接", String::new(), false),
            saving: false,
            instance: uuid::Uuid::new_v4(),
            group_id: None,
            mode: Auth::Manual,
            credential_id: None,
            jumps: Vec::new(),
            collapsed: HashSet::new(),
            sidebar_scroll: Default::default(),
            detail_scroll: Default::default(),
        };
        if let Some(profile) = initial {
            editor.load_profile(profile);
        } else {
            // Collapse empty default groups when none exist; expand ungrouped.
            for g in &directory.groups {
                editor.collapsed.insert(g.id.clone());
            }
        }
        editor
    }

    pub fn open_new(directory: Rc<Directory>) -> Self {
        let mut editor = Self::open(directory, None);
        editor.reset_new();
        editor
    }

    pub fn load_profile(&mut self, p: &ConnectionProfile) {
        self.editing_id = Some(p.id().as_str().to_owned());
        self.fields = [
            Field::new("名称", p.name().to_owned(), false).required(),
            Field::new("主机", p.host().to_owned(), false).required(),
            Field::new("端口", p.port().to_string(), false).required(),
            Field::new("用户名", p.username().to_owned(), false).required(),
        ];
        self.active_field = Some(0);
        self.group_id = p.group_id().map(|id| id.as_str().to_owned());
        self.mode = p.auth_preference();
        self.credential_id = p.credential_id().map(|id| id.as_str().to_owned());
        self.jumps = p.jump_profile_ids().to_vec();
        let group_key = self
            .group_id
            .clone()
            .unwrap_or_else(|| UNGROUPED_KEY.to_owned());
        self.collapsed.remove(&group_key);
    }

    pub fn reset_new(&mut self) {
        self.editing_id = None;
        self.tab = EditorTab::Basic;
        self.fields = blank_fields();
        self.active_field = Some(0);
        self.group_id = None;
        self.mode = Auth::Manual;
        self.credential_id = None;
        self.jumps.clear();
    }

    pub fn toggle_group(&mut self, key: &str) {
        if !self.collapsed.remove(key) {
            self.collapsed.insert(key.to_owned());
        }
    }

    pub fn current_field_mut(&mut self) -> Option<&mut Field> {
        if self.active_field == Some(4) {
            return Some(&mut self.filter);
        }
        if self.tab != EditorTab::Basic {
            return None;
        }
        let idx = self.active_field?;
        self.fields.get_mut(idx)
    }

    pub fn to_input(&self) -> ProfileInput {
        ProfileInput {
            name: self.fields[0].value().trim().to_owned(),
            host: self.fields[1].value().trim().to_owned(),
            port: self.fields[2].value().trim().parse().unwrap_or(0),
            username: self.fields[3].value().trim().to_owned(),
            auth_preference: self.mode,
            credential_id: self.credential_id.clone(),
            group_id: self.group_id.clone(),
            jump_profile_ids: self.jumps.iter().map(|id| id.as_str().to_owned()).collect(),
        }
    }

    pub fn group_name(&self) -> &str {
        self.group_id
            .as_deref()
            .and_then(|id| self.directory.groups.iter().find(|g| g.id == id))
            .map_or("未分组", |g| g.name.as_str())
    }

    pub fn vault_unlocked(&self) -> bool {
        self.directory.credentials.is_some()
    }

    pub fn available_jumps(&self, is_remote: bool) -> Vec<&ConnectionProfile> {
        if self.jumps.len() >= MAX_JUMP_PROFILES {
            return Vec::new();
        }
        let current = self
            .editing_id
            .as_deref()
            .and_then(|id| ProfileId::parse(id).ok());
        self.directory
            .profiles
            .iter()
            .filter(|p| {
                evaluate_jump_candidate(
                    &self.directory.profiles,
                    current.as_ref(),
                    &self.jumps,
                    p.id(),
                )
                .is_ok()
                    && !(is_remote && p.auth_preference() == Auth::SshAgent)
            })
            .collect()
    }
}

fn blank_fields() -> [Field; 4] {
    [
        Field::new("名称", String::new(), false).required(),
        Field::new("主机", String::new(), false).required(),
        Field::new("端口", "22".to_owned(), false).required(),
        Field::new("用户名", String::new(), false).required(),
    ]
}

impl Workbench {
    pub(crate) fn save_inline_profile(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialogs.last_mut() else {
            return;
        };
        let Some(editor) = dialog.connection_editor.as_ref() else {
            return;
        };
        if editor.saving {
            return;
        }
        let instance = editor.instance;
        let preview_input = editor.to_input();
        let save_input = editor.to_input();
        let editing_id = editor.editing_id.clone();
        let preview_id = ProfileId::parse(editing_id.as_deref().unwrap_or("preview")).unwrap();
        if let Err(error) = build_profile(preview_id, preview_input) {
            dialog.error = Some(error.to_string());
            cx.notify();
            return;
        }
        let previous = editor.directory.clone();
        if let Some(editor) = dialog.connection_editor.as_mut() {
            editor.saving = true;
        }
        dialog.error = None;
        self.notice = None;
        cx.notify();
        let edit = Edit::Save(editing_id.clone(), save_input);
        self.account_result(
            cx,
            move |a| a.directory(edit),
            move |v, result, cx| match result {
                Ok(directory) => {
                    v.env.profiles = directory.profiles.clone();
                    let next_id = editing_id.or_else(|| {
                        directory
                            .profiles
                            .iter()
                            .find(|p| !previous.profiles.iter().any(|old| old.id() == p.id()))
                            .map(|p| p.id().as_str().to_owned())
                    });
                    if let Some(d) = v.dialogs.last_mut()
                        && let Some(ed) = d.connection_editor.as_mut()
                        && ed.instance == instance
                    {
                        let collapsed = ed.collapsed.clone();
                        let filter = ed.filter.take();
                        let tab = ed.tab;
                        *ed = ConnectionEditor::open(Rc::new(directory), next_id.as_deref());
                        ed.collapsed = collapsed;
                        ed.tab = tab;
                        ed.filter.insert(&filter);
                        d.error = None;
                    }
                    v.notice = Some("已保存连接配置".to_owned());
                    cx.notify();
                }
                Err(error) => {
                    if let Some(d) = v.dialogs.last_mut()
                        && let Some(ed) = d.connection_editor.as_mut()
                        && ed.instance == instance
                    {
                        ed.saving = false;
                        d.error = Some(error);
                    }
                    cx.notify();
                }
            },
        );
    }

    pub(crate) fn pick_inline_group(&mut self, cx: &mut Context<Self>) {
        let Some(groups) = self
            .dialogs
            .last()
            .and_then(|d| d.connection_editor.as_ref())
            .map(|ed| ed.directory.groups.clone())
        else {
            return;
        };
        let mut menu = crate::popover::Popover::new(self.last_pointer)
            .title("选择所属分组")
            .width(220.)
            .item("files", "未分组", |v, _, cx| {
                if let Some(ed) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.connection_editor.as_mut())
                {
                    ed.group_id = None;
                    cx.notify();
                }
            });
        for g in groups {
            let gid = g.id.clone();
            menu = menu.item("files", g.name, move |v, _, cx| {
                if let Some(ed) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.connection_editor.as_mut())
                {
                    ed.group_id = Some(gid);
                    cx.notify();
                }
            });
        }
        self.open_popover(menu, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_connection_editor_defaults_to_port_22_and_manual_auth() {
        let dir = Rc::new(Directory {
            profiles: Vec::new(),
            groups: Vec::new(),
            credentials: None,
        });
        let editor = ConnectionEditor::open(dir, None);
        assert_eq!(editor.editing_id, None);
        assert_eq!(editor.fields[2].value(), "22");
        assert_eq!(editor.mode, Auth::Manual);
        assert_eq!(editor.group_name(), "未分组");
        assert!(!editor.vault_unlocked());
    }
}
