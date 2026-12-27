//! Reserve the same access generation as the user edit, even when another
//! write is still in flight. Only the revision is determined at dispatch.
use crate::{Client, Error, Method, Result, Scope};
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone)]
pub struct WorkspaceWrite {
    client: Arc<Client>,
    access: Scope,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    instance_id: String,
    pub workspace: WorkspaceSnapshot,
    pub profiles: Vec<qterm_protocol::profiles::ProfileDto>,
    pub sessions: Vec<crate::Retained>,
    pub settings: Value,
}

#[derive(serde::Deserialize)]
pub struct WorkspaceSnapshot {
    pub revision: u64,
    pub document: qterm_protocol::workspaces::WorkspaceDocumentDto,
}

impl Client {
    pub async fn bootstrap(&self) -> Result<Bootstrap> {
        let scope = self.scope()?;
        let batch: Bootstrap =
            serde_json::from_value(self.get("/bootstrap").await?).map_err(|_| Error::Protocol)?;
        if scope.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if self.state.lock().unwrap().instance.as_ref() != Some(&batch.instance_id) {
            return Err(Error::Protocol);
        }
        Ok(batch)
    }

    pub fn prepare_workspace_write(self: &Arc<Self>) -> Result<WorkspaceWrite> {
        Ok(WorkspaceWrite {
            client: self.clone(),
            access: self.scope()?,
        })
    }
}

impl WorkspaceWrite {
    pub async fn save(self, revision: u64, document: Value) -> Result<u64> {
        if self.access.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let request = self
            .client
            .request(Method::PUT, "/workspace")?
            .json(&json!({"document":document,"revision":revision}));
        let response = self.client.exchange(request, &self.access, true).await?;
        response["revision"].as_u64().ok_or(Error::Protocol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Access;

    #[tokio::test]
    async fn deferred_workspace_write_does_not_cross_a_lock_or_reconnect() {
        let client = Client::new("http://127.0.0.1:1", false).unwrap();
        assert!(matches!(
            client.prepare_workspace_write(),
            Err(Error::Unauthorized)
        ));
        client.transition(Access::Ready);
        for next in [Access::Locked, Access::Offline, Access::Replaced] {
            let pending = client.prepare_workspace_write().unwrap();
            client.transition(next);
            assert!(client.prepare_workspace_write().is_err());
            client.transition(Access::Ready);
            assert_eq!(pending.save(1, Value::Null).await, Err(Error::Cancelled));
        }
    }
}
