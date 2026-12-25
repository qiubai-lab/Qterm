mod local;
mod server;
use super::{Account, Result, blocking};
use qterm_core::domain::{
    auth::SecretText, credential::GeneratedPrivateKeyAlgorithm as Algorithm,
    settings::SecuritySettings,
};
use serde::Deserialize;
use std::path::PathBuf;

pub const CONFIRM_CLEAR: &str = "确认清除";
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Password,
    PrivateKey,
}
#[derive(Clone, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub detail: Option<String>,
}

pub enum Action {
    View,
    SetPassword {
        current: Option<PathBuf>,
        replacement: PathBuf,
        password: SecretText,
    },
    Change(SecretText, SecretText),
    Lock,
    Unlock(SecretText),
    Clear(String),
    NewPassword(String, SecretText),
    Generate {
        algorithm: Algorithm,
        name: String,
        comment: String,
    },
    Import {
        name: String,
        file: PathBuf,
        phrase: Option<SecretText>,
    },
    Rename(String, String),
    Delete(String),
    Copy(String, Kind),
}
pub enum Outcome {
    Empty,
    Locked { legacy: bool },
    Items(Vec<Item>),
    Saved,
    Copied(SecretText),
}
impl Account {
    pub async fn vault(self, action: Action, settings: SecuritySettings) -> Result<Outcome> {
        if let Action::Clear(text) = &action
            && text != CONFIRM_CLEAR
        {
            return Err("确认文字不匹配".into());
        }
        match self {
            Account::Native(h) => blocking(move || local::apply(&h, action, settings)).await,
            Account::Server(c) => server::apply(&c, action).await,
        }
    }
}
