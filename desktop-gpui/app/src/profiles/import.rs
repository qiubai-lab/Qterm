use super::{Dialog, Workbench};
use gpui::Context;
use qterm_core::application::ssh_config_import::{ImportIdentityStatus, SshConfigImportItem};
use qterm_runtime::account::import::Preview;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc, sync::Arc};
use zeroize::Zeroizing;

#[derive(Default)]
struct Selection {
    index: Option<u32>,
    phrase: Option<Zeroizing<String>>,
}
#[derive(Clone)]
struct Batch {
    preview: Arc<Preview>,
    selections: Rc<RefCell<BTreeMap<String, Selection>>>,
}

impl Workbench {
    pub(super) fn choose_ssh_config(&mut self, cx: &mut Context<Self>) {
        if self.env.remote.is_some() {
            return;
        }
        self.pick_paths(false, false, cx, |v, mut paths, cx| {
            let file = paths.remove(0);
            v.io(
                cx,
                move |h| Preview::open(&h, file),
                |v, preview, cx| {
                    v.import_menu(
                        Batch {
                            preview: Arc::new(preview),
                            selections: Default::default(),
                        },
                        cx,
                    );
                },
            )
        })
    }
    fn import_menu(&mut self, batch: Batch, cx: &mut Context<Self>) {
        let source = &batch.preview;
        let selected = batch.selections.borrow().len();
        let all = batch.clone();
        let summary = format!(
            "可选 {} / {}，已选 {selected}。批量选择只导入连接信息，私钥需要逐项指定。{}",
            source.rows.len().saturating_sub(source.disabled.len()),
            source.rows.len(),
            source
                .warnings
                .iter()
                .take(3)
                .map(|w| format!("\n{w}"))
                .collect::<String>()
        );
        let mut menu = Dialog::new("预览 SSH Config").description(summary);
        if selected > 0 {
            let commit = batch.clone();
            menu = menu.action(
                "save",
                format!("导入 {selected} 个连接"),
                move |v, _, _, cx| v.import_selected(commit, cx),
            );
        }
        menu = menu.action(
            "check",
            "全选并使用手动认证",
            move |v, _, _, cx| {
                let mut rows = all.selections.borrow_mut();
                rows.clear();
                for p in &all.preview.rows {
                    if !all.preview.disabled.contains(&p.alias) {
                        rows.insert(p.alias.clone(), Selection::default());
                    }
                }
                drop(rows);
                v.import_menu(all, cx)
            },
        );
        for (index, p) in source.rows.iter().enumerate() {
            let tag = if source.disabled.contains(&p.alias) {
                "已导入或信息不完整"
            } else if let Some(s) = batch.selections.borrow().get(&p.alias) {
                if s.index.is_some() {
                    "已选 · 私钥"
                } else {
                    "已选"
                }
            } else {
                "选择"
            };
            let row = batch.clone();
            menu = menu.action(
                if tag.starts_with("已选") {
                    "checkCircle"
                } else {
                    "connect"
                },
                format!(
                    "{}   {}@{}:{}    {tag}",
                    p.alias, p.username, p.host, p.port
                ),
                move |v, _, _, cx| v.import_identity(row, index, cx),
            )
        }
        self.show(menu.cancel(|v, _, _, cx| v.manage_profiles(cx)), cx)
    }
    fn import_identity(&mut self, batch: Batch, index: usize, cx: &mut Context<Self>) {
        let p = &batch.preview.rows[index];
        let disabled = batch.preview.disabled.contains(&p.alias);
        let mut menu = Dialog::new(&p.alias).description(format!(
            "{}@{}:{}\n{}",
            p.username,
            p.host,
            p.port,
            p.warnings.join("\n")
        ));
        if disabled {
            menu = menu.action("back", "返回预览", {
                let b = batch.clone();
                move |v, _, _, cx| v.import_menu(b, cx)
            });
        } else {
            let manual = batch.clone();
            let alias = p.alias.clone();
            menu = menu.action("connect", "选择 · 手动认证", move |v, _, _, cx| {
                manual
                    .selections
                    .borrow_mut()
                    .insert(alias, Selection::default());
                v.import_menu(manual, cx)
            });
            if batch.selections.borrow().contains_key(&p.alias) {
                let off = batch.clone();
                let alias = p.alias.clone();
                menu = menu.action("close", "取消选择", move |v, _, _, cx| {
                    off.selections.borrow_mut().remove(&alias);
                    v.import_menu(off, cx)
                })
            }
            for key in &p.identity_files {
                if key.status != ImportIdentityStatus::Available {
                    continue;
                }
                let id = key.index as u32;
                let path = key.path.display().to_string();
                let b = batch.clone();
                let alias = p.alias.clone();
                menu = menu.action(
                    "key",
                    format!("使用私钥 · {}", key.file_name),
                    move |v, _, _, cx| {
                        let back = b.clone();
                        v.show(
                            Dialog::new("导入私钥到本机凭证库")
                                .description(path)
                                .secret("私钥口令（可选）")
                                .footer()
                                .action("close", "取消", {
                                    let back = back.clone();
                                    move |v, _, _, cx| v.import_identity(back, index, cx)
                                })
                                .primary_action("check", "使用该私钥", move |v, f, _, cx| {
                                    let phrase = (!f[0].value().is_empty())
                                        .then(|| Zeroizing::new(f[0].take()));
                                    b.selections.borrow_mut().insert(
                                        alias,
                                        Selection {
                                            index: Some(id),
                                            phrase,
                                        },
                                    );
                                    v.import_menu(b, cx)
                                })
                                .cancel(move |v, _, _, cx| v.import_identity(back, index, cx)),
                            cx,
                        )
                    },
                )
            }
        }
        self.show(menu.cancel(move |v, _, _, cx| v.import_menu(batch, cx)), cx)
    }
    fn import_selected(&mut self, batch: Batch, cx: &mut Context<Self>) {
        if self.env.remote.is_some() {
            return;
        }
        let preview = batch.preview;
        let items = std::mem::take(&mut *batch.selections.borrow_mut());
        self.io(
            cx,
            move |h| {
                let items = items
                    .into_iter()
                    .map(|(alias, key)| SshConfigImportItem {
                        alias,
                        identity_file_index: key.index,
                        passphrase: key.phrase.map(|mut p| std::mem::take(&mut *p)),
                    })
                    .collect();
                let result = preview.commit(&h, items)?;
                Ok((result, h.profiles.list().map_err(|e| e.to_string())?))
            },
            |v, (result, list), cx| {
                v.env.profiles = list;
                v.show(
                    Dialog::new("导入完成")
                        .description(format!(
                            "{} 个连接 · 新增 {} 个私钥，复用 {} 个私钥",
                            result.imported,
                            result.imported_private_keys,
                            result.reused_private_keys
                        ))
                        .footer()
                        .action("close", "关闭", |_, _, _, _| {})
                        .primary_action("connect", "查看连接", |v, _, _, cx| v.connections(cx)),
                    cx,
                )
            },
        );
    }
}
