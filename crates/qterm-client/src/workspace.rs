//! Reserve the same access generation as the user edit, even when another
//! write is still in flight. Only the revision is determined at dispatch.
use crate::{Client, Error, Method, Result, Scope};
use qterm_protocol::bootstrap::{Cursor, DraftMeta, MODULES, Manifest, REVISION_HEADER};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};

#[derive(Default)]
pub(crate) struct Cache {
    snapshot: Value,
    manifest: Option<Manifest>,
    bodies: HashMap<String, (DraftMeta, Arc<Value>)>,
}

impl Cache {
    fn cursor(&self) -> Option<Cursor> {
        let mut cursor: Cursor = Cursor::deserialize(&self.snapshot).ok()?;
        cursor
            .revisions
            .retain(|name, _| self.snapshot.get(name).is_some());
        Some(cursor)
    }
    fn merge(&mut self, mut update: Value, instance: &str) -> Result<Bootstrap> {
        let cursor: Cursor = Cursor::deserialize(&update).map_err(|_| Error::Protocol)?;
        if cursor.instance_id != instance {
            return Err(Error::Protocol);
        }
        for name in MODULES {
            let tag = cursor
                .revisions
                .get(name)
                .filter(|v| !v.is_empty())
                .ok_or(Error::Protocol)?;
            if update.get(name).is_none() {
                if self.snapshot["instanceId"] != instance
                    || self.snapshot["revisions"][name] != *tag
                {
                    return Err(Error::Protocol);
                }
                update[name] = self.snapshot.get(name).ok_or(Error::Protocol)?.clone();
            }
        }
        let batch: Bootstrap = Bootstrap::deserialize(&update).map_err(|_| Error::Protocol)?;
        self.bodies
            .retain(|k, (stamp, _)| batch.drafts.get(k) == Some(stamp));
        self.manifest = Some(batch.drafts.clone());
        self.snapshot = update;
        Ok(batch)
    }
    fn lookup(&self, key: &str) -> Option<(u64, Value)> {
        let manifest = self.manifest.as_ref()?;
        let Some(meta) = manifest.get(key) else {
            return Some((0, Value::Null));
        };
        if meta.cleared {
            return Some((meta.revision, Value::Null));
        }
        let (saved, value) = self.bodies.get(key)?;
        (saved == meta).then(|| (meta.revision, value.as_ref().clone()))
    }
    fn confirmed(&mut self, key: &str, meta: DraftMeta, value: &Value) {
        if let Some(manifest) = &mut self.manifest {
            manifest.insert(key.into(), meta.clone());
        }
        self.bodies
            .insert(key.into(), (meta, Arc::new(value.clone())));
    }

    fn draft_id(&self, key: &str, revision: u64) -> Option<String> {
        self.bodies
            .get(key)
            .map(|(meta, _)| meta)
            .or_else(|| self.manifest.as_ref()?.get(key))
            .filter(|m| m.revision == revision)
            .map(|m| m.draft_id.clone())
    }
    fn remove_drafts(&mut self, response: &Value) {
        if let Some(removed) = response["removedDrafts"].as_object() {
            for (key, id) in removed {
                if self
                    .bodies
                    .get(key)
                    .is_some_and(|(meta, _)| *id == meta.draft_id)
                {
                    self.bodies.remove(key);
                }
                if let Some(manifest) = &mut self.manifest
                    && manifest.get(key).is_some_and(|meta| *id == meta.draft_id)
                {
                    manifest.remove(key);
                }
            }
        }
    }
    pub(crate) fn uncertain(&mut self) {
        self.manifest = None;
    }
}

#[derive(Clone)]
pub struct WorkspaceWrite {
    client: Arc<Client>,
    access: Scope,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub instance_id: String,
    pub drafts: Manifest,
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
    pub async fn bootstrap(self: &Arc<Self>) -> Result<Bootstrap> {
        self.event_hub()?;
        let scope = self.scope()?;
        let _gate = self.bootstrap_gate.lock().await;
        if scope.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let mut request = self.request(Method::GET, "/bootstrap")?;
        if let Some(cursor) = self.cache.lock().unwrap().cursor() {
            request = request.header(
                REVISION_HEADER,
                serde_json::to_string(&cursor).map_err(|_| Error::Protocol)?,
            );
        }
        let update = self.exchange(request, &scope, true).await?;
        let state = self.state.lock().unwrap();
        if scope.is_cancelled() {
            return Err(Error::Cancelled);
        }
        self.cache
            .lock()
            .unwrap()
            .merge(update, state.instance.as_deref().ok_or(Error::Protocol)?)
    }

    pub async fn load_draft(&self, scope: &Scope, key: &str) -> Result<(u64, Value)> {
        let current = self.scope()?;
        if scope.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let stamp = {
            let cache = self.cache.lock().unwrap();
            if let Some(value) = cache.lookup(key) {
                return Ok(value);
            }
            cache.manifest.as_ref().and_then(|m| m.get(key)).cloned()
        };
        let req = self.request(Method::GET, &format!("/runtime/panes/{key}"))?;
        let mut reply = tokio::select! {
            biased;
            _=scope.cancelled()=>return Err(Error::Cancelled),
            result=self.exchange(req,&current,true)=>result?,
        };
        let revision = reply["revision"].as_u64().ok_or(Error::Protocol)?;
        let value = reply.get_mut("value").ok_or(Error::Protocol)?.take();
        let mut cache = self.cache.lock().unwrap();
        if scope.is_cancelled() || current.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if cache.manifest.as_ref().and_then(|m| m.get(key)) != stamp.as_ref() {
            return Err(Error::Cancelled);
        }
        if revision > 0 {
            let draft_id = reply["draftId"].as_str().ok_or(Error::Protocol)?.to_owned();
            let content = value["content"].as_str().unwrap_or_default();
            let meta = DraftMeta {
                draft_id,
                revision,
                cleared: value.is_null(),
                size: content.len(),
                dirty: value["original"].as_str().is_some_and(|s| s != content),
            };
            cache.confirmed(key, meta, &value);
        } else {
            if let Some(manifest) = &mut cache.manifest {
                manifest.remove(key);
            }
            cache.bodies.remove(key);
        }
        Ok((revision, value))
    }

