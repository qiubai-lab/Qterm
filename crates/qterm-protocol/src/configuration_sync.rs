pub use qterm_core::domain::configuration_sync::Receipt;
use qterm_core::{
    domain::{
        configuration_merge::MergeOptions,
        configuration_sync::{Change, Direction, Manifest},
    },
    infrastructure::persistence::json_credential_vault::sync::{Parcels, TransferKey},
};
use serde::{Deserialize, Serialize};

pub const AUTHORIZE: &str = "/config-sync/authorize";
pub const PREVIEW: &str = "/config-sync/preview";
pub const COMMIT: &str = "/config-sync/commit";
pub const CANCEL: &str = "/config-sync/cancel";
pub const RESULT: &str = "/config-sync/result";
pub const MAX_BODY: usize = 24 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Authorize {
    pub direction: Direction,
    pub options: MergeOptions,
    pub password: String,
    pub master: String,
    pub key: TransferKey,
}
#[derive(Serialize, Deserialize)]
pub struct Authorized {
    pub operation: String,
    pub manifest: Manifest,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preview {
    pub operation: String,
    pub upload: Vec<Change>,
    pub download: Vec<String>,
}
#[derive(Serialize, Deserialize)]
pub struct Ticket {
    pub operation: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Commit {
    pub operation: String,
    pub parcels: Parcels,
}
#[derive(Serialize, Deserialize)]
pub struct Applied {
    pub receipt: Receipt,
    pub parcels: Parcels,
}
