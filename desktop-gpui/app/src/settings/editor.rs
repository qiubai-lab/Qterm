//! Pure state machine and validation rules for the redesigned Settings dialog.
use super::{AppPreferences, Setting, WorkspacePreferences};
use crate::dialogs::Field;
use gpui::ScrollHandle;
use qterm_core::domain::settings::{AppTheme, AppearanceSettings, SecuritySettings};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsTab {
    General,
    Appearance,
    Typography,
    Security,
    Advanced,
    About,
}

impl SettingsTab {
    pub fn list(_local: bool) -> Vec<Self> {
        vec![
            Self::General,
            Self::Appearance,
            Self::Typography,
            Self::Security,
            Self::Advanced,
            Self::About,
        ]
    }

    pub fn from_index(index: usize, local: bool) -> Self {
        let tabs = Self::list(local);
        tabs.get(index).copied().unwrap_or(Self::General)
    }

    pub fn meta(
        self,
    ) -> (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    ) {
        match self {
            Self::General => (
                "settings",
                "通用",
                "数据与存储",
                "通用",
                "配置 Qterm 数据根目录与存储路径。",
            ),
            Self::Appearance => (
                "eye",
                "外观",
                "主题、布局与动画",
                "外观",
                "主题、布局与动画对本机所有环境生效。",
            ),
            Self::Typography => (
                "edit",
                "字体",
                "字体风格与字号",
                "字体",
                "字体和各面板字号在本机所有环境中生效。",
            ),
            Self::Security => (
                "lock",
                "安全",
                "凭证与终端锁定",
                "安全",
                "管理当前环境的凭证库和工作区自动锁定策略。",
            ),
            Self::Advanced => (
                "terminal",
                "高级",
                "终端集成",
                "高级",
                "目录跟踪与 Bash 历史设置适用于当前环境，任务状态与通知设置适用于本机所有环境。",
            ),
            Self::About => (
                "help",
                "关于",
                "版本与更新",
                "更新与关于",
                "查看当前运行环境、协议兼容性与启动更新偏好。",
            ),
        }
    }

    pub fn group_label(self) -> &'static str {
        match self {
            Self::General
            | Self::Appearance
            | Self::Typography
            | Self::Security
            | Self::Advanced => "设置",
            Self::About => "应用",
        }
    }
}

pub struct FontRowSpec {
    pub label: &'static str,
    pub range: &'static str,
    pub max: u8,
    pub default: u8,
}

pub const FONT_ROWS: [FontRowSpec; 3] = [
    FontRowSpec {
        label: "终端字号",
        range: "10–32 px",
        max: 32,
        default: 13,
    },
    FontRowSpec {
        label: "文件浏览器字号",
        range: "10–20 px",
        max: 20,
        default: 11,
    },
    FontRowSpec {
        label: "Git 面板字号",
        range: "10–20 px",
        max: 20,
        default: 11,
    },
];

pub const CREDENTIAL_PRESETS: [(&str, &str); 8] = [
    ("5分", "300"),
    ("15分", "900"),
    ("30分", "1800"),
    ("1小时", "3600"),
    ("2小时", "7200"),
    ("4小时", "14400"),
    ("8小时", "28800"),
    ("24小时", "86400"),
];

pub const TERMINAL_LOCK_PRESETS: [(&str, &str); 5] = [
    ("5分", "300"),
    ("15分", "900"),
    ("30分", "1800"),
    ("1小时", "3600"),
    ("2小时", "7200"),
];

pub struct SettingsEditor {
    pub local: bool,
    pub last_sync: Option<u64>,
    pub location_managed: bool,
    pub active_root: String,
    pub pending_root: Option<String>,
    pub default_root: Option<String>,
    pub tab: SettingsTab,
    pub font_tab: usize,
    pub prev_direction: f32,
    pub pages: crate::ui::transition::Switch<SettingsTab>,
    pub theme: AppTheme,
    pub workspace: WorkspacePreferences,
    pub switch_preview: usize,
    pub font_preset: crate::theme::FontPreset,
    /// Fields: 0..3 = font sizes, 3..5 = security lock seconds, 5 = config root path.
    pub fields: Vec<Field>,
    pub active_field: Option<usize>,
    pub feedback: Option<(String, bool)>,
    pub detail_scroll: ScrollHandle,
}

