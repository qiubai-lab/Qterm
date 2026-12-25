use super::input::{self, Mouse};
use crate::{dialogs::Dialog, workbench::Workbench, workspace::model::Action};
use gpui::{
    Context, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollEvent, Window,
};
use qterm_runtime::Edit;
use qterm_terminal::{MouseMode, Position, SelectionKind};
pub struct Selection {
    id: String,
    last: Position,
}

impl Workbench {
    fn report(
        &mut self,
        action: Mouse,
        point: Point<Pixels>,
        mods: Modifiers,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = self.env.pane() else {
            return false;
        };
        let Some(g) = p.grid else { return false };
        if let Some(bytes) = input::mouse(p.modes(), action, mods, g.hit(point), g.offset(point)) {
            self.send(bytes, cx);
            true
        } else {
            false
        }
    }

    pub fn down(
        &mut self,
        id: &str,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.env.locked || !self.dialogs.is_empty() {
            return;
        }
        self.change(Action::Focus(id.to_owned()), cx);
        window.focus(&self.focus, cx);
        if self.report(
            Mouse::Press(event.button),
            event.position,
            event.modifiers,
            cx,
        ) {
            return;
        }
        let Some(pane) = self.env.pane() else { return };
        let Some(grid) = pane.grid else { return };
        let pos = grid.hit(event.position);
        if event.button == MouseButton::Right {
            self.context_menu(cx);
        } else if event.button == MouseButton::Middle {
            self.paste(cx);
        } else if event.button == MouseButton::Left {
            if (event.modifiers.control || event.modifiers.platform)
                && let Some(url) = pane.frame.as_ref().and_then(|f| f.link_at(pos))
            {
                let generation = pane.generation();
                self.show(
                    Dialog::new("在系统浏览器中打开链接？")
                        .description(url.clone())
                        .footer()
                        .action("close", "取消", |_, _, _, _| {})
                        .primary_action("externalLink", "打开链接", move |view, _, _, cx| {
                            if generation.is_some()
                                && view.env.pane().and_then(super::Pane::generation) == generation
                            {
                                cx.open_url(&url);
                            }
                        }),
                    cx,
                );
                return;
            }
            let kind = match event.click_count {
                2 => SelectionKind::Word,
                3.. => SelectionKind::Line,
                _ if event.modifiers.alt => SelectionKind::Rectangle,
                _ => SelectionKind::Simple,
            };
            self.edit(Edit::Select(pos, kind));
            self.selection = Some(Selection {
                id: id.into(),
                last: pos,
            });
        }
    }
    pub fn motion(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.env.locked || !self.dialogs.is_empty() {
            return;
        }
        let Some(g) = self.env.pane().and_then(|p| p.grid) else {
            return;
        };
        if let Some(sel) = &mut self.selection {
            if sel.id != self.env.active() || event.pressed_button != Some(MouseButton::Left) {
                self.selection = None;
                return;
            }
            let pos = g.hit(event.position);
            if pos != sel.last {
                sel.last = pos;
                self.edit(Edit::Extend(pos));
            }
        } else if g.bounds.contains(&event.position) {
            self.report(
                Mouse::Motion(event.pressed_button),
                event.position,
                event.modifiers,
                cx,
            );
        }
    }
    pub fn up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if self.selection.take().is_some() || self.env.locked || !self.dialogs.is_empty() {
            return;
        }
        if self
            .env
            .pane()
            .and_then(|p| p.grid)
            .is_some_and(|g| g.bounds.contains(&event.position))
        {
            self.report(
                Mouse::Release(event.button),
                event.position,
                event.modifiers,
                cx,
            );
        }
    }
    pub fn wheel(&mut self, id: &str, event: &ScrollEvent, cx: &mut Context<Self>) {
        if self.env.locked || !self.dialogs.is_empty() {
            return;
        }
        let Some(pane) = self.env.panes.get_mut(id) else {
            return;
        };
        let Some(g) = pane.grid else { return };
        pane.scroll += event.delta.pixel_delta(g.height).y / g.height;
        let lines = pane.scroll.trunc().clamp(-60., 60.) as i32;
        if lines == 0 {
            return;
        }
        pane.scroll -= lines as f32;
        let modes = pane.modes();
        if modes.mouse != MouseMode::None && !event.modifiers.shift {
            if let Some(bytes) = input::mouse(
                modes,
                Mouse::Scroll(lines > 0),
                event.modifiers,
                g.hit(event.position),
                g.offset(event.position),
            ) && let Some(s) = &pane.session
                && let Err(error) = s.write(bytes.repeat(lines.unsigned_abs() as usize))
            {
                self.message(error, cx);
            }
        } else if modes.alternate && !event.modifiers.shift {
            let code = if lines > 0 { "\x1b[A" } else { "\x1b[B" };
            if let Some(s) = &pane.session
                && let Err(error) = s.write(code.repeat(lines.unsigned_abs() as usize))
            {
                self.message(error, cx);
            }
        } else if let Some(s) = &pane.session {
            s.edit(Edit::Scroll(lines));
            let has_history = pane.frame.as_ref().is_some_and(|f| f.history > 0);
            if has_history {
                self.poke_scroll(id.to_owned(), crate::workbench::ScrollSlot::Terminal, cx);
            }
        }
    }
}
