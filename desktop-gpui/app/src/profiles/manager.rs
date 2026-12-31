//! Connection Manager state: collapsible groups, drag-to-group, context menus,
//! and 3-tab profile editor (Connection, Authentication, Jump).
use crate::{dialogs::Field, theme::Theme, ui::transition, workbench::Workbench};
use gpui::{prelude::*, *};
use qterm_core::{
    application::profile_service::{ProfileInput, build_profile},
    domain::profile::{
        AuthPreference as Auth, ConnectionProfile, JumpRouteError, MAX_JUMP_PROFILES, ProfileId,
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

#[derive(Clone)]
pub struct ProfileDrag {
    pub id: String,
    pub name: String,
    pub endpoint: String,
    pub theme: Theme,
}

impl Render for ProfileDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .w(px(188.))
            .px(px(8.))
            .py(px(5.))
            .rounded(px(6.))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .opacity(0.94)
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(
                div()
                    .text_size(px(10.))
                    .line_height(px(13.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(t.text_strong))
                    .truncate()
                    .child(self.name.clone()),
            )
            .child(
                div()
                    .font_family(crate::theme::mono())
                    .text_size(px(9.))
                    .line_height(px(11.))
                    .text_color(rgb(t.muted))
                    .truncate()
                    .child(self.endpoint.clone()),
            )
    }
}

pub struct ConnectionEditor {
    pub directory: Rc<Directory>,
    pub editing_id: Option<String>,
    pub tab: EditorTab,
    pub tab_dir: f32,
    pub pages: transition::Switch<EditorTab>,
    pub(super) profile_entry: Option<(f32, transition::Transition)>,
    pub fields: [Field; 4], // 0: name, 1: host, 2: port, 3: username
    pub active_field: Option<usize>,
    pub filter: Field,
    pub saving: bool,
    pub instance: uuid::Uuid,
    pub group_id: Option<String>,
    pub mode: Auth,
    pub credential_id: Option<String>,
    pub jump_rows: Vec<Option<ProfileId>>,
    pub collapsed: HashSet<String>,
    pub sidebar_scroll: gpui::ScrollHandle,
    pub detail_scroll: gpui::ScrollHandle,
    pub(super) hovered_id: Option<String>,
    pub(super) hover_anchor_id: Option<String>,
    pub(super) hover_entry_epoch: u64,
    pub(super) sidebar_scroll_reveal: crate::ui::ScrollReveal,
    pub(super) detail_scroll_reveal: crate::ui::ScrollReveal,
}

impl ConnectionEditor {
    pub fn open(directory: Rc<Directory>, selected_id: Option<&str>) -> Self {
        let initial = selected_id
            .and_then(|id| directory.profiles.iter().find(|p| p.id().as_str() == id))
            .or_else(|| directory.profiles.first());
        let mut collapsed = HashSet::new();
        collapsed.insert(UNGROUPED_KEY.to_owned());
        for g in &directory.groups {
            collapsed.insert(g.id.clone());
        }
        let mut editor = Self {
            directory: directory.clone(),
            editing_id: None,
            tab: EditorTab::Basic,
            tab_dir: 0.0,
            pages: Default::default(),
            profile_entry: None,
            fields: blank_fields(),
            active_field: Some(0),
            filter: Field::new("查找连接", String::new(), false),
            saving: false,
            instance: uuid::Uuid::new_v4(),
            group_id: None,
            mode: Auth::Password,
            credential_id: None,
            jump_rows: vec![None],
            collapsed,
            sidebar_scroll: Default::default(),
            detail_scroll: Default::default(),
            hovered_id: None,
            hover_anchor_id: None,
            hover_entry_epoch: 0,
            sidebar_scroll_reveal: Default::default(),
            detail_scroll_reveal: Default::default(),
        };
        if let Some(profile) = initial {
            editor.load_profile(profile);
            editor.profile_entry = None;
        }
        editor
    }

    pub fn set_hovered(&mut self, id: &str, entering: bool) -> bool {
        if entering {
            let changed = self.hovered_id.as_deref() != Some(id);
            if self.hovered_id.is_none() {
                self.hover_entry_epoch = self.hover_entry_epoch.wrapping_add(1);
            }
            self.hovered_id = Some(id.to_owned());
            self.hover_anchor_id = Some(id.to_owned());
            changed
        } else if self.hovered_id.as_deref() == Some(id) {
            self.hovered_id = None;
            true
        } else {
            false
        }
    }

    pub fn open_new(directory: Rc<Directory>) -> Self {
        let mut editor = Self::open(directory, None);
        editor.reset_new(None);
        editor.profile_entry = None;
        editor
    }

    fn switch_profile(&mut self, next: Option<&str>) {
        if self.editing_id.as_deref() == next {
            return;
        }
        // The sidebar groups profiles before displaying them. The new-profile
        // action comes first, then ungrouped rows, then each named group.
        let order = |id: &str| {
            let index = self
                .directory
                .profiles
                .iter()
                .position(|p| p.id().as_str() == id)?;
            let group = self.directory.profiles[index].group_id().and_then(|id| {
                self.directory
                    .groups
                    .iter()
                    .position(|g| g.id == id.as_str())
            });
            Some((group, index))
        };
        let upwards = next.and_then(order) < self.editing_id.as_deref().and_then(order);
        self.profile_entry = Some((if upwards { -1. } else { 1. }, Default::default()));
        self.editing_id = next.map(str::to_owned);
    }

    pub fn load_profile(&mut self, p: &ConnectionProfile) {
        self.switch_profile(Some(p.id().as_str()));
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
        let jumps = p.jump_profile_ids();
        self.jump_rows = if jumps.is_empty() {
            vec![None]
        } else {
            jumps.iter().cloned().map(Some).collect()
        };
        let group_key = self
            .group_id
            .clone()
            .unwrap_or_else(|| UNGROUPED_KEY.to_owned());
        self.collapsed.remove(&group_key);
    }

    pub fn reset_new(&mut self, group_id: Option<String>) {
        self.switch_profile(None);
        self.tab = EditorTab::Basic;
        self.detail_scroll.set_offset(Default::default());
        self.fields = blank_fields();
        self.active_field = Some(0);
        self.group_id = group_id;
        self.mode = Auth::Password;
        self.credential_id = None;
        self.jump_rows = vec![None];
    }

    pub fn select_tab(&mut self, next: EditorTab) {
        if self.tab == next {
            return;
        }
        self.tab_dir = if (next as usize) >= (self.tab as usize) {
            1.0
        } else {
            -1.0
        };
        self.tab = next;
        self.active_field = (next == EditorTab::Basic).then_some(0);
    }

    pub fn auth_select_label(&self) -> &'static str {
        match self.mode {
            Auth::Password => "密码凭证",
            Auth::PrivateKey => "私钥凭证",
            Auth::SshAgent => "SSH Agent（推荐）",
            Auth::Manual => "手动选择",
        }
    }

    pub fn add_jump_row(&mut self) {
        if self.jump_rows.len() < MAX_JUMP_PROFILES
            && self.jump_rows.last().is_some_and(Option::is_some)
        {
            self.jump_rows.push(None);
        }
    }

    pub fn remove_jump_row(&mut self, index: usize) {
        if self.jump_rows.len() <= 1 {
            self.jump_rows = vec![None];
        } else if index < self.jump_rows.len() {
            self.jump_rows.remove(index);
        }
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
        let name = self.fields[0].value().trim();
        let host = self.fields[1].value().trim();
        ProfileInput {
            name: if name.is_empty() {
                host.to_owned()
            } else {
                name.to_owned()
            },
            host: host.to_owned(),
            port: self.fields[2].value().trim().parse().unwrap_or(0),
            username: self.fields[3].value().trim().to_owned(),
            auth_preference: self.mode,
            credential_id: self.credential_id.clone(),
            group_id: self.group_id.clone(),
            jump_profile_ids: self
                .jump_rows
                .iter()
                .flatten()
                .map(|id| id.as_str().to_owned())
                .collect(),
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

    pub fn linked_credential_label(&self) -> String {
        let Some(id) = self.credential_id.as_deref() else {
            return "未选择凭证".to_owned();
        };
        if let Some(items) = &self.directory.credentials
            && let Some(c) = items.iter().find(|c| c.id == id)
        {
            return c.name.clone();
        }
        "已关联凭证".to_owned()
    }

    pub fn jump_candidates_for(
        &self,
        row_index: usize,
        is_remote: bool,
    ) -> Vec<(&ConnectionProfile, Result<(), &'static str>)> {
        let current = self
            .editing_id
            .as_deref()
            .and_then(|id| ProfileId::parse(id).ok());
        let prior: Vec<ProfileId> = self
            .jump_rows
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != row_index)
            .filter_map(|(_, id)| id.clone())
            .collect();
        self.directory
            .profiles
            .iter()
            .filter(|p| current.as_ref() != Some(p.id()))
            .map(|p| {
                let mut check = evaluate_jump_candidate(
                    &self.directory.profiles,
                    current.as_ref(),
                    &prior,
                    p.id(),
                )
                .map(|_| ())
                .map_err(jump_route_error_label);
                if check.is_ok() && is_remote && p.auth_preference() == Auth::SshAgent {
                    check = Err("远程服务不支持 SSH Agent 跃点");
                }
                (p, check)
            })
            .collect()
    }
}

fn jump_route_error_label(err: JumpRouteError) -> &'static str {
    match err {
        JumpRouteError::SelfReference => "不能引用自身",
        JumpRouteError::TooDeep => "最多 4 个跃点",
        JumpRouteError::MissingProfile => "连接不存在",
        JumpRouteError::ManualAuthentication => "手动认证不可作跃点",
        JumpRouteError::MissingCredential => "未绑定保存凭证",
        JumpRouteError::DuplicateProfile => "已在当前链路中",
    }
}

