//! Identical typed actions for local Git, isolated SSH Git channels and
//! API-owned repositories. Only git_service constructs Git commands.
mod diff;
mod dispatch;
use super::{Endpoint, Host, Result, SessionPurpose};
pub use diff::{Diff, Kind, Line};
use qterm_client::{Client, Scope};
use qterm_core::{application::git_service as service, domain::git::GitError};
use qterm_protocol::git::*;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::task::spawn_blocking;

fn message(error: GitError) -> String {
    GitIpcError::from(error).message
}

impl Endpoint {
    async fn git_api<T: DeserializeOwned>(
        &self,
        c: &Client,
        method: &str,
        mut body: Value,
    ) -> Result<T> {
        let path = if let Some(s) = &self.ssh {
            body["sessionId"] = json!(s.session_id);
            body["profileId"] = json!(s.profile_id);
            format!("/git/remote_{method}")
        } else {
            format!("/git/{method}")
        };
        let response = c.post(&path, body).await.map_err(|e| e.to_string())?;
        serde_json::from_value(response).map_err(|_| "Git 响应格式无效".into())
    }

    pub async fn git(&self, action: RemoteGitActionDto) -> Result<GitSnapshotDto> {
        self.check(SessionPurpose::Git)?;
        match &self.host {
            Host::Server(client, _) => {
                if self.ssh.is_some() {
                    return self
                        .git_api(client, "execute", json!({"action":action}))
                        .await;
                }
                let mut data = json!(action);
                data.as_object_mut().unwrap().remove("type");
                self.git_api(client, dispatch::method(&action), data).await
            }
            Host::Desktop(host) => {
                let host = host.clone();
                if let Some(s) = &self.ssh {
                    service::execute_remote_git(
                        host.ssh.as_ref(),
                        &s.session_id,
                        &s.profile_id,
                        action.into(),
                    )
                    .await
                } else {
                    spawn_blocking(move || dispatch::run(&host, action))
                        .await
                        .map_err(|_| "Git 任务异常")?
                }
                .map(Into::into)
                .map_err(message)
            }
        }
    }

