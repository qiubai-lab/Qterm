use crate::{workbench::Workbench, workspace::SaveQueue};
use gpui::Context;
use qterm_client::{Access, Client, Error, Retained};
use qterm_core::domain::{profile::ConnectionProfile, workspace::WorkspaceDocument};
use qterm_protocol::{profiles::ProfileDto, workspaces::WorkspaceDocumentDto};
use std::{collections::HashMap, sync::Arc};
use uuid::Uuid;

struct Catalog {
    settings: crate::settings::EnvironmentPreferences,
    document: WorkspaceDocument,
    revision: u64,
    profiles: Vec<ConnectionProfile>,
    inventory: HashMap<String, Retained>,
}

pub async fn profiles(client: &Client) -> Result<Vec<ConnectionProfile>, Error> {
    let rows: Vec<ProfileDto> =
        serde_json::from_value(client.get("/profiles").await?).map_err(|_| Error::Protocol)?;
    rows.into_iter()
        .map(|row| row.into_profile().ok_or(Error::Protocol))
        .collect()
}

async fn load(client: &Arc<Client>) -> Result<Catalog, Error> {
    let scope = client.scope()?;
    let mut workspace = client.get("/workspace").await?;
    let revision = workspace["revision"].as_u64().ok_or(Error::Protocol)?;
    let document: WorkspaceDocumentDto =
        serde_json::from_value(workspace["document"].take()).map_err(|_| Error::Protocol)?;
    if document.schema_version != 10 {
        return Err(Error::Protocol);
    }
    let document = document.into_domain();
    document.validate().map_err(|_| Error::Protocol)?;
    let (profiles, sessions, raw) =
        tokio::try_join!(profiles(client), client.sessions(), client.get("/settings"))?;
    let settings = crate::settings::EnvironmentPreferences::parse(&raw)?;
    if scope.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let mut inventory = HashMap::new();
    for session in sessions {
        if let Some(key) = session.runtime_key.clone()
            && inventory.insert(key, session).is_some()
        {
            return Err(Error::Protocol);
        }
    }
    Ok(Catalog {
        settings,
        document,
        revision,
        profiles,
        inventory,
    })
}

impl Workbench {
    pub fn load_server(&mut self, id: Uuid, discard: bool, cx: &mut Context<Self>) {
        let Some(server) = self.environment(id).and_then(|e| e.remote.as_mut()) else {
            return;
        };
        server.error = None;
        server.revision = server.revision.wrapping_add(1);
        let revision = server.revision;
        let client = server.client.clone();
        let task = self.host.handle.spawn(async move { load(&client).await });
        cx.spawn(async move |view, cx| {
            let result = task.await.unwrap_or(Err(Error::Disconnected));
            let _ = view.update(cx, |v, cx| {
                let host = v.host.clone();
                let active = v.env.id == id;
                let Some(env) = v.environment(id) else { return };
                let Some(remote) = env.remote.as_mut() else {
                    return;
                };
                if revision != remote.revision || remote.client.access() != Access::Ready {
                    return;
                }
                match result {
                    Ok(catalog) => {
                        let pending = env.queue.as_ref().is_some_and(|q| q.pending());
                        let same = env.doc == catalog.document;
                        let edits = env
                            .tools
                            .values()
                            .any(|t| t.files.dirty() || t.files.unsent());
                        if discard || (!pending && !edits) || same {
                            if discard || !edits {
                                env.tools.clear();
                            }
                            env.doc = catalog.document;
                            let (queue, events) =
                                SaveQueue::server(&host, remote.client.clone(), catalog.revision);
                            Self::track_save(id, queue.id, events, cx);
                            env.queue = Some(queue);
                        }
                        env.settings = catalog.settings;
                        env.profiles = catalog.profiles;
                        remote.inventory = catalog.inventory;
                        env.locked = false;
                        if active && (pending || edits) && !discard && !same {
                            v.notice =
                                Some("工作区有未提交的更改，请重试保存或重新加载服务端版本".into());
                        }
                    }
                    Err(error) => {
                        remote.error = Some(error.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
