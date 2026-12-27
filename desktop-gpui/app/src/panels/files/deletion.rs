use super::{Dialog, Entry, Workbench, listed};
use gpui::Context;
use std::sync::Arc;

fn delete_dialog(directory: &str, entries: &[Entry]) -> Dialog {
    if let [entry] = entries {
        let (title, description) = if entry.is_symlink {
            (
                "删除链接？",
                "只会删除此链接，不会删除链接指向的目标。此操作无法撤销。",
            )
        } else if entry.is_directory {
            (
                "删除文件夹？",
                "文件夹及其中的全部内容将被永久删除，此操作无法撤销。",
            )
        } else {
            ("删除文件？", "文件将被永久删除，此操作无法撤销。")
        };
        return Dialog::new(title)
            .subtitle(entry.name.clone())
            .description(description);
    }

    let folders = entries
        .iter()
        .filter(|e| e.is_directory && !e.is_symlink)
        .count();
    let mut warning = if folders > 0 {
        format!("将永久删除所选项，包括其中 {folders} 个文件夹及其全部内容。")
    } else {
        "所选项将被永久删除。".to_owned()
    };
    if entries.iter().any(|e| e.is_symlink) {
        warning.push_str("删除链接不会删除其目标。");
    }
    warning.push_str("此操作无法撤销。");

    const PREVIEW: usize = 8;
    let mut names = entries
        .iter()
        .take(PREVIEW)
        .map(|e| e.name.replace(['\r', '\n'], "↵"))
        .collect::<Vec<_>>()
        .join("\n");
    if entries.len() > PREVIEW {
        names.push_str(&format!("\n… 另有 {} 项", entries.len() - PREVIEW));
    }
    Dialog::new(format!("删除所选的 {} 项？", entries.len()))
        .subtitle(directory)
        .description(warning)
        .detail_card(names)
}

impl Workbench {
    pub(super) fn confirm_file_delete(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(state) = self.env.tools.get(&id) else {
            return;
        };
        if state.running.is_some() {
            self.message("请等待当前文件操作完成", cx);
            return;
        }
        let files = &state.files;
        let Some(directory) = files.listing.clone() else {
            return;
        };
        // Keep exactly the visible entries shown in the confirmation, in display order.
        let entries: Vec<_> = files.selected_entries().cloned().collect();
        if entries.is_empty() || entries.len() != files.selected.len() {
            return;
        }
        let environment = self.env.id;
        self.show(
            delete_dialog(&directory.path, &entries)
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                    let current = v
                        .env
                        .tools
                        .get(&id)
                        .filter(|state| state.running.is_none())
                        .and_then(|state| state.files.listing.as_ref());
                    if v.env.id != environment
                        || !current.is_some_and(|d| Arc::ptr_eq(d, &directory))
                    {
                        v.message("目录状态已变化，请重新选择要删除的项目", cx);
                        return;
                    }
                    v.delete_files(&id, directory.path.clone(), entries, cx);
                }),
            cx,
        );
    }

    fn delete_files(
        &mut self,
        id: &str,
        path: String,
        entries: Vec<Entry>,
        cx: &mut Context<Self>,
    ) {
        self.perform(
            id,
            cx,
            move |endpoint| async move {
                let error = endpoint.delete_entries(entries).await.err();
                // Even a partially successful batch invalidates the listing.
                let refreshed = endpoint.list(path).await.map_err(|err| match &error {
                    Some(message) => format!("{message} · 刷新目录失败 · {err}"),
                    None => format!("已删除所选项，刷新目录失败 · {err}"),
                })?;
                Ok((refreshed, error))
            },
            |env, id, (dir, error)| {
                listed(env, id, dir);
                if let Some(state) = env.tools.get_mut(id) {
                    state.error = error;
                }
            },
        );
    }
}
