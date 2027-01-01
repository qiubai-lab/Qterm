//! Saved Qterm Server management actions backing the `ServerManager` dialog.
use super::manager::ServerManager;
use crate::{dialogs::Dialog, workbench::Workbench};
use gpui::Context;
use qterm_runtime::servers::{Change, Entry};

impl Workbench {
    // The menu and manager load the book before connecting. Key by canonical
    // origin so switching environments or reordering recent entries is harmless.
    pub(super) fn sync_server_colors(&mut self, entries: &[Entry]) {
        self.server_icon_colors = entries
            .iter()
            .filter_map(|e| e.icon_color.map(|color| (e.origin.clone(), color)))
            .collect();
        self.server_names = entries
            .iter()
            .filter_map(|e| {
                let name = e.name.trim();
                (!name.is_empty()).then(|| (e.origin.clone(), name.to_owned()))
            })
            .collect();
    }

    pub(crate) fn server_icon_color(&self, origin: &str) -> Option<u32> {
        self.server_icon_colors
            .get(origin)
            .map(|&c| self.theme().server_icon(c))
    }

    pub(crate) fn env_display_name(&self, env: &crate::workbench::Environment) -> String {
        match &env.remote {
            Some(remote) => {
                let origin = remote.client.origin();
                self.server_names.get(&origin).cloned().unwrap_or(origin)
            }
            None => env.title(),
        }
    }

    pub(super) fn device_unlocked(&self) -> bool {
        std::iter::once(&self.env)
            .chain(&self.parked)
            .any(|e| e.remote.is_none() && !e.locked)
    }

    pub(crate) fn open_server_manager(
        &mut self,
        initial_new: bool,
        preferred_origin: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !self.device_unlocked() {
            return self.message("请先解锁本机工作区", cx);
        }
        self.io(
            cx,
            |host| host.saved_servers(),
            move |v, entries, cx| {
                if !v.device_unlocked() {
                    return;
                }
                v.sync_server_colors(&entries);
                let mgr = ServerManager::open(entries, initial_new, preferred_origin.as_deref());
                if let Some(existing) = v
                    .dialogs
                    .iter_mut()
                    .rev()
                    .find(|d| d.server_manager.is_some())
                {
                    existing.error = None;
                    existing.server_manager = Some(mgr);
                    cx.notify();
                } else {
                    v.show(Dialog::new("服务器管理").server_manager(mgr), cx);
                }
            },
        );
    }

    pub(crate) fn submit_server_manager(&mut self, connect: bool, cx: &mut Context<Self>) {
        if !self.device_unlocked() {
            return self.message("请先解锁本机工作区", cx);
        }
        let prepared = {
            let Some(m) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.server_manager.as_mut())
            else {
                return;
            };
            if m.busy {
                return;
            }
            let previous = m.selected_entry().cloned();
            match Entry::with_icon_color(
                m.name_field.value(),
                m.endpoint_field.value(),
                m.icon_color,
            ) {
                Ok(entry) => {
                    m.busy = true;
                    m.status = None;
                    Ok((previous, entry))
                }
                Err(err) => {
                    m.status = Some((err, true));
                    Err(())
                }
            }
        };
        let Ok((previous, entry)) = prepared else {
            cx.notify();
            return;
        };
        cx.notify();

        let target_origin = entry.origin.clone();
        // If unchanged and already saved, skip write and connect directly when requested.
        if connect && previous.as_ref() == Some(&entry) {
            self.finish_server_connect(target_origin, cx);
            return;
        }
        let old_origin = previous
            .as_ref()
            .filter(|e| e.origin != target_origin)
            .map(|e| e.origin.clone());
        let change = Change::Save { previous, entry };
        self.io(
            cx,
            move |host| Ok(host.change_server(change)),
            move |v, result, cx| match result {
                Ok(entries) => {
                    if let Some(old) = old_origin {
                        v.remove_remote_tabs(&old, cx);
                        v.forget_device(old, cx);
                    }
                    v.sync_server_colors(&entries);
                    if connect {
                        v.finish_server_connect(target_origin, cx);
                    } else if let Some(d) = v.dialogs.last_mut()
                        && let Some(m) = d.server_manager.as_mut()
                    {
                        let mut next = ServerManager::open(entries, false, Some(&target_origin));
                        next.status = Some(("服务器配置已保存".to_owned(), false));
                        *m = next;
                        d.error = None;
                        cx.notify();
                    }
                }
                Err(error) => {
                    if let Some(d) = v.dialogs.last_mut()
                        && let Some(m) = d.server_manager.as_mut()
                    {
                        m.busy = false;
                        m.status = Some((error, true));
                    }
                    cx.notify();
                }
            },
        );
    }

    fn finish_server_connect(&mut self, origin: String, cx: &mut Context<Self>) {
        if let Some(env_id) = std::iter::once(&self.env)
            .chain(&self.parked)
            .find(|e| {
                e.remote
                    .as_ref()
                    .is_some_and(|r| r.client.origin() == origin)
            })
            .map(|e| e.id)
        {
            self.close_top_dialog(cx);
            self.switch(env_id, cx);
            return;
        }
        self.close_top_dialog(cx);
        self.connect_saved_server(origin, cx);
    }

    pub(crate) fn confirm_delete_server_entry(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self
            .dialogs
            .last()
            .and_then(|d| d.server_manager.as_ref())
            .and_then(|m| m.selected_entry().cloned())
        else {
            return;
        };
        if self.server_origin_connected(&entry.origin) {
            return;
        }
        let name = entry.name.clone();
        self.show(
            Dialog::new("删除服务器记录")
                .subtitle(name)
                .description("将删除本机保存的服务器地址和设备授权，服务器上的配置和任务会保留。")
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .danger_filled_action("trash", "删除记录", move |v, _, _, cx| {
                    let target = entry.clone();
                    v.io(
                        cx,
                        move |host| host.change_server(Change::Delete(target)),
                        move |v, entries, cx| {
                            v.remove_remote_tabs(&entry.origin, cx);
                            v.forget_device(entry.origin, cx);
                            v.sync_server_colors(&entries);
                            if let Some(d) = v.dialogs.last_mut()
                                && let Some(m) = d.server_manager.as_mut()
                            {
                                let mut next = ServerManager::open(entries, false, None);
                                next.status = Some(("已删除服务器记录".to_owned(), false));
                                *m = next;
                                d.error = None;
                            }
                            cx.notify();
                        },
                    );
                }),
            cx,
        );
    }
}
