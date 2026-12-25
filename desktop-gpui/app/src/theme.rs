//! Native tokens mirror the three Qterm themes. No runtime stylesheet or web assets.
mod contrast;
pub use contrast::Palette;
use qterm_core::domain::settings::AppTheme;
use qterm_terminal::Color;
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub high_contrast: bool,
    pub chrome: u32,
    pub canvas: u32,
    pub surface: u32,
    pub raised: u32,
    pub hover: u32,
    pub border: u32,
    pub subtle: u32,
    pub text: u32,
    pub muted: u32,
    pub dim: u32,
    pub accent: u32,
    pub accent_bg: u32,
    pub danger: u32,
    pub focus: u32,
    pub foreground: u32,
    pub cursor: u32,
    pub selection: u32,
    pub selection_foreground: u32,
    pub ansi: [u32; 16],
}
impl From<AppTheme> for Theme {
    fn from(theme: AppTheme) -> Self {
        match theme {
            AppTheme::Dark => Self {
                high_contrast: false,
                chrome: 0x151619,
                canvas: 0x090a0c,
                surface: 0x111316,
                raised: 0x191b1f,
                hover: 0x22252a,
                border: 0x30343a,
                subtle: 0x23262b,
                text: 0xf1f3f5,
                muted: 0x9da3ad,
                dim: 0x747b86,
                accent: 0x75e6cf,
                accent_bg: 0x153b35,
                danger: 0xff7b77,
                focus: 0x5fb3ff,
                foreground: 0xf1f3f5,
                cursor: 0x74e6d1,
                selection: 0x2a5550,
                selection_foreground: 0xf1f3f5,
                ansi: [
                    0x15171a, 0xff7770, 0x74e6a5, 0xd4bd79, 0x79aef2, 0xc58ae8, 0x68cbd6, 0xd5d9dd,
                    0x707780, 0xff9b96, 0x9bf5bd, 0xead797, 0x9fc5fa, 0xd9a8f3, 0x91e1e8, 0xffffff,
                ],
            },
            AppTheme::Light => Self {
                high_contrast: false,
                chrome: 0xe7ebe9,
                canvas: 0xf3f5f4,
                surface: 0xfbfcfb,
                raised: 0xffffff,
                hover: 0xe9eeeb,
                border: 0xc9d0cd,
                subtle: 0xdde2df,
                text: 0x2b332f,
                muted: 0x505b56,
                dim: 0x626d68,
                accent: 0x167b69,
                accent_bg: 0xdcefe9,
                danger: 0xb83a36,
                focus: 0x126fbb,
                foreground: 0x2b332f,
                cursor: 0x137461,
                selection: 0xafd8ce,
                selection_foreground: 0x2b332f,
                ansi: [
                    0x252b29, 0xbd3e39, 0x247b4f, 0x80651f, 0x2869a8, 0x8050a0, 0x167b83, 0xd8dddb,
                    0x66706d, 0xd7544f, 0x2e955f, 0x9a771e, 0x347fc5, 0x9861ba, 0x1b9099, 0xffffff,
                ],
            },
            AppTheme::Cyberpunk => Self {
                high_contrast: false,
                chrome: 0x0d1117,
                canvas: 0x07090d,
                surface: 0x10151c,
                raised: 0x171c25,
                hover: 0x222b36,
                border: 0x2a3541,
                subtle: 0x1d2731,
                text: 0xdde4e6,
                muted: 0xa7b2b5,
                dim: 0x7f8c91,
                accent: 0x00ddeb,
                accent_bg: 0x07383f,
                danger: 0xff6b75,
                focus: 0x00ddeb,
                foreground: 0xdde4e6,
                cursor: 0xfcee0a,
                selection: 0x07383f,
                selection_foreground: 0x00ddeb,
                ansi: [
                    0x10141a, 0xff5a66, 0x63d69c, 0xe8c84a, 0x4ca8ff, 0xd85cff, 0x00ddeb, 0xd9e2e5,
                    0x64717a, 0xff7a83, 0x83e9b2, 0xfcee0a, 0x76beff, 0xe883ff, 0x54f5ff, 0xffffff,
                ],
            },
        }
    }
}
impl Theme {
    pub fn color(&self, color: Color, default: u32) -> u32 {
        match color {
            Color::Default => default,
            Color::Rgb(value) => value,
            Color::Palette(n @ 0..=15) => self.ansi[usize::from(n)],
            Color::Palette(n @ 16..=231) => {
                let i = n - 16;
                let step = |x: u8| if x == 0 { 0 } else { 55 + u32::from(x) * 40 };
                step(i / 36) << 16 | step((i / 6) % 6) << 8 | step(i % 6)
            }
            Color::Palette(n) => (8 + u32::from(n - 232) * 10) * 0x010101,
        }
    }
}
pub fn mono() -> &'static str {
    if cfg!(target_os = "windows") {
        "Consolas"
    } else if cfg!(target_os = "macos") {
        "Menlo"
    } else {
        "DejaVu Sans Mono"
    }
}
