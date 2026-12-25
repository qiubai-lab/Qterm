//! ConPTY owns a screen-sized backing buffer. When rows are added it
//! repaints from the top, without bringing any scrollback back into view.
use super::{Dimensions, Screen, Scroll, Size, TermMode};
use alacritty_terminal::{
    grid::Grid,
    index::{Column, Line},
    term::cell::{Cell, Flags},
};

impl Screen {
    /// Keep the main buffer's visible origin when the Windows PTY grows.
    /// Never infer a repaint by matching output: identical rows are data.
    pub fn resize_conpty(&mut self, size: Size) {
        let size = Size::new(size.columns, size.rows);
        let pulled = size
            .rows
            .saturating_sub(self.size.rows)
            .min(self.term.grid().history_size());
        if pulled > 0 && !self.term.mode().contains(TermMode::ALT_SCREEN) {
            let grid = self.term.grid();
            let offset = grid.display_offset();
            let cursor = grid.cursor.point.line;
            let saved = grid.saved_cursor.point.line;
            let vi = self.term.vi_mode_cursor;
            let selection = self.term.selection.take();
            // Resize height independently. The normal resize borrows up to
            // 'pulled' history rows. Return exactly those rows before reflow.
            self.resize(Size::new(self.size.columns, size.rows));
            let grid = self.term.grid_mut();
            let template = std::mem::take(&mut grid.cursor.template);
            grid.scroll_up(&(Line(0)..Line(size.rows as i32)), pulled);
            grid.cursor.template = template;
            grid.cursor.point.line = cursor;
            grid.saved_cursor.point.line = saved;
            grid.scroll_display(Scroll::Delta(offset as i32 - grid.display_offset() as i32));
            self.term.selection = selection;
            self.term.vi_mode_cursor = vi;
        }
        if size.columns > self.size.columns && !self.term.mode().contains(TermMode::ALT_SCREEN) {
            self.resize(Size::new(self.size.columns, size.rows));
            if self.term.grid().history_size() > 0 {
                self.widen_conpty(size);
                return;
            }
        }
        if size.columns < self.size.columns && !self.term.mode().contains(TermMode::ALT_SCREEN) {
            self.resize(Size::new(self.size.columns, size.rows));
            let used = used_viewport_rows(self.term.grid(), size.rows);
            if used < size.rows {
                self.shrink_conpty(size, used);
                return;
            }
        }
        self.resize(size);
    }

    // Alacritty's shrink_columns preserves trailing blank viewport rows and pushes
    // newly wrapped lines into scrollback history even when the screen isn't full.
    // Windows ConPTY wraps downward into those blank rows instead, then repaints
    // from row 0—which would duplicate the top line and activate a phantom scrollbar.
    fn shrink_conpty(&mut self, size: Size, used: usize) {
        let old_cols = self.size.columns;
        let max_history = used.saturating_mul(old_cols);
        let grid = self.term.grid_mut();
        let had_history = grid.history_size() > 0;
        let wrapped = if had_history {
            let boundary = &mut grid[Line(-1)][Column(old_cols - 1)].flags;
            let was = boundary.contains(Flags::WRAPLINE);
            boundary.remove(Flags::WRAPLINE);
            was
        } else {
            false
        };
        let mut visible = Grid::<Cell>::new(size.rows, old_cols, max_history);
        swap_viewport(grid, &mut visible, size.rows);
        self.resize(size);

        // Drop trailing blank rows before wrapping, then grow back so wrapped
        // lines fill the viewport downward before spilling into history.
        visible.resize(true, used, old_cols);
        visible.resize(true, used, size.columns);
        visible.resize(true, size.rows, size.columns);

        let overflow = visible.history_size();
        let grid = self.term.grid_mut();
        if overflow > 0 {
            let mut remaining = overflow;
            while remaining > 0 {
                let chunk = remaining.min(size.rows);
                for i in 0..chunk {
                    let src_line = Line(-((remaining - i) as i32));
                    std::mem::swap(&mut grid[Line(i as i32)], &mut visible[src_line]);
                }
                let template = std::mem::take(&mut grid.cursor.template);
                grid.scroll_up(&(Line(0)..Line(size.rows as i32)), chunk);
                grid.cursor.template = template;
                remaining -= chunk;
            }
        }
        swap_viewport(grid, &mut visible, size.rows);
        if wrapped && overflow == 0 && grid.history_size() != 0 {
            grid[Line(-1)][Column(size.columns - 1)]
                .flags
                .insert(Flags::WRAPLINE);
        }
    }

