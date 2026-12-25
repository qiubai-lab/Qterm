// arboard links libxcb on X11. Use the cross sysroot for both the desktop
// binary and the standalone runtime integration tests.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux")
        && std::env::var_os("HOST") != std::env::var_os("TARGET")
    {
        println!("cargo:rerun-if-env-changed=QTERM_LINUX_LIB_DIR");
        if let Some(path) = std::env::var_os("QTERM_LINUX_LIB_DIR") {
            let dir = std::path::PathBuf::from(path);
            assert!(
                dir.is_absolute() && dir.is_dir(),
                "Linux target library directory must be absolute"
            );
            println!("cargo:rustc-link-search=native={}", dir.display());
        }
    }
}
