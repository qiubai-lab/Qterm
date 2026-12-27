//! Inline Git commit message input sharing editing and IME rules with dialog fields.
use super::Workbench;
use crate::{
    design::{radius, size, space},
    workspace::model::Action as WorkspaceAction,
};
use gpui::{prelude::*, *};
use qterm_protocol::git::RemoteGitActionDto as GitAction;

impl Workbench {
    pub(super) fn focus_git_commit_input(&mut self, id: &str, cx: &mut Context<Self>) {
        self.change(WorkspaceAction::Focus(id.to_owned()), cx);
        self.marked.abandon();
        if let Some(state) = self.env.tools.get_mut(id) {
            state.git.commit_focused = true;
            cx.notify();
        }
    }

    pub(crate) fn git_input_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let id = self.env.active().to_owned();
        let Some(state) = self.env.tools.get_mut(&id) else {
            return false;
        };
        if !state.git.commit_focused {
            return false;
        }
        state.git.commit_message.insert(text);
        cx.notify();
        true
    }

    pub(crate) fn git_input_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let id = self.env.active().to_owned();
        let Some(state) = self.env.tools.get_mut(&id) else {
            return false;
        };
        if !state.git.commit_focused {
            return false;
        }
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        let accel = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        match key {
            "escape" => {
                self.marked.abandon();
                state.git.commit_focused = false;
                cx.notify();
                true
            }
            "enter" | "return" if accel => {
                self.marked.abandon();
                let message = state.git.commit_message.value().trim().to_owned();
                let can_commit = state.git.snapshot.as_ref().is_some_and(|s| {
                    !s.merge_in_progress
                        && !s.changes.iter().any(|c| c.conflict)
                        && s.changes.iter().any(|c| c.staged)
                });
                let repo = state
                    .git
                    .snapshot
                    .as_ref()
                    .map(|s| s.repository_path.clone());
                if can_commit
                    && !message.is_empty()
                    && let Some(repository) = repo
                {
                    self.git_operation(
                        &id,
                        GitAction::Commit {
                            repository,
                            message,
                        },
                        cx,
                    );
                }
                true
            }
            "enter" | "return" => true,
            _ if state.git.commit_message.key(key, m, cx) => {
                cx.notify();
                true
            }
            _ => false,
        }
    }

    pub(super) fn git_commit_input(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let state = &self.env.tools[id].git;
        let field = &state.commit_message;
        let active = state.commit_focused
            && self.env.active() == id
            && !self.tab_ui.editing()
            && self.dialogs.is_empty()
            && self.popover.is_none()
            && self.active;
        let font_px = (self.app_settings.appearance.git_font_size.pixels() as f32 - 1.0).max(10.0);
        let line_h = (font_px * 1.45).ceil().max(16.0);
        let mut line = self.field_line(field, active);
        line.placeholder = &field.label;
        line.height = line_h;
        line.caret_color = t.cursor;
        let block = id.to_owned();
        div()
            .id(SharedString::from(format!("git-commit-input-{id}")))
            .role(Role::TextInput)
            .aria_label("提交消息")
            .aria_value(field.value().to_owned())
            .w_full()
            .h(px(size::CONTROL_MD + 2.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .px(px(space::MD))
            .rounded(px(radius::MD))
            .bg(rgb(t.canvas))
            .border_1()
            .border_color(rgb(if active { t.focus } else { t.border }))
            .when(active, |d| d.shadow(t.input_focus_shadow()))
            .cursor_text()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_color(rgb(t.text))
            .text_size(px(font_px))
            .line_height(px(line_h))
            .child(line.render(cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    v.focus_git_commit_input(&block, cx);
                    v.press_field(
                        e,
                        |v| {
                            let id = v.env.active().to_owned();
                            let git = &mut v.env.tools.get_mut(&id)?.git;
                            git.commit_focused.then_some(&mut git.commit_message)
                        },
                        cx,
                    );
                }),
            )
            .into_any_element()
    }
}
