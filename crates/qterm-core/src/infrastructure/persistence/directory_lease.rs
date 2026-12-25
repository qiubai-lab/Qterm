//! Desktop processes hold this lock for the complete lifetime of their repositories.
//! The file is intentionally not removed on release (avoid unlink/recreate races).
use std::{fs::File, io, path::Path};

pub struct DirectoryLease {
    _lock: File,
}

impl DirectoryLease {
    pub fn acquire(root: &Path) -> io::Result<Self> {
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join(".qterm-desktop.lock"))?;
        lock.try_lock().map_err(|err| match err {
            std::fs::TryLockError::WouldBlock => io::Error::new(
                io::ErrorKind::WouldBlock,
                "配置目录正由另一个 Qterm 窗口使用，请先退出该应用",
            ),
            std::fs::TryLockError::Error(e) => e,
        })?;
        Ok(Self { _lock: lock })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_desktop_can_mutate_the_same_root() {
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let first = DirectoryLease::acquire(root.path()).unwrap();
        assert!(DirectoryLease::acquire(root.path()).is_err());
        let _second = DirectoryLease::acquire(other.path()).unwrap();
        drop(first);
        DirectoryLease::acquire(root.path()).unwrap();
    }
}
