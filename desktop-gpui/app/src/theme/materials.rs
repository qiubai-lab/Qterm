//! Native GPUI gradients, shadows, and translucent surfaces mirroring Tauri CSS materials.
use super::Theme;
use gpui::{Background, BoxShadow, Hsla, Rgba, linear_color_stop, linear_gradient, px, rgb, rgba};
use qterm_core::domain::settings::AppTheme;

fn blend(a: u32, b: u32, a_weight: u32) -> u32 {
    let b_weight = 100 - a_weight;
    let mix = |shift: u32| {
        let ca = (a >> shift) & 0xff;
        let cb = (b >> shift) & 0xff;
        ((ca * a_weight + cb * b_weight) / 100).min(0xff)
    };
    (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

fn with_alpha(color: u32, alpha: u8) -> Rgba {
    rgba((color << 8) | u32::from(alpha))
}

impl Theme {
    pub fn kind(&self) -> AppTheme {
        if self.canvas == 0xf3f5f4 {
            AppTheme::Light
        } else if self.signature == 0xfcee0a {
            AppTheme::Cyberpunk
        } else {
            AppTheme::Dark
        }
    }

    pub fn panel_bg(&self) -> u32 {
        if self.high_contrast {
            return self.surface;
        }
        match self.kind() {
            AppTheme::Cyberpunk => 0x121821,
            AppTheme::Dark => 0x14171a,
            AppTheme::Light => 0xf7f9f8,
        }
    }

    pub fn control_bg(&self) -> u32 {
        if self.high_contrast {
            return self.canvas;
        }
        match self.kind() {
            AppTheme::Cyberpunk => 0x0d1219,
            AppTheme::Dark => 0x101315,
            AppTheme::Light => 0xffffff,
        }
    }

    pub fn brand_plate_bg(&self) -> Background {
        if self.high_contrast {
            return rgb(self.surface).into();
        }
        match self.kind() {
            AppTheme::Light => linear_gradient(
                180.,
                linear_color_stop(rgba(0xffffff94), 0.),
                linear_color_stop(rgba(0xe1e8e461), 1.),
            ),
            AppTheme::Dark | AppTheme::Cyberpunk => linear_gradient(
                180.,
                linear_color_stop(rgba(0xffffff0f), 0.),
                linear_color_stop(rgba(0x05070957), 1.),
            ),
        }
    }

    pub fn brand_plate_border(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.border, 0xff);
        }
        match self.kind() {
            AppTheme::Light => rgba(0x5c6e6638),
            AppTheme::Dark | AppTheme::Cyberpunk => rgba(0xffffff16),
        }
    }

    pub fn block_header_background(&self, active: bool) -> Background {
        if self.high_contrast {
            return rgb(if active {
                self.block_header_active_bg
            } else {
                self.block_header_bg
            })
            .into();
        }
        match (self.kind(), active) {
            (AppTheme::Cyberpunk, true) => linear_gradient(
                90.,
                linear_color_stop(rgba(0x3a3a14f0), 0.),
                linear_color_stop(rgba(0x0d1219f2), 0.78),
            ),
            (AppTheme::Cyberpunk, false) => linear_gradient(
                180.,
                linear_color_stop(rgba(0x1b222cd1), 0.),
                linear_color_stop(rgba(0x0d1219b8), 1.),
            ),
            (AppTheme::Dark, true) => linear_gradient(
                90.,
                linear_color_stop(rgba(0x19332e88), 0.),
                linear_color_stop(rgba(0x111316cc), 0.85),
            ),
            (AppTheme::Dark, false) => linear_gradient(
                180.,
                linear_color_stop(rgba(0x1e212554), 0.),
                linear_color_stop(rgba(0x0f111433), 1.),
            ),
            (AppTheme::Light, true) => linear_gradient(
                90.,
                linear_color_stop(rgba(0xcce7dfff), 0.),
                linear_color_stop(rgba(0xf8faf9eb), 1.),
            ),
            (AppTheme::Light, false) => rgb(self.block_header_bg).into(),
        }
    }

    pub fn block_active_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        match self.kind() {
            AppTheme::Cyberpunk => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0xfcee0a2a)))
                    .blur_radius(px(14.))
                    .spread_radius(px(0.)),
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0xfcee0a33)))
                    .spread_radius(px(1.))
                    .inset(),
            ],
            AppTheme::Dark => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x75e6cf20))).blur_radius(px(14.)),
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x75e6cf1f)))
                    .spread_radius(px(1.))
                    .inset(),
            ],
            AppTheme::Light => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x1378652e)))
                    .spread_radius(px(1.))
                    .inset(),
            ],
        }
    }

    pub fn floating_bg(&self) -> Background {
        if self.high_contrast {
            return rgb(self.surface).into();
        }
        match self.kind() {
            AppTheme::Cyberpunk => linear_gradient(
                145.,
                linear_color_stop(rgba(0x1c232ef7), 0.),
                linear_color_stop(rgba(0x0c1017f5), 1.),
            ),
            AppTheme::Dark => linear_gradient(
                145.,
                linear_color_stop(rgba(0x22252af2), 0.),
                linear_color_stop(rgba(0x131519f0), 1.),
            ),
            AppTheme::Light => linear_gradient(
                145.,
                linear_color_stop(rgba(0xfffffff5), 0.),
                linear_color_stop(rgba(0xf5f8f6f0), 1.),
            ),
        }
    }

    pub fn floating_border(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.border, 0xff);
        }
        match self.kind() {
            AppTheme::Cyberpunk => rgba(0x00ddeb66),
            AppTheme::Dark => rgba(0xffffff2c),
            AppTheme::Light => rgba(0x84948d6b),
        }
    }

    pub fn floating_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        match self.kind() {
            AppTheme::Cyberpunk => vec![
                BoxShadow::new(px(0.), px(22.), Hsla::from(rgba(0x000000cc))).blur_radius(px(64.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00ddeb24))).inset(),
            ],
            AppTheme::Dark => vec![
                BoxShadow::new(px(0.), px(22.), Hsla::from(rgba(0x000000bf))).blur_radius(px(64.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffff18))).inset(),
            ],
            AppTheme::Light => vec![
                BoxShadow::new(px(0.), px(18.), Hsla::from(rgba(0x25322e42))).blur_radius(px(48.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffffe8))).inset(),
            ],
        }
    }

    pub fn group_heading_bg(&self) -> u32 {
        if self.high_contrast {
            return self.accent_bg;
        }
        blend(self.accent_bg, self.surface, 64)
    }

    pub fn group_heading_hover_bg(&self) -> u32 {
        if self.high_contrast {
            return self.hover;
        }
        blend(self.accent_bg, self.hover, 78)
    }

    pub fn group_heading_border(&self) -> u32 {
        if self.high_contrast {
            return self.accent;
        }
        blend(self.accent, self.border, 36)
    }

    pub fn selection_border(&self) -> u32 {
        if self.high_contrast {
            return self.selection_marker;
        }
        blend(self.selection_marker, self.border, 52)
    }

    pub fn osc_tag_border(&self, active: bool) -> u32 {
        if self.high_contrast {
            return self.selection_marker;
        }
        blend(
            self.selection_marker,
            self.border,
            if active { 42 } else { 22 },
        )
    }

    pub fn osc_tag_text(&self, active: bool) -> u32 {
        if active || self.high_contrast {
            self.selection_marker
        } else {
            blend(self.selection_marker, self.dim, 52)
        }
    }

    pub fn tab_active_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        match self.kind() {
            AppTheme::Cyberpunk => vec![
                BoxShadow::new(px(0.), px(2.), Hsla::from(rgba(0x00000055))).blur_radius(px(10.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00ddeb2e))).inset(),
            ],
            AppTheme::Dark => vec![
                BoxShadow::new(px(0.), px(2.), Hsla::from(rgba(0x00000044))).blur_radius(px(8.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffff14))).inset(),
            ],
            AppTheme::Light => vec![
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x25322e24))).blur_radius(px(3.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffffff))).inset(),
            ],
        }
    }

    pub fn tab_indicator_color(&self) -> u32 {
        match self.kind() {
            AppTheme::Cyberpunk => self.accent,
            AppTheme::Dark | AppTheme::Light => self.accent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_kind_and_materials_resolve_for_all_presets() {
        for preset in [AppTheme::Dark, AppTheme::Light, AppTheme::Cyberpunk] {
            let t = Theme::from(preset);
            assert_eq!(t.kind(), preset);
            assert_ne!(t.panel_bg(), 0);
            assert_ne!(t.control_bg(), 0);
            assert!(!t.floating_shadow().is_empty());
            assert!(!t.block_active_shadow().is_empty());
        }
    }
}
