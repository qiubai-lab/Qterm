//! Native tokens mirror the three Qterm themes from scripts/fixtures/theme-tokens.json.
mod contrast;
mod materials;
pub use contrast::Palette;
use qterm_core::domain::settings::AppTheme;
use qterm_terminal::Color;

/// User-selectable sRGB values, independent of the active UI theme.
pub(crate) const SERVER_ICON_PRESETS: [(&str, u32); 10] = [
    ("珊瑚红", 0xff6969),
    ("橙色", 0xff9345),
    ("金黄", 0xf4c430),
    ("黄绿", 0xa1d64a),
    ("翠绿", 0x38cd80),
    ("青色", 0x22c8ce),
    ("天蓝", 0x41b3ff),
    ("靛蓝", 0x7785ff),
    ("紫色", 0xb781ff),
    ("粉色", 0xf36bb3),
];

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
    pub text_strong: u32,
    pub text_disabled: u32,
    pub muted: u32,
    pub dim: u32,
    pub icon: u32,
    pub accent: u32,
    pub accent_bg: u32,
    pub accent_contrast: u32,
    pub signature: u32,
    pub signature_contrast: u32,
    pub primary_action: u32,
    pub primary_action_contrast: u32,
    pub selection_marker: u32,
    pub selection_surface: u32,
    pub danger: u32,
    pub danger_bg: u32,
    pub warning: u32,
    pub warning_bg: u32,
    pub focus: u32,
    pub block_border: u32,
    pub block_border_active: u32,
    pub block_header_bg: u32,
    pub block_header_active_bg: u32,
    pub block_header_active_border: u32,
    pub block_active_endpoint_text: u32,
    pub workspace_tab_active_border: u32,
    pub workspace_tab_active_bg: u32,
    pub file_active_surface: u32,
    pub file_active_marker: u32,
    pub file_selection_surface: u32,
    pub file_selection_fg: u32,
    pub file_selection_secondary_fg: u32,
    pub file_selection_marker: u32,
    pub git_graph_lanes: [u32; 6],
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
                text_strong: 0xf5faf8,
                text_disabled: 0x62686d,
                muted: 0x9da3ad,
                dim: 0x747b86,
                icon: 0x858c96,
                accent: 0x75e6cf,
                accent_bg: 0x153b35,
                accent_contrast: 0x08201b,
                signature: 0x75e6cf,
                signature_contrast: 0x08201b,
                primary_action: 0x75e6cf,
                primary_action_contrast: 0x08201b,
                selection_marker: 0x75e6cf,
                selection_surface: 0x153b35,
                danger: 0xff7b77,
                danger_bg: 0x2a1918,
                warning: 0xc4a96e,
                warning_bg: 0x211c13,
                focus: 0x5fb3ff,
                block_border: 0x2a2d33,
                block_border_active: 0x5cae9e,
                block_header_bg: 0x16191d,
                block_header_active_bg: 0x182825,
                block_header_active_border: 0x36685f,
                block_active_endpoint_text: 0x75e6cf,
                workspace_tab_active_border: 0x3a3f46,
                workspace_tab_active_bg: 0x212429,
                file_active_surface: 0x162d2a,
                file_active_marker: 0x75e6cf,
                file_selection_surface: 0x23394d,
                file_selection_fg: 0xf5faf8,
                file_selection_secondary_fg: 0x747b86,
                file_selection_marker: 0x5fb3ff,
                git_graph_lanes: [0x68cbd6, 0xead797, 0xff9b96, 0x9fc5fa, 0xd9a8f3, 0x9bf5bd],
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
                text_strong: 0x202724,
                text_disabled: 0x6b7671,
                muted: 0x505b56,
                dim: 0x626d68,
                icon: 0x56635e,
                accent: 0x167b69,
                accent_bg: 0xdcefe9,
                accent_contrast: 0xffffff,
                signature: 0x167b69,
                signature_contrast: 0xffffff,
                primary_action: 0x167b69,
                primary_action_contrast: 0xffffff,
                selection_marker: 0x167b69,
                selection_surface: 0xdcefe9,
                danger: 0xb83a36,
                danger_bg: 0xfbe8e7,
                warning: 0x80651f,
                warning_bg: 0xf7f0d9,
                focus: 0x126fbb,
                block_border: 0xb8c2bd,
                block_border_active: 0x137865,
                block_header_bg: 0xf2f5f3,
                block_header_active_bg: 0xd7ece6,
                block_header_active_border: 0x58a08f,
                block_active_endpoint_text: 0x167b69,
                workspace_tab_active_border: 0xb7c2bd,
                workspace_tab_active_bg: 0xf2f5f3,
                file_active_surface: 0xe3f0ec,
                file_active_marker: 0x167b69,
                file_selection_surface: 0xd3e5f5,
                file_selection_fg: 0x202724,
                file_selection_secondary_fg: 0x626d68,
                file_selection_marker: 0x126fbb,
                git_graph_lanes: [0x167b83, 0x9a771e, 0xd7544f, 0x347fc5, 0x9861ba, 0x2e955f],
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
                text_strong: 0xf5f7f7,
                text_disabled: 0x758187,
                muted: 0xa7b2b5,
                dim: 0x7f8c91,
                icon: 0x89979d,
                accent: 0x00ddeb,
                accent_bg: 0x07383f,
                accent_contrast: 0x071014,
                signature: 0xfcee0a,
                signature_contrast: 0x171500,
                primary_action: 0xfcee0a,
                primary_action_contrast: 0x171500,
                selection_marker: 0xfcee0a,
                selection_surface: 0x2b2c12,
                danger: 0xff6b75,
                danger_bg: 0x35151b,
                warning: 0xe3a83b,
                warning_bg: 0x30220f,
                focus: 0x00ddeb,
                block_border: 0x2a3541,
                block_border_active: 0xfcee0a,
                block_header_bg: 0x151c24,
                block_header_active_bg: 0x292a14,
                block_header_active_border: 0x9a951a,
                block_active_endpoint_text: 0xff6b75,
                workspace_tab_active_border: 0x00ddeb,
                workspace_tab_active_bg: 0x0b2a33,
                file_active_surface: 0x242615,
                file_active_marker: 0xfcee0a,
                file_selection_surface: 0x2b2c12,
                file_selection_fg: 0xff6b75,
                file_selection_secondary_fg: 0xff6b75,
                file_selection_marker: 0xfcee0a,
                git_graph_lanes: [0x00ddeb, 0xfcee0a, 0xff7a83, 0x76beff, 0xe883ff, 0x83e9b2],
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

