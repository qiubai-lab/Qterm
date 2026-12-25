use crate::{
    Challenge, Desktop, Phase, Target,
    session::{Control, Driver, Grid, Shared},
};
use portable_pty::PtySize;
use qterm_core::{
    domain::session::{SessionEvent, SessionState, TerminalSize},
    infrastructure::{
        local::pty::{LocalSessionEvent, LocalSessionManager},
        ssh::client::{SessionControlError, SessionPurpose, SshSessionManager},
    },
    ports::settings_repository::TerminalSettingsRepository,
};
use qterm_protocol::sessions::SessionEventDto;
use qterm_terminal::Size;
use std::{sync::Arc, time::Duration};
use tokio::task::spawn_blocking;
use uuid::Uuid;

enum Transport {
    Local(LocalSessionManager, String),
    Ssh(Arc<SshSessionManager>, String),
}

fn pty(size: Size) -> PtySize {
    PtySize {
        cols: size.columns as _,
        rows: size.rows as _,
        pixel_width: 0,
        pixel_height: 0,
    }
}

pub(crate) fn ssh_event(shared: &Shared, event: SessionEvent) {
    match event {
        SessionEvent::StateChanged(SessionState::Connected) => shared.phase(Phase::Ready),
        SessionEvent::StateChanged(SessionState::Closed) => {
            shared.phase(Phase::Closed);
            shared.cancel.close();
        }
        SessionEvent::StateChanged(_) => {}
        SessionEvent::HostKeyChanged {
            node,
            trusted_fingerprint,
            presented_fingerprint,
        } => {
            shared.fail(format!(
                "{} 主机密钥已变更，已阻断连接。记录 {}，收到 {}",
                crate::route::local_node(&node),
                trusted_fingerprint,
                presented_fingerprint
            ));
        }
        SessionEvent::HostKeyConfirmationRequired {
            node,
            algorithm,
            fingerprint,
        } => {
            shared.phase(Phase::Verify(Challenge {
                nonce: Uuid::new_v4(),
                host: crate::route::local_node(&node),
                algorithm,
                fingerprint,
            }));
        }
        SessionEvent::RouteProgress { node, stage } => {
            let label = crate::route::stage_label(stage);
            shared.phase(Phase::Connecting(format!(
                "{label}  {}",
                crate::route::local_node(&node)
            )));
        }
        SessionEvent::Failed { .. } => {
            if let SessionEventDto::Failed { message, .. } = SessionEventDto::from(event) {
                shared.fail(message)
            }
        }
    }
}

async fn start(
    host: Arc<Desktop>,
    target: Target,
    size: Size,
    shared: Arc<Shared>,
    purpose: SessionPurpose,
) -> Result<Transport, String> {
    match target {
        Target::Local { directory } => {
            let state = shared.clone();
            let local = host.local.clone();
            let tx = shared.grid.clone();
            let conn = spawn_blocking(move || {
                let settings = host
                    .terminal
                    .load()
                    .map_err(|_| "无法读取终端设置".to_owned())?
                    .unwrap_or_default();
                host.local
                    .connect_with_mode(
                        pty(size),
                        settings.remote_shell_integration_enabled,
                        directory,
                        Arc::new(move |data| {
                            let _ = tx.send_blocking(Grid::Data(data));
                        }),
                        Arc::new(move |event| {
                            if event == LocalSessionEvent::Closed {
                                state.phase(Phase::Closed);
                                state.cancel.close();
                            }
                        }),
                        settings.history_free_bash_enabled,
                    )
                    .map_err(|e| format!("本地终端启动失败 ({e:?})"))
            })
            .await
            .map_err(|_| "本地终端任务异常")??;
            shared.change(|s| {
                s.session_id = Some(conn.session_id.clone());
                s.cwd
                    .get_or_insert_with(|| conn.cwd.to_string_lossy().into_owned());
                if !s.phase.ended() {
                    s.phase = Phase::Ready;
                }
            });
            Ok(Transport::Local(local, conn.session_id))
        }
        Target::Ssh {
            profile_id,
            auth,
            directory,
        } => {
            let manager = host.ssh.clone();
            let request =
                spawn_blocking(move || host.request(profile_id, auth, directory, size, purpose))
                    .await
                    .map_err(|_| "准备 SSH 连接失败")??;
            if !shared.active() {
                return Err("连接已取消".into());
            }
            let state = shared.clone();
            let grid = shared.grid.clone();
            let id = manager.connect_with_output(
                request,
                Arc::new(move |e| ssh_event(&state, e)),
                Some(Arc::new(move |data| {
                    let grid = grid.clone();
                    Box::pin(async move {
                        for chunk in data.chunks(32 * 1024) {
                            if grid.send(Grid::Data(chunk.to_vec())).await.is_err() {
                                return false;
                            }
                        }
                        true
                    })
                })),
            );
            shared.change(|s| s.session_id = Some(id.clone()));
            Ok(Transport::Ssh(manager, id))
        }
    }
}

