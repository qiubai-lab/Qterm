//! Theme defaults are per session. OSC overrides belong to the emulated terminal
//! and take precedence over subsequent theme changes until explicitly reset.
use crate::{Color, Effect, Role, Screen};
use alacritty_terminal::vte::ansi::{Handler, NamedColor, Rgb};
use std::{fmt::Write, sync::Arc};

const FG: usize = NamedColor::Foreground as usize;
const BG: usize = NamedColor::Background as usize;
const CURSOR: usize = NamedColor::Cursor as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub ansi: [u32; 16],
    pub foreground: u32,
    pub background: u32,
    pub cursor: u32,
}

impl Default for Palette {
    fn default() -> Self {
        Self::DARK
    }
}

impl Palette {
    pub const DARK: Self = Self {
        ansi: [
            0x15171a, 0xff7770, 0x74e6a5, 0xd4bd79, 0x79aef2, 0xc58ae8, 0x68cbd6, 0xd5d9dd,
            0x707780, 0xff9b96, 0x9bf5bd, 0xead797, 0x9fc5fa, 0xd9a8f3, 0x91e1e8, 0xffffff,
        ],
        foreground: 0xf1f3f5,
        background: 0x090a0c,
        cursor: 0x74e6d1,
    };

    fn color(&self, index: usize) -> u32 {
        match index {
            0..=15 => self.ansi[index],
            16..=231 => {
                let i = index - 16;
                let step = [0, 95, 135, 175, 215, 255];
                step[i / 36] << 16 | step[i / 6 % 6] << 8 | step[i % 6]
            }
            232..=255 => (8 + (index as u32 - 232) * 10) * 0x010101,
            BG => self.background,
            CURSOR => self.cursor,
            _ => self.foreground,
        }
    }

    /// ANSI 0..15 followed by OSC 10, 11 and 12. Each channel fits in one byte.
    pub fn rgb(self) -> [[u8; 3]; 19] {
        std::array::from_fn(|i| {
            let [_, r, g, b] = self
                .color(if i < 16 { i } else { FG + i - 16 })
                .to_be_bytes();
            [r, g, b]
        })
    }
}

impl From<[[u8; 3]; 19]> for Palette {
    fn from(rgb: [[u8; 3]; 19]) -> Self {
        let values = rgb.map(|[r, g, b]| u32::from_be_bytes([0, r, g, b]));
        Self {
            ansi: std::array::from_fn(|i| values[i]),
            foreground: values[16],
            background: values[17],
            cursor: values[18],
        }
    }
}

#[derive(Debug)]
pub struct Colors {
    indexed: [u32; 256],
    pub foreground: u32,
    pub background: u32,
    pub cursor: u32,
}

impl Colors {
    pub fn resolve(&self, color: Color, default: u32) -> u32 {
        match color {
            Color::Default => default,
            Color::Rgb(value) => value,
            Color::Palette(n) => self.indexed[usize::from(n)],
        }
    }
}

fn palette_index(input: &str) -> Option<usize> {
    if !input.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    input.parse::<u8>().ok().map(usize::from)
}

// Only forward complete X11 hex colors to VTE. In particular, a malformed
// legacy #RGB value must not consume a different number of digits per channel.
fn valid_color(spec: &str) -> bool {
    let hex = |s: &str| s.bytes().all(|b| b.is_ascii_hexdigit());
    if let Some(rgb) = spec.strip_prefix('#') {
        matches!(rgb.len(), 3 | 6 | 9 | 12) && hex(rgb)
    } else if let Some(rgb) = spec.strip_prefix("rgb:") {
        let mut parts = rgb.split('/');
        (0..3).all(|_| {
            parts
                .next()
                .is_some_and(|s| (1..=4).contains(&s.len()) && hex(s))
        }) && parts.next().is_none()
    } else {
        false
    }
}

fn color_code(index: usize) -> String {
    if index < FG {
        format!("4;{index}")
    } else {
        (10 + index - FG).to_string()
    }
}

impl Screen {
    pub fn palette(&self) -> Palette {
        self.palette
    }

