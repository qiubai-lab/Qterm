mod browser;
mod drafts;
pub(crate) mod editor;
mod input;
mod preview;
pub(crate) mod transfers;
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

pub(super) struct RowMeta {
    pub(super) name: gpui::SharedString,
    pub(super) size: gpui::SharedString,
    pub(super) modified: gpui::SharedString,
    pub(super) mode: gpui::SharedString,
    pub(super) tooltip: gpui::SharedString,
}

#[derive(Default, Clone)]
pub(super) struct TransferStats {
    pub(super) started: Option<std::time::Instant>,
    pub(super) last_sample: Option<(std::time::Instant, u64)>,
    pub(super) done: u64,
    pub(super) total: u64,
    pub(super) speed_bps: f64,
}

#[derive(Default)]
pub struct Files {
    pub draft: drafts::Draft,
    transfer_label: String,
    pub(super) transfer_stats: TransferStats,
    pub ticket: Option<qterm_runtime::tools::transfers::Ticket>,
    pub listing: Option<Arc<Directory>>,
    pub(super) row_meta: Vec<RowMeta>,
    pub(super) folder_count: usize,
    pub editor: Option<Editor>,
    pub(super) forward_paths: Vec<String>,
    filter: String,
    input: Option<Input>,
    sort: Option<(browser::Column, bool)>,
    rows: Vec<usize>,
    scroll: gpui::UniformListScrollHandle,
    pub(crate) scroll_reveal: crate::ui::ScrollReveal,
    pub(crate) editor_scroll_reveal: crate::ui::ScrollReveal,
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

