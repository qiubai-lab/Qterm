mod buffer;
mod display;
mod markdown;
mod render;
pub(crate) mod syntax;
use super::Workbench;
use crate::{
    dialogs::Dialog,
    workspace::model::{self, Action},
};
use buffer::Buffer;
use gpui::{ClipboardItem, Context, KeyDownEvent, ListAlignment, ListState, px};
use qterm_protocol::files::{Entry, Text};
use qterm_runtime::tools::files::CONFLICT;
use std::cell::Cell;

pub struct Editor {
    pub(super) entry: Entry,
    pub(super) id: uuid::Uuid,
    pub buffer: Buffer,
    language: syntax::Language,
    pub(super) revision: String,
    pub(crate) scroll: ListState,
    measured_version: Cell<u64>,
    measured_font: Cell<u8>,
    pub(super) search: String,
    pub(super) editing: bool,
    markdown: Option<markdown::Document>,
    matches: (usize, usize),
    pub conflict: Option<Text>,
}

impl Editor {
    pub fn new(entry: Entry, file: Text) -> Self {
        let buffer = Buffer::new(file.content);
        let line_count = buffer.lines.len();
        Self {
            language: syntax::Language::detect(&entry.name),
            entry,
            id: uuid::Uuid::new_v4(),
            buffer,
            revision: file.revision,
            scroll: ListState::new(line_count, ListAlignment::Top, px(240.)),
            measured_version: Cell::new(0),
            measured_font: Cell::new(0),
            search: String::new(),
            editing: true,
            markdown: None,
            matches: (0, 0),
            conflict: None,
        }
    }
    fn displayed_text(&mut self) -> &mut Buffer {
        match &mut self.markdown {
            Some(doc) => &mut doc.text,
            None => &mut self.buffer,
        }
    }

