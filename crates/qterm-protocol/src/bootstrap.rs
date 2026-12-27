//! Version tags are scoped to a single server process and never persisted.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const REVISION_HEADER: &str = "x-qterm-revisions";
pub const MODULES: [&str; 5] = ["workspace", "profiles", "settings", "sessions", "drafts"];

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Cursor {
    pub instance_id: String,
    pub revisions: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DraftMeta {
    pub draft_id: String,
    pub revision: u64,
    pub size: usize,
    pub dirty: bool,
    pub cleared: bool,
}
pub type Manifest = BTreeMap<String, DraftMeta>;
