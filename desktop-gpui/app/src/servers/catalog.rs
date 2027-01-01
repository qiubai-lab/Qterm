use crate::{workbench::Workbench, workspace::SaveQueue};
use gpui::Context;
use qterm_client::{Access, Client, Error, Retained};
use qterm_core::domain::{profile::ConnectionProfile, workspace::WorkspaceDocument};

use std::{collections::HashMap, sync::Arc};
use uuid::Uuid;

struct Catalog {
    settings: crate::settings::EnvironmentPreferences,
    document: WorkspaceDocument,
    revision: u64,
    profiles: Vec<ConnectionProfile>,
    inventory: HashMap<String, Retained>,
}

// Resolve the click against the freshly validated document, before any panes
// are opened. Another client may have renamed, moved or deleted the tab.
fn select_requested(doc: &mut WorkspaceDocument, requested: String) -> bool {
    if !doc.workspaces.iter().any(|w| w.id == requested) {
        return false;
    }
    doc.active_workspace_id = requested;
    true
}

#[cfg(test)]
#[test]
fn reconnect_uses_workspace_id_after_rename_and_falls_back_after_deletion() {
    use crate::workspace::model::{self, Action};
    let mut doc = model::initial();
    let clicked = doc.active_workspace_id.clone();
    model::apply(&mut doc, Action::Add).unwrap();
    let other = doc.active_workspace_id.clone();
    model::apply(&mut doc, Action::Rename(clicked.clone(), "已改名".into())).unwrap();
    assert!(select_requested(&mut doc, clicked.clone()));
    assert_eq!(model::current(&doc).name, "已改名");
    model::apply(&mut doc, Action::CloseTab(clicked.clone())).unwrap();
    assert!(!select_requested(&mut doc, clicked));
    assert_eq!(doc.active_workspace_id, other);
    doc.validate().unwrap();
}

async fn load(client: &Arc<Client>) -> Result<Catalog, Error> {
    let batch = client.bootstrap().await?;
    let revision = batch.workspace.revision;
    let document = batch.workspace.document;
    if document.schema_version != 10 {
        return Err(Error::Protocol);
    }
    let document = document.into_domain();
    document.validate().map_err(|_| Error::Protocol)?;
    let profiles = batch
        .profiles
        .into_iter()
        .map(|row| row.into_profile().ok_or(Error::Protocol))
        .collect::<Result<_, _>>()?;
    let settings = crate::settings::EnvironmentPreferences::parse(&batch.settings)?;
    let mut inventory = HashMap::new();
    for session in batch.sessions {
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
        if server.loading {
            return;
        }
        server.loading = true;
        server.error = None;
        cx.notify();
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
                if revision != remote.revision {
                    return;
                }
                remote.loading = false;
                if remote.client.access() != Access::Ready {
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
                        let previous = env.doc.active_workspace_id.clone();
                        let missing = remote
                            .requested_workspace
                            .take()
                            .is_some_and(|id| !select_requested(&mut env.doc, id));
                        let switched = env.doc.active_workspace_id != previous;
                        env.locked = false;
                        env.sync_visible_blocks(active);
                        v.remember_remote_tabs(id, cx);
                        if switched
                            && let Some(env) = v.environment(id)
                            && let Some(queue) = &mut env.queue
                        {
                            queue.enqueue(&env.doc);
                        }
                        if active && (pending || edits) && !discard && !same {
                            v.notice =
                                Some("工作区有未提交的更改，请重试保存或重新加载服务端版本".into());
                        } else if active && missing {
                            v.message("所选工作区已被移除，已打开服务器当前工作区", cx);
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
