//! A single five-minute grant per active owner. No login, trust renewal or
//! application vault unlock occurs during reauthentication.
use crate::{
    auth::{self, Identity},
    error::{ApiError, Result},
    state::ServerState,
};
use axum::{Extension, Json, extract::State, http::StatusCode};
use qterm_core::{
    domain::{
        auth::SecretText,
        configuration_sync::{Direction, Kind, Receipt},
    },
    infrastructure::persistence::{
        configuration_sync::{self as store, Patch, Verified},
        json_credential_vault::sync::TransferKey,
    },
};
use qterm_protocol::configuration_sync::*;
use std::sync::Arc;

pub struct Grant {
    owner: String,
    operation: String,
    direction: Direction,
    verified: Verified,
    key: TransferKey,
    preview: Option<Preview>,
    access: tokio::sync::watch::Receiver<u64>,
    vault: tokio::sync::watch::Receiver<Option<crate::vault_events::Status>>,
}
fn conflict(message: &str) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, "syncConflict", message)
}
fn expired() -> ApiError {
    conflict("同步授权已失效，请重新验证")
}
fn denied() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "syncVerificationFailed",
        "服务端验证失败",
    )
}
impl Grant {
    fn valid(&self, state: &ServerState, owner: &str, operation: &str) -> bool {
        self.owner == owner
            && self.operation == operation
            && !self.access.has_changed().unwrap_or(true)
            && !self.vault.has_changed().unwrap_or(true)
            && matches!(state.auth.access.terminal_locked(owner), Ok(false))
    }
}
pub async fn authorize(
    State(state): State<Arc<ServerState>>,
    Extension(owner): Extension<Identity>,
    Json(input): Json<Authorize>,
) -> Result<Json<Authorized>> {
    let Authorize {
        direction,
        options,
        password,
        master,
        key,
    } = input;
    let master = SecretText::new(master);
    if crate::config::public_origin(&state.config.origin, false).is_err() {
        return Err(ApiError::forbidden());
    }
    let access = state.auth.access.subscribe();
    let vault = state.vault.subscribe();
    let hash = state.config.password_hash.read().await;
    if master.expose().is_empty()
        || master.expose().len() > 1024
        || password.is_empty()
        || !auth::verify_password(&state, &hash, password).await?
    {
        return Err(denied());
    }
    let _gate = state.vault_gate.lock().await;
    if !state.vault.status()?.initialized {
        return Err(conflict("请先设置服务端主密码"));
    }
    let root = state.config.data.clone();
    let (verified, manifest) = tokio::task::spawn_blocking(move || {
        let verified = Verified::open(&root, master, options).map_err(|_| denied())?;
        let manifest = verified.manifest().map_err(conflict)?;
        Ok::<_, ApiError>((verified, manifest))
    })
    .await
    .map_err(|_| ApiError::storage())??;
    let remaining = verified.remaining();
    let operation = uuid::Uuid::new_v4().to_string();
    let grant = Grant {
        owner: owner.0.clone(),
        operation: operation.clone(),
        direction,
        verified,
        key,
        preview: None,
        access,
        vault,
    };
    if !grant.valid(&state, &owner.0, &operation) {
        return Err(expired());
    }
    let mut changes = grant.access.clone();
    let mut vault_changes = grant.vault.clone();
    *state.sync_grant.lock().unwrap() = Some(grant);
    let weak = Arc::downgrade(&state);
    let id = operation.clone();
    tokio::spawn(async move {
        tokio::select! {
            _=tokio::time::sleep(remaining)=>{},
            _=changes.changed()=>{},
            _=vault_changes.changed()=>{},
        }
        if let Some(state) = weak.upgrade() {
            clear(&state, &id);
        }
    });
    Ok(Json(Authorized {
        operation,
        manifest,
    }))
}
fn clear(state: &ServerState, id: &str) {
    let mut slot = state.sync_grant.lock().unwrap();
    if slot.as_ref().is_some_and(|g| g.operation == id) {
        slot.take();
    }
}
pub async fn cancel(State(state): State<Arc<ServerState>>, Json(ticket): Json<Ticket>) -> Json<()> {
    clear(&state, &ticket.operation);
    Json(())
}
pub async fn preview(
    State(state): State<Arc<ServerState>>,
    Extension(owner): Extension<Identity>,
    Json(input): Json<Preview>,
) -> Result<Json<()>> {
    let mut slot = state.sync_grant.lock().unwrap();
    let grant = slot
        .as_mut()
        .filter(|g| g.valid(&state, &owner.0, &input.operation) && g.preview.is_none())
        .ok_or_else(expired)?;
    if (grant.direction == Direction::Upload && !input.download.is_empty())
        || (grant.direction == Direction::Download && !input.upload.is_empty())
    {
        return Err(ApiError::invalid());
    }
    grant.verified.check().map_err(conflict)?;
    grant.preview = Some(input);
    Ok(Json(()))
}
pub async fn commit(
    State(state): State<Arc<ServerState>>,
    Extension(owner): Extension<Identity>,
    Json(input): Json<Commit>,
) -> Result<Json<Applied>> {
    let _vault = state.vault_gate.lock().await;
    let _network = state.network_gate.lock().await;
    let mut grant = {
        let mut slot = state.sync_grant.lock().unwrap();
        if !slot
            .as_ref()
            .is_some_and(|g| g.valid(&state, &owner.0, &input.operation))
        {
            return Err(expired());
        }
        slot.take().unwrap()
    };
    let preview = grant.preview.take().ok_or_else(expired)?;
    let operation = input.operation;
    match grant.direction {
        Direction::Download => {
            if !input.parcels.is_empty() {
                return Err(ApiError::invalid());
            }
            let parcels = grant
                .verified
                .seal(&operation, &preview.download, &grant.key)
                .map_err(conflict)?;
            Ok(Json(Applied {
                receipt: Receipt {
                    operation,
                    credentials: Default::default(),
                },
                parcels,
            }))
        }
        Direction::Upload => {
            for c in &preview.upload {
                if c.item.kind() == Kind::Network {
                    crate::network::editable(&state, &c.item.id)?;
                }
            }
            let changes = preview.upload;
            let receipt = grant
                .verified
                .apply(
                    Patch {
                        operation: &operation,
                        changes: &changes,
                        parcels: input.parcels,
                        key: &grant.key,
                        local: None,
                    },
                    || {
                        matches!(state.auth.access.terminal_locked(&owner.0), Ok(false))
                            && !grant.access.has_changed().unwrap_or(true)
                            && !grant.vault.has_changed().unwrap_or(true)
                    },
                )
                .map_err(conflict)?;
            if !changes.is_empty() {
                state.catalog_changes.send_modify(|counter| {
                    counter.profiles += 1;
                    if changes.iter().any(|c| c.item.kind() == Kind::Credential) {
                        counter.credentials += 1;
                    }
                    if changes.iter().any(|c| c.item.kind() == Kind::Network) {
                        counter.network += 1;
                    }
                });
            }
            Ok(Json(Applied {
                receipt,
                parcels: Default::default(),
            }))
        }
    }
}
pub async fn result(
    State(state): State<Arc<ServerState>>,
    Json(ticket): Json<Ticket>,
) -> Result<Json<Option<Receipt>>> {
    let _gate = state.vault_gate.lock().await;
    Ok(Json(
        store::receipt(&state.config.data, &ticket.operation).map_err(conflict)?,
    ))
}
