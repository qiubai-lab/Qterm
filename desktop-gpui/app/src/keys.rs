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
        self.touch_owner(cx);
        if matches!(
            e.keystroke.key.as_str(),
            "tab" | "enter" | "return" | "escape"
        ) && self.password_reveal.take().is_some()
        {
            cx.notify();
        }
        if self.tab_ui.pressed() && e.keystroke.key == "escape" {
            self.tab_ui.cancel_drag();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        self.marked.ordinary_key();
        if !self.marked.is_empty() {
            return;
        }
        if self.popover.is_some() {
            if self.popover_key(e, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if !self.dialogs.is_empty() {
            if self.dialog_key(e, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if e.keystroke.key == "escape" && !self.tab_ui.editing() && self.tab_ui.dismiss_drawer() {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.env.locked {
            if self.lock_screen_accepts_password() {
                let key = e.keystroke.key.as_str();
                let m = e.keystroke.modifiers;
                match key {
                    "enter" | "return" => {
                        self.submit_lock_unlock(cx);
                        cx.stop_propagation();
                    }
                    _ if !e.prefer_character_input && self.lock_password.key(key, m, cx) => {
                        self.lock_error = None;
                        cx.notify();
                        cx.stop_propagation();
                    }
                    _ => {}
                }
            } else if matches!(e.keystroke.key.as_str(), "enter" | "return" | "space") {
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
        if self.tab_ui.editing() {
            if self.tab_rename_key(e, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if !e.prefer_character_input
            && (self.network_key(e, cx) || self.editor_key(e, cx) || self.git_input_key(e, cx))
        {
            cx.stop_propagation();
            return;
        }
        if self.env.tools.get(self.env.active()).is_some_and(|t| {
            t.files.editing_text() || t.network_editor.editing() || t.git.editing_text()
        }) {
            if !e.prefer_character_input && (m.platform || m.control) {
                cx.stop_propagation();
            }
            return;
        }
        if self.env.pane().is_some_and(|p| p.search.is_some()) {
            match key {
                "escape" => self.toggle_search(cx),
                "enter" | "return" => self.find(if m.shift { -1 } else { 1 }),
                _ if !e.prefer_character_input
                    && self.search_query().is_some_and(|q| q.key(key, m, cx)) =>
                {
                    if matches!(key, "backspace" | "delete" | "v" | "x") {
                        self.find(0)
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
                .and_then(|p| p.viewer())
                .map(|s| s.status().phase)
        {
            self.inspect_key(self.env.active().to_owned(), prompt, cx);
            cx.stop_propagation();
            return;
        }
        if e.prefer_character_input {
            return;
        }
        let mac = cfg!(target_os = "macos");
        let workspace_chord = if mac {
            m.platform && !m.control && !m.shift
        } else {
            m.control && m.shift && !m.platform
        };
        if workspace_chord
            && !m.alt
            && let Some(index) = workspace_digit(key)
        {
            if !e.is_held {
                self.on_primary(window, cx, move |v, _, cx| {
                    v.select_workspace_number(index, cx)
                });
            }
            cx.stop_propagation();
            return;
        }
        if e.is_held && accel && matches!(key, "d" | "t" | "f") && (m.platform || m.shift) {
            cx.stop_propagation();
            return;
        }
        match key {
            "escape" if self.pasting.take().is_some() => {
                cx.notify();
            }
            "escape" if self.notice.is_some() => {
                self.dismiss_notice(cx);
            }
            "escape" if self.close_active_preview(cx) => {}
            "c" if accel && self.copy(cx) => {}
            "v" if accel => self.paste(cx),
            "insert" if m.shift => self.paste(cx),
            "insert" if m.control => {
                self.copy(cx);
            }
            "f" if workspace_chord && !m.alt => self.toggle_search(cx),
            "k" if accel && (m.shift || m.platform) => self.edit(Edit::Clear),
            "a" if accel && m.shift => self.edit(Edit::SelectAll),
            "f10" if m.shift => self.context_menu(cx),
            "t" if accel && (m.shift || m.platform) => {
                self.on_primary(window, cx, |v, _, cx| v.new_workspace(cx))
            }
            "w" if !m.alt
                && !m.shift
                && ((m.control && !m.platform) || (mac && m.platform && !m.control)) =>
            {
                if !e.is_held {
                    if self.owner.is_some() {
                        window.remove_window();
                    } else {
                        self.close_panel(cx);
                    }
                }
            }
            "d" if self.owner.is_some() && accel && (m.shift || m.platform) => {
                // Never translate the workspace shortcut into a shell EOF.
                self.message("请还原终端后再分屏", cx);
            }
            "d" if accel && (m.shift || m.platform) => self.split(
                if m.alt {
                    SplitDirection::Vertical
                } else {
                    SplitDirection::Horizontal
                },
                cx,
            ),
            "tab" if m.control => {
                self.on_primary(window, cx, move |v, _, cx| v.cycle_workspace(m.shift, cx))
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
            "," if accel => self.on_primary(window, cx, |v, _, cx| {
                if v.workspace_menu_enabled() {
                    v.settings(cx);
                }
            }),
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
        if self.env.pane().is_some_and(|p| p.floating.is_some())
            || !matches!(
                model::block(&self.env.doc),
                qterm_core::domain::workspace::LayoutNode::Terminal { .. }
            )
        {
            return;
        }
        self.marked.abandon();
        let id = self.env.active().to_string();
        if let Some(p) = self.env.panes.get_mut(&id) {
            if p.search.take().is_some() {
                self.edit(Edit::Deselect)
            } else {
                p.search = Some(crate::dialogs::Field::search(
                    p.selection()
                        .unwrap_or("")
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(1024)
                        .collect(),
                ));
                self.find(0);
            }
            cx.notify();
        }
    }

    pub fn search_query(&mut self) -> Option<&mut crate::dialogs::Field> {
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
            self.edit(Edit::Search(q.value().to_owned(), index));
        }
    }

    pub fn context_menu(&mut self, cx: &mut Context<Self>) {
        if self.env.pane().is_some_and(|p| p.floating.is_some()) {
            let menu = crate::popover::Popover::new(self.last_pointer).item(
                "locate",
                "定位悬浮窗口",
                |v, w, cx| v.float_terminal(w, cx),
            );
            return self.open_popover(menu, cx);
        }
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
            .with_shortcut(if mod_key == "⌘" {
                "⌘F"
            } else {
                "Ctrl+Shift+F"
            })
            .item("clear", "清除滚动历史", |v, _, _| v.edit(Edit::Clear));
        if self.owner.is_some() {
            let label = if self.tab_ui.pinned {
                "取消置顶"
            } else {
                "置顶窗口"
            };
            menu = menu
                .item("refresh", "重新连接", |v, _, cx| v.restart(cx))
                .item("pin", label, |v, w, cx| v.toggle_pin(w, cx))
                .divider()
                .item("exitPictureInPicture", "还原到原分屏", |v, w, cx| {
                    v.restore_terminal(w, cx)
                });
            return self.open_popover(menu, cx);
        }
        if self.terminal().is_some() {
            menu = menu
                .item("pictureInPicture", "悬浮终端", |v, w, cx| {
                    v.float_terminal(w, cx)
                })
                .divider();
        }
        menu = self
            .contextual_tools(menu)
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
            .divider();
        if crate::workspace::close::closable(&self.env.doc, self.env.active()) {
            menu = menu
                .item("close", "关闭面板", |v, _, cx| v.close_panel(cx))
                .danger();
        }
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
            if v.owner.is_some() {
                let target = match profile {
                    Some(profile_id) => qterm_runtime::Target::Ssh {
                        profile_id,
                        auth,
                        directory,
                    },
                    None => qterm_runtime::Target::Local {
                        directory: directory.map(Into::into),
                    },
                };
                return v.replace_floating_connection(Some(target), cx);
            }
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
        self.request_panel_close(&id, cx)
    }
}

fn workspace_digit(key: &str) -> Option<usize> {
    match key.as_bytes() {
        [n @ b'1'..=b'9'] => Some((n - b'1') as usize),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::workspace_digit;
    #[test]
    fn workspace_keys_are_one_based() {
        assert_eq!(workspace_digit("1"), Some(0));
        assert_eq!(workspace_digit("9"), Some(8));
        for key in ["0", "10", "f1", "a"] {
            assert_eq!(workspace_digit(key), None);
        }
    }
}
