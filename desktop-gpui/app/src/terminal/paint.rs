use crate::theme::{Theme, mono_font};
use gpui::{
    App, Bounds, ContentMask, Font, Pixels, Point, StrikethroughStyle, TextAlign, TextRun,
    UnderlineStyle, Window, fill, point, px, rgb, size,
};
use qterm_terminal::{Cell, Cursor, Frame, Position, Size};

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct GridBox {
    pub bounds: Bounds<Pixels>,
    pub advance: Pixels,
    pub height: Pixels,
    pub font_size: Pixels,
}

impl GridBox {
    pub fn new(bounds: Bounds<Pixels>, font_size: u8, cx: &App) -> Self {
        let font_size = px(f32::from(font_size));
        let system = cx.text_system();
        let id = system.resolve_font(&mono_font());
        let advance = system
            .em_advance(id, font_size)
            .unwrap_or(font_size * 0.6)
            .max(px(4.));
        let height = (font_size * crate::design::TERMINAL_LINE_HEIGHT).ceil();
        Self {
            bounds,
            advance,
            height,
            font_size,
        }
    }

    pub fn size(self) -> Size {
        Size::new(
            (self.bounds.size.width / self.advance).floor() as usize,
            (self.bounds.size.height / self.height).floor() as usize,
        )
    }
    pub fn offset(self, point: Point<Pixels>) -> (usize, usize) {
        let p = point - self.bounds.origin;
        (f32::from(p.x) as usize, f32::from(p.y) as usize)
    }
    pub fn hit(self, point: Point<Pixels>) -> Position {
        let p = point - self.bounds.origin;
        let sz = self.size();
        Position {
            row: ((p.y / self.height).floor() as usize).min(sz.rows - 1),
            col: ((p.x / self.advance).floor() as usize).min(sz.columns - 1),
        }
    }
    pub fn cell(self, pos: Position, cols: usize) -> Bounds<Pixels> {
        let origin =
            self.bounds.origin + point(self.advance * pos.col as f32, self.height * pos.row as f32);
        Bounds::new(origin, size(self.advance * cols as f32, self.height))
    }
}

pub struct Paint<'a> {
    pub grid: GridBox,
    pub theme: Theme,
    pub frame: &'a Frame,
    pub hovered_link: std::ops::Range<usize>,
    pub focused: bool,
    pub cursor_visible: bool,
    pub marked: &'a str,
}

#[derive(Clone, Copy, PartialEq)]
struct Style {
    fg: u32,
    bg: u32,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    wide: bool,
}
impl Style {
    fn run(self, mut font: Font, len: usize) -> TextRun {
        if self.bold {
            font = font.bold()
        }
        if self.italic {
            font = font.italic()
        }
        TextRun {
            len,
            font,
            color: rgb(self.fg).into(),
            background_color: None,
            underline: self.underline.then_some(UnderlineStyle {
                thickness: px(1.),
                color: None,
                wavy: false,
            }),
            strikethrough: self.strike.then_some(StrikethroughStyle {
                thickness: px(1.),
                color: None,
            }),
        }
    }
}

