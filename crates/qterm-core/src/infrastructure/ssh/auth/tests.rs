use std::fs;

use russh::keys::ssh_key::{
    Algorithm, Cipher, LineEnding, PrivateKey,
    private::{Ed25519Keypair, KeypairData},
    rand_core::UnwrapErr,
};
use tempfile::tempdir;

use super::{
    PrivateKeyContainer, generate_private_key_bytes, load_private_key, load_private_key_bytes,
    map_auth_result, private_key_container, rsa_hash,
};
#[cfg(unix)]
use crate::domain::auth::AuthWarning;
use crate::domain::{
    auth::{AuthFailure, PrivateKeyAlgorithm, SecretText},
    credential::GeneratedPrivateKeyAlgorithm,
};
use russh::{MethodKind, MethodSet, client::AuthResult};

fn test_key() -> PrivateKey {
    let keypair = Ed25519Keypair::from_seed(&[7; 32]);
    PrivateKey::new(KeypairData::from(keypair), "terminal-demo-test")
        .expect("create deterministic test key")
}

#[test]
fn loads_only_the_explicit_unencrypted_key_path() {
    let directory = tempdir().expect("temp directory");
    let selected_path = directory.path().join("selected-key");
    let unrelated_path = directory.path().join("unrelated-key");
    let encoded = test_key()
        .to_openssh(LineEnding::LF)
        .expect("encode test key");
    fs::write(&selected_path, encoded.as_bytes()).expect("write selected key");
    fs::write(&unrelated_path, b"not a key").expect("write unrelated file");

    let loaded = load_private_key(&selected_path, None).expect("load selected key");

    assert_eq!(loaded.algorithm(), PrivateKeyAlgorithm::Ed25519);
    let public_key = loaded.openssh_public_key().expect("encode public key");
    assert!(public_key.starts_with("ssh-ed25519 "));
    assert!(!public_key.contains("PRIVATE"));
}

#[test]
fn generates_unique_round_trip_openssh_keys_for_the_supported_algorithms() {
    for (algorithm, expected) in [
        (
            GeneratedPrivateKeyAlgorithm::Ed25519,
            PrivateKeyAlgorithm::Ed25519,
        ),
        (
            GeneratedPrivateKeyAlgorithm::EcdsaP256,
            PrivateKeyAlgorithm::EcdsaP256,
        ),
        (
            GeneratedPrivateKeyAlgorithm::EcdsaP384,
            PrivateKeyAlgorithm::EcdsaP384,
        ),
        (
            GeneratedPrivateKeyAlgorithm::EcdsaP521,
            PrivateKeyAlgorithm::EcdsaP521,
        ),
    ] {
        let first =
            generate_private_key_bytes(algorithm, "deploy@example").expect("generate first key");
        let second =
            generate_private_key_bytes(algorithm, "deploy@example").expect("generate second key");
        assert_ne!(first.as_slice(), second.as_slice());

        let loaded = load_private_key_bytes(&first, None).expect("generated key round trips");
        assert_eq!(loaded.algorithm(), expected);
        assert!(
            loaded
                .openssh_public_key()
                .expect("public key")
                .ends_with(" deploy@example")
        );
    }
}

#[test]
fn missing_and_corrupt_keys_have_stable_failures() {
    let directory = tempdir().expect("temp directory");
    let missing = directory.path().join("missing");
    assert_eq!(
        load_private_key(&missing, None).expect_err("missing key must fail"),
        AuthFailure::KeyMissing
    );

    let corrupt = directory.path().join("corrupt");
    fs::write(&corrupt, b"not a private key").expect("write corrupt key");
    assert_eq!(
        load_private_key(&corrupt, None).expect_err("corrupt key must fail"),
        AuthFailure::CorruptKey
    );
}

#[test]
fn encrypted_keys_require_the_correct_passphrase() {
    let directory = tempdir().expect("temp directory");
    let path = directory.path().join("encrypted-key");
    let encrypted = test_key()
        .encrypt(&mut getrandom::SysRng, "correct passphrase")
        .expect("encrypt test key")
        .to_openssh(LineEnding::LF)
        .expect("encode encrypted key");
    fs::write(&path, encrypted.as_bytes()).expect("write encrypted key");

    assert_eq!(
        load_private_key(&path, None).expect_err("passphrase is required"),
        AuthFailure::KeyEncrypted
    );
    assert_eq!(
        load_private_key(&path, Some(&SecretText::new("wrong passphrase".to_owned())))
            .expect_err("wrong passphrase must fail"),
        AuthFailure::InvalidPassphrase
    );
    let loaded = load_private_key(
        &path,
        Some(&SecretText::new("correct passphrase".to_owned())),
    )
    .expect("correct passphrase loads key");
    assert_eq!(loaded.algorithm(), PrivateKeyAlgorithm::Ed25519);
}

