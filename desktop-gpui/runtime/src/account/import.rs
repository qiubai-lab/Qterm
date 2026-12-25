//! Only local configuration files selected with a native picker are read.
//! A changed effective configuration requires a new preview before commit.
use super::{Result, error};
use crate::Desktop;
use qterm_core::{
    application::{
        profile_service::ProfileInput,
        ssh_config_import::{
            ImportedCredential, SshConfigCandidate, SshConfigImportCommitError,
            SshConfigImportCommitter, SshConfigImportItem, SshConfigImportOutcome,
            candidate_already_imported, commit_ssh_config_import,
        },
    },
    infrastructure::ssh::{
        config_import::{SshConfigImportError, import_candidate, parse_ssh_config},
        key_file::import_or_reuse_private_key,
    },
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

struct Importer<'a>(&'a Desktop);
impl SshConfigImportCommitter for Importer<'_> {
    type Error = String;
    fn import_or_reuse_private_key(
        &mut self,
        name: String,
        path: &Path,
        passphrase: Option<String>,
    ) -> Result<ImportedCredential> {
        let item = import_or_reuse_private_key(&self.0.credentials, name, path, passphrase)
            .map_err(error)?;
        Ok(ImportedCredential {
            id: item.summary.id.as_str().into(),
            created: item.created,
        })
    }
    fn create_profiles(&mut self, inputs: Vec<ProfileInput>) -> Result<usize> {
        self.0
            .profiles
            .create_many(inputs)
            .map(|v| v.len())
            .map_err(error)
    }
    fn rollback_credential(&mut self, id: &str) {
        let _ = self.0.credentials.delete(id);
    }
}
#[derive(PartialEq, Eq)]
pub struct Preview {
    path: PathBuf,
    home: PathBuf,
    pub rows: Vec<SshConfigCandidate>,
    pub disabled: HashSet<String>,
    pub warnings: Vec<String>,
}
impl Preview {
    pub fn open(host: &Desktop, path: PathBuf) -> Result<Self> {
        let home = dirs::home_dir().ok_or("无法确定本机主目录")?;
        Self::read(host, path, home)
    }
    fn read(host: &Desktop, path: PathBuf, home: PathBuf) -> Result<Self> {
        let raw = parse_ssh_config(&path, &home).map_err(|e| match e {
            SshConfigImportError::Invalid => "无法解析 SSH Config",
            SshConfigImportError::NotFound => "找不到 SSH Config",
            SshConfigImportError::TooLarge => "SSH Config 或包含文件超出限制",
            SshConfigImportError::Unreadable => "无法读取 SSH Config",
        })?;
        let existing = host.profiles.list().map_err(error)?;
        let rows = raw
            .candidates
            .into_iter()
            .map(import_candidate)
            .collect::<Vec<_>>();
        let disabled = rows
            .iter()
            .filter(|p| {
                candidate_already_imported(&existing, p)
                    || p.username.is_empty()
                    || p.host.is_empty()
                    || p.port == 0
            })
            .map(|p| p.alias.clone())
            .collect();
        Ok(Self {
            path,
            home,
            rows,
            disabled,
            warnings: raw.warnings,
        })
    }
    pub fn commit(
        &self,
        host: &Desktop,
        items: Vec<SshConfigImportItem>,
    ) -> Result<SshConfigImportOutcome> {
        let latest = Self::read(host, self.path.clone(), self.home.clone())?;
        if self != &latest {
            return Err("SSH Config、密钥路径或连接列表已经变化，请重新预览".into());
        }
        let profiles = host.profiles.list().map_err(error)?;
        let candidates = latest
            .rows
            .into_iter()
            .map(|p| (p.alias.clone(), p))
            .collect();
        commit_ssh_config_import(&profiles, &candidates, items, &mut Importer(host)).map_err(|e| {
            match e {
                SshConfigImportCommitError::InvalidSelection => {
                    "请选择尚未导入且信息完整的连接".into()
                }
                SshConfigImportCommitError::Operation(e) => e,
            }
        })
    }
}
