//! Bridge the retained-session protocol to the single-writer viewer grid.
//! No local PTY or credential fallback is available on this path.
use crate::{
    Phase, Session, route,
    session::{Control, Driver, Grid, Shared},
};
use qterm_client::{Channel, Client, Error, Open, Packet, Result};
use qterm_terminal::{ActivityProtocol, Palette, Role, Screen, Size};
use serde_json::Value;
use std::{fmt::Write, sync::Arc, time::Duration};
use tokio::{
    runtime::Handle,
    sync::oneshot,
    time::{sleep, timeout},
};

/// Older servers answer queries themselves and honor explicit OSC overrides.
/// Return printable shell text for the user to review. Never send this as input
/// on open or attach: the foreground process may not even be a shell.
pub fn legacy_palette_command(palette: Palette) -> String {
    let mut cmd = String::from(r"printf '\033]%s;#%s\007'");
    for (i, [r, g, b]) in palette.rgb().into_iter().enumerate() {
        if i < 16 {
            write!(cmd, " '4;{i}'").unwrap();
        } else {
            write!(cmd, " {}", 10 + i - 16).unwrap();
        }
        write!(cmd, " {r:02x}{g:02x}{b:02x}").unwrap();
    }
    cmd
}

impl Session {
    pub fn remote(
        handle: &Handle,
        client: Arc<Client>,
        block: String,
        open: Open,
        size: Size,
    ) -> std::io::Result<Self> {
        Self::remote_with_palette(handle, client, block, open, size, Palette::default())
    }

    pub fn remote_with_palette(
        handle: &Handle,
        client: Arc<Client>,
        block: String,
        open: Open,
        size: Size,
        palette: Palette,
    ) -> std::io::Result<Self> {
        let size = Size::new(size.columns.min(500), size.rows.min(300));
        let (mut session, driver) = Self::create_with_palette(Role::Viewer, size, palette)?;
        let (close, request) = oneshot::channel::<crate::session::StopResult>();
        session.remote_close = Some(close);
        let scope = client.scope().map_err(std::io::Error::other)?;
        handle.spawn(async move {
            let mut id = match &open {
                Open::Attach { session_id } => Some(session_id.clone()),
                _ => None,
            };
            if let Err(error) = serve(&client, &block, open, size, &driver, &mut id, &scope).await {
                driver.shared.fail(error.to_string());
            }
            // A closed shell may still be retained. Keep its identity until the
            // viewer either drops (detach) or explicitly requests termination.
            drop(driver);
            if let Ok(done) = request.await {
                let result = match id {
                    Some(_) if scope.is_cancelled() => Err(Error::Cancelled),
                    Some(id) => tokio::select! {
                        _=scope.cancelled()=>Err(Error::Cancelled),
                        out=timeout(Duration::from_secs(15),client.stop(&id))=>match out{
                            Ok(Err(Error::Server{status:404,..}))=>Ok(()),
                            Ok(result)=>result,
                            Err(_)=>Err(Error::Disconnected)
                        }
                    },
                    None => Ok(()),
                };
                let _ = done.send(result);
            }
        });
        Ok(session)
    }
}

impl Shared {
    pub(crate) fn remote_packet(&self, packet: Packet, epoch: u64) {
        match packet {
            Packet::Ready {
                columns,
                rows,
                cwd,
                session_id,
                ..
            } => {
                // Attach replays the server's original grid. The first layout
                // after restoration must compare against that grid, not the
                // dimensions passed to open (which attach does not negotiate).
                let size = Size::new(columns as _, rows as _);
                let palette = *self.palette.borrow();
                let mut screen = Screen::with_palette(Role::Viewer, size, palette);
                for protocol in ActivityProtocol::ALL {
                    screen.reset_activity(protocol, self.activity_epoch(protocol) & 1 == 0);
                }
                *self.screen.lock().unwrap() = screen;
                self.change(|s| {
                    s.phase = Phase::Connecting("正在恢复画面".into());
                    s.requested_size = size;
                    s.session_id = Some(session_id);
                    s.cwd = cwd;
                    s.search = (0, 0);
                    s.task_running = false;
                })
            }
            Packet::Geometry { columns, rows } => self
                .screen
                .lock()
                .unwrap()
                .resize(Size::new(columns as _, rows as _)),
            Packet::Data {
                bytes,
                snapshot: true,
            } => self.screen.lock().unwrap().replay(&bytes),
            Packet::Data {
                bytes,
                snapshot: false,
            } => self.live_bytes(&bytes, epoch),
            Packet::Event(event) => self.remote_event(&event),
            Packet::Restored => {
                let running = self.screen.lock().unwrap().task_running();
                self.change(|s| s.task_running = running);
            }
            Packet::Resync => {}
        }
    }

