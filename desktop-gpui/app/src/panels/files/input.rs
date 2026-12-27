//! Inline fields share editing and clipboard rules with the dialog inputs.
use super::{Files, Workbench};
use crate::{
    dialogs::Field,
    theme::mono,
    ui::{icon, tool},
    workspace::model::Action,
};
use gpui::{prelude::*, *};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Path,
    Filter,
    Search,
}

pub(super) struct Input {
    pub target: Target,
    pub(super) field: Field,
}

impl Input {
    pub(super) fn new(target: Target, value: String) -> Self {
        let label = match target {
            Target::Path => "路径",
            Target::Filter => "筛选文件名",
            Target::Search => "搜索文件内容",
        };
        Self {
            target,
            field: Field::new(label, value, false),
        }
    }
}

impl Files {
    pub(super) fn filter_input(&self) -> Option<&Input> {
        self.input.as_ref().filter(|i| i.target == Target::Filter)
    }

    fn update_input(&mut self) {
        let Some(input) = &self.input else { return };
        let value = input.field.value();
        match input.target {
            Target::Filter if self.filter != value => {
                self.filter = value.to_owned();
                self.rebuild();
            }
            Target::Search => {
                if let Some(editor) = &mut self.editor
                    && editor.search != value
                {
                    editor.search = value.to_owned();
                    editor.find_match(false, true);
                }
            }
            _ => {}
        }
    }
}

impl Workbench {
    pub(super) fn toggle_file_filter(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(state) = self.env.tools.get(id) else {
            return;
        };
        if state.files.filter_input().is_some() {
            self.finish_input(id, true, false, cx);
        } else {
            self.focus_file_input(id, Target::Filter, state.files.filter.clone(), cx);
        }
    }