// Font stacks: the first installed family wins; CJK falls back per platform.
// Windows 11 ships Cascadia Mono and Segoe UI Variable; older systems keep
// Consolas and Segoe UI. See the design skill's typography reference.
// Embedded open-source fonts (SIL OFL 1.1) registered once at startup via
// GPUI's `text_system().add_fonts(...)`, paired with modern CJK fallbacks.
const EMBEDDED_FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/Inter-Variable.ttf"),
    include_bytes!("../assets/fonts/Geist-Variable.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../assets/fonts/FiraCode-Variable.ttf"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FontPreset {
    #[default]
    Modern,
    Studio,
    Engineer,
    Classic,
}

impl FontPreset {
    pub const ALL: [Self; 4] = [Self::Modern, Self::Studio, Self::Engineer, Self::Classic];

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Studio,
            2 => Self::Engineer,
            3 => Self::Classic,
            _ => Self::Modern,
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            Self::Modern => 0,
            Self::Studio => 1,
            Self::Engineer => 2,
            Self::Classic => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Modern => "现代精致",
            Self::Studio => "极简几何",
            Self::Engineer => "系统工程",
            Self::Classic => "经典原生",
        }
    }

    pub fn pair_tag(self) -> &'static str {
        match self {
            Self::Modern => "Inter · JetBrains Mono",
            Self::Studio => "Geist · Fira Code",
            Self::Engineer => "Inter · Cascadia Mono",
            Self::Classic => "系统默认 · Consolas",
        }
    }

    pub fn ui_stack(self) -> &'static [&'static str] {
        match self {
            Self::Modern | Self::Engineer => &["Inter", "Segoe UI Variable Text", "Segoe UI"],
            Self::Studio => &["Geist", "Inter", "Segoe UI"],
            Self::Classic => {
                if cfg!(target_os = "macos") {
                    &[".SystemUIFont"]
                } else if cfg!(target_os = "windows") {
                    &["Segoe UI Variable Text", "Segoe UI"]
                } else {
                    &["Cantarell", "Noto Sans", "DejaVu Sans"]
                }
            }
        }
    }

    pub fn mono_stack(self) -> &'static [&'static str] {
        match self {
            Self::Modern => &["JetBrains Mono", "Cascadia Mono", "Consolas"],
            Self::Studio => &["Fira Code", "JetBrains Mono", "Consolas"],
            Self::Engineer => {
                if cfg!(target_os = "macos") {
                    &["SF Mono", "SFMono-Regular", "JetBrains Mono", "Menlo"]
                } else {
                    &["Cascadia Mono", "JetBrains Mono", "Consolas"]
                }
            }
            Self::Classic => {
                if cfg!(target_os = "macos") {
                    &["Menlo", "Monaco", "JetBrains Mono"]
                } else if cfg!(target_os = "windows") {
                    &["Consolas", "JetBrains Mono"]
                } else {
                    &["DejaVu Sans Mono", "JetBrains Mono"]
                }
            }
        }
    }

    pub fn cjk_stack(self) -> &'static [&'static str] {
        match self {
            Self::Classic => {
                if cfg!(target_os = "windows") {
                    &["Microsoft YaHei UI", "Microsoft YaHei", "SimSun"]
                } else if cfg!(target_os = "macos") {
                    &["PingFang SC", "Hiragino Sans GB"]
                } else {
                    &["Noto Sans CJK SC", "WenQuanYi Micro Hei"]
                }
            }
            Self::Studio => {
                if cfg!(target_os = "windows") {
                    &[
                        "Noto Sans SC",
                        "HarmonyOS Sans SC",
                        "MiSans",
                        "Microsoft YaHei UI",
                    ]
                } else if cfg!(target_os = "macos") {
                    &["PingFang SC", "Hiragino Sans GB"]
                } else {
                    &[
                        "Noto Sans CJK SC",
                        "HarmonyOS Sans SC",
                        "Source Han Sans SC",
                    ]
                }
            }
            Self::Modern | Self::Engineer => {
                if cfg!(target_os = "windows") {
                    &[
                        "HarmonyOS Sans SC",
                        "MiSans",
                        "Noto Sans SC",
                        "Microsoft YaHei UI",
                        "Microsoft YaHei",
                        "SimSun",
                    ]
                } else if cfg!(target_os = "macos") {
                    &["PingFang SC", "Hiragino Sans GB"]
                } else {
                    &[
                        "HarmonyOS Sans SC",
                        "Noto Sans CJK SC",
                        "Source Han Sans SC",
                        "WenQuanYi Micro Hei",
                    ]
                }
            }
        }
    }

    pub fn mono(self) -> &'static str {
        if let Some(cache) = RESOLVED_PRESETS.get() {
            return cache[self.as_u8() as usize].mono;
        }
        self.mono_stack()[self.mono_stack().len() - 1]
    }

    pub fn ui_font(self) -> gpui::Font {
        if let Some(cache) = RESOLVED_PRESETS.get() {
            return cache[self.as_u8() as usize].ui_font.clone();
        }
        gpui::font(self.ui_stack()[self.ui_stack().len() - 1])
    }

    pub fn mono_font(self) -> gpui::Font {
        if let Some(cache) = RESOLVED_PRESETS.get() {
            return cache[self.as_u8() as usize].mono_font.clone();
        }
        gpui::font(self.mono_stack()[self.mono_stack().len() - 1])
    }
}

