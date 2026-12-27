//! Authoritative workspace snapshot and bounded editor drafts; process state never goes to disk.
use crate::{
    auth::Identity,
    error::{ApiError, Result},
    state::ServerState,
};
use axum::{
    Extension, Json,
    extract::{Path, State},
};
use qterm_core::domain::files::MAX_TEXT_FILE_BYTES;
use qterm_protocol::{
    drafts::{MAX_METADATA, Write},
    workspaces::WorkspaceDocumentDto,
};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};
#[derive(Default)]
pub struct Runtime {
    pub document: Option<WorkspaceDocumentDto>,
    pub panes: HashMap<String, Pane>,
}

#[derive(Clone, Default, serde::Serialize)]
pub struct Pane {
    revision: u64,
    value: Value,
    #[serde(skip)]
    bytes: usize,
}

fn limit() -> ApiError {
    ApiError::new(
        axum::http::StatusCode::PAYLOAD_TOO_LARGE,
        "draftLimit",
        "文件草稿过大或服务端草稿内存已达上限，请保存或关闭文件",
    )
}

fn draft_size(value: &Value) -> Result<usize> {
    if value.is_null() {
        return Ok(0);
    }
    let mut metadata = HashMap::new();
    let mut size = 0;
    for (key, field) in value.as_object().ok_or_else(ApiError::invalid)? {
        if matches!(key.as_str(), "content" | "original") {
            let len = field.as_str().ok_or_else(ApiError::invalid)?.len();
            if len as u64 > MAX_TEXT_FILE_BYTES {
                return Err(limit());
            }
            size += len;
        } else {
            metadata.insert(key, field);
        }
    }
    let bytes = serde_json::to_vec(&metadata)
        .map_err(|_| ApiError::invalid())?
        .len();
    if bytes > MAX_METADATA {
        return Err(limit());
    }
    Ok(size + bytes)
}

pub fn default_document() -> WorkspaceDocumentDto {
    let id = uuid::Uuid::new_v4().to_string();
    let block = uuid::Uuid::new_v4().to_string();
    serde_json::from_value(json!({"schemaVersion":10,"activeWorkspaceId":id,"recentProfileIds":[],"recentGitRepositories":[],"workspaces":[{"id":id,"name":"工作区-1","activeBlockId":block,"layout":{"type":"terminal","blockId":block,"profileId":null,"restoreDirectory":null}}]})).unwrap()
}
pub async fn pane(State(state): State<Arc<ServerState>>, Path(key): Path<String>) -> Json<Pane> {
    Json(
        state
            .workspace_runtime
            .lock()
            .unwrap()
            .panes
            .get(&key)
            .cloned()
            .unwrap_or_default(),
    )
}
pub async fn save_pane(
    State(state): State<Arc<ServerState>>,
    Extension(owner): Extension<Identity>,
    Path(key): Path<String>,
    Json(input): Json<Write>,
) -> Result<Json<Value>> {
    let _gate = state.vault_gate.lock().await;
    if !state.auth.valid(&owner.0) {
        return Err(ApiError::unauthorized());
    }
    if key.len() > 200 {
        return Err(ApiError::invalid());
    }
    let mut runtime = state.workspace_runtime.lock().unwrap();
    let base = runtime.panes.get(&key);
    let current = base.map_or(0, |p| p.revision);
    if input.revision() != current {
        return Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            "draftConflict",
            "文件草稿已在另一处更新，请重新读取",
        ));
    }
    let value = input
        .apply(base.map(|p| &p.value))
        .ok_or_else(ApiError::invalid)?;
    let bytes = draft_size(&value)?;
    let other: usize = runtime
        .panes
        .iter()
        .filter(|(k, _)| *k != &key)
        .map(|(_, p)| p.bytes)
        .sum();
    if other + bytes > 16 * 1024 * 1024 || (base.is_none() && runtime.panes.len() >= 64) {
        return Err(limit());
    }
    let revision = current + 1;
    runtime.panes.insert(
        key,
        Pane {
            revision,
            value,
            bytes,
        },
    );
    Ok(Json(json!({"revision":revision})))
}

