use crate::{Session, transport};
use qterm_core::{
    application::{
        credential_lifecycle::CredentialLifecycle, error::ApplicationError,
        git_service::GitService, network_service::NetworkService, profile_service::ProfileService,
        session_route::prepare_route, workspace_service::WorkspaceService,
    },
    domain::{
        auth::AuthRequest,
        credential::CredentialMaterial,
        session::{InitialDirectory, TerminalSize},
    },
    infrastructure::{
        git_cli::SystemGitExecutor,
        local::pty::LocalSessionManager,
        persistence::{
            configuration_merge::FileConfigurationMergeStorage, directory_lease::DirectoryLease,
            json_appearance_settings_repository::JsonAppearanceSettingsRepository,
            json_credential_vault::JsonCredentialVault,
            json_known_host_repository::JsonKnownHostRepository,
            json_network_repository::JsonNetworkRepository,
            json_profile_repository::JsonProfileRepository,
            json_remote_shell_cache::JsonRemoteShellCache,
            json_settings_repository::JsonSettingsRepository,
            json_terminal_settings_repository::JsonTerminalSettingsRepository,
            json_update_settings_repository::JsonUpdateSettingsRepository,
            json_workspace_repository::JsonWorkspaceRepository,
        },
        ssh::client::{SessionConnectRequest, SessionPurpose, SshSessionManager},
    },
    ports::settings_repository::TerminalSettingsRepository,
};
use qterm_terminal::{Role, Size};
use std::{fs, io, path::PathBuf, sync::Arc};
use tokio::runtime::Handle;

pub enum Target {
    Local {
        directory: Option<PathBuf>,
    },
    Ssh {
        profile_id: String,
        auth: Option<AuthRequest>,
        directory: Option<String>,
    },
}
impl Target {
    pub fn local() -> Self {
        Self::Local { directory: None }
    }
}

/// One leased configuration root, shared by all local desktop services.
pub struct Desktop {
    pub root: PathBuf,
    pub(crate) locator: Option<PathBuf>,
    pub profiles: ProfileService<JsonProfileRepository>,
    pub workspaces: WorkspaceService<JsonWorkspaceRepository>,
    pub credentials: CredentialLifecycle<JsonCredentialVault>,
    pub vault: JsonCredentialVault,
    pub terminal: JsonTerminalSettingsRepository,
    pub appearance: JsonAppearanceSettingsRepository,
    pub security: JsonSettingsRepository,
    pub updates: JsonUpdateSettingsRepository,
    pub network: NetworkService<JsonNetworkRepository>,
    pub(crate) forwarding: tokio::sync::Mutex<std::collections::HashMap<String, String>>,
    pub git: GitService<SystemGitExecutor>,
    pub ssh: Arc<SshSessionManager>,
    pub local: LocalSessionManager,
    pub handle: Handle,
    _lease: DirectoryLease,
}

impl Desktop {
    pub fn open(root: PathBuf, handle: Handle) -> io::Result<Arc<Self>> {
        Self::open_at(root, handle, None)
    }
    pub(crate) fn open_at(
        root: PathBuf,
        handle: Handle,
        locator: Option<PathBuf>,
    ) -> io::Result<Arc<Self>> {
        if !root.is_absolute() {
            return Err(io::Error::other("需要绝对配置路径"));
        }
        fs::create_dir_all(&root)?;
        let root = dunce::canonicalize(root)?;
        let lease = DirectoryLease::acquire(&root)?;
        let data = root.join("data");
        let device = root.join("device");
        let cache = root.join("cache");
        for folder in [&data, &device, &cache] {
            fs::create_dir_all(folder)?;
        }
        FileConfigurationMergeStorage::recover(&root).map_err(io::Error::other)?;
        let vault = JsonCredentialVault::new(data.join("secrets.vault"));
        Ok(Arc::new(Self {
            profiles: ProfileService::new(JsonProfileRepository::new(
                data.join("connections.json"),
            )),
            workspaces: WorkspaceService::new(JsonWorkspaceRepository::new(
                device.join("workspaces.json"),
            )),
            credentials: CredentialLifecycle::new(vault.clone()),
            vault,
            appearance: JsonAppearanceSettingsRepository::new(device.join("appearance.json")),
            terminal: JsonTerminalSettingsRepository::new(device.join("terminal.json")),
            security: JsonSettingsRepository::new(device.join("settings.json")),
            updates: JsonUpdateSettingsRepository::new(device.join("updates.json")),
            forwarding: Default::default(),
            network: NetworkService::new(JsonNetworkRepository::new(
                data.join("network-forwards.json"),
            )),
            git: GitService::new(SystemGitExecutor::discover()),
            ssh: Arc::new(SshSessionManager::new(
                JsonKnownHostRepository::new(device.join("known-hosts.json")),
                JsonRemoteShellCache::new(cache.join("remote-shells.json")),
            )),
            local: LocalSessionManager::default(),
            root,
            handle,
            locator,
            _lease: lease,
        }))
    }

