//! Native Qterm v2 transport. A client is bound to exactly one origin, one
//! in-memory cookie jar and one owner proof. It never serves or fetches HTML.
mod access;
mod configuration_sync;
mod device;
pub use device::DeviceKey;
mod events;
mod git;
mod http;
pub use git::Changes;
mod recovery;
mod socket;
mod terminal;
pub mod transfers;
mod workspace;
pub use workspace::{Bootstrap, WorkspaceSnapshot, WorkspaceWrite};

use reqwest::{Client as HttpClient, Url, cookie::Jar};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

pub use http::endpoint;
pub use reqwest::Method;
pub use terminal::{Channel, Open, Packet, Retained};
pub use tokio_util::sync::CancellationToken as Scope;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Anonymous,
    Occupied,
    Checking,
    Ready,
    Locked,
    Offline,
    Replaced,
    Expired,
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidEndpoint,
    Unencrypted,
    InvalidRequest,
    Unauthorized,
    Occupied,
    Locked,
    Cancelled,
    Initialization,
    Disconnected,
    Busy(Duration),
    Protocol,
    TooLarge,
    LocalFile,
    Server {
        status: u16,
        code: String,
        message: String,
    },
}
pub type Result<T> = std::result::Result<T, Error>;
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidEndpoint => "服务地址仅允许 HTTP 或 HTTPS、主机和端口",
            Self::Unencrypted => "非本机 HTTP 会明文发送凭证，默认仅允许 HTTPS",
            Self::InvalidRequest => "无效的服务器请求",
            Self::Unauthorized => "授权已过期，请重新登录",
            Self::Occupied => "当前服务有其他客户端在线",
            Self::Locked => "服务端工作区锁定中",
            Self::Cancelled => "连接已变更，操作已取消",
            Self::Initialization => "网络客户端初始化失败，请检查系统证书库和网络配置",
            Self::Busy(_) => "服务器连接繁忙，请稍后重试",
            Self::Disconnected => "服务器连接中断",
            Self::Protocol => "服务器协议不兼容或响应无效",
            Self::LocalFile => "本机文件写入失败",
            Self::TooLarge => "响应超过大小限制",
            Self::Server { message, .. } => message,
        })
    }
}
impl std::error::Error for Error {}

struct State {
    access: Access,
    key: Zeroizing<String>,
    ticket: Zeroizing<String>,
    device_trusted: bool,
    change_login_password: bool,
    terminal_palette: bool,
    data: Scope,
    instance: Option<String>,
    recovery: Arc<recovery::Recovery>,
    events: Option<Arc<events::Hub>>,
    visible: std::collections::HashSet<String>,
}

pub struct Client {
    endpoint: Url,
    client_id: String,
    client: HttpClient,
    jar: Arc<Jar>,
    state: Mutex<State>,
    cache: Mutex<workspace::Cache>,
    bootstrap_gate: tokio::sync::Mutex<()>,
    changes: watch::Sender<Access>,
    vault: watch::Sender<Option<serde_json::Value>>,
    shutdown: Scope,
    identity: String,
}

impl Client {
    pub fn new(address: &str, allow_cleartext: bool) -> Result<Arc<Self>> {
        let endpoint = endpoint(address, allow_cleartext)?;
        let jar = Arc::new(Jar::default());
        let identity = format!(
            "Qterm Desktop/{} ({}; {})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        let client = HttpClient::builder()
            .user_agent(identity.clone())
            .cookie_provider(jar.clone())
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(660))
            .build()
            .map_err(|_| Error::Initialization)?;
        let shutdown = CancellationToken::new();
        let data = shutdown.child_token();
        data.cancel();
        Ok(Arc::new(Self {
            endpoint,
            jar,
            client,
            identity,
            client_id: uuid::Uuid::new_v4().to_string(),
            cache: Default::default(),
            bootstrap_gate: Default::default(),
            state: Mutex::new(State {
                access: Access::Anonymous,
                key: Default::default(),
                ticket: Default::default(),
                device_trusted: false,
                change_login_password: false,
                terminal_palette: false,
                data,
                instance: None,
                recovery: Default::default(),
                events: None,
                visible: Default::default(),
            }),
            changes: watch::channel(Access::Anonymous).0,
            vault: watch::channel(None).0,
            shutdown,
        }))
    }
    pub fn origin(&self) -> String {
        self.endpoint.origin().ascii_serialization()
    }
    pub fn access(&self) -> Access {
        self.state.lock().unwrap().access
    }
    pub fn observe(&self) -> watch::Receiver<Access> {
        self.changes.subscribe()
    }
    pub fn vault_status(&self) -> watch::Receiver<Option<serde_json::Value>> {
        self.vault.subscribe()
    }

