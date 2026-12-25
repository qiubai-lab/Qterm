//! Inline Git commit message input sharing editing and IME rules with dialog fields.
use super::Workbench;
use crate::{
    design::{radius, size, space},
    workspace::model::Action as WorkspaceAction,
};
use gpui::{prelude::*, *};
use qterm_protocol::git::RemoteGitActionDto as GitAction;
use std::{cell::RefCell, rc::Rc};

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
        let mut range = field.range();
        let mut value = field.value().replace(['\r', '\n'], " ");
        let mut cursor = field.cursor;
        if active && !self.marked.is_empty() {
            value.replace_range(range.clone(), &self.marked);
            cursor = range.start + self.marked.len();
            range.end = cursor;
        }
        let empty = value.is_empty();
        if empty {
            value = field.label.clone();
        }
        let font_px = (self.env.settings.appearance.git_font_size.pixels() as f32 - 1.0).max(10.0);
        let line_h = (font_px * 1.45).ceil().max(16.0);
        let entity = cx.weak_entity();
        let hit = Rc::new(RefCell::new(None));
        let measured = hit.clone();
        let line = canvas(
            move |bounds, w, cx| {
                let run = w.text_style().to_run(value.len());
                let line = w
                    .text_system()
                    .shape_line(value.into(), px(font_px), &[run], None);
                let caret = line.x_for_index(cursor);
                let x = bounds.left() - (caret + px(3.) - bounds.size.width).max(px(0.));
                let rect = Bounds::new(
                    point(x + caret, bounds.top()),
                    size(px(1.), bounds.size.height),
                );
                if active {
                    let _ = entity.update(cx, |view, _| view.caret = Some(rect));
                }
                *measured.borrow_mut() = Some((x, line.clone()));
                (line, x, rect)
            },
            move |bounds, (line, x, caret), w, cx| {
                w.with_content_mask(Some(ContentMask { bounds }), |w| {
                    if !range.is_empty() {
                        let selection = Bounds::from_corners(
                            point(x + line.x_for_index(range.start), bounds.top()),
                            point(x + line.x_for_index(range.end), bounds.bottom()),
                        );
                        w.paint_quad(fill(selection, rgb(t.selection)));
                    }
                    let _ = line.paint(
                        point(x, bounds.top()),
                        bounds.size.height,
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                    if active {
                        w.paint_quad(fill(caret, rgb(t.cursor)));
                    }
                });
            },
        )
        .w_full()
        .h(px(line_h));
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
            .text_color(rgb(if empty { t.dim } else { t.text }))
            .text_size(px(font_px))
            .line_height(px(line_h))
            .child(line)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    v.focus_git_commit_input(&block, cx);
                    if let Some(state) = v.env.tools.get_mut(&block)
                        && let Some((x, line)) = hit.borrow().as_ref()
                    {
                        let field = &mut state.git.commit_message;
                        let index = line.closest_index_for_x(e.position.x - *x);
                        field.cursor = field
                            .value()
                            .floor_char_boundary(index.min(field.value().len()));
                        if e.click_count >= 2 {
                            field.anchor = 0;
                            field.cursor = field.value().len();
                        } else if !e.modifiers.shift {
                            field.anchor = field.cursor;
                        }
                        cx.notify();
                    }
                }),
            )
            .into_any_element()
    }
}
