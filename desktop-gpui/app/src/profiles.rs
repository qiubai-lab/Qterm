mod form;
mod import;
use crate::{
    dialogs::{
        Dialog,
        manager::{Manager, ManagerItem},
    },
    ui::ButtonTone,
    workbench::Workbench,
};
use form::Draft;
use gpui::Context;
use qterm_core::domain::profile::AuthPreference;
use qterm_protocol::sessions::ForgetHostKeyDto;
use qterm_runtime::account::profiles::{Directory, Edit, Group};
use std::rc::Rc;

fn auth_label(pref: AuthPreference) -> &'static str {
    match pref {
        AuthPreference::Manual => "手动输入密码",
        AuthPreference::Password => "已存密码凭证",
        AuthPreference::PrivateKey => "已存私钥凭证",
        AuthPreference::SshAgent => "系统 SSH Agent",
    }
}

impl Workbench {
    pub fn add_profile(&mut self, cx: &mut Context<Self>) {
        self.account(
            cx,
            |a| a.directory(Edit::Load),
            |v, d, cx| {
                v.env.profiles = d.profiles.clone();
                v.profile_form(Draft::new(Rc::new(d), None), cx)
            },
        )
    }
    pub fn manage_profiles(&mut self, cx: &mut Context<Self>) {
        self.edit_directory(Edit::Load, cx)
    }
    fn edit_directory(&mut self, edit: Edit, cx: &mut Context<Self>) {
        self.account(
            cx,
            move |a| a.directory(edit),
            |v, d, cx| v.directory_menu(d, cx),
        )
    }
    fn directory_menu(&mut self, d: Directory, cx: &mut Context<Self>) {
        self.env.profiles = d.profiles.clone();
        let directory = Rc::new(d);
        let new = directory.clone();
        let groups = directory.clone();
        let mut manager = Manager::new(
            "尚无 SSH 连接配置",
            "点击左上角「新建连接」添加主机，或导入 ~/.ssh/config。连接管理仅维护配置，不会影响当前工作区会话。",
        )
        .toolbar_button("plus", "新建连接", ButtonTone::Primary, move |v, _, _, cx| {
            v.profile_form(Draft::new(new, None), cx)
        })
        .toolbar_button(
            "files",
            format!("分组 ({})", directory.groups.len()),
            ButtonTone::Default,
            move |v, _, _, cx| v.manage_groups(groups, cx),
        );
        if self.env.remote.is_none() {
            manager =
                manager.toolbar_button("download", "导入", ButtonTone::Default, |v, _, _, cx| {
                    v.choose_ssh_config(cx)
                });
        }

        let mut rows = directory
            .profiles
            .iter()
            .map(|p| {
                let group = p
                    .group_id()
                    .and_then(|id| directory.groups.iter().find(|g| g.id == id.as_str()))
                    .map_or("未分组", |g| &g.name);
                (group, p)
            })
            .collect::<Vec<_>>();
        rows.sort_by_key(|(group, p)| (*group, p.name()));

        for (group, p) in rows {
            let draft = Draft::new(directory.clone(), Some(p));
            let id = p.id().as_str().to_owned();
            let name = p.name().to_owned();
            let host = p.host().to_owned();
            let port = p.port();
            let endpoint = format!("{}@{host}:{port}", p.username());
            let route = draft.route_label();
            let auth = auth_label(p.auth_preference());
            let item = ManagerItem::new("connect", name.clone())
                .group(group)
                .secondary(endpoint.clone())
                .detail_title(name.clone())
                .detail_subtitle("连接配置只用于维护元数据；切换或连接终端请使用面板左上角目标选择器。")
                .meta("目标地址", endpoint, true)
                .meta("所属分组", group, false)
                .meta("认证偏好", auth, false)
                .meta("跳板路径", route, false)
                .action("edit", "编辑连接", ButtonTone::Primary, move |v, _, _, cx| {
                    v.profile_form(draft, cx)
                })
                .action(
                    "key",
                    "移除主机密钥",
                    ButtonTone::Default,
                    move |v, _, _, cx| {
                        v.show(
                            Dialog::new("移除主机信任")
                                .subtitle(format!("{host}:{port}"))
                                .description("请从可信渠道核对主机身份。移除后下次连接需重新确认指纹。")
                                .field("当前保存的指纹（SHA256）", "")
                                .footer()
                                .danger_action("close", "取消", |_, _, _, _| {})
                                .danger_filled_action(
                                    "trash",
                                    "移除该指纹",
                                    move |v, f, _, cx| {
                                        let dto = ForgetHostKeyDto {
                                            host,
                                            port: u32::from(port),
                                            trusted_fingerprint: f[0].take(),
                                        };
                                        v.edit_directory(Edit::Forget(dto), cx)
                                    },
                                ),
                            cx,
                        )
                    },
                )
                .action("trash", "删除连接", ButtonTone::Danger, move |v, _, _, cx| {
                    v.show(
                        Dialog::new(format!("删除连接「{name}」？"))
                            .description("此连接的网络转发规则也会一并删除，已保存的凭证将保留。该操作不可撤销。")
                            .footer()
                            .danger_action("close", "取消", |_, _, _, _| {})
                            .danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                                v.edit_directory(Edit::Remove(id), cx)
                            }),
                        cx,
                    )
                });
            manager = manager.item(item);
        }

        self.show(
            Dialog::new("连接管理")
                .subtitle(format!(
                    "{} · 共 {} 个连接，{} 个分组",
                    self.env.title(),
                    directory.profiles.len(),
                    directory.groups.len()
                ))
                .status_pill(self.env.title(), self.env.remote.is_some())
                .manager(manager),
            cx,
        )
    }

    fn manage_groups(&mut self, d: Rc<Directory>, cx: &mut Context<Self>) {
        let mut menu = Dialog::new("连接分组")
            .subtitle("分组仅用于整理视图，删除分组不会删除其中的连接。")
            .action("plus", "新建分组", |v, _, _, cx| v.group_form(None, cx));
        for g in &d.groups {
            let count = d
                .profiles
                .iter()
                .filter(|p| p.group_id().is_some_and(|id| id.as_str() == g.id))
                .count();
            let group = g.clone();
            menu = menu.action(
                "files",
                format!("{}    {count} 个连接", g.name),
                move |v, _, _, cx| v.group_form(Some(group), cx),
            );
        }
        self.show(menu.cancel(|v, _, _, cx| v.manage_profiles(cx)), cx)
    }

    fn group_form(&mut self, group: Option<Group>, cx: &mut Context<Self>) {
        let id = group.as_ref().map(|g| g.id.clone());
        let mut form = Dialog::new("连接分组")
            .field("分组名称", group.as_ref().map_or("", |g| g.name.as_str()))
            .footer()
            .danger_action("close", "取消", |v, _, _, cx| v.manage_profiles(cx))
            .primary_action("save", "保存", move |v, f, _, cx| {
                v.edit_directory(Edit::SaveGroup(id, f[0].take()), cx)
            });
        if let Some(group) = group {
            form = form.danger_filled_action("trash", "删除分组", move |v, _, _, cx| {
                v.show(
                    Dialog::new(format!("删除分组「{}」？", group.name))
                        .description("该分组的连接将安全回到「未分组」。")
                        .footer()
                        .danger_action("close", "取消", |_, _, _, _| {})
                        .danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                            v.edit_directory(Edit::RemoveGroup(group.id), cx)
                        }),
                    cx,
                )
            });
        }
        self.show(form.cancel(|v, _, _, cx| v.manage_profiles(cx)), cx)
    }
}
