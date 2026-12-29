//! Wire contracts for live connections. No on-disk format depends on this version.
use serde::{Deserialize, Serialize};

pub const API: &str = "/api/v2";
pub const PASSWORD: &str = "/auth/password";

/// ANSI 0..15, foreground, background and cursor. Fixed-size RGB triplets
/// reject out-of-range channels and unbounded arrays at deserialization.
pub type TerminalPalette = [[u8; 3]; 19];
pub const TERMINAL_PALETTE: &str = "terminalPalette";

pub const CHANGE_LOGIN_PASSWORD: &str = "changeLoginPassword";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChangeLoginPassword<T = String> {
    pub old_password: T,
    pub master_password: T,
    pub new_password: T,
}

pub fn valid_login_password(password: &str) -> bool {
    (12..=1024).contains(&password.len()) && !password.contains(['\r', '\n'])
}

pub const VERSION: u8 = 2;
pub const RUNTIME: &str = "qterm-server";
pub const REQUIRED: &[&str] = &[
    "bootstrap",
    "ackBytes",
    "draftSplice",
    "bootstrapDelta",
    "eventStream",
    "directAttach",
    "draftManifest",
    "writeReceipts",
    "configSync",
];
pub const OUTPUT_WINDOW: usize = 256 * 1024;
pub const ACK_BATCH: usize = OUTPUT_WINDOW / 4;
pub const HEARTBEAT_SECS: u64 = 10;
pub const IDLE_SECS: u64 = 30;

pub fn supports(capabilities: &[String]) -> bool {
    REQUIRED
        .iter()
        .all(|name| capabilities.iter().any(|cap| cap == name))
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ready {
    #[serde(rename = "type")]
    pub kind: String,
    pub runtime: String,
    pub protocol_version: u8,
    pub capabilities: Vec<String>,
    pub instance_id: String,
    pub locked: bool,
}

impl Ready {
    pub fn new(instance_id: String, locked: bool) -> Self {
        Self {
            kind: "ready".into(),
            runtime: RUNTIME.into(),
            protocol_version: VERSION,
            capabilities: REQUIRED
                .iter()
                .copied()
                .chain([CHANGE_LOGIN_PASSWORD, TERMINAL_PALETTE])
                .map(str::to_owned)
                .collect(),
            instance_id,
            locked,
        }
    }
    pub fn supported(&self) -> bool {
        self.kind == "ready"
            && self.runtime == RUNTIME
            && self.protocol_version == VERSION
            && !self.instance_id.is_empty()
            && supports(&self.capabilities)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_capabilities_and_version_must_match_but_extensions_are_allowed() {
        let mut ready = Ready::new("instance".into(), true);
        assert!(
            ready
                .capabilities
                .iter()
                .any(|name| name == CHANGE_LOGIN_PASSWORD)
        );
        assert!(
            ready
                .capabilities
                .iter()
                .any(|name| name == TERMINAL_PALETTE)
        );
        ready
            .capabilities
            .retain(|name| name != CHANGE_LOGIN_PASSWORD && name != TERMINAL_PALETTE);
        assert!(ready.supported());
        ready.capabilities.push("extra".into());
        assert!(ready.supported());
        ready.protocol_version = 1;
        assert!(!ready.supported());
        ready.protocol_version = VERSION;
        ready.capabilities.remove(0);
        assert!(!ready.supported());
    }

    #[test]
    fn terminal_palette_requires_exactly_nineteen_rgb_triplets() {
        let mut colors = vec![[0_u16, 128, 255]; 19];
        let decode = |colors: &[[u16; 3]]| {
            serde_json::from_value::<TerminalPalette>(serde_json::json!(colors))
        };
        assert!(decode(&colors).is_ok());
        assert!(decode(&colors[..18]).is_err());
        colors[1][2] = 256;
        assert!(decode(&colors).is_err());
        colors[1][2] = 255;
        colors.push([0; 3]);
        assert!(decode(&colors).is_err());
    }
}