    // Alacritty normally fills space freed by merged soft wraps from history.
    // Windows reflows only the visible buffer instead. Move (don't clone)
    // its rows into a zero-history grid for the duration of the reflow.
    fn widen_conpty(&mut self, size: Size) {
        let grid = self.term.grid_mut();
        let boundary = &mut grid[Line(-1)][Column(self.size.columns - 1)].flags;
        let wrapped = boundary.contains(Flags::WRAPLINE);
        boundary.remove(Flags::WRAPLINE);
        let mut visible = Grid::<Cell>::new(size.rows, self.size.columns, 0);
        swap_viewport(grid, &mut visible, size.rows);
        self.resize(size);
        visible.resize(true, size.rows, size.columns);
        let grid = self.term.grid_mut();
        swap_viewport(grid, &mut visible, size.rows);
        if wrapped && grid.history_size() != 0 {
            grid[Line(-1)][Column(size.columns - 1)]
                .flags
                .insert(Flags::WRAPLINE);
        }
    }
}

fn used_viewport_rows(grid: &Grid<Cell>, rows: usize) -> usize {
    let mut last = grid.cursor.point.line.0.max(0) as usize;
    for y in (last + 1..rows).rev() {
        if !grid[Line(y as i32)].is_clear() {
            last = y;
            break;
        }
    }
    (last + 1).clamp(1, rows)
}