impl Paint<'_> {
    fn style(&self, cell: &Cell, pos: Position) -> Style {
        let t = self.theme;
        let colors = &self.frame.colors;
        let mut fg = colors.resolve(cell.fg, colors.foreground);
        let mut bg = colors.resolve(cell.bg, colors.background);
        if cell.inverse {
            std::mem::swap(&mut fg, &mut bg)
        }
        if cell.dim && !t.high_contrast {
            fg = ((fg & 0xfefefe) >> 1) + ((bg & 0xfefefe) >> 1);
        }
        let hovered = self
            .hovered_link
            .contains(&(pos.row * self.frame.size.columns + pos.col));
        if hovered {
            fg = t.accent;
        }
        if cell.selected {
            bg = t.selection;
            fg = t.selection_foreground;
        }
        if self.focused
            && self.cursor_visible
            && self.frame.cursor == Some((pos, Cursor::Block))
            && self.marked.is_empty()
        {
            bg = colors.cursor;
            fg = colors.background;
        }
        Style {
            fg: t.readable(fg, bg),
            bg,
            bold: cell.bold,
            italic: cell.italic,
            underline: cell.underline || cell.link.is_some() || hovered,
            strike: cell.strike,
            wide: cell.wide,
        }
    }

    pub fn draw(&self, window: &mut Window, cx: &mut App) {
        let g = self.grid;
        window.with_content_mask(Some(ContentMask { bounds: g.bounds }), |window| {
            let face = mono_font();
            for y in 0..self.frame.size.rows.min(g.size().rows + 1) {
                let row = self.frame.row(y);
                let mut x = 0;
                while x < row.len() {
                    if row[x].spacer {
                        x += 1;
                        continue;
                    }
                    let start = Position { row: y, col: x };
                    let style = self.style(&row[x], start);
                    let step = if style.wide { 2 } else { 1 };
                    let mut text = String::new();
                    // Shape consecutive equal-width cells. Split at combining marks,
                    // fallback widths and style boundaries to retain exact hit testing.
                    while x < row.len()
                        && !row[x].spacer
                        && (x == start.col
                            || (row[x].extra.is_none()
                                && self.style(&row[x], Position { row: y, col: x }) == style))
                    {
                        text.push(row[x].ch);
                        let extra = &row[x].extra;
                        x += step;
                        if let Some(extra) = extra {
                            text.push_str(extra);
                            break;
                        }
                    }
                    let rect = g.cell(start, x - start.col);
                    if style.bg != self.frame.colors.background {
                        window.paint_quad(fill(rect, rgb(style.bg)));
                    }
                    if !style.underline && !style.strike {
                        text.truncate(text.trim_end_matches(' ').len());
                    }
                    if text.is_empty() {
                        continue;
                    }
                    let run = style.run(face.clone(), text.len());
                    let shape = || {
                        window.text_system().shape_line(
                            text.into(),
                            g.font_size,
                            &[run],
                            Some(g.advance * step as f32),
                        )
                    };
                    #[cfg(feature = "frame-profile")]
                    let line = crate::smoke::profile::Stage::Shape.timed(shape);
                    #[cfg(not(feature = "frame-profile"))]
                    let line = shape();
                    let _ = line.paint(rect.origin, g.height, TextAlign::Left, None, window, cx);
                }
            }
            self.cursor(window, cx, face);
        });
    }

    fn cursor(&self, window: &mut Window, cx: &mut App, face: Font) {
        let g = self.grid;
        if !self.marked.is_empty() && self.focused {
            let Some(pos) = self.frame.cursor_position else {
                return;
            };
            let mut rect = g.cell(pos, 1);
            let text = self.marked.replace(['\r', '\n'], " ");
            let style = Style {
                fg: self.theme.text,
                bg: self.theme.raised,
                bold: false,
                italic: false,
                underline: true,
                strike: false,
                wide: false,
            };
            let line = window.text_system().shape_line(
                text.clone().into(),
                g.font_size,
                &[style.run(face, text.len())],
                None,
            );
            rect.size.width = line.width.max(g.advance);
            rect.origin.x = rect
                .origin
                .x
                .min(g.bounds.right() - rect.size.width)
                .max(g.bounds.left());
            window.paint_quad(fill(rect, rgb(style.bg)));
            let _ = line.paint(rect.origin, g.height, TextAlign::Left, None, window, cx);
        } else if let Some((pos, shape)) = self.frame.cursor {
            if self.focused && !self.cursor_visible {
                return;
            }
            let mut rect = g.cell(pos, 1);
            match (self.focused, shape) {
                (true, Cursor::Block) => return,
                (true, Cursor::Bar) => rect.size.width = px(2.),
                _ => {
                    rect.origin.y += g.height - px(2.);
                    rect.size.height = px(2.);
                }
            }
            window.paint_quad(fill(
                rect,
                rgb(if self.focused {
                    self.frame.colors.cursor
                } else {
                    self.theme.dim
                }),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_uses_the_same_overrides_as_osc_queries() {
        use qterm_terminal::{Effect, Role, Screen};
        let mut screen = Screen::new(Role::Desktop, Size::new(10, 3));
        screen.write(b"\x1b[31mA\x1b[38;5;224mB\x1b[0mC\x1b[38;2;17;34;255mD");
        screen.write(b"\x1b]4;1;#123456;224;#223344\x07\x1b]10;#112233;#445566;#778899\x07");
        let replies = screen.write(b"\x1b]4;1;?;224;?\x07\x1b]10;?;?;?\x07");
        let frame = screen.frame();
        let paint = Paint {
            grid: GridBox {
                bounds: Bounds::default(),
                advance: px(8.),
                height: px(16.),
                font_size: px(14.),
            },
            theme: qterm_core::domain::settings::AppTheme::Dark.into(),
            frame: &frame,
            hovered_link: 0..0,
            focused: true,
            cursor_visible: true,
            marked: "",
        };
        let style = |col| paint.style(&frame.row(0)[col], Position { row: 0, col });
        let painted = [
            style(0).fg,
            style(1).fg,
            style(2).fg,
            style(2).bg,
            style(4).bg,
        ];
        assert_eq!(painted, [0x123456, 0x223344, 0x112233, 0x445566, 0x778899]);
        assert_eq!(style(3).fg, 0x1122ff);
        let expected: Vec<_> = ["4;1", "4;224", "10", "11", "12"]
            .into_iter()
            .zip(painted)
            .map(|(code, color)| {
                let [_, r, g, b] = color.to_be_bytes();
                Effect::Reply(format!(
                    "\x1b]{code};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}\x07"
                ))
            })
            .collect();
        assert_eq!(replies, expected);
    }

    #[test]
    fn scaled_grid_and_mouse_coordinates_agree() {
        for scale in [1., 1.25, 1.5, 2.] {
            let grid = GridBox {
                bounds: Bounds::new(
                    point(px(15.), px(60.)),
                    size(px(718. * scale), px(483. * scale)),
                ),
                advance: px(8.5 * scale),
                height: px(20. * scale),
                font_size: px(14. * scale),
            };
            assert_eq!(grid.size(), Size::new(84, 24));
            let p = Position { col: 83, row: 23 };
            assert_eq!(grid.hit(grid.cell(p, 1).origin + point(px(1.), px(1.))), p);
            assert_eq!(grid.hit(point(px(-5.), px(-20.))), Position::default());
        }
    }
}