pub(crate) async fn run(
    host: Arc<Desktop>,
    target: Target,
    size: Size,
    driver: Driver,
    purpose: SessionPurpose,
) {
    let state = &driver.shared;
    if !state.active() {
        return;
    }
    // Even a cancelled connect must be joined: an already-spawned PTY needs closing.
    let transport = match start(host.clone(), target, size, state.clone(), purpose).await {
        Ok(transport) => transport,
        Err(message) => {
            state.fail(message);
            return;
        }
    };
    let mut pending = None;
    while state.active() {
        let command = tokio::select! {
            biased;
            _=driver.cancel.recv()=>break,
            cmd=driver.next(&mut pending)=>match cmd{Ok(c)=>c,Err(_)=>break}
        };
        tokio::select! {
            biased;
            _=driver.cancel.recv()=>break,
            result=transport.apply(state,command)=>if let Err(message)=result{state.fail(message);break}
        }
    }
    if let Transport::Ssh(_, session_id) = &transport
        && purpose == SessionPurpose::Network
    {
        host.forwarding
            .lock()
            .await
            .retain(|_, owner| owner != session_id);
    }
    transport.close().await;
}

impl Transport {
    async fn apply(&self, state: &Shared, cmd: Control) -> Result<(), &'static str> {
        match cmd {
            Control::Input(data, _permit) => {
                for chunk in data.chunks(32 * 1024) {
                    match self {
                        Self::Local(manager, id) => {
                            let (manager, id, data) = (manager.clone(), id.clone(), chunk.to_vec());
                            spawn_blocking(move || manager.write(&id, data))
                                .await
                                .map_err(|_| "本地输入任务异常")?
                                .map_err(|_| "本地终端输入失败")?;
                        }
                        Self::Ssh(manager, id) => {
                            retry(|| manager.write(id, chunk.to_vec())).await?
                        }
                    }
                }
            }
            Control::Resize(size) => {
                // Apply all previously received output and reflow before notifying ConPTY.
                let (done, applied) = tokio::sync::oneshot::channel();
                state
                    .grid
                    .send(Grid::Resize {
                        size,
                        conpty: cfg!(windows) && matches!(self, Self::Local(..)),
                        done,
                    })
                    .await
                    .map_err(|_| "网格已关闭")?;
                applied.await.map_err(|_| "网格已关闭")?;
                match self {
                    Self::Local(manager, id) => {
                        let (manager, id) = (manager.clone(), id.clone());
                        spawn_blocking(move || manager.resize(&id, pty(size)))
                            .await
                            .map_err(|_| "本地缩放任务异常")?
                            .map_err(|_| "本地终端缩放失败")?;
                    }
                    Self::Ssh(manager, id) => {
                        let size = TerminalSize::new(size.columns as _, size.rows as _)
                            .map_err(|_| "尺寸无效")?;
                        retry(|| manager.resize(id, size)).await?;
                    }
                }
            }
            Control::Decide(nonce, accept) => {
                if let Self::Ssh(manager, id) = self {
                    let mut current = false;
                    state.change(|s| {
                        if matches!(&s.phase,Phase::Verify(v) if v.nonce==nonce) {
                            current = true;
                            s.phase = Phase::Connecting("正在验证主机密钥".into());
                        }
                    });
                    if !current {
                        return Ok(());
                    }
                    let (manager, id) = (manager.clone(), id.clone());
                    spawn_blocking(move || {
                        if accept {
                            manager.accept_host_key(&id)
                        } else {
                            manager.reject_host_key(&id)
                        }
                    })
                    .await
                    .map_err(|_| "处理主机密钥失败")?
                    .map_err(|_| "主机密钥确认已失效")?;
                }
            }
        }
        Ok(())
    }

    async fn close(self) {
        match self {
            Self::Local(manager, id) => {
                let _ = spawn_blocking(move || manager.close(&id)).await;
            }
            Self::Ssh(manager, id) => {
                let _ = manager.close(&id);
            }
        }
    }
}

async fn retry(
    mut send: impl FnMut() -> Result<(), SessionControlError>,
) -> Result<(), &'static str> {
    loop {
        match send() {
            Ok(()) => return Ok(()),
            Err(SessionControlError::ControlQueueUnavailable) => {
                tokio::time::sleep(Duration::from_millis(2)).await
            }
            Err(_) => return Err("SSH 终端通道不可用"),
        }
    }
}
