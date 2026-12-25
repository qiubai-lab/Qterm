//! Connection Manager popovers, context menus, duplicate, and drag-to-group actions.
use super::manager::{ConnectionEditor, UNGROUPED_KEY, duplicate_profile_name, profile_to_input};
use crate::{dialogs::Dialog, popover::Popover, workbench::Workbench};
use gpui::Context;
use qterm_core::domain::profile::{AuthPreference as Auth, ConnectionProfile};
use qterm_protocol::sessions::ForgetHostKeyDto;
use qterm_runtime::account::profiles::{Edit, Group};
use std::rc::Rc;

impl Workbench {
    pub(crate) fn move_inline_profile_to_group(
        &mut self,
        profile_id: String,
        target_group: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(ed) = self
            .dialogs
            .last()
            .and_then(|d| d.connection_editor.as_ref())
        else {
            return;
        };
        let Some(profile) = ed
            .directory
            .profiles
            .iter()
            .find(|p| p.id().as_str() == profile_id)
            .cloned()
        else {
            return;
        };
        if profile.group_id().map(|g| g.as_str()) == target_group.as_deref() {
            return;
        }
        let instance = ed.instance;
        let dest_name = target_group
            .as_deref()
            .and_then(|id| ed.directory.groups.iter().find(|g| g.id == id))
            .map_or_else(|| "未分组".to_owned(), |g| g.name.clone());
        let profile_name = profile.name().to_owned();
        let input = profile_to_input(&profile, target_group.clone());
        self.account_result(
            cx,
            move |a| a.directory(Edit::Save(Some(profile_id), input)),
            move |v, result, cx| match result {
                Ok(directory) => {
                    v.env.profiles = directory.profiles.clone();
                    if let Some(d) = v.dialogs.last_mut()
                        && let Some(ed) = d.connection_editor.as_mut()
                        && ed.instance == instance
                    {
                        let selected = ed.editing_id.clone();
                        let mut collapsed = ed.collapsed.clone();
                        collapsed.remove(target_group.as_deref().unwrap_or(UNGROUPED_KEY));
                        let tab = ed.tab;
                        *ed = ConnectionEditor::open(Rc::new(directory), selected.as_deref());
                        ed.collapsed = collapsed;
                        ed.tab = tab;
                    }
                    v.notice = Some(format!("已将“{profile_name}”移到{dest_name}"));
                    cx.notify();
                }
                Err(err) => v.message(err, cx),
            },
        );
    }