#[cfg(test)]
mod tests {
    use crate::tests::{call, fixture};
    use axum::http::StatusCode;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn workspace_identity_survives_reload_and_rejects_stale_layouts() {
        let (_dir, state, token) = fixture();
        let path = "/api/v2/workspace";
        let (status, first) = call(state.clone(), &token, "GET", path, Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert!(first["document"]["activeWorkspaceId"].is_string());
        let (_, second) = call(state.clone(), &token, "GET", path, Value::Null).await;
        assert_eq!(first, second);
        let (_, unchanged) = call(state.clone(), &token, "PUT", path, first.clone()).await;
        assert_eq!(unchanged["revision"], first["revision"]);
        let mut first = first;
        first["document"]["workspaces"][0]["name"] = json!("renamed workspace");
        assert_eq!(
            call(state.clone(), &token, "PUT", path, first.clone())
                .await
                .0,
            StatusCode::OK
        );
        assert_eq!(
            call(state.clone(), &token, "PUT", path, first).await.0,
            StatusCode::CONFLICT
        );
    }

    #[tokio::test]
    async fn drafts_survive_relogin_are_private_and_cannot_overwrite_newer_edits() {
        let (_dir, state, token) = fixture();
        let path = "/api/v2/runtime/panes/block:local";
        let draft =
            json!({"revision":0,"value":{"content":"unsaved text","entry":{"path":"/notes"}}});
        assert_eq!(
            call(state.clone(), "wrong", "GET", path, Value::Null)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(state.clone(), &token, "PUT", path, draft.clone())
                .await
                .0,
            StatusCode::OK
        );
        assert_eq!(
            call(state.clone(), &token, "PUT", path, draft).await.0,
            StatusCode::CONFLICT
        );
        assert_eq!(
            call(state.clone(), &token, "POST", "/api/v2/logout", Value::Null)
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        let token = state.auth.issue().unwrap();
        let (_, saved) = call(state.clone(), &token, "GET", path, Value::Null).await;
        assert_eq!(saved["value"]["content"], "unsaved text");
        assert_eq!(saved["revision"], 1);
        assert_eq!(
            call(
                state.clone(),
                &token,
                "PUT",
                path,
                json!({"revision":1,"value":null})
            )
            .await
            .0,
            StatusCode::OK
        );
        let (_, cleared) = call(state.clone(), &token, "GET", path, Value::Null).await;
        assert_eq!(cleared, json!({"revision":2,"value":null}));
    }

    #[tokio::test]
    async fn splice_is_atomic_and_checked_against_the_acknowledged_revision() {
        let (_dir, state, token) = fixture();
        let path = "/api/v2/runtime/panes/notes:local";
        let full = json!({"revision":0,"value":{"content":"中x","original":null}});
        assert_eq!(
            call(state.clone(), &token, "PUT", path, full).await.0,
            StatusCode::OK
        );
        let edit = |offset| json!({"revision":1,"edit":{"offset":offset,"remove":1,"insert":"😀"}});
        assert_eq!(
            call(state.clone(), &token, "PUT", path, edit(1)).await.0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            call(state.clone(), &token, "PUT", path, edit(3)).await.1["revision"],
            2
        );
        assert_eq!(
            call(state.clone(), &token, "PUT", path, edit(3)).await.0,
            StatusCode::CONFLICT
        );
        let saved = call(state, &token, "GET", path, Value::Null).await.1;
        assert_eq!(
            saved,
            json!({"revision":2,"value":{"content":"中😀","original":"中x"}})
        );
    }

    #[tokio::test]
    async fn escaped_text_at_limit_fits_but_oversize_edits_do_not_advance_revision() {
        let (_dir, state, token) = fixture();
        let path = "/api/v2/runtime/panes/big:local";
        let size = super::MAX_TEXT_FILE_BYTES as usize;
        let full = json!({"revision":0,"value":{"content":"\n".repeat(size),"original":"\"".repeat(size)}});
        assert_eq!(
            call(state.clone(), &token, "PUT", path, full).await.0,
            StatusCode::OK
        );
        for write in [
            json!({"revision":1,"edit":{"offset":0,"remove":0,"insert":"x"}}),
            json!({"revision":1,"value":{"content":"x","original":"x".repeat(size+1)}}),
            json!({"revision":1,"value":{"content":"x","extra":"x".repeat(super::MAX_METADATA)}}),
        ] {
            assert_eq!(
                call(state.clone(), &token, "PUT", path, write).await.0,
                StatusCode::PAYLOAD_TOO_LARGE
            );
        }
        let edit = json!({"revision":1,"edit":{"offset":0,"remove":1,"insert":"x"}});
        assert_eq!(
            call(state, &token, "PUT", path, edit).await.1["revision"],
            2
        );
    }
}
