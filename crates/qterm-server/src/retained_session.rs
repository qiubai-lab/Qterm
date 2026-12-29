use crate::{
    error::{ApiError, Result},
    screen_worker::ScreenWorker,
    socket_io::SessionControl,
};
use axum::extract::ws::Message;
use base64::{Engine, engine::general_purpose::STANDARD};
use qterm_core::domain::session::TerminalSize;
use qterm_protocol::remote::TerminalPalette;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, watch};

pub struct RetainedSession {
    pub runtime_key: Option<String>,
    pub kind: String,
    pub profile_id: Option<String>,
    pub screen_id: String,
    worker: Arc<ScreenWorker>,
    pub control: SessionControl,
    inner: Mutex<Inner>,
    pub output: broadcast::Sender<Message>,
    viewer: watch::Sender<Option<u64>>,
}
struct Inner {
    id: String,
    cwd: Option<String>,
    columns: u32,
    rows: u32,
    status: String,
    event: Option<Value>,
    failure: Option<Value>,
    next_client: u64,
    replies: Vec<Vec<u8>>,
}
impl RetainedSession {
    pub fn new(
        worker: Arc<ScreenWorker>,
        control: SessionControl,
        runtime_key: Option<String>,
        kind: &str,
        profile_id: Option<String>,
        size: TerminalSize,
        palette: Option<TerminalPalette>,
    ) -> Result<Arc<Self>> {
        let TerminalSize { columns, rows } = size;
        if runtime_key.as_ref().is_some_and(|s| {
            s.is_empty() || s.len() > 128 || s.chars().any(|c| c.is_control() || c.is_whitespace())
        }) || columns == 0
            || rows == 0
            || columns > 500
            || rows > 300
        {
            return Err(ApiError::invalid());
        }
        let screen_id = uuid::Uuid::new_v4().to_string();
        if matches!(kind, "terminal" | "local") {
            let windows_pty = (kind == "local")
                .then(|| {
                    qterm_core::infrastructure::local::pty::terminal_capabilities().windows_pty
                })
                .flatten()
                .map(|pty| json!({"backend":pty.backend,"buildNumber":pty.build_number}));
            // The first shell prompt can query colors before a viewer attaches.
            crate::screen_worker::create(&worker, &screen_id, size, windows_pty, palette)?;
        }
        let (output, _) = broadcast::channel(128);
        Ok(Arc::new(Self {
            runtime_key,
            kind: kind.into(),
            profile_id,
            screen_id,
            worker,
            control,
            output,
            viewer: watch::channel(None).0,
            inner: Mutex::new(Inner {
                id: String::new(),
                cwd: None,
                columns,
                rows,
                status: "connecting".into(),
                event: None,
                failure: None,
                next_client: 0,
                replies: Vec::new(),
            }),
        }))
    }
    pub fn ready(&self, id: String, cwd: Option<String>) {
        let mut inner = self.inner.lock().unwrap();
        inner.id = id;
        if inner.cwd.is_none() {
            inner.cwd = cwd;
        }
        for reply in std::mem::take(&mut inner.replies) {
            let _ = self.control.write_now(&inner.id, reply);
        }
    }
    pub fn id(&self) -> String {
        self.inner.lock().unwrap().id.clone()
    }
    pub fn metadata(&self) -> Value {
        let s = self.inner.lock().unwrap();
        json!({"sessionId":s.id,"runtimeKey":self.runtime_key,"kind":self.kind,"profileId":self.profile_id,"cwd":s.cwd,"status":s.status,"columns":s.columns,"rows":s.rows})
    }
    pub fn bytes(self: &Arc<Self>) -> Arc<dyn Fn(Vec<u8>) + Send + Sync> {
        let session = Arc::downgrade(self);
        Arc::new(move |data| {
            if let Some(session) = session.upgrade() {
                session.process(data);
            }
        })
    }
    fn process(&self, data: Vec<u8>) {
        let mut state = self.inner.lock().unwrap();
        if matches!(self.kind.as_str(), "terminal" | "local") {
            match self
                .worker
                .call(json!({"op":"write","id":self.screen_id,"data":STANDARD.encode(&data)}))
            {
                Ok(result) => {
                    if state
                        .failure
                        .as_ref()
                        .is_some_and(|failure| failure["code"] == "screenUnavailable")
                    {
                        state.failure = None;
                    }
                    if let Some(cwd) = result["cwd"].as_str() {
                        state.cwd = Some(cwd.into());
                    }
                    self.deliver_replies(&mut state, &result);
                }
                Err(error) => {
                    state.failure = Some(
                        json!({"type":"failed","code":error.code,"message":error.message,"node":null,"stage":null}),
                    );
                }
            }
        }
        for chunk in data.chunks(16384) {
            let _ = self.output.send(Message::Binary(chunk.to_vec().into()));
        }
    }
    pub fn events(self: &Arc<Self>) -> Arc<dyn Fn(Value) + Send + Sync> {
        let session = Arc::downgrade(self);
        Arc::new(move |event| {
            if let Some(session) = session.upgrade() {
                let mut inner = session.inner.lock().unwrap();
                if let Some(status) = event["state"].as_str() {
                    inner.status = status.into();
                    if status == "connected" {
                        inner.event = None;
                        inner.failure = None;
                    }
                }
                match event["type"].as_str() {
                    Some("hostKeyConfirmationRequired" | "routeProgress") => {
                        inner.event = Some(event.clone())
                    }
                    Some("hostKeyChanged") => inner.failure = Some(event.clone()),
                    Some("failed")
                        if inner
                            .failure
                            .as_ref()
                            .and_then(|value| value["type"].as_str())
                            != Some("hostKeyChanged") =>
                    {
                        inner.failure = Some(event.clone());
                    }
                    _ => {}
                }
                let _ = session.output.send(Message::Text(
                    json!({"type":"event","event":event}).to_string().into(),
                ));
            }
        })
    }
    // The worker is the only reply owner. Keep bursts of OSC queries together
    // so enumerating 256 colors cannot exhaust the SSH input queue.
    fn deliver_replies(&self, state: &mut Inner, result: &Value) {
        let Some(replies) = result["responses"].as_array().filter(|r| !r.is_empty()) else {
            return;
        };
        let text: String = replies.iter().filter_map(Value::as_str).collect();
        for chunk in text.as_bytes().chunks(32 * 1024) {
            if state.id.is_empty() {
                state.replies.push(chunk.to_vec());
            } else {
                let _ = self.control.write_now(&state.id, chunk.to_vec());
            }
        }
    }

