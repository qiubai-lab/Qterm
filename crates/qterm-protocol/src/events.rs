//! Environment notifications. File and Git payloads stay on the HTTP API.
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub const ENDPOINT: &str = "/events";
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Command<T = Value> {
    Subscribe { id: String, target: T },
    WatchTransfer { id: String },
    Unsubscribe { id: String },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CatalogChanges {
    pub profiles: u64,
    pub settings: u64,
    pub sessions: u64,
    pub credentials: u64,
    pub network: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    RepositoryChanged {
        id: String,
        revision: u64,
    },
    SubscriptionError {
        id: String,
        error: Value,
    },
    TransferProgress {
        id: String,
        received_bytes: u64,
        transferred_bytes: u64,
        total_bytes: u64,
    },
    CatalogChanged {
        changes: CatalogChanges,
    },
}
