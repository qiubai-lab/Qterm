use crate::{
    dialogs::Dialog,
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
        let mut dialog =
            Dialog::new(name.clone()).action("edit", "重命名", move |v, _, _, cx| {
                v.show(
                    Dialog::new("重命名工作区").field("名称", name).action(
                        "check",
                        "保存",
                        move |v, f, _, cx| v.change(Action::Rename(rename, f[0].take()), cx),
                    ),
                    cx,
                )
            });
        if self.env.doc.workspaces.len() > 1 {
            let current = id.clone();
            dialog = dialog.action("close", "关闭此工作区", move |v, _, _, cx| {
                v.confirm_tab_close(Action::CloseTab(current), 1, cx);
            });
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
                dialog = dialog.action("workspace", label, move |v, _, _, cx| {
                    let count = tabs.len();
                    v.confirm_tab_close(Action::CloseTabs { anchor, tabs }, count, cx);
                });
            }
        }
        self.show(dialog, cx);
    }

    pub fn confirm_tab_close(&mut self, action: Action, count: usize, cx: &mut Context<Self>) {
        self.show(
            Dialog::new(format!("关闭 {count} 个工作区？"))
                .description("其中的终端会话将结束，正在运行的命令可能中断。")
                .action("close", "取消", |_, _, _, _| {})
                .action("check", "继续关闭", move |v, _, _, cx| {
                    v.change(action, cx)
                }),
            cx,
        );
    }

    pub fn connections(&mut self, cx: &mut Context<Self>) {
        let mut menu = Dialog::new("选择终端连接")
            .action(
                "computer",
                if self.env.remote.is_some() {
                    "服务器终端"
                } else {
                    "本地终端"
                },
                |v, _, _, cx| v.choose_target(None, None, cx),
            )
            .action("plus", "添加 SSH 连接", |v, _, _, cx| v.add_profile(cx))
            .action("settings", "管理连接与分组", |v, _, _, cx| {
                v.manage_profiles(cx)
            });
        for profile in &self.env.profiles {
            let id = profile.id().as_str().to_owned();
            menu = menu.action(
                "connect",
                format!(
                    "{}    {}@{}:{}",
                    profile.name(),
                    profile.username(),
                    profile.host(),
                    profile.port()
                ),
                move |v, _, _, cx| {
                    v.with_auth(Some(id), cx, |v, profile, auth, cx| {
                        v.choose_target(profile, auth, cx)
                    });
                },
            );
        }
        self.show(menu, cx);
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
                .description(endpoint)
                .secret("本次连接密码")
                .action("connect", "连接", move |v, f, _, cx| {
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
