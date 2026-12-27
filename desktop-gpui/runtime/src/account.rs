//! Resolve account operations once, before spawning a task. Never reinterpret
//! a server profile, credential or path in the workstation's environment.
pub mod import;
mod login_password;
pub mod profiles;
pub mod vault;
use crate::Desktop;
use qterm_client::{Client, Scope};
use qterm_core::{application::error::ApplicationError, domain::credential::CredentialError};
use std::sync::Arc;
pub type Result<T> = std::result::Result<T, String>;

pub enum Account {
    Native(Arc<Desktop>),
    Server(Arc<Client>),
}
pub fn error(e: impl ToString) -> String {
    e.to_string()
}
pub fn secret_error(e: CredentialError) -> String {
    ApplicationError::from(e).to_string()
}
pub fn segment(id: &str) -> Result<&str> {
    if id.is_empty()
        || id == "."
        || id == ".."
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:~".contains(&b))
    {
        return Err("无效的资源标识".into());
    }
    Ok(id)
}
impl Account {
    pub fn scope(&self) -> Result<Option<Scope>> {
        match self {
            Self::Native(_) => Ok(None),
            Self::Server(c) => c.scope().map(Some).map_err(error),
        }
    }
}
pub async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(task)
        .await
        .map_err(|_| "后台操作未完成")?
}
