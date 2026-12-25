use crate::{
    dialogs::Dialog,
    popover::Popover,
    workbench::Workbench,
    workspace::model::{self, Action},
};
use gpui::Context;
use qterm_core::domain::{
    auth::{AuthRequest, SecretText},
    profile::AuthPreference,
    workspace::LayoutNode,
};
use qterm_runtime::Target;

impl Workbench {
    pub fn tab_menu(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(w) = self.env.doc.workspaces.iter().find(|w| w.id == id) else {
            return;
        };
        let name = w.name.clone();
        let rename = id.clone();
        let mut menu = Popover::new(self.last_pointer)
            .title(name.clone())
            .width(220.)
            .item("edit", "重命名工作区", move |v, _, cx| {
                v.show(
                    Dialog::new("重命名工作区")
                        .field("名称", name)
                        .footer()
                        .danger_action("close", "取消", |_, _, _, _| {})
                        .primary_action("check", "保存", move |v, f, _, cx| {
                            v.change(Action::Rename(rename, f[0].take()), cx)
                        }),
                    cx,
                )
            });
        if self.env.doc.workspaces.len() > 1 {
            let current = id.clone();
            menu = menu
                .item("close", "关闭此工作区", move |v, _, cx| {
                    v.confirm_tab_close(Action::CloseTab(current), 1, cx);
                })
                .divider()
                .danger();
            for (side, label) in [
                (model::CloseSide::Others, "关闭其他工作区"),
                (model::CloseSide::Left, "关闭左侧工作区"),
                (model::CloseSide::Right, "关闭右侧工作区"),
            ] {
                let tabs = model::close_targets(&self.env.doc, &id, side);
                if tabs.is_empty() {
                    continue;
                }
                let anchor = id.clone();
                menu = menu.item("workspace", label, move |v, _, cx| {
                    let count = tabs.len();
                    v.confirm_tab_close(Action::CloseTabs { anchor, tabs }, count, cx);
                });
            }
        }
        self.open_popover(menu, cx);
    }

    pub fn confirm_tab_close(&mut self, action: Action, count: usize, cx: &mut Context<Self>) {
        self.show(
            Dialog::new(format!("关闭 {count} 个工作区？"))
                .description("其中的终端会话将结束，正在运行的命令可能中断。")
                .footer()
                .danger_action("close", "取消", |_, _, _, _| {})
                .danger_filled_action("check", "继续关闭", move |v, _, _, cx| {
                    v.change(action, cx)
                }),
            cx,
        );
    }

    pub fn connections(&mut self, cx: &mut Context<Self>) {
        let mut menu = Popover::new(self.last_pointer)
            .title("选择终端目标")
            .width(284.)
            .item(
                "terminal",
                if self.env.remote.is_some() {
                    "服务器终端"
                } else {
                    "本地终端"
                },
                |v, _, cx| v.choose_target(None, None, cx),
            );
        for (idx, profile) in self.env.profiles.iter().enumerate() {
            let id = profile.id().as_str().to_owned();
            let endpoint = format!(
                "{}@{}:{}",
                profile.username(),
                profile.host(),
                profile.port()
            );
            menu = menu.detail_item("connect", profile.name(), endpoint, move |v, _, cx| {
                v.with_auth(Some(id), cx, |v, profile, auth, cx| {
                    v.choose_target(profile, auth, cx)
                });
            });
            if idx == 0 {
                menu = menu.divider();
            }
        }
        menu = menu
            .item("plus", "添加 SSH 连接", |v, _, cx| v.add_profile(cx))
            .divider()
            .item("settings", "打开连接管理…", |v, _, cx| {
                v.manage_profiles(cx)
            });
        self.open_popover(menu, cx);
    }

    /// Ask before disconnecting. Cancelling the dialog must leave the old
    /// PTY and all of its scrollback intact. Never reuse a previous password.
    pub(crate) fn with_auth(
        &mut self,
        profile: Option<String>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Option<String>, Option<AuthRequest>, &mut Context<Self>) + 'static,
    ) {
        let manual = self.env.profiles.iter().find(|p| {
            Some(p.id().as_str()) == profile.as_deref()
                && p.auth_preference() == AuthPreference::Manual
        });
        let Some(p) = manual else {
            return then(self, profile, None, cx);
        };
        let endpoint = format!("{}    {}@{}:{}", p.name(), p.username(), p.host(), p.port());
        let env = self.env.id;
        let block = self.env.active().to_owned();
        let epoch = self.access_epoch;
        self.show(
            Dialog::new("SSH 身份认证")
                .subtitle(endpoint)
                .description("本次输入的密码仅用于当前连接，不会写入连接配置或凭证库。")
                .secret("本次连接密码")
                .footer()
                .primary_action("connect", "连接", move |v, f, _, cx| {
                    if v.env.id != env
                        || v.env.active() != block
                        || v.env.locked
                        || v.access_epoch != epoch
                    {
                        return v.message("连接目标已变更，请重新选择", cx);
                    }
                    let password = SecretText::new(f[0].take());
                    then(v, profile, Some(AuthRequest::Password(password)), cx)
                }),
            cx,
        );
    }

    pub(crate) fn choose_target(
        &mut self,
        profile_id: Option<String>,
        auth: Option<AuthRequest>,
        cx: &mut Context<Self>,
    ) {
        if matches!(model::block(&self.env.doc), LayoutNode::Terminal { .. }) {
            self.after_disconnect(cx, move |v, cx| v.open_target(profile_id, auth, cx));
        } else {
            self.open_target(profile_id, auth, cx)
        }
    }
    fn open_target(
        &mut self,
        profile_id: Option<String>,
        auth: Option<AuthRequest>,
        cx: &mut Context<Self>,
    ) {
        if !matches!(model::block(&self.env.doc), LayoutNode::Terminal { .. }) {
            self.change(
                Action::Split(
                    model::terminal(profile_id.clone(), None),
                    qterm_core::domain::workspace::SplitDirection::Horizontal,
                ),
                cx,
            );
            if !matches!(model::block(&self.env.doc), LayoutNode::Terminal { .. }) {
                return;
            }
        } else {
            let id = self.env.active().to_owned();
            self.change(
                Action::Replace(LayoutNode::Terminal {
                    block_id: id,
                    profile_id: profile_id.clone(),
                    restore_directory: None,
                }),
                cx,
            );
        }
        let target = match profile_id {
            Some(profile_id) => Target::Ssh {
                profile_id,
                auth,
                directory: None,
            },
            None => Target::local(),
        };
        self.reconnect(target, cx);
    }
}
