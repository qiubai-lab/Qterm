//! A tool is pinned to one environment and SSH purpose for its entire
//! lifetime. Changing environments never reinterprets a path as a local path.
pub mod files;
pub mod git;
pub mod network;
pub mod transfers;
use crate::{Desktop, SessionPurpose};
use qterm_client::{Client, Scope};
use std::sync::Arc;

#[derive(Clone)]
enum Host {
    Desktop(Arc<Desktop>),
    Server(Arc<Client>, Scope),
}
#[derive(Clone)]
pub struct Ssh {
    pub profile_id: String,
    pub session_id: String,
}
#[derive(Clone)]
pub struct Endpoint {
    host: Host,
    purpose: SessionPurpose,
    ssh: Option<Ssh>,
}

pub type Result<T> = std::result::Result<T, String>;

impl Endpoint {
    pub fn native(desktop: Arc<Desktop>, purpose: SessionPurpose, ssh: Option<Ssh>) -> Self {
        Self {
            host: Host::Desktop(desktop),
            purpose,
            ssh,
        }
    }
    pub fn server(client: Arc<Client>, purpose: SessionPurpose, ssh: Option<Ssh>) -> Result<Self> {
        let scope = client.scope().map_err(|e| e.to_string())?;
        Ok(Self {
            host: Host::Server(client, scope),
            purpose,
            ssh,
        })
    }
    fn check(&self, purpose: SessionPurpose) -> Result<()> {
        self.check_any(&[purpose])
    }
    fn check_any(&self, allowed: &[SessionPurpose]) -> Result<()> {
        if !allowed.contains(&self.purpose) {
            return Err("面板用途与会话不符".into());
        }
        if matches!(&self.host,Host::Server(_,scope) if scope.is_cancelled()) {
            return Err("服务端访问权已失效".into());
        }
        if self
            .ssh
            .as_ref()
            .is_some_and(|s| s.session_id.is_empty() || s.profile_id.is_empty())
        {
            return Err("连接不可用".into());
        }
        Ok(())
    }
}
