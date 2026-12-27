//! Window-local accessibility preferences never enter a remote settings document.
use crate::{
    theme::{Palette, Theme},
    workbench::Workbench,
};
use gpui::Context;

#[derive(Clone, Copy, Default)]
pub struct Preferences {
    pub manual: bool,
    pub system: Option<Palette>,
    reduce_motion: bool,
    #[cfg(target_os = "macos")]
    native_appearance: Option<gpui::WindowAppearance>,
}

impl Preferences {
    pub fn load(manual: bool) -> Self {
        let (system, reduce_motion) = platform_settings();
        Self {
            manual,
            system,
            reduce_motion,
            #[cfg(target_os = "macos")]
            native_appearance: None,
        }
    }

    pub fn apply(self, base: Theme) -> Theme {
        if let Some(palette) = self.system {
            base.contrasting(palette)
        } else if self.manual {
            base.contrasting(base.contrast_palette())
        } else {
            base
        }
    }

    pub fn sync(self, cx: &mut Context<Workbench>) {
        cx.set_reduce_motion(self.reduce_motion || self.manual || self.system.is_some());
    }

    #[cfg(target_os = "macos")]
    pub fn sync_window_appearance(
        &mut self,
        theme: qterm_core::domain::settings::AppTheme,
        cx: &gpui::App,
    ) {
        use gpui::WindowAppearance;
        use qterm_core::domain::settings::AppTheme;

        // AppKit draws the top edge even with a transparent title bar. Pin its
        // appearance to the active workspace, including when macOS changes modes.
        let appearance = match theme {
            AppTheme::Light => WindowAppearance::Light,
            AppTheme::Dark | AppTheme::Cyberpunk => WindowAppearance::Dark,
        };
        if self.native_appearance != Some(appearance) {
            cx.set_window_appearance(Some(appearance));
            self.native_appearance = Some(appearance);
        }
    }
}

impl Workbench {
    pub(crate) fn toggle_contrast(&mut self, cx: &mut Context<Self>) {
        self.display.manual = !self.display.manual;
        self.display.sync(cx);
        cx.notify();
    }
}

#[cfg(target_os = "macos")]
fn platform_settings() -> (Option<Palette>, bool) {
    use objc2::{class, msg_send, runtime::AnyObject};
    // SAFETY: Preferences are loaded on the GPUI main thread. NSWorkspace
    // owns its shared instance and this getter returns an Objective-C BOOL.
    let reduced: bool = unsafe {
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        msg_send![workspace, accessibilityDisplayShouldReduceMotion]
    };
    (None, reduced)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn platform_settings() -> (Option<Palette>, bool) {
    (None, false)
}

#[cfg(windows)]
fn platform_settings() -> (Option<Palette>, bool) {
    use windows_sys::Win32::{
        Graphics::Gdi::{
            COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT,
            GetSysColor, SYS_COLOR_INDEX,
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SystemParametersInfoW,
            },
        },
    };
    fn color(index: SYS_COLOR_INDEX) -> u32 {
        // SAFETY: GetSysColor takes a system color index, returning a COLORREF (BGR).
        let bgr = unsafe { GetSysColor(index) };
        (bgr & 0xff) << 16 | (bgr & 0xff00) | (bgr >> 16 & 0xff)
    }
    let mut settings = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let mut animated = 1_i32;
    // SAFETY: both read-only actions receive their documented, live output
    // buffers (HIGHCONTRASTW with cbSize, and BOOL). No scheme pointer is read.
    let (high_contrast, reduce_motion) = unsafe {
        let ok = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            settings.cbSize,
            (&raw mut settings).cast(),
            0,
        );
        let motion =
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animated).cast(), 0);
        (
            ok != 0 && settings.dwFlags & HCF_HIGHCONTRASTON != 0,
            motion != 0 && animated == 0,
        )
    };
    (
        high_contrast.then(|| Palette {
            paper: color(COLOR_WINDOW),
            ink: color(COLOR_WINDOWTEXT),
            selection: color(COLOR_HIGHLIGHT),
            selected_ink: color(COLOR_HIGHLIGHTTEXT),
            link: color(COLOR_HOTLIGHT),
        }),
        reduce_motion,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use qterm_core::domain::settings::AppTheme;

    #[test]
    fn forced_palette_remains_active_across_themes_until_released() {
        let mut prefs = Preferences {
            system: Some(Palette {
                ink: 0xffffbb,
                paper: 0x110022,
                selection: 0x99ffcc,
                selected_ink: 0x000000,
                link: 0xaabbff,
            }),
            ..Default::default()
        };
        for base in [AppTheme::Dark, AppTheme::Light, AppTheme::Cyberpunk] {
            let t = prefs.apply(Theme::from(base));
            assert_eq!(t.canvas, 0x110022);
            assert_eq!(t.selection, 0x99ffcc);
            assert_eq!(t.foreground, 0xffffbb);
        }
        prefs.system = None;
        let light = Theme::from(AppTheme::Light);
        assert_eq!(prefs.apply(light).canvas, light.canvas);
        prefs.manual = true;
        assert_eq!(prefs.apply(light).canvas, 0xffffff);
    }
}
