//! Run the packaged command against a disposable, already initialized server root.
use argon2::{Argon2, PasswordHash, PasswordVerifier};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const PASSWORD: &str = "  新 password with spaces  ";
fn run(root: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qterm-server"))
        .arg("reset-password")
        .args(args)
        .env("QTERM_DATA_DIR", root)
        .env_remove("QTERM_PASSWORD_HASH_FILE")
        .env("QTERM_PASSWORD_FILE", root.join("seed"))
        .env_remove("QTERM_PUBLIC_ORIGIN")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    for output in [&result.stdout, &result.stderr] {
        let output = String::from_utf8_lossy(output);
        assert!(!output.contains(PASSWORD) && !output.contains("$argon2"));
    }
    result
}

#[test]
fn reset_is_offline_confirmed_and_does_not_modify_the_seed_or_vault() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let target = root.join("auth/login-password.json");
    let seed = root.join("seed");
    let vault = root.join("data/secrets.vault");
    fs::create_dir(root.join("data")).unwrap();
    fs::write(&vault, "opaque vault").unwrap();
    let input = format!("{PASSWORD}\r\n{PASSWORD}\r\n");
    assert!(!run(root, &[], &input).status.success());
    let lock = fs::File::create(root.join("server.lock")).unwrap();
    fs2::FileExt::try_lock_exclusive(&lock).unwrap();
    assert!(!run(root, &[], &input).status.success());
    drop(lock);
    assert!(!run(root, &["--unknown"], "").status.success());
    assert!(!run(root, &[], "short\nshort\n").status.success());
    assert!(
        !run(root, &[], "a new password\nother password\n")
            .status
            .success()
    );
    assert!(!target.exists());
    assert!(run(root, &[], &input).status.success());
    let contents = fs::read_to_string(&target).unwrap();
    assert!(!contents.contains(PASSWORD));
    let data: serde_json::Value = serde_json::from_str(&contents).unwrap();
    let hash = PasswordHash::new(data["credential"]["hash"].as_str().unwrap()).unwrap();
    Argon2::default()
        .verify_password(PASSWORD.as_bytes(), &hash)
        .unwrap();
    // Missing seed or missing confirmation must preserve the custom password.
    assert!(!run(root, &["--use-initial"], "RESET\n").status.success());
    fs::write(&seed, "initial password").unwrap();
    assert!(!run(root, &["--use-initial"], "no\n").status.success());
    assert_eq!(fs::read_to_string(&target).unwrap(), contents);
    fs::write(&target, "damaged state").unwrap();
    assert!(run(root, &["--use-initial"], "RESET\n").status.success());
    let data: serde_json::Value = serde_json::from_slice(&fs::read(target).unwrap()).unwrap();
    assert_eq!(data["credential"], "initial");
    assert_eq!(fs::read_to_string(seed).unwrap(), "initial password");
    assert_eq!(fs::read_to_string(vault).unwrap(), "opaque vault");
    let logs: String = fs::read_dir(root.join("logs/access"))
        .unwrap()
        .map(|f| fs::read_to_string(f.unwrap().path()).unwrap())
        .collect();
    assert!(logs.contains("loginPasswordReset") && logs.contains("initialRestored"));
    assert!(!logs.contains(PASSWORD) && !logs.contains("$argon2"));
}
