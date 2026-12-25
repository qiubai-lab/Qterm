use crate::{dialogs::Dialog, workbench::Workbench};
use gpui::Context;
use qterm_runtime::servers::{Change, Entry};

impl Workbench {
    fn device_unlocked(&self) -> bool {
        std::iter::once(&self.env)
            .chain(&self.parked)
            .any(|e| e.remote.is_none() && !e.locked)
    }

    pub(super) fn book(&mut self, cx: &mut Context<Self>) {
        if !self.device_unlocked() {
            return self.message("请先解锁本机工作区", cx);
        }
        self.io(
            cx,
            |host| host.saved_servers(),
            |v, entries, cx| v.saved_menu(entries, cx),
        )
    }

    fn saved_menu(&mut self, entries: Vec<Entry>, cx: &mut Context<Self>) {
        if !self.device_unlocked() {
            return;
        }
        let mut menu = Dialog::new("已保存的服务器")
            .description("仅在这台设备上保存名称和地址。选择后可以登录、修改或删除。")
            .action("plus", "添加服务器", |v, _, _, cx| {
                v.edit_entry(None, String::new(), String::new(), cx);
            });
        for entry in entries {
            let label = format!("{}  ·  {}", entry.name, entry.origin);
            menu = menu.action("server", label, move |v, _, _, cx| v.entry_menu(entry, cx));
        }
        self.show(menu, cx)
    }

    fn entry_menu(&mut self, entry: Entry, cx: &mut Context<Self>) {
        if !self.device_unlocked() {
            return;
        }
        let dialog = Dialog::new(entry.name.clone()).description(entry.origin.clone());
        if let Some(env) = std::iter::once(&self.env).chain(&self.parked).find(|e| {
            e.remote
                .as_ref()
                .is_some_and(|r| r.client.origin() == entry.origin)
        }) {
            let id = env.id;
            return self.show(
                dialog.action("server", "切换到服务环境", move |v, _, _, cx| {
                    v.switch(id, cx)
                }),
                cx,
            );
        }
        let address = entry.origin.clone();
        let old = entry.clone();
        self.show(
            dialog
                .action("connect", "登录", move |v, _, _, cx| {
                    v.login_form(address, cx)
                })
                .action("edit", "修改名称或地址", move |v, _, _, cx| {
                    v.edit_entry(Some(old.clone()), old.name, old.origin, cx)
                })
                .action("trash", "删除记录", move |v, _, _, cx| {
                    v.show(
                        Dialog::new("删除这条服务器记录？")
                            .description(format!(
                                "仅删除本机保存的 {}，服务器上的数据和任务不受影响。",
                                entry.origin
                            ))
                            .action("back", "取消", |v, _, _, cx| v.book(cx))
                            .action("trash", "确认删除", move |v, _, _, cx| {
                                v.io(
                                    cx,
                                    move |host| host.change_server(Change::Delete(entry)),
                                    |v, list, cx| v.saved_menu(list, cx),
                                )
                            }),
                        cx,
                    )
                }),
            cx,
        )
    }

    fn edit_entry(
        &mut self,
        previous: Option<Entry>,
        name: String,
        address: String,
        cx: &mut Context<Self>,
    ) {
        self.show(
            Dialog::new(if previous.is_some() {
                "编辑服务器"
            } else {
                "添加服务器"
            })
            .description("输入完整的 HTTP 或 HTTPS 地址。保存地址不会发起连接。")
            .field("名称", name)
            .field("服务器地址", address)
            .action("save", "保存", move |v, fields, _, cx| {
                let name = fields[0].take();
                let address = fields[1].take();
                let entry = match Entry::new(&name, &address) {
                    Ok(entry) => entry,
                    Err(error) => {
                        v.edit_entry(previous, name, address, cx);
                        return v.message(error, cx);
                    }
                };
                let change = Change::Save {
                    previous: previous.clone(),
                    entry,
                };
                v.io(
                    cx,
                    move |host| Ok(host.change_server(change)),
                    move |v, result, cx| match result {
                        Ok(entries) => v.saved_menu(entries, cx),
                        Err(error) => {
                            v.edit_entry(previous, name, address, cx);
                            v.message(error, cx)
                        }
                    },
                )
            }),
            cx,
        )
    }
}