    pub async fn change_diff(
        &self,
        repository: String,
        path: String,
        staged: bool,
    ) -> Result<Diff> {
        self.check(SessionPurpose::Git)?;
        let dto: GitChangeDiffDto = match &self.host {
            Host::Server(client, _) => {
                self.git_api(
                    client,
                    "change_diff",
                    json!({"repository":repository,"path":path,"staged":staged}),
                )
                .await?
            }
            Host::Desktop(host) => {
                let h = host.clone();
                if let Some(s) = &self.ssh {
                    service::execute_remote_git_change_diff(
                        h.ssh.as_ref(),
                        &s.session_id,
                        &s.profile_id,
                        repository,
                        path,
                        staged,
                    )
                    .await
                } else {
                    spawn_blocking(move || h.git.change_diff(repository, path, staged))
                        .await
                        .map_err(|_| "差异读取失败")?
                }
                .map_err(message)?
                .into()
            }
        };
        diff::compute(dto.before, dto.after).await
    }
    pub async fn commit_files(
        &self,
        repository: String,
        oid: String,
    ) -> Result<Vec<GitCommitFileDto>> {
        self.check(SessionPurpose::Git)?;
        match &self.host {
            Host::Server(client, _) => {
                self.git_api(
                    client,
                    "commit_files",
                    json!({"repository":repository,"oid":oid}),
                )
                .await
            }
            Host::Desktop(host) => {
                let h = host.clone();
                let files = if let Some(s) = &self.ssh {
                    service::execute_remote_git_commit_files(
                        h.ssh.as_ref(),
                        &s.session_id,
                        &s.profile_id,
                        repository,
                        oid,
                    )
                    .await
                } else {
                    spawn_blocking(move || h.git.commit_files(repository, oid))
                        .await
                        .map_err(|_| "提交读取失败")?
                }
                .map_err(message)?;
                Ok(files.into_iter().map(Into::into).collect())
            }
        }
    }
    pub async fn commit_diff(&self, repository: String, oid: String, path: String) -> Result<Diff> {
        self.check(SessionPurpose::Git)?;
        let dto: GitCommitFileDiffDto = match &self.host {
            Host::Server(client, _) => {
                self.git_api(
                    client,
                    "commit_file_diff",
                    json!({"repository":repository,"oid":oid,"path":path}),
                )
                .await?
            }
            Host::Desktop(host) => {
                let h = host.clone();
                if let Some(s) = &self.ssh {
                    service::execute_remote_git_commit_file_diff(
                        h.ssh.as_ref(),
                        &s.session_id,
                        &s.profile_id,
                        repository,
                        oid,
                        path,
                    )
                    .await
                } else {
                    spawn_blocking(move || h.git.commit_file_diff(repository, oid, path))
                        .await
                        .map_err(|_| "提交差异读取失败")?
                }
                .map_err(message)?
                .into()
            }
        };
        diff::compute(dto.before, dto.after).await
    }
    pub async fn conflict(&self, repository: String, path: String) -> Result<Diff> {
        self.check(SessionPurpose::Git)?;
        let dto: GitConflictDetailDto = match &self.host {
            Host::Server(client, _) => {
                self.git_api(
                    client,
                    "conflict_detail",
                    json!({"repository":repository,"path":path}),
                )
                .await?
            }
            Host::Desktop(host) => {
                let h = host.clone();
                if let Some(s) = &self.ssh {
                    service::execute_remote_git_conflict_detail(
                        h.ssh.as_ref(),
                        &s.session_id,
                        &s.profile_id,
                        repository,
                        path,
                    )
                    .await
                } else {
                    spawn_blocking(move || h.git.conflict_detail(repository, path))
                        .await
                        .map_err(|_| "冲突读取失败")?
                }
                .map_err(message)?
                .into()
            }
        };
        diff::compute(dto.current, dto.incoming).await
    }
    pub async fn resolve(
        &self,
        repository: String,
        path: String,
        resolution: GitConflictResolutionDto,
    ) -> Result<GitSnapshotDto> {
        self.check(SessionPurpose::Git)?;
        match &self.host {
            Host::Server(client, _) => {
                self.git_api(
                    client,
                    "resolve_conflict",
                    json!({"repository":repository,"path":path,"resolution":resolution}),
                )
                .await
            }
            Host::Desktop(host) => {
                let h = host.clone();
                if let Some(s) = &self.ssh {
                    service::execute_remote_git_resolve_conflict(
                        h.ssh.as_ref(),
                        &s.session_id,
                        &s.profile_id,
                        repository,
                        path,
                        resolution.into(),
                    )
                    .await
                } else {
                    spawn_blocking(move || {
                        h.git.resolve_conflict(repository, path, resolution.into())
                    })
                    .await
                    .map_err(|_| "解决冲突失败")?
                }
                .map_err(message)
                .map(Into::into)
            }
        }
    }

    /// Cancelling the viewer releases its shared subscription. Local observations reuse the
    /// same read-only snapshot API. No watcher starts a new SSH connection.
    pub async fn observe(
        self,
        path: String,
        stop: Scope,
        tx: tokio::sync::watch::Sender<Option<Result<Arc<GitSnapshotDto>>>>,
    ) {
        let run = async {
            self.check(SessionPurpose::Git)?;
            match &self.host {
                Host::Server(client, scope) => {
                    let ssh = self
                        .ssh
                        .as_ref()
                        .map(|s| (s.session_id.as_str(), s.profile_id.as_str()));
                    let mut watcher = client
                        .observe_git(&path, ssh)
                        .await
                        .map_err(|e| e.to_string())?;
                    loop {
                        let snap = tokio::select! {
                            _=scope.cancelled()=>return Ok(()),
                            value=watcher.next_snapshot()=>value.map_err(|e|e.to_string())?,
                        };
                        if tx.send(Some(Ok(Arc::new(snap)))).is_err() {
                            return Ok(());
                        }
                    }
                }
                Host::Desktop(_) => {
                    let mut previous = None;
                    loop {
                        tokio::time::sleep(Duration::from_secs(if self.ssh.is_some() {
                            8
                        } else {
                            4
                        }))
                        .await;
                        let snap = self
                            .git(RemoteGitActionDto::Snapshot { path: path.clone() })
                            .await?;
                        let current = serde_json::to_vec(&snap).map_err(|_| "无效的仓库快照")?;
                        if previous.as_ref() != Some(&current) {
                            previous = Some(current);
                            if tx.send(Some(Ok(Arc::new(snap)))).is_err() {
                                return Ok(());
                            }
                        }
                    }
                }
            }
        };
        tokio::select! {
            _=stop.cancelled()=>{},
            _=tx.closed()=>{},
            result=run=>if let Err(e)=result{let _=tx.send(Some(Err(e)));},
        }
    }
}
