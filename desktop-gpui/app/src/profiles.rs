mod form;
mod import;
use crate::{dialogs::Dialog, workbench::Workbench};
use form::Draft;
use gpui::Context;
use qterm_protocol::sessions::ForgetHostKeyDto;
use qterm_runtime::account::profiles::{Directory, Edit, Group};
use std::rc::Rc;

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
        let mut menu = Dialog::new("管理 SSH 连接")
            .action("plus", "添加连接", move |v, _, _, cx| {
                v.profile_form(Draft::new(new, None), cx)
            })
            .action(
                "files",
                format!("管理分组  ·  {}", directory.groups.len()),
                move |v, _, _, cx| v.manage_groups(groups, cx),
            );
        if self.env.remote.is_none() {
            menu = menu.action("download", "导入 SSH Config", |v, _, _, cx| {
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
            let d = Draft::new(directory.clone(), Some(p));
            menu = menu.action(
                "edit",
                format!(
                    "{group}  /  {}    {}@{}:{}",
                    p.name(),
                    p.username(),
                    p.host(),
                    p.port()
                ),
                move |v, _, _, cx| v.profile_actions(d, cx),
            );
        }
        self.show(menu.cancel(|v, _, _, cx| v.connections(cx)), cx)
    }
    fn profile_actions(&mut self, d: Draft, cx: &mut Context<Self>) {
        let Some(id) = d.id.clone() else { return };
        let name = d.name.clone();
        let host = d.host.clone();
        let port = d.port.parse().unwrap_or_default();
        self.show(Dialog::new(&name)
            .description(format!("{}@{}:{}    {}",d.user,host,port,d.route_label()))
            .action("edit","编辑连接",move|v,_,_,cx|v.profile_form(d,cx))
            .action("key","移除已信任的主机密钥",move|v,_,_,cx|{
                v.show(Dialog::new("移除主机信任")
                    .description(format!("请从可信渠道核对 {host}:{port} 的身份。移除后下次连接需重新验证。"))
                    .field("当前保存的指纹（SHA256）","")
                    .action("close","取消",|_,_,_,_|{})
                    .action("trash","移除该指纹",move|v,f,_,cx|{
                        let dto=ForgetHostKeyDto{host,port,trusted_fingerprint:f[0].take()};
                        v.edit_directory(Edit::Forget(dto),cx)
                    }),cx)
            })
            .action("trash","删除连接",move|v,_,_,cx|{
                v.show(Dialog::new(format!("删除连接「{name}」？"))
                    .description("此连接的转发规则也会删除。已保存的凭证将保留。")
                    .action("close","取消",|_,_,_,_|{})
                    .action("trash","确认删除",move|v,_,_,cx|v.edit_directory(Edit::Remove(id),cx)),cx)
            })
            .cancel(|v,_,_,cx|v.manage_profiles(cx)),cx)
    }
    fn manage_groups(&mut self, d: Rc<Directory>, cx: &mut Context<Self>) {
        let mut menu = Dialog::new("连接分组")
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
            .action("save", "保存", move |v, f, _, cx| {
                v.edit_directory(Edit::SaveGroup(id, f[0].take()), cx)
            });
        if let Some(group) = group {
            form = form.action("trash", "删除分组", move |v, _, _, cx| {
                v.show(
                    Dialog::new(format!("删除分组「{}」？", group.name))
                        .description("该分组的连接会移至未分组。")
                        .action("close", "取消", |_, _, _, _| {})
                        .action("trash", "删除分组", move |v, _, _, cx| {
                            v.edit_directory(Edit::RemoveGroup(group.id), cx)
                        }),
                    cx,
                )
            });
        }
        self.show(form.cancel(|v, _, _, cx| v.manage_profiles(cx)), cx)
    }
}
