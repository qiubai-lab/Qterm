//! Both switches are per-device. The server does not determine whether
//! messages from a terminal may be shown on this computer.
use qterm_core::{
    domain::settings::SettingsError,
    infrastructure::persistence::json_notification_settings_repository::JsonNotificationSettingsRepository as File,
    ports::notification::NotificationSettingsRepository,
};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Preferences {
    pub enabled: bool,
    pub body: bool,
}

#[derive(Clone, Copy)]
pub enum Change {
    Enabled(bool),
    Body(bool),
}

fn switches(root: &Path) -> (File, File) {
    let device = root.join("device");
    (
        File::new(device.join("notifications.json")),
        File::with_default(device.join("notification-content.json"), false),
    )
}

impl Preferences {
    pub fn load(root: &Path) -> (Self, bool) {
        let (enabled, body) = switches(root);
        let (enabled, body) = (enabled.load(), body.load());
        let failed = enabled.is_err() || body.is_err();
        (
            Self {
                enabled: enabled.unwrap_or(false),
                body: body.unwrap_or(false),
            },
            failed,
        )
    }
}

impl Change {
    pub fn save(self, root: &Path) -> Result<(), SettingsError> {
        let (enabled, body) = switches(root);
        match self {
            Self::Enabled(value) => enabled.save(value),
            Self::Body(value) => body.save(value),
        }
    }

    pub fn apply(self, to: &mut Preferences) {
        match self {
            Self::Enabled(value) => to.enabled = value,
            Self::Body(value) => to.body = value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_use_their_historical_files_and_fail_closed_independently() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let prefs = |enabled, body| (Preferences { enabled, body }, false);
        assert_eq!(Preferences::load(root), prefs(true, false));
        Change::Body(true).save(root).unwrap();
        assert_eq!(Preferences::load(root), prefs(true, true));
        Change::Enabled(false).save(root).unwrap();
        assert_eq!(Preferences::load(root), prefs(false, true));
        let file = root.join("device/notification-content.json");
        let future = br#"{"schemaVersion":2,"enabled":true}"#;
        std::fs::write(&file, future).unwrap();
        Change::Enabled(true).save(root).unwrap();
        assert_eq!(
            Preferences::load(root),
            (
                Preferences {
                    enabled: true,
                    body: false
                },
                true
            )
        );
        assert!(Change::Body(true).save(root).is_err());
        assert_eq!(std::fs::read(file).unwrap(), future);
    }
}