struct ResolvedPreset {
    mono: &'static str,
    ui_font: gpui::Font,
    mono_font: gpui::Font,
}

static RESOLVED_PRESETS: std::sync::OnceLock<[ResolvedPreset; 4]> = std::sync::OnceLock::new();
static ACTIVE_PRESET: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn first_installed(families: &[String], stack: &'static [&'static str]) -> Option<&'static str> {
    stack
        .iter()
        .copied()
        .find(|name| name.starts_with('.') || families.iter().any(|s| s == name))
}

fn resolve_preset(preset: FontPreset, families: &[String]) -> ResolvedPreset {
    let cjk: Vec<String> = preset
        .cjk_stack()
        .iter()
        .filter(|name| families.iter().any(|s| s == *name))
        .map(|name| (*name).to_owned())
        .collect();
    let fallbacks = (!cjk.is_empty()).then(|| gpui::FontFallbacks::from_fonts(cjk));

    let mono = first_installed(families, preset.mono_stack())
        .unwrap_or(preset.mono_stack()[preset.mono_stack().len() - 1]);
    let ui_primary = first_installed(families, preset.ui_stack())
        .unwrap_or(preset.ui_stack()[preset.ui_stack().len() - 1]);

    let mut ui_font = gpui::font(ui_primary);
    ui_font.fallbacks = fallbacks.clone();

    let mut mono_font = gpui::font(mono);
    mono_font.fallbacks = fallbacks;

    ResolvedPreset {
        mono,
        ui_font,
        mono_font,
    }
}

