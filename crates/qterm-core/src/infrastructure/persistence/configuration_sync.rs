//! Verified views are independent of the application-wide unlocked vault.
//! Only the destination is changed. The ledger participates in the same journal.
#[cfg(test)]
mod tests;
use super::{
    configuration_gate,
    configuration_transaction::{self as files, FILES, Snapshot},
    json_credential_vault::{
        JsonCredentialVault,
        sync::{Parcels, TransferKey},
    },
    json_network_repository::JsonNetworkRepository,
    json_profile_repository::JsonProfileRepository,
};
use crate::{
    domain::{
        auth::SecretText,
        configuration_merge::{MergeOptions, MergeResult},
        configuration_sync::*,
        credential::CredentialId,
        network::*,
        profile::*,
    },
    ports::{
        credential_vault::CredentialVault, network_repository::NetworkRepository,
        profile_repository::ProfileRepository,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    peers: BTreeMap<String, Peer>,
    receipts: Vec<Receipt>,
}
fn ledger(snapshot: &Snapshot) -> MergeResult<Ledger> {
    snapshot[3]
        .as_deref()
        .map(serde_json::from_slice)
        .transpose()
        .map(|l| l.unwrap_or_default())
        .map_err(|_| "同步记录损坏，请先恢复备份")
}
fn encode(book: &Ledger) -> MergeResult<Vec<u8>> {
    let bytes = serde_json::to_vec(book).map_err(|_| "无法保存同步记录")?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("同步记录超过大小上限");
    }
    Ok(bytes)
}
pub fn receipt(root: &Path, op: &str) -> MergeResult<Option<Receipt>> {
    let _gate = configuration_gate::lock();
    let data = root.join("data");
    if configuration_gate::pending(&data.join(FILES[3])) {
        return Err("请先恢复未完成的配置写入");
    }
    Ok(ledger(&files::sync_snapshot(&data)?)?
        .receipts
        .into_iter()
        .find(|r| r.operation == op))
}
pub fn history(root: &Path, origin: &str) -> MergeResult<Vec<History>> {
    let _gate = configuration_gate::lock();
    let path = root.join("data").join(FILES[3]);
    if !path.exists() {
        return Ok(vec![]);
    }
    let info = std::fs::symlink_metadata(&path).map_err(|_| "无法读取同步历史")?;
    if !info.is_file() || info.len() > 4 * 1024 * 1024 || configuration_gate::pending(&path) {
        return Err("同步记录不可用");
    }
    let raw = std::fs::read(path).map_err(|_| "无法读取同步历史")?;
    let book: Ledger = serde_json::from_slice(&raw).map_err(|_| "同步记录损坏")?;
    let mut history: Vec<_> = book
        .peers
        .into_iter()
        .filter(|(k, _)| k.starts_with(&format!("{origin}/")))
        .flat_map(|(_, peer)| peer.history)
        .collect();
    history.sort_by_key(|r| std::cmp::Reverse(r.time));
    history.truncate(30);
    Ok(history)
}

