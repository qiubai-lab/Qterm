//! Device signing keys live in the OS credential store, never the server book.
//! All calls are blocking. Serialize access and use isolated entries in smoke tests.
use keyring::{Entry, Error};
use qterm_client::DeviceKey;
use ring::digest::{Context, SHA256};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

const SERVICE: &str = "Qterm.ServerTrust.v1";
const UNAVAILABLE: &str = "无法访问系统凭据存储";
const MAX_AGE: u64 = qterm_protocol::device::TRUST_TTL.as_secs();

#[derive(Clone)]
pub struct DeviceStore {
    root: Arc<Path>,
    entries: Arc<Mutex<HashMap<String, Entry>>>,
    temporary: bool,
}

impl DeviceStore {
    pub fn new(root: &Path, temporary: bool) -> Self {
        Self {
            root: root.into(),
            entries: Default::default(),
            temporary,
        }
    }

    fn account(&self, origin: &str) -> String {
        let mut digest = Context::new(&SHA256);
        digest.update(self.root.as_os_str().as_encoded_bytes());
        digest.update(&[0]);
        digest.update(origin.as_bytes());
        digest
            .finish()
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn with_entry<T>(
        &self,
        origin: &str,
        run: impl FnOnce(&Entry) -> Result<T, Error>,
    ) -> Result<T, String> {
        let account = self.account(origin);
        let mut entries = self.entries.lock().unwrap();
        let entry = match entries.entry(account) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let entry = if self.temporary {
                    Entry::new_with_credential(Box::<keyring::mock::MockCredential>::default())
                } else {
                    Entry::new(SERVICE, e.key()).map_err(|_| UNAVAILABLE)?
                };
                e.insert(entry)
            }
        };
        run(entry).map_err(|_| UNAVAILABLE.to_owned())
    }

    pub fn remember(&self, origin: &str, key: &DeviceKey) -> Result<(), String> {
        let mut data = Zeroizing::new(Vec::with_capacity(40));
        data.extend_from_slice(&now().to_be_bytes());
        data.extend_from_slice(key.storage_bytes());
        self.with_entry(origin, |entry| entry.set_secret(&data))
    }

    pub fn lookup(&self, origin: &str) -> Result<Option<DeviceKey>, String> {
        self.with_entry(origin, |entry| {
            let data = match entry.get_secret() {
                Ok(bytes) => Zeroizing::new(bytes),
                Err(Error::NoEntry) => return Ok(None),
                Err(e) => return Err(e),
            };
            if let Some(key) = decode(&data, now()) {
                return Ok(Some(key));
            }
            entry.delete_credential()?;
            Ok(None)
        })
    }

    pub fn forget(&self, origin: &str) -> Result<(), String> {
        self.with_entry(origin, |entry| match entry.delete_credential() {
            Err(Error::NoEntry) => Ok(()),
            result => result,
        })
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn decode(data: &[u8], now: u64) -> Option<DeviceKey> {
    let created = u64::from_be_bytes(data.get(..8)?.try_into().ok()?);
    if now.checked_sub(created)? >= MAX_AGE {
        return None;
    }
    DeviceKey::from_storage(&data[8..]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_by_profile_port_and_scheme_with_no_plain_file() {
        let temp = tempfile::tempdir().unwrap();
        let store = DeviceStore::new(temp.path(), true);
        let other = DeviceStore::new(&temp.path().join("other"), true);
        let origin = "http://example.test:8080";
        assert_ne!(store.account(origin), other.account(origin));
        let key = DeviceKey::generate().unwrap();
        store.remember(origin, &key).unwrap();
        assert!(store.lookup("https://example.test:8080").unwrap().is_none());
        assert!(store.lookup("http://example.test").unwrap().is_none());
        let restored = store.lookup(origin).unwrap().unwrap();
        assert!(restored.storage_bytes() == key.storage_bytes());
        store.forget(origin).unwrap();
        assert!(store.lookup(origin).unwrap().is_none());
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0);
    }

    #[test]
    fn rejects_malformed_expired_and_future_entries() {
        let mut bytes = 50u64.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[1; 32]);
        assert!(decode(&bytes, 49).is_none());
        assert!(decode(&bytes, 50 + MAX_AGE - 1).is_some());
        assert!(decode(&bytes, 50 + MAX_AGE).is_none());
        assert!(decode(&bytes[..39], 50).is_none());
    }
}