    pub(crate) fn render_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.listing.as_ref().map(Arc::as_ptr).hash(&mut h);
        self.rows.len().hash(&mut h);
        self.filter.hash(&mut h);
        self.selected.len().hash(&mut h);
        let selected_xor = self.selected.iter().fold(0u64, |acc, s| {
            let mut sh = std::collections::hash_map::DefaultHasher::new();
            s.hash(&mut sh);
            acc ^ sh.finish()
        });
        selected_xor.hash(&mut h);
        self.current.hash(&mut h);
        self.anchor.hash(&mut h);
        self.forward_paths.len().hash(&mut h);
        self.transfer_label.hash(&mut h);
        self.ticket.as_ref().map(|t| t.id).hash(&mut h);
        if let Some(ticket) = &self.ticket {
            std::mem::discriminant(&ticket.state).hash(&mut h);
            if let qterm_runtime::tools::transfers::State::Active { done, total } = ticket.state {
                done.hash(&mut h);
                total.hash(&mut h);
            }
        }
        self.transfer_stats.done.hash(&mut h);
        self.transfer_stats.total.hash(&mut h);
        (self.transfer_stats.speed_bps as u64).hash(&mut h);
        self.scroll_reveal.visible.hash(&mut h);
        self.scroll_reveal.fading.hash(&mut h);
        self.scroll_reveal.fade_seq.hash(&mut h);
        self.editor_scroll_reveal.visible.hash(&mut h);
        self.editor_scroll_reveal.fading.hash(&mut h);
        self.editor_scroll_reveal.fade_seq.hash(&mut h);
        self.image.is_some().hash(&mut h);
        self.draft.loaded.hash(&mut h);
        self.draft.error.hash(&mut h);
        if let Some(input) = &self.input {
            true.hash(&mut h);
            input.field.value().hash(&mut h);
            input.field.cursor.hash(&mut h);
            input.field.anchor.hash(&mut h);
        }
        if let Some(ed) = &self.editor {
            true.hash(&mut h);
            ed.editing.hash(&mut h);
            ed.buffer.dirty().hash(&mut h);
            ed.buffer.version.hash(&mut h);
            ed.buffer.cursor.hash(&mut h);
            ed.buffer.anchor.hash(&mut h);
        }
        h.finish()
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
        files.folder_count = dir.entries.iter().filter(|e| e.is_directory).count();
        files.row_meta = dir
            .entries
            .iter()
            .map(|entry| {
                let size_str = if entry.is_directory {
                    "—".to_owned()
                } else {
                    view::bytes(entry.size)
                };
                let tip_size = if entry.is_directory {
                    "目录"
                } else {
                    size_str.as_str()
                };
                let mod_str = view::modified(entry.modified_at);
                let mode_str = entry
                    .permission_mode
                    .map_or_else(|| "—".to_owned(), view::format_mode);
                let tooltip = format!("{} · {} · {} · {}", entry.name, tip_size, mod_str, mode_str);
                RowMeta {
                    name: entry.name.clone().into(),
                    size: size_str.into(),
                    modified: mod_str.into(),
                    mode: mode_str.into(),
                    tooltip: tooltip.into(),
                }
            })
            .collect();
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

pub(crate) fn parent(path: &str) -> String {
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
                if entry.is_directory { "files" } else { "eye" },
                if entry.is_directory {
                    "打开"
                } else {
                    "预览"
                },
                move |v, _, cx| v.preview_entry(&open, item, cx),
            );
        if !entry.is_directory && !entry.is_symlink && !preview::supported(&entry.name) {
            let edit = id.clone();
            let item = entry.clone();
            menu = menu.item("edit", "编辑（实验）", move |v, _, cx| {
                v.open_entry(&edit, item, cx)
            });
        }
        if self.supports_transfer(&id) && !entry.is_symlink {
            let block = id.clone();
            let item = entry.clone();
            menu = menu.item(
                "download",
                if item.is_directory && self.env.remote.is_some() {
                    "下载为 TAR…"
                } else {
                    "下载到本地…"
                },
                move |v, _, cx| v.select_download(block, item, cx),
            );
        }
        let path = entry.path.clone();
        menu = menu.item("copy", "复制路径", move |_, _, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(path))
        });
        let mut sep_added = false;
        for (copy, title, label, btn, icon) in [
            (true, "复制文件", "副本名称", "创建副本", "copy"),
            (false, "改名", "新名称", "保存名称", "edit"),
        ] {
            if (entry.is_directory || entry.is_symlink) && copy {
                continue;
            }
            let id = id.clone();
            let filename = if copy {
                copy_name(&entry.name)
            } else {
                entry.name.clone()
            };
            let entry_name = entry.name.clone();
            let path = entry.path.clone();
            let menu_label = if copy { "复制文件…" } else { "改名…" };
            menu = menu.item(icon, menu_label, move |v, _, cx| {
                let mut dialog = Dialog::new(title).subtitle(entry_name).footer();
                dialog
                    .fields
                    .push(crate::dialogs::Field::new(label, filename, false).required());
                v.show(
                    dialog
                        .action("close", "取消", |_, _, _, _| {})
                        .primary_action("check", btn, move |v, f, _, cx| {
                            let name = f[0].take();
                            if name.trim().is_empty() {
                                return;
                            }
                            let change = if copy {
                                Mutation::Copy(name)
                            } else {
                                Mutation::Rename(name)
                            };
                            v.file_action(&id, path, change, cx)
                        }),
                    cx,
                )
            });
            if !sep_added {
                menu = menu.divider();
                sep_added = true;
            }
        }
        let kind_title = if entry.is_directory {
            "删除文件夹？"
        } else if entry.is_symlink {
            "删除链接？"
        } else {
            "删除文件？"
        };
        let kind_desc = if entry.is_directory {
            "文件夹及其中的全部内容将被永久删除，此操作无法撤销。"
        } else if entry.is_symlink {
            "只会删除此链接，不会删除链接指向的目标。此操作无法撤销。"
        } else {
            "文件将被永久删除，此操作无法撤销。"
        };
        let entry_name = entry.name.clone();
        menu = menu
            .item("trash", "删除", move |v, _, cx| {
                v.show(
                    Dialog::new(kind_title)
                        .subtitle(entry_name)
                        .description(kind_desc)
                        .footer()
                        .action("close", "取消", |_, _, _, _| {})
                        .danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                            v.file_action(&id, entry.path, Mutation::Delete, cx)
                        }),
                    cx,
                )
            })
            .danger();
        self.open_popover(menu, cx)
    }

    fn file_command(&mut self, id: String, path: String, op: &str, cx: &mut Context<Self>) {
        match op {
            "back" => {
                let next = parent(&path);
                if next != path {
                    if let Some(state) = self.env.tools.get_mut(&id) {
                        state.files.forward_paths.push(path);
                    }
                    self.browse(&id, next, cx);
                }
            }
            "forward" => {
                let next = self
                    .env
                    .tools
                    .get_mut(&id)
                    .and_then(|s| s.files.forward_paths.pop());
                if let Some(next) = next {
                    self.browse(&id, next, cx);
                }
            }
            "refresh" => self.browse(&id, path, cx),
            "edit" => self.focus_file_input(&id, Target::Path, path, cx),
            "search" => {
                let filter = self.env.tools[&id].files.filter.clone();
                self.focus_file_input(&id, Target::Filter, filter, cx)
            }
            _ => {
                let dir = op == "folderPlus";
                let mut dialog = Dialog::new(if dir {
                    "创建文件夹"
                } else {
                    "创建文件"
                })
                .subtitle(path.clone())
                .footer();
                dialog.fields.push(
                    crate::dialogs::Field::new(
                        if dir {
                            "文件夹名称"
                        } else {
                            "文件名称"
                        },
                        String::new(),
                        false,
                    )
                    .required(),
                );
                self.show(
                    dialog
                        .action("close", "取消", |_, _, _, _| {})
                        .primary_action(
                            "plus",
                            if dir {
                                "创建文件夹"
                            } else {
                                "创建文件"
                            },
                            move |v, f, _, cx| {
                                let name = f[0].take();
                                if !name.trim().is_empty() {
                                    v.file_action(&id, path, Mutation::Create(name, dir), cx)
                                }
                            },
                        ),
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
