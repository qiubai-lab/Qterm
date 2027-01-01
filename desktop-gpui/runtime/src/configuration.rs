//! Each desktop build has its own locator. Explicit roots (including smoke tests) can never
//! change it. Changing location selects the next startup; it never moves data.
use crate::{
    Desktop,
    account::{Result, error},
};
use qterm_core::{
    application::configuration_merge::ConfigurationMergeService,
    domain::{
        auth::SecretText,
        configuration_merge::{MergeDetail, MergeOptions, MergeScan},
        settings::ConfigurationDirectory,
    },
    infrastructure::persistence::{
        configuration_gate, configuration_merge::FileConfigurationMergeStorage,
        directory_lease::DirectoryLease,
        json_settings_repository::JsonConfigurationDirectoryRepository as Location,
    },
    ports::settings_repository::ConfigurationDirectoryRepository,
};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::runtime::Handle;
type Service = ConfigurationMergeService<FileConfigurationMergeStorage>;

pub struct Source {
    pub scan: MergeScan,
    root: PathBuf,
    service: Service,
}
pub struct Prepared {
    pub changed: bool,
    pub details: Vec<MergeDetail>,
    source: Source,
    token: String,
}
impl Drop for Source {
    fn drop(&mut self) {
        self.service.cancel()
    }
}
fn configured(locator: &Path) -> io::Result<Option<PathBuf>> {
    let directory = Location::new(locator.to_owned()).load().map_err(|_| {
        io::Error::other("GPUI 配置位置文件不可用，请检查文件或使用 --config-dir 指定配置副本")
    })?;
    directory
        .map(|value| {
            dunce::canonicalize(value.path())
                .map_err(|_| io::Error::other("配置目录不存在或不可访问，请检查挂载状态"))
        })
        .transpose()
}

/// The application selects the profile at build time. A custom location only
/// applies to that profile, even when both editions run under the same account.
#[derive(Clone, Copy)]
pub struct DesktopProfile {
    directory: &'static str,
    locator: &'static str,
}

impl DesktopProfile {
    pub const DEVELOPMENT: Self = Self {
        directory: ".qterm-gpui-dev",
        locator: ".qterm-location.gpui.dev.json",
    };
    pub const PREVIEW: Self = Self {
        directory: ".qterm-gpui",
        locator: ".qterm-location.gpui.json",
    };

    fn home() -> io::Result<PathBuf> {
        dirs::home_dir().ok_or_else(|| io::Error::other("找不到用户目录"))
    }

    pub fn default_root(self) -> io::Result<PathBuf> {
        Ok(Self::home()?.join(self.directory))
    }

    pub fn open(self, handle: Handle) -> io::Result<Arc<Desktop>> {
        self.open_in(&Self::home()?, handle)
    }

    fn open_in(self, home: &Path, handle: Handle) -> io::Result<Arc<Desktop>> {
        Desktop::located(handle, home.join(self.locator), home.join(self.directory))
    }
}

