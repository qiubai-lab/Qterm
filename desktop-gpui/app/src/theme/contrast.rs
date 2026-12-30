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
    /// Pick one shade for every state, including hovered and active tabs.
    /// Only the rendered icon is adjusted, never the user's saved color.
    pub fn server_icon(self, color: u32) -> u32 {
        let papers = [
            self.chrome,
            self.workspace_tab_active_bg,
            self.hover,
            self.accent_bg,
        ]
        .map(luminance);
        let minimum = if self.high_contrast { 4.5 } else { 3.0 };
        let target = Self::swatch_mark(self.chrome);
        for step in 0..20 {
            let shade = super::materials::blend(color, target, 100 - step * 5);
            let ink = luminance(shade);
            if papers.iter().all(|&bg| ratio(ink, bg) >= minimum) {
                return shade;
            }
        }
        target
    }

    pub fn swatch_mark(color: u32) -> u32 {
        legible(0, color)
    }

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
        let selected_ink = legible(palette.selected_ink, selection);
        let accent_bg = shade(paper, accent);
        let danger = legible(self.danger, paper);
        let warning = legible(self.warning, paper);
        let hover = shade(paper, ink);
        Self {
            high_contrast: true,
            floating_window: self.floating_window,
            chrome: paper,
            canvas: paper,
            surface: paper,
            raised: paper,
            hover,
            border: ink,
            subtle: shade(ink, paper),
            text: ink,
            text_strong: ink,
            text_disabled: ink,
            muted: ink,
            dim: ink,
            icon: ink,
            accent,
            accent_bg,
            accent_contrast: legible(paper, accent),
            signature: accent,
            signature_contrast: legible(paper, accent),
            primary_action: accent,
            primary_action_contrast: legible(paper, accent),
            selection_marker: accent,
            selection_surface: selection,
            danger,
            danger_bg: shade(paper, danger),
            warning,
            warning_bg: shade(paper, warning),
            focus: accent,
            block_border: ink,
            block_border_active: accent,
            block_header_bg: paper,
            block_header_active_bg: accent_bg,
            block_header_active_border: accent,
            block_active_endpoint_text: accent,
            workspace_tab_active_border: accent,
            workspace_tab_active_bg: accent_bg,
            file_active_surface: hover,
            file_active_marker: accent,
            file_selection_surface: selection,
            file_selection_fg: selected_ink,
            file_selection_secondary_fg: selected_ink,
            file_selection_marker: accent,
            git_graph_lanes: self.git_graph_lanes.map(|c| legible(c, paper)),
            foreground: ink,
            cursor: ink,
            selection,
            selection_foreground: selected_ink,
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
    fn server_presets_remain_distinct_and_visible_across_tab_states() {
        use crate::theme::SERVER_ICON_PRESETS;
        for name in [AppTheme::Cyberpunk, AppTheme::Dark, AppTheme::Light] {
            let base = Theme::from(name);
            for t in [base, base.contrasting(base.contrast_palette())] {
                let mut shades = std::collections::HashSet::new();
                for (_, color) in SERVER_ICON_PRESETS {
                    assert!(shades.insert(t.server_icon(color)));
                    check(Theme::swatch_mark(color), color);
                }
                assert_eq!(shades.len(), 10);
                for color in shades.into_iter().chain([0, 0xffffff, 0xff00a8, t.chrome]) {
                    let glyph = t.server_icon(color);
                    let ink = luminance(glyph);
                    for paper in [
                        t.chrome,
                        t.workspace_tab_active_bg,
                        t.hover,
                        t.accent_bg,
                        t.server_icon_bg(Some(glyph)),
                    ] {
                        assert!(
                            ratio(ink, luminance(paper)) >= if t.high_contrast { 4.5 } else { 3.0 }
                        );
                    }
                }
            }
        }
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
            let mut screen = qterm_terminal::Screen::new(
                qterm_terminal::Role::Desktop,
                qterm_terminal::Size::new(2, 1),
            );
            screen.set_palette(t.terminal_palette());
            let colors = screen.frame().colors;
            for n in 0..=255 {
                let fg = colors.resolve(qterm_terminal::Color::Palette(n), t.foreground);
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
