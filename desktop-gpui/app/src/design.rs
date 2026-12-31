//! Qterm GPUI design tokens: the single source of geometry, typography,
//! motion and layering for the native desktop client.
//!
//! Read `.agents/skills/qterm-gpui-design/SKILL.md` before adding a value.
//! Colors live in `theme.rs` (palette) and `theme/materials.rs` (surfaces);
//! this module never encodes color.
//!
//! Stability contract: every interactive element gets an explicit height from
//! [`size`], every text run an explicit line height from [`Type`], and state
//! changes (hover, focus, selected, active, window activation, maximize) may
//! only change color, opacity or shadow. Never border width, padding, font
//! size, font weight, or the presence of an in-flow child.
#![allow(dead_code)]
use gpui::{FontWeight, Styled, px};

/// Spacing on a 4 px grid with a 2 px half step for dense chrome.
pub mod space {
    pub const XXS: f32 = 2.;
    pub const XS: f32 = 4.;
    pub const SM: f32 = 6.;
    pub const MD: f32 = 8.;
    pub const LG: f32 = 12.;
    pub const XL: f32 = 16.;
    pub const XXL: f32 = 20.;
    pub const XXXL: f32 = 24.;
}

/// Corner radii. Nested surfaces use the next smaller step than their parent.
pub mod radius {
    /// Inline tags inside headers and terminal chips.
    pub const XS: f32 = 3.;
    /// Badges, keycaps, segmented pills.
    pub const SM: f32 = 4.;
    /// Buttons, inputs, menu rows, tool buttons.
    pub const MD: f32 = 6.;
    /// Popovers, cards, panel blocks, tabs.
    pub const LG: f32 = 8.;
    /// Modal dialogs and the lock card.
    pub const XL: f32 = 10.;
    /// Floating terminals use the macOS full-size content radius on every desktop.
    pub const FLOAT_WINDOW: f32 = 16.;
}

/// Fixed component geometry in logical pixels.
pub mod size {
    pub const TITLEBAR: f32 = 36.;
    pub const TITLEBAR_DIVIDER: f32 = 1.;
    /// Space inside the brand plate reserved for the native macOS buttons.
    pub const TRAFFIC_LIGHT_SPACE: f32 = if cfg!(target_os = "macos") { 66. } else { 0. };
    pub const TITLEBAR_BRAND_WIDTH: f32 =
        TRAFFIC_LIGHT_SPACE + if cfg!(qterm_dev) { 108. } else { 88. };
    pub const MAC_TRAFFIC_LIGHT_LEFT: f32 = 13.;
    // GPUI positions the top edge of the 14 pt AppKit buttons.
    pub const MAC_TRAFFIC_LIGHT_TOP: f32 = (TITLEBAR - TITLEBAR_DIVIDER - 14.) / 2.;
    pub const TAB: f32 = 26.;
    pub const BLOCK_HEADER: f32 = 28.;
    pub const BLOCK_HEADER_END_PADDING: f32 = 5.;
    pub const FLOAT_WIDTH: f32 = 560.;
    pub const FLOAT_HEIGHT: f32 = 328.;
    pub const FLOAT_MIN_WIDTH: f32 = 324.;
    pub const FLOAT_MIN_HEIGHT: f32 = 180.;
    /// Transparent space outside the terminal for the client-drawn Windows shadow.
    pub const FLOAT_SHADOW_INSET: f32 = if cfg!(windows) { super::space::XL } else { 0. };
    pub const HOST_INFO_WIDTH: f32 = 326.;
    pub const HOST_INFO_HEIGHT: f32 = 258.;
    pub const FLOAT_COMPACT_HEIGHT: f32 = HOST_INFO_HEIGHT + 2. * super::space::MD;
    pub const FLOAT_HEADER_HEIGHT: f32 = if cfg!(target_os = "macos") {
        TITLEBAR
    } else {
        BLOCK_HEADER
    };
    pub const FLOAT_HEADER_INSET: f32 = if cfg!(target_os = "macos") {
        TRAFFIC_LIGHT_SPACE + super::space::LG
    } else {
        super::space::MD
    };
    pub const FLOAT_PREVIEW_WIDTH: f32 = 88.;
    pub const FLOAT_PREVIEW_HEIGHT: f32 = 60.;
    /// Both labeled buttons, their gap and a small inset on either side.
    pub const FLOAT_ACTIONS_WIDTH: f32 = 224.;
    pub const MAIN_MIN_WIDTH: f32 = 520.;
    pub const WORKSPACE_SIDEBAR: f32 = 220.;
    pub const WORKSPACE_LIST_TOP: f32 = super::space::XS;
    pub const WORKSPACE_GROUP: f32 = 24.;
    pub const WORKSPACE_GROUP_GAP: f32 = super::space::LG;
    pub const WORKSPACE_ROW: f32 = 44.;
    pub const WORKSPACE_ROW_GAP: f32 = super::space::XS;
    pub const LAYOUT_SAMPLE: f32 = 84.;
    pub const EFFECT_SAMPLE: f32 = 52.;
    pub const RAIL_WIDTH: f32 = 58.;
    pub const RAIL_ITEM_WIDTH: f32 = 48.;
    pub const RAIL_ITEM_MIN: f32 = 38.;
    pub const RAIL_ITEM_MAX: f32 = 48.;
    pub const WINDOW_BUTTON_WIDTH: f32 = 36.;
    /// Gutter between the window edge, the rail and workspace blocks.
    pub const STAGE_GUTTER: f32 = 4.;