    fn remote_event(&self, event: &Value) {
        let node = &event["node"];
        let field = |key: &str| event[key].as_str().unwrap_or("");
        let host = || route::remote_node(node).unwrap_or_else(|| "未识别的 SSH 节点".into());
        let phase = match field("type") {
            "stateChanged" => match field("state") {
                "connected" => Phase::Ready,
                "closed" => Phase::Closed,
                // A structured failure or key prompt follows these states.
                "failed" | "awaitingHostKey" => return,
                _ => Phase::Connecting("正在连接服务器终端".into()),
            },
            "routeProgress" => Phase::Connecting(format!(
                "{}  {}",
                route::remote_stage(field("stage")),
                host()
            )),
            "hostKeyConfirmationRequired" => {
                let Some(prompt) = route::challenge(event) else {
                    self.fail("SSH 主机身份信息不完整，已阻断连接");
                    return;
                };
                Phase::Verify(prompt)
            }
            "hostKeyChanged" => Phase::Failed(format!(
                "主机密钥已变更，连接已阻断 · {} · {} → {}",
                host(),
                field("trustedFingerprint"),
                field("presentedFingerprint")
            )),
            "failed" => Phase::Failed(field("message").to_owned()),
            _ => return,
        };
        self.phase(phase);
    }
}

async fn serve(
    client: &Client,
    key: &str,
    open: Open,
    size: Size,
    driver: &Driver,
    id: &mut Option<String>,
    scope: &qterm_client::Scope,
) -> Result<()> {
    let mut start = Some(open);
    let mut retries = 0;
    let state = &driver.shared;
    loop {
        if !state.active() || scope.is_cancelled() {
            return Ok(());
        }
        let opening = start.take();
        let attempt = async {
            let open = if let Some(first) = opening {
                first
            } else {
                let session_id = id.as_ref().ok_or(Error::Disconnected)?;
                Open::Attach {
                    session_id: session_id.clone(),
                }
            };
            let mut colors = state.palette.subscribe();
            let palette = colors.borrow_and_update().rgb();
            let mut ch = client
                .open_with_palette(key, open, size.columns as _, size.rows as _, Some(palette))
                .await?;
            // New opens can be registered *after* the user closes the panel.
            // Read the exact id before acknowledging that close. Never delete a
            // different generation by looking up its reusable runtime key.
            let packet = timeout(Duration::from_secs(20), ch.receive())
                .await
                .map_err(|_| Error::Disconnected)??;
            let Packet::Ready { session_id, .. } = &packet else {
                return Err(Error::Protocol);
            };
            if id.as_ref().is_some_and(|expected| expected != session_id) {
                return Err(Error::Protocol);
            }
            *id = Some(session_id.clone());
            if !state.active() {
                return Ok(());
            }
            let (tx, rx) = oneshot::channel();
            state
                .grid
                .send(Grid::Remote(packet, tx))
                .await
                .map_err(|_| Error::Cancelled)?;
            rx.await.map_err(|_| Error::Cancelled)?;
            tokio::select! {
                biased;
                _=driver.cancel.recv()=>Ok(()),
                result=pump(&mut ch, driver, colors)=>result,
            }
        };
        let result = tokio::select! {
            biased;
            _=scope.cancelled()=>return Err(Error::Cancelled),
            result=attempt=>result,
        };
        if !state.active() || state.state.lock().unwrap().phase.ended() {
            return Ok(());
        }
        // Only reattach a known session. Never replay creation or input.
        let minimum_delay = match &result {
            Err(Error::Busy(delay)) if id.is_some() => *delay,
            Ok(()) | Err(Error::Disconnected) if id.is_some() => Duration::ZERO,
            _ => return result,
        };
        if state.state.lock().unwrap().phase == Phase::Ready {
            retries = 0
        }
        state.phase(Phase::Connecting(
            "正在重新接入，断线期间的输入不会重发".into(),
        ));
        while driver.controls.try_recv().is_ok() {}
        retries += 1;
        if retries > 6 {
            return Err(Error::Disconnected);
        }
        tokio::select! {
            _=scope.cancelled()=>return Err(Error::Cancelled),
            _=driver.cancel.recv()=>return Ok(()),
            _=sleep(client.retry_delay(key, retries).max(minimum_delay))=>{}
        }
    }
}

async fn send_palette(
    channel: &mut Channel,
    colors: &mut tokio::sync::watch::Receiver<Palette>,
) -> Result<()> {
    let palette = colors.borrow_and_update().rgb();
    channel.set_palette(palette).await
}

