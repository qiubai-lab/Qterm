use super::{Endpoint, Host, Result, SessionPurpose};
use qterm_client::{Client, Error};
use qterm_core::{
    application::{
        file_service::{self as fs, FileServiceError},
        local_file_listing,
    },
    domain::{files::MAX_TEXT_FILE_BYTES, transfer::RemotePath},
    infrastructure::ssh::client::SessionControlError,
};
use qterm_protocol::files::{Directory, Entry, Text};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::path::PathBuf;

pub const CONFLICT: &str = "文件已在其他位置修改。请先比较磁盘版本，当前草稿仍保留。";
pub enum Mutation {
    Create(String, bool),
    Copy(String),
    Rename(String),
    Delete,
}
fn failure(err: FileServiceError) -> String {
    match err {
        FileServiceError::Conflict => CONFLICT,
        FileServiceError::TooLarge => "文件过大，文本编辑上限 2 MiB",
        FileServiceError::NotUtf8 => "文件不是 UTF-8 文本",
        FileServiceError::InvalidPath => "无效文件路径",
        _ => "文件操作失败，请检查路径、名称和权限",
    }
    .to_string()
}
fn ssh_failure(err: SessionControlError) -> String {
    match err {
        SessionControlError::FileConflict => CONFLICT.into(),
        SessionControlError::FileTooLarge => failure(FileServiceError::TooLarge),
        _ => format!("SFTP 操作失败 · {err:?}"),
    }
}
fn local_path(path: String) -> Result<PathBuf> {
    let local = if path == "~" || path.starts_with("~/") || path == "." {
        let home = dirs::home_dir().ok_or("无法定位主目录")?;
        home.join(path.strip_prefix("~/").unwrap_or(""))
    } else {
        PathBuf::from(path)
    };
    if !local.is_absolute() {
        return Err("请使用绝对路径".into());
    }
    Ok(local)
}
pub(super) fn remote_path(path: String) -> Result<RemotePath> {
    RemotePath::new(path).map_err(|_| "无效的远程路径".into())
}
impl Endpoint {
    async fn file_api<T: DeserializeOwned>(
        &self,
        client: &Client,
        action: &str,
        mut data: Value,
    ) -> Result<T> {
        let root = if let Some(ssh) = &self.ssh {
            data["sessionId"] = json!(ssh.session_id);
            "/files"
        } else {
            "/local/files"
        };
        let result = client
            .post(&format!("{root}/{action}"), data)
            .await
            .map_err(|e| match &e {
                Error::Server { code, .. } if code == "fileConflict" => CONFLICT.into(),
                _ => e.to_string(),
            })?;
        serde_json::from_value(result).map_err(|_| "文件服务返回了无效数据".into())
    }
    pub async fn list(&self, path: String) -> Result<Directory> {
        self.check(SessionPurpose::Files)?;
        self.list_unchecked(path).await
    }
    pub async fn browse_directories(&self, path: String) -> Result<Directory> {
        self.check_any(&[SessionPurpose::Files, SessionPurpose::Git])?;
        let mut dir = self.list_unchecked(path).await?;
        dir.entries.retain(|e| e.is_directory);
        Ok(dir)
    }
    async fn list_unchecked(&self, mut path: String) -> Result<Directory> {
        if (path.is_empty() || path == ".") && self.ssh.is_none() {
            path = "~".into()
        }
        if (path.is_empty() || path == "~") && self.ssh.is_some() {
            path = ".".into()
        }
        match &self.host {
            Host::Server(client, _) => self.file_api(client, "list", json!({"path":path})).await,
            Host::Desktop(host) => {
                if let Some(ssh) = &self.ssh {
                    host.ssh
                        .list_directory(&ssh.session_id, remote_path(path)?)
                        .await
                        .map(Into::into)
                        .map_err(ssh_failure)
                } else {
                    local_file_listing::list(&local_path(path)?)
                        .await
                        .map(Into::into)
                        .map_err(failure)
                }
            }
        }
    }
    pub async fn preview(&self, path: String) -> Result<Vec<u8>> {
        use qterm_protocol::files::MAX_IMAGE_FILE_BYTES;
        self.check(SessionPurpose::Files)?;
        let oversized = "图片超过 25 MiB，无法预览";
        match &self.host {
            Host::Server(c, _) => c
                .preview_file(&path, self.ssh.as_ref().map(|s| s.session_id.as_str()))
                .await
                .map_err(|e| e.to_string()),
            Host::Desktop(host) => {
                if let Some(ssh) = &self.ssh {
                    host.ssh
                        .read_file(&ssh.session_id, remote_path(path)?, MAX_IMAGE_FILE_BYTES)
                        .await
                        .map(|doc| doc.bytes)
                        .map_err(|e| match e {
                            SessionControlError::FileTooLarge => oversized.into(),
                            _ => ssh_failure(e),
                        })
                } else {
                    fs::read_local_binary(&local_path(path)?)
                        .await
                        .map(|doc| doc.bytes)
                        .map_err(|e| match e {
                            FileServiceError::TooLarge => oversized.into(),
                            _ => failure(e),
                        })
                }
            }
        }
    }
    pub async fn read(&self, path: String) -> Result<Text> {
        self.check(SessionPurpose::Files)?;
        let doc = match &self.host {
            Host::Server(client, _) => {
                return self.file_api(client, "read", json!({"path":path})).await;
            }
            Host::Desktop(host) => {
                if let Some(ssh) = &self.ssh {
                    host.ssh
                        .read_file(&ssh.session_id, remote_path(path)?, MAX_TEXT_FILE_BYTES)
                        .await
                        .map_err(ssh_failure)?
                } else {
                    fs::read_local_text(&local_path(path)?)
                        .await
                        .map_err(failure)?
                }
            }
        };
        Text::try_from(doc).map_err(|_| failure(FileServiceError::NotUtf8))
    }
    pub async fn write(&self, path: String, content: String, revision: String) -> Result<Text> {
        self.check(SessionPurpose::Files)?;
        if content.len() as u64 > MAX_TEXT_FILE_BYTES {
            return Err(failure(FileServiceError::TooLarge));
        }
        let doc = match &self.host {
            Host::Server(client, _) => {
                return self
                    .file_api(
                        client,
                        "write",
                        json!({"path":path,"content":content,"expectedRevision":revision}),
                    )
                    .await;
            }
            Host::Desktop(host) => {
                if let Some(ssh) = &self.ssh {
                    host.ssh
                        .write_text_file(&ssh.session_id, remote_path(path)?, content, revision)
                        .await
                        .map_err(ssh_failure)?
                } else {
                    fs::write_local_text(&local_path(path)?, content, &revision)
                        .await
                        .map_err(failure)?
                }
            }
        };
        Text::try_from(doc).map_err(|_| failure(FileServiceError::NotUtf8))
    }
    /// Keep one endpoint for the entire selection. A per-entry failure should
    /// not prevent deleting the other explicitly confirmed entries.
    pub async fn delete_entries(&self, entries: Vec<Entry>) -> Result<()> {
        let total = entries.len();
        let mut failed = 0;
        let mut first_error = None;
        for entry in entries {
            if let Err(error) = self.mutate(entry.path, Mutation::Delete).await {
                failed += 1;
                first_error.get_or_insert_with(|| format!("{} · {error}", entry.name));
            }
        }
        match first_error {
            Some(error) if total > 1 => Err(format!(
                "已删除 {} 项，{failed} 项失败 · {error}",
                total - failed
            )),
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub async fn mutate(&self, path: String, action: Mutation) -> Result<()> {
        self.check(SessionPurpose::Files)?;
        match &self.host {
            Host::Server(client, _) => {
                let (verb, data) = match action {
                    Mutation::Copy(name) => ("copy", json!({"path":path,"targetName":name})),
                    Mutation::Rename(name) => ("rename", json!({"path":path,"targetName":name})),
                    Mutation::Create(name, dir) => (
                        "create",
                        json!({"directory":path,"name":name,"isDirectory":dir}),
                    ),
                    Mutation::Delete => ("delete", json!({"path":path})),
                };
                self.file_api(client, verb, data).await
            }
            Host::Desktop(host) => {
                if let Some(ssh) = &self.ssh {
                    let id = &ssh.session_id;
                    let path = remote_path(path)?;
                    match action {
                        Mutation::Copy(name) => host.ssh.copy_file(id, path, name).await,
                        Mutation::Rename(name) => host.ssh.rename_entry(id, path, name).await,
                        Mutation::Create(name, dir) => {
                            host.ssh.create_entry(id, path, name, dir).await
                        }
                        Mutation::Delete => host.ssh.delete_entry(id, path).await,
                    }
                    .map_err(ssh_failure)
                } else {
                    let p = local_path(path)?;
                    match action {
                        Mutation::Copy(name) => fs::copy_local_file(&p, &name).await,
                        Mutation::Rename(name) => fs::rename_local_entry(&p, &name).await,
                        Mutation::Create(name, dir) => fs::create_local_entry(&p, &name, dir).await,
                        Mutation::Delete => fs::delete_local_entry(&p).await,
                    }
                    .map_err(failure)
                }
            }
        }
    }
}