    /// Inline icon buttons inside block headers and chips.
    pub const CONTROL_XS: f32 = 20.;
    /// Toolbar icon buttons and compact segmented controls.
    pub const CONTROL_SM: f32 = 24.;
    /// Inputs, buttons, select triggers and dialog actions.
    pub const CONTROL_MD: f32 = 28.;
    /// Prominent single actions (lock screen, onboarding).
    pub const CONTROL_LG: f32 = 32.;
    pub const COLOR_PLANE_HEIGHT: f32 = 112.;

    pub const ROW: f32 = 26.;
    pub const ROW_DETAIL: f32 = 38.;
    pub const FILE_TOOLBAR: f32 = ROW + 2. * super::space::XS;
    /// The path icon, Go and Cancel buttons, and a short visible preedit.
    pub const FILE_PATH_EDITOR_MIN: f32 = 6. * CONTROL_SM;
    pub const FILE_COLUMN_HEADER: f32 = 25.;
    pub const CONNECTION_GROUP: f32 = 27.;
    pub const CONNECTION_GROUP_GAP: f32 = 5.;
    pub const CONNECTION_ROW: f32 = 31.;
    pub const CONNECTION_EMPTY: f32 = 20.;
    pub const MENU_ROW: f32 = 24.;
    pub const MENU_ROW_DETAIL: f32 = 34.;
    pub const MENU_HEADER: f32 = 24.;
    pub const MENU_PADDING: f32 = 4.;
    pub const MENU_DIVIDER: f32 = 7.;
    pub const MENU_MAX_HEIGHT: f32 = 360.;

    pub const GUIDE_WIDTH: f32 = 348.;
    pub const GUIDE_HEIGHT: f32 = 182.;
    pub const DIALOG_HEADER: f32 = 52.;
    pub const DIALOG_FOOTER: f32 = 48.;
    /// Three readable lines, vertical padding and the constant one-pixel border.
    pub const READ_ONLY_TEXT_MIN: f32 = super::Type::BODY_SM.line * 3. + 2. * super::space::MD + 2.;
    /// Reserved single line for validation or status text under forms.
    pub const FEEDBACK_LINE: f32 = 16.;
    pub const TOOLTIP_MAX_WIDTH: f32 = 320.;
    pub const PASTE_TOAST_WIDTH: f32 = 260.;
    pub const NOTICE_HEIGHT: f32 = 36.;

    pub const ICON_XS: f32 = 12.;
    pub const ICON_SM: f32 = 14.;
    pub const ICON_MD: f32 = 16.;
    pub const ICON_LG: f32 = 18.;

    pub const SWITCH_WIDTH: f32 = 30.;
    pub const SWITCH_HEIGHT: f32 = 17.;
    pub const CARET_WIDTH: f32 = 1.;

    pub const SCROLLBAR_EDGE: f32 = 12.;
    pub const SCROLLBAR_SLIM: f32 = 3.5;
    pub const SCROLLBAR_EXPANDED: f32 = 8.;
    pub const SCROLLBAR_MIN_THUMB: f32 = 24.;