    pub(crate) fn duplicate_inline_profile(
        &mut self,
        profile: ConnectionProfile,
        cx: &mut Context<Self>,
    ) {
        let Some(ed) = self
            .dialogs
            .last()
            .and_then(|d| d.connection_editor.as_ref())
        else {
            return;
        };
        let instance = ed.instance;
        let new_name = duplicate_profile_name(profile.name(), &ed.directory.profiles);
        let original_name = profile.name().to_owned();
        let previous = ed.directory.clone();
        let mut input =
            profile_to_input(&profile, profile.group_id().map(|g| g.as_str().to_owned()));
        input.name = new_name.clone();
        self.account_result(
            cx,
            move |a| a.directory(Edit::Save(None, input)),
            move |v, result, cx| match result {
                Ok(directory) => {
                    v.env.profiles = directory.profiles.clone();
                    let created_id = directory
                        .profiles
                        .iter()
                        .find(|p| !previous.profiles.iter().any(|old| old.id() == p.id()))
                        .map(|p| p.id().as_str().to_owned());
                    if let Some(d) = v.dialogs.last_mut()
                        && let Some(ed) = d.connection_editor.as_mut()
                        && ed.instance == instance
                    {
                        let collapsed = ed.collapsed.clone();
                        *ed = ConnectionEditor::open(Rc::new(directory), created_id.as_deref());
                        ed.collapsed = collapsed;
                        if let Some(id) = created_id.as_deref()
                            && let Some(p) =
                                ed.directory.profiles.iter().find(|p| p.id().as_str() == id)
                        {
                            let key = p
                                .group_id()
                                .map(|g| g.as_str().to_owned())
                                .unwrap_or_else(|| UNGROUPED_KEY.to_owned());
                            ed.collapsed.remove(&key);
                        }
                    }
                    v.notice = Some(format!("已复制“{original_name}”为“{new_name}”"));
                    cx.notify();
                }
                Err(err) => v.message(err, cx),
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
        let mut menu = Popover::new(self.last_pointer)
            .title("选择分组")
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

    pub(crate) fn pick_inline_auth_mode(&mut self, cx: &mut Context<Self>) {
        let remote = self.env.remote.is_some();
        let mut menu = Popover::new(self.last_pointer)
            .title("选择认证方式")
            .width(240.);
        for (mode, icon_name, label) in [
            (Auth::Password, "lock", "密码凭证"),
            (Auth::PrivateKey, "key", "私钥凭证"),
            (Auth::SshAgent, "server", "SSH Agent（推荐）"),
            (Auth::Manual, "terminal", "手动选择"),
        ] {
            if remote && mode == Auth::SshAgent {
                continue;
            }
            menu = menu.item(icon_name, label, move |v, _, cx| {
                if let Some(ed) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.connection_editor.as_mut())
                {
                    ed.mode = mode;
                    if matches!(mode, Auth::Manual | Auth::SshAgent) {
                        ed.credential_id = None;
                    }
                    cx.notify();
                }
            });
        }
        self.open_popover(menu, cx);
    }

    pub(crate) fn pick_inline_credential(&mut self, cx: &mut Context<Self>) {
        let Some((mode, credentials)) = self
            .dialogs
            .last()
            .and_then(|d| d.connection_editor.as_ref())
            .map(|ed| (ed.mode, ed.directory.credentials.clone()))
        else {
            return;
        };
        let Some(items) = credentials else {
            self.credentials(cx);
            return;
        };
        let mut menu = Popover::new(self.last_pointer)
            .title("选择引用凭证")
            .width(260.)
            .item("close", "未选择凭证", |v, _, cx| {
                if let Some(ed) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.connection_editor.as_mut())
                {
                    ed.credential_id = None;
                    cx.notify();
                }
            });
        for c in items.into_iter().filter(|c| c.mode == mode) {
            let cid = c.id.clone();
            menu = menu.item("key", c.name, move |v, _, cx| {
                if let Some(ed) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.connection_editor.as_mut())
                {
                    ed.credential_id = Some(cid);
                    cx.notify();
                }
            });
        }
        self.open_popover(menu, cx);
    }