impl Desktop {
    fn located(handle: Handle, locator: PathBuf, default: PathBuf) -> io::Result<Arc<Self>> {
        let active = configured(&locator)?.unwrap_or(default);
        Self::open_at(active, handle, Some(locator))
    }
    pub fn location_managed(&self) -> bool {
        self.locator.is_some()
    }
    pub fn next_directory(&self) -> Result<PathBuf> {
        match &self.locator {
            Some(locator) => Ok(configured(locator)
                .map_err(error)?
                .unwrap_or_else(|| self.root.clone())),
            None => Ok(self.root.clone()),
        }
    }
    pub fn change_location(&self, path: &Path) -> Result<PathBuf> {
        let _guard = configuration_gate::lock();
        let locator = self
            .locator
            .as_ref()
            .ok_or("命令行指定的配置目录不会改写默认位置")?;
        if !path.is_absolute() || !path.is_dir() {
            return Err("请选择已有的绝对目录".into());
        }
        let root = dunce::canonicalize(path).map_err(error)?;
        if root.to_str().is_none() {
            return Err("配置目录路径无法保存".into());
        }
        let _lease = if root != self.root {
            Some(DirectoryLease::acquire(&root).map_err(error)?)
        } else {
            None
        };
        let directory = ConfigurationDirectory::from_absolute_path(root.clone())
            .map_err(|_| "无效的配置目录")?;
        Location::new(locator.clone())
            .save(&directory)
            .map_err(|_| "无法写入 GPUI 配置位置")?;
        Ok(root)
    }
    fn ensure_active(&self) -> Result<()> {
        if self.next_directory()? != self.root {
            return Err("配置目录已更改，请重启后再合并".into());
        }
        Ok(())
    }
    pub fn scan(&self, source: &Path) -> Result<Source> {
        let _guard = configuration_gate::lock();
        self.ensure_active()?;
        let mut service = Service::new(FileConfigurationMergeStorage::new(
            self.root.clone(),
            self.vault.clone(),
        ));
        let scan = service.scan(source)?;
        Ok(Source {
            scan,
            root: self.root.clone(),
            service,
        })
    }
    /// Produce a new, independently usable root. Partial exports never replace
    /// previous backups, and stale cache and browser files are not copied.
    pub fn backup(&self, parent: &Path) -> Result<PathBuf> {
        let _guard = configuration_gate::lock();
        if !parent.is_absolute() || !parent.is_dir() {
            return Err("请选择备份位置".into());
        }
        let out = tempfile::Builder::new()
            .prefix("Qterm-backup-")
            .tempdir_in(parent)
            .map_err(error)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(out.path(), fs::Permissions::from_mode(0o700)).map_err(error)?;
        }
        for (folder, names) in [
            (
                "data",
                &["connections.json", "network-forwards.json", "secrets.vault"][..],
            ),
            (
                "device",
                &[
                    "known-hosts.json",
                    "workspaces.json",
                    "settings.json",
                    "appearance.json",
                    "font-preset-gpui.json",
                    "terminal.json",
                    "updates.json",
                    "notifications.json",
                    "notification-content.json",
                    "window-gpui.json",
                    "workspace-switch-gpui.json",
                    "onboarding-gpui.json",
                    "servers-gpui.json",
                    "remote-workspaces-gpui.json",
                ][..],
            ),
        ] {
            let dir = self.root.join(folder);
            if !fs::symlink_metadata(&dir).map_err(error)?.is_dir()
                || dunce::canonicalize(&dir).map_err(error)? != dir
            {
                return Err("无法备份链接目录".into());
            }
            let target = out.path().join(folder);
            fs::create_dir(&target).map_err(error)?;
            for file in names {
                copy_regular(&dir.join(file), &target.join(file)).map_err(error)?;
            }
        }
        Ok(out.keep())
    }
}
fn copy_regular(src: &Path, dest: &Path) -> io::Result<()> {
    const LIMIT: u64 = 128 * 1024 * 1024;
    let meta = match fs::symlink_metadata(src) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !meta.is_file() || meta.len() > LIMIT {
        return Err(io::Error::other("配置文件过大或不是普通文件"));
    }
    let mut input = fs::File::open(src)?.take(LIMIT + 1);
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options.open(dest)?;
    if io::copy(&mut input, &mut out)? != meta.len() {
        return Err(io::Error::other("配置文件已变化，请重新备份"));
    }
    out.sync_all()
}
pub struct Preview {
    pub changed: bool,
    pub details: Vec<MergeDetail>,
    pub token: String,
}

impl Source {
    fn check(&self, host: &Desktop) -> Result<()> {
        if self.root != host.root {
            return Err("目标配置目录已变化".into());
        }
        host.ensure_active()
    }
    pub fn preview_plan(
        &mut self,
        host: &Desktop,
        options: MergeOptions,
        password: Option<SecretText>,
    ) -> Result<Preview> {
        let _guard = configuration_gate::lock();
        self.check(host)?;
        let (token, plan) = self.service.preview(options, password)?;
        Ok(Preview {
            changed: plan.changed(),
            details: plan.details,
            token,
        })
    }
    pub fn commit_plan(&mut self, host: &Desktop, token: &str) -> Result<()> {
        let _guard = configuration_gate::lock();
        self.check(host)?;
        self.service.commit(token).map_err(str::to_owned)
    }
    pub fn preview(
        mut self,
        host: &Desktop,
        options: MergeOptions,
        password: Option<SecretText>,
    ) -> Result<Prepared> {
        let preview = self.preview_plan(host, options, password)?;
        Ok(Prepared {
            changed: preview.changed,
            details: preview.details,
            source: self,
            token: preview.token,
        })
    }
}
impl Prepared {
    pub fn commit(mut self, host: &Desktop) -> Result<()> {
        self.source.commit_plan(host, &self.token)
    }
}

#[cfg(test)]
mod tests;