#[test]
fn encrypted_openssh_keys_accept_supported_modern_ciphers() {
    for cipher in [Cipher::Aes256Gcm, Cipher::ChaCha20Poly1305] {
        let encrypted = test_key()
            .encrypt_with_cipher(&mut getrandom::SysRng, cipher, "correct passphrase")
            .expect("encrypt key")
            .to_openssh(LineEnding::LF)
            .expect("encode encrypted key");

        assert_eq!(
            load_private_key_bytes(
                encrypted.as_bytes(),
                Some(&SecretText::new("correct passphrase".to_owned()))
            )
            .expect("supported cipher loads")
            .algorithm(),
            PrivateKeyAlgorithm::Ed25519
        );
    }
}

#[test]
fn openssh_rsa_keys_load_and_derive_their_public_identity() {
    let rsa = PrivateKey::random(
        &mut UnwrapErr(getrandom::SysRng),
        Algorithm::Rsa { hash: None },
    )
    .expect("generate RSA fixture");
    let encoded = rsa.to_openssh(LineEnding::LF).expect("encode RSA fixture");

    let loaded = load_private_key_bytes(encoded.as_bytes(), None).expect("load RSA key");

    assert_eq!(loaded.algorithm(), PrivateKeyAlgorithm::Rsa);
    assert!(
        loaded
            .openssh_public_key()
            .expect("derive public key")
            .starts_with("ssh-rsa ")
    );
    assert!(loaded.public_key_fingerprint().starts_with("SHA256:"));

    let encrypted = rsa
        .encrypt(&mut getrandom::SysRng, "correct passphrase")
        .expect("encrypt RSA fixture")
        .to_openssh(LineEnding::LF)
        .expect("encode encrypted RSA fixture");
    assert_eq!(
        load_private_key_bytes(encrypted.as_bytes(), None)
            .expect_err("encrypted RSA key requires a passphrase"),
        AuthFailure::KeyEncrypted
    );
    assert_eq!(
        load_private_key_bytes(
            encrypted.as_bytes(),
            Some(&SecretText::new("correct passphrase".to_owned()))
        )
        .expect("load encrypted RSA key")
        .algorithm(),
        PrivateKeyAlgorithm::Rsa
    );
}

#[test]
fn encrypted_pkcs8_keys_use_the_supplied_passphrase() {
    let mut encoded = Vec::new();
    russh::keys::encode_pkcs8_pem_encrypted(&test_key(), b"correct passphrase", 10, &mut encoded)
        .expect("encode encrypted PKCS#8 key");

    assert_eq!(
        load_private_key_bytes(&encoded, None).expect_err("passphrase is required"),
        AuthFailure::KeyEncrypted
    );
    assert_eq!(
        load_private_key_bytes(
            &encoded,
            Some(&SecretText::new("wrong passphrase".to_owned()))
        )
        .expect_err("wrong passphrase must fail"),
        AuthFailure::InvalidPassphrase
    );
    assert_eq!(
        load_private_key_bytes(
            &encoded,
            Some(&SecretText::new("correct passphrase".to_owned()))
        )
        .expect("correct passphrase loads key")
        .algorithm(),
        PrivateKeyAlgorithm::Ed25519
    );
}

