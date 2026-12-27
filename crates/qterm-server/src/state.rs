use crate::{
    auth::Auth,
    config::Config,
    error::{ApiError, Result},
};
use qterm_core::{
    application::{profile_service::ProfileService, workspace_service::WorkspaceService},
    infrastructure::{
        persistence::{
            json_credential_vault::JsonCredentialVault,
            json_known_host_repository::JsonKnownHostRepository,
            json_profile_repository::JsonProfileRepository,
            json_remote_shell_cache::JsonRemoteShellCache,
            json_workspace_repository::JsonWorkspaceRepository,
        },
        ssh::client::SshSessionManager,
    },
};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    sync::{Arc, Mutex},
};

pub struct ServerState {
    pub instance_id: String,
    pub sync_grant: Mutex<Option<crate::configuration_sync::Grant>>,
    pub access_log: Arc<crate::access_log::AccessLog>,
    pub workspace_runtime: Mutex<crate::workspace_runtime::Runtime>,
    pub retained: Mutex<HashMap<String, Arc<crate::retained_session::RetainedSession>>>,
    pub screen_worker: Arc<crate::screen_worker::ScreenWorker>,
    pub network: qterm_core::application::network_service::NetworkService<
        qterm_core::infrastructure::persistence::json_network_repository::JsonNetworkRepository,
    >,
    pub network_gate: tokio::sync::Mutex<()>,
    pub network_running: Mutex<HashMap<String, HashMap<String, String>>>,
    pub git: Arc<
        qterm_core::application::git_service::GitService<
            qterm_core::infrastructure::git_cli::SystemGitExecutor,
        >,
    >,
    pub git_observations: crate::git_observation::Observations,
    pub git_operations: Arc<tokio::sync::Semaphore>,
    pub config: Config,
    pub settings: crate::settings::ServerSettings,
    pub auth: Auth,
    pub vault_gate: tokio::sync::Mutex<()>,
    pub profiles: ProfileService<JsonProfileRepository>,
    pub workspaces: WorkspaceService<JsonWorkspaceRepository>,
    pub workspace_revision: Mutex<u64>,
    pub vault: Arc<crate::vault_events::ObservedVault>,
    pub credential_workflow:
        Mutex<qterm_core::application::credential_workflow::CredentialWorkflowState>,
    pub sessions: Arc<SshSessionManager>,
    pub local_sessions: Arc<qterm_core::infrastructure::local::pty::LocalSessionManager>,
    pub owners: Mutex<HashMap<String, String>>,
    pub pending_recovery: Mutex<Option<crate::vault::PendingRecovery>>,
    pub downloads: Mutex<HashMap<String, crate::transfers::Download>>,
    pub transfers: Arc<tokio::sync::Semaphore>,
    pub transfer_tasks: crate::transfer_lifecycle::Transfers,
    pub sockets: Arc<tokio::sync::Semaphore>,
    pub event_sockets: Arc<tokio::sync::Semaphore>,
    pub catalog_changes: tokio::sync::watch::Sender<qterm_protocol::events::CatalogChanges>,
    pub access_sockets: Arc<tokio::sync::Semaphore>,
    _data_lock: File,
}
pub fn lock_directory(root: &std::path::Path, create: bool) -> std::result::Result<File, String> {
    let lock = OpenOptions::new()
        .create(create)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("server.lock"))
        .map_err(|_| "Cannot open data lock. Check QTERM_DATA_DIR and permissions")?;
    fs2::FileExt::try_lock_exclusive(&lock)
        .map_err(|_| "Data directory is already in use. Stop the server first")?;
    Ok(lock)
}