async fn pump(
    channel: &mut Channel,
    driver: &Driver,
    mut colors: tokio::sync::watch::Receiver<Palette>,
) -> Result<()> {
    let mut pending = None;
    let restore_timeout = sleep(Duration::from_secs(60));
    tokio::pin!(restore_timeout);
    while driver.shared.active() {
        let packet = tokio::select! {
            _=&mut restore_timeout, if !channel.restored()=>return Err(Error::Disconnected),
            changed=colors.changed(),if channel.restored()=>{
                changed.map_err(|_| Error::Cancelled)?;
                send_palette(channel, &mut colors).await?;
                continue;
            }
            result=channel.receive()=>result?,
            control=driver.next(&mut pending),if channel.restored()=>{
                let command=control.map_err(|_|Error::Cancelled)?;
                // If both branches became ready, a command launching a TUI
                // must reach the server after the latest theme.
                if colors.has_changed().map_err(|_| Error::Cancelled)? {
                    send_palette(channel, &mut colors).await?;
                }
                match command{
                    Control::Resize(size)=>channel.resize(size.columns as _,size.rows as _).await?,
                    Control::Input(bytes,_permit)=>{
                        for chunk in bytes.chunks(32768){channel.input(chunk).await?;}
                    }
                    Control::Decide(nonce,accept)=>{
                        let mut valid=false;
                        driver.shared.change(|s|if matches!(&s.phase,Phase::Verify(c) if c.nonce==nonce){
                            valid=true;s.phase=Phase::Connecting("验证主机密钥".into());
                        });
                        if valid{channel.decide(accept).await?}
                    }
                }
                continue;
            }
        };
        if matches!(packet, Packet::Resync) {
            return Ok(());
        }
        let bytes = matches!(packet, Packet::Data { .. });
        let (tx, rx) = oneshot::channel();
        driver
            .shared
            .grid
            .send(Grid::Remote(packet, tx))
            .await
            .map_err(|_| Error::Cancelled)?;
        timeout(Duration::from_secs(15), rx)
            .await
            .map_err(|_| Error::Disconnected)?
            .map_err(|_| Error::Cancelled)?;
        if bytes {
            channel.consumed().await?
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Slot;
    use serde_json::json;

    #[tokio::test]
    async fn attachment_replaces_stale_activity_with_the_retained_screen() {
        let (session, driver) = Session::create(Role::Viewer, Size::new(80, 24)).unwrap();
        let packet = async |packet| {
            let (tx, rx) = oneshot::channel();
            driver
                .shared
                .grid
                .send(Grid::Remote(packet, tx))
                .await
                .unwrap();
            rx.await.unwrap();
        };
        for (enabled, running) in [(true, true), (true, false), (false, true), (true, true)] {
            session.set_activity_enabled(ActivityProtocol::Osc7501, enabled);
            packet(Packet::Ready {
                session_id: "retained".into(),
                columns: 80,
                rows: 24,
                cwd: None,
                status: "connected".into(),
            })
            .await;
            assert!(!session.task_running());
            if running {
                packet(Packet::Data {
                    bytes: b"\x1b]7501;state=working\x07".to_vec(),
                    snapshot: true,
                })
                .await;
            }
            packet(Packet::Restored).await;
            driver.shared.phase(Phase::Ready);
            assert_eq!(session.task_running(), enabled && running);
        }
        session.set_activity_enabled(ActivityProtocol::Osc7501, false);
        session.set_activity_enabled(ActivityProtocol::Osc7501, true);
        packet(Packet::Restored).await;
        assert!(!session.task_running());
    }

    #[test]
    fn each_attachment_uses_the_retained_grid_until_the_terminal_is_ready() {
        let pane = Size::new(100, 30);
        let (session, driver) = Session::create(Role::Viewer, pane).unwrap();
        let packet = |packet| driver.shared.remote_packet(packet, 0);
        let attach = |columns, rows| {
            packet(Packet::Ready {
                session_id: "retained".into(),
                columns,
                rows,
                cwd: None,
                status: "connected".into(),
            });
            assert!(!session.needs_resize(pane));
            assert!(!session.resize(pane));
            packet(Packet::Restored);
            packet(Packet::Event(
                json!({"type": "stateChanged", "state": "connected"}),
            ));
        };

        // The open size equals the layout, but not the retained screen. A
        // reconnect can also lose a resize already queued on the old channel.
        for (columns, rows) in [(132, 39), (80, 24)] {
            attach(columns, rows);
            assert!(session.needs_resize(pane));
            assert!(session.resize(pane));
            assert!(!session.needs_resize(pane));
            assert!(session.resize(pane));
            assert!(
                matches!(driver.controls.try_recv(), Ok(Slot::Immediate(Control::Resize(size))) if size == pane)
            );
            assert!(driver.controls.is_empty());
        }

        attach(100, 30);
        assert!(!session.needs_resize(pane));
        assert!(driver.controls.is_empty());
    }

    #[test]
    fn a_full_control_queue_does_not_mark_the_resize_as_sent() {
        let (session, driver) = Session::create(Role::Viewer, Size::new(80, 24)).unwrap();
        driver.shared.phase(Phase::Ready);
        while !driver.controls.is_full() {
            session.write("x").unwrap();
        }
        let pane = Size::new(91, 28);
        assert!(!session.resize(pane));
        assert!(session.needs_resize(pane));
        driver.controls.try_recv().unwrap();
        assert!(session.resize(pane));
        assert!(!session.needs_resize(pane));
    }
}
