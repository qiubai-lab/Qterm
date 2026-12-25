mod browser;
mod drafts;
mod editor;
mod input;
mod preview;
mod transfers;
mod view;
use super::{Environment, Workbench};
use crate::{dialogs::Dialog, popover::Popover, workspace::model::Action};
use editor::Editor;
use gpui::Context;
use input::{Input, Target};
use qterm_core::domain::workspace::LayoutNode;
use qterm_protocol::files::{Directory, Entry};
use qterm_runtime::tools::files::Mutation;
use std::{collections::HashSet, sync::Arc};

#[derive(Default)]
pub struct Files {
    pub draft: drafts::Draft,
    transfer_label: String,
    pub ticket: Option<qterm_runtime::tools::transfers::Ticket>,
    pub listing: Option<Arc<Directory>>,
    pub editor: Option<Editor>,
    filter: String,
    input: Option<Input>,
    sort: Option<(browser::Column, bool)>,
    rows: Vec<usize>,
    scroll: gpui::UniformListScrollHandle,
    anchor: Option<String>,
    current: Option<String>,
    pub selected: HashSet<String>,
    pub image: Option<preview::Preview>,
}

impl Files {
    pub(crate) fn editing_text(&self) -> bool {
        self.input.is_some() || self.editor.as_ref().is_some_and(|e| e.editing)
    }

    pub fn dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.buffer.dirty())
    }
}
fn listed(env: &mut Environment, id: &str, dir: Directory) {
    let path = dir.path.clone();
    if let Some(state) = env.tools.get_mut(id) {
        let files = &mut state.files;
        if files.listing.as_ref().is_none_or(|d| d.path != path) {
            files.filter.clear();
            files.selected.clear();
            files.anchor = None;
            files.current = None;
        }
        if files
            .input
            .as_ref()
            .is_some_and(|i| i.target != Target::Search)
        {
            files.input = None;
        }
        files.listing = Some(Arc::new(dir));
        files.rebuild();
    }
    env.update_leaf(id, move |n| {
        if let LayoutNode::Files { path: p, .. } = n {
            *p = path
        }
    });
}
fn copy_name(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} - 副本.{ext}"),
        _ => format!("{name} - 副本"),
    }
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

    fn preview_entry(&mut self, id: &str, entry: Entry, cx: &mut Context<Self>) {
        self.read_entry(id, entry, false, cx)
    }

    pub(crate) fn open_entry(&mut self, id: &str, entry: Entry, cx: &mut Context<Self>) {
        self.read_entry(id, entry, true, cx)
    }

    fn read_entry(&mut self, id: &str, entry: Entry, editing: bool, cx: &mut Context<Self>) {
        if let Some(state) = self.env.tools.get_mut(id) {
            state.files.input = None;
        }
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
                if let Some(state) = env
                    .tools
                    .get_mut(id)
                    .filter(|s| s.files.editor.is_none() && s.files.image.is_none())
                {
                    let mut doc = Editor::new(entry, text);
                    doc.set_editing(editing);
                    state.files.input = None;
                    state.files.editor = Some(doc)
                }
            },
        )
    }

    fn file_menu(
        &mut self,
        id: String,
        entry: Entry,
        anchor: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.change(Action::Focus(id.clone()), cx);
        let Some(state) = self.env.tools.get_mut(&id) else {
            return;
        };
        let files = &mut state.files;
        files.input = None;
        if !files.selected.contains(&entry.path) {
            files.select(entry.path.clone(), false, false);
        }
        if files.selected.len() > 1 {
            let paths = files.selected_paths();
            let menu = Popover::new(anchor)
                .title(format!("已选择 {} 项", files.selected.len()))
                .item("copy", "复制所选路径", move |_, _, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(paths))
                });
            self.open_popover(menu, cx);
            return;
        }
        let open = id.clone();
        let item = entry.clone();
        let mut menu = Popover::new(anchor)
            .title(entry.name.clone())
            .width(210.)
            .item(
                if entry.is_directory { "files" } else { "file" },
                "打开",
                move |v, _, cx| v.preview_entry(&open, item, cx),
            );
        if !entry.is_directory && !preview::supported(&entry.name) {
            let edit = id.clone();
            let item = entry.clone();
            menu = menu.item("edit", "编辑", move |v, _, cx| {
                v.open_entry(&edit, item, cx)
            });
        }
        let path = entry.path.clone();
        menu = menu.item("copy", "复制路径", move |_, _, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(path))
        });
        if self.supports_transfer(&id) {
            let block = id.clone();
            let item = entry.clone();
            menu = menu.item(
                "download",
                if item.is_directory && self.env.remote.is_some() {
                    "下载为 TAR"
                } else {
                    "下载"
                },
                move |v, _, cx| v.select_download(block, item, cx),
            );
        }
        for (copy, name, icon) in [(false, "重命名", "edit"), (true, "复制文件", "copy")] {
            if entry.is_directory && copy {
                continue;
            }
            let id = id.clone();
            let filename = if copy {
                copy_name(&entry.name)
            } else {
                entry.name.clone()
            };
            let path = entry.path.clone();
            menu = menu.item(icon, name, move |v, _, cx| {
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
        menu = menu
            .item("trash", "删除…", move |v, _, cx| {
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
            })
            .divider()
            .danger();
        self.open_popover(menu, cx)
    }

    fn file_command(&mut self, id: String, path: String, op: &str, cx: &mut Context<Self>) {
        match op {
            "back" => self.browse(&id, parent(&path), cx),
            "edit" => self.focus_file_input(&id, Target::Path, path, cx),
            "search" => {
                let filter = self.env.tools[&id].files.filter.clone();
                self.focus_file_input(&id, Target::Filter, filter, cx)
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
    use super::{copy_name, parent};
    #[test]
    fn copy_defaults_keep_the_extension_and_dotfile_name() {
        assert_eq!(copy_name("readme.md"), "readme - 副本.md");
        assert_eq!(copy_name(".env"), ".env - 副本");
    }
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