impl ServerState {
    pub fn new(mut config: Config) -> std::result::Result<Arc<Self>, String> {
        std::fs::create_dir_all(&config.data).map_err(|_| "Cannot create data directory")?;
        config.data =
            std::fs::canonicalize(&config.data).map_err(|_| "Cannot resolve data directory")?;
        let lock = lock_directory(&config.data, true)?;
        if let Some(hash) = crate::login_password::store::load(&config.data)? {
            *config.password_hash.get_mut() = hash;
        }
        for name in ["data", "device", "cache", "cache/transfers"] {
            std::fs::create_dir_all(config.data.join(name))
                .map_err(|_| "Cannot initialize storage")?;
        }
        qterm_core::infrastructure::persistence::configuration_merge::FileConfigurationMergeStorage::recover(&config.data).map_err(str::to_owned)?;
        // The exclusive process lock makes stale transfer cleanup safe after a crash.
        for entry in std::fs::read_dir(config.data.join("cache/transfers"))
            .map_err(|_| "Cannot read transfer cache")?
        {
            let entry = entry.map_err(|_| "Cannot read transfer cache")?;
            if entry
                .file_type()
                .map_err(|_| "Cannot inspect transfer cache")?
                .is_dir()
            {
                std::fs::remove_dir_all(entry.path()).map_err(|_| "Cannot clean transfer cache")?;
            } else {
                std::fs::remove_file(entry.path()).map_err(|_| "Cannot clean transfer cache")?;
            }
        }
        let access_log = crate::access_log::AccessLog::new(config.data.join("logs/access"));
        let vault_path = config.data.join("data/secrets.vault");
        // Concurrent unit tests share a storage gate. Keep fixture setup shorter
        // than the presence timeout. Live tests exercise the production vault.
        #[cfg(test)]
        let vault = JsonCredentialVault::new_for_test(vault_path);
        #[cfg(not(test))]
        let vault = JsonCredentialVault::new(vault_path);
        Ok(Arc::new(Self {
            instance_id: uuid::Uuid::new_v4().to_string(),
            sync_grant: Default::default(),
            access_log: access_log.clone(),
            network: qterm_core::application::network_service::NetworkService::new(qterm_core::infrastructure::persistence::json_network_repository::JsonNetworkRepository::new(config.data.join("data/network-forwards.json"))),
            network_gate: Default::default(),
            network_running: Default::default(),
            git: Arc::new(qterm_core::application::git_service::GitService::new(qterm_core::infrastructure::git_cli::SystemGitExecutor::discover())),
            git_observations: Default::default(),
            git_operations: Arc::new(tokio::sync::Semaphore::new(4)),
            workspace_runtime: Default::default(),
            retained: Default::default(),
            screen_worker: Default::default(),
            settings: crate::settings::ServerSettings::new(&config.data),
            profiles: ProfileService::new(JsonProfileRepository::new(
                config.data.join("data/connections.json"),
            )),
            workspaces: WorkspaceService::new(JsonWorkspaceRepository::new(
                config.data.join("device/workspaces.json"),
            )),
            workspace_revision: Mutex::new(0),
            vault: Arc::new(crate::vault_events::ObservedVault::new(vault, access_log)),
            sessions: Arc::new(SshSessionManager::new(
                JsonKnownHostRepository::new(config.data.join("device/known-hosts.json")),
                JsonRemoteShellCache::new(config.data.join("cache/remote-shells.json")),
            )),
            downloads: Mutex::new(HashMap::new()),
            local_sessions: Default::default(),
            credential_workflow: Default::default(),
            transfers: Arc::new(tokio::sync::Semaphore::new(4)),
            transfer_tasks: Default::default(),
            auth: Auth::default(),
            vault_gate: tokio::sync::Mutex::new(()),
            owners: Mutex::new(HashMap::new()),
            pending_recovery: Mutex::new(None),
            sockets: Arc::new(tokio::sync::Semaphore::new(32)),
            event_sockets:Arc::new(tokio::sync::Semaphore::new(2)),
            catalog_changes:tokio::sync::watch::channel(Default::default()).0,
            access_sockets: Arc::new(tokio::sync::Semaphore::new(8)),
            config,
            _data_lock: lock,
        }))
    }
    pub fn authorize(&self, owner: &str, id: &str) -> Result<()> {
        if !self.auth.valid(owner) {
            return Err(ApiError::unauthorized());
        }
        if self
            .owners
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|value| value == owner || value == "single-user")
        {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }
    pub fn close_all(&self) {
        for (_, session) in self.retained.lock().unwrap().drain() {
            session.stop();
        }
        for (id, _) in self.owners.lock().unwrap().drain() {
            let _ = self.sessions.close(&id);
            let _ = self.local_sessions.close(&id);
        }
        self.clear_login_secrets();
    }
    pub fn clear_login_secrets(&self) {
        self.sync_grant.lock().unwrap().take();
        *self.pending_recovery.lock().unwrap() = None;
        *self.credential_workflow.lock().unwrap() = Default::default();
        self.downloads.lock().unwrap().clear();
        self.transfer_tasks.clear();
    }
}
