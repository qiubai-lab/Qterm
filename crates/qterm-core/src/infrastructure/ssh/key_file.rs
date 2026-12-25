//! Bounded key file operations shared by the two desktop entry points.
use super::auth::{load_private_key_bytes, read_key_file};
use crate::{
    application::{credential_lifecycle::CredentialLifecycle, error::ApplicationError},
    domain::{
        auth::{PrivateKeyAlgorithm, SecretBytes, SecretText},
        credential::{CredentialKind, CredentialMaterial, CredentialSummary},
    },
    ports::credential_vault::CredentialVault,
};
use std::path::Path;
use zeroize::Zeroizing;

pub fn read_private_key(path: &Path) -> Result<Zeroizing<Vec<u8>>, ApplicationError> {
    read_key_file(path)
        .map(|(bytes, _)| bytes)
        .map_err(Into::into)
}

pub fn private_key_algorithm_name(algorithm: PrivateKeyAlgorithm) -> &'static str {
    match algorithm {
        PrivateKeyAlgorithm::Ed25519 => "ed25519",
        PrivateKeyAlgorithm::EcdsaP256 => "ecdsa-p256",
        PrivateKeyAlgorithm::EcdsaP384 => "ecdsa-p384",
        PrivateKeyAlgorithm::EcdsaP521 => "ecdsa-p521",
        PrivateKeyAlgorithm::Rsa => "rsa",
    }
}

pub struct PrivateKeyImportOutcome {
    pub summary: CredentialSummary,
    pub created: bool,
}

pub fn import_or_reuse_private_key<V: CredentialVault>(
    lifecycle: &CredentialLifecycle<V>,
    name: String,
    path: &Path,
    passphrase: Option<String>,
) -> Result<PrivateKeyImportOutcome, ApplicationError> {
    let bytes = read_private_key(path)?;
    let passphrase = passphrase.map(SecretText::new);
    let loaded = load_private_key_bytes(&bytes, passphrase.as_ref())
        .map_err(crate::application::error::ApplicationError::from)?;
    let public_key_fingerprint = loaded.public_key_fingerprint();

    for summary in lifecycle.list().map_err(ApplicationError::from)? {
        if summary.kind != CredentialKind::PrivateKey {
            continue;
        }
        let existing = lifecycle
            .load(summary.id.as_str())
            .map_err(ApplicationError::from)?;
        let CredentialMaterial::PrivateKey {
            data,
            passphrase: existing_passphrase,
        } = existing
        else {
            continue;
        };
        let Ok(existing_key) = load_private_key_bytes(data.expose(), existing_passphrase.as_ref())
        else {
            continue;
        };
        if existing_key.public_key_fingerprint() == public_key_fingerprint {
            return Ok(PrivateKeyImportOutcome {
                summary,
                created: false,
            });
        }
    }

    let algorithm = private_key_algorithm_name(loaded.algorithm());
    let summary = lifecycle
        .import_private_key(
            name,
            SecretBytes::new(bytes.to_vec()),
            passphrase,
            algorithm.into(),
        )
        .map_err(ApplicationError::from)?;
    Ok(PrivateKeyImportOutcome {
        summary,
        created: true,
    })
}
