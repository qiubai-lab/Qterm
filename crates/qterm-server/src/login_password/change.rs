use super::store::{self, Credential};
use crate::{
    auth::{self, Identity},
    data_access::Permit,
    error::{ApiError, Result},
    state::ServerState,
};
use axum::{Extension, Json, extract::State, http::StatusCode};
use qterm_core::{
    domain::{auth::SecretText, credential::CredentialError},
    infrastructure::persistence::json_credential_vault::JsonCredentialVault,
    ports::credential_vault::CredentialVault,
};
use qterm_protocol::remote::{ChangeLoginPassword, valid_login_password};
use std::sync::Arc;

pub fn denied() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "passwordVerificationFailed",
        "当前连接密码或服务端主密码错误，或验证过于频繁，请稍后重试",
    )
}

pub async fn submit(
    State(state): State<Arc<ServerState>>,
    Extension(owner): Extension<Identity>,
    Json(input): Json<ChangeLoginPassword>,
) -> Result<Json<()>> {
    let mut old = zeroize::Zeroizing::new(input.old_password);
    let master = SecretText::new(input.master_password);
    let new = SecretText::new(input.new_password);
    if crate::config::public_origin(&state.config.origin, false).is_err() {
        return Err(ApiError::forbidden());
    }
    let permit = Permit::new(&state, &owner.0)?;
    if old.is_empty()
        || old.len() > 1024
        || master.expose().is_empty()
        || master.expose().len() > 1024
    {
        return Err(denied());
    }
    if !valid_login_password(new.expose())
        || new.expose() == old.as_str()
        || new.expose() == master.expose()
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "invalidNewPassword",
            "新连接密码须为单行 12–1024 字节，且与当前连接密码和主密码不同",
        ));
    }
    let mut current = state.config.password_hash.write().await;
    permit.check()?;
    if !auth::verify_password(&state, &current, std::mem::take(&mut old)).await? {
        return Err(denied());
    }
    let _gate = state.vault_gate.lock().await;
    permit.check()?;
    let status = state.vault.status()?;
    if !status.initialized || status.legacy {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "vaultNotInitialized",
            "请先在「凭证」中设置服务端主密码",
        ));
    }

    let path = state.config.data.join("data/secrets.vault");
    let hash = tokio::task::spawn_blocking(move || {
        // An isolated instance rechecks the supplied password even if the live
        // vault is unlocked. Its key is dropped immediately, without touching
        // the workbench's lock state, unlock deadline or sync authorization.
        JsonCredentialVault::new(path)
            .unlock(master)
            .map_err(|e| match e {
                CredentialError::InvalidMasterPassword => denied(),
                _ => ApiError::storage(),
            })?;
        super::hash(new.expose()).map_err(|_| ApiError::storage())
    })
    .await
    .map_err(|_| ApiError::storage())??;

    // No cancellation point between publishing the file, switching the
    // in-memory verifier and retiring grants made under the old password.
    permit.check()?;
    store::save(&state.config.data, Credential::Hash(hash.clone()))
        .map_err(|_| ApiError::storage())?;
    *current = hash;
    state.auth.access.password_changed();
    state.sync_grant.lock().unwrap().take();
    Ok(Json(()))
}