    pub fn git_commit_height(font_px: f32) -> f32 {
        (font_px * 2.5 + 18.).max(46.)
    }
}

/// Motion durations in milliseconds. Animate opacity, color or transform only.
pub mod motion {
    use gpui::SpringConfig;
    use std::time::Duration;
    pub const TOOLTIP: u64 = 120;
    pub const TOOLTIP_EXIT: u64 = 80;
    pub const FAST: u64 = 130;
    pub const SCROLLBAR_EXPAND: u64 = 150;
    pub const SCROLLBAR_HOLD: u64 = 900;
    pub const POPOVER: u64 = 150;
    pub const POPOVER_EXIT: u64 = 110;
    pub const BANNER: u64 = 180;
    pub const BANNER_EXIT: u64 = 120;
    pub const BASE: u64 = 220;
    pub const TOAST: u64 = 200;
    pub const TOAST_EXIT: u64 = 150;
    pub const DIALOG: u64 = 200;
    pub const DIALOG_EXIT: u64 = 140;
    pub const SCRIM: u64 = 160;
    pub const PICKER: u64 = 160;
    pub const DRAWER_EXIT: u64 = 120;
    pub const PAGE: u64 = 150;
    pub const SLOW: u64 = 280;
    pub const SPINNER: u64 = 900;

    /// Auto-dismiss durations for transient feedback notices.
    pub const NOTICE_DISMISS_INFO_MS: u64 = 2400;
    pub const NOTICE_DISMISS_WARN_MS: u64 = 4200;
    pub const NOTICE_HOVER_GRACE_MS: u64 = 1200;

    /// Smooth critically-damped spring for segmented thumbs, switches and selection indicators.
    pub const SPRING_CONTROL: SpringConfig = SpringConfig::new(380.0, 39.0, 1.0);
    /// Softer spring for tone and color transitions.
    pub const SPRING_TONE: SpringConfig = SpringConfig::new(300.0, 34.0, 1.0);

    /// Collapse to an instant change when the platform asks for reduced motion.
    pub fn duration(ms: u64, reduce: bool) -> Duration {
        Duration::from_millis(if reduce { 1 } else { ms })
    }

    pub fn ease_out_cubic(t: f32) -> f32 {
        let inv = 1.0 - t.clamp(0.0, 1.0);
        1.0 - inv * inv * inv
    }

    pub fn ease_out_quint_fn(t: f32) -> f32 {
        let inv = 1.0 - t.clamp(0.0, 1.0);
        1.0 - inv * inv * inv * inv * inv
    }

    pub fn ease_in_cubic(t: f32) -> f32 {
        let x = t.clamp(0.0, 1.0);
        x * x * x
    }

    pub fn ease_in_out_cubic(t: f32) -> f32 {
        let x = t.clamp(0.0, 1.0);
        if x < 0.5 {
            4.0 * x * x * x
        } else {
            let f = -2.0 * x + 2.0;
            1.0 - (f * f * f) * 0.5
        }
    }
}

/// Opacity steps shared by every theme.
pub mod opacity {
    pub const PRESSED: f32 = 0.82;
    pub const DISABLED: f32 = 0.45;
    /// Starting opacity for floating layers fading in.
    pub const ENTER_FROM: f32 = 0.0;
}

/// One typographic role: size, line height and weight always travel together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Type {
    pub size: f32,
    pub line: f32,
    pub weight: FontWeight,
}

impl Type {
    /// Dense tags in terminal headers and protocol chips.
    pub const MICRO: Self = Self::new(9., 12., FontWeight::MEDIUM);
    /// Shortcuts, counters, timestamps, helper text.
    pub const CAPTION: Self = Self::new(10., 14., FontWeight::NORMAL);
    /// Field labels, section overlines and badges.
    pub const LABEL: Self = Self::new(11., 14., FontWeight::MEDIUM);
    /// Secondary text, dense lists, input values.
    pub const BODY_SM: Self = Self::new(11., 16., FontWeight::NORMAL);
    /// Default UI text, menu rows, buttons.
    pub const BODY: Self = Self::new(12., 18., FontWeight::NORMAL);
    /// Button labels and emphasized rows.
    pub const BODY_STRONG: Self = Self::new(12., 18., FontWeight::MEDIUM);
    /// Panel headings and settings section titles.
    pub const TITLE_SM: Self = Self::new(13., 18., FontWeight::SEMIBOLD);
    /// Dialog titles.
    pub const TITLE: Self = Self::new(14., 20., FontWeight::SEMIBOLD);
    /// Lock screen and empty-state headlines.
    pub const DISPLAY: Self = Self::new(18., 24., FontWeight::SEMIBOLD);