    pub(super) fn kind(&self) -> &'static str {
        if self.language == syntax::Language::Markdown {
            "markdown"
        } else {
            "text"
        }
    }
    pub(super) fn set_editing(&mut self, editing: bool) {
        self.editing = editing;
        self.markdown = if !editing && self.language == syntax::Language::Markdown {
            markdown::Document::parse(&self.buffer.text)
        } else {
            None
        };
        self.matches = (0, 0);
    }

    pub(super) fn find_match(&mut self, reverse: bool, restart: bool) -> bool {
        let target = match &mut self.markdown {
            Some(doc) => &mut doc.text,
            None => &mut self.buffer,
        };
        if restart {
            target.set(0, false);
        }
        let found = target.find(&self.search, reverse);
        self.matches = if found {
            let mut hits = target.text.match_indices(&self.search);
            let before = hits
                .by_ref()
                .take_while(|(i, _)| *i < target.anchor)
                .count();
            (before + 1, before + 1 + hits.count())
        } else {
            (0, 0)
        };
        if let Some(md) = &self.markdown {
            if found {
                md.scroll.scroll_to_reveal_item(md.text.row());
            }
        } else {
            self.reveal();
        }
        found
    }
    pub(super) fn match_label(&self) -> String {
        format!("{} / {}", self.matches.0, self.matches.1)
    }

    fn line_height(font_px: u8) -> gpui::Pixels {
        px(f32::from(font_px) + crate::design::space::XXS + crate::design::space::MD)
    }

    pub(super) fn sync_scroll(&self, font_px: u8) {
        let desired = self.buffer.lines.len();
        let current = self.scroll.item_count();
        if current != desired {
            if desired > current {
                self.scroll.splice(current..current, desired - current);
            } else {
                self.scroll.splice(desired..current, 0);
            }
            self.scroll.remeasure();
            self.measured_version.set(self.buffer.version);
            self.measured_font.set(font_px);
        } else if self.measured_font.get() != font_px {
            // Unmeasured lines otherwise count as zero until scrolled into view.
            let top = self.scroll.logical_scroll_top();
            self.scroll
                .reset_with_uniform_height(desired, Self::line_height(font_px));
            self.scroll.scroll_to(top);
            self.measured_font.set(font_px);
        } else if self.measured_version.get() != self.buffer.version {
            if desired > 0 {
                let row = self.buffer.row().min(desired - 1);
                self.scroll.remeasure_items(row..row + 1);
            }
            self.measured_version.set(self.buffer.version);
        }
    }

    pub fn reveal(&self) {
        let desired = self.buffer.lines.len();
        let current = self.scroll.item_count();
        if current != desired {
            if desired > current {
                self.scroll.splice(current..current, desired - current);
            } else {
                self.scroll.splice(desired..current, 0);
            }
        }
        self.scroll.scroll_to_reveal_item(self.buffer.row());
    }
}
impl Workbench {
    pub fn editor_mut(&mut self) -> Option<&mut Editor> {
        let id = self.env.active().to_owned();
        self.env.tools.get_mut(&id)?.files.editor.as_mut()
    }
    pub fn edit_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        if self.file_input_text(text, cx) {
            return true;
        }
        let Some(editor) = self.editor_mut() else {
            return false;
        };
        if !editor.editing {
            return true;
        }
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
        if !doc.editing || !doc.buffer.dirty() {
            return;
        }
        if doc.conflict.is_some() {
            self.compare_document(id.to_owned(), cx);
            return;
        }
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
                            e.set_editing(true);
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
        if !line {
            let query = doc.search.clone();
            self.focus_file_input(&id, super::Target::Search, query, cx);
            return;
        }
        let initial = (doc.buffer.row() + 1).to_string();
        self.show(
            Dialog::new("跳转到行")
                .subtitle(doc.entry.name.clone())
                .field("行号", initial)
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .primary_action("search", "定位", move |v, f, _, cx| {
                    if let Some(editor) = v
                        .env
                        .tools
                        .get_mut(&id)
                        .and_then(|t| t.files.editor.as_mut())
                    {
                        let n = f[0].value().parse::<usize>().unwrap_or(0);
                        if n == 0 || n > editor.buffer.lines.len() {
                            v.message("无效行号", cx);
                            return;
                        }
                        editor.buffer.set(editor.buffer.lines[n - 1], false);
                        editor.reveal();
                        cx.notify();
                    }
                }),
            cx,
        )
    }
    fn toggle_editing(&mut self, id: &str, cx: &mut Context<Self>) {
        self.marked.abandon();
        if let Some(state) = self.env.tools.get_mut(id)
            && let Some(editor) = &mut state.files.editor
        {
            state.files.input = None;
            editor.set_editing(!editor.editing);
            cx.notify();
        }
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
            let entry_name = t
                .files
                .editor
                .as_ref()
                .map(|e| e.entry.name.clone())
                .unwrap_or_default();
            let entry_path = t
                .files
                .editor
                .as_ref()
                .map(|e| e.entry.path.clone())
                .unwrap_or_default();
            self.show(
                Dialog::new("放弃未保存的修改？")
                    .subtitle(entry_name)
                    .description("当前修改尚未保存。退出编辑后，这些修改将丢失且无法恢复。")
                    .detail_card(entry_path)
                    .footer()
                    .action("back", "继续编辑", |_, _, _, _| {})
                    .danger_filled_action("trash", "放弃并退出", move |v, _, _, cx| {
                        v.close_document(id, true, cx)
                    }),
                cx,
            );
            return;
        }
        t.files.input = None;
        t.files.editor = None;
        t.error = None;
        if self.env.active() == id {
            self.marked.abandon();
        }
        self.refresh_tool(&id, cx);
        cx.notify()
    }
    pub fn editor_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if self.file_input_key(e, cx) {
            return true;
        }
        let id = self.env.active().to_owned();
        if self
            .env
            .tools
            .get(&id)
            .is_some_and(|t| t.files.input.is_some())
        {
            return false;
        }
        let Some(editor) = self.editor_mut() else {
            return self.file_list_key(e, cx);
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
        let editing = editor.editing;
        let markdown = editor.markdown.is_some();
        let b = editor.displayed_text();
        match key {
            "f10" if m.shift => self.document_menu(&id, self.last_pointer, cx),
            "contextmenu" => self.document_menu(&id, self.last_pointer, cx),
            "e" if accel => self.toggle_editing(&id, cx),
            "s" if accel => self.save_document(&id, cx),
            "escape" => self.close_document(id, false, cx),
            "f" | "g" if accel && (key == "f" || !markdown) => {
                self.editor_search(id, key == "g", cx)
            }
            "f3" => {
                if !editor.find_match(m.shift, false) {
                    self.message("没有匹配的文本", cx)
                }
            }
            "z" | "y" | "x" | "v" if accel && !editing => return true,
            "backspace" | "delete" | "enter" | "return" if !editing => return true,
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
            "tab" if editing && !m.control && !m.alt && !m.platform => {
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
            if let Some(md) = &editor.markdown {
                md.scroll.scroll_to_reveal_item(md.text.row())
            } else {
                editor.reveal()
            }
        }
        cx.notify();
        true
    }

    fn document_menu(
        &mut self,
        id: &str,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.change(Action::Focus(id.to_owned()), cx);
        let Some(state) = self.env.tools.get_mut(id) else {
            return;
        };
        state.files.input = None;
        let Some(doc) = &mut state.files.editor else {
            return;
        };
        let token = doc.id;
        let editing = doc.editing;
        let range = doc.displayed_text().range();
        let mut menu = crate::popover::Popover::new(position).width(186.);
        if !range.is_empty() {
            menu = menu.item("copy", "复制", move |v, _, cx| {
                if let Some(doc) = v.editor_mut().filter(|d| d.id == token) {
                    let b = doc.displayed_text();
                    cx.write_to_clipboard(ClipboardItem::new_string(b.text[b.range()].to_owned()));
                }
            });
        }
        if editing {
            menu = menu.item("edit", "粘贴", move |v, _, cx| {
                if v.editor_mut().is_some_and(|d| d.id == token && d.editing)
                    && let Some(value) = cx.read_from_clipboard().and_then(|i| i.text())
                {
                    v.edit_text(&value, cx);
                }
            });
        }
        let key = id.to_owned();
        menu = menu
            .item("check", "全选", move |v, _, cx| {
                if let Some(doc) = v.editor_mut().filter(|d| d.id == token) {
                    let b = doc.displayed_text();
                    b.anchor = 0;
                    b.cursor = b.text.len();
                    cx.notify();
                }
            })
            .item("search", "查找", move |v, _, cx| {
                v.editor_search(key, false, cx)
            });
        self.open_popover(menu, cx);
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
