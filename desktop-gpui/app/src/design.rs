//! Logical pixels shared by block chrome and the terminal renderer.
//! Sources: shell.css, terminalChrome.css, terminalSurface.css and themes/dark.css.
pub const BLOCK_RADIUS: f32 = 9.;
pub const HEADER_HEIGHT: f32 = 29.;
pub const TERMINAL_PADDING: f32 = 8.;
pub const TERMINAL_LINE_HEIGHT: f32 = 1.22;
pub const SEARCH_WIDTH: f32 = 360.;
pub const SEARCH_HEIGHT: f32 = 34.;
pub const CONTROL_HEIGHT: f32 = 32.;
pub const CONTROL_RADIUS: f32 = 6.;

#[derive(Debug, PartialEq)]
pub struct Header {
    pub compact: bool,
    pub show_protocol: bool,
    pub show_count: bool,
}

impl Header {
    pub fn new(width: f32) -> Self {
        Self {
            compact: width <= 300.,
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
            (300., true, false, true),
            (301., false, false, true),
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
}