/// Register embedded Inter, Geist, JetBrains Mono & Fira Code fonts and
/// pre-resolve all 4 presets once at startup so per-frame lookups are O(1).
pub(crate) fn configure_fonts(cx: &gpui::App) {
    let embedded = EMBEDDED_FONTS
        .iter()
        .map(|bytes| std::borrow::Cow::Borrowed(*bytes))
        .collect();
    let _ = cx.text_system().add_fonts(embedded);
    let families = cx.text_system().all_font_names();
    let resolved = FontPreset::ALL.map(|preset| resolve_preset(preset, &families));
    let _ = RESOLVED_PRESETS.set(resolved);
}

pub fn current_font_preset() -> FontPreset {
    FontPreset::from_u8(ACTIVE_PRESET.load(std::sync::atomic::Ordering::Relaxed))
}

pub fn set_font_preset(preset: FontPreset) {
    ACTIVE_PRESET.store(preset.as_u8(), std::sync::atomic::Ordering::Relaxed);
}

#[derive(serde::Serialize, serde::Deserialize)]
struct FontPresetFile {
    preset: FontPreset,
}

pub fn load_font_preset(root: &std::path::Path) -> std::io::Result<FontPreset> {
    let path = root.join("device/font-preset-gpui.json");
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice::<FontPresetFile>(&bytes)?.preset),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(FontPreset::default()),
        Err(e) => Err(e),
    }
}

pub fn save_font_preset(root: &std::path::Path, preset: FontPreset) -> std::io::Result<()> {
    let dir = root.join("device");
    std::fs::create_dir_all(&dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
    serde_json::to_writer(&mut temp, &FontPresetFile { preset })?;
    temp.persist(dir.join("font-preset-gpui.json"))?;
    Ok(())
}

/// Monospace family for the terminal, paths, hashes and numeric inputs.
pub fn mono() -> &'static str {
    current_font_preset().mono()
}

/// Monospace [`gpui::Font`] with CJK fallbacks for terminal grid painting.
pub fn mono_font() -> gpui::Font {
    current_font_preset().mono_font()
}

/// Proportional UI family applied once at the workbench root.
pub fn ui_font() -> gpui::Font {
    current_font_preset().ui_font()
}

