//! Presence owns the access socket independently of individual terminal sessions.
//! Takeover always requires a separate caller action.
use crate::{Access, Client, Error, Method, Result, socket::Socket};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::time::{sleep, timeout};
use zeroize::Zeroizing;

impl Client {
    pub async fn login(self: &Arc<Self>, password: Zeroizing<String>) -> Result<Access> {
        self.login_with_enrollment(password, None).await
    }
    pub async fn login_with_enrollment(
        self: &Arc<Self>,
        password: Zeroizing<String>,
        device: Option<&crate::DeviceKey>,
    ) -> Result<Access> {
        if self.access() != Access::Anonymous {
            return Err(Error::InvalidRequest);
        }
        let body = json!({"password":password.as_str(),"clientId":self.client_id});
        let mut request = self
            .request(Method::POST, "/login")?
            .timeout(Duration::from_secs(25))
            .json(&body);
        if let Some(device) = device {
            request = request.header(qterm_protocol::device::ENROLL_HEADER, device.public()?);
        }
        let response = self
            .exchange(request, &self.shutdown, false)
            .await
            .map_err(|error| match error {
                Error::Server { status: 404, .. } => Error::Protocol,
                other => other,
            })?;
        self.admit(response).await
    }
    pub async fn takeover(self: &Arc<Self>) -> Result<Access> {
        if self.access() != Access::Occupied {
            return Err(Error::InvalidRequest);
        }
        let ticket = std::mem::take(&mut self.state.lock().unwrap().ticket);
        if ticket.is_empty() {
            return Err(Error::InvalidRequest);
        }
        let body = json!({"ticket":ticket.as_str(),"clientId":self.client_id});
        let response = self
            .control(Method::POST, "/access/takeover", body, false)
            .await?;
        self.admit(response).await
    }
    pub(crate) async fn admit(self: &Arc<Self>, value: Value) -> Result<Access> {
        if value["authenticated"] == false {
            let ticket = value["takeoverTicket"].as_str().ok_or(Error::Protocol)?;
            self.state.lock().unwrap().ticket = Zeroizing::new(ticket.to_owned());
            self.transition(Access::Occupied);
            return Ok(Access::Occupied);
        }
        if value["authenticated"] != true {
            return Err(Error::Protocol);
        }
        let key = value["accessKey"]
            .as_str()
            .filter(|v| !v.is_empty())
            .ok_or(Error::Protocol)?;
        {
            let mut state = self.state.lock().unwrap();
            state.key = Zeroizing::new(key.to_owned());
            state.device_trusted = value["trustedDevice"] == true;
        }
        self.transition(Access::Checking);
        let socket = self.attach_presence().await?;
        tokio::spawn(maintain(Arc::downgrade(self), socket));
        Ok(self.access())
    }
    async fn attach_presence(&self) -> Result<Socket> {
        let mut socket = self
            .socket("/access", json!({"version":qterm_protocol::remote::VERSION, "capabilities":qterm_protocol::remote::REQUIRED}), self.shutdown.child_token())
            .await?;
        let event = timeout(Duration::from_secs(10), socket.value())
            .await
            .map_err(|_| Error::Disconnected)??;
        if event["type"] == "revoked" {
            self.revoked(&event);
            return Err(Error::Unauthorized);
        }
        let ready: qterm_protocol::remote::Ready =
            serde_json::from_value(event).map_err(|_| Error::Protocol)?;
        if !ready.supported() {
            return Err(Error::Protocol);
        }
        {
            let mut state = self.state.lock().unwrap();
            if state
                .instance
                .as_ref()
                .is_some_and(|id| id != &ready.instance_id)
            {
                return Err(Error::Protocol);
            }
            state.change_login_password = ready
                .capabilities
                .iter()
                .any(|name| name == qterm_protocol::remote::CHANGE_LOGIN_PASSWORD);
            state.terminal_palette = ready
                .capabilities
                .iter()
                .any(|name| name == qterm_protocol::remote::TERMINAL_PALETTE);
            state.instance = Some(ready.instance_id);
        }
        self.transition(if ready.locked {
            Access::Locked
        } else {
            Access::Ready
        });
        Ok(socket)
    }

    pub fn supports_password_change(&self) -> bool {
        self.state.lock().unwrap().change_login_password
    }

    pub fn supports_terminal_palette(&self) -> bool {
        self.state.lock().unwrap().terminal_palette
    }

    pub async fn change_login_password(
        &self,
        old_password: &str,
        master_password: &str,
        new_password: &str,
    ) -> Result<()> {
        let scope = self.scope()?;
        crate::endpoint(&self.origin(), false)?;
        if !self.supports_password_change() {
            return Err(Error::Protocol);
        }
        let request = self
            .request(Method::PUT, qterm_protocol::remote::PASSWORD)?
            .json(&qterm_protocol::remote::ChangeLoginPassword {
                old_password,
                master_password,
                new_password,
            });
        self.exchange(request, &scope, true).await?;
        self.device_key_removed();
        Ok(())
    }

