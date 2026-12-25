use super::{Action, Item, Kind, Outcome, Result, SecuritySettings};
use crate::{
    Desktop,
    account::{error, secret_error},
};
use qterm_core::{
    application::{
        credential_lifecycle::{LockReason, LockSchedule},
        error::ApplicationError,
    },
    domain::{
        auth::{SecretBytes, SecretText},
        credential::{
            CredentialKind, CredentialMaterial, GeneratedPrivateKeyComment, RecoveryKeyFile,
        },
    },
    infrastructure::{
        persistence::recovery_file::{
            read_recovery_file, remove_uncommitted_recovery_file, write_recovery_file,
        },
        ssh::{
            auth::{generate_private_key_bytes, load_private_key_bytes},
            key_file::{private_key_algorithm_name, read_private_key},
        },
    },
};
use std::sync::Arc;
impl Desktop {
    pub fn schedule_lock(self: &Arc<Self>, schedule: Option<LockSchedule>) {
        let Some(schedule) = schedule else { return };
        let weak = Arc::downgrade(self);
        self.handle.spawn(async move {
            tokio::time::sleep(schedule.delay).await;
            if let Some(h) = weak.upgrade() {
                h.credentials.lock_if_generation(schedule.generation);
            }
        });
    }
}
pub(super) fn apply(
    h: &Arc<Desktop>,
    action: Action,
    settings: SecuritySettings,
) -> Result<Outcome> {
    let v = &h.credentials;
    match action {
        Action::View => {
            let status = v.status().map_err(secret_error)?;
            // Older vaults are uninitialized from this version's perspective.
            // Do not offer the setup flow while a legacy file is present.
            if status.legacy {
                return Ok(Outcome::Locked { legacy: true });
            }
            if !status.initialized {
                return Ok(Outcome::Empty);
            }
            if !status.unlocked {
                return Ok(Outcome::Locked { legacy: false });
            }
            let items = v
                .list()
                .map_err(secret_error)?
                .into_iter()
                .map(|c| Item {
                    id: c.id.as_str().into(),
                    name: c.name,
                    kind: match c.kind {
                        CredentialKind::Password => Kind::Password,
                        CredentialKind::PrivateKey => Kind::PrivateKey,
                    },
                    detail: c.detail,
                })
                .collect();
            return Ok(Outcome::Items(items));
        }
        Action::SetPassword {
            current,
            replacement,
            password,
        } => {
            let old = current
                .as_deref()
                .map(read_recovery_file)
                .transpose()
                .map_err(secret_error)?;
            let new = match &old {
                Some(key) => v.prepare_recovery_reset(RecoveryKeyFile::new(key.expose().to_vec())),
                None => v.prepare_initial_recovery(),
            }
            .map_err(secret_error)?;
            write_recovery_file(&replacement, &new).map_err(secret_error)?;
            let result = match old {
                Some(old) => v.reset_master_password(old, new, password, settings),
                None => v.initialize(password, new, settings),
            };
            match result {
                Ok(schedule) => h.schedule_lock(schedule),
                Err(e) => {
                    remove_uncommitted_recovery_file(&replacement);
                    return Err(secret_error(e));
                }
            }
        }
        Action::Unlock(password) => {
            h.schedule_lock(v.unlock(password, settings).map_err(secret_error)?)
        }
        Action::Lock => {
            v.lock(LockReason::Manual);
        }
        Action::Change(old, new) => h.schedule_lock(
            v.change_master_password(old, new, settings)
                .map_err(secret_error)?,
        ),
        Action::Clear(_) => {
            h.profiles
                .clear_all_credential_references()
                .map_err(error)?;
            v.clear().map_err(secret_error)?;
        }
        Action::Delete(id) => {
            v.delete(&id).map_err(secret_error)?;
            h.profiles.clear_credential_references(&id).map_err(error)?;
        }
        Action::Rename(id, name) => {
            v.rename(&id, name).map_err(secret_error)?;
        }
        Action::NewPassword(name, password) => {
            v.create_password(name, password).map_err(secret_error)?;
        }
        Action::Generate {
            algorithm,
            name,
            comment,
        } => {
            let comment = GeneratedPrivateKeyComment::parse(Some(comment)).map_err(secret_error)?;
            let mut bytes = generate_private_key_bytes(algorithm, comment.as_str())
                .map_err(ApplicationError::from)
                .map_err(error)?;
            let key = load_private_key_bytes(&bytes, None)
                .map_err(ApplicationError::from)
                .map_err(error)?;
            v.import_private_key(
                name,
                SecretBytes::new(std::mem::take(&mut *bytes)),
                None,
                private_key_algorithm_name(key.algorithm()).into(),
            )
            .map_err(secret_error)?;
        }
        Action::Import { name, file, phrase } => {
            let mut bytes = read_private_key(&file).map_err(error)?;
            let key = load_private_key_bytes(&bytes, phrase.as_ref())
                .map_err(ApplicationError::from)
                .map_err(error)?;
            v.import_private_key(
                name,
                SecretBytes::new(std::mem::take(&mut *bytes)),
                phrase,
                private_key_algorithm_name(key.algorithm()).into(),
            )
            .map_err(secret_error)?;
        }
        Action::Copy(id, kind) => {
            let value = match (v.load(&id).map_err(secret_error)?, kind) {
                (CredentialMaterial::Password(p), Kind::Password) => p,
                (CredentialMaterial::PrivateKey { data, passphrase }, Kind::PrivateKey) => {
                    let key = load_private_key_bytes(data.expose(), passphrase.as_ref())
                        .map_err(ApplicationError::from)
                        .map_err(error)?;
                    SecretText::new(
                        key.openssh_public_key()
                            .map_err(ApplicationError::from)
                            .map_err(error)?,
                    )
                }
                _ => return Err("凭证类型已变化".into()),
            };
            return Ok(Outcome::Copied(value));
        }
    }
    Ok(Outcome::Saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn legacy_view_never_initializes_or_writes_the_existing_vault() {
        let tmp = tempfile::tempdir().unwrap();
        let desktop =
            Desktop::open(tmp.path().to_owned(), tokio::runtime::Handle::current()).unwrap();
        let view = || apply(&desktop, Action::View, SecuritySettings::default()).unwrap();
        assert!(matches!(view(), Outcome::Empty));
        let file = desktop.root.join("data/secrets.vault");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let legacy = br#"{"schemaVersion":1,"kdf":{},"check":{},"credentials":[]}"#;
        std::fs::write(&file, legacy).unwrap();
        assert!(matches!(view(), Outcome::Locked { legacy: true }));
        assert_eq!(std::fs::read(file).unwrap(), legacy);
    }
}
