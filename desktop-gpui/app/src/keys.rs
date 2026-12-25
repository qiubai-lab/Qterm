use crate::{
    terminal::{Pane, input},
    workbench::Workbench,
    workspace::model::{self, Action},
};
use gpui::{Context, KeyDownEvent, Window};
use qterm_core::domain::workspace::SplitDirection;
use qterm_runtime::Edit;
use std::time::Instant;

impl Workbench {
    pub fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.last_input = Instant::now();
        self.marked.ordinary_key();
        if !self.marked.is_empty() {
            return;
        }
        if !self.dialogs.is_empty() {
            if self.dialog_key(e, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if self.popover.is_some() {
            if self.popover_key(e, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if self.env.locked {
            if matches!(e.keystroke.key.as_str(), "enter" | "return" | "space") {
                self.unlock(cx);
                cx.stop_propagation();
            }
            return;
        }
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        let accel = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        if !e.prefer_character_input && self.editor_key(e, cx) {
            cx.stop_propagation();
            return;
        }
        if self.env.pane().is_some_and(|p| p.search.is_some()) {
            match key {
                "escape" => self.toggle_search(cx),
                "enter" | "return" => self.find(if m.shift { -1 } else { 1 }),
                "backspace" => {
                    if let Some(q) = self.search_query() {
                        q.pop();
                    }
                    self.find(0)
                }
                "v" if accel => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
                        && let Some(q) = self.search_query()
                    {
                        q.extend(text.chars().take(1024));
                        self.find(0);
                    }
                }
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if matches!(key, "enter" | "return")
            && let Some(qterm_runtime::Phase::Verify(prompt)) = self
                .env
                .pane()
                .and_then(|p| p.session.as_ref())
                .map(|s| s.status().phase)
        {
            self.inspect_key(self.env.active().to_owned(), prompt, cx);
            cx.stop_propagation();
            return;
        }
        if e.prefer_character_input {
            return;
        }
        match key {
            "escape" if self.pasting.take().is_some() => {
                cx.notify();
            }
            "escape" if self.notice.is_some() => {
                self.notice = None;
                cx.notify();
            }
            "escape" if self.close_active_preview(cx) => {}
            "c" if accel && self.copy(cx) => {}
            "v" if accel => self.paste(cx),
            "insert" if m.shift => self.paste(cx),
            "insert" if m.control => {
                self.copy(cx);
            }
            "f" if accel => self.toggle_search(cx),
            "k" if accel && (m.shift || m.platform) => self.edit(Edit::Clear),
            "a" if accel && m.shift => self.edit(Edit::SelectAll),
            "f10" if m.shift => self.context_menu(cx),
            "t" if accel && (m.shift || m.platform) => self.change(Action::Add, cx),
            "w" if accel && (m.shift || m.platform) => self.close_panel(cx),
            "d" if accel && (m.shift || m.platform) => self.split(
                if m.alt {
                    SplitDirection::Vertical
                } else {
                    SplitDirection::Horizontal
                },
                cx,
            ),
            "tab" if m.control => {
                let tabs = &self.env.doc.workspaces;
                let i = tabs
                    .iter()
                    .position(|w| w.id == self.env.doc.active_workspace_id)
                    .unwrap_or(0);
                let j = if m.shift {
                    (i + tabs.len() - 1) % tabs.len()
                } else {
                    (i + 1) % tabs.len()
                };
                self.change(Action::Switch(tabs[j].id.clone()), cx);
            }
            "tab" if m.alt => self.change(Action::Cycle(if m.shift { -1 } else { 1 }), cx),
            "pageup" | "pagedown" if m.shift => {
                let rows = self
                    .env
                    .pane()
                    .and_then(|p| p.frame.as_ref())
                    .map_or(20, |f| f.size.rows as i32 - 1);
                self.edit(Edit::Scroll(if key == "pageup" { rows } else { -rows }));
            }
            "l" if accel && m.shift => self.lock(cx),
            "," if accel => self.settings(cx),
            _ => {
                if let Some(data) = input::key(
                    e,
                    self.env.pane().map_or_else(Default::default, Pane::modes),
                ) {
                    self.send(data, cx)
                } else {
                    return;
                }
            }
        }
        cx.stop_propagation();
    }

    pub fn toggle_search(&mut self, cx: &mut Context<Self>) {
        self.marked.abandon();
        let id = self.env.active().to_string();
        if let Some(p) = self.env.panes.get_mut(&id) {
            if p.search.take().is_some() {
                self.edit(Edit::Deselect)
            } else {
                p.search = Some(
                    p.selection()
                        .unwrap_or("")
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(1024)
                        .collect(),
                );
                self.find(0);
            }
            cx.notify();
        }
    }

    pub fn search_query(&mut self) -> Option<&mut String> {
        let id = self.env.active().to_owned();
        self.env.panes.get_mut(&id)?.search.as_mut()
    }
    pub fn find(&self, direction: isize) {
        if let Some(q) = self.env.pane().and_then(|p| p.search.as_ref())
            && let Some(s) = self.terminal()
        {
            let index = if direction == 0 {
                0
            } else {
                s.status().search.0 as isize - 1 + direction
            };
            self.edit(Edit::Search(q.clone(), index));
        }
    }

    pub fn context_menu(&mut self, cx: &mut Context<Self>) {
        let mut menu = crate::popover::Popover::new(self.last_pointer)
            .title("终端操作")
            .width(236.);
        let mod_key = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+"
        };
        let split_mod = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+Shift+"
        };
        if self.env.pane().and_then(Pane::selection).is_some() {
            menu = menu
                .item("copy", "复制", |v, _, cx| {
                    v.copy(cx);
                })
                .with_shortcut(if cfg!(target_os = "macos") {
                    "⌘C"
                } else {
                    "Ctrl+C"
                });
        }
        menu = menu
            .item("copy", "粘贴", |v, _, cx| v.paste(cx))
            .with_shortcut(if cfg!(target_os = "macos") {
                "⌘V"
            } else {
                "Ctrl+V"
            })
            .item("check", "全选", |v, _, _| v.edit(Edit::SelectAll))
            .item("search", "查找", |v, _, cx| v.toggle_search(cx))
            .with_shortcut(if mod_key == "⌘" { "⌘F" } else { "Ctrl+F" })
            .item("clear", "清除滚动历史", |v, _, _| v.edit(Edit::Clear))
            .item("files", "在此目录打开文件管理", |v, _, cx| {
                v.open_tool("files", cx)
            })
            .divider()
            .item("git", "在此目录打开 Git 管理", |v, _, cx| {
                v.open_tool("git", cx)
            })
            .item("network", "打开网络转发", |v, _, cx| {
                v.open_tool("network", cx)
            })
            .item("splitHorizontal", "左右分屏", |v, _, cx| {
                v.split(SplitDirection::Horizontal, cx)
            })
            .divider()
            .with_shortcut(if split_mod == "⌘" {
                "⌘D"
            } else {
                "Ctrl+Shift+D"
            })
            .item("splitVertical", "上下分屏", |v, _, cx| {
                v.split(SplitDirection::Vertical, cx)
            })
            .item("refresh", "重新连接", |v, _, cx| v.restart(cx))
            .divider()
            .item("close", "关闭面板", |v, _, cx| v.close_panel(cx))
            .danger();
        self.open_popover(menu, cx);
    }
    pub fn restart(&mut self, cx: &mut Context<Self>) {
        let qterm_core::domain::workspace::LayoutNode::Terminal {
            profile_id,
            restore_directory,
            ..
        } = model::block(&self.env.doc)
        else {
            return self.retry_tool(cx);
        };
        let directory = restore_directory.clone();
        self.with_auth(profile_id.clone(), cx, move |v, profile, auth, cx| {
            v.after_disconnect(cx, move |v, cx| {
                if let Some(profile_id) = profile {
                    v.reconnect(
                        qterm_runtime::Target::Ssh {
                            profile_id,
                            directory,
                            auth,
                        },
                        cx,
                    );
                } else {
                    let id = v.env.active().to_owned();
                    v.env.panes.remove(&id);
                    cx.notify();
                }
            });
        });
    }
    pub fn close_panel(&mut self, cx: &mut Context<Self>) {
        let id = self.env.active().to_owned();
        if model::all(&model::current(&self.env.doc).layout).len() > 1 {
            self.change(Action::Close(id), cx)
        } else if self.env.doc.workspaces.len() > 1 {
            self.confirm_tab_close(
                Action::CloseTab(self.env.doc.active_workspace_id.clone()),
                1,
                cx,
            )
        }
    }
}
