use super::{Dialog, Directory, Edit, Rc, Workbench};
use crate::dialogs::Field;
use gpui::Context;
use qterm_core::{
    application::profile_service::{ProfileInput, build_profile},
    domain::profile::{
        AuthPreference as Auth, ConnectionProfile, MAX_JUMP_PROFILES, ProfileId,
        evaluate_jump_candidate,
    },
};
#[derive(Clone)]
pub(super) struct Draft {
    directory: Rc<Directory>,
    pub id: Option<String>,
    pub name: String,
    pub host: String,
    pub port: String,
    pub user: String,
    mode: Auth,
    credential: Option<String>,
    group: Option<String>,
    jumps: Vec<ProfileId>,
}
impl Draft {
    pub fn new(directory: Rc<Directory>, p: Option<&ConnectionProfile>) -> Self {
        Self {
            directory,
            id: p.map(|p| p.id().as_str().into()),
            name: p.map_or("", |p| p.name()).into(),
            host: p.map_or("", |p| p.host()).into(),
            port: p.map_or(22, |p| p.port()).to_string(),
            user: p.map_or("", |p| p.username()).into(),
            mode: p.map_or(Auth::Manual, |p| p.auth_preference()),
            credential: p
                .and_then(|p| p.credential_id())
                .map(|id| id.as_str().into()),
            group: p.and_then(|p| p.group_id()).map(|id| id.as_str().into()),
            jumps: p.map(|p| p.jump_profile_ids().to_vec()).unwrap_or_default(),
        }
    }
    fn fields(mut self, f: &mut [Field]) -> Self {
        self.name = f[0].take();
        self.host = f[1].take();
        self.port = f[2].take();
        self.user = f[3].take();
        self
    }
    fn input(&self) -> ProfileInput {
        ProfileInput {
            name: self.name.clone(),
            host: self.host.clone(),
            port: self.port.parse().unwrap_or(0),
            username: self.user.clone(),
            auth_preference: self.mode,
            credential_id: self.credential.clone(),
            group_id: self.group.clone(),
            jump_profile_ids: self.jumps.iter().map(|p| p.as_str().into()).collect(),
        }
    }
    fn auth_label(&self) -> String {
        let mode = match self.mode {
            Auth::Manual => return "手动密码".into(),
            Auth::SshAgent => return "SSH Agent".into(),
            Auth::Password => "密码",
            Auth::PrivateKey => "私钥",
        };
        let name = self
            .directory
            .credentials
            .iter()
            .flatten()
            .find(|c| Some(&c.id) == self.credential.as_ref())
            .map_or("未解锁或不可用", |c| c.name.as_str());
        format!("{mode} · {name}")
    }
    pub fn route_label(&self) -> String {
        if self.jumps.is_empty() {
            return "直连".into();
        }
        self.jumps
            .iter()
            .map(|id| {
                self.directory
                    .profiles
                    .iter()
                    .find(|p| p.id() == id)
                    .map_or("已失效", |p| p.name())
            })
            .collect::<Vec<_>>()
            .join(" → ")
    }
}
impl Workbench {
    pub(super) fn profile_form(&mut self, d: Draft, cx: &mut Context<Self>) {
        let auth = d.clone();
        let groups = d.clone();
        let jumps = d.clone();
        let group = d
            .directory
            .groups
            .iter()
            .find(|g| Some(&g.id) == d.group.as_ref())
            .map_or("未分组", |g| g.name.as_str());
        let title = if d.id.is_some() {
            "编辑 SSH 连接"
        } else {
            "添加 SSH 连接"
        };
        self.show(
            Dialog::new(title)
                .field("连接名称", &d.name)
                .field("主机", &d.host)
                .field("端口", &d.port)
                .field("用户名", &d.user)
                .action(
                    "key",
                    format!("认证    {}", d.auth_label()),
                    move |v, f, _, cx| v.profile_auth(auth.fields(f), cx),
                )
                .action("files", format!("分组    {group}"), move |v, f, _, cx| {
                    v.profile_group(groups.fields(f), cx)
                })
                .action(
                    "network",
                    format!("跳板    {}", d.route_label()),
                    move |v, f, _, cx| v.profile_jumps(jumps.fields(f), cx),
                )
                .action("save", "保存连接", move |v, f, _, cx| {
                    v.save_profile(d.fields(f), cx)
                })
                .cancel(|v, _, _, cx| v.manage_profiles(cx)),
            cx,
        )
    }
    fn save_profile(&mut self, d: Draft, cx: &mut Context<Self>) {
        let id = ProfileId::parse(d.id.as_deref().unwrap_or("preview")).unwrap();
        if let Err(e) = build_profile(id, d.input()) {
            self.profile_form(d, cx);
            return self.message(e.to_string(), cx);
        }
        let edit = Edit::Save(d.id.clone(), d.input());
        self.account_result(
            cx,
            move |a| a.directory(edit),
            move |v, result, cx| match result {
                Ok(directory) => {
                    v.env.profiles = directory.profiles;
                    v.connections(cx);
                }
                Err(e) => {
                    v.profile_form(d, cx);
                    v.message(e, cx)
                }
            },
        )
    }
    fn profile_auth(&mut self, d: Draft, cx: &mut Context<Self>) {
        let mut menu = Dialog::new("选择认证方式");
        for (mode, label) in [(Auth::Manual, "手动密码"), (Auth::SshAgent, "SSH Agent")] {
            if mode == Auth::SshAgent && self.env.remote.is_some() {
                continue;
            }
            let mut next = d.clone();
            next.mode = mode;
            next.credential = None;
            menu = menu.action("connect", label, move |v, _, _, cx| {
                v.profile_form(next, cx)
            })
        }
        if let Some(items) = &d.directory.credentials {
            for c in items {
                let mut next = d.clone();
                next.credential = Some(c.id.clone());
                next.mode = c.mode;
                menu = menu.action("key", next.auth_label(), move |v, _, _, cx| {
                    v.profile_form(next, cx)
                })
            }
        }
        let mut refresh = d.clone();
        menu = menu.action("refresh", "刷新凭证", move |v, _, _, cx| {
            v.account(
                cx,
                |a| a.directory(Edit::Load),
                move |v, dir, cx| {
                    refresh.directory = Rc::new(dir);
                    v.profile_auth(refresh, cx)
                },
            )
        });
        let retain = d.clone();
        menu = menu.action("lock", "打开凭证库", move |v, _, _, cx| {
            v.profile_auth(retain, cx);
            v.credentials(cx)
        });
        self.show(menu.cancel(move |v, _, _, cx| v.profile_form(d, cx)), cx)
    }
    fn profile_group(&mut self, d: Draft, cx: &mut Context<Self>) {
        let mut clear = d.clone();
        clear.group = None;
        let mut menu = Dialog::new("选择分组").action("files", "未分组", move |v, _, _, cx| {
            v.profile_form(clear, cx)
        });
        for g in &d.directory.groups {
            let mut next = d.clone();
            next.group = Some(g.id.clone());
            menu = menu.action("files", &g.name, move |v, _, _, cx| {
                v.profile_form(next, cx)
            })
        }
        self.show(menu.cancel(move |v, _, _, cx| v.profile_form(d, cx)), cx)
    }
    fn profile_jumps(&mut self, d: Draft, cx: &mut Context<Self>) {
        let done = d.clone();
        let mut menu = Dialog::new("按连接顺序添加跳板")
            .description(format!(
                "{}    {}/{}\n跳板需使用已保存凭证或可用的 SSH Agent。",
                d.route_label(),
                d.jumps.len(),
                MAX_JUMP_PROFILES
            ))
            .action("check", "完成", move |v, _, _, cx| {
                v.profile_form(done, cx)
            });
        if !d.jumps.is_empty() {
            let mut remove = d.clone();
            remove.jumps.pop();
            menu = menu.action("back", "移除最后一跳", move |v, _, _, cx| {
                v.profile_jumps(remove, cx)
            });
        }
        let current = d.id.as_deref().and_then(|id| ProfileId::parse(id).ok());
        if d.jumps.len() < MAX_JUMP_PROFILES {
            for p in &d.directory.profiles {
                if evaluate_jump_candidate(
                    &d.directory.profiles,
                    current.as_ref(),
                    &d.jumps,
                    p.id(),
                )
                .is_err()
                    || (self.env.remote.is_some() && p.auth_preference() == Auth::SshAgent)
                {
                    continue;
                }
                let mut next = d.clone();
                next.jumps.push(p.id().clone());
                menu = menu.action(
                    "plus",
                    format!("{}   {}@{}", p.name(), p.username(), p.host()),
                    move |v, _, _, cx| v.profile_jumps(next, cx),
                )
            }
        }
        self.show(menu.cancel(move |v, _, _, cx| v.profile_form(d, cx)), cx)
    }
}