    pub fn connect(self: &Arc<Self>, target: Target, size: Size) -> io::Result<Session> {
        self.connect_for(target, size, SessionPurpose::Terminal)
    }
    pub fn connect_for(
        self: &Arc<Self>,
        target: Target,
        size: Size,
        purpose: SessionPurpose,
    ) -> io::Result<Session> {
        self.connect_with_palette(target, size, purpose, Default::default())
    }
    pub fn connect_with_palette(
        self: &Arc<Self>,
        target: Target,
        size: Size,
        purpose: SessionPurpose,
        palette: qterm_terminal::Palette,
    ) -> io::Result<Session> {
        if matches!(target, Target::Local { .. }) && purpose != SessionPurpose::Terminal {
            return Err(io::Error::other("本机工具不启动终端"));
        }
        let (session, driver) = Session::create_with_palette(Role::Desktop, size, palette)?;
        self.handle
            .spawn(transport::run(self.clone(), target, size, driver, purpose));
        Ok(session)
    }

    pub fn resolve_auth(&self, id: &str) -> Result<AuthRequest, ApplicationError> {
        Ok(match self.credentials.load(id)? {
            CredentialMaterial::Password(value) => AuthRequest::Password(value),
            CredentialMaterial::PrivateKey { data, passphrase } => {
                AuthRequest::PrivateKeyData { data, passphrase }
            }
        })
    }

    pub fn request(
        &self,
        profile_id: String,
        auth: Option<AuthRequest>,
        directory: Option<String>,
        size: Size,
        purpose: SessionPurpose,
    ) -> Result<SessionConnectRequest, String> {
        use qterm_core::domain::profile::AuthPreference;
        let profiles = self
            .profiles
            .route(&profile_id)
            .map_err(|e| e.to_string())?;
        let target = profiles.last().ok_or("未找到 SSH 连接")?;
        let auth = match auth {
            Some(auth) => auth,
            None if target.auth_preference() == AuthPreference::SshAgent => AuthRequest::SshAgent,
            None => self
                .resolve_auth(target.credential_id().ok_or("此连接需要输入密码")?.as_str())
                .map_err(|e| e.to_string())?,
        };
        let route =
            prepare_route(profiles, auth, |id| self.resolve_auth(id)).map_err(|e| e.to_string())?;
        let settings = self
            .terminal
            .load()
            .map_err(|_| "无法读取终端设置")?
            .unwrap_or_default();
        let shell = purpose == SessionPurpose::Terminal;
        Ok(SessionConnectRequest {
            route,
            purpose,
            profile_id: Some(profile_id),
            terminal_size: if shell {
                Some(
                    TerminalSize::new(size.columns as _, size.rows as _)
                        .map_err(|_| "无效终端尺寸")?,
                )
            } else {
                None
            },
            initial_directory: directory.and_then(InitialDirectory::new),
            remote_shell_integration_enabled: shell && settings.remote_shell_integration_enabled,
            history_free_bash_enabled: shell && settings.history_free_bash_enabled,
            terminal_output: Arc::new(|_| {}),
        })
    }
}