    pub fn set_palette(&mut self, palette: Palette) -> Option<Effect> {
        if self.palette == palette {
            return None;
        }
        self.palette = palette;
        self.colors.take();
        (self.scheme_updates && self.role != Role::Viewer).then(|| self.scheme_report())
    }

    fn resolved_color(&self, index: usize) -> u32 {
        match self.term.colors()[index] {
            Some(Rgb { r, g, b }) => u32::from_be_bytes([0, r, g, b]),
            None => self.palette.color(index),
        }
    }

    pub(super) fn query_color(&self, index: usize) -> Rgb {
        let [_, r, g, b] = self.resolved_color(index).to_be_bytes();
        Rgb { r, g, b }
    }

    pub(super) fn frame_colors(&self) -> Arc<Colors> {
        self.colors
            .get_or_init(|| {
                Arc::new(Colors {
                    indexed: std::array::from_fn(|i| self.resolved_color(i)),
                    foreground: self.resolved_color(FG),
                    background: self.resolved_color(BG),
                    cursor: self.resolved_color(CURSOR),
                })
            })
            .clone()
    }

    pub(super) fn scheme_report(&self) -> Effect {
        let [_, r, g, b] = self.resolved_color(BG).to_be_bytes();
        let light = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) >= 128_000;
        Effect::Reply(
            if light {
                "\x1b[?997;2n"
            } else {
                "\x1b[?997;1n"
            }
            .into(),
        )
    }

    pub(super) fn snapshot_colors(&self, out: &mut String) {
        if self.scheme_updates {
            out.push_str("\x1b[?2031h");
        }
        // Only reconstruct actual overrides. Baking in theme defaults would
        // prevent attached viewers from following a future theme change.
        for i in 0..=CURSOR {
            if let Some(Rgb { r, g, b }) = self.term.colors()[i] {
                write!(out, "\x1b]{};#{r:02x}{g:02x}{b:02x}\x1b\\", color_code(i)).unwrap();
            }
        }
    }

    pub(super) fn reset_colors(&mut self) {
        self.scheme_updates = false;
        self.reset_overrides(0..=CURSOR);
    }

    fn reset_overrides(&mut self, indices: impl Iterator<Item = usize>) {
        for index in indices {
            if self.term.colors()[index].is_some() {
                self.term.reset_color(index);
                self.colors.take();
            }
        }
    }

    /// VTE accepts at most 16 OSC parameters. Dispatch pairs individually so
    /// a single request can enumerate all 256 colors, in set/query order.
    pub(super) fn color_sequence(
        &mut self,
        body: &str,
        end: &str,
        effects: &mut Vec<Effect>,
        replay: bool,
    ) {
        let mut fields = body.split(';');
        let op = fields.next().unwrap_or_default();
        let mut apply = |index: usize, spec: &str| {
            if spec == "?" {
                if replay || self.role == Role::Viewer {
                    return;
                }
            } else if valid_color(spec) {
                self.colors.take();
            } else {
                return;
            }
            let sequence = format!("\x1b]{};{spec}{end}", color_code(index));
            self.advance_vte(sequence.as_bytes(), effects, replay);
        };
        match op {
            "4" => {
                let count = fields.clone().count();
                if count > 512 || !count.is_multiple_of(2) {
                    return;
                }
                while let (Some(index), Some(spec)) = (fields.next(), fields.next()) {
                    if let Some(index) = palette_index(index) {
                        apply(index, spec);
                    }
                }
            }
            "10" | "11" | "12" => {
                let first = FG + usize::from(op.as_bytes()[1] - b'0');
                for (index, spec) in (first..=CURSOR).zip(fields) {
                    apply(index, spec);
                }
            }
            "104" if matches!(body, "104" | "104;") => self.reset_overrides(0..FG),
            "104" => self.reset_overrides(fields.take(256).filter_map(palette_index)),
            "110" | "111" | "112" if fields.all(str::is_empty) => {
                let index = FG + usize::from(op.as_bytes()[2] - b'0');
                self.reset_overrides(std::iter::once(index));
            }
            _ => {}
        }
    }
}