/// Tabular figures keep counters, sizes and timers from jittering in width.
pub fn tabular_figures() -> gpui::FontFeatures {
    gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

#[cfg(test)]
mod parity_tests {
    use super::Theme;
    use qterm_core::domain::settings::AppTheme;
    use serde_json::Value;

    fn hex(value: &Value) -> u32 {
        let text = value.as_str().expect("hex string");
        u32::from_str_radix(text.trim_start_matches('#'), 16).expect("valid hex")
    }

    #[test]
    fn native_themes_match_shared_theme_tokens_fixture() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../scripts/fixtures/theme-tokens.json"))
                .expect("theme-tokens.json");
        for (key, variant) in [
            ("dark", AppTheme::Dark),
            ("light", AppTheme::Light),
            ("cyberpunk", AppTheme::Cyberpunk),
        ] {
            let entry = &fixture["themes"][key];
            let t = Theme::from(variant);
            assert_eq!(t.chrome, hex(&entry["chrome"]), "{key}.chrome");
            assert_eq!(t.canvas, hex(&entry["canvas"]), "{key}.canvas");
            assert_eq!(t.surface, hex(&entry["surface"]), "{key}.surface");
            assert_eq!(t.raised, hex(&entry["raised"]), "{key}.raised");
            assert_eq!(t.hover, hex(&entry["hover"]), "{key}.hover");
            assert_eq!(t.border, hex(&entry["border"]), "{key}.border");
            assert_eq!(t.subtle, hex(&entry["subtle"]), "{key}.subtle");
            assert_eq!(t.text, hex(&entry["text"]), "{key}.text");
            assert_eq!(t.text_strong, hex(&entry["textStrong"]), "{key}.textStrong");
            assert_eq!(
                t.text_disabled,
                hex(&entry["textDisabled"]),
                "{key}.textDisabled"
            );
            assert_eq!(t.muted, hex(&entry["muted"]), "{key}.muted");
            assert_eq!(t.dim, hex(&entry["dim"]), "{key}.dim");
            assert_eq!(t.icon, hex(&entry["icon"]), "{key}.icon");
            assert_eq!(t.accent, hex(&entry["accent"]), "{key}.accent");
            assert_eq!(t.accent_bg, hex(&entry["accentBg"]), "{key}.accentBg");
            assert_eq!(
                t.accent_contrast,
                hex(&entry["accentContrast"]),
                "{key}.accentContrast"
            );
            assert_eq!(t.signature, hex(&entry["signature"]), "{key}.signature");
            assert_eq!(
                t.signature_contrast,
                hex(&entry["signatureContrast"]),
                "{key}.signatureContrast"
            );
            assert_eq!(
                t.primary_action,
                hex(&entry["primaryAction"]),
                "{key}.primaryAction"
            );
            assert_eq!(
                t.primary_action_contrast,
                hex(&entry["primaryActionContrast"]),
                "{key}.primaryActionContrast"
            );
            assert_eq!(
                t.selection_marker,
                hex(&entry["selectionMarker"]),
                "{key}.selectionMarker"
            );
            assert_eq!(
                t.selection_surface,
                hex(&entry["selectionSurface"]),
                "{key}.selectionSurface"
            );
            assert_eq!(t.danger, hex(&entry["danger"]), "{key}.danger");
            assert_eq!(t.danger_bg, hex(&entry["dangerBg"]), "{key}.dangerBg");
            assert_eq!(t.warning, hex(&entry["warning"]), "{key}.warning");
            assert_eq!(t.warning_bg, hex(&entry["warningBg"]), "{key}.warningBg");
            assert_eq!(t.focus, hex(&entry["focus"]), "{key}.focus");
            assert_eq!(
                t.block_border,
                hex(&entry["blockBorder"]),
                "{key}.blockBorder"
            );
            assert_eq!(
                t.block_border_active,
                hex(&entry["blockBorderActive"]),
                "{key}.blockBorderActive"
            );
            assert_eq!(
                t.block_header_bg,
                hex(&entry["blockHeaderBg"]),
                "{key}.blockHeaderBg"
            );
            assert_eq!(
                t.block_header_active_bg,
                hex(&entry["blockHeaderActiveBg"]),
                "{key}.blockHeaderActiveBg"
            );
            assert_eq!(
                t.block_header_active_border,
                hex(&entry["blockHeaderActiveBorder"]),
                "{key}.blockHeaderActiveBorder"
            );
            assert_eq!(
                t.block_active_endpoint_text,
                hex(&entry["blockActiveEndpointText"]),
                "{key}.blockActiveEndpointText"
            );
            assert_eq!(
                t.workspace_tab_active_border,
                hex(&entry["workspaceTabActiveBorder"]),
                "{key}.workspaceTabActiveBorder"
            );
            assert_eq!(
                t.workspace_tab_active_bg,
                hex(&entry["workspaceTabActiveBg"]),
                "{key}.workspaceTabActiveBg"
            );
            assert_eq!(
                t.file_active_surface,
                hex(&entry["fileActiveSurface"]),
                "{key}.fileActiveSurface"
            );
            assert_eq!(
                t.file_active_marker,
                hex(&entry["fileActiveMarker"]),
                "{key}.fileActiveMarker"
            );
            assert_eq!(
                t.file_selection_surface,
                hex(&entry["fileSelectionSurface"]),
                "{key}.fileSelectionSurface"
            );
            assert_eq!(
                t.file_selection_fg,
                hex(&entry["fileSelectionForeground"]),
                "{key}.fileSelectionForeground"
            );
            assert_eq!(
                t.file_selection_secondary_fg,
                hex(&entry["fileSelectionSecondaryForeground"]),
                "{key}.fileSelectionSecondaryForeground"
            );
            assert_eq!(
                t.file_selection_marker,
                hex(&entry["fileSelectionMarker"]),
                "{key}.fileSelectionMarker"
            );
            for (i, lane) in entry["gitGraphLanes"]
                .as_array()
                .expect("gitGraphLanes")
                .iter()
                .enumerate()
            {
                assert_eq!(t.git_graph_lanes[i], hex(lane), "{key}.gitGraphLanes[{i}]");
            }
            assert_eq!(t.foreground, hex(&entry["foreground"]), "{key}.foreground");
            assert_eq!(t.cursor, hex(&entry["cursor"]), "{key}.cursor");
            assert_eq!(t.selection, hex(&entry["selection"]), "{key}.selection");
            assert_eq!(
                t.selection_foreground,
                hex(&entry["selectionForeground"]),
                "{key}.selectionForeground"
            );
            for (i, color) in entry["ansi"].as_array().expect("ansi").iter().enumerate() {
                assert_eq!(t.ansi[i], hex(color), "{key}.ansi[{i}]");
            }
        }
    }
}
