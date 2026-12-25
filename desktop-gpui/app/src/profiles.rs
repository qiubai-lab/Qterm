mod actions;
mod import;
mod jump_tab;
pub mod manager;
mod manager_tabs;
mod manager_view;
mod sidebar;
use crate::{dialogs::Dialog, workbench::Workbench};
use gpui::Context;
use manager::ConnectionEditor;
use qterm_runtime::account::profiles::{Directory, Edit, Group};
use std::rc::Rc;

impl Workbench {
    pub fn add_profile(&mut self, cx: &mut Context<Self>) {
        self.account(
            cx,
            |a| a.directory(Edit::Load),
            |v, d, cx| {
                v.env.profiles = d.profiles.clone();
                v.show(
                    Dialog::new("连接管理")
                        .connection_editor(ConnectionEditor::open_new(Rc::new(d))),
                    cx,
                );
            },
        )
    }

    pub fn manage_profiles(&mut self, cx: &mut Context<Self>) {
        self.edit_directory(Edit::Load, cx)
    }

    pub(crate) fn edit_directory(&mut self, edit: Edit, cx: &mut Context<Self>) {
        self.account(
            cx,
            move |a| a.directory(edit),
            |v, d, cx| v.directory_menu(d, cx),
        )
    }

    fn directory_menu(&mut self, d: Directory, cx: &mut Context<Self>) {
        self.env.profiles = d.profiles.clone();
        self.show(
            Dialog::new("连接管理").connection_editor(ConnectionEditor::open(Rc::new(d), None)),
            cx,
        );
    }

    pub(crate) fn group_form(&mut self, group: Option<Group>, cx: &mut Context<Self>) {
        let id = group.as_ref().map(|g| g.id.clone());
        let mut form = Dialog::new(if group.is_some() {
            "编辑分组"
        } else {
            "新建分组"
        })
        .subtitle("分组仅用于整理连接列表，删除分组不会删除其中的连接。")
        .field("分组名称", group.as_ref().map_or("", |g| g.name.as_str()))
        .footer()
        .danger_action("close", "取消", |_, _, _, _| {})
        .primary_action("save", "保存分组", move |v, f, _, cx| {
            v.close_top_dialog(cx);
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
                            v.close_top_dialog(cx);
                            v.edit_directory(Edit::RemoveGroup(group.id), cx)
                        }),
                    cx,
                )
            });
        }
        self.show(form, cx)
    }
}
