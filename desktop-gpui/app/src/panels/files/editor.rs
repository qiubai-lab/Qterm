mod buffer;
mod display;
mod render;
mod syntax;
use super::Workbench;
use crate::{
    dialogs::Dialog,
    workspace::model::{self, Action},
};
use buffer::Buffer;
use gpui::{ClipboardItem, Context, KeyDownEvent, ScrollStrategy, UniformListScrollHandle};
use qterm_protocol::files::{Entry, Text};
use qterm_runtime::tools::files::CONFLICT;

pub struct Editor {
    pub(super) entry: Entry,
    pub(super) id: uuid::Uuid,
    pub buffer: Buffer,
    language: syntax::Language,
    pub(super) revision: String,
    scroll: UniformListScrollHandle,
    search: String,
    pub conflict: Option<Text>,
}

impl Editor {
    pub fn new(entry: Entry, file: Text) -> Self {
        Self {
            language: syntax::Language::detect(&entry.name),
            entry,
            id: uuid::Uuid::new_v4(),
            buffer: Buffer::new(file.content),
            revision: file.revision,
            scroll: Default::default(),
            search: String::new(),
            conflict: None,
        }
    }
    pub fn reveal(&self) {
        self.scroll
            .scroll_to_item(self.buffer.row(), ScrollStrategy::Nearest)
    }
}
impl Workbench {
    pub fn editor_mut(&mut self) -> Option<&mut Editor> {
        let id = self.env.active().to_owned();
        self.env.tools.get_mut(&id)?.files.editor.as_mut()
    }
    pub fn edit_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(editor) = self.editor_mut() else {
            return false;
        };
        if let Err(err) = editor.buffer.replace(text) {
            self.message(err, cx)
        } else {
            editor.reveal()
        }
        cx.notify();
        true
    }
    fn save_document(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(doc) = self.env.tools.get(id).and_then(|t| t.files.editor.as_ref()) else {
            return;
        };
        let path = doc.entry.path.clone();
        let revision = doc.revision.clone();
        let content = doc.buffer.text.clone();
        self.perform(
            id,
            cx,
            move |endpoint| async move {
                match endpoint.write(path.clone(), content, revision).await {
                    Err(msg) if msg == CONFLICT => Ok((true, endpoint.read(path).await?)),
                    result => result.map(|text| (false, text)),
                }
            },
            |env, id, (conflict, text)| {
                let Some(t) = env.tools.get_mut(id) else {
                    return;
                };
                let Some(editor) = t.files.editor.as_mut() else {
                    return;
                };
                if conflict {
                    t.error = Some(CONFLICT.into());
                    editor.conflict = Some(text);
                } else {
                    editor.revision = text.revision;
                    editor.entry.size = text.size;
                    editor.entry.modified_at = text.modified_at;
                    editor.buffer.original = text.content;
                    editor.conflict = None;
                }
            },
        )
    }
    fn compare_document(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(editor) = self
            .env
            .tools
            .get(&id)
            .and_then(|t| t.files.editor.as_ref())
        else {
            return;
        };
        let Some(other) = &editor.conflict else {
            return;
        };
        let line = other
            .content
            .lines()
            .zip(editor.buffer.text.lines())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| {
                other
                    .content
                    .lines()
                    .count()
                    .min(editor.buffer.text.lines().count())
            });
        let sample = |s: &str| {
            s.lines()
                .skip(line)
                .take(5)
                .collect::<Vec<_>>()
                .join("\n")
                .chars()
                .take(500)
                .collect::<String>()
        };
        let body = format!(
            "首处差异在第 {} 行\n磁盘版本\n{}\n\n当前草稿\n{}",
            line + 1,
            sample(&other.content),
            sample(&editor.buffer.text)
        );
        let reload = id.clone();
        let copy = id.clone();
        self.show(
            Dialog::new("文件内容冲突")
                .description(body)
                .action("back", "继续编辑草稿", |_, _, _, _| {})
                .action("copy", "复制完整草稿", move |v, _, _, cx| {
                    if let Some(editor) = v.env.tools[&copy].files.editor.as_ref() {
                        cx.write_to_clipboard(ClipboardItem::new_string(editor.buffer.text.clone()))
                    }
                })
                .action(
                    "refresh",
                    "丢弃草稿，采用磁盘版本",
                    move |v, _, _, cx| {
                        if let Some(t) = v.env.tools.get_mut(&reload)
                            && let Some(e) = t.files.editor.as_mut()
                            && let Some(latest) = e.conflict.take()
                        {
                            *e = Editor::new(e.entry.clone(), latest);
                            t.error = None;
                            cx.notify()
                        }
                    },
                )
                .action(
                    "save",
                    "以草稿覆盖已比较的版本",
                    move |v, _, _, cx| {
                        if let Some(e) = v
                            .env
                            .tools
                            .get_mut(&id)
                            .and_then(|t| t.files.editor.as_mut())
                            && let Some(latest) = e.conflict.take()
                        {
                            e.revision = latest.revision;
                            v.save_document(&id, cx)
                        }
                    },
                ),
            cx,
        );
    }

    fn editor_search(&mut self, id: String, line: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.env.tools[&id].files.editor.as_ref() else {
            return;
        };
        let (title, key, initial) = if line {
            ("跳转到行", "行号", (doc.buffer.row() + 1).to_string())
        } else {
            ("查找文本", "关键词", doc.search.clone())
        };
        self.show(
            Dialog::new(title).field(key, initial).action(
                "search",
                "定位",
                move |v, f, _, cx| {
                    if let Some(editor) = v
                        .env
                        .tools
                        .get_mut(&id)
                        .and_then(|t| t.files.editor.as_mut())
                    {
                        let b = &mut editor.buffer;
                        if line {
                            let n = f[0].value().parse::<usize>().unwrap_or(0);
                            if n == 0 || n > b.lines.len() {
                                v.message("无效行号", cx);
                                return;
                            }
                            b.set(b.lines[n - 1], false)
                        } else {
                            editor.search = f[0].take();
                            if !b.find(&editor.search, false) {
                                v.message("没有匹配的文本", cx);
                                return;
                            }
                        }
                        editor.reveal();
                        cx.notify()
                    }
                },
            ),
            cx,
        )
    }
    fn close_document(&mut self, id: String, discard: bool, cx: &mut Context<Self>) {
        let Some(t) = self.env.tools.get_mut(&id) else {
            return;
        };
        if t.running.is_some() {
            self.message("请等待文件操作完成", cx);
            return;
        }
        if t.files.dirty() && !discard {
            self.show(
                Dialog::new("关闭未保存的文件？")
                    .action("back", "继续编辑", |_, _, _, _| {})
                    .action("trash", "放弃修改", move |v, _, _, cx| {
                        v.close_document(id, true, cx)
                    }),
                cx,
            );
            return;
        }
        t.files.editor = None;
        t.error = None;
        if self.env.active() == id {
            self.marked.abandon();
        }
        self.refresh_tool(&id, cx);
        cx.notify()
    }
    pub fn editor_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let id = self.env.active().to_owned();
        let Some(editor) = self.editor_mut() else {
            return false;
        };
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        let accel = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let by_word = if cfg!(target_os = "macos") {
            m.alt
        } else {
            m.control
        };
        let b = &mut editor.buffer;
        match key {
            "s" if accel => self.save_document(&id, cx),
            "escape" => self.close_document(id, false, cx),
            "f" | "g" if accel => self.editor_search(id, key == "g", cx),
            "f3" => {
                if !b.find(&editor.search, m.shift) {
                    self.message("没有匹配的文本", cx)
                }
            }
            "z" | "y" if accel => b.undo(key == "y" || m.shift),
            "a" if accel => {
                b.anchor = 0;
                b.cursor = b.text.len()
            }
            "x" | "c" if accel => {
                let selected = b.range();
                if !selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(b.text[selected].to_owned()));
                    if key == "x" {
                        let _ = b.replace("");
                    }
                }
            }
            "v" if accel => {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    self.edit_text(&text, cx);
                }
            }
            "backspace" | "delete" => b.backspace(key == "delete", by_word),
            "left" | "right" | "up" | "down" if cfg!(target_os = "macos") && m.platform => {
                let start = matches!(key, "left" | "up");
                b.navigate(
                    if start { "home" } else { "end" },
                    m.shift,
                    matches!(key, "up" | "down"),
                )
            }
            "left" | "right" => b.navigate(key, m.shift, by_word),
            "home" | "end" | "up" | "down" | "pageup" | "pagedown" => {
                b.navigate(key, m.shift, accel)
            }
            "enter" | "return" => {
                if let Err(err) = b.insert_line_break() {
                    self.message(err, cx);
                }
            }
            "tab" if !m.control && !m.alt && !m.platform => {
                let result = if m.shift || !b.range().is_empty() {
                    b.indent_lines(m.shift)
                } else {
                    b.replace("\t")
                };
                if let Err(err) = result {
                    self.message(err, cx);
                }
            }
            _ => return false,
        }
        if let Some(editor) = self.editor_mut() {
            editor.reveal()
        }
        cx.notify();
        true
    }

    pub fn protect_edits(&mut self, action: &Action, cx: &mut Context<Self>) -> bool {
        if !matches!(
            action,
            Action::Close(_) | Action::CloseTab(_) | Action::CloseTabs { .. } | Action::Replace(_)
        ) {
            return false;
        }
        let mut proposed = self.env.doc.clone();
        if model::apply(&mut proposed, action.clone()).is_err() {
            return false;
        }
        let dirty = self.env.tools.iter().any(|(id, t)| {
            (t.files.dirty() || t.files.unsent()) && model::lookup(&proposed, id).is_none()
        });
        if dirty {
            self.message("请先保存文件，或在编辑器中放弃修改", cx)
        }
        dirty
    }
}
