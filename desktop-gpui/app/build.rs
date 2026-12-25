fn main() {
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        windows_resources()
    }
}

#[cfg(windows)]
fn windows_resources() {
    use std::{env, fs, path::PathBuf};
    let dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let icon = dir.join("../../src-tauri/icons/icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy(icon, out.join("app.ico")).unwrap();
    let rc = out.join("desktop.rc");
    fs::write(
        &rc,
        format!(
            r#"
1 ICON "app.ico"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "Qterm GPUI Preview\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "qterm-desktop\0"
      VALUE "OriginalFilename", "qterm-desktop.exe\0"
      VALUE "ProductName", "Qterm GPUI Preview\0"
      VALUE "ProductVersion", "{version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
        ),
    )
    .unwrap();
    embed_resource::compile(rc, embed_resource::ParamsIncludeDirs([out]))
        .manifest_required()
        .expect("Windows application resources");
}
