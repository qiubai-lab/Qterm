//! The viewer credits only consumed bytes, including during snapshot replay.
use crate::{Client, Error, Result, socket::Socket};
use qterm_protocol::remote::{ACK_BATCH, TerminalPalette};
use qterm_protocol::sessions::SessionAuthDto;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::{Duration, Instant, timeout_at};
use tokio_tungstenite::tungstenite::Message;

const ACK_DELAY: Duration = Duration::from_millis(20);

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Retained {
    pub session_id: String,
    pub runtime_key: Option<String>,
    pub profile_id: Option<String>,
    pub kind: String,
    pub status: String,
    pub cwd: Option<String>,
    pub columns: u32,
    pub rows: u32,
    #[serde(default)]
    pub rule_states: Value,
}

pub enum Open {
    Local {
        cwd: Option<String>,
        osc7: bool,
    },
    Ssh {
        profile_id: String,
        auth: SessionAuthDto,
        cwd: Option<String>,
        purpose: &'static str,
    },
    Attach {
        session_id: String,
    },
}

#[derive(Debug)]
pub enum Packet {
    Ready {
        session_id: String,
        columns: u32,
        rows: u32,
        cwd: Option<String>,
        status: String,
    },
    Data {
        bytes: Vec<u8>,
        snapshot: bool,
    },
    Geometry {
        columns: u32,
        rows: u32,
    },
    Restored,
    Event(Value),
    Resync,
}

pub struct Channel {
    socket: Socket,
    session_id: Option<String>,
    restored: bool,
    palette_supported: bool,
    unacked: usize,
    pending: usize,
    deadline: Option<Instant>,
    permit: Option<crate::recovery::Permit>,
}

impl Client {
    pub async fn sessions(&self) -> Result<Vec<Retained>> {
        serde_json::from_value(self.get("/runtime/sessions").await?).map_err(|_| Error::Protocol)
    }
    pub async fn stop(&self, id: &str) -> Result<()> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(Error::InvalidRequest);
        }
        self.delete(&format!("/runtime/sessions/{id}"))
            .await
            .map(|_| ())
    }
    pub async fn open(&self, key: &str, open: Open, columns: u32, rows: u32) -> Result<Channel> {
        self.open_with_palette(key, open, columns, rows, None).await
    }

    pub async fn open_with_palette(
        &self,
        key: &str,
        open: Open,
        columns: u32,
        rows: u32,
        palette: Option<TerminalPalette>,
    ) -> Result<Channel> {
        let scope = self.scope()?;
        if key.is_empty()
            || key.len() > 128
            || key.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(Error::InvalidRequest);
        }
        let columns = columns.clamp(2, 500);
        let rows = rows.clamp(1, 300);
        let permit = if matches!(open, Open::Attach { .. }) {
            Some(self.reserve_attach(key, &scope).await?)
        } else {
            None
        };
        let (path, mut body) = match open {
            Open::Local { cwd, osc7 } => (
                "/local/sessions",
                json!({"version":qterm_protocol::remote::VERSION,"columns":columns,"rows":rows,"osc7Enabled":osc7,"initialDirectory":cwd}),
            ),
            Open::Ssh {
                profile_id,
                auth,
                cwd,
                purpose,
            } => {
                let auth = match auth {
                    SessionAuthDto::Password { password } => {
                        json!({"method":"password","password":password})
                    }
                    SessionAuthDto::SshAgent {} => json!({"method":"sshAgent"}),
                    SessionAuthDto::StoredCredential { credential_id } => {
                        json!({"method":"storedCredential","credentialId":credential_id})
                    }
                };
                let size = (purpose == "terminal").then(|| json!({"columns":columns,"rows":rows}));
                (
                    "/sessions",
                    json!({"version":qterm_protocol::remote::VERSION,"purpose":purpose,"input":{"profileId":profile_id,"auth":auth,"terminalSize":size,"initialDirectory":cwd}}),
                )
            }
            Open::Attach { session_id } => (
                "/runtime/attach",
                json!({"version":qterm_protocol::remote::VERSION,"sessionId":session_id,
                "instanceId":self.state.lock().unwrap().instance.as_ref().ok_or(Error::Protocol)?}),
            ),
        };
        body["runtimeKey"] = json!(key);
        // Older endpoints reject unknown fields even on attach.
        let palette_supported = self.supports_terminal_palette();
        if palette_supported && let Some(colors) = palette {
            body["palette"] = json!(colors);
        }
        let socket = self.socket(path, body, scope).await?;
        Ok(Channel {
            socket,
            session_id: None,
            restored: false,
            palette_supported,
            unacked: 0,
            pending: 0,
            deadline: None,
            permit,
        })
    }
}