impl SettingsEditor {
    pub fn new(
        app: AppPreferences,
        security: SecuritySettings,
        local: bool,
        location_managed: bool,
        active_root: String,
        default_root: Option<String>,
        tab: SettingsTab,
    ) -> Self {
        let a = app.appearance;
        let fmt_opt = |v: Option<u32>| v.map(|x| x.to_string()).unwrap_or_default();
        let fields = vec![
            Field::new("终端字号", a.terminal_font_size.pixels().to_string(), false),
            Field::new(
                "文件浏览器字号",
                a.file_browser_font_size.pixels().to_string(),
                false,
            ),
            Field::new("Git 面板字号", a.git_font_size.pixels().to_string(), false),
            Field::new(
                "凭证库自动锁定（秒）",
                fmt_opt(security.credential_auto_lock_after_seconds),
                false,
            ),
            Field::new(
                "工作区空闲锁定（秒）",
                fmt_opt(security.terminal_auto_lock_after_seconds),
                false,
            ),
            Field::new("配置根目录", active_root.clone(), false),
        ];
        Self {
            local,
            last_sync: None,
            location_managed,
            active_root,
            pending_root: None,
            default_root,
            tab,
            font_tab: 0,
            prev_direction: 0.0,
            pages: Default::default(),
            theme: a.theme,
            workspace: app.workspace,
            switch_preview: 0,
            font_preset: app.font_preset,
            fields,
            active_field: None,
            feedback: None,
            detail_scroll: Default::default(),
        }
    }

    pub fn can_edit_root(&self) -> bool {
        self.local && self.location_managed
    }

    pub fn display_root(&self) -> String {
        let draft = self.fields[5].value().trim();
        if draft.is_empty() {
            self.active_root.clone()
        } else {
            draft.to_owned()
        }
    }

    pub fn set_pending_root(&mut self, next: String) {
        let is_pending = next != self.active_root;
        self.pending_root = is_pending.then_some(next.clone());
        if self.fields[5].value().trim() == self.active_root && is_pending {
            self.set_field_value(5, &next);
        }
    }

    pub fn root_dirty(&self) -> bool {
        let current_saved = self
            .pending_root
            .as_deref()
            .unwrap_or(self.active_root.as_str());
        self.fields[5].value().trim() != current_saved
    }

    pub fn tabs(&self) -> Vec<SettingsTab> {
        SettingsTab::list(self.local)
    }

    pub fn tab_index(&self) -> usize {
        self.tabs().iter().position(|t| *t == self.tab).unwrap_or(0)
    }

    pub fn select_tab(&mut self, next: SettingsTab) {
        if self.tab == next {
            return;
        }
        let tabs = self.tabs();
        let old_idx = tabs.iter().position(|t| *t == self.tab).unwrap_or(0);
        let new_idx = tabs.iter().position(|t| *t == next).unwrap_or(0);
        self.prev_direction = if new_idx >= old_idx { 1.0 } else { -1.0 };
        self.tab = next;
        self.switch_preview = 0;
        self.active_field = None;
        self.feedback = None;
        self.detail_scroll.set_offset(Default::default());
    }

    pub fn step_tab(&mut self, delta: isize) {
        let tabs = self.tabs();
        let len = tabs.len() as isize;
        let cur = self.tab_index() as isize;
        let next = tabs[(cur + delta).rem_euclid(len) as usize];
        self.select_tab(next);
    }

    pub fn select_font_tab(&mut self, index: usize) {
        let next = index.min(FONT_ROWS.len().saturating_sub(1));
        if self.font_tab != next {
            self.font_tab = next;
            self.active_field = None;
            self.feedback = None;
        }
    }

    pub fn tab_field_range(&self) -> std::ops::Range<usize> {
        match self.tab {
            SettingsTab::Typography => self.font_tab..self.font_tab + 1,
            SettingsTab::Security => 3..5,
            SettingsTab::General if self.can_edit_root() => 5..6,
            _ => 0..0,
        }
    }

    pub fn cycle_field(&mut self, reverse: bool) {
        let range = self.tab_field_range();
        if range.is_empty() {
            self.active_field = None;
            return;
        }
        let len = range.len();
        let next_offset = match self.active_field {
            Some(i) if range.contains(&i) => {
                let offset = i - range.start;
                if reverse {
                    (offset + len - 1) % len
                } else {
                    (offset + 1) % len
                }
            }
            _ => {
                if reverse {
                    len - 1
                } else {
                    0
                }
            }
        };
        self.active_field = Some(range.start + next_offset);
    }

