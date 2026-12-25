mod lifecycle;
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
};

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use uuid::Uuid;

type EventSink = Arc<dyn Fn(LocalSessionEvent) + Send + Sync>;
type OutputSink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTerminalCapabilities {
    pub windows_pty: Option<WindowsPtyCapabilities>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowsPtyCapabilities {
    pub backend: &'static str,
    pub build_number: u32,
}

pub fn terminal_capabilities() -> LocalTerminalCapabilities {
    LocalTerminalCapabilities {
        windows_pty: windows_pty_capabilities(),
    }
}

#[cfg(windows)]
fn windows_pty_capabilities() -> Option<WindowsPtyCapabilities> {
    Some(WindowsPtyCapabilities {
        backend: "conpty",
        build_number: windows_version::OsVersion::current().build,
    })
}

#[cfg(not(windows))]
fn windows_pty_capabilities() -> Option<WindowsPtyCapabilities> {
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalSessionEvent {
    Connected,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalSessionError {
    HistoryFreeUnavailable,
    StartFailed,
    SessionNotFound,
    InvalidTerminalInput,
    ControlUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalSessionConnection {
    pub session_id: String,
    pub cwd: PathBuf,
}

struct LocalSession {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
}

impl LocalSession {
    fn stop(&self) -> Result<(), LocalSessionError> {
        // Preserve close's best-effort signal semantics. portable-pty 0.9
        // WinChildKiller also returns Err for a successful TerminateProcess.
        // Only the child waiter can confirm exit.
        let _ = self
            .killer
            .lock()
            .map_err(|_| LocalSessionError::ControlUnavailable)?
            .kill();
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct LocalSessionManager {
    sessions: Arc<lifecycle::Registry>,
}

impl LocalSessionManager {
    #[cfg(test)]
    pub fn connect(
        &self,
        size: PtySize,
        osc7_enabled: bool,
        initial_directory: Option<PathBuf>,
        terminal_output: OutputSink,
        events: EventSink,
    ) -> Result<LocalSessionConnection, LocalSessionError> {
        self.connect_with_mode(
            size,
            osc7_enabled,
            initial_directory,
            terminal_output,
            events,
            false,
        )
    }

    pub fn connect_with_mode(
        &self,
        size: PtySize,
        osc7_enabled: bool,
        initial_directory: Option<PathBuf>,
        terminal_output: OutputSink,
        events: EventSink,
        history_free: bool,
    ) -> Result<LocalSessionConnection, LocalSessionError> {
        let process = self.sessions.begin()?;
        let cwd =
            resolve_start_directory(initial_directory).ok_or(LocalSessionError::StartFailed)?;
        let pair = native_pty_system()
            .openpty(size)
            .map_err(|_| LocalSessionError::StartFailed)?;
        let startup = history_free.then(crate::infrastructure::shell_startup::ShellStartup::new);
        let mut command = match startup.as_ref() {
            Some(startup) => super::history_free::command(startup, osc7_enabled)?,
            None => CommandBuilder::new_default_prog(),
        };
        command.cwd(&cwd);
        command.env("TERM", "xterm-256color");
        if !history_free {
            configure_osc7_integration(&mut command, osc7_enabled);
        }
        let mut child = pair.slave.spawn_command(command).map_err(|_| {
            if history_free {
                LocalSessionError::HistoryFreeUnavailable
            } else {
                LocalSessionError::StartFailed
            }
        })?;
        drop(pair.slave);

        let (mut reader, writer) = match pair
            .master
            .try_clone_reader()
            .and_then(|reader| pair.master.take_writer().map(|writer| (reader, writer)))
        {
            Ok(streams) => streams,
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(LocalSessionError::StartFailed);
            }
        };
        if let Some(startup) = startup {
            if let Err(error) =
                super::history_free::read_until_ready(reader, Arc::clone(&terminal_output), startup)
            {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        } else {
            thread::spawn(move || {
                let mut buffer = vec![0; 8192];
                while let Ok(read) = reader.read(&mut buffer) {
                    if read == 0 {
                        break;
                    }
                    terminal_output(buffer[..read].to_vec());
                }
            });
        }
        let session = Arc::new(LocalSession {
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            killer: Mutex::new(child.clone_killer()),
        });
        let session_id = Uuid::new_v4().to_string();
        if let Err(error) = self.sessions.register(session_id.clone(), session.clone()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        drop(session);

        let sessions = Arc::clone(&self.sessions);
        let finished_id = session_id.clone();
        let finished_events = Arc::clone(&events);
        thread::spawn(move || {
            let _ = child.wait();
            let _ = sessions.remove(&finished_id);
            drop(process);
            finished_events(LocalSessionEvent::Closed);
        });

        events(LocalSessionEvent::Connected);
        Ok(LocalSessionConnection { session_id, cwd })
    }

    pub fn write(&self, session_id: &str, data: Vec<u8>) -> Result<(), LocalSessionError> {
        if data.is_empty() || data.len() > 64 * 1024 {
            return Err(LocalSessionError::InvalidTerminalInput);
        }
        let session = self.session(session_id)?;
        let mut writer = session
            .writer
            .lock()
            .map_err(|_| LocalSessionError::ControlUnavailable)?;
        writer
            .write_all(&data)
            .and_then(|_| writer.flush())
            .map_err(|_| LocalSessionError::ControlUnavailable)
    }

    pub fn resize(&self, session_id: &str, size: PtySize) -> Result<(), LocalSessionError> {
        let session = self.session(session_id)?;
        session
            .master
            .lock()
            .map_err(|_| LocalSessionError::ControlUnavailable)?
            .resize(size)
            .map_err(|_| LocalSessionError::ControlUnavailable)
    }

    pub fn close(&self, session_id: &str) -> Result<(), LocalSessionError> {
        self.sessions.remove(session_id)?.stop()
    }

    /// Stop this manager permanently, including connections racing with exit.
    /// The wait covers children whose controls have already been detached.
    pub fn shutdown(&self, timeout: std::time::Duration) -> bool {
        self.sessions.shutdown(timeout)
    }

    fn session(&self, session_id: &str) -> Result<Arc<LocalSession>, LocalSessionError> {
        self.sessions.get(session_id)
    }
}

fn configure_osc7_integration(command: &mut CommandBuilder, osc7_enabled: bool) {
    #[cfg(target_os = "macos")]
    {
        // macOS ships the OSC 7 implementation used by Terminal.app in
        // /etc/zshrc_Apple_Terminal and /etc/bashrc_Apple_Terminal. Advertising
        // that compatibility loads the native precmd/PROMPT_COMMAND hook for the
        // system default shells without modifying the user's shell files.
        // TERM_SESSION_ID must not be inherited: it would also enable Apple's
        // unrelated session-history/resume behavior with the parent terminal ID.
        command.env_remove("TERM_SESSION_ID");
        command.env_remove("TERM_PROGRAM_VERSION");
        if osc7_enabled {
            command.env("TERM_PROGRAM", "Apple_Terminal");
        } else {
            command.env_remove("TERM_PROGRAM");
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    if osc7_enabled {
        let integration =
            "printf '\\033]7;file://%s%s\\033\\\\' \"${HOSTNAME:-localhost}\" \"$PWD\"";
        let existing = std::env::var("PROMPT_COMMAND").unwrap_or_default();
        command.env(
            "PROMPT_COMMAND",
            if existing.is_empty() {
                integration.into()
            } else {
                format!("{integration};{existing}")
            },
        );
    }

    #[cfg(windows)]
    if osc7_enabled {
        command.env(
            "PROMPT",
            format!(
                "$E]7;file://localhost/$P$E\\{}",
                std::env::var("PROMPT").unwrap_or_else(|_| "$P$G".into())
            ),
        );
    }
}

fn resolve_start_directory(initial_directory: Option<PathBuf>) -> Option<PathBuf> {
    initial_directory
        .filter(|path| path.is_absolute() && path.is_dir())
        .and_then(|path| std::fs::canonicalize(path).ok())
        .or_else(|| dirs::home_dir().and_then(|home| std::fs::canonicalize(home).ok()))
        .map(|path| dunce::simplified(&path).to_path_buf())
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use portable_pty::PtySize;
    use tempfile::tempdir;

    #[test]
    fn shutdown_reaps_active_shells_across_manager_clones() {
        let manager = LocalSessionManager::default();
        let settings = PtySize::default();
        let connect = || manager.connect(settings, false, None, Arc::new(|_| {}), Arc::new(|_| {}));
        let a = connect().unwrap();
        let b = connect().unwrap();
        assert!(manager.clone().shutdown(Duration::from_secs(10)));
        for session in [a, b] {
            assert!(manager.write(&session.session_id, vec![b'x']).is_err());
        }
        assert!(connect().is_err());
        assert!(manager.shutdown(Duration::ZERO));
    }

    #[cfg(target_os = "macos")]
    use super::configure_osc7_integration;
    use super::{LocalSessionEvent, LocalSessionManager, resolve_start_directory};

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_osc7_uses_apple_terminal_shell_hook_without_session_resume() {
        let mut command = portable_pty::CommandBuilder::new_default_prog();
        command.env("TERM_SESSION_ID", "inherited-session");
        command.env("TERM_PROGRAM_VERSION", "inherited-version");

        configure_osc7_integration(&mut command, true);

        assert_eq!(
            command.get_env("TERM_PROGRAM"),
            Some(std::ffi::OsStr::new("Apple_Terminal"))
        );
        assert_eq!(command.get_env("TERM_SESSION_ID"), None);
        assert_eq!(command.get_env("TERM_PROGRAM_VERSION"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_disabled_osc7_does_not_inherit_apple_terminal_hook() {
        let mut command = portable_pty::CommandBuilder::new_default_prog();
        command.env("TERM_PROGRAM", "Apple_Terminal");
        command.env("TERM_SESSION_ID", "inherited-session");

        configure_osc7_integration(&mut command, false);

        assert_eq!(command.get_env("TERM_PROGRAM"), None);
        assert_eq!(command.get_env("TERM_SESSION_ID"), None);
    }

    #[test]
    fn inherited_working_directory_is_resolved_or_falls_back_to_home() {
        let inherited = std::env::temp_dir();
        let resolved = resolve_start_directory(Some(inherited.clone())).expect("resolved temp dir");
        assert_eq!(
            resolved,
            dunce::canonicalize(inherited).expect("canonical temp dir")
        );

        let fixture = tempdir().expect("temporary parent");
        let unavailable = fixture.path().join("missing");
        let fallback = resolve_start_directory(Some(unavailable)).expect("home fallback");
        let home =
            dunce::canonicalize(dirs::home_dir().expect("home dir")).expect("canonical home");
        assert_eq!(fallback, home);
    }

    #[test]
    fn default_shell_routes_terminal_io_and_can_be_closed() {
        let manager = LocalSessionManager::default();
        let (output_tx, output_rx) = mpsc::channel::<Vec<u8>>();
        let (event_tx, event_rx) = mpsc::channel::<LocalSessionEvent>();
        let connection = manager
            .connect(
                PtySize {
                    rows: 24,
                    cols: 80,
                    pixel_width: 0,
                    pixel_height: 0,
                },
                true,
                None,
                Arc::new(move |data| {
                    let _ = output_tx.send(data);
                }),
                Arc::new(move |event| {
                    let _ = event_tx.send(event);
                }),
            )
            .expect("start default shell");
        let session_id = connection.session_id;
        assert!(connection.cwd.is_absolute());

        assert_eq!(
            event_rx.recv_timeout(Duration::from_secs(5)),
            Ok(LocalSessionEvent::Connected)
        );
        let mut output = Vec::new();
        for _ in 0..20 {
            if let Ok(chunk) = output_rx.recv_timeout(Duration::from_millis(250)) {
                output.extend(chunk);
                if output.windows(4).any(|window| window == b"\x1b[6n") {
                    manager
                        .write(&session_id, b"\x1b[1;1R".to_vec())
                        .expect("answer cursor position query");
                    break;
                }
            }
        }
        let startup_text = String::from_utf8_lossy(&output);
        assert!(
            !startup_text.contains("__qterm_"),
            "startup injected shell source: {startup_text:?}"
        );
        assert!(
            !startup_text.contains("stty echo"),
            "startup echoed bootstrap: {startup_text:?}"
        );
        #[cfg(windows)]
        {
            let mut clear_output = Vec::new();
            manager
                .write(&session_id, b"\x1bcls\r".to_vec())
                .expect("request shell clear");
            manager
                .write(&session_id, b"echo %COMSPEC%\r".to_vec())
                .expect("write command after clear");
            for _ in 0..20 {
                if let Ok(chunk) = output_rx.recv_timeout(Duration::from_millis(250)) {
                    clear_output.extend(chunk);
                    if clear_output.windows(3).any(|window| window == b"\x1b[H")
                        && clear_output.windows(4).any(|window| window == b"\x1b[3J")
                        && String::from_utf8_lossy(&clear_output)
                            .to_ascii_lowercase()
                            .contains("cmd.exe")
                    {
                        break;
                    }
                }
            }
            assert!(
                String::from_utf8_lossy(&clear_output)
                    .to_ascii_lowercase()
                    .contains("cmd.exe"),
                "local shell did not execute after clear: {:?}",
                String::from_utf8_lossy(&clear_output)
            );
            assert!(
                clear_output.windows(3).any(|window| window == b"\x1b[H")
                    && clear_output.windows(4).any(|window| window == b"\x1b[3J"),
                "local shell did not emit synchronized clear sequences: {:?}",
                String::from_utf8_lossy(&clear_output)
            );
        }
        let probe = if cfg!(unix) {
            b"printf 'qterm-local-%s\\n' ready\r".to_vec()
        } else {
            b"echo qterm-local-ready\r".to_vec()
        };
        manager.write(&session_id, probe).expect("write command");

        for _ in 0..40 {
            if let Ok(chunk) = output_rx.recv_timeout(Duration::from_millis(250)) {
                output.extend(chunk);
                if String::from_utf8_lossy(&output).contains("qterm-local-ready") {
                    break;
                }
            }
        }
        assert!(
            String::from_utf8_lossy(&output).contains("qterm-local-ready"),
            "local shell output was: {:?}",
            String::from_utf8_lossy(&output)
        );
        #[cfg(target_os = "macos")]
        assert!(
            output
                .windows(b"\x1b]7;file://".len())
                .any(|window| window == b"\x1b]7;file://"),
            "macOS default shell did not emit OSC 7: {:?}",
            String::from_utf8_lossy(&output)
        );
        #[cfg(windows)]
        {
            manager
                .write(&session_id, b"powershell -NoLogo -NoProfile\r".to_vec())
                .expect("start PowerShell");
            let mut powershell_start = Vec::new();
            for _ in 0..40 {
                if let Ok(chunk) = output_rx.recv_timeout(Duration::from_millis(250)) {
                    powershell_start.extend(chunk);
                    if String::from_utf8_lossy(&powershell_start).contains("PS ") {
                        break;
                    }
                }
            }
            manager
                .write(&session_id, b"\x1bcls\r".to_vec())
                .expect("clear PowerShell");
            manager
                .write(&session_id, b"Write-Output (6*7)\r".to_vec())
                .expect("write PowerShell command after clear");
            let mut powershell_output = Vec::new();
            // PSReadLine may emit one or more chunks per character on ConPTY.
            let until = std::time::Instant::now() + Duration::from_secs(5);
            while std::time::Instant::now() < until {
                if let Ok(chunk) = output_rx.recv_timeout(Duration::from_millis(250)) {
                    powershell_output.extend(chunk);
                    if String::from_utf8_lossy(&powershell_output).contains("42\r\nPS ") {
                        break;
                    }
                }
            }
            assert!(
                powershell_output
                    .windows(3)
                    .any(|window| window == b"\x1b[H")
                    && powershell_output
                        .windows(4)
                        .any(|window| window == b"\x1b[3J"),
                "PowerShell did not emit synchronized clear sequences: {:?}",
                String::from_utf8_lossy(&powershell_output)
            );
            assert!(
                String::from_utf8_lossy(&powershell_output).contains("42\r\nPS "),
                "PowerShell did not execute after clear: {:?}",
                String::from_utf8_lossy(&powershell_output)
            );
        }
        manager.close(&session_id).expect("close shell");
    }

    use std::sync::Arc;
}
