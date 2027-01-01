//! Encode current state for protocol v1. Do not replay output history: it can
//! contain OSC writes, terminal queries, notifications and other side effects.
use std::fmt::Write;

use crate::{Screen, http_link};
use alacritty_terminal::{
    grid::{Dimensions, Grid},
    index::{Column, Line},
    term::{
        TermMode as Mode,
        cell::{Cell, Flags},
    },
    vte::ansi::{Color, CursorShape},
};

const MAX_BYTES: usize = 5 * 1024 * 1024;
const ATTRS: Flags = Flags::BOLD
    .union(Flags::DIM)
    .union(Flags::ITALIC)
    .union(Flags::ALL_UNDERLINES)
    .union(Flags::INVERSE)
    .union(Flags::HIDDEN)
    .union(Flags::STRIKEOUT);

impl Screen {
    /// Snapshot a retained screen. Borrowing both buffers through Alacritty's
    /// public swap API preserves the live alternate contents and primary cursor.
    pub fn snapshot(&mut self) -> Option<String> {
        let mut out = String::new();
        self.snapshot_colors(&mut out);
        let mode = *self.term.mode();
        if mode.contains(Mode::ALT_SCREEN) {
            let alternate = self.term.grid().clone();
            self.term.swap_alt();
            let primary = draw_grid(&mut out, self.term.grid());
            self.term.swap_alt();
            *self.term.grid_mut() = alternate;
            primary?;
            out.push_str("\x1b[?1049h\x1b[2J\x1b[H");
        }
        draw_grid(&mut out, self.term.grid())?;
        let grid = self.term.grid();
        let (top, bottom) = self.region.unwrap_or((1, grid.screen_lines()));
        if self.region.is_some() {
            write!(out, "\x1b[{top};{bottom}r").ok()?;
        }
        if mode.contains(Mode::ORIGIN) {
            out.push_str("\x1b[?6h");
        }
        if self.region.is_some() || mode.contains(Mode::ORIGIN) {
            position(
                &mut out,
                &grid.cursor,
                if mode.contains(Mode::ORIGIN) {
                    top - 1
                } else {
                    0
                },
            );
        }
        for (flag, code, default) in [
            (Mode::SHOW_CURSOR, 25, true),
            (Mode::APP_CURSOR, 1, false),
            (Mode::LINE_WRAP, 7, true),
            (Mode::MOUSE_REPORT_CLICK, 1000, false),
            (Mode::MOUSE_DRAG, 1002, false),
            (Mode::MOUSE_MOTION, 1003, false),
            (Mode::FOCUS_IN_OUT, 1004, false),
            (Mode::UTF8_MOUSE, 1005, false),
            (Mode::SGR_MOUSE, 1006, false),
            (Mode::BRACKETED_PASTE, 2004, false),
        ] {
            if mode.contains(flag) != default {
                write!(out, "\x1b[?{code}{}", if default { 'l' } else { 'h' }).ok()?;
            }
        }
        if self.mouse_pixels {
            out.push_str("\x1b[?1016h");
        }
        self.activity.snapshot(&mut out);
        if mode.contains(Mode::APP_KEYPAD) {
            out.push_str("\x1b=");
        }
        if mode.contains(Mode::INSERT) {
            out.push_str("\x1b[4h");
        }
        if mode.contains(Mode::LINE_FEED_NEW_LINE) {
            out.push_str("\x1b[20h");
        }
        let style = self.term.cursor_style();
        let shape = match style.shape {
            CursorShape::Beam => 5,
            CursorShape::Underline => 3,
            _ => 1,
        };
        write!(out, "\x1b[{} q", shape + u8::from(!style.blinking)).ok()?;
        (out.len() <= MAX_BYTES).then_some(out)
    }
}

fn position(out: &mut String, cursor: &alacritty_terminal::grid::Cursor<Cell>, origin: usize) {
    let row = (cursor.point.line.0 as usize).saturating_sub(origin) + 1;
    let col = cursor.point.column.0 + 1;
    write!(out, "\x1b[{row};{col}H").unwrap();
}