    pub fn current_field_mut(&mut self) -> Option<&mut Field> {
        let idx = self.active_field?;
        if !self.tab_field_range().contains(&idx) {
            return None;
        }
        self.fields.get_mut(idx)
    }

    pub fn set_field_value(&mut self, index: usize, value: &str) {
        if let Some(field) = self.fields.get_mut(index) {
            field.take();
            field.insert(value);
        }
    }

    pub fn toggle_security_lock(&mut self, field_index: usize, default_seconds: &str) {
        let enabled = !self.fields[field_index].value().trim().is_empty();
        if enabled {
            self.set_field_value(field_index, "");
            if self.active_field == Some(field_index) {
                self.active_field = None;
            }
        } else {
            self.set_field_value(field_index, default_seconds);
        }
        self.clear_feedback();
    }

    pub fn step_font(&mut self, row: usize, delta: i16) -> Option<u8> {
        let spec = FONT_ROWS.get(row)?;
        let cur = self
            .fields
            .get(row)?
            .value()
            .trim()
            .parse::<i16>()
            .unwrap_or(i16::from(spec.default));
        let next = (cur + delta).clamp(10, i16::from(spec.max)) as u8;
        self.set_field_value(row, &next.to_string());
        Some(next)
    }

    pub fn reset_font(&mut self, row: usize) -> Option<u8> {
        let spec = FONT_ROWS.get(row)?;
        self.set_field_value(row, &spec.default.to_string());
        Some(spec.default)
    }

    // A save can finish after the user has moved to another page. Keep its drafts intact.
    pub(super) fn sync_saved(&mut self, saved: Setting) {
        match saved {
            Setting::Appearance(theme, _) => self.theme = theme,
            Setting::Typography(a, _) => {
                self.set_field_value(0, &a.terminal_font_size.pixels().to_string());
                self.set_field_value(1, &a.file_browser_font_size.pixels().to_string());
                self.set_field_value(2, &a.git_font_size.pixels().to_string());
            }
            Setting::Security(s) => {
                let fmt_opt = |v: Option<u32>| v.map(|x| x.to_string()).unwrap_or_default();
                self.set_field_value(3, &fmt_opt(s.credential_auto_lock_after_seconds));
                self.set_field_value(4, &fmt_opt(s.terminal_auto_lock_after_seconds));
            }
            Setting::Activity(..) | Setting::Terminal(_) | Setting::Updates(_) => {}
        }
    }

    pub fn set_feedback(&mut self, message: impl Into<String>, is_error: bool) {
        self.feedback = Some((message.into(), is_error));
    }

    pub fn clear_feedback(&mut self) {
        self.feedback = None;
    }

    pub fn security_dirty(&self, saved: SecuritySettings) -> bool {
        let fmt_opt = |v: Option<u32>| v.map(|x| x.to_string()).unwrap_or_default();
        self.fields[3].value().trim() != fmt_opt(saved.credential_auto_lock_after_seconds)
            || self.fields[4].value().trim() != fmt_opt(saved.terminal_auto_lock_after_seconds)
    }

    pub fn parse_typography(
        &self,
        saved_theme: AppTheme,
    ) -> Result<AppearanceSettings, (usize, &'static str)> {
        let parse_px = |i: usize| self.fields[i].value().trim().parse::<u8>().unwrap_or(0);
        let terminal_font_size = parse_px(0)
            .try_into()
            .map_err(|_| (0, "终端字号需在 10–32 px 之间"))?;
        let file_browser_font_size = parse_px(1)
            .try_into()
            .map_err(|_| (1, "文件浏览器字号需在 10–20 px 之间"))?;
        let git_font_size = parse_px(2)
            .try_into()
            .map_err(|_| (2, "Git 面板字号需在 10–20 px 之间"))?;
        Ok(AppearanceSettings {
            theme: saved_theme,
            terminal_font_size,
            file_browser_font_size,
            git_font_size,
        })
    }

    pub fn parse_security(&self) -> Result<SecuritySettings, (usize, &'static str)> {
        let cred = parse_duration(self.fields[3].value())
            .map_err(|_| (3, "请输入 60–86400 的整数或留空关闭"))?;
        let term = parse_duration(self.fields[4].value())
            .map_err(|_| (4, "请输入 60–86400 的整数或留空关闭"))?;
        SecuritySettings::new(cred, term).map_err(|_| (3, "自动锁定时间需在 60–86400 秒之间"))
    }
}

