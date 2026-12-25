//! User-chosen destinations are never replaced by a failed or stale download.
//! Closing a panel cancels its operation and releases partial files.
use super::{Endpoint, Host, Result, SessionPurpose, files::remote_path};
use qterm_client::{
    Scope,
    transfers::{Progress, Transfer},
};
use qterm_core::{
    domain::transfer::TransferEvent,
    infrastructure::ssh::client::{SshSessionManager, TransferRequest},
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::{
    fs,
    runtime::Handle,
    sync::{oneshot, watch},
};
use uuid::Uuid;

pub enum Plan {
    Upload {
        paths: Vec<PathBuf>,
        folder: String,
    },
    Download {
        path: String,
        destination: PathBuf,
        directory: bool,
        overwrite: bool,
    },
}
#[derive(Clone, Debug)]
pub enum State {
    Active { done: u64, total: u64 },
    Complete,
    Cancelled,
    Failed(String),
}
pub struct Ticket {
    pub id: Uuid,
    pub state: State,
    cancel: Scope,
}
impl Ticket {
    pub fn cancel(&self) {
        self.cancel.cancel()
    }
}
impl Drop for Ticket {
    fn drop(&mut self) {
        self.cancel()
    }
}
const CANCELLED: &str = "传输已取消";
fn file_error(e: std::io::Error) -> String {
    format!("本机文件操作失败 · {e}")
}

impl Endpoint {
    pub fn transfer(self, plan: Plan, runtime: &Handle) -> (Ticket, watch::Receiver<State>) {
        let state = State::Active { done: 0, total: 0 };
        let (tx, updates) = watch::channel(state.clone());
        let ticket = Ticket {
            id: Uuid::new_v4(),
            state,
            cancel: Scope::new(),
        };
        let cancel = ticket.cancel.clone();
        runtime.spawn(async move {
            let sender = tx.clone();
            let progress = Arc::new(move |done, total| {
                sender.send_replace(State::Active { done, total });
            });
            let result = self.run_transfer(plan, &cancel, progress).await;
            let state = match result {
                Ok(()) => State::Complete,
                Err(_) if cancel.is_cancelled() => State::Cancelled,
                Err(error) => State::Failed(error),
            };
            tx.send_replace(state);
        });
        (ticket, updates)
    }

    async fn run_transfer(&self, plan: Plan, cancel: &Scope, progress: Progress) -> Result<()> {
        self.check(SessionPurpose::Files)?;
        let session = self.ssh.as_ref().map_or("local", |s| s.session_id.as_str());
        if cancel.is_cancelled() {
            return Err(CANCELLED.into());
        }
        match plan {
            Plan::Upload { paths, folder } => match &self.host {
                Host::Server(client, _) => {
                    let entries = scan(paths, cancel).await?;
                    let total = entries
                        .iter()
                        .map(|e| e.len)
                        .try_fold(0u64, u64::checked_add)
                        .ok_or("文件批次过大")?;
                    let mut done = 0;
                    for entry in entries {
                        self.check(SessionPurpose::Files)?;
                        if cancel.is_cancelled() {
                            return Err(CANCELLED.into());
                        }
                        let file = if let Some(local) = entry.file {
                            let meta = fs::symlink_metadata(&local).await.map_err(file_error)?;
                            if !meta.is_file() || meta.len() != entry.len {
                                return Err("上传源已更改".into());
                            }
                            Some(fs::File::open(local).await.map_err(file_error)?)
                        } else {
                            None
                        };
                        let notify = progress.clone();
                        let op = Transfer {
                            session,
                            path: &folder,
                            cancel,
                            progress: Arc::new(move |bytes, _| {
                                notify(done + bytes.min(entry.len), total)
                            }),
                        };
                        let bytes = client
                            .upload_entry(&op, &entry.relative, file)
                            .await
                            .map_err(|e| e.to_string())?;
                        done += bytes;
                        progress(done, total);
                    }
                    Ok(())
                }
                Host::Desktop(h) if self.ssh.is_some() => {
                    let request = TransferRequest::UploadEntries {
                        local_paths: paths,
                        remote_directory: remote_path(folder)?,
                    };
                    ssh_transfer(&h.ssh, session, request, cancel, progress).await
                }
                _ => Err("请选择 SFTP 或服务器文件面板".into()),
            },
            Plan::Download {
                path,
                destination,
                directory,
                overwrite,
            } => {
                if !destination.is_absolute() {
                    return Err("无效下载路径".into());
                }
                let exists = fs::try_exists(&destination).await.map_err(file_error)?;
                if exists && !overwrite {
                    return Err("下载目标已存在或路径无效，请选择一个新名称".into());
                }
                if let Host::Desktop(h) = &self.host
                    && directory
                    && self.ssh.is_some()
                {
                    let request = TransferRequest::DownloadDirectory {
                        remote_path: remote_path(path)?,
                        local_path: destination,
                    };
                    return ssh_transfer(&h.ssh, session, request, cancel, progress).await;
                }
                if exists && fs::metadata(&destination).await.is_ok_and(|m| m.is_dir()) {
                    return Err("下载目标是现有文件夹，请选择文件名".into());
                }
                let parent = destination.parent().ok_or("无效下载路径")?;
                let tmp = tempfile::NamedTempFile::new_in(parent)
                    .map_err(file_error)?
                    .into_temp_path();
                match &self.host {
                    Host::Server(client, _) => {
                        let op = Transfer {
                            session,
                            path: &path,
                            cancel,
                            progress,
                        };
                        let mut out = fs::File::create(&tmp).await.map_err(file_error)?;
                        client
                            .download_to(&op, directory, &mut out)
                            .await
                            .map_err(|e| e.to_string())?;
                        out.sync_all().await.map_err(file_error)?;
                    }
                    Host::Desktop(h) if self.ssh.is_some() => {
                        let request = TransferRequest::Download {
                            remote_path: remote_path(path)?,
                            local_path: tmp.to_path_buf(),
                        };
                        ssh_transfer(&h.ssh, session, request, cancel, progress).await?
                    }
                    _ => return Err("本机文件已经保存在当前电脑".into()),
                }
                self.check(SessionPurpose::Files)?;
                if cancel.is_cancelled() {
                    return Err(CANCELLED.into());
                }
                if overwrite {
                    tmp.persist(destination).map_err(|e| file_error(e.error))
                } else {
                    tmp.persist_noclobber(destination)
                        .map_err(|e| file_error(e.error))
                }
            }
        }
    }
}

async fn ssh_transfer(
    manager: &SshSessionManager,
    session: &str,
    request: TransferRequest,
    cancel: &Scope,
    progress: Progress,
) -> Result<()> {
    let (tx, rx) = oneshot::channel();
    let tx = Mutex::new(Some(tx));
    let id = manager
        .start_transfer(
            session,
            request,
            Arc::new(move |event| {
                let final_state = match event {
                    TransferEvent::Started { total_bytes } => return progress(0, total_bytes),
                    TransferEvent::Progress {
                        transferred_bytes,
                        total_bytes,
                    } => return progress(transferred_bytes, total_bytes),
                    TransferEvent::Failed => Err("SFTP 传输失败".to_string()),
                    TransferEvent::Cancelled => Err(CANCELLED.to_owned()),
                    TransferEvent::Completed => Ok(()),
                };
                if let Some(sender) = tx.lock().unwrap().take() {
                    let _ = sender.send(final_state);
                }
            }),
        )
        .map_err(|_| "无法启动 SFTP 传输")?;
    tokio::pin!(rx);
    tokio::select! {
        result=&mut rx=>result.map_err(|_|"SFTP 连接已结束")?,
        _=cancel.cancelled()=>{
            let _=manager.cancel_transfer(session,&id);
            match tokio::time::timeout(std::time::Duration::from_secs(15),rx).await{
                Ok(Ok(Ok(())))=>Ok(()),
                _=>Err(CANCELLED.into())
            }
        }
    }
}

struct Entry {
    relative: String,
    file: Option<PathBuf>,
    len: u64,
}
fn basename(path: &Path) -> Result<&str> {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|name| !name.is_empty() && !name.contains(['\\', '/', ':', '\0']))
        .ok_or_else(|| "上传项名称不受支持".into())
}
async fn scan(paths: Vec<PathBuf>, cancel: &Scope) -> Result<Vec<Entry>> {
    let mut list = vec![];
    let mut stack = vec![];
    for path in paths {
        if !path.is_absolute() {
            return Err("需要本机绝对路径".into());
        }
        stack.push((basename(&path)?.to_owned(), path));
    }
    while let Some((relative, path)) = stack.pop() {
        if cancel.is_cancelled() {
            return Err(CANCELLED.into());
        }
        if list.len() + stack.len() >= 10000
            || relative.len() > 4096
            || relative.split('/').count() > 64
        {
            return Err("最多上传 10,000 项，目录深度最多 64 层".into());
        }
        let meta = fs::symlink_metadata(&path).await.map_err(file_error)?;
        if meta.is_dir() {
            let mut contents = fs::read_dir(&path).await.map_err(file_error)?;
            while let Some(child) = contents.next_entry().await.map_err(file_error)? {
                if cancel.is_cancelled() {
                    return Err(CANCELLED.into());
                }
                if list.len() + stack.len() >= 9999 {
                    return Err("最多上传 10,000 项".into());
                }
                let sub = child.path();
                stack.push((format!("{relative}/{}", basename(&sub)?), sub));
            }
            list.push(Entry {
                relative,
                file: None,
                len: 0,
            });
        } else if meta.is_file() {
            list.push(Entry {
                relative,
                file: Some(path),
                len: meta.len(),
            });
        } else {
            return Err("上传不接受符号链接或设备文件".into());
        }
    }
    if list.is_empty() {
        return Err("未选择上传文件".into());
    }
    Ok(list)
}
