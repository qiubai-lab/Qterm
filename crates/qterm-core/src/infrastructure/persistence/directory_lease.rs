//! Desktop processes hold this lock for the complete lifetime of their repositories.
//! The file is intentionally not removed on release (avoid unlink/recreate races).
use std::{fs::File, io, path::Path};

pub struct DirectoryLease {
    lock: File,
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
        Ok(Self { lock })
    }
}

impl Drop for DirectoryLease {
    fn drop(&mut self) {
        // Closing our handle alone can leave the lock held by a duplicate
        // inherited during a concurrent process launch.
        let _ = self.lock.unlock();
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

    #[test]
    fn a_duplicate_handle_does_not_delay_reopening_a_closed_profile() {
        let root = tempfile::tempdir().unwrap();
        let lease = DirectoryLease::acquire(root.path()).unwrap();
        let duplicate = lease.lock.try_clone().unwrap();
        assert!(matches!(
            DirectoryLease::acquire(root.path()),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock
        ));
        drop(lease);
        let _reopened = DirectoryLease::acquire(root.path()).unwrap();
        drop(duplicate);
    }
}
