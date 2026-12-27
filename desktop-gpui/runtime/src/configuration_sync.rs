//! The desktop alone verifies the local password. A remote server never
//! receives it or an assertion that can substitute for its own verification.
use crate::Desktop;
use qterm_client::{Client, Scope};
use qterm_core::{
    application::configuration_sync::plan,
    domain::{auth::SecretText, configuration_merge::MergeOptions, configuration_sync::*},
    infrastructure::persistence::{
        configuration_sync::{Patch, Verified},
        json_credential_vault::sync::TransferKey,
    },
};
use qterm_protocol::configuration_sync::{Authorize, Commit, Preview, Ticket};
use std::sync::Arc;
use zeroize::Zeroize;

pub struct Passwords {
    pub local: SecretText,
    pub login: SecretText,
    pub remote: SecretText,
}
struct Grant {
    verified: Verified,
    key: TransferKey,
}
pub struct SyncSession {
    host: Arc<Desktop>,
    client: Arc<Client>,
    scope: Scope,
    operation: String,
    peer: String,
    direction: Direction,
    options: MergeOptions,
    generation: u64,
    grant: Arc<std::sync::Mutex<Option<Grant>>>,
    local: Manifest,
    remote: Manifest,
    links: Vec<Link>,
    pub selection: Selection,
    pub preview: Plan,
}
impl Drop for SyncSession {
    fn drop(&mut self) {
        self.grant.lock().unwrap().take();
        if !self.operation.is_empty()
            && let Ok(scope) = self.client.scope()
        {
            let client = self.client.clone();

            let ticket = Ticket {
                operation: std::mem::take(&mut self.operation),
            };
            self.host.handle.spawn(async move {
                let _ = client.sync_cancel(ticket, &scope).await;
            });
        }
    }
}
fn error(e: impl ToString) -> String {
    e.to_string()
}
impl SyncSession {
    pub async fn begin(
        host: Arc<Desktop>,
        client: Arc<Client>,
        direction: Direction,
        options: MergeOptions,
        scope: Scope,
        passwords: Passwords,
    ) -> Result<Self, String> {
        if !client.sync_available() {
            return Err("请连接 HTTPS 或本机回环地址的服务端".into());
        }
        if scope.is_cancelled() {
            return Err("同步已取消".into());
        }
        let Passwords {
            local,
            login,
            remote,
        } = passwords;
        if [local.expose(), login.expose(), remote.expose()]
            .iter()
            .any(|p| p.is_empty() || p.len() > 1024)
        {
            return Err("请完整输入三项密码，每项不超过 1024 字节".into());
        }
        let generation = host.credentials.generation();
        let root = host.root.clone();
        let mut verified =
            tokio::task::spawn_blocking(move || Verified::open(&root, local, options))
                .await
                .map_err(error)?
                .map_err(|e| format!("本机{e}"))?;
        let key = TransferKey::generate().map_err(|_| "无法创建同步密钥")?;
        let mut auth = Authorize {
            direction,
            options,
            password: login.expose().to_owned(),
            master: remote.expose().to_owned(),
            key: key.clone(),
        };
        drop((login, remote));
        let result = client.sync_authorize(&auth, &scope).await;
        auth.password.zeroize();
        auth.master.zeroize();
        let authorized = result.map_err(error)?;
        let operation = authorized.operation;
        let mut remote = authorized.manifest;
        remote.restrict(options);
        let local = verified.manifest()?;
        let peer = format!("{}/{}/{}", client.origin(), local.dataset, remote.dataset);
        // A lost commit response is resolved using the durable server receipt.
        // Never replay a transfer carrying credentials.
        if let Some(pending) = verified.peer(&peer).pending.take() {
            let id = &pending.history.operation;
            if let Some(receipt) = client.sync_result(id, &scope).await.map_err(error)?
                && receipt.operation == *id
            {
                verified.peer(&peer).finish(pending, &receipt);
            }
            verified.save_book()?;
        }
        let links = verified.peer(&peer).links.clone();
        let remaining = verified.remaining();
        let grant = Arc::new(std::sync::Mutex::new(Some(Grant { verified, key })));
        let weak = Arc::downgrade(&grant);
        let watch = scope.clone();
        host.handle.spawn(async move {
            tokio::select! {
                _=watch.cancelled()=>{},
                _=tokio::time::sleep(remaining)=>{},
            }
            if let Some(g) = weak.upgrade() {
                g.lock().unwrap().take();
            }
        });
        let mut session = Self {
            host,
            client,
            scope,
            operation,
            peer,
            direction,
            options,
            generation,
            grant,
            local,
            remote,
            links,
            selection: Default::default(),
            preview: Default::default(),
        };
        session.refresh()?;
        Ok(session)
    }
    pub fn refresh(&mut self) -> Result<(), String> {
        self.preview = plan(
            &self.local,
            &self.remote,
            &self.links,
            self.direction,
            self.options,
            &self.selection,
        )?;
        Ok(())
    }
    pub fn source(&self) -> &[Item] {
        match self.direction {
            Direction::Upload => &self.local.items,
            Direction::Download => &self.remote.items,
        }
    }
    pub fn available(&self) -> bool {
        self.valid() && self.grant.lock().unwrap().is_some()
    }
    fn valid(&self) -> bool {
        !self.scope.is_cancelled() && self.host.credentials.generation() == self.generation
    }
    pub async fn commit(mut self) -> Result<History, String> {
        let Grant { mut verified, key } = self
            .grant
            .lock()
            .unwrap()
            .take()
            .ok_or("同步授权已过期，请重新验证")?;
        if !self.valid() {
            return Err("同步授权已失效，请重新验证".into());
        }
        verified.check()?;
        let upload = self.direction == Direction::Upload;
        let id = self.operation.clone();
        let ids: Vec<_> = self
            .preview
            .changes
            .iter()
            .filter(|c| c.item.kind() == Kind::Credential)
            .map(|c| c.from.clone())
            .collect();
        let body = Preview {
            operation: id.clone(),
            upload: if upload {
                self.preview.changes.clone()
            } else {
                vec![]
            },
            download: if upload { vec![] } else { ids.clone() },
        };
        self.client
            .sync_preview(&body, &self.scope)
            .await
            .map_err(error)?;
        let pending = self.preview.pending(id.clone(), self.direction);
        let history = pending.history.clone();
        let parcels = if upload {
            let sealed = verified.seal(&id, &ids, &key)?;
            verified.peer(&self.peer).pending = Some(pending.clone());
            verified.save_book()?;
            sealed
        } else {
            Default::default()
        };
        if !self.valid() {
            return Err("同步授权已失效，请重新验证".into());
        }
        verified.check()?;
        let result = self
            .client
            .sync_commit(
                Commit {
                    operation: id.clone(),
                    parcels,
                },
                &self.scope,
            )
            .await;
        self.operation.clear();
        if upload {
            let receipt = match result {
                Ok(out) => out.receipt,
                Err(qterm_client::Error::Disconnected) => self
                    .client
                    .sync_result(&id, &self.scope)
                    .await
                    .map_err(|_| "提交结果待确认，下次验证时会核对同步记录")?
                    .ok_or("未确认提交，请重新预览")?,
                Err(err) => return Err(error(err)),
            };
            if receipt.operation != id {
                return Err("同步回执不匹配".into());
            }
            verified.peer(&self.peer).finish(pending, &receipt);
            verified
                .save_book()
                .map_err(|_| "服务端已提交，本机记录将在下次验证时核对")?;
        } else {
            let out = result.map_err(error)?;
            if out.receipt.operation != id {
                return Err("同步回执不匹配".into());
            }
            let active = self.host.forwarding.lock().await;
            if self
                .preview
                .changes
                .iter()
                .any(|c| c.item.kind() == Kind::Network && active.contains_key(&c.item.id))
            {
                return Err("请先停止正在运行的目标转发规则".into());
            }
            verified.apply(
                Patch {
                    operation: &id,
                    changes: &self.preview.changes,
                    parcels: out.parcels,
                    key: &key,
                    local: Some((&self.peer, pending)),
                },
                || self.valid(),
            )?;
        }
        Ok(history)
    }
}
