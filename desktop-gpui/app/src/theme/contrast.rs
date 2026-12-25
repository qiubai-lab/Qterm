use super::Theme;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub struct Palette {
    pub paper: u32,
    pub ink: u32,
    pub selection: u32,
    pub selected_ink: u32,
    pub link: u32,
}

// Cache linear sRGB components so the accessibility path never needs powf per cell.
fn luminance(rgb: u32) -> f32 {
    static CHANNEL: OnceLock<[f32; 256]> = OnceLock::new();
    let table = CHANNEL.get_or_init(|| {
        std::array::from_fn(|index| {
            let value = index as f32 / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    let channel = |shift: u32| table[((rgb >> shift) & 255) as usize];
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

fn ratio(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn legible(ink: u32, paper: u32) -> u32 {
    let bg = luminance(paper);
    if ratio(luminance(ink), bg) >= 4.5 {
        ink
    } else if ratio(0., bg) >= ratio(1., bg) {
        0
    } else {
        0xffffff
    }
}

fn shade(paper: u32, ink: u32) -> u32 {
    let component = |shift: u32| {
        let a = (paper >> shift) & 255;
        let b = (ink >> shift) & 255;
        (a * 7 + b) / 8
    };
    component(16) << 16 | component(8) << 8 | component(0)
}

impl Theme {
    pub fn contrast_palette(self) -> Palette {
        if luminance(self.canvas) > 0.5 {
            Palette {
                paper: 0xffffff,
                ink: 0,
                selection: 0x10297d,
                selected_ink: 0xffffff,
                link: 0x00358c,
            }
        } else {
            Palette {
                paper: 0,
                ink: 0xffffff,
                selection: 0xffed66,
                selected_ink: 0,
                link: 0x65f7ff,
            }
        }
    }

    pub fn contrasting(self, palette: Palette) -> Self {
        let paper = palette.paper;
        let ink = legible(palette.ink, paper);
        let accent = legible(palette.link, paper);
        let selection = if ratio(luminance(palette.selection), luminance(paper)) < 2.0 {
            ink
        } else {
            palette.selection
        };
        Self {
            high_contrast: true,
            chrome: paper,
            canvas: paper,
            surface: paper,
            raised: paper,
            hover: shade(paper, ink),
            border: ink,
            subtle: shade(ink, paper),
            text: ink,
            muted: ink,
            dim: ink,
            accent,
            accent_bg: shade(paper, accent),
            danger: legible(self.danger, paper),
            focus: accent,
            foreground: ink,
            cursor: ink,
            selection,
            selection_foreground: legible(palette.selected_ink, selection),
            ansi: self.ansi,
        }
    }

    pub fn readable(&self, ink: u32, paper: u32) -> u32 {
        if self.high_contrast {
            legible(ink, paper)
        } else {
            ink
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qterm_core::domain::settings::AppTheme;

    fn check(ink: u32, paper: u32) {
        assert!(
            ratio(luminance(ink), luminance(paper)) >= 4.5,
            "{ink:x}/{paper:x}"
        );
    }

    #[test]
    fn original_themes_keep_literal_colors_and_contrast_mode_preserves_readable_ansi() {
        for name in [AppTheme::Cyberpunk, AppTheme::Dark, AppTheme::Light] {
            let base = Theme::from(name);
            assert_eq!(base.readable(0x808080, 0x707070), 0x808080);
            let t = base.contrasting(base.contrast_palette());
            for ink in [t.text, t.muted, t.focus, t.danger, t.dim, t.cursor] {
                check(ink, t.canvas);
            }
            check(t.selection_foreground, t.selection);
            check(t.text, t.hover);
            check(t.accent, t.accent_bg);
            for n in 0..=255 {
                let fg = t.color(qterm_terminal::Color::Palette(n), t.foreground);
                for bg in [t.canvas, t.selection, 0x777777, 0x8d4120] {
                    let converted = t.readable(fg, bg);
                    check(converted, bg);
                    if ratio(luminance(fg), luminance(bg)) >= 4.5 {
                        assert_eq!(converted, fg);
                    }
                }
            }
        }
    }
}