fn geometry(value: &Value) -> Result<(u32, u32)> {
    let c = value["columns"]
        .as_u64()
        .filter(|n| (1..=500).contains(n))
        .ok_or(Error::Protocol)?;
    let r = value["rows"]
        .as_u64()
        .filter(|n| (1..=300).contains(n))
        .ok_or(Error::Protocol)?;
    Ok((c as u32, r as u32))
}

impl Channel {
    pub fn id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }
    pub fn restored(&self) -> bool {
        self.restored
    }
    pub async fn receive(&mut self) -> Result<Packet> {
        if self.unacked != 0 {
            return Err(Error::InvalidRequest);
        }
        let message = loop {
            let Some(deadline) = self.deadline else {
                break self.socket.receive().await?;
            };
            if Instant::now() < deadline
                && let Ok(result) = timeout_at(deadline, self.socket.receive()).await
            {
                break result?;
            }
            self.flush_credit().await?;
        };
        match message {
            Message::Binary(bytes) if self.session_id.is_some() && !bytes.is_empty() => {
                self.unacked = bytes.len();
                Ok(Packet::Data {
                    bytes: bytes.to_vec(),
                    snapshot: !self.restored,
                })
            }
            Message::Text(text) => {
                let value: Value = serde_json::from_str(&text).map_err(|_| Error::Protocol)?;
                match value["type"].as_str() {
                    Some("ready") if self.session_id.is_none() => {
                        let session_id = value["sessionId"]
                            .as_str()
                            .ok_or(Error::Protocol)?
                            .to_owned();
                        let (columns, rows) = geometry(&value)?;
                        self.session_id = Some(session_id.clone());
                        Ok(Packet::Ready {
                            session_id,
                            columns,
                            rows,
                            cwd: value["cwd"].as_str().map(str::to_owned),
                            status: value["status"].as_str().unwrap_or("connecting").to_owned(),
                        })
                    }
                    Some("restored") if self.session_id.is_some() && !self.restored => {
                        self.restored = true;
                        self.permit.take();
                        Ok(Packet::Restored)
                    }
                    Some("geometry") if self.restored => {
                        let (columns, rows) = geometry(&value)?;
                        Ok(Packet::Geometry { columns, rows })
                    }
                    Some("event") if self.restored => Ok(Packet::Event(value["event"].clone())),
                    Some("resync") => Ok(Packet::Resync),
                    Some("error") => Err(Error::Server {
                        status: 0,
                        code: value["error"]["code"]
                            .as_str()
                            .unwrap_or("sessionError")
                            .into(),
                        message: value["error"]["message"]
                            .as_str()
                            .unwrap_or("无法接入终端")
                            .chars()
                            .take(400)
                            .collect(),
                    }),
                    _ => Err(Error::Protocol),
                }
            }
            _ => Err(Error::Protocol),
        }
    }

    pub async fn consumed(&mut self) -> Result<()> {
        if self.unacked == 0 {
            return Err(Error::InvalidRequest);
        }
        self.pending += std::mem::take(&mut self.unacked);
        let deadline = *self
            .deadline
            .get_or_insert_with(|| Instant::now() + ACK_DELAY);
        if self.pending >= ACK_BATCH || Instant::now() >= deadline {
            self.flush_credit().await?;
        }
        Ok(())
    }

    async fn flush_credit(&mut self) -> Result<()> {
        self.socket.credit(&mut self.pending).await?;
        self.deadline = None;
        Ok(())
    }

    pub async fn input(&mut self, bytes: &[u8]) -> Result<()> {
        if !self.restored || bytes.is_empty() || bytes.len() > 65536 {
            return Err(Error::InvalidRequest);
        }
        self.socket
            .send(Message::Binary(bytes.to_vec().into()))
            .await
    }
    pub async fn set_palette(&mut self, palette: TerminalPalette) -> Result<()> {
        if !self.palette_supported {
            return Ok(());
        }
        if !self.restored {
            return Err(Error::InvalidRequest);
        }
        self.socket
            .json(json!({"type":"palette","palette":palette}))
            .await
    }

    pub async fn resize(&mut self, columns: u32, rows: u32) -> Result<()> {
        if !self.restored {
            return Err(Error::InvalidRequest);
        }
        self.socket
            .json(json!({"type":"resize","columns":columns.clamp(2,500),"rows":rows.clamp(1,300)}))
            .await
    }
    pub async fn decide(&mut self, accept: bool) -> Result<()> {
        if !self.restored {
            return Err(Error::InvalidRequest);
        }
        self.socket
            .json(json!({"type":if accept{"acceptHostKey"}else{"rejectHostKey"}}))
            .await
    }
    pub async fn close(mut self) -> Result<()> {
        self.socket.json(json!({"type":"close"})).await
    }
}

#[cfg(test)]
#[path = "credit_tests.rs"]
mod credit_tests;
