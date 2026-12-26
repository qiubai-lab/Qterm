use super::{Pane, paint::GridBox};
use gpui::{CursorStyle, DispatchPhase, Hitbox, Modifiers, MouseMoveEvent, Pixels, Point, Window};
use qterm_terminal::{Frame, Link, MouseMode, Position};
use std::{ops::Range, sync::Arc};
use uuid::Uuid;

fn link_position(
    grid: GridBox,
    frame: &Frame,
    point: Point<Pixels>,
    mods: Modifiers,
) -> Option<Position> {
    // Mouse-aware applications own ordinary clicks. Allow a deliberate override
    // on a link. Leave Shift and Alt to the usual input/selection path.
    if mods.shift
        || mods.alt
        || (frame.modes.mouse != MouseMode::None && !mods.control && !mods.platform)
        || !grid.bounds.contains(&point)
    {
        return None;
    }
    let pos = grid.hit(point);
    // hit() clamps drag selection at the edges. Don't activate the last cell
    // from the unused fraction of a row or column.
    grid.cell(pos, 1).contains(&point).then_some(pos)
}

impl Pane {
    pub(super) fn pointer_link(
        &self,
        point: Point<Pixels>,
        mods: Modifiers,
    ) -> Option<(Uuid, Link)> {
        let frame = self.frame.as_ref()?;
        let pos = link_position(self.grid?, frame, point, mods)?;
        Some((self.generation()?, frame.link_span_at(pos)?))
    }
}

/// Use the very frame being painted. Re-evaluate after scrolling/output, even
/// when the pointer hasn't moved, and redraw only when crossing a link edge.
pub(super) fn hover(
    grid: GridBox,
    frame: &Arc<Frame>,
    hitbox: Hitbox,
    window: &mut Window,
) -> Range<usize> {
    let mut last = hitbox
        .is_hovered(window)
        .then(|| link_position(grid, frame, window.mouse_position(), window.modifiers()))
        .flatten();
    let cells = last
        .and_then(|p| frame.link_span_at(p))
        .map(|l| l.cells)
        .unwrap_or_default();
    if !cells.is_empty() {
        window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
    }
    let current = cells.clone();
    let frame = frame.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, _| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let next = if hitbox.is_hovered(window) && e.pressed_button.is_none() {
            link_position(grid, &frame, e.position, e.modifiers)
        } else {
            None
        };
        if next == last {
            return;
        }
        last = next;
        let changed = if current.is_empty() {
            next.is_some_and(|p| frame.link_span_at(p).is_some())
        } else {
            !next.is_some_and(|p| current.contains(&(p.row * frame.size.columns + p.col)))
        };
        if changed {
            window.refresh();
        }
    });
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, point, px, size};
    use qterm_terminal::{Role, Screen, Size};

    #[test]
    fn selection_modifiers_grid_padding_and_application_mouse_mode_are_respected() {
        let grid = GridBox {
            bounds: Bounds::new(point(px(4.), px(5.)), size(px(165.), px(29.))),
            advance: px(10.),
            height: px(20.),
            font_size: px(14.),
        };
        let mut screen = Screen::new(Role::Desktop, Size::new(16, 1));
        screen.write(b"http://localhost");
        let mut frame = screen.frame();
        let pos = Position { row: 0, col: 15 };
        let hit = grid.cell(pos, 1).center();
        let plain = Modifiers::default();
        assert_eq!(link_position(grid, &frame, hit, plain), Some(pos));
        for outside in [
            point(px(3.), hit.y),
            point(px(166.), hit.y),
            point(hit.x, px(26.)),
        ] {
            assert!(link_position(grid, &frame, outside, plain).is_none());
        }
        for mods in [
            Modifiers {
                shift: true,
                ..plain
            },
            Modifiers { alt: true, ..plain },
        ] {
            assert!(link_position(grid, &frame, hit, mods).is_none());
        }
        frame.modes.mouse = MouseMode::Drag;
        assert!(link_position(grid, &frame, hit, plain).is_none());
        for mods in [
            Modifiers {
                control: true,
                ..plain
            },
            Modifiers {
                platform: true,
                ..plain
            },
        ] {
            assert_eq!(link_position(grid, &frame, hit, mods), Some(pos));
        }
    }
}
