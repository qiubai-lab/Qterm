use crate::{Screen, Size};
use alacritty_terminal::{
    grid::{Dimensions, Scroll},
    index::{Column, Line, Point, Side},
    selection::{Selection, SelectionType},
    term::{
        TermMode,
        cell::{Cell as GridCell, Flags},
    },
    vte::ansi::{Color as AnsiColor, CursorShape, NamedColor},
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    #[default]
    Default,
    Palette(u8),
    Rgb(u32),
}

impl From<AnsiColor> for Color {
    fn from(value: AnsiColor) -> Self {
        match value {
            AnsiColor::Spec(rgb) => Self::Rgb(u32::from_be_bytes([0, rgb.r, rgb.g, rgb.b])),
            AnsiColor::Indexed(idx) => Self::Palette(idx),
            AnsiColor::Named(color) if (color as usize) < 16 => Self::Palette(color as u8),
            AnsiColor::Named(color)
                if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize)
                    .contains(&(color as usize)) =>
            {
                Self::Palette((color as usize - NamedColor::DimBlack as usize) as u8)
            }
            _ => Self::Default,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Position {
    pub row: usize,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Block,
    Underline,
    Bar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MouseMode {
    #[default]
    None,
    Click,
    Drag,
    Motion,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modes {
    pub alternate: bool,
    pub paste: bool,
    pub app_cursor: bool,
    pub focus: bool,
    pub mouse: MouseMode,
    pub sgr_mouse: bool,
    pub utf8_mouse: bool,
    pub pixel_mouse: bool,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Cell {
    pub ch: char,
    pub extra: Option<Arc<str>>,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub italic: bool,
    pub dim: bool,
    pub underline: bool,
    pub inverse: bool,
    pub strike: bool,
    pub wide: bool,
    pub spacer: bool,
    pub selected: bool,
    pub link: Option<Arc<str>>,
}

impl Cell {
    fn from_grid(c: &GridCell, selected: bool) -> Self {
        let hidden = c.flags.contains(Flags::HIDDEN);
        Self {
            ch: if hidden { ' ' } else { c.c },
            extra: c
                .zerowidth()
                .filter(|_| !hidden)
                .map(|z| Arc::from(z.iter().collect::<String>())),
            fg: c.fg.into(),
            bg: c.bg.into(),
            bold: c.flags.contains(Flags::BOLD),
            italic: c.flags.contains(Flags::ITALIC),
            dim: c.flags.contains(Flags::DIM),
            underline: c.flags.intersects(Flags::ALL_UNDERLINES),
            inverse: c.flags.contains(Flags::INVERSE),
            strike: c.flags.contains(Flags::STRIKEOUT),
            wide: c.flags.contains(Flags::WIDE_CHAR),
            spacer: c
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER),
            selected,
            link: c
                .hyperlink()
                .filter(|_| !hidden)
                .map(|link| Arc::from(link.uri())),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub size: Size,
    pub cells: Vec<Cell>,
    pub cursor: Option<(Position, Cursor)>,
    pub modes: Modes,
    pub offset: usize,
    pub history: usize,
    pub wrapped: Vec<bool>,
    pub selection: Option<String>,
}

impl Frame {
    pub fn row(&self, row: usize) -> &[Cell] {
        let first = row * self.size.columns;
        &self.cells[first..first + self.size.columns]
    }

    pub fn text(&self, row: usize) -> String {
        let mut text = String::new();
        for cell in self.row(row).iter().filter(|c| !c.spacer) {
            text.push(cell.ch);
            if let Some(extra) = &cell.extra {
                text.push_str(extra);
            }
        }
        text
    }

    pub fn link_at(&self, pos: Position) -> Option<String> {
        if pos.col >= self.size.columns || pos.row >= self.size.rows {
            return None;
        }
        if let Some(uri) = self.row(pos.row)[pos.col].link.as_deref() {
            return crate::http_link(uri);
        }
        let mut start = pos.row;
        while start > 0 && self.wrapped[start - 1] {
            start -= 1;
        }
        let mut end = pos.row;
        while end + 1 < self.size.rows && self.wrapped[end] {
            end += 1;
        }
        let mut word = String::new();
        let mut hit = false;
        for y in start..=end {
            for (x, cell) in self.row(y).iter().enumerate() {
                if !cell.spacer && (cell.ch.is_whitespace() || "<>\"'".contains(cell.ch)) {
                    if hit {
                        return crate::http_link(word.trim_end_matches(['.', ',', ')', ']', ';']));
                    }
                    word.clear();
                    continue;
                }
                if y == pos.row && x == pos.col {
                    hit = true;
                }
                if !cell.spacer {
                    word.push(cell.ch);
                }
            }
        }
        hit.then(|| crate::http_link(word.trim_end_matches(['.', ',', ')', ']', ';'])))?
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectionKind {
    Simple,
    Word,
    Line,
    Rectangle,
}

impl Screen {
    pub fn modes(&self) -> Modes {
        let m = self.term.mode();
        let mouse = if m.contains(TermMode::MOUSE_MOTION) {
            MouseMode::Motion
        } else if m.contains(TermMode::MOUSE_DRAG) {
            MouseMode::Drag
        } else if m.contains(TermMode::MOUSE_REPORT_CLICK) {
            MouseMode::Click
        } else {
            MouseMode::None
        };
        Modes {
            alternate: m.contains(TermMode::ALT_SCREEN),
            paste: m.contains(TermMode::BRACKETED_PASTE),
            app_cursor: m.contains(TermMode::APP_CURSOR),
            focus: m.contains(TermMode::FOCUS_IN_OUT),
            mouse,
            sgr_mouse: m.contains(TermMode::SGR_MOUSE),
            utf8_mouse: m.contains(TermMode::UTF8_MOUSE),
            pixel_mouse: self.mouse_pixels,
        }
    }

    pub fn frame(&self) -> Frame {
        let grid = self.term.grid();
        let offset = grid.display_offset();
        let selection = self
            .term
            .selection
            .as_ref()
            .and_then(|s| s.to_range(&self.term));
        let mut cells = Vec::with_capacity(self.size.columns * self.size.rows);
        let mut wrapped = Vec::with_capacity(self.size.rows);
        for y in 0..self.size.rows {
            let line = Line(y as i32 - offset as i32);
            for x in 0..self.size.columns {
                let point = Point::new(line, Column(x));
                cells.push(Cell::from_grid(
                    &grid[point],
                    selection.as_ref().is_some_and(|s| s.contains(point)),
                ));
            }
            wrapped.push(
                grid[line][Column(self.size.columns - 1)]
                    .flags
                    .contains(Flags::WRAPLINE),
            );
        }
        let point = grid.cursor.point;
        let row = point.line.0 as usize + offset;
        let shape = match self.term.cursor_style().shape {
            CursorShape::Beam => Cursor::Bar,
            CursorShape::Underline => Cursor::Underline,
            _ => Cursor::Block,
        };
        let cursor = (self.term.mode().contains(TermMode::SHOW_CURSOR) && row < self.size.rows)
            .then_some((
                Position {
                    row,
                    col: point.column.0,
                },
                shape,
            ));
        Frame {
            size: self.size,
            cells,
            offset,
            history: grid.history_size(),
            wrapped,
            modes: self.modes(),
            cursor,
            selection: self.term.selection_to_string(),
        }
    }

    fn point(&self, pos: Position) -> Point {
        let offset = self.term.grid().display_offset() as i32;
        Point::new(
            Line(pos.row.min(self.size.rows - 1) as i32 - offset),
            Column(pos.col.min(self.size.columns - 1)),
        )
    }

    pub fn select(&mut self, pos: Position, kind: SelectionKind) {
        let ty = match kind {
            SelectionKind::Simple => SelectionType::Simple,
            SelectionKind::Word => SelectionType::Semantic,
            SelectionKind::Line => SelectionType::Lines,
            SelectionKind::Rectangle => SelectionType::Block,
        };
        let anchor = self.point(pos);
        self.selection_anchor = Some((anchor, ty));
        self.term.selection = Some(Selection::new(ty, anchor, Side::Left));
    }

    pub fn extend(&mut self, pos: Position) {
        let point = self.point(pos);
        if let Some((anchor, ty)) = self.selection_anchor {
            let backwards = point < anchor;
            let mut selection =
                Selection::new(ty, anchor, if backwards { Side::Right } else { Side::Left });
            selection.update(point, if backwards { Side::Left } else { Side::Right });
            self.term.selection = Some(selection);
        } else if let Some(selection) = self.term.selection.as_mut() {
            selection.update(point, Side::Right);
        }
    }

    pub fn select_all(&mut self) {
        self.term.scroll_display(Scroll::Top);
        self.select(Position::default(), SelectionKind::Simple);
        self.live();
        self.extend(Position {
            row: self.size.rows - 1,
            col: self.size.columns - 1,
        });
    }

    pub fn deselect(&mut self) {
        self.term.selection = None;
        self.selection_anchor = None;
    }

    /// Search logical rows, including soft wraps, in terminal cell coordinates.
    pub fn search(&mut self, query: &str, index: isize) -> (usize, usize) {
        self.deselect();
        if query.is_empty() || query.len() > 4096 {
            return (0, 0);
        }
        let query = query.to_lowercase();
        let grid = self.term.grid();
        let mut matches = Vec::new();
        let mut text = String::new();
        let mut points = Vec::new();
        for y in -(grid.history_size() as i32)..self.size.rows as i32 {
            let line = &grid[Line(y)];
            for x in 0..self.size.columns {
                let cell = &line[Column(x)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                text.extend(cell.c.to_lowercase());
                if let Some(extra) = cell.zerowidth() {
                    text.extend(extra);
                }
                points.resize(text.len(), Point::new(Line(y), Column(x)));
            }
            if line[Column(self.size.columns - 1)]
                .flags
                .contains(Flags::WRAPLINE)
                && y + 1 != self.size.rows as i32
            {
                continue;
            }
            for (i, _) in text.match_indices(&query) {
                matches.push((points[i], points[i + query.len() - 1]));
                if matches.len() >= 100_000 {
                    break;
                }
            }
            if matches.len() >= 100_000 {
                break;
            }
            text.clear();
            points.clear();
        }
        if matches.is_empty() {
            return (0, 0);
        }
        let active = index.rem_euclid(matches.len() as isize) as usize;
        let (start, end) = matches[active];
        self.term.scroll_to_point(start);
        let mut selection = Selection::new(SelectionType::Simple, start, Side::Left);
        selection.update(end, Side::Right);
        self.term.selection = Some(selection);
        (active + 1, matches.len())
    }
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    use crate::{Role, Screen, Size};

    #[test]
    fn forward_and_backward_selection_both_include_column_zero() {
        let mut screen = Screen::new(Role::Desktop, Size::new(40, 6));
        screen.write(b"npm warn cleanup ]");

        // Drag right-to-left from col 17 back to col 0
        screen.select(Position { row: 0, col: 17 }, SelectionKind::Simple);
        screen.extend(Position { row: 0, col: 0 });
        assert_eq!(
            screen.frame().selection.as_deref(),
            Some("npm warn cleanup ]")
        );

        // Drag left-to-right from col 0 to col 17
        screen.select(Position { row: 0, col: 0 }, SelectionKind::Simple);
        screen.extend(Position { row: 0, col: 17 });
        assert_eq!(
            screen.frame().selection.as_deref(),
            Some("npm warn cleanup ]")
        );
    }
}