    /// Acquire a cancellation boundary that becomes permanently invalid at the
    /// next lock, takeover, disconnection or logout, even after the next unlock.
    pub fn scope(&self) -> Result<Scope> {
        let s = self.state.lock().unwrap();
        match s.access {
            Access::Ready => Ok(s.data.child_token()),
            Access::Locked => Err(Error::Locked),
            Access::Occupied => Err(Error::Occupied),
            Access::Offline => Err(Error::Disconnected),
            _ => Err(Error::Unauthorized),
        }
    }

    fn transition(&self, next: Access) {
        let mut state = self.state.lock().unwrap();
        if state.access == next || state.access == Access::Closed {
            return;
        }
        if matches!(state.access, Access::Replaced | Access::Expired) && next != Access::Closed {
            return;
        }
        state.data.cancel();
        if next == Access::Ready {
            state.data = self.shutdown.child_token();
        } else {
            state.recovery = Default::default();
            state.events = None;
            self.vault.send_replace(None);
        }
        if matches!(next, Access::Closed | Access::Expired | Access::Replaced) {
            *self.cache.lock().unwrap() = Default::default();
            state.key = Default::default();
            state.ticket = Default::default();
            self.shutdown.cancel();
        }
        state.access = next;
        self.changes.send_replace(next);
    }
    pub fn disconnect(&self) {
        self.transition(Access::Closed);
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        self.shutdown.cancel();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub html_url: String,
}

#[derive(serde::Deserialize)]
struct GithubReleaseResponse {
    tag_name: String,
    html_url: String,
}

/// Query GitHub Releases for the latest published tag of `repo` (e.g. `"qiubai-lab/Qterm"`).
pub async fn latest_github_release(
    repo: &str,
    user_agent: &str,
) -> std::result::Result<ReleaseInfo, String> {
    let client = HttpClient::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(user_agent)
        .build()
        .map_err(|_| "无法初始化网络客户端".to_owned())?;
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let response = client
        .get(&url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "网络连接失败，请稍后重试".to_owned())?;
    if !response.status().is_success() {
        return Err(format!(
            "更新服务返回异常状态 ({})",
            response.status().as_u16()
        ));
    }
    let body: GithubReleaseResponse = response
        .json()
        .await
        .map_err(|_| "无法解析版本信息".to_owned())?;
    Ok(ReleaseInfo {
        tag_name: body.tag_name,
        html_url: body.html_url,
    })
}

/// Compare two semver-like version strings (`1.0.4` vs `v1.1.0`) and return true when `latest` is newer.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let parse = |raw: &str| -> Option<(u64, u64, u64)> {
        let core = raw.trim().trim_start_matches(['v', 'V']);
        let core = core.split(['-', '+']).next().unwrap_or(core);
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next().unwrap_or("0").parse().ok()?;
        let patch = parts.next().unwrap_or("0").parse().ok()?;
        Some((major, minor, patch))
    };
    matches!((parse(current), parse(latest)), (Some(cur), Some(lat)) if lat > cur)
}

#[cfg(test)]
mod release_tests {
    use super::is_newer_version;

    #[test]
    fn compares_semver_tags_with_optional_prefix() {
        assert!(is_newer_version("1.0.4", "v1.0.5"));
        assert!(is_newer_version("1.0.4", "v1.1.0"));
        assert!(is_newer_version("1.0.4", "2.0.0"));
        assert!(!is_newer_version("1.0.4", "v1.0.4"));
        assert!(!is_newer_version("1.0.4", "v1.0.3"));
        assert!(!is_newer_version("1.0.4", "invalid"));
    }
}
