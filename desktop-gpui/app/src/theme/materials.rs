//! Native GPUI gradients, shadows, and translucent surfaces.
use super::Theme;
use gpui::{Background, BoxShadow, Hsla, Rgba, linear_color_stop, linear_gradient, px, rgb, rgba};
use qterm_core::domain::settings::AppTheme;

pub(super) fn blend(a: u32, b: u32, a_weight: u32) -> u32 {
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
    pub fn server_icon_bg(&self, color: Option<u32>) -> u32 {
        let Some(color) = color else {
            return self.accent_bg;
        };
        if self.high_contrast {
            return self.surface;
        }
        // A stronger tint can push saturated colors below 3:1 on light surfaces.
        let tint = if self.kind() == AppTheme::Light {
            8
        } else {
            12
        };
        blend(color, self.surface, tint)
    }

    /// Use the same contrast-adjusted ink for the glyph and its outline.
    pub fn server_icon_badge(&self, ink: u32) -> (u32, u32, u32) {
        (ink, self.server_icon_bg(Some(ink)), ink)
    }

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
                178.,
                linear_color_stop(rgba(0xffffffb0), 0.),
                linear_color_stop(rgba(0xf0faf746), 1.),
            ),
            AppTheme::Dark | AppTheme::Cyberpunk => linear_gradient(
                178.,
                linear_color_stop(rgba(0xe4f5ff14), 0.),
                linear_color_stop(rgba(0xb9deff09), 1.),
            ),
        }
    }

    pub fn brand_plate_border(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.border, 0xff);
        }
        match self.kind() {
            AppTheme::Light => rgba(0x52695f30),
            AppTheme::Dark | AppTheme::Cyberpunk => rgba(0xddf2ff1d),
        }
    }

    pub fn brand_plate_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        let (highlight, contact) = match self.kind() {
            AppTheme::Light => (rgba(0xffffff66), rgba(0x1b262212)),
            AppTheme::Dark | AppTheme::Cyberpunk => (rgba(0xffffff10), rgba(0x00000033)),
        };
        vec![
            BoxShadow::new(px(0.), px(1.), contact.into()).blur_radius(px(3.)),
            BoxShadow::new(px(0.), px(1.), highlight.into()).inset(),
        ]
    }

    pub fn brand_dev_bg(&self) -> Rgba {
        if self.high_contrast {
            return rgb(self.accent_bg);
        }
        with_alpha(self.signature, 0x1a)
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
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0xfcee0a26)))
                    .blur_radius(px(10.))
                    .spread_radius(px(0.)),
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0xfcee0a38)))
                    .spread_radius(px(1.))
                    .inset(),
            ],
            AppTheme::Dark => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x75e6cf18))).blur_radius(px(10.)),
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x75e6cf22)))
                    .spread_radius(px(1.))
                    .inset(),
            ],
            AppTheme::Light => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x13786526)))
                    .spread_radius(px(1.))
                    .inset(),
            ],
        }
    }

    pub fn scrim_bg(&self) -> Rgba {
        if self.high_contrast {
            return rgba(0x000000cc);
        }
        match self.kind() {
            AppTheme::Cyberpunk => rgba(0x020408b0),
            AppTheme::Dark => rgba(0x0203049c),
            AppTheme::Light => rgba(0x141b1848),
        }
    }

    pub fn floating_bg(&self) -> Background {
        if self.high_contrast {
            return rgb(self.surface).into();
        }
        match self.kind() {
            AppTheme::Cyberpunk => linear_gradient(
                160.,
                linear_color_stop(rgba(0x18202bf7), 0.),
                linear_color_stop(rgba(0x0b0f16f7), 1.),
            ),
            AppTheme::Dark => linear_gradient(
                160.,
                linear_color_stop(rgba(0x1f2227f5), 0.),
                linear_color_stop(rgba(0x131519f5), 1.),
            ),
            AppTheme::Light => linear_gradient(
                160.,
                linear_color_stop(rgba(0xfffffff8), 0.),
                linear_color_stop(rgba(0xf6f9f7f5), 1.),
            ),
        }
    }

    /// Subtle atmospheric header wash for modal dialogs.
    pub fn dialog_header_bg(&self, danger: bool) -> Background {
        if self.high_contrast {
            return rgb(self.surface).into();
        }
        match (self.kind(), danger) {
            (AppTheme::Cyberpunk, true) => linear_gradient(
                135.,
                linear_color_stop(rgba(0x3a161ecc), 0.),
                linear_color_stop(rgba(0x10151c00), 0.72),
            ),
            (AppTheme::Cyberpunk, false) => linear_gradient(
                135.,
                linear_color_stop(rgba(0x0b2c36cc), 0.),
                linear_color_stop(rgba(0x10151c00), 0.72),
            ),
            (AppTheme::Dark, true) => linear_gradient(
                135.,
                linear_color_stop(rgba(0x2e1919b8), 0.),
                linear_color_stop(rgba(0x13151900), 0.72),
            ),
            (AppTheme::Dark, false) => linear_gradient(
                135.,
                linear_color_stop(rgba(0x162d29b0), 0.),
                linear_color_stop(rgba(0x13151900), 0.72),
            ),
            (AppTheme::Light, true) => linear_gradient(
                135.,
                linear_color_stop(rgba(0xfbe8e7cc), 0.),
                linear_color_stop(rgba(0xffffff00), 0.75),
            ),
            (AppTheme::Light, false) => linear_gradient(
                135.,
                linear_color_stop(rgba(0xdcefe9cc), 0.),
                linear_color_stop(rgba(0xffffff00), 0.75),
            ),
        }
    }

    pub fn floating_border(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.border, 0xff);
        }
        match self.kind() {
            AppTheme::Cyberpunk => rgba(0x00ddeb5c),
            AppTheme::Dark => rgba(0xffffff24),
            AppTheme::Light => rgba(0x76878052),
        }
    }

    /// Keep both the ambient and contact shadows inside the transparent frame.
    pub fn floating_window_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        let (ambient, contact) = match self.kind() {
            AppTheme::Light => (0x1b26223d, 0x1b26222e),
            AppTheme::Dark | AppTheme::Cyberpunk => (0x00000066, 0x00000047),
        };
        vec![
            BoxShadow::new(px(0.), px(2.), Hsla::from(rgba(ambient))).blur_radius(px(4.5)),
            BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(contact))).blur_radius(px(1.5)),
        ]
    }

    // GPUI clips children to a rectangle, even inside a rounded parent. A
    // full-size overlay shadow would darken the transparent window corners.
    // Keep the inset highlight and a short contact shadow inside the gutter.
    fn compact_overlay_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        let (contact, highlight) = match self.kind() {
            AppTheme::Cyberpunk => (0x0000007a, 0x00ddeb22),
            AppTheme::Dark => (0x00000070, 0xffffff14),
            AppTheme::Light => (0x1b26222e, 0xfffffff0),
        };
        vec![
            BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(contact))).blur_radius(px(1.)),
            BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(highlight))).inset(),
        ]
    }

    pub fn floating_shadow(&self) -> Vec<BoxShadow> {
        if self.floating_window {
            return self.compact_overlay_shadow();
        }
        if self.high_contrast {
            return Vec::new();
        }
        match self.kind() {
            AppTheme::Cyberpunk => vec![
                BoxShadow::new(px(0.), px(16.), Hsla::from(rgba(0x000000c4))).blur_radius(px(40.)),
                BoxShadow::new(px(0.), px(4.), Hsla::from(rgba(0x0000007a))).blur_radius(px(12.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00ddeb26))).inset(),
            ],
            AppTheme::Dark => vec![
                BoxShadow::new(px(0.), px(16.), Hsla::from(rgba(0x000000b5))).blur_radius(px(40.)),
                BoxShadow::new(px(0.), px(4.), Hsla::from(rgba(0x00000070))).blur_radius(px(12.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffff1a))).inset(),
            ],
            AppTheme::Light => vec![
                BoxShadow::new(px(0.), px(14.), Hsla::from(rgba(0x1b26222e))).blur_radius(px(32.)),
                BoxShadow::new(px(0.), px(3.), Hsla::from(rgba(0x1b26221c))).blur_radius(px(8.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xfffffff0))).inset(),
            ],
        }
    }

    pub fn tooltip_shadow(&self) -> Vec<BoxShadow> {
        if self.floating_window {
            return self.compact_overlay_shadow();
        }
        if self.high_contrast {
            return Vec::new();
        }
        match self.kind() {
            AppTheme::Cyberpunk => vec![
                BoxShadow::new(px(0.), px(6.), Hsla::from(rgba(0x000000aa))).blur_radius(px(16.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00ddeb22))).inset(),
            ],
            AppTheme::Dark => vec![
                BoxShadow::new(px(0.), px(6.), Hsla::from(rgba(0x00000099))).blur_radius(px(16.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffff14))).inset(),
            ],
            AppTheme::Light => vec![
                BoxShadow::new(px(0.), px(5.), Hsla::from(rgba(0x1b262224))).blur_radius(px(14.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xfffffff0))).inset(),
            ],
        }
    }

    pub fn group_heading_bg(&self) -> u32 {
        if self.high_contrast {
            return self.accent_bg;
        }
        blend(self.accent_bg, self.surface, 62)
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

    /// Subtle outer focus halo for inputs; uses BoxShadow so border width never shifts.
    pub fn input_focus_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        match self.kind() {
            AppTheme::Cyberpunk => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x00ddeb38)))
                    .blur_radius(px(6.))
                    .spread_radius(px(1.)),
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x00ddeb1c)))
                    .spread_radius(px(1.))
                    .inset(),
            ],
            AppTheme::Dark => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x75e6cf2c)))
                    .blur_radius(px(6.))
                    .spread_radius(px(1.)),
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x75e6cf16)))
                    .spread_radius(px(1.))
                    .inset(),
            ],
            AppTheme::Light => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x167b6928)))
                    .blur_radius(px(5.))
                    .spread_radius(px(1.)),
            ],
        }
    }

    /// Crisp 1 px top inset specular highlight + contact shadow for 28 px action buttons.
    pub fn button_surface_shadow(&self, primary: bool) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        match (self.kind(), primary) {
            (AppTheme::Light, true) => vec![
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x167b6938))).blur_radius(px(3.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffff38))).inset(),
            ],
            (AppTheme::Light, false) => vec![
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x1b262218))).blur_radius(px(2.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffffff))).inset(),
            ],
            (AppTheme::Cyberpunk, true) => vec![
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00000055))).blur_radius(px(4.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffff42))).inset(),
            ],
            (AppTheme::Cyberpunk, false) => vec![
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00000048))).blur_radius(px(3.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00ddeb18))).inset(),
            ],
            (AppTheme::Dark, true) => vec![
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00000044))).blur_radius(px(4.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffff40))).inset(),
            ],
            (AppTheme::Dark, false) => vec![
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00000038))).blur_radius(px(3.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffff14))).inset(),
            ],
        }
    }

    /// Horizontal fade highlight for active/selected list & menu rows.
    pub fn active_row_bg(&self) -> Background {
        if self.high_contrast {
            return rgb(self.selection_surface).into();
        }
        match self.kind() {
            AppTheme::Cyberpunk => linear_gradient(
                90.,
                linear_color_stop(rgba(0xfcee0a26), 0.),
                linear_color_stop(rgba(0xfcee0a0b), 1.),
            ),
            AppTheme::Dark => linear_gradient(
                90.,
                linear_color_stop(rgba(0x75e6cf24), 0.),
                linear_color_stop(rgba(0x75e6cf0a), 1.),
            ),
            AppTheme::Light => linear_gradient(
                90.,
                linear_color_stop(rgba(0x167b6920), 0.),
                linear_color_stop(rgba(0x167b690a), 1.),
            ),
        }
    }

    /// Subtle theme-tinted border for active/selected list & menu rows.
    pub fn active_row_border(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.selection_marker, 0xff);
        }
        match self.kind() {
            AppTheme::Cyberpunk => rgba(0xfcee0a4a),
            AppTheme::Dark => rgba(0x75e6cf3d),
            AppTheme::Light => rgba(0x167b693d),
        }
    }

    /// Subtle specular top highlight and contact shadow for active sidebar workspace cards.
    pub fn sidebar_active_row_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        match self.kind() {
            AppTheme::Cyberpunk => vec![
                BoxShadow::new(px(0.), px(3.), Hsla::from(rgba(0x0000007a))).blur_radius(px(10.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffff29))).inset(),
            ],
            AppTheme::Dark => vec![
                BoxShadow::new(px(0.), px(3.), Hsla::from(rgba(0x00000066))).blur_radius(px(10.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffff26))).inset(),
            ],
            AppTheme::Light => vec![
                BoxShadow::new(px(0.), px(2.), Hsla::from(rgba(0x1b262217))).blur_radius(px(6.)),
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xffffffff))).inset(),
            ],
        }
    }

    /// Unified top chrome gradient (Deep Graphite) that hands off seamlessly
    /// into the docked workspace sidebar and right utility rail.
    pub fn chrome_bg(&self) -> Background {
        if self.high_contrast {
            return rgb(self.chrome).into();
        }
        match self.kind() {
            AppTheme::Cyberpunk => linear_gradient(
                180.,
                linear_color_stop(rgba(0x12161fff), 0.),
                linear_color_stop(rgba(0x0e1219ff), 1.),
            ),
            AppTheme::Dark => linear_gradient(
                180.,
                linear_color_stop(rgba(0x16181dff), 0.),
                linear_color_stop(rgba(0x121418ff), 1.),
            ),
            AppTheme::Light => linear_gradient(
                180.,
                linear_color_stop(rgba(0xe8eceaff), 0.),
                linear_color_stop(rgba(0xe4e8e6ff), 1.),
            ),
        }
    }

    /// Subtle 1 px neutral top rim on the window titlebar.
    pub fn chrome_top_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        let highlight = match self.kind() {
            AppTheme::Cyberpunk | AppTheme::Dark => rgba(0xffffff0d),
            AppTheme::Light => rgba(0xfffffff2),
        };
        vec![BoxShadow::new(px(0.), px(1.), Hsla::from(highlight)).inset()]
    }

    /// Continuous vertical depth gradient shared by the workspace sidebar and
    /// right utility rail, starting at the exact bottom stop of [`Self::chrome_bg`].
    pub fn sidebar_bg(&self) -> Background {
        if self.high_contrast {
            return rgb(self.surface).into();
        }
        match self.kind() {
            AppTheme::Cyberpunk => linear_gradient(
                180.,
                linear_color_stop(rgba(0x0e1219ff), 0.),
                linear_color_stop(rgba(0x090c11ff), 1.),
            ),
            AppTheme::Dark => linear_gradient(
                180.,
                linear_color_stop(rgba(0x121418ff), 0.),
                linear_color_stop(rgba(0x0b0d10ff), 1.),
            ),
            AppTheme::Light => linear_gradient(
                180.,
                linear_color_stop(rgba(0xe4e8e6ff), 0.),
                linear_color_stop(rgba(0xecf0eeff), 1.),
            ),
        }
    }

    /// Soft inner depth shadow for the borderless 6 px recessed stage well.
    pub fn stage_well_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        match self.kind() {
            AppTheme::Cyberpunk => vec![
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00000099)))
                    .blur_radius(px(7.))
                    .inset(),
            ],
            AppTheme::Dark => vec![
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x00000080)))
                    .blur_radius(px(6.))
                    .inset(),
            ],
            AppTheme::Light => vec![
                BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x1b262210)))
                    .blur_radius(px(4.))
                    .inset(),
            ],
        }
    }

    /// Top 1 px inner specular highlight for the docked workspace sidebar.
    pub fn sidebar_panel_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        let highlight = match self.kind() {
            AppTheme::Cyberpunk => rgba(0x00ddeb1a),
            AppTheme::Dark => rgba(0xffffff0f),
            AppTheme::Light => rgba(0xfffffff2),
        };
        vec![BoxShadow::new(px(0.), px(1.), Hsla::from(highlight)).inset()]
    }

    /// Quiet frosted glass gradient for the gliding active workspace capsule.
    pub fn sidebar_active_pill_bg(&self) -> Background {
        if self.high_contrast {
            return rgb(self.selection_surface).into();
        }
        match self.kind() {
            AppTheme::Cyberpunk => linear_gradient(
                180.,
                linear_color_stop(rgba(0xffffff1a), 0.),
                linear_color_stop(rgba(0xffffff0b), 1.),
            ),
            AppTheme::Dark => linear_gradient(
                180.,
                linear_color_stop(rgba(0xffffff1b), 0.),
                linear_color_stop(rgba(0xffffff0c), 1.),
            ),
            AppTheme::Light => linear_gradient(
                180.,
                linear_color_stop(rgba(0xffffffff), 0.),
                linear_color_stop(rgba(0xf8fbfaff), 1.),
            ),
        }
    }

    /// Crisp 1 px outline for the gliding active workspace capsule.
    pub fn sidebar_active_pill_border(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.selection_marker, 0xff);
        }
        match self.kind() {
            AppTheme::Cyberpunk | AppTheme::Dark => rgba(0xffffff1f),
            AppTheme::Light => rgba(0x1b26221a),
        }
    }

    /// Subtle translucent fill for the gliding hover capsule.
    pub fn sidebar_hover_pill_bg(&self) -> Background {
        if self.high_contrast {
            return rgb(self.hover).into();
        }
        match self.kind() {
            AppTheme::Cyberpunk | AppTheme::Dark => linear_gradient(
                180.,
                linear_color_stop(rgba(0xffffff0e), 0.),
                linear_color_stop(rgba(0xffffff06), 1.),
            ),
            AppTheme::Light => rgba(0x1b26220c).into(),
        }
    }

    /// Hairline border for the gliding hover capsule.
    pub fn sidebar_hover_pill_border(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.border, 0xff);
        }
        match self.kind() {
            AppTheme::Cyberpunk | AppTheme::Dark => rgba(0xffffff12),
            AppTheme::Light => rgba(0x1b26220c),
        }
    }

    /// 1 px architectural vertical rail line connecting an origin group's workspaces.
    pub fn sidebar_rail_line(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.border, 0xff);
        }
        match self.kind() {
            AppTheme::Cyberpunk | AppTheme::Dark => rgba(0xffffff16),
            AppTheme::Light => rgba(0x1b26221a),
        }
    }

    /// Subtle hover tick along the architectural vertical rail.
    pub fn sidebar_hover_rail(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.text, 0xff);
        }
        match self.kind() {
            AppTheme::Cyberpunk | AppTheme::Dark => rgba(0xffffff40),
            AppTheme::Light => rgba(0x1b262238),
        }
    }

    /// Tight glow on the active 2 px rail accent segment.
    pub fn sidebar_active_rail_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        match self.kind() {
            AppTheme::Cyberpunk => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0xfcee0a85))).blur_radius(px(9.)),
            ],
            AppTheme::Dark => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x75e6cf73))).blur_radius(px(8.)),
            ],
            AppTheme::Light => vec![
                BoxShadow::new(px(0.), px(0.), Hsla::from(rgba(0x167b693d))).blur_radius(px(6.)),
            ],
        }
    }

    /// Theme-tinted hover surface for list & menu rows.
    pub fn row_hover_bg(&self) -> Background {
        if self.high_contrast {
            return rgb(self.hover).into();
        }
        match self.kind() {
            AppTheme::Cyberpunk => rgba(0xfcee0a18).into(),
            AppTheme::Dark => rgba(0x75e6cf16).into(),
            AppTheme::Light => rgba(0x167b6914).into(),
        }
    }

    /// Subtle theme-tinted hover border for list & menu rows.
    pub fn row_hover_border(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.border, 0xff);
        }
        match self.kind() {
            AppTheme::Cyberpunk => rgba(0xfcee0a33),
            AppTheme::Dark => rgba(0x75e6cf29),
            AppTheme::Light => rgba(0x167b6929),
        }
    }

    /// Match terminal scrollback on every surface, including at either end.
    pub fn scrollbar_thumb(&self) -> Rgba {
        if self.high_contrast {
            return rgb(self.accent);
        }
        with_alpha(
            self.accent,
            if self.kind() == AppTheme::Light {
                0xbf
            } else {
                0xcc
            },
        )
    }

    /// Quiet success indicator ink (emerald on Cyberpunk, theme accent on Dark/Light).
    pub fn success_ink(&self) -> u32 {
        if self.high_contrast {
            return self.accent;
        }
        match self.kind() {
            AppTheme::Cyberpunk => 0x38cd80,
            AppTheme::Dark | AppTheme::Light => self.accent,
        }
    }

    /// Elevated sliding thumb for segmented controls across all three themes (Scheme C: crisp accent rim).
    pub fn segmented_thumb_bg(&self) -> Background {
        if self.high_contrast {
            return rgb(self.accent_bg).into();
        }
        match self.kind() {
            AppTheme::Cyberpunk => rgba(0xfcee0a14).into(),
            AppTheme::Dark => rgba(0x75e6cf17).into(),
            AppTheme::Light => rgba(0x167b6917).into(),
        }
    }

    /// Crisp 1 px rim paired with [`Self::segmented_thumb_bg`].
    pub fn segmented_thumb_border(&self) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.accent, 0xff);
        }
        match self.kind() {
            AppTheme::Cyberpunk => rgba(0xfcee0a57),
            AppTheme::Dark => rgba(0x75e6cf4d),
            AppTheme::Light => rgba(0x167b6947),
        }
    }

    /// Subtle top inset highlight paired with [`Self::segmented_thumb_bg`].
    pub fn segmented_thumb_shadow(&self) -> Vec<BoxShadow> {
        if self.high_contrast {
            return Vec::new();
        }
        match self.kind() {
            AppTheme::Cyberpunk => {
                vec![BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xfcee0a2e))).inset()]
            }
            AppTheme::Dark => {
                vec![BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0x75e6cf29))).inset()]
            }
            AppTheme::Light => Vec::new(),
        }
    }

    /// Foreground color paired with [`Self::segmented_thumb_bg`].
    pub fn segmented_thumb_fg(&self) -> u32 {
        if self.high_contrast {
            return self.accent;
        }
        match self.kind() {
            AppTheme::Cyberpunk => self.primary_action,
            AppTheme::Dark | AppTheme::Light => self.accent,
        }
    }

    /// Crisp square pixel star color for the workspace running-activity overlay.
    /// `highlight` in `0.0..=1.0` blends toward a bright luminous crest tint;
    /// high-contrast mode drops translucency and keeps full-opacity accent pixels.
    pub fn tab_running_star_color(&self, highlight: f32, alpha: f32) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.accent, 0xff);
        }
        let peak = match self.kind() {
            AppTheme::Cyberpunk => 0xc3fcff,
            AppTheme::Dark => 0xd7fdf5,
            AppTheme::Light => 0x0c5649,
        };
        let scale = if self.kind() == AppTheme::Light {
            1.16
        } else {
            1.0
        };
        let mut color = blend_rgb(self.accent, peak, highlight.clamp(0., 1.));
        color.a = (alpha.clamp(0., 1.) * scale).clamp(0., 0.90);
        color
    }

    /// Borderless left-to-right coral wash for unread OSC notification tabs.
    /// Intentionally omits any outline so inactive unread tabs never look focused.
    pub fn tab_unread_wash(&self, presence: f32) -> Option<Background> {
        if self.high_contrast {
            return None;
        }
        let max_alpha = match self.kind() {
            AppTheme::Light => 0.08,
            AppTheme::Dark | AppTheme::Cyberpunk => 0.09,
        };
        let alpha = (presence.clamp(0., 1.) * max_alpha * 255.).round() as u8;
        if alpha == 0 {
            return None;
        }
        Some(linear_gradient(
            90.,
            linear_color_stop(with_alpha(self.danger, alpha), 0.),
            linear_color_stop(with_alpha(self.danger, 0), 0.58),
        ))
    }

    /// Breathing coral indicator color for the short sidebar rail marker on unread tabs.
    pub fn tab_unread_rail_color(&self, breath: f32) -> Rgba {
        if self.high_contrast {
            return with_alpha(self.danger, 0xff);
        }
        let a = (0.48 + 0.52 * breath.clamp(0., 1.)).clamp(0., 1.);
        with_alpha(self.danger, (a * 255.).round() as u8)
    }

    /// Compact pill fill for the `新通知` badge on the workspace title row.
    pub fn tab_unread_badge_bg(&self) -> Rgba {
        rgb(self.danger_bg)
    }
}

