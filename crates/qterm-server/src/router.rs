use crate::{auth, catalog, files, socket, state::ServerState, transfers, vault};
use axum::{
    Json, Router,
    extract::DefaultBodyLimit,
    http::{HeaderValue, header},
    middleware,
    routing::{get, post},
};
use std::sync::Arc;
use tower_http::set_header::SetResponseHeaderLayer;

pub fn router(state: Arc<ServerState>) -> Router {
    let protected=Router::new()
        .route("/access-log", get(crate::access_log::transport::list))
        .route("/network/rules",get(crate::network::list).post(crate::network::create))
        .route("/network/rules/{id}",axum::routing::put(crate::network::update).delete(crate::network::delete))
        .route("/network/start",post(crate::network::start))
        .route("/network/stop",post(crate::network::stop))
        .route(qterm_protocol::events::ENDPOINT,get(crate::events_socket::upgrade))
        .route("/git/observations/snapshot",post(crate::events_socket::snapshot))
        .route("/git/available",get(crate::git::available))
        .route("/git/snapshot",post(crate::git::git_snapshot))
        .route("/git/initialize",post(crate::git::git_initialize))
        .route("/git/stage",post(crate::git::git_stage))
        .route("/git/initialize_submodule",post(crate::git::git_initialize_submodule))
        .route("/git/checkout_submodule",post(crate::git::git_checkout_submodule))
        .route("/git/stage_all",post(crate::git::git_stage_all))
        .route("/git/unstage",post(crate::git::git_unstage))
        .route("/git/unstage_all",post(crate::git::git_unstage_all))
        .route("/git/discard",post(crate::git::git_discard))
        .route("/git/commit",post(crate::git::git_commit))
        .route("/git/commit_files",post(crate::git::git_commit_files))
        .route("/git/commit_file_diff",post(crate::git::git_commit_file_diff))
        .route("/git/conflict_detail",post(crate::git::git_conflict_detail))
        .route("/git/change_diff",post(crate::git::git_change_diff))
        .route("/git/resolve_conflict",post(crate::git::git_resolve_conflict))
        .route("/git/create_branch",post(crate::git::git_create_branch))
        .route("/git/create_branch_from",post(crate::git::git_create_branch_from))
        .route("/git/create_branch_from_commit",post(crate::git::git_create_branch_from_commit))
        .route("/git/rename_branch",post(crate::git::git_rename_branch))
        .route("/git/delete_branch",post(crate::git::git_delete_branch))
        .route("/git/switch_branch",post(crate::git::git_switch_branch))
        .route("/git/fetch",post(crate::git::git_fetch))
        .route("/git/pull",post(crate::git::git_pull))
        .route("/git/push",post(crate::git::git_push))
        .route("/git/track_remote_branch",post(crate::git::git_track_remote_branch))
        .route("/git/merge_branch",post(crate::git::git_merge_branch))
        .route("/git/continue_merge",post(crate::git::git_continue_merge))
        .route("/git/abort_merge",post(crate::git::git_abort_merge))
        .route("/git/remote_execute",post(crate::git_remote::git_remote_execute))
        .route("/git/remote_commit_files",post(crate::git_remote::git_remote_commit_files))
        .route("/git/remote_commit_file_diff",post(crate::git_remote::git_remote_commit_file_diff))
        .route("/git/remote_conflict_detail",post(crate::git_remote::git_remote_conflict_detail))
        .route("/git/remote_change_diff",post(crate::git_remote::git_remote_change_diff))
        .route("/git/remote_resolve_conflict",post(crate::git_remote::git_remote_resolve_conflict))
        .route("/git/remote_list_directory",post(crate::git_remote::git_remote_list_directory))
        .route("/auth",get(||async{Json(serde_json::json!({"authenticated":true,"runtime":qterm_protocol::remote::RUNTIME,"protocolVersion":qterm_protocol::remote::VERSION,"version":env!("CARGO_PKG_VERSION")}))}))
        .route("/logout",post(auth::logout))
        .route("/access",get(crate::access_socket::upgrade))
        .route("/host-keys/forget",post(catalog::forget_host_key))
        .route("/profiles",get(catalog::profiles).post(catalog::create_profile))
        .route("/profiles/{id}",axum::routing::put(catalog::update_profile).delete(catalog::delete_profile))
        .route("/profiles/{id}/requirements",get(catalog::requirements))
        .route("/profiles/candidates",post(catalog::candidates))
        .route("/groups",get(catalog::groups).post(catalog::create_group))
        .route("/groups/{id}",axum::routing::put(catalog::update_group).delete(catalog::delete_group))
        .route("/bootstrap",get(catalog::bootstrap))
        .route(qterm_protocol::remote::PASSWORD, axum::routing::put(crate::login_password::change::submit).layer(DefaultBodyLimit::max(24*1024)))
        .route(qterm_protocol::configuration_sync::AUTHORIZE,post(crate::configuration_sync::authorize).layer(DefaultBodyLimit::max(16*1024)))
        .route(qterm_protocol::configuration_sync::PREVIEW,post(crate::configuration_sync::preview).layer(DefaultBodyLimit::max(qterm_protocol::configuration_sync::MAX_BODY)))
        .route(qterm_protocol::configuration_sync::COMMIT,post(crate::configuration_sync::commit).layer(DefaultBodyLimit::max(qterm_protocol::configuration_sync::MAX_BODY)))
        .route(qterm_protocol::configuration_sync::CANCEL,post(crate::configuration_sync::cancel))
        .route(qterm_protocol::configuration_sync::RESULT,post(crate::configuration_sync::result))
        .route("/workspace",get(catalog::load_workspace).put(catalog::save_workspace))
        .route("/runtime/panes/{key}",get(crate::workspace_runtime::pane).put(crate::workspace_runtime::save_pane).layer(DefaultBodyLimit::max(qterm_protocol::drafts::MAX_BODY)))
        .route("/runtime/sessions",get(crate::retained_socket::list))
        .route("/runtime/sessions/{id}",axum::routing::delete(crate::retained_socket::destroy))
        .route("/runtime/attach",get(crate::retained_socket::upgrade))
        .route("/sessions",get(socket::upgrade))
        .route("/local/sessions",get(crate::local_socket::upgrade))
        .route("/local/capabilities",get(crate::local_socket::capabilities))
        .route("/local/files/roots",get(crate::local_files::roots))
        .route("/local/files/list",post(crate::local_files::list))
        .route("/local/files/read",post(crate::local_files::read))
        .route("/local/files/binary",post(crate::local_files::binary))
        .route("/local/files/write",post(crate::local_files::write))
        .route("/local/files/create",post(crate::local_files::create))
        .route("/local/files/copy",post(crate::local_files::copy))
        .route("/local/files/rename",post(crate::local_files::rename))
        .route("/local/files/delete",post(crate::local_files::delete))
        .route("/settings",get(crate::settings::get))
        .route("/settings/security",axum::routing::put(crate::settings::security))
        .route("/settings/terminal",axum::routing::put(crate::settings::terminal))
        .route("/vault",get(vault::status))
        .route("/terminal-lock",get(crate::terminal_lock::status))
        .route("/terminal-lock/lock",post(crate::terminal_lock::lock))
        .route("/terminal-lock/unlock",post(crate::terminal_lock::unlock))
        .route("/vault/recovery",post(vault::prepare_recovery))
        .route("/vault/recovery/{id}",get(vault::download_recovery))
        .route("/vault/initialize",post(vault::initialize))
        .route("/vault/unlock",post(vault::unlock))
        .route("/vault/lock",post(vault::lock))
        .route("/credentials",get(vault::list).post(vault::create_password))
        .route("/credentials/drafts/generate",post(crate::credential_management::generate))
        .route("/credentials/drafts/import",post(crate::credential_management::import))
        .route("/credentials/drafts/{id}",post(crate::credential_management::commit).delete(crate::credential_management::cancel))
        .route("/credentials/{id}/password",post(crate::credential_management::reveal))
        .route("/vault/password",axum::routing::put(crate::credential_management::change))
        .route("/vault/clear",post(crate::credential_management::clear))
        .route("/vault/reset/prepare",post(vault::prepare_reset))
        .route("/vault/reset",post(vault::reset).delete(vault::cancel_reset))
        .route("/credentials/generate",post(vault::generate))
        .route("/credentials/{id}",axum::routing::put(vault::rename).delete(vault::delete))
        .route("/credentials/{id}/public-key",get(vault::public_key))
        .route("/files/list",post(files::list)).route("/files/read",post(files::read))
        .route("/files/binary",post(files::binary)).route("/files/write",post(files::write))
        .route("/files/create",post(files::create)).route("/files/copy",post(files::copy))
        .route("/files/rename",post(files::rename)).route("/files/delete",post(files::delete))
        .route("/transfers/upload",post(transfers::upload).layer(DefaultBodyLimit::disable()))
        .route("/transfers/download",post(transfers::prepare_download))
        .route("/transfers/{id}/progress",get(crate::transfer_lifecycle::progress))
        .route("/terminal/clipboard",post(crate::terminal_clipboard::upload).layer(DefaultBodyLimit::max(transfers::MAX_TRANSFER_BYTES as usize+1024*1024)))
        .route("/transfers/{id}/cancel",post(crate::transfer_lifecycle::cancel))
        .route("/downloads/{id}",get(transfers::download))
        .route_layer(middleware::from_fn_with_state(state.clone(),crate::verification::serve))
        .route_layer(middleware::from_fn_with_state(state.clone(),auth::guard));
    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .nest(
            qterm_protocol::remote::API,
            protected
                .route(
                    "/login",
                    post(auth::login).layer(middleware::from_fn_with_state(
                        state.clone(),
                        crate::verification::serve,
                    )),
                )
                .route(
                    qterm_protocol::device::CHALLENGE,
                    post(crate::access::device::challenge).layer(DefaultBodyLimit::max(1024)),
                )
                .route(
                    qterm_protocol::device::LOGIN,
                    post(crate::access::device::login)
                        .layer(DefaultBodyLimit::max(1024))
                        .layer(middleware::from_fn_with_state(
                            state.clone(),
                            crate::verification::serve,
                        )),
                )
                .route("/access/resume", post(crate::access_transport::resume))
                .route("/access/takeover", post(crate::access_transport::takeover)),
        )
        .layer(DefaultBodyLimit::max(4 * 1024 * 1024))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
            ),
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            crate::access_log::transport::observe,
        ))
        .with_state(state)
}