pub struct Verified {
    data: PathBuf,
    before: Snapshot,
    vault: JsonCredentialVault,
    options: MergeOptions,
    deadline: Instant,
    book: Ledger,
}
impl Verified {
    pub fn open(root: &Path, password: SecretText, options: MergeOptions) -> MergeResult<Self> {
        if !options.connections && !options.network && !options.credentials {
            return Err("请选择同步内容");
        }
        let data = files::data_directory(root)?;
        let before = {
            let _gate = configuration_gate::lock();
            files::sync_snapshot(&data)?
        };
        if before[2].is_none() {
            return Err("请先设置凭证库主密码");
        }
        let vault = JsonCredentialVault::new(data.join(FILES[2]));
        vault
            .unlock(password)
            .map_err(|_| "主密码错误或凭证库不可用")?;
        let book = ledger(&before)?;
        let this = Self {
            data,
            before,
            vault,
            options,
            book,
            deadline: Instant::now() + Duration::from_secs(TTL_SECS),
        };
        this.check()?;
        Ok(this)
    }
    pub fn remaining(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }
    pub fn check(&self) -> MergeResult<()> {
        let _gate = configuration_gate::lock();
        if Instant::now() >= self.deadline {
            return Err("同步授权已过期，请重新验证");
        }
        if configuration_gate::pending(&self.data.join(FILES[2]))
            || files::sync_snapshot(&self.data)? != self.before
        {
            return Err("配置已变化，请重新预览");
        }
        Ok(())
    }
    pub fn manifest(&self) -> MergeResult<Manifest> {
        let _gate = configuration_gate::lock();
        self.check()?;
        let (dataset, mut items) = self.vault.sync_manifest().map_err(|_| "无法读取凭证库")?;
        if !self.options.credentials {
            items.clear();
        }
        if self.options.connections || self.options.network {
            let repo = JsonProfileRepository::new(self.data.join(FILES[0]));
            for g in repo.list_groups().map_err(|_| "无法读取分组")? {
                items.push(Item {
                    id: g.id().as_str().into(),
                    name: g.name().into(),
                    data: Data::Group,
                });
            }
            for p in repo.list().map_err(|_| "无法读取连接")? {
                items.push(Item {
                    id: p.id().as_str().into(),
                    name: p.name().into(),
                    data: Data::Profile {
                        host: p.host().into(),
                        port: p.port(),
                        username: p.username().into(),
                        auth: p.auth_preference(),
                        credential: p.credential_id().map(|id| id.as_str().into()),
                        group: p.group_id().map(|id| id.as_str().into()),
                        jumps: p
                            .jump_profile_ids()
                            .iter()
                            .map(|id| id.as_str().into())
                            .collect(),
                    },
                });
            }
        }
        if self.options.network {
            for r in JsonNetworkRepository::new(self.data.join(FILES[1]))
                .list()
                .map_err(|_| "无法读取网络规则")?
            {
                items.push(Item {
                    id: r.id().as_str().into(),
                    name: r.name().into(),
                    data: Data::Network {
                        profile: r.profile_id().as_str().into(),
                        rule: r.kind().clone(),
                    },
                });
            }
        }
        Ok(Manifest { dataset, items })
    }
    pub fn peer(&mut self, key: &str) -> &mut Peer {
        self.book.peers.entry(key.into()).or_default()
    }
    pub fn save_book(&mut self) -> MergeResult<()> {
        let _gate = configuration_gate::lock();
        self.check()?;
        let next = encode(&self.book)?;
        files::write(&self.data.join(FILES[3]), &next)?;
        self.before[3] = Some(next);
        Ok(())
    }
    pub fn seal(&self, op: &str, ids: &[String], key: &TransferKey) -> MergeResult<Parcels> {
        let _gate = configuration_gate::lock();
        self.check()?;
        if ids.is_empty() {
            return Ok(Parcels::new());
        }
        if !self.options.credentials || ids.len() > 2048 {
            return Err("凭证不在授权范围内");
        }
        self.vault
            .seal_selected(op, ids, key)
            .map_err(|_| "无法传输选中的凭证")
    }
    fn record(&mut self, local: Option<(&str, Pending)>, receipt: &Receipt) {
        if let Some((peer, pending)) = local {
            self.peer(peer).finish(pending, receipt);
        } else {
            self.book.receipts.insert(0, receipt.clone());
            self.book.receipts.truncate(16);
        }
    }
    pub fn apply(mut self, patch: Patch<'_>, verify: impl Fn() -> bool) -> MergeResult<Receipt> {
        let Patch {
            operation,
            changes,
            parcels,
            key,
            local,
        } = patch;
        self.check()?;
        if self.book.receipts.iter().any(|r| r.operation == operation) {
            return Err("同步已提交");
        }
        let mut seen = HashSet::new();
        for change in changes {
            if !change.item.kind().selected(self.options) || !seen.insert(change.item.key()) {
                return Err("变更超出授权范围或包含重复项");
            }
        }
        if changes.is_empty() && parcels.is_empty() {
            let receipt = Receipt {
                operation: operation.into(),
                credentials: Default::default(),
            };
            self.record(local, &receipt);
            let _gate = configuration_gate::lock();
            if !verify() {
                return Err("同步授权已失效");
            }
            self.save_book()?;
            return Ok(receipt);
        }
        let stage = tempfile::Builder::new()
            .prefix(".sync-stage-")
            .tempdir_in(&self.data)
            .map_err(|_| "无法创建暂存区")?;
        let path = stage.path();
        files::copy_snapshot(path, &self.before[..3])?;
        let vault = self.vault.fork_at(path.join(FILES[2]));
        let credentials = vault
            .import_selected(operation, changes, parcels, key)
            .map_err(|_| "凭证校验或重新加密失败")?;
        stage_catalog(path, changes, &vault, local.is_none())?;
        let receipt = Receipt {
            operation: operation.into(),
            credentials,
        };
        self.record(local, &receipt);
        let mut next = files::sync_snapshot(path)?;
        next[3] = Some(encode(&self.book)?);
        let _gate = configuration_gate::lock();
        self.check()?;
        if !verify() {
            return Err("同步授权已失效");
        }
        files::commit(&self.data, &self.before, &next)?;
        Ok(receipt)
    }
}
pub struct Patch<'a> {
    pub operation: &'a str,
    pub changes: &'a [Change],
    pub parcels: Parcels,
    pub key: &'a TransferKey,
    pub local: Option<(&'a str, Pending)>,
}