    pub(crate) fn pick_inline_jump(&mut self, row_index: usize, cx: &mut Context<Self>) {
        let remote = self.env.remote.is_some();
        let Some(candidates) = self
            .dialogs
            .last()
            .and_then(|d| d.connection_editor.as_ref())
            .map(|ed| {
                ed.jump_candidates_for(row_index, remote)
                    .into_iter()
                    .filter(|(_, check)| check.is_ok())
                    .map(|(p, _)| {
                        (
                            p.id().clone(),
                            format!(
                                "{}  ·  {}@{}:{}",
                                p.name(),
                                p.username(),
                                p.host(),
                                p.port()
                            ),
                        )
                    })
                    .collect::<Vec<_>>()
            })
        else {
            return;
        };
        let mut menu = Popover::new(self.last_pointer)
            .title(format!("选择跃点 {}", row_index + 1))
            .width(300.)
            .item(
                "computer",
                "直接连接（不使用中间节点）",
                move |v, _, cx| {
                    if let Some(ed) = v
                        .dialogs
                        .last_mut()
                        .and_then(|d| d.connection_editor.as_mut())
                    {
                        ed.jump_rows.truncate(row_index + 1);
                        if let Some(slot) = ed.jump_rows.get_mut(row_index) {
                            *slot = None;
                        }
                        cx.notify();
                    }
                },
            );
        for (pid, label) in candidates {
            menu = menu.item("server", label, move |v, _, cx| {
                if let Some(ed) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.connection_editor.as_mut())
                    && let Some(slot) = ed.jump_rows.get_mut(row_index)
                {
                    *slot = Some(pid);
                    cx.notify();
                }
            });
        }
        self.open_popover(menu, cx);
    }

    pub(crate) fn show_group_context_menu(&mut self, group: Group, cx: &mut Context<Self>) {
        let g_new = group.id.clone();
        let g_rename = group.clone();
        let g_del = group.clone();
        let menu = Popover::new(self.last_pointer)
            .width(180.)
            .item("plus", "在此分组新建连接", move |v, _, cx| {
                if let Some(d) = v.dialogs.last_mut()
                    && let Some(ed) = d.connection_editor.as_mut()
                {
                    ed.reset_new(Some(g_new));
                    d.error = None;
                }
                v.marked.abandon();
                cx.notify();
            })
            .item("edit", "重命名分组", move |v, _, cx| {
                v.group_form(Some(g_rename), cx)
            })
            .item("trash", "删除分组", move |v, _, cx| {
                let id = g_del.id.clone();
                v.show(
                    Dialog::new("删除分组？")
                        .subtitle(g_del.name)
                        .description("该分组内的连接不会被删除，而会自动移到“未分组”。")
                        .footer()
                        .action("close", "取消", |_, _, _, _| {})
                        .danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                            v.close_top_dialog(cx);
                            v.edit_directory(Edit::RemoveGroup(id), cx);
                        }),
                    cx,
                );
            })
            .divider()
            .danger();
        self.open_popover(menu, cx);
    }

    pub(crate) fn show_profile_context_menu(
        &mut self,
        profile: ConnectionProfile,
        cx: &mut Context<Self>,
    ) {
        let p_edit = profile.clone();
        let p_dup = profile.clone();
        let p_key = profile.clone();
        let p_del = profile.clone();
        let menu = Popover::new(self.last_pointer)
            .width(180.)
            .item("edit", "编辑连接", move |v, _, cx| {
                if let Some(d) = v.dialogs.last_mut()
                    && let Some(ed) = d.connection_editor.as_mut()
                {
                    ed.load_profile(&p_edit);
                    d.error = None;
                }
                v.marked.abandon();
                cx.notify();
            })
            .item("copy", "复制连接", move |v, _, cx| {
                v.duplicate_inline_profile(p_dup, cx)
            })
            .item("key", "移除主机信任", move |v, _, cx| {
                let host = p_key.host().to_owned();
                let port = u32::from(p_key.port());
                v.show(
                    Dialog::new("移除主机信任")
                        .subtitle(format!("{host}:{port}"))
                        .description("移除后下次连接将重新核对主机指纹。")
                        .field("当前保存的指纹（SHA256）", "")
                        .footer()
                        .action("close", "取消", |_, _, _, _| {})
                        .danger_filled_action("trash", "移除指纹", move |v, f, _, cx| {
                            let dto = ForgetHostKeyDto {
                                host,
                                port,
                                trusted_fingerprint: f[0].take(),
                            };
                            v.close_top_dialog(cx);
                            v.edit_directory(Edit::Forget(dto), cx);
                        }),
                    cx,
                );
            })
            .item("trash", "删除连接", move |v, _, cx| {
                let id = p_del.id().as_str().to_owned();
                let name = p_del.name().to_owned();
                v.show(
                    Dialog::new("删除连接？")
                        .subtitle(name)
                        .description("删除后将同时移除此连接及其关联的网络转发规则；共享凭证保持不变。此操作无法撤销。")
                        .footer()
                        .action("close", "取消", |_, _, _, _| {})
                        .danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                            v.close_top_dialog(cx);
                            v.edit_directory(Edit::Remove(id), cx);
                        }),
                    cx,
                );
            })
            .divider()
            .danger();
        self.open_popover(menu, cx);
    }
}
