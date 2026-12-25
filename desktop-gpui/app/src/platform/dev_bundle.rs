//! Launch Services only recognizes a running application inside a real bundle.
//! Keep it next to Cargo's debug executable and preserve arguments and PID.
use std::{env, fs, io, os::unix::process::CommandExt, process::Command};

pub fn launch() -> io::Result<()> {
    let exe = env::current_exe()?;
    if !exe.ends_with("debug/qterm-desktop") {
        // Already inside the bundle, or running a standalone copy.
        return Ok(());
    }
    let dir = exe.parent().unwrap();
    let contents = dir.join("Qterm Dev.app/Contents");
    let binary = contents.join("MacOS/qterm-desktop");
    fs::create_dir_all(contents.join("MacOS"))?;
    fs::create_dir_all(contents.join("Resources"))?;
    // Stage complete files on the same volume before replacing a previous build.
    let staging = tempfile::tempdir_in(dir)?;
    let stage = staging.path();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
    <key>CFBundleIdentifier</key><string>{id}</string>
    <key>CFBundleName</key><string>{name}</string>
    <key>CFBundleDisplayName</key><string>{name}</string>
    <key>CFBundleExecutable</key><string>qterm-desktop</string>
    <key>CFBundleVersion</key><string>{version}</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleIconFile</key><string>dev.icns</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSPrincipalClass</key><string>NSApplication</string>
</dict></plist>"#,
        id = crate::APP_ID,
        name = crate::APP_NAME,
        version = env!("CARGO_PKG_VERSION"),
    );
    fs::write(stage.join("Info.plist"), plist)?;
    fs::write(
        stage.join("dev.icns"),
        include_bytes!(concat!(env!("OUT_DIR"), "/dev.icns")),
    )?;
    fs::hard_link(&exe, stage.join("qterm-desktop"))?;
    fs::rename(stage.join("Info.plist"), contents.join("Info.plist"))?;
    fs::rename(stage.join("dev.icns"), contents.join("Resources/dev.icns"))?;
    fs::rename(stage.join("qterm-desktop"), &binary)?;
    staging.close()?;
    Err(Command::new(binary).args(env::args_os().skip(1)).exec())
}