fn parse_duration(text: &str) -> Result<Option<u32>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<u32>().map(Some).map_err(|_| ())
}

pub fn format_lock_badge(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "已关闭".to_owned();
    }
    match trimmed.parse::<u32>() {
        Ok(secs) if secs >= 3600 && secs.is_multiple_of(3600) => format!("{} 小时", secs / 3600),
        Ok(secs) if secs >= 60 && secs.is_multiple_of(60) => format!("{} 分钟", secs / 60),
        Ok(secs) => format!("{secs} 秒"),
        Err(_) => "待修正".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_font_clamps_to_panel_limits_and_parses_typography() {
        let mut ed = SettingsEditor::new(
            AppPreferences::default(),
            SecuritySettings::default(),
            true,
            true,
            "/tmp/qterm".into(),
            Some("/tmp/qterm".into()),
            SettingsTab::Typography,
        );
        assert_eq!(ed.step_font(0, 1), Some(14));
        assert_eq!(ed.step_font(0, 100), Some(32));
        assert_eq!(ed.step_font(1, -50), Some(10));
        assert_eq!(ed.reset_font(0), Some(13));
        assert!(ed.parse_typography(AppTheme::Light).is_ok());

        ed.set_field_value(2, "25");
        assert_eq!(ed.parse_typography(AppTheme::Light).unwrap_err().0, 2);
    }

    #[test]
    fn only_the_visible_size_field_receives_keyboard_input() {
        let mut ed = SettingsEditor::new(
            AppPreferences::default(),
            SecuritySettings::default(),
            true,
            true,
            "/tmp/qterm".into(),
            None,
            SettingsTab::Appearance,
        );
        ed.cycle_field(false);
        assert!(ed.active_field.is_none());
        ed.select_tab(SettingsTab::Typography);
        for (i, spec) in FONT_ROWS.iter().enumerate() {
            ed.select_font_tab(i);
            assert!(ed.current_field_mut().is_none());
            ed.cycle_field(false);
            assert_eq!(ed.current_field_mut().unwrap().label, spec.label);
            ed.cycle_field(true);
            assert_eq!(ed.active_field, Some(i));
        }
        ed.select_tab(SettingsTab::Appearance);
        assert!(ed.current_field_mut().is_none());
    }

    #[test]
    fn theme_and_typography_saves_preserve_the_other_pages_draft() {
        let mut ed = SettingsEditor::new(
            AppPreferences::default(),
            SecuritySettings::default(),
            false,
            false,
            "/data".into(),
            None,
            SettingsTab::Typography,
        );
        ed.set_field_value(1, "21");
        ed.sync_saved(Setting::Appearance(
            AppTheme::Light,
            WorkspacePreferences::default(),
        ));
        assert_eq!(ed.fields[1].value(), "21");

        ed.set_field_value(1, "18");
        ed.theme = AppTheme::Dark;
        let sizes = ed.parse_typography(AppTheme::Light).unwrap();
        assert_eq!(sizes.theme, AppTheme::Light);
        assert_eq!(sizes.file_browser_font_size.pixels(), 18);
        ed.sync_saved(Setting::Typography(sizes, ed.font_preset));
        assert_eq!(ed.theme, AppTheme::Dark);
    }

    #[test]
    fn tab_navigation_and_security_validation_respect_bounds() {
        let mut ed = SettingsEditor::new(
            AppPreferences::default(),
            SecuritySettings::default(),
            false,
            false,
            "/data".into(),
            None,
            SettingsTab::Appearance,
        );
        assert!(ed.tabs().contains(&SettingsTab::General));
        assert!(!ed.can_edit_root());
        ed.step_tab(1);
        assert_eq!(ed.tab, SettingsTab::Typography);
        assert_eq!(ed.prev_direction, 1.0);
        ed.step_tab(1);
        assert_eq!(ed.tab, SettingsTab::Security);

        ed.set_field_value(3, "30");
        assert!(ed.parse_security().is_err());

        ed.set_field_value(3, "900");
        ed.set_field_value(4, "");
        let parsed = ed.parse_security().unwrap();
        assert_eq!(parsed.credential_auto_lock_after_seconds, Some(900));
        assert_eq!(parsed.terminal_auto_lock_after_seconds, None);
        assert_eq!(format_lock_badge("900"), "15 分钟");
        assert_eq!(format_lock_badge(""), "已关闭");
    }
}
