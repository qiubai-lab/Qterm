use super::{Endpoint, Host, Result, SessionPurpose};
use qterm_core::application::{error::ApplicationError, network_service::NetworkRuleInput};
use qterm_protocol::network::{NetworkRuleDto as Rule, NetworkRuleInputDto as Input};
use serde_json::json;
use std::collections::HashSet;

pub struct Rules {
    pub rows: Vec<Rule>,
    pub running: HashSet<String>,
}
pub enum Command {
    List,
    Save { input: Input, id: Option<String> },
    Delete(String),
    Start(String),
    Stop(String),
}

impl Endpoint {
    pub async fn network(&self, command: Command) -> Result<Rules> {
        self.check(SessionPurpose::Network)?;
        let ssh = self.ssh.as_ref().ok_or("请先选择 SSH 连接")?;
        let session = &ssh.session_id;
        let profile = &ssh.profile_id;
        if let Command::Save { input, .. } = &command
            && input.profile_id() != profile
        {
            return Err("规则与当前连接不匹配".into());
        }
        match &self.host {
            Host::Server(client, _) => {
                match command {
                    Command::List => {}
                    Command::Start(id) => {
                        client
                            .post("/network/start", json!({"sessionId":session,"ruleId":id}))
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                    Command::Stop(id) => {
                        client
                            .post("/network/stop", json!({"sessionId":session,"ruleId":id}))
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                    Command::Save {
                        input,
                        id: Some(id),
                    } => {
                        client
                            .put(&format!("/network/rules/{id}"), json!(input))
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                    Command::Save { input, id: None } => {
                        client
                            .post("/network/rules", json!(input))
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                    Command::Delete(id) => {
                        client
                            .delete(&format!("/network/rules/{id}"))
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                }
                self.check(SessionPurpose::Network)?;
                let value = client
                    .get("/network/rules")
                    .await
                    .map_err(|e| e.to_string())?;
                let mut rows: Vec<Rule> =
                    serde_json::from_value(value).map_err(|_| "无效的网络规则")?;
                rows.retain(|r| match r {
                    Rule::Local { profile_id, .. }
                    | Rule::Remote { profile_id, .. }
                    | Rule::Socks5 { profile_id, .. } => profile_id == profile,
                });
                let current = client
                    .sessions()
                    .await
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .find(|s| {
                        s.session_id == *session
                            && s.kind == "network"
                            && s.profile_id.as_ref() == Some(profile)
                    })
                    .ok_or("网络会话已断开")?;
                let running = current
                    .rule_states
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(_, v)| *v == "running")
                    .map(|(key, _)| key.clone())
                    .collect();
                Ok(Rules { rows, running })
            }
            Host::Desktop(host) => {
                let mut active = host.forwarding.lock().await;
                let existing = |id: &str| {
                    let rule = host.network.get(id).map_err(|e| e.to_string())?;
                    if rule.profile_id().as_str() != profile {
                        return Err("规则属于其他连接".to_owned());
                    }
                    Ok(rule)
                };
                let editable = |id: &str| {
                    if active.contains_key(id) {
                        return Err("请先停止正在运行的规则".into());
                    }
                    existing(id)
                };
                match command {
                    Command::List => {}
                    Command::Save { input, id } => {
                        host.profiles.route(profile).map_err(|e| e.to_string())?;
                        let input = NetworkRuleInput::try_from(input).map_err(|e| e.to_string())?;
                        match id {
                            Some(id) => {
                                editable(&id)?;
                                host.network.update(&id, input)
                            }
                            None => host.network.create(input),
                        }
                        .map_err(|e| e.to_string())?;
                    }
                    Command::Delete(id) => {
                        editable(&id)?;
                        host.network.delete(&id).map_err(|e| e.to_string())?;
                    }
                    Command::Start(id) => {
                        let rule = editable(&id)?;
                        host.ssh
                            .start_network_rule(session, id.clone(), profile, rule.kind().clone())
                            .await
                            .map_err(|_| "无法启动转发，请检查端口、监听地址与 SSH 权限")?;
                        active.insert(id, session.to_owned());
                    }
                    Command::Stop(id) => {
                        if active.get(&id) != Some(session) {
                            return Err("规则未在此面板运行".into());
                        }
                        host.ssh
                            .stop_network_rule(session, id.clone())
                            .await
                            .map_err(|_| "无法停止转发")?;
                        active.remove(&id);
                    }
                }
                let rows = host
                    .network
                    .list(Some(profile))
                    .map_err(|e: ApplicationError| e.to_string())?
                    .iter()
                    .map(Rule::from)
                    .collect();
                let running = active
                    .iter()
                    .filter(|(_, s)| *s == session)
                    .map(|(id, _)| id.clone())
                    .collect();
                Ok(Rules { rows, running })
            }
        }
    }
}
