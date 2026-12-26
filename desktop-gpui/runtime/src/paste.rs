//! Clipboard staging is bound to a single terminal id. Never fall back to
//! desktop paths when a remote operation fails or its scope is revoked.
use crate::{
    Desktop,
    account::{Result, error},
};
use qterm_client::{
    Client, Scope,
    transfers::{Progress, Transfer},
};
use qterm_clipboard::{NativeClipboardPayloadSource, entries_from_file_list};
use qterm_core::{
    domain::terminal_staging::{
        LocalTerminalPathStyle, TerminalStagingEvent as Event, format_local_terminal_paths,
    },
    ports::terminal_staging::{
        ClipboardPayload, ClipboardPayloadSource, RemoteTerminalStagingStore, StagingSourceEntry,
    },
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::sync::oneshot;
use zeroize::Zeroizing;

pub enum Payload {
    Empty,
    Text(Zeroizing<String>),
    Files(Files),
}
pub struct Files {
    entries: Vec<StagingSourceEntry>,
}
impl Drop for Files {
    fn drop(&mut self) {
        for e in &self.entries {
            if e.cleanup_after {
                let _ = std::fs::remove_file(&e.path);
            }
        }
    }
}
pub async fn read(cache: PathBuf, paths: Option<Vec<PathBuf>>) -> Result<Payload> {
    let payload = if let Some(paths) = paths {
        let entries = tokio::task::spawn_blocking(move || entries_from_file_list(paths))
            .await
            .map_err(|_| "无法读取文件")?
            .map_err(|_| "请确认文件可读，且没有重复路径或符号链接")?;
        ClipboardPayload::Entries(entries)
    } else {
        NativeClipboardPayloadSource::new(cache)
            .read_payload()
            .await
            .map_err(|_| "无法读取剪贴板，请检查权限和文件是否有效")?
    };
    Ok(match payload {
        ClipboardPayload::Empty => Payload::Empty,
        ClipboardPayload::Text(s) => Payload::Text(Zeroizing::new(s)),
        ClipboardPayload::Entries(entries) => Payload::Files(Files { entries }),
    })
}
pub enum Target {
    Local,
    Ssh(Arc<Desktop>, String),
    Server(Arc<Client>, String, Scope),
}
pub struct Staged {
    pub text: String,
    local: Option<Files>,
}
impl Staged {
    /// Locally generated images can be deleted on error or cancel. After
    /// successful paste they are retained until the usual cache expiration.
    pub fn accepted(mut self) {
        if let Some(files) = self.local.as_mut() {
            files.entries.clear()
        }
    }
}
impl Files {
    pub fn summary(&self) -> String {
        let first: String = self.entries[0]
            .display_name
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        match self.entries.len() {
            1 => first,
            count => format!("{count} 项 · {first} 等"),
        }
    }

    // Local paste inserts paths directly. Do not walk directories just to
    // display a size, or fail a paste if metadata is unavailable.
    async fn local_size(&self) -> Option<u64> {
        let mut total = 0u64;
        for entry in &self.entries {
            let meta = tokio::fs::symlink_metadata(&entry.path).await.ok()?;
            if !meta.is_file() {
                return None;
            }
            total = total.checked_add(meta.len())?;
        }
        Some(total)
    }

    pub async fn stage(
        mut self,
        target: Target,
        cancel: Scope,
        progress: Progress,
    ) -> Result<Staged> {
        if cancel.is_cancelled() {
            return Err("已取消粘贴".into());
        }
        let text = match target {
            Target::Local => {
                if let Some(total) = self.local_size().await {
                    progress(0, total);
                }
                let text = format_local_terminal_paths(
                    self.entries.iter().map(|e| e.path.as_path()),
                    LocalTerminalPathStyle::native(),
                )
                .map_err(error)?;
                return Ok(Staged {
                    text,
                    local: Some(self),
                });
            }
            Target::Ssh(h, id) => {
                let (tx, rx) = oneshot::channel();
                let result = Mutex::new(Some(tx));
                let events = Arc::new(move |event| {
                    let value = match event {
                        Event::Started { total_bytes, .. } => {
                            progress(0, total_bytes);
                            return;
                        }
                        Event::Progress {
                            transferred_bytes,
                            total_bytes,
                        } => {
                            progress(transferred_bytes, total_bytes);
                            return;
                        }
                        Event::Completed { remote_paths } => Ok(remote_paths),
                        Event::Failed => Err("SSH 暂存失败，请检查 SFTP 和远程目录权限"),
                        Event::Cancelled => Err("粘贴已取消"),
                        _ => return,
                    };
                    if let Some(tx) = result.lock().unwrap().take() {
                        let _ = tx.send(value);
                    }
                });
                let task = h
                    .ssh
                    .start(&id, self.entries.clone(), events)
                    .map_err(|_| "无法启动 SSH 暂存")?;
                // The SSH worker now owns any temporary image files.
                self.entries.clear();
                let paths = tokio::select! {
                    biased;
                    _=cancel.cancelled()=>{let _=h.ssh.cancel(&id,&task);return Err("粘贴已取消".into())}
                    done=rx=>done.map_err(|_|"SSH 暂存中断")??,
                };
                format_local_terminal_paths(
                    paths.iter().map(std::path::Path::new),
                    LocalTerminalPathStyle::Posix,
                )
                .map_err(error)?
            }
            Target::Server(c, id, scope) => {
                let mut files = Vec::new();
                for e in &self.entries {
                    if scope.is_cancelled() || cancel.is_cancelled() {
                        return Err("粘贴已取消".into());
                    }
                    let meta = tokio::fs::symlink_metadata(&e.path)
                        .await
                        .map_err(|_| "无法访问原文件")?;
                    if !meta.is_file() {
                        return Err("服务器终端仅支持文件和图片，目录请通过文件面板上传".into());
                    }
                    let file = tokio::fs::File::open(&e.path)
                        .await
                        .map_err(|_| "无法读取原文件")?;
                    files.push((file, e.extension.clone().unwrap_or_default()))
                }
                let op = Transfer {
                    session: &id,
                    path: "",
                    cancel: &cancel,
                    progress,
                };
                tokio::select! {
                    biased;
                    _=scope.cancelled()=>return Err("服务器访问已失效".into()),
                    value=c.stage_clipboard(&op,files)=>value.map_err(error)?.join(" ")
                }
            }
        };
        Ok(Staged { text, local: None })
    }
}