    pub(super) fn focus_file_input(
        &mut self,
        id: &str,
        target: Target,
        value: String,
        cx: &mut Context<Self>,
    ) {
        self.change(Action::Focus(id.to_owned()), cx);
        self.marked.abandon();
        let Some(state) = self.env.tools.get_mut(id) else {
            return;
        };
        let mut input = Input::new(target, value);
        if target != Target::Path {
            input.field.anchor = 0;
        }
        state.files.input = Some(input);
        cx.notify();
    }
    pub(super) fn file_input_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let id = self.env.active().to_owned();
        let Some(state) = self.env.tools.get_mut(&id) else {
            return false;
        };
        let Some(input) = &mut state.files.input else {
            return false;
        };
        input.field.insert(text);
        state.files.update_input();
        cx.notify();
        true
    }
    fn finish_input(&mut self, id: &str, cancel: bool, reverse: bool, cx: &mut Context<Self>) {
        self.marked.abandon();
        let Some(state) = self.env.tools.get_mut(id) else {
            return;
        };
        let files = &mut state.files;
        let Some(input) = files.input.as_ref() else {
            return;
        };
        match input.target {
            Target::Path if !cancel => {
                let path = input.field.value().to_owned();
                if !path.is_empty() {
                    self.browse(id, path, cx);
                }
                return;
            }
            Target::Filter if cancel && !files.filter.is_empty() => {
                files.filter.clear();
                files.rebuild();
            }
            Target::Search if !cancel => {
                if let Some(doc) = &mut files.editor {
                    doc.find_match(reverse, false);
                }
                cx.notify();
                return;
            }
            _ => {}
        }
        files.input = None;
        cx.notify();
    }

    pub(super) fn file_input_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let id = self.env.active().to_owned();
        let Some(state) = self.env.tools.get_mut(&id) else {
            return false;
        };
        let Some(input) = &mut state.files.input else {
            return false;
        };
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        match key {
            "enter" | "return" | "escape" => self.finish_input(&id, key == "escape", m.shift, cx),
            "f3" if input.target == Target::Search => self.finish_input(&id, false, m.shift, cx),
            _ if input.field.key(key, m, cx) => {
                state.files.update_input();
                cx.notify();
            }
            _ => return false,
        }
        true
    }

    pub(super) fn file_input(&self, id: &str, input: &Input, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let field = &input.field;
        let active = self.env.active() == id
            && self.env.tools[id]
                .files
                .input
                .as_ref()
                .is_some_and(|i| i.target == input.target)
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
        let target = input.target;
        let font_px = if target == Target::Path {
            self.env.settings.appearance.file_browser_font_size.pixels() as f32
        } else {
            crate::design::Type::BODY_SM.size
        };
        let line_h = (font_px * 1.35).ceil().max(16.);
        let entity = cx.weak_entity();
        let hit = Rc::new(RefCell::new(None));
        let measured = hit.clone();
        let caret_rect = Rc::new(RefCell::new(None::<Bounds<Pixels>>));
        let measured_caret = caret_rect.clone();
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
                    size(px(1.5), bounds.size.height),
                );
                if active {
                    let _ = entity.update(cx, |view, _| view.caret = Some(rect));
                }
                *measured.borrow_mut() = Some((x, line.clone()));
                *measured_caret.borrow_mut() = Some(rect);
                (line, x)
            },
            move |bounds, (line, x), w, cx| {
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
                });
            },
        )
        .w_full()
        .h(px(line_h));
        let reduced_motion = cx.reduce_motion();
        let caret_overlay = active.then(|| {
            let caret_color = t.file_active_marker;
            let blink_id = SharedString::from(format!(
                "file-input-caret-{id}-{}-{}",
                field.cursor,
                field.value().len()
            ));
            div()
                .absolute()
                .inset_0()
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, w, _| {
                            if let Some(rect) = *caret_rect.borrow() {
                                w.with_content_mask(Some(ContentMask { bounds }), |w| {
                                    w.paint_quad(fill(rect, rgb(caret_color)));
                                });
                            }
                        },
                    )
                    .size_full(),
                )
                .with_animation(
                    blink_id,
                    Animation::new(Duration::from_millis(1060)).repeat(),
                    move |el, delta| {
                        let visible = reduced_motion || delta < 0.54;
                        el.opacity(if visible { 1.0 } else { 0.0 })
                    },
                )
        });
        let block = id.to_owned();
        let button_key = id.to_owned();
        let mut bar = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(crate::design::space::SM))
            .h(px(crate::design::size::ROW))
            .pl(px(crate::design::space::MD))
            .pr(px(crate::design::space::XS))
            .rounded(px(crate::design::radius::MD))
            .border_1()
            .border_color(rgb(if active { t.focus } else { t.border }))
            .when(active, |d| d.shadow(t.input_focus_shadow()))
            .bg(rgb(t.control_bg()))
            .child(icon(
                if target == Target::Path {
                    "files"
                } else {
                    "search"
                },
                crate::design::size::ICON_XS,
                if active { t.accent } else { t.muted },
            ))
            .child(
                div()
                    .id(SharedString::from(format!("file-field-{id}")))
                    .role(Role::TextInput)
                    .aria_label(field.label.clone())
                    .aria_value(field.value().to_owned())
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .cursor_text()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .font_family(mono())
                    .text_color(rgb(if empty { t.dim } else { t.text }))
                    .text_size(px(font_px))
                    .line_height(px(line_h))
                    .child(line)
                    .when_some(caret_overlay, |d, overlay| d.child(overlay))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.marked.abandon();
                            if let Some(input) = v
                                .env
                                .tools
                                .get_mut(&block)
                                .and_then(|s| s.files.input.as_mut())
                                && let Some((x, line)) = hit.borrow().as_ref()
                            {
                                let field = &mut input.field;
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
                    ),
            );
        if target == Target::Search {
            if let Some(editor) = &self.env.tools[id].files.editor {
                bar = bar.child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(t.muted))
                        .child(editor.match_label()),
                );
            }
            for (reverse, label) in [(true, "↑"), (false, "↓")] {
                let block = id.to_owned();
                bar = bar.child(
                    tool(format!("find-{id}-{label}"), "", label, t, false)
                        .aria_label(if reverse { "上一项" } else { "下一项" })
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.finish_input(&block, false, reverse, cx)
                        })),
                );
            }
        }
        if target == Target::Path {
            let block = id.to_owned();
            bar = bar.child(tool(format!("go-{id}"), "forward", "", t, false).on_click(
                cx.listener(move |v, _, _, cx| v.finish_input(&block, false, false, cx)),
            ));
        }
        bar.child(
            tool(format!("clear-field-{id}"), "close", "", t, false).on_click(
                cx.listener(move |v, _, _, cx| v.finish_input(&button_key, true, false, cx)),
            ),
        )
        .into_any_element()
    }
}
