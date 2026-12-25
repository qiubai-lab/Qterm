//! Check the actual binary without opening a window or changing the test runner's home.
//! Windows discovers its profile via the system, independently of HOME.
#![cfg(unix)]

use std::{fs, path::Path, process::Command};

#[test]
fn cargo_binary_takes_only_its_own_profile_lock() {
    let exe = Path::new(env!("CARGO_BIN_EXE_qterm-desktop"));
    let dev = exe.ends_with("debug/qterm-desktop");
    if !dev && !exe.ends_with("release/qterm-desktop") {
        return; // Custom Cargo profile.
    }
    let home = tempfile::tempdir().unwrap();
    let development = home.path().join(".qterm-gpui-dev");
    let preview = home.path().join(".qterm-gpui");
    for root in [&development, &preview] {
        fs::create_dir(root).unwrap();
        // Both paths will fail after acquiring the lease and before starting GPUI.
        fs::write(root.join("data"), b"blocked").unwrap();
    }
    let output = Command::new(exe)
        .env("HOME", home.path())
        .env("CFFIXED_USER_HOME", home.path())
        .env("DISPLAY", ":0")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    let title = if dev { "Qterm Dev" } else { "Qterm GPUI" };
    assert!(message.contains(title), "{message}");
    assert_eq!(development.join(".qterm-desktop.lock").exists(), dev);
    assert_eq!(preview.join(".qterm-desktop.lock").exists(), !dev);
}
