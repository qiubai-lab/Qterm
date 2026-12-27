//! Share one invalidation stream and one in-flight HTTP snapshot per Git target.
use crate::{Client, Error, Result, Scope, events::Subscription};
use qterm_protocol::{events::Event, git::GitSnapshotDto};
use serde_json::{Value, json};
use std::sync::Arc;

pub struct Changes {
    client: Arc<Client>,
    subscription: Subscription,
    target: Value,
    scope: Scope,
}
impl Client {
    pub async fn observe_git(
        self: &Arc<Self>,
        path: &str,
        ssh: Option<(&str, &str)>,
    ) -> Result<Changes> {
        let scope = self.scope()?;
        let target = match ssh {
            Some((sid, profile)) => {
                json!({"kind":"remote","path":path,"sessionId":sid,"profileId":profile})
            }
            None => json!({"kind":"local","path":path}),
        };
        let subscription = self.event_hub()?.git(target.clone())?;
        Ok(Changes {
            client: self.clone(),
            subscription,
            target,
            scope,
        })
    }
}
impl Changes {
    pub async fn next_snapshot(&mut self) -> Result<GitSnapshotDto> {
        let notice = self.subscription.next().await?;
        let revision = match &notice.event {
            Event::RepositoryChanged { revision, .. } => *revision,
            Event::SubscriptionError { .. } => {
                return Err(Error::Server {
                    status: 0,
                    code: "subscriptionError".into(),
                    message: "服务器无法订阅此仓库".into(),
                });
            }
            _ => return Err(Error::Protocol),
        };
        tokio::select! {
            biased;
            _=self.scope.cancelled()=>Err(Error::Cancelled),
            snapshot=notice.snapshot.get_or_init(||async{
                let response=self.client.post("/git/observations/snapshot",json!({"target":self.target,"revision":revision})).await?;
                serde_json::from_value(response).map_err(|_|Error::Protocol)
            })=>snapshot.clone()
        }
    }
}
