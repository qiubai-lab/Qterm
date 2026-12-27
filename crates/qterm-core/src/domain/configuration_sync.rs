//! Metadata only. Credential contents travel separately, after confirmation.
use super::{configuration_merge::MergeOptions, network::ForwardRuleKind, profile::AuthPreference};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const TTL_SECS: u64 = 300;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Upload,
    Download,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Group,
    Credential,
    Profile,
    Network,
}

impl Kind {
    pub fn selected(self, options: MergeOptions) -> bool {
        match self {
            Self::Group | Self::Profile => options.connections,
            Self::Credential => options.credentials,
            Self::Network => options.network,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Key(pub Kind, pub String);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Data {
    Group,
    Credential {
        private: bool,
        detail: Option<String>,
        version: String,
    },
    Profile {
        host: String,
        port: u16,
        username: String,
        auth: AuthPreference,
        group: Option<String>,
        credential: Option<String>,
        jumps: Vec<String>,
    },
    Network {
        profile: String,
        rule: ForwardRuleKind,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub data: Data,
}
impl Item {
    pub fn kind(&self) -> Kind {
        match self.data {
            Data::Group => Kind::Group,
            Data::Credential { .. } => Kind::Credential,
            Data::Profile { .. } => Kind::Profile,
            Data::Network { .. } => Kind::Network,
        }
    }
    pub fn key(&self) -> Key {
        Key(self.kind(), self.id.clone())
    }
    pub fn revision(&self) -> String {
        digest(&serde_json::to_vec(self).expect("metadata"))
    }
}
pub fn digest(bytes: &[u8]) -> String {
    base64::Engine::encode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        Sha256::digest(bytes),
    )
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub dataset: String,
    pub items: Vec<Item>,
}
impl Manifest {
    pub fn restrict(&mut self, options: MergeOptions) {
        self.items.retain(|i| {
            i.kind().selected(options)
                || options.network && matches!(i.kind(), Kind::Profile | Kind::Group)
        });
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Link {
    pub kind: Kind,
    pub local: String,
    pub remote: String,
    pub local_rev: String,
    pub remote_rev: String,
}
impl Link {
    pub fn sides(&self, d: Direction) -> (&str, &str, &str, &str) {
        match d {
            Direction::Upload => (&self.local, &self.remote, &self.local_rev, &self.remote_rev),
            Direction::Download => (&self.remote, &self.local, &self.remote_rev, &self.local_rev),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    #[default]
    Keep,
    Replace,
    Copy,
}
#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub excluded: HashSet<Key>,
    pub choices: HashMap<Key, Choice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Add,
    Update,
    Skip,
    Conflict,
    Blocked,
}
#[derive(Clone, Debug)]
pub struct Row {
    pub source: Key,
    pub name: String,
    pub target: String,
    pub previous: Option<Data>,
    pub action: Action,
    pub conflict: bool,
    pub note: &'static str,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub from: String,
    pub item: Item,
}
#[derive(Default, Clone, Debug)]
pub struct Plan {
    pub rows: Vec<Row>,
    pub changes: Vec<Change>,
    pub links: Vec<Link>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct History {
    pub operation: String,
    pub time: u64,
    pub direction: Direction,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pending {
    pub history: History,
    pub links: Vec<Link>,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Peer {
    pub links: Vec<Link>,
    pub history: Vec<History>,
    pub pending: Option<Pending>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Receipt {
    pub operation: String,
    // Destination vault revisions differ after re-encryption.
    pub credentials: BTreeMap<String, String>,
}
impl Peer {
    pub fn finish(&mut self, mut next: Pending, receipt: &Receipt) {
        for link in &mut next.links {
            if link.kind != Kind::Credential {
                continue;
            }
            let (id, rev) = match next.history.direction {
                Direction::Upload => (&link.remote, &mut link.remote_rev),
                Direction::Download => (&link.local, &mut link.local_rev),
            };
            if let Some(actual) = receipt.credentials.get(id) {
                *rev = actual.clone();
            }
        }
        self.links = next.links;
        self.history.insert(0, next.history);
        self.history.truncate(30);
        self.pending = None;
    }
}
impl Plan {
    pub fn pending(&self, operation: String, direction: Direction) -> Pending {
        let count = |action| self.rows.iter().filter(|r| r.action == action).count();
        let added = count(Action::Add);
        let updated = count(Action::Update);
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Pending {
            history: History {
                operation,
                time,
                direction,
                added,
                updated,
                skipped: self.rows.len() - added - updated,
            },
            links: self.links.clone(),
        }
    }
}