pub fn auth_short_label(mode: Auth) -> &'static str {
    match mode {
        Auth::PrivateKey => "私钥",
        Auth::SshAgent => "代理",
        Auth::Manual => "手动",
        Auth::Password => "密码",
    }
}

pub fn duplicate_profile_name(name: &str, profiles: &[ConnectionProfile]) -> String {
    let base = format!("{name} 副本");
    if !profiles.iter().any(|p| p.name() == base) {
        return base;
    }
    let mut suffix = 2;
    loop {
        let candidate = format!("{base} {suffix}");
        if !profiles.iter().any(|p| p.name() == candidate) {
            return candidate;
        }
        suffix += 1;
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

pub(super) fn profile_to_input(
    profile: &ConnectionProfile,
    group_id: Option<String>,
) -> ProfileInput {
    ProfileInput {
        name: profile.name().to_owned(),
        host: profile.host().to_owned(),
        port: u32::from(profile.port()),
        username: profile.username().to_owned(),
        auth_preference: profile.auth_preference(),
        credential_id: profile.credential_id().map(|id| id.as_str().to_owned()),
        group_id,
        jump_profile_ids: profile
            .jump_profile_ids()
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect(),
    }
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
                        let mut collapsed = ed.collapsed.clone();
                        if let Some(id) = next_id.as_deref()
                            && let Some(saved) =
                                directory.profiles.iter().find(|p| p.id().as_str() == id)
                        {
                            let key = saved
                                .group_id()
                                .map(|g| g.as_str().to_owned())
                                .unwrap_or_else(|| UNGROUPED_KEY.to_owned());
                            collapsed.remove(&key);
                        }
                        let filter = ed.filter.take();
                        let tab = ed.tab;
                        *ed = ConnectionEditor::open(Rc::new(directory), next_id.as_deref());
                        ed.collapsed = collapsed;
                        ed.tab = tab;
                        ed.filter.insert(&filter);
                        d.error = None;
                    }
                    v.notice = Some("连接配置已保存".to_owned());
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
}

#[cfg(test)]
mod tests {
    use super::{ConnectionEditor, EditorTab};
    use crate::ui::transition;
    use qterm_core::domain::profile::{
        AuthPreference as Auth, ConnectionProfile, ProfileGroupId, ProfileId,
    };
    use qterm_runtime::account::profiles::{Directory, Group};
    use std::rc::Rc;

    #[test]
    fn profile_motion_follows_sidebar_order_and_only_restarts_on_change() {
        let profile = |id: &str| {
            ConnectionProfile::new(
                ProfileId::parse(id).unwrap(),
                id,
                "example.test",
                22,
                "dev",
                Auth::SshAgent,
                None,
            )
            .unwrap()
        };
        let grouped = profile("grouped").with_group_id(Some(ProfileGroupId::parse("lab").unwrap()));
        let first = profile("first");
        let second = profile("second");
        let dir = Rc::new(Directory {
            profiles: vec![grouped.clone(), first.clone(), second.clone()],
            groups: vec![Group {
                id: "lab".into(),
                name: "实验室".into(),
            }],
            credentials: None,
        });
        let mut editor = ConnectionEditor::open(dir, None);
        assert!(editor.profile_entry.is_none());
        editor.load_profile(&first);
        let (dir, entry) = editor.profile_entry.as_ref().unwrap();
        assert_eq!(*dir, -1.);
        assert!(entry.frame(true, transition::PAGE, false).unwrap().moving);
        assert!(!entry.frame(true, transition::PAGE, true).unwrap().moving);
        editor.load_profile(&first);
        assert!(!editor.profile_entry.as_ref().unwrap().1.hidden());
        editor.load_profile(&second);
        assert_eq!(editor.profile_entry.as_ref().unwrap().0, 1.);
        editor.load_profile(&grouped);
        assert_eq!(editor.profile_entry.as_ref().unwrap().0, 1.);
        editor.reset_new(None);
        assert_eq!(editor.profile_entry.as_ref().unwrap().0, -1.);
        assert!(editor.editing_id.is_none());
    }

    #[test]
    fn new_connection_presets_the_requested_group_without_expanding_it() {
        let mut editor = ConnectionEditor::open_new(Rc::new(Directory {
            profiles: vec![],
            groups: vec![Group {
                id: "lab".into(),
                name: "实验室".into(),
            }],
            credentials: None,
        }));
        editor.fields[0].insert("旧草稿");
        editor.select_tab(EditorTab::Jump);
        editor.reset_new(Some("lab".into()));
        assert_eq!(editor.tab, EditorTab::Basic);
        assert_eq!(editor.active_field, Some(0));
        assert!(editor.fields[0].value().is_empty());
        assert_eq!(editor.group_name(), "实验室");
        assert_eq!(editor.to_input().group_id.as_deref(), Some("lab"));
        assert!(editor.collapsed.contains("lab"));

        editor.reset_new(None);
        assert_eq!(editor.group_name(), "未分组");
        assert_eq!(editor.to_input().group_id, None);
    }

    #[test]
    fn blank_connection_editor_uses_default_authentication() {
        let dir = Rc::new(Directory {
            profiles: Vec::new(),
            groups: Vec::new(),
            credentials: None,
        });
        let mut editor = ConnectionEditor::open(dir, None);
        assert_eq!(editor.editing_id, None);
        assert_eq!(editor.fields[2].value(), "22");
        assert_eq!(editor.mode, Auth::Password);
        assert_eq!(editor.group_name(), "未分组");
        assert_eq!(editor.jump_rows, vec![None]);
        assert!(!editor.vault_unlocked());

        editor.select_tab(EditorTab::Auth);
        assert_eq!(editor.tab, EditorTab::Auth);
        assert_eq!(editor.tab_dir, 1.0);
        assert_eq!(editor.active_field, None);
    }
}
