//! Bounded stdio transport and redacted diagnostics for the headless process.
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

pub(super) const MAX_REPLY: usize = 8 * 1024 * 1024;
pub(super) struct Config {
    pub worker: Option<PathBuf>,
    pub timeout: Duration,
    #[cfg(test)]
    pub fault: Option<String>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            worker: std::env::current_exe().ok(),
            timeout: Duration::from_secs(10),
            #[cfg(test)]
            fault: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Failure {
    Start,
    Io,
    Timeout,
    Protocol,
    Rejected,
}
impl Failure {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Start => "spawn-failed",
            Self::Io => "stdio-closed",
            Self::Timeout => "request-timeout",
            Self::Protocol => "invalid-response",
            Self::Rejected => "operation-failed",
        }
    }
}

pub(super) struct Process {
    child: Child,
    requests: mpsc::SyncSender<Value>,
    replies: mpsc::Receiver<Result<Value, Failure>>,
    timeout: Duration,
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Process {
    pub fn start(config: &Config) -> Result<Self, Failure> {
        let mut command = Command::new(config.worker.as_ref().ok_or(Failure::Start)?);
        command.env_clear();
        #[cfg(not(test))]
        command.arg("screen-worker");
        #[cfg(test)]
        {
            command
                .args([
                    "--exact",
                    "screen_worker::tests::child_process",
                    "--nocapture",
                    "--quiet",
                ])
                .env(
                    "QTERM_SCREEN_TEST",
                    config.fault.as_deref().unwrap_or("normal"),
                );
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Failure::Start)?;
        let mut input = BufWriter::new(child.stdin.take().unwrap());
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let (requests, receiver) = mpsc::sync_channel::<Value>(1);
        let (sender, replies) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            // The handshake also separates Rust's test harness banner from the
            // first reply. The caller's existing deadline bounds this read.
            let mut greeting = String::new();
            loop {
                greeting.clear();
                if !matches!(output.by_ref().take(256).read_line(&mut greeting), Ok(1..)) {
                    return;
                }
                if greeting.trim() == "QTERM-SCREEN-1" {
                    break;
                }
            }
            for request in receiver {
                let result = (|| {
                    serde_json::to_writer(&mut input, &request).map_err(|_| Failure::Io)?;
                    input.write_all(b"\n").map_err(|_| Failure::Io)?;
                    input.flush().map_err(|_| Failure::Io)?;
                    let mut line = Vec::new();
                    output
                        .by_ref()
                        .take((MAX_REPLY + 1) as u64)
                        .read_until(b'\n', &mut line)
                        .map_err(|_| Failure::Io)?;
                    if line.is_empty() {
                        return Err(Failure::Io);
                    }
                    if line.len() > MAX_REPLY || line.last() != Some(&b'\n') {
                        return Err(Failure::Protocol);
                    }
                    serde_json::from_slice(&line).map_err(|_| Failure::Protocol)
                })();
                let failed = result.is_err();
                if sender.send(result).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            requests,
            replies,
            timeout: config.timeout,
        })
    }
    pub fn call(&mut self, request: &Value) -> Result<Value, Failure> {
        self.call_until(request, Instant::now() + self.timeout)
    }
    pub fn call_until(&mut self, request: &Value, deadline: Instant) -> Result<Value, Failure> {
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .ok_or(Failure::Timeout)?;
        self.requests
            .try_send(request.clone())
            .map_err(|_| Failure::Io)?;
        let response = self
            .replies
            .recv_timeout(timeout.min(self.timeout))
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => Failure::Timeout,
                mpsc::RecvTimeoutError::Disconnected => Failure::Io,
            })??;
        if response["ok"] != true {
            return Err(Failure::Rejected);
        }
        Ok(response)
    }
    pub fn report(&mut self, failure: Failure) {
        // No terminal output, raw child stderr or environment values in diagnostics.
        let status = self.child.try_wait().ok().flatten();
        eprintln!(
            "Qterm screen worker: reason={} exit={status:?}",
            failure.reason()
        );
    }
    #[cfg(test)]
    pub fn kill(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}
