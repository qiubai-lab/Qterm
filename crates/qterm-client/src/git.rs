//! An authenticated change notification contains no Git contents. Each
//! snapshot request rechecks the original scope and the server-side target.
use crate::{Client, Error, Result, Scope, socket::Socket};
use qterm_protocol::git::GitSnapshotDto;
use serde_json::{Value, json};
use std::sync::Arc;

pub struct Changes {
    client: Arc<Client>,
    socket: Socket,
    id: String,
    target: Value,
    revision: u64,
    scope: Scope,
}
impl Client {
    pub async fn observe_git(
        self: &Arc<Self>,
        path: &str,
        ssh: Option<(&str, &str)>,
    ) -> Result<Changes> {
        let scope = self.scope()?;
        let mut socket = self
            .socket(
                "/git/events",
                json!({"version":qterm_protocol::remote::VERSION}),
                scope.clone(),
            )
            .await?;
        let id = uuid::Uuid::new_v4().to_string();
        let target = match ssh {
            Some((sid, profile)) => {
                json!({"kind":"remote","path":path,"sessionId":sid,"profileId":profile})
            }
            None => json!({"kind":"local","path":path}),
        };
        socket
            .json(json!({"type":"subscribe","id":id,"target":target}))
            .await?;
        Ok(Changes {
            client: self.clone(),
            socket,
            id,
            target,
            revision: 0,
            scope,
        })
    }
}
impl Changes {
    pub async fn next_snapshot(&mut self) -> Result<GitSnapshotDto> {
        loop {
            let change = self.socket.value().await?;
            if change["id"] != self.id {
                return Err(Error::Protocol);
            }
            if change["type"] == "subscriptionError" {
                return Err(Error::Server {
                    status: 0,
                    code: "subscriptionError".into(),
                    message: "服务器无法订阅此仓库".into(),
                });
            }
            if change["type"] != "repositoryChanged" {
                return Err(Error::Protocol);
            }
            let revision = change["revision"].as_u64().ok_or(Error::Protocol)?;
            if revision <= self.revision {
                continue;
            }
            let data = tokio::select! {
                biased;
                _=self.scope.cancelled()=>return Err(Error::Cancelled),
                result=self.client.post("/git/observations/snapshot",json!({"target":self.target,"revision":revision}))=>result?,
            };
            self.revision = revision;
            return serde_json::from_value(data).map_err(|_| Error::Protocol);
        }
    }
}