    async fn read_lock(&self) -> Result<Access> {
        let response = self
            .control(Method::GET, "/terminal-lock", Value::Null, true)
            .await?;
        let state = if response["locked"].as_bool().ok_or(Error::Protocol)? {
            Access::Locked
        } else {
            Access::Ready
        };
        self.transition(state);
        Ok(self.access())
    }
    fn revoked(&self, event: &Value) {
        self.transition(if event["reason"] == "sessionReplaced" {
            Access::Replaced
        } else {
            Access::Expired
        });
    }
    pub async fn lock(&self) -> Result<()> {
        if self.access() != Access::Ready {
            return Err(Error::Locked);
        }
        self.transition(Access::Checking);
        let response = self
            .control(Method::POST, "/terminal-lock/lock", Value::Null, true)
            .await;
        if matches!(response.as_ref(),Ok(v) if v["locked"]==true) {
            self.transition(Access::Locked);
            Ok(())
        } else {
            // The server may have committed the lock even if the response was lost.
            let _ = self.read_lock().await;
            Err(response.err().unwrap_or(Error::Protocol))
        }
    }

    pub async fn unlock(&self, password: Zeroizing<String>) -> Result<()> {
        if self.access() != Access::Locked {
            return Err(Error::InvalidRequest);
        }
        let value = self
            .control(
                Method::POST,
                "/terminal-lock/unlock",
                json!({"masterPassword":password.as_str()}),
                true,
            )
            .await?;
        if value["locked"] != false {
            return Err(Error::Locked);
        }
        if self.read_lock().await? == Access::Ready {
            Ok(())
        } else {
            Err(Error::Locked)
        }
    }

    pub async fn logout(&self) -> Result<()> {
        self.end_session(false).await
    }

    pub async fn leave(&self) -> Result<()> {
        self.end_session(self.device_trusted()).await
    }

    async fn end_session(&self, keep_device: bool) -> Result<()> {
        self.transition(Access::Checking);
        // A successful logout can broadcast "revoked" before its HTTP 204.
        // Data and presence are cancelled immediately. Only this request keeps
        // its own short lifetime so the caller receives the actual result.
        let mut request = self
            .request(Method::POST, "/logout")?
            .timeout(Duration::from_secs(15));
        if keep_device {
            request = request.header(qterm_protocol::device::KEEP_HEADER, "1");
        }
        let result = self.exchange(request, &crate::Scope::new(), true).await;
        self.disconnect();
        result.map(|_| ())
    }

    async fn resume(&self) -> Result<Socket> {
        let value = self
            .control(Method::POST, "/access/resume", self.proof(), true)
            .await?;
        if value["authenticated"] != true {
            self.transition(Access::Replaced);
            return Err(Error::Occupied);
        }
        let key = value["accessKey"].as_str().ok_or(Error::Protocol)?;
        self.state.lock().unwrap().key = Zeroizing::new(key.to_owned());
        self.attach_presence().await
    }
}

async fn maintain(weak: Weak<Client>, mut socket: Socket) {
    loop {
        let event = socket.value().await;
        let Some(client) = weak.upgrade() else { return };
        if client.shutdown.is_cancelled() {
            return;
        }
        match event {
            Ok(value) => match value["type"].as_str() {
                Some("revoked") => {
                    client.revoked(&value);
                    return;
                }
                Some("terminalLock") => {
                    if value["locked"] == true {
                        client.transition(Access::Locked);
                    } else if client.read_lock().await.is_err() {
                        client.transition(Access::Checking);
                    }
                }
                Some("vaultStatus") if client.access() == Access::Ready => {
                    client.vault.send_replace(Some(value["status"].clone()));
                }
                _ => {}
            },
            Err(_) => {
                client.transition(Access::Offline);
                let scope = client.shutdown.clone();
                drop(client);
                let mut delay = 1;
                loop {
                    tokio::select! {
                        _=scope.cancelled()=>return,
                        _=sleep(crate::recovery::jitter(Duration::from_secs(delay)))=>{}
                    }
                    let Some(client) = weak.upgrade() else { return };
                    match client.resume().await {
                        Ok(new_socket) => {
                            socket = new_socket;
                            break;
                        }
                        Err(Error::Unauthorized | Error::Occupied | Error::Protocol) => {
                            client.transition(Access::Expired);
                            return;
                        }
                        Err(_) => delay = (delay * 2).min(15),
                    }
                }
            }
        }
    }
}