fn draw_grid(out: &mut String, grid: &Grid<Cell>) -> Option<()> {
    let last = grid.columns() - 1;
    let mut previous = &Cell::default();
    let mut link = None;
    let mut continuation = false;
    for row in -(grid.history_size() as i32)..grid.screen_lines() as i32 {
        if row != -(grid.history_size() as i32) && !continuation {
            out.push_str("\x1b[0m\r\n");
            previous = &EMPTY;
        }
        let line = &grid[Line(row)];
        let wraps = line[Column(last)].flags.contains(Flags::WRAPLINE);
        let end = if wraps {
            last + 1
        } else {
            (0..=last)
                .rfind(|&i| line[Column(i)] != EMPTY)
                .map_or(0, |i| i + 1)
        };
        for x in 0..end {
            let cell = &line[Column(x)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            let current = cell.hyperlink();
            if current != link {
                if link.is_some() {
                    out.push_str("\x1b]8;;\x1b\\");
                }
                if let Some(uri) = current.as_ref().and_then(|l| http_link(l.uri())) {
                    write!(out, "\x1b]8;;{uri}\x1b\\").ok()?;
                }
                link = current;
            }
            if previous.fg != cell.fg
                || previous.bg != cell.bg
                || previous.flags & ATTRS != cell.flags & ATTRS
                || previous.underline_color() != cell.underline_color()
            {
                style(out, cell);
            }
            if !cell.c.is_control() {
                out.push(cell.c);
            }
            if let Some(extra) = cell.zerowidth() {
                out.extend(extra.iter().filter(|c| !c.is_control()));
            }
            if out.len() > MAX_BYTES {
                return None;
            }
            previous = cell;
        }
        continuation = wraps;
    }
    if link.is_some() {
        out.push_str("\x1b]8;;\x1b\\");
    }
    style(out, &grid.saved_cursor.template);
    position(out, &grid.saved_cursor, 0);
    out.push_str("\x1b7");
    position(out, &grid.cursor, 0);
    // Reprint the last character to restore deferred autowrap at the margin.
    if grid.cursor.input_needs_wrap {
        let line = &grid[grid.cursor.point.line];
        let wide = line[Column(last)].flags.contains(Flags::WIDE_CHAR_SPACER);
        if wide {
            out.push_str("\x1b[D");
        }
        let cell = &line[Column(last - usize::from(wide))];
        style(out, cell);
        out.push(cell.c);
        if let Some(extra) = cell.zerowidth() {
            out.extend(extra);
        }
    }
    style(out, &grid.cursor.template);
    Some(())
}

const EMPTY: Cell = Cell {
    c: ' ',
    fg: Color::Named(alacritty_terminal::vte::ansi::NamedColor::Foreground),
    bg: Color::Named(alacritty_terminal::vte::ansi::NamedColor::Background),
    flags: Flags::empty(),
    extra: None,
};

fn style(out: &mut String, cell: &Cell) {
    out.push_str("\x1b[0");
    for (flag, code) in [
        (Flags::BOLD, "1"),
        (Flags::DIM, "2"),
        (Flags::ITALIC, "3"),
        (Flags::UNDERLINE, "4"),
        (Flags::DOUBLE_UNDERLINE, "4:2"),
        (Flags::UNDERCURL, "4:3"),
        (Flags::DOTTED_UNDERLINE, "4:4"),
        (Flags::DASHED_UNDERLINE, "4:5"),
        (Flags::INVERSE, "7"),
        (Flags::HIDDEN, "8"),
        (Flags::STRIKEOUT, "9"),
    ] {
        if cell.flags.contains(flag) {
            out.push(';');
            out.push_str(code);
        }
    }
    color(out, 38, cell.fg);
    color(out, 48, cell.bg);
    if let Some(underline) = cell.underline_color() {
        color(out, 58, underline);
    }
    out.push('m');
}

fn color(out: &mut String, op: usize, color: Color) {
    match color {
        Color::Indexed(idx) => write!(out, ";{op};5;{idx}").unwrap(),
        Color::Named(name) if (name as usize) < 16 => {
            let i = name as usize;
            let base = if op == 38 { 30 } else { 40 };
            write!(out, ";{}", base + if i < 8 { i } else { i + 52 }).unwrap();
        }
        Color::Spec(c) => write!(out, ";{op};2;{};{};{}", c.r, c.g, c.b).unwrap(),
        _ => {}
    }
}
