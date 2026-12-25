use crate::domain::credential::{CredentialError, RecoveryKeyFile};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};
use zeroize::Zeroizing;

const MAX_RECOVERY_FILE_BYTES: u64 = 4 * 1024;

fn recovery_file_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

pub fn write_recovery_file(path: &Path, recovery: &RecoveryKeyFile) -> Result<(), CredentialError> {
    let mut file = recovery_file_options()
        .open(path)
        .map_err(|_| CredentialError::RecoveryFileStorageUnavailable)?;
    let result = file
        .write_all(recovery.expose())
        .and_then(|()| file.sync_all())
        .map_err(|_| CredentialError::RecoveryFileStorageUnavailable);
    drop(file);
    if result.is_err() {
        remove_uncommitted_recovery_file(path);
    }
    result
}

pub fn read_recovery_file(path: &Path) -> Result<RecoveryKeyFile, CredentialError> {
    let file = File::open(path).map_err(|_| CredentialError::RecoveryFileStorageUnavailable)?;
    let metadata = file
        .metadata()
        .map_err(|_| CredentialError::RecoveryFileStorageUnavailable)?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_RECOVERY_FILE_BYTES {
        return Err(CredentialError::InvalidRecoveryFile);
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(metadata.len() as usize));
    file.take(MAX_RECOVERY_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| CredentialError::RecoveryFileStorageUnavailable)?;
    if bytes.len() as u64 > MAX_RECOVERY_FILE_BYTES {
        return Err(CredentialError::InvalidRecoveryFile);
    }
    Ok(RecoveryKeyFile::new(bytes.to_vec()))
}

pub fn remove_uncommitted_recovery_file(path: &Path) {
    let _ = fs::remove_file(path);
}
