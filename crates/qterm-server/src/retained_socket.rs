//! Attachments are disposable. Only an explicit close or server shutdown ends a process.
use crate::{
    auth::{Identity, check_origin},
    error::{ApiError, Result},
    retained_session::RetainedSession,
    socket_io::send,
    state::ServerState,
};
use axum::{
    Extension, Json,
    extract::{
        Path, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::HeaderMap,
    response::Response,
};
use qterm_protocol::remote::{IDLE_SECS, OUTPUT_WINDOW, TerminalPalette};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::broadcast;

pub fn lookup(state: &ServerState, key: &str) -> Option<Arc<RetainedSession>> {
    state
        .retained
        .lock()
        .unwrap()
        .values()
        .find(|s| s.runtime_key.as_deref() == Some(key))
        .cloned()
}
pub fn register(state: &ServerState, session: Arc<RetainedSession>) -> Result<()> {
    let mut registry = state.retained.lock().unwrap();
    if registry.len() >= 32 {
        session.stop();
        return Err(ApiError::new(
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            "sessionLimit",
            "后台会话已达 32 个，请关闭不用的终端",
        ));
    }
    let id = session.id();
    state
        .owners
        .lock()
        .unwrap()
        .insert(id.clone(), "single-user".into());
    registry.insert(id, session);
    state
        .catalog_changes
        .send_modify(|changes| changes.sessions += 1);
    Ok(())
}
pub fn inventory(state: &ServerState) -> Vec<Arc<RetainedSession>> {
    state.retained.lock().unwrap().values().cloned().collect()
}

pub fn describe(state: &ServerState, sessions: &[Arc<RetainedSession>]) -> Value {
    let mut rows: Vec<_> = sessions.iter().map(|s| s.metadata()).collect();
    let rules = state.network_running.lock().unwrap();
    for row in &mut rows {
        let running = row["sessionId"].as_str().and_then(|id| rules.get(id));
        row["ruleStates"] = running.map_or_else(|| json!({}), |v| json!(v));
    }
    Value::Array(rows)
}

pub async fn list(State(state): State<Arc<ServerState>>) -> Json<Value> {
    Json(describe(&state, &inventory(&state)))
}
pub async fn destroy(
    State(state): State<Arc<ServerState>>,
    Extension(owner): Extension<Identity>,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    state.authorize(&owner.0, &id)?;
    if let Some(session) = state.retained.lock().unwrap().remove(&id) {
        session.stop();
        state
            .catalog_changes
            .send_modify(|changes| changes.sessions += 1);
    }
    state.owners.lock().unwrap().remove(&id);
    state.network_running.lock().unwrap().remove(&id);
    Ok(Json(Value::Null))
}
fn resolve(
    state: &ServerState,
    owner: &str,
    version: u8,
    instance: &str,
    id: &str,
    key: Option<&str>,
) -> std::result::Result<Arc<RetainedSession>, (&'static str, &'static str)> {
    if version != qterm_protocol::remote::VERSION {
        return Err(("incompatible", "终端协议不兼容"));
    }
    if instance != state.instance_id {
        return Err(("instanceChanged", "服务器已重启，请重新登录"));
    }
    let Some(session) = state.retained.lock().unwrap().get(id).cloned() else {
        return Err(("sessionGone", "后台会话已结束，请显式重连"));
    };
    if state.authorize(owner, id).is_err() || session.runtime_key.as_deref() != key {
        return Err(("sessionMismatch", "后台会话与当前窗格不匹配"));
    }
    Ok(session)
}

pub async fn upgrade(
    State(state): State<Arc<ServerState>>,
    Extension(owner): Extension<Identity>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    check_origin(&headers, &state.config.origin)?;
    let Ok(permit) = state.sockets.clone().try_acquire_owned() else {
        use axum::{
            http::{StatusCode, header},
            response::IntoResponse,
        };
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, "1")],
            Json(json!({"code":"busy","message":"终端连接繁忙"})),
        )
            .into_response());
    };
    Ok(ws
        .max_message_size(64 * 1024)
        .on_upgrade(move |mut socket| async move {
            let _permit = permit;
            let Some(Ok(Message::Text(text))) =
                tokio::time::timeout(Duration::from_secs(10), socket.recv())
                    .await
                    .ok()
                    .flatten()
            else {
                return;
            };
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Attach {
                #[serde(flatten)]
                access: crate::access::Proof,
                version: u8,
                session_id: String,
                instance_id: String,
                runtime_key: Option<String>,
                palette: Option<TerminalPalette>,
            }
            let Ok(input) = serde_json::from_str::<Attach>(&text) else {
                return;
            };
            if state
                .auth
                .access
                .prove_owner(&owner.0, &input.access)
                .is_err()
            {
                return;
            }
            let result = resolve(
                &state,
                &owner.0,
                input.version,
                &input.instance_id,
                &input.session_id,
                input.runtime_key.as_deref(),
            );
            match result {
                Ok(session) => attach(socket, state, owner.0, session, input.palette).await,
                Err((code, message)) => {
                    let frame = json!({"type":"error","error":{"code":code,"message":message}});
                    let _ = send(&mut socket, Message::Text(frame.to_string().into())).await;
                    crate::socket_io::finish(&mut socket).await;
                }
            }
        }))
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum Control {
    Resize { columns: u32, rows: u32 },
    Palette { palette: TerminalPalette },
    AcceptHostKey,
    RejectHostKey,
    Close,
    Ack { bytes: usize },
}
pub async fn attach(
    mut socket: WebSocket,
    state: Arc<ServerState>,
    owner: String,
    session: Arc<RetainedSession>,
    palette: Option<TerminalPalette>,
) {
    let Ok(permit) = crate::data_access::Permit::new(&state, &owner) else {
        return;
    };
    let prepared = {
        let session = session.clone();
        tokio::task::spawn_blocking(move || session.attach(palette)).await
    };
    let Ok(Ok((client, ready, snapshot, mut output))) = prepared else {
        let _ = send_data(
            &permit,
            &mut socket,
            Message::Text(
                json!({"type":"error","error":{"message":"无法恢复终端画面，后台任务仍在运行"}})
                    .to_string()
                    .into(),
            ),
        )
        .await;
        return;
    };
    let id = session.id();
    if send_data(
        &permit,
        &mut socket,
        Message::Text(ready.to_string().into()),
    )
    .await
    .is_err()
    {
        session.detach(client);
        return;
    }
    let mut outstanding = 0usize;
    // Snapshot consumption uses the same bounded credit as live output.
    let mut initial = snapshot.chunks(16384);
    let mut snapshot_done = false;
    let mut last_seen = Instant::now();
    let mut heartbeat = crate::socket_io::heartbeat();
    let mut access_changes = state.auth.access.subscribe();
    let mut viewer_changes = session.viewer_changes();
    loop {
        if permit.check().is_err() || !session.writable(client) {
            break;
        }
        if !snapshot_done && outstanding < OUTPUT_WINDOW {
            if let Some(chunk) = initial.next() {
                if send_data(&permit, &mut socket, Message::Binary(chunk.to_vec().into()))
                    .await
                    .is_err()
                {
                    break;
                }
                outstanding += chunk.len();
                continue;
            }
            snapshot_done = true;
            if send_data(
                &permit,
                &mut socket,
                Message::Text(json!({"type":"restored"}).to_string().into()),
            )
            .await
            .is_err()
            {
                break;
            }
            // Restore current connection/host-key state after its screen.
            let _ = send_data(
                &permit,
                &mut socket,
                Message::Text(
                    json!({"type":"event","event":{"type":"stateChanged","state":ready["status"]}})
                        .to_string()
                        .into(),
                ),
            )
            .await;
            for event in [ready.get("event"), ready.get("failure")]
                .into_iter()
                .flatten()
                .filter(|v| !v.is_null())
            {
                let _ = send_data(
                    &permit,
                    &mut socket,
                    Message::Text(json!({"type":"event","event":event}).to_string().into()),
                )
                .await;
            }
        }
        tokio::select! {
            _=viewer_changes.changed()=>break,
            _=access_changes.changed()=>{},
            _=heartbeat.tick()=>{
                if !state.auth.valid(&owner)||last_seen.elapsed()>Duration::from_secs(IDLE_SECS)||state.authorize(&owner,&id).is_err(){break;}
                if send_data(&permit, &mut socket,Message::Ping(Vec::new().into())).await.is_err(){break;}
            }
            next=output.recv(),if snapshot_done && outstanding<OUTPUT_WINDOW=>{
                match next{
                    Ok(message)=>{if permit.check().is_err(){break;}
                        if let Message::Binary(bytes)=&message{outstanding+=bytes.len();}
                        if send_data(&permit, &mut socket,message).await.is_err(){break;}}
                    Err(broadcast::error::RecvError::Lagged(_))=>{
                        let _=send_data(&permit, &mut socket,Message::Text(json!({"type":"resync"}).to_string().into())).await;break;
                    }
                    Err(_)=>break,
                }
            }
            input=socket.recv()=>{
                if permit.check().is_err(){break;}
                last_seen=Instant::now();
                let result=match input{
                    Some(Ok(Message::Binary(bytes))) if !bytes.is_empty() && session.writable(client)=>session.control.write(&id,bytes.to_vec()).await,
                    Some(Ok(Message::Text(text)))=>match serde_json::from_str::<Control>(&text){
                        Ok(Control::Ack{bytes}) if bytes>0 && bytes<=outstanding=>{outstanding-=bytes;Ok(())},
                        Ok(Control::Close) if session.writable(client)=>{session.stop();state.retained.lock().unwrap().remove(&id);state.owners.lock().unwrap().remove(&id);state.catalog_changes.send_modify(|changes|changes.sessions+=1);break;},
                        Ok(Control::Palette{palette}) if snapshot_done && session.writable(client)=>{
                            let session = session.clone();
                            tokio::task::spawn_blocking(move || session.set_palette(client, palette))
                                .await.unwrap_or_else(|_| Err(ApiError::invalid()))
                        }
                        Ok(Control::Resize{columns,rows}) if session.writable(client)=>session.resize(columns,rows),
                        Ok(Control::AcceptHostKey) if session.writable(client)=>session.control.host_key(&id,true),
                        Ok(Control::RejectHostKey) if session.writable(client)=>session.control.host_key(&id,false),
                        _=>Err(ApiError::invalid()),
                    },
                    Some(Ok(Message::Pong(_)))=>Ok(()),Some(Ok(Message::Ping(bytes)))=>send_data(&permit, &mut socket,Message::Pong(bytes)).await,
                    _=>break,
                };
                if result.is_err(){break;}
            }
        }
    }
    session.detach(client);
    crate::socket_io::finish(&mut socket).await;
}

async fn send_data(
    permit: &crate::data_access::Permit,
    socket: &mut WebSocket,
    message: Message,
) -> Result<()> {
    permit.run(send(socket, message)).await
}