    pub async fn save_draft(
        &self,
        scope: &Scope,
        key: &str,
        revision: u64,
        base: Option<&Value>,
        value: &Value,
    ) -> Result<u64> {
        let current = self.scope()?;
        if scope.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let write = qterm_protocol::drafts::Write::between(revision, base, value);
        let mut body = serde_json::to_value(write).map_err(|_| Error::Protocol)?;
        if revision > 0 {
            let id = self
                .cache
                .lock()
                .unwrap()
                .draft_id(key, revision)
                .ok_or(Error::InvalidRequest)?;
            body["draftId"] = Value::String(id);
        }
        let path = format!("/runtime/panes/{key}");
        let result = tokio::select! {
            biased;
            _=scope.cancelled()=>return Err(Error::Cancelled),
            result=self.save_operation(&path,body,&current)=>result,
        };
        let mut cache = self.cache.lock().unwrap();
        if scope.is_cancelled() || current.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let meta = result.and_then(|mut response| {
            serde_json::from_value::<DraftMeta>(response["draft"].take())
                .map_err(|_| Error::Protocol)
        });
        match meta {
            Ok(meta) if Some(meta.revision) == revision.checked_add(1) => {
                let next = meta.revision;
                cache.confirmed(key, meta, value);
                Ok(next)
            }
            other => {
                cache.uncertain();
                Err(other.err().unwrap_or(Error::Protocol))
            }
        }
    }

    // Only revisioned, idempotent writes can be retried after a lost reply.
    pub(crate) async fn save_operation(
        &self,
        path: &str,
        mut body: Value,
        scope: &Scope,
    ) -> Result<Value> {
        body.as_object_mut()
            .ok_or(Error::InvalidRequest)?
            .entry("operationId")
            .or_insert_with(|| json!(uuid::Uuid::new_v4().to_string()));
        let request = self.request(Method::PUT, path)?.json(&body);
        let retry = request.try_clone().ok_or(Error::InvalidRequest)?;
        match self.exchange(request, scope, true).await {
            Err(Error::Disconnected) if !scope.is_cancelled() => {
                self.exchange(retry, scope, true).await
            }
            result => result,
        }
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
        let response = self
            .client
            .save_operation(
                "/workspace",
                json!({"document":document,"revision":revision}),
                &self.access,
            )
            .await?;
        self.client.cache.lock().unwrap().remove_drafts(&response);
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

    #[tokio::test]
    async fn local_draft_hits_do_not_need_a_server_and_stale_generations_stop() {
        let client = Client::new("http://127.0.0.1:1", false).unwrap();
        client.transition(Access::Ready);
        let scope = client.scope().unwrap();
        let meta = DraftMeta {
            draft_id: "a".into(),
            revision: 7,
            size: 4,
            dirty: true,
            cleared: false,
        };
        let value = json!({"original":"base","content":"text"});
        {
            let mut cache = client.cache.lock().unwrap();
            cache.manifest = Some(Default::default());
            cache.confirmed("notes", meta, &value);
        }
        assert_eq!(
            client.load_draft(&scope, "notes").await.unwrap(),
            (7, value)
        );
        assert_eq!(
            client.load_draft(&scope, "missing").await.unwrap(),
            (0, Value::Null)
        );
        client.transition(Access::Locked);
        client.transition(Access::Ready);
        assert!(matches!(
            client.load_draft(&scope, "notes").await,
            Err(Error::Cancelled)
        ));
        let mut cache = client.cache.lock().unwrap();
        cache
            .manifest
            .as_mut()
            .unwrap()
            .get_mut("notes")
            .unwrap()
            .draft_id = "b".into();
        assert!(cache.lookup("notes").is_none());
    }

    #[tokio::test]
    async fn losing_a_save_response_retries_the_identical_operation_once() {
        use tokio::{
            io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client =
            Client::new(&format!("http://{}", listener.local_addr().unwrap()), false).unwrap();
        client.transition(Access::Ready);
        let server = tokio::spawn(async move {
            let mut writes = Vec::new();
            for index in 0..2 {
                let (socket, _) = listener.accept().await.unwrap();
                let mut reader = BufReader::new(socket);
                let mut size = 0;
                loop {
                    let mut line = String::new();
                    assert!(reader.read_line(&mut line).await.unwrap() > 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(len) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                        size = len.trim().parse::<usize>().unwrap();
                    }
                }
                let mut body = vec![0; size];
                reader.read_exact(&mut body).await.unwrap();
                writes.push(serde_json::from_slice::<Value>(&body).unwrap());
                if index == 1 {
                    reader.get_mut().write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 14\r\nConnection: close\r\n\r\n{\"revision\":1}").await.unwrap();
                }
            }
            assert_eq!(writes[0], writes[1]);
            assert!(writes[0]["operationId"].is_string());
        });
        let save = client.prepare_workspace_write().unwrap().save(0, json!({}));
        assert_eq!(
            tokio::time::timeout(std::time::Duration::from_secs(5), save)
                .await
                .unwrap()
                .unwrap(),
            1
        );
        server.await.unwrap();
    }
}
