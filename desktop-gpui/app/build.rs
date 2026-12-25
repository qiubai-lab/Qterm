#[path = "build/dev_icon.rs"]
mod dev_icon;
#[cfg(windows)]
use std::fs;
use std::{env, path::PathBuf};

fn main() {
    // Cargo's target profile controls all channels, irrespective of debug
    // symbols, debug assertions, the executable name or the working directory.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build/dev_icon.rs");
    println!("cargo:rustc-check-cfg=cfg(qterm_dev)");
    let dev = env::var("PROFILE").unwrap() == "debug";
    let target = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (id, name) = if dev {
        println!("cargo:rustc-cfg=qterm_dev");
        dev_icon::generate(&out, &target);
        ("dev.qterm.gpui.dev", "Qterm Dev")
    } else if target == "macos" {
        ("dev.qterm.gpui", "Qterm GPUI")
    } else {
        ("dev.qterm.gpui", "Qterm GPUI Preview")
    };
    println!("cargo:rustc-env=QTERM_APP_ID={id}");
    println!("cargo:rustc-env=QTERM_APP_NAME={name}");
    #[cfg(windows)]
    if target == "windows" {
        windows_resources(&out, dev, name);
    }
}

#[cfg(windows)]
fn windows_resources(out: &std::path::Path, dev: bool, name: &str) {
    if !dev {
        let icon = "assets/icons/icon.ico";
        println!("cargo:rerun-if-changed={icon}");
        fs::copy(icon, out.join("app.ico")).unwrap();
    }
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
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
      VALUE "FileDescription", "{name}\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "qterm-desktop\0"
      VALUE "OriginalFilename", "qterm-desktop.exe\0"
      VALUE "ProductName", "{name}\0"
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
    embed_resource::compile(rc, embed_resource::ParamsIncludeDirs([out.to_path_buf()]))
        .manifest_required()
        .expect("Windows application resources");
}