/// Blend two sRGB colors linearly without traversing unrelated hues on the color wheel.
pub fn blend_rgb(from: u32, to: u32, t: f32) -> Rgba {
    if t <= 0. {
        return rgb(from);
    }
    if t >= 1. {
        return rgb(to);
    }
    let a = rgb(from);
    let b = rgb(to);
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::SERVER_ICON_PRESETS;

    #[test]
    fn server_icon_outline_matches_the_visible_glyph_across_themes() {
        for preset in [AppTheme::Dark, AppTheme::Light, AppTheme::Cyberpunk] {
            let base = Theme::from(preset);
            for t in [base, base.contrasting(base.contrast_palette())] {
                for (_, color) in SERVER_ICON_PRESETS {
                    let ink = t.server_icon(color);
                    let (glyph, bg, border) = t.server_icon_badge(ink);
                    assert_eq!((glyph, border), (ink, ink));
                    assert_eq!(bg, t.server_icon_bg(Some(ink)));
                }
            }
        }
    }

    fn assert_shadow_fits(shadows: &[BoxShadow], inset: gpui::Pixels) {
        assert!(shadows.iter().any(|s| !s.inset));
        for shadow in shadows.iter().filter(|s| !s.inset) {
            // GPUI expands each shadow by three blur radii on each side.
            let extent = shadow.spread_radius + shadow.blur_radius * 3.;
            assert!(extent + shadow.offset.x.abs() <= inset);
            assert!(extent + shadow.offset.y.abs() <= inset);
        }
    }

    #[test]
    fn floating_overlays_keep_the_window_corners_clear() {
        // Banners and menus sit 8 px from the panel edge. Reserve the
        // outer half of that gap for the arc and overlay transitions.
        let limit = px(crate::design::space::MD / 2.);
        for preset in [AppTheme::Dark, AppTheme::Light, AppTheme::Cyberpunk] {
            let base = Theme::from(preset);
            let floating = Theme {
                floating_window: true,
                ..base
            };
            assert_shadow_fits(&floating.tooltip_shadow(), limit);
            assert_shadow_fits(&floating.floating_shadow(), limit);
            assert_eq!(
                floating.floating_window_shadow(),
                base.floating_window_shadow()
            );
            #[cfg(windows)]
            assert_shadow_fits(
                &floating.floating_window_shadow(),
                px(crate::design::size::FLOAT_SHADOW_INSET),
            );
            let hc = floating.contrasting(floating.contrast_palette());
            assert!(hc.tooltip_shadow().is_empty());
            assert!(hc.floating_shadow().is_empty());
        }
    }

    #[test]
    fn theme_kind_and_materials_resolve_for_all_presets() {
        for preset in [AppTheme::Dark, AppTheme::Light, AppTheme::Cyberpunk] {
            let t = Theme::from(preset);
            assert_eq!(t.kind(), preset);
            assert_ne!(t.panel_bg(), 0);
            assert_ne!(t.control_bg(), 0);
            assert!(!t.floating_shadow().is_empty());
            assert!(!t.floating_window_shadow().is_empty());
            assert!(!t.tooltip_shadow().is_empty());
            assert!(!t.block_active_shadow().is_empty());
            assert!(!t.sidebar_active_row_shadow().is_empty());
            assert!(!t.chrome_top_shadow().is_empty());
            assert!(!t.stage_well_shadow().is_empty());
            assert!(!t.sidebar_panel_shadow().is_empty());
            assert!(!t.sidebar_active_rail_shadow().is_empty());
            assert!(t.scrim_bg().a > 0.);
            assert!(t.segmented_thumb_border().a > 0.);
            assert_ne!(t.success_ink(), 0);
            let thumb = t.scrollbar_thumb();
            let accent = rgb(t.accent);
            assert_eq!((thumb.r, thumb.g, thumb.b), (accent.r, accent.g, accent.b));
            assert!(thumb.a > 0.);
            let star = t.tab_running_star_color(0.5, 0.6);
            assert!(star.a > 0. && star.a <= 0.901);
            assert!(t.tab_unread_wash(1.0).is_some());
            assert!(t.tab_unread_rail_color(0.5).a > 0.);
            let hc = t.contrasting(t.contrast_palette());
            assert_eq!(hc.scrollbar_thumb(), rgb(hc.accent));
            assert_eq!(hc.tab_running_star_color(0.5, 0.2), rgb(hc.accent));
            assert!(hc.tab_unread_wash(1.0).is_none());
            assert_eq!(hc.tab_unread_rail_color(0.0), rgb(hc.danger));
            assert_eq!(hc.success_ink(), hc.accent);
            assert!(hc.segmented_thumb_shadow().is_empty());
            assert!(hc.floating_shadow().is_empty());
            assert!(hc.floating_window_shadow().is_empty());
            assert!(hc.tooltip_shadow().is_empty());
            assert!(hc.block_active_shadow().is_empty());
            assert!(hc.sidebar_active_row_shadow().is_empty());
            assert!(hc.chrome_top_shadow().is_empty());
            assert!(hc.stage_well_shadow().is_empty());
            assert!(hc.sidebar_panel_shadow().is_empty());
            assert!(hc.sidebar_active_rail_shadow().is_empty());
        }
    }

    #[test]
    fn blend_rgb_interpolates_linearly_without_hue_wheel_detour() {
        let from = 0x8f9ea4;
        let to = 0xfcee0a;
        assert_eq!(blend_rgb(from, to, 0.), rgb(from));
        assert_eq!(blend_rgb(from, to, 1.), rgb(to));
        let mid = blend_rgb(from, to, 0.5);
        // Red stays above green-dominant cyan/green detours (in sRGB, R >= G at midpoint).
        assert!(mid.r >= mid.g - 0.02);
        assert!(mid.r > rgb(from).r && mid.r < rgb(to).r);
    }
}
