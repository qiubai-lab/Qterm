mod drafts;
mod editor;
mod preview;
mod transfers;
mod view;
use super::{Environment, Workbench};
use crate::dialogs::Dialog;
use editor::Editor;
use gpui::Context;
use qterm_core::domain::workspace::LayoutNode;
use qterm_protocol::files::{Directory, Entry};
use qterm_runtime::tools::files::Mutation;
use std::{collections::HashSet, sync::Arc};

#[derive(Default)]
pub struct Files {
    pub draft: drafts::Draft,
    pub ticket: Option<qterm_runtime::tools::transfers::Ticket>,
    pub listing: Option<Arc<Directory>>,
    pub editor: Option<Editor>,
    pub filter: String,
    pub selected: HashSet<String>,
    pub image: Option<preview::Preview>,
}

impl Files {
    pub fn dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.buffer.dirty())
    }
}
fn listed(env: &mut Environment, id: &str, dir: Directory) {
    let path = dir.path.clone();
    if let Some(state) = env.tools.get_mut(id) {
        state.files.listing = Some(Arc::new(dir));
        state.files.filter.clear();
        state.files.selected.clear();
    }
    env.update_leaf(id, move |n| {
        if let LayoutNode::Files { path: p, .. } = n {
            *p = path
        }
    });
}
fn parent(path: &str) -> String {
    // Path syntax belongs to the target host, which can be a different OS.
    let b = path.as_bytes();
    let windows = b.get(1) == Some(&b':') || path.starts_with("\\\\");
    let sep = if windows { '\\' } else { '/' };
    let trimmed = path.trim_end_matches(sep);
    if windows && trimmed.starts_with("\\\\") && trimmed[2..].split(sep).count() <= 2 {
        return path.into();
    }
    match trimmed.rfind(sep) {
        Some(0) => "/".into(),
        Some(2) if windows => trimmed[..3].into(),
        Some(i) => trimmed[..i].into(),
        None if windows || path.starts_with('/') => path.into(),
        None => "..".into(),
    }
}

impl Workbench {
    pub fn browse(&mut self, id: &str, path: String, cx: &mut Context<Self>) {
        self.perform(id, cx, move |e| async move { e.list(path).await }, listed)
    }

    fn file_action(&mut self, id: &str, path: String, change: Mutation, cx: &mut Context<Self>) {
        let Some(dir) = self
            .env
            .tools
            .get(id)
            .and_then(|t| t.files.listing.as_ref())
            .map(|d| d.path.clone())
        else {
            return;
        };
        self.perform(
            id,
            cx,
            move |e| async move {
                e.mutate(path, change).await?;
                e.list(dir).await
            },
            listed,
        )
    }

    pub(crate) fn select_file_row(
        &mut self,
        id: &str,
        path: String,
        multi: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(state) = self.env.tools.get_mut(id) {
            if multi {
                if !state.files.selected.remove(&path) {
                    state.files.selected.insert(path);
                }
            } else {
                state.files.selected.clear();
                state.files.selected.insert(path);
            }
            cx.notify();
        }
    }

    pub(crate) fn open_entry(&mut self, id: &str, entry: Entry, cx: &mut Context<Self>) {
        if entry.is_directory {
            self.browse(id, entry.path, cx);
            return;
        }
        if self
            .env
            .tools
            .get(id)
            .is_some_and(|t| t.files.editor.is_some() || t.files.image.is_some())
        {
            return;
        }
        if preview::supported(&entry.name) {
            self.preview_image(id, entry, cx);
            return;
        }
        let path = entry.path.clone();
        self.perform(
            id,
            cx,
            move |e| async move { e.read(path).await },
            move |env, id, text| {
                if let Some(state) = env.tools.get_mut(id) {
                    state.files.editor = Some(Editor::new(entry, text))
                }
            },
        )
    }

    fn file_menu(&mut self, id: String, entry: Entry, cx: &mut Context<Self>) {
        let title = entry.name.clone();
        let open = id.clone();
        let item = entry.clone();
        let mut menu = Dialog::new(title).description(entry.path.clone()).action(
            if entry.is_directory { "files" } else { "edit" },
            "打开",
            move |v, _, _, cx| v.open_entry(&open, item, cx),
        );
        let path = entry.path.clone();
        menu = menu.action("copy", "复制路径", move |_, _, _, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(path))
        });
        if self.supports_transfer(&id) {
            let block = id.clone();
            let item = entry.clone();
            menu = menu.action(
                "download",
                if item.is_directory && self.env.remote.is_some() {
                    "下载为 TAR"
                } else {
                    "下载"
                },
                move |v, _, _, cx| v.select_download(block, item, cx),
            );
        }
        for (copy, name, icon) in [(false, "重命名", "edit"), (true, "复制文件", "copy")] {
            if entry.is_directory && copy {
                continue;
            }
            let id = id.clone();
            let filename = entry.name.clone();
            let path = entry.path.clone();
            menu = menu.action(icon, name, move |v, _, _, cx| {
                v.show(
                    Dialog::new(name).field("新名称", filename).action(
                        "check",
                        name,
                        move |v, f, _, cx| {
                            let name = f[0].take();
                            let change = if copy {
                                Mutation::Copy(name)
                            } else {
                                Mutation::Rename(name)
                            };
                            v.file_action(&id, path, change, cx)
                        },
                    ),
                    cx,
                )
            })
        }
        menu = menu.action("trash", "删除…", move |v, _, _, cx| {
            v.show(
                Dialog::new("永久删除？")
                    .description(format!(
                        "{} · {}。目录中的所有内容也将被删除。",
                        v.env.title(),
                        entry.path
                    ))
                    .action("close", "取消", |_, _, _, _| {})
                    .action("trash", "确认永久删除", move |v, _, _, cx| {
                        v.file_action(&id, entry.path, Mutation::Delete, cx)
                    }),
                cx,
            )
        });
        self.show(menu, cx)
    }

    fn file_command(&mut self, id: String, path: String, op: &str, cx: &mut Context<Self>) {
        match op {
            "back" => self.browse(&id, parent(&path), cx),
            "edit" => self.show(
                Dialog::new("前往目录").field("路径", path).action(
                    "forward",
                    "前往",
                    move |v, f, _, cx| v.browse(&id, f[0].take(), cx),
                ),
                cx,
            ),
            "search" => {
                let filter = self.env.tools[&id].files.filter.clone();
                self.show(
                    Dialog::new("筛选文件").field("名称包含", filter).action(
                        "search",
                        "筛选",
                        move |v, f, _, cx| {
                            if let Some(state) = v.env.tools.get_mut(&id) {
                                state.files.filter = f[0].take().to_lowercase();
                                cx.notify()
                            }
                        },
                    ),
                    cx,
                )
            }
            _ => {
                let dir = op == "folderPlus";
                self.show(
                    Dialog::new(if dir { "新建目录" } else { "新建文件" })
                        .field("名称", "")
                        .action("plus", "创建", move |v, f, _, cx| {
                            v.file_action(&id, path, Mutation::Create(f[0].take(), dir), cx)
                        }),
                    cx,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parent_uses_target_path_syntax() {
        for (path, expected) in [
            ("/home/me", "/home"),
            ("/foo", "/"),
            ("/", "/"),
            (r"C:\folder", r"C:\"),
            (r"C:\", r"C:\"),
            (r"\\share\disk", r"\\share\disk"),
            (r"/a\b", "/"),
        ] {
            assert_eq!(parent(path), expected)
        }
    }
}