fn swap_viewport(first: &mut Grid<Cell>, second: &mut Grid<Cell>, rows: usize) {
    std::mem::swap(&mut first.cursor, &mut second.cursor);
    std::mem::swap(&mut first.saved_cursor, &mut second.saved_cursor);
    for y in 0..rows as i32 {
        std::mem::swap(&mut first[Line(y)], &mut second[Line(y)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Role;

    #[test]
    fn top_anchored_repaint_does_not_erase_history_on_growth() {
        let mut screen = Screen::new(Role::Desktop, Size::new(24, 3));
        screen.write(b"first\r\nrepeat\r\nrepeat\r\nfour\r\nfive\r\nsix");
        for rows in [5, 24] {
            screen.resize_conpty(Size::new(24, rows));
            let frame = screen.frame();
            assert_eq!(frame.history, 3);
            assert_eq!(frame.text(0).trim_end(), "four");
            assert_eq!(frame.cursor.unwrap().0.row, 2);
            screen.write(b"\x1b[H\x1b[Kfour\r\nfive\r\nsix\x1b[J");
            screen.select_all();
            let selection = screen.frame().selection.unwrap();
            assert_eq!(
                selection.trim_end(),
                "first\nrepeat\nrepeat\nfour\nfive\nsix"
            );
            screen.deselect();
        }
    }

    #[test]
    fn height_growth_preserves_scroll_position_and_selection() {
        let mut screen = Screen::new(Role::Desktop, Size::new(20, 3));
        screen.write(b"one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix");
        screen.search("two", 0);
        screen.scroll(1);
        let frame = screen.frame();
        assert!(frame.offset > 0);
        screen.resize_conpty(Size::new(20, 10));
        let grown = screen.frame();
        assert_eq!(grown.text(0), frame.text(0));
        assert_eq!(grown.offset, frame.offset);
        assert_eq!(grown.selection.as_deref(), Some("two"));
    }

    #[test]
    fn joining_visible_wraps_does_not_replace_older_history() {
        for rows in [4, 7] {
            let mut screen = Screen::new(Role::Desktop, Size::new(8, 4));
            screen.write(b"repeat\r\nrepeat\r\nthird\r\nabcdefghij\r\nvisible\r\nend");
            let before = screen.frame();
            assert!(before.wrapped[0]);
            assert_eq!(before.history, 3);
            screen.resize_conpty(Size::new(20, rows));
            assert_eq!(screen.frame().history, 3);
            assert_eq!(screen.frame().text(0).trim_end(), "abcdefghij");
            screen.write(b"\x1b[Habcdefghij\r\nvisible\r\nend\x1b[J");
            screen.select_all();
            let selected = screen.frame().selection.unwrap();
            assert_eq!(
                selected.trim_end(),
                "repeat\nrepeat\nthird\nabcdefghij\nvisible\nend"
            );
        }
    }

    #[test]
    fn widening_reflows_cjk_in_history_and_viewport_separately() {
        let mut screen = Screen::new(Role::Desktop, Size::new(6, 3));
        screen.write("中文测试\r\n代码示例\r\nend".as_bytes());
        assert_eq!(screen.frame().history, 2);
        screen.resize_conpty(Size::new(12, 3));
        assert_eq!(screen.frame().history, 1);
        assert_eq!(screen.frame().text(0).trim_end(), "代码示例");
        screen.select_all();
        assert_eq!(
            screen.frame().selection.unwrap().trim_end(),
            "中文测试\n代码示例\nend"
        );
    }

    #[test]
    fn resizing_alternate_screen_does_not_write_into_main_history() {
        let mut screen = Screen::new(Role::Desktop, Size::new(10, 3));
        screen.write(b"oldest\r\none\r\ntwo\r\nthree\x1b[?1049h\x1b[Halt-test");
        screen.resize_conpty(Size::new(25, 8));
        assert!(screen.frame().modes.alternate);
        assert_eq!(screen.frame().history, 0);
        screen.write(b"\x1b[?1049l");
        screen.select_all();
        let text = screen.frame().selection.unwrap();
        assert_eq!(text.trim_end(), "oldest\none\ntwo\nthree");
    }

    #[test]
    fn narrowing_uses_trailing_blank_rows_without_duplicating_top_line_or_activating_scrollbar() {
        let mut screen = Screen::new(Role::Desktop, Size::new(60, 12));
        screen.write(
            "Microsoft Windows [版本 10.0.26100.10251]\r\n(c) Microsoft Corporation。保留所有权利。\r\n\r\nC:\\Users\\Test>"
                .as_bytes(),
        );
        assert_eq!(screen.frame().history, 0);

        // Narrow below line width: lines wrap downward into blank rows, history stays 0.
        screen.resize_conpty(Size::new(30, 12));
        let narrow = screen.frame();
        assert_eq!(narrow.history, 0);
        assert_eq!(narrow.offset, 0);
        assert!(narrow.text(0).starts_with("Microsoft Windows"));

        // ConPTY repaints from top after resize, then user widens back.
        screen.write(
            "\x1b[HMicrosoft Windows [版本 10.0.26100.10251]\r\n(c) Microsoft Corporation。保留所有权利。\r\n\r\nC:\\Users\\Test>\x1b[J"
                .as_bytes(),
        );
        screen.resize_conpty(Size::new(60, 12));
        let restored = screen.frame();
        assert_eq!(restored.history, 0);
        assert_eq!(
            restored.text(0).trim_end(),
            "Microsoft Windows [版本 10.0.26100.10251]"
        );
        assert!(
            restored
                .text(1)
                .trim_end()
                .starts_with("(c) Microsoft Corporation")
        );
    }

    #[test]
    fn narrowing_spills_only_true_overflow_into_history() {
        let mut screen = Screen::new(Role::Desktop, Size::new(20, 4));
        screen.write(b"12345678901234567890\r\nabcdefghij\r\nprompt>");
        assert_eq!(screen.frame().history, 0);
        // At 5 cols: 20->4 rows, 10->2 rows, 7->2 rows = 8 rows total in a 4-row viewport => 4 history rows.
        screen.resize_conpty(Size::new(5, 4));
        assert_eq!(screen.frame().history, 4);
        screen.select_all();
        assert_eq!(
            screen.frame().selection.unwrap().trim_end(),
            "12345678901234567890\nabcdefghij\nprompt>"
        );
    }
}
