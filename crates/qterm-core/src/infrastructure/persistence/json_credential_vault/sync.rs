//! The transfer key is scoped to one authorized operation, never a vault key.
//! Authenticated transport is still required for authorization and key delivery.
use super::*;
use crate::domain::configuration_sync::{Data, Item, digest};
use std::collections::BTreeMap;

pub type Parcels = BTreeMap<String, Sealed>;
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub struct Sealed(Encrypted);
#[derive(Serialize, Deserialize, Clone)]
pub struct TransferKey([u8; 32]);
impl Drop for TransferKey {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.0);
    }
}
impl TransferKey {
    pub fn generate() -> Result<Self, CredentialError> {
        let mut key = Self([0; 32]);
        getrandom::fill(&mut key.0).map_err(|_| CredentialError::CryptoFailure)?;
        Ok(key)
    }
}
fn metadata(record: &CredentialRecord) -> Item {
    Item {
        id: record.id.clone(),
        name: record.name.clone(),
        data: Data::Credential {
            private: matches!(record.kind, KindRecord::PrivateKey),
            detail: record.detail.clone(),
            version: digest(record.encrypted.nonce.as_bytes()),
        },
    }
}
fn context(operation: &str, id: &str, private: bool) -> String {
    format!("qterm-sync-v1/{operation}/{private}/{id}")
}
impl JsonCredentialVault {
    pub(crate) fn sync_manifest(&self) -> Result<(String, Vec<Item>), CredentialError> {
        let document = self.document()?;
        Ok((
            digest(document.vault_id.as_bytes()),
            document.credentials.iter().map(metadata).collect(),
        ))
    }
    pub(crate) fn seal_selected(
        &self,
        operation: &str,
        ids: &[String],
        transfer: &TransferKey,
    ) -> Result<Parcels, CredentialError> {
        let document = self.document()?;
        let runtime = self.runtime();
        let key = runtime.data_key.as_deref().ok_or(CredentialError::Locked)?;
        let mut parcels = Parcels::new();
        let mut used = Vec::new();
        for id in ids {
            let r = document
                .credentials
                .iter()
                .find(|r| r.id == *id)
                .ok_or(CredentialError::CredentialNotFound)?;
            let plain = decrypt(
                key,
                &r.encrypted,
                credential_aad(&document.vault_id, id, r.kind.as_str()).as_bytes(),
            )?;
            let aad = context(operation, id, matches!(r.kind, KindRecord::PrivateKey));
            let sealed = encrypt(&transfer.0, &plain, aad.as_bytes(), &used)?;
            used.push(nonce_bytes(&sealed)?);
            if parcels.insert(id.clone(), Sealed(sealed)).is_some() {
                return Err(CredentialError::InvalidCredential);
            }
        }
        Ok(parcels)
    }
    pub(crate) fn import_selected(
        &self,
        operation: &str,
        changes: &[crate::domain::configuration_sync::Change],
        mut parcels: Parcels,
        transfer: &TransferKey,
    ) -> Result<BTreeMap<String, String>, CredentialError> {
        let mut document = self.document()?;
        let runtime = self.runtime();
        let key = runtime.data_key.as_deref().ok_or(CredentialError::Locked)?;
        let mut used = vec![nonce_bytes(&document.check)?];
        for item in &document.credentials {
            used.push(nonce_bytes(&item.encrypted)?);
        }
        let mut revisions = BTreeMap::new();
        for change in changes {
            let item = &change.item;
            let Data::Credential {
                private, detail, ..
            } = &item.data
            else {
                continue;
            };
            let sealed = parcels
                .remove(&change.from)
                .ok_or(CredentialError::InvalidCredential)?;
            let aad = context(operation, &change.from, *private);
            let plain = decrypt(&transfer.0, &sealed.0, aad.as_bytes())?;
            let kind = if *private {
                decode_key(&plain)?;
                KindRecord::PrivateKey
            } else {
                if plain.is_empty()
                    || plain.len() > 4096
                    || std::str::from_utf8(&plain).is_err()
                    || detail.is_some()
                {
                    return Err(CredentialError::InvalidCredential);
                }
                KindRecord::Password
            };
            if detail
                .as_ref()
                .is_some_and(|s| s.len() > 256 || s.chars().any(char::is_control))
                || item.name.chars().any(char::is_control)
            {
                return Err(CredentialError::InvalidCredential);
            }
            let encrypted = encrypt(
                key,
                &plain,
                credential_aad(&document.vault_id, &item.id, kind.as_str()).as_bytes(),
                &used,
            )?;
            used.push(nonce_bytes(&encrypted)?);
            let next = CredentialRecord {
                id: item.id.clone(),
                name: item.name.clone(),
                kind,
                detail: detail.clone(),
                encrypted,
            };
            revisions.insert(item.id.clone(), metadata(&next).revision());
            if let Some(old) = document.credentials.iter_mut().find(|r| r.id == item.id) {
                if old.kind.as_str() != kind.as_str() {
                    return Err(CredentialError::InvalidCredential);
                }
                *old = next;
            } else {
                document.credentials.push(next);
            }
        }
        if !parcels.is_empty() {
            return Err(CredentialError::InvalidCredential);
        }
        if !revisions.is_empty() {
            validate_document(&document)?;
            self.write(&document)?;
        }
        Ok(revisions)
    }
}
