use async_channel::Receiver;
use qterm_client::{Client, WorkspaceWrite};
use qterm_core::domain::workspace::WorkspaceDocument;
use qterm_runtime::Desktop;
use std::sync::Arc;
use tokio::sync::watch;

pub type Results = Receiver<(u64, Result<(), String>)>;

#[derive(Clone)]
struct Edit {
    version: u64,
    document: WorkspaceDocument,
    remote: Option<qterm_client::Result<WorkspaceWrite>>,
}

/// Exactly one writer per root. While a save is running the most recent
/// document supersedes intermediate states, but never overtakes the in-flight save.
pub struct SaveQueue {
    pub id: uuid::Uuid,
    tx: watch::Sender<Option<Edit>>,
    client: Option<Arc<Client>>,
    pub version: u64,
    pub confirmed: u64,
    pub error: Option<String>,
}

impl SaveQueue {
    pub fn local(host: Arc<Desktop>) -> (Self, Results) {
        Self::writer(host, None, 0)
    }

    pub fn server(
        host: &Arc<Desktop>,
        client: Arc<Client>,
        initial_revision: u64,
    ) -> (Self, Results) {
        Self::writer(host.clone(), Some(client), initial_revision)
    }

    fn writer(
        host: Arc<Desktop>,
        client: Option<Arc<Client>>,
        mut revision: u64,
    ) -> (Self, Results) {
        let (tx, mut rx) = watch::channel::<Option<Edit>>(None);
        let (events, results) = async_channel::bounded(8);
        let handle = host.handle.clone();
        handle.spawn(async move {
            while rx.changed().await.is_ok() {
                let Some(edit) = rx.borrow_and_update().clone() else {
                    continue;
                };
                let result = match edit.remote {
                    Some(Ok(writer)) => save_remote(writer, edit.document, &mut revision).await,
                    Some(Err(error)) => Err(error.to_string()),
                    None => {
                        let host = host.clone();
                        tokio::task::spawn_blocking(move || {
                            host.workspaces
                                .save(edit.document)
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|_| Err("工作区写入任务异常".into()))
                    }
                };
                if events.send((edit.version, result)).await.is_err() {
                    break;
                }
            }
        });
        (
            Self {
                id: uuid::Uuid::new_v4(),
                tx,
                client,
                version: 0,
                confirmed: 0,
                error: None,
            },
            results,
        )
    }

    pub fn enqueue(&mut self, doc: &WorkspaceDocument) {
        self.version += 1;
        self.error = None;
        let edit = Edit {
            version: self.version,
            document: doc.clone(),
            remote: self.client.as_ref().map(|c| c.prepare_workspace_write()),
        };
        if self.tx.send(Some(edit)).is_err() {
            self.error = Some("保存服务已停止".into());
        }
    }

    pub fn complete(&mut self, version: u64, result: Result<(), String>) {
        if version != self.version || version <= self.confirmed {
            return;
        }
        match result {
            Ok(()) => {
                self.confirmed = version;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }
    pub fn pending(&self) -> bool {
        self.confirmed < self.version
    }
}

async fn save_remote(
    writer: WorkspaceWrite,
    doc: WorkspaceDocument,
    revision: &mut u64,
) -> Result<(), String> {
    let dto = qterm_protocol::workspaces::WorkspaceDocumentDto::from_domain(&doc);
    let document = serde_json::to_value(dto).map_err(|_| "工作区无法编码")?;
    match writer.save(*revision, document).await {
        Ok(next) => {
            *revision = next;
            Ok(())
        }
        Err(qterm_client::Error::Server { status: 409, .. }) => {
            Err("另一客户端已更改工作区，请在服务菜单中重新加载".into())
        }
        Err(e) => Err(e.to_string()),
    }
}