    fn apply_palette(&self, state: &mut Inner, palette: TerminalPalette) -> Result<()> {
        if matches!(self.kind.as_str(), "terminal" | "local") {
            let result = self
                .worker
                .call(json!({"op":"palette","id":self.screen_id,"palette":palette}))?;
            self.deliver_replies(state, &result);
        }
        Ok(())
    }

    pub fn set_palette(&self, viewer: u64, palette: TerminalPalette) -> Result<()> {
        let mut state = self.inner.lock().unwrap();
        if !self.writable(viewer) {
            return Err(ApiError::invalid());
        }
        self.apply_palette(&mut state, palette)
    }

    pub fn attach(
        &self,
        palette: Option<TerminalPalette>,
    ) -> Result<(u64, Value, Vec<u8>, broadcast::Receiver<Message>)> {
        let mut s = self.inner.lock().unwrap();
        if let Some(colors) = palette {
            self.apply_palette(&mut s, colors)?;
        }
        let receiver = self.output.subscribe(); // Same lock as output parsing: snapshot and tail cannot overlap.
        let data = if !matches!(self.kind.as_str(), "terminal" | "local") {
            Vec::new()
        } else {
            let snapshot = self
                .worker
                .call(json!({"op":"snapshot","id":self.screen_id}))?;
            if let Some(cwd) = snapshot["cwd"].as_str() {
                s.cwd = Some(cwd.to_owned());
            }
            if s.failure
                .as_ref()
                .is_some_and(|failure| failure["code"] == "screenUnavailable")
            {
                s.failure = None;
            }
            self.deliver_replies(&mut s, &snapshot);
            let mut bytes = snapshot["data"]
                .as_str()
                .ok_or_else(ApiError::invalid)?
                .as_bytes()
                .to_vec();
            if let Some(pending) = snapshot["pending"].as_str() {
                bytes.extend(STANDARD.decode(pending).map_err(|_| ApiError::invalid())?);
            }
            bytes
        };
        s.next_client += 1;
        let client = s.next_client;
        // Wake the old viewer even if the shell is idle or its credit is exhausted.
        self.viewer.send_replace(Some(client));
        let ready = json!({"type":"ready","sessionId":s.id,"cwd":s.cwd,"columns":s.columns,"rows":s.rows,"status":s.status,"event":s.event,"failure":s.failure});
        Ok((client, ready, data, receiver))
    }
    pub fn viewer_changes(&self) -> watch::Receiver<Option<u64>> {
        self.viewer.subscribe()
    }
    pub fn writable(&self, client: u64) -> bool {
        *self.viewer.borrow() == Some(client)
    }
    pub fn detach(&self, client: u64) {
        self.viewer.send_if_modified(|current| {
            if *current != Some(client) {
                return false;
            }
            *current = None;
            true
        });
    }
    pub fn resize(&self, columns: u32, rows: u32) -> Result<()> {
        if columns == 0 || rows == 0 || columns > 500 || rows > 300 {
            return Err(ApiError::invalid());
        }
        let mut s = self.inner.lock().unwrap();
        if matches!(self.kind.as_str(), "terminal" | "local") {
            self.worker
                .call(json!({"op":"resize","id":self.screen_id,"columns":columns,"rows":rows}))?;
        }
        self.control.resize(
            &s.id,
            qterm_core::domain::session::TerminalSize::new(columns, rows)
                .map_err(|_| ApiError::invalid())?,
        )?;
        s.columns = columns;
        s.rows = rows;
        let _ = self.output.send(Message::Text(
            json!({"type":"geometry","columns":columns,"rows":rows})
                .to_string()
                .into(),
        ));
        Ok(())
    }
    pub fn stop(&self) {
        self.viewer.send_replace(None);
        self.control.close(&self.id());
    }
}
impl Drop for RetainedSession {
    fn drop(&mut self) {
        if matches!(self.kind.as_str(), "terminal" | "local") {
            let _ = self
                .worker
                .call(json!({"op":"destroy","id":self.screen_id}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn replacing_an_idle_viewer_notifies_it_without_waiting_for_output_or_heartbeat() {
        let (_dir, state, _token) = crate::tests::fixture();
        let session = RetainedSession::new(
            state.screen_worker.clone(),
            SessionControl::Remote(state.sessions.clone()),
            Some("files-block".into()),
            "files",
            Some("profile".into()),
            TerminalSize::new(80, 24).unwrap(),
            None,
        )
        .unwrap();
        let old = session.attach(None).unwrap().0;
        let mut changes = session.viewer_changes();
        let new = session.attach(None).unwrap().0;
        assert!(changes.has_changed().unwrap());
        assert_eq!(*changes.borrow_and_update(), Some(new));
        session.detach(old);
        assert!(!changes.has_changed().unwrap());
        assert!(!session.writable(old));
        assert!(session.set_palette(old, [[0; 3]; 19]).is_err());
        assert!(session.writable(new));
        session.detach(new);
        assert!(!session.writable(new));
    }
}