#[test]
fn encrypted_putty_keys_use_the_supplied_passphrase() {
    const ENCRYPTED_PPK: &str = r#"PuTTY-User-Key-File-3: ssh-ed25519
Encryption: aes256-cbc
Comment: user@example.com
Public-Lines: 2
AAAAC3NzaC1lZDI1NTE5AAAAILM+rvN+ot98qgEN796jTiQfZfG1KaT0PtFDJ/XF
Sqti
Key-Derivation: Argon2id
Argon2-Memory: 8192
Argon2-Passes: 34
Argon2-Parallelism: 1
Argon2-Salt: 63d1d43f7bf7700720496646a2f5ec17
Private-Lines: 1
DyWtExZ3dxFutnb12tIwXBC6kWdozrvP+r6faHKBGDb4+qEar9XBiC0BmGySMHUi
Private-MAC: 52fd00d4ef47ebc506e4e709486c0c6bc0606e24fe2c6cb1b3d168f4da238a66
"#;

    assert_eq!(
        load_private_key_bytes(ENCRYPTED_PPK.as_bytes(), None).expect_err("passphrase is required"),
        AuthFailure::KeyEncrypted
    );
    assert_eq!(
        load_private_key_bytes(
            ENCRYPTED_PPK.as_bytes(),
            Some(&SecretText::new("wrong passphrase".to_owned()))
        )
        .expect_err("wrong passphrase must fail"),
        AuthFailure::InvalidPassphrase
    );
    assert_eq!(
        load_private_key_bytes(
            ENCRYPTED_PPK.as_bytes(),
            Some(&SecretText::new("123".to_owned()))
        )
        .expect("correct passphrase loads key")
        .algorithm(),
        PrivateKeyAlgorithm::Ed25519
    );
}

#[test]
fn putty_v2_and_v3_encryption_headers_use_the_encrypted_dispatch() {
    for header in [
        "PuTTY-User-Key-File-2: ssh-ed25519\nEncryption: aes256-cbc\n",
        "PuTTY-User-Key-File-3: ssh-ed25519\nEncryption: aes256-cbc\nKey-Derivation: Argon2id\nArgon2-Memory: 8192\nArgon2-Passes: 34\nArgon2-Parallelism: 1\n",
    ] {
        assert_eq!(
            private_key_container(header),
            Ok(PrivateKeyContainer::EncryptedPutty)
        );
    }
    assert_eq!(
        private_key_container(
            "PuTTY-User-Key-File-3: ssh-ed25519\nEncryption: unsupported-cipher\n"
        ),
        Err(AuthFailure::UnsupportedKey)
    );
    assert_eq!(
        private_key_container(
            "PuTTY-User-Key-File-3: ssh-ed25519\nEncryption: aes256-cbc\nKey-Derivation: Argon2id\nArgon2-Memory: 1048576\nArgon2-Passes: 1\nArgon2-Parallelism: 1\n"
        ),
        Err(AuthFailure::UnsupportedKey)
    );
}

#[cfg(unix)]
#[test]
fn broad_unix_permissions_warn_without_blocking() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempdir().expect("temp directory");
    let path = directory.path().join("broad-key");
    let encoded = test_key()
        .to_openssh(LineEnding::LF)
        .expect("encode test key");
    fs::write(&path, encoded.as_bytes()).expect("write key");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("set broad permissions");

    let loaded = load_private_key(&path, None).expect("warning does not block key");
    assert_eq!(
        loaded.warnings(),
        &[AuthWarning::InsecurePrivateKeyPermissions]
    );
}

#[test]
fn authentication_results_distinguish_rejection_and_disabled_methods() {
    assert_eq!(
        map_auth_result(
            AuthResult::Failure {
                remaining_methods: MethodSet::from(&[MethodKind::Password][..]),
                partial_success: false,
            },
            MethodKind::Password,
        ),
        Err(AuthFailure::InvalidCredentials)
    );
    assert_eq!(
        map_auth_result(
            AuthResult::Failure {
                remaining_methods: MethodSet::from(&[MethodKind::PublicKey][..]),
                partial_success: false,
            },
            MethodKind::Password,
        ),
        Err(AuthFailure::AuthenticationMethodDisabled)
    );
    assert_eq!(
        map_auth_result(
            AuthResult::Failure {
                remaining_methods: MethodSet::server_supported(),
                partial_success: true,
            },
            MethodKind::Password,
        ),
        Err(AuthFailure::ServerRejected)
    );
}

#[test]
fn rsa_authentication_never_downgrades_to_legacy_sha1() {
    assert_eq!(rsa_hash(None), Ok(Some(russh::keys::HashAlg::Sha512)));
    assert_eq!(
        rsa_hash(Some(Some(russh::keys::HashAlg::Sha256))),
        Ok(Some(russh::keys::HashAlg::Sha256))
    );
    assert_eq!(rsa_hash(Some(None)), Err(AuthFailure::UnsupportedKey));
}