    pub const fn new(size: f32, line: f32, weight: FontWeight) -> Self {
        Self { size, line, weight }
    }

    pub const fn weight(self, weight: FontWeight) -> Self {
        Self { weight, ..self }
    }
}

/// Apply a [`Type`] role in one call so size, line height and weight cannot drift apart.
pub trait Typography: Styled + Sized {
    fn typo(self, role: Type) -> Self {
        self.text_size(px(role.size))
            .line_height(px(role.line))
            .font_weight(role.weight)
    }
}
impl<E: Styled> Typography for E {}

// Terminal block geometry shared by block chrome and the terminal renderer.
pub const BLOCK_RADIUS: f32 = radius::LG;
pub const TERMINAL_BORDER: f32 = 1.;
pub const HEADER_HEIGHT: f32 = size::BLOCK_HEADER;
pub const TERMINAL_PADDING: f32 = 8.;
pub const TERMINAL_LINE_HEIGHT: f32 = 1.22;
pub const SEARCH_WIDTH: f32 = 340.;
pub const SEARCH_HEIGHT: f32 = size::CONTROL_LG;
pub const CONTROL_HEIGHT: f32 = size::CONTROL_MD;
pub const CONTROL_RADIUS: f32 = radius::MD;

#[derive(Debug, PartialEq)]
pub struct Header {
    pub compact: bool,
    pub show_protocol: bool,
    pub show_count: bool,
}

impl Header {
    pub fn new(width: f32) -> Self {
        Self {
            // Keep room for the connection label beside the nine actions.
            compact: width <= 348.,
            show_protocol: width > 390.,
            show_count: width > 260.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn container_queries_use_panel_width() {
        for (w, compact, protocol, count) in [
            (260., true, false, false),
            (261., true, false, true),
            (348., true, false, true),
            (349., false, false, true),
            (390., false, false, true),
            (391., false, true, true),
        ] {
            assert_eq!(
                Header::new(w),
                Header {
                    compact,
                    show_protocol: protocol,
                    show_count: count
                }
            );
        }
    }

    #[test]
    fn type_scale_is_monotonic_and_on_whole_pixels() {
        let scale = [
            Type::MICRO,
            Type::CAPTION,
            Type::BODY_SM,
            Type::BODY,
            Type::TITLE_SM,
            Type::TITLE,
            Type::DISPLAY,
        ];
        for pair in scale.windows(2) {
            assert!(pair[0].size <= pair[1].size);
        }
        for role in scale.iter().chain([&Type::LABEL, &Type::BODY_STRONG]) {
            assert_eq!(role.line.fract(), 0., "line height snaps to pixels");
            assert!(role.line >= role.size * 1.25, "CJK needs >= 1.25 leading");
        }
    }

    #[test]
    fn controls_nest_inside_their_containers() {
        const {
            assert!(size::TAB < size::TITLEBAR);
            assert!(size::CONTROL_XS < size::BLOCK_HEADER);
            assert!(size::CONTROL_SM < size::BLOCK_HEADER);
            assert!(size::MENU_ROW <= size::CONTROL_MD + 1.);
            assert!(size::RAIL_ITEM_WIDTH < size::RAIL_WIDTH);
            assert!(radius::MD < radius::LG && radius::LG < radius::XL);
        }
    }

    #[test]
    fn reduced_motion_collapses_duration_and_spacing_stays_on_grid() {
        assert_eq!(motion::duration(motion::FAST, true).as_millis(), 1);
        assert_eq!(
            motion::duration(motion::BASE, false).as_millis(),
            u128::from(motion::BASE)
        );
        for step in [
            space::XXS,
            space::XS,
            space::SM,
            space::MD,
            space::LG,
            space::XL,
            space::XXL,
            space::XXXL,
        ] {
            assert_eq!(step % 2., 0., "spacing must sit on 2 px half-grid");
        }
    }
}