fn stage_catalog(
    path: &Path,
    changes: &[Change],
    vault: &JsonCredentialVault,
    server: bool,
) -> MergeResult<()> {
    if changes.iter().all(|c| c.item.kind() == Kind::Credential) {
        return Ok(());
    }
    let repo = JsonProfileRepository::new(path.join(FILES[0]));
    let network = JsonNetworkRepository::new(path.join(FILES[1]));
    let mut groups = repo.list_groups().map_err(|_| "无法读取分组")?;
    let mut profiles = repo.list().map_err(|_| "无法读取连接")?;
    let credentials = vault.list().map_err(|_| "无法读取凭证")?;
    let mut rules = if changes.iter().any(|c| c.item.kind() == Kind::Network) {
        network.list().map_err(|_| "无法读取网络规则")?
    } else {
        vec![]
    };
    let mut write_catalog = false;
    let mut write_network = false;
    for change in changes {
        let Item { id, name, data } = &change.item;
        match data {
            Data::Credential { .. } => {}
            Data::Group => {
                let group =
                    ProfileGroup::new(ProfileGroupId::parse(id).map_err(|_| "无效分组")?, name)
                        .map_err(|_| "无效分组")?;
                groups.retain(|g| g.id() != group.id());
                groups.push(group);
                write_catalog = true;
            }
            Data::Profile {
                host,
                port,
                username,
                auth,
                group,
                credential,
                jumps,
            } => {
                if server && *auth == AuthPreference::SshAgent {
                    return Err("服务端不支持 SSH Agent");
                }
                let bound = credential
                    .as_ref()
                    .map(CredentialId::parse)
                    .transpose()
                    .map_err(|_| "凭证引用无效")?;
                if let Some(id) = &bound
                    && !credentials.iter().any(|c| {
                        &c.id == id
                            && matches!(
                                (auth, c.kind),
                                (
                                    AuthPreference::Password,
                                    crate::domain::credential::CredentialKind::Password
                                ) | (
                                    AuthPreference::PrivateKey,
                                    crate::domain::credential::CredentialKind::PrivateKey
                                )
                            )
                    })
                {
                    return Err("连接引用的凭证缺失或类型不匹配");
                }
                let profile = ConnectionProfile::new(
                    ProfileId::parse(id).map_err(|_| "无效连接")?,
                    name,
                    host,
                    (*port).into(),
                    username,
                    *auth,
                    bound,
                )
                .map_err(|_| "连接参数无效")?
                .with_group_id(
                    group
                        .as_ref()
                        .map(ProfileGroupId::parse)
                        .transpose()
                        .map_err(|_| "无效分组")?,
                )
                .with_jump_profile_ids(
                    jumps
                        .iter()
                        .map(ProfileId::parse)
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|_| "跳板机引用无效")?,
                );
                profiles.retain(|p| p.id() != profile.id());
                profiles.push(profile);
                write_catalog = true;
            }
            Data::Network { profile, rule } => {
                let next = ForwardRule::new(
                    NetworkRuleId::parse(id).map_err(|_| "无效规则")?,
                    ProfileId::parse(profile).map_err(|_| "无效连接")?,
                    name,
                    rule.clone(),
                )
                .map_err(|_| "无效规则")?;
                rules.retain(|r| r.id() != next.id());
                rules.push(next);
                write_network = true;
            }
        }
    }
    if write_catalog {
        repo.stage_catalog(groups, profiles.clone())
            .map_err(|_| "连接分组或跳板机引用无效")?;
    }
    if write_network {
        for change in changes {
            if let Data::Network { profile, .. } = &change.item.data
                && !profiles.iter().any(|p| p.id().as_str() == profile)
            {
                return Err("网络规则引用的连接缺失");
            }
        }
        network
            .save_unlocked(&rules)
            .map_err(|_| "无法暂存网络规则")?;
        network.list().map_err(|_| "网络参数无效或超过规则上限")?;
    }
    Ok(())
}
