//! Wire contracts for live connections. No on-disk format depends on this version.
use serde::{Deserialize, Serialize};

pub const API: &str = "/api/v2";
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
            capabilities: REQUIRED.iter().map(|v| (*v).to_owned()).collect(),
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
        ready.capabilities.push("extra".into());
        assert!(ready.supported());
        ready.protocol_version = 1;
        assert!(!ready.supported());
        ready.protocol_version = VERSION;
        ready.capabilities.remove(0);
        assert!(!ready.supported());
    }
}
