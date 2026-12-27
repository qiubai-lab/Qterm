//! The auth directory is the migration marker. Publish it together with the first
//! record. Once it exists, a missing or unreadable record must never enable the seed.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Read, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const FILE: &str = "login-password.json";
const INVALID: &str = "Invalid login password state. Stop the server and run reset-password";
const WRITE_ERROR: &str = "Cannot save login password. Check QTERM_DATA_DIR and permissions";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Record {
    version: u8,
    changed_at: u64,
    credential: Credential,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Credential {
    Initial,
    Hash(String),
}

fn has_directory(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(info) if info.is_dir() => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        _ => Err(INVALID.into()),
    }
}

pub fn load(root: &Path) -> Result<Option<String>, String> {
    let dir = root.join("auth");
    if !has_directory(&dir)? {
        return Ok(None);
    }
    let path = dir.join(FILE);
    if !fs::symlink_metadata(&path).is_ok_and(|i| i.is_file() && i.len() <= 8192) {
        return Err(INVALID.into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(8193).read_to_end(&mut bytes))
        .map_err(|_| INVALID)?;
    let record: Record = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    if record.version != 1 || bytes.len() > 8192 {
        return Err(INVALID.into());
    }
    match record.credential {
        Credential::Initial => Ok(None),
        Credential::Hash(hash) => {
            super::validate_hash(&hash).map_err(|_| INVALID)?;
            Ok(Some(hash))
        }
    }
}

pub fn save(root: &Path, credential: Credential) -> Result<(), String> {
    let record = Record {
        version: 1,
        changed_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        credential,
    };
    let dir = root.join("auth");
    let staging = if has_directory(&dir)? {
        None
    } else {
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        Some(
            builder
                .prefix(".auth-")
                .tempdir_in(root)
                .map_err(|_| WRITE_ERROR)?,
        )
    };
    let target = staging.as_ref().map_or(dir.as_path(), |d| d.path());
    let mut temp = tempfile::NamedTempFile::new_in(target).map_err(|_| WRITE_ERROR)?;
    serde_json::to_writer(&mut temp, &record).map_err(|_| WRITE_ERROR)?;
    temp.flush()
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|_| WRITE_ERROR)?;
    temp.persist(target.join(FILE)).map_err(|_| WRITE_ERROR)?;
    #[cfg(unix)]
    sync_dir(target);
    if let Some(staging) = staging {
        fs::rename(staging.path(), &dir).map_err(|_| WRITE_ERROR)?;
        #[cfg(unix)]
        sync_dir(root);
    }
    Ok(())
}

// A successful rename is already visible. Do not report a rollback if the
// filesystem does not support directory fsync.
#[cfg(unix)]
fn sync_dir(path: &Path) {
    if fs::File::open(path)
        .and_then(|file| file.sync_all())
        .is_err()
    {
        eprintln!("Could not sync login password directory");
    }
}
