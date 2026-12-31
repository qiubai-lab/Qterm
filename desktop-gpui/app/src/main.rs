#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod access;
mod account;
mod chrome;
mod configuration;
mod design;
mod dialogs;
mod icons;
mod ime;
mod keys;
mod layout;
mod menus;
mod panels;
mod picker;
mod platform;
mod popover;
mod profiles;
mod servers;
mod settings;
mod smoke;
mod terminal;
mod theme;
mod ui;
mod vault;
mod workbench;
mod workspace;

use gpui::{prelude::*, *};
use qterm_runtime::{Desktop, configuration::DesktopProfile};
use std::path::PathBuf;
use workbench::Workbench;

const APP_ID: &str = env!("QTERM_APP_ID");
const APP_NAME: &str = env!("QTERM_APP_NAME");
const APP_TITLE: &str = if cfg!(qterm_dev) {
    APP_NAME
} else {
    "Qterm GPUI"
};
const PROFILE: DesktopProfile = if cfg!(qterm_dev) {
    DesktopProfile::DEVELOPMENT
} else {
    DesktopProfile::PREVIEW
};

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            let message = format!("无法启动 {APP_TITLE}\n{e}");
            eprintln!("{message}");
            #[cfg(all(windows, not(debug_assertions)))]
            if !std::env::args_os().any(|s| s == "--smoke") {
                platform::startup_error(&message);
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mut root = None;
    let mut smoke = false;
    let mut high_contrast = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--smoke") => smoke = true,
            Some("--high-contrast") => high_contrast = true,
            Some("--config-dir") => {
                root = Some(PathBuf::from(
                    args.next().ok_or_else(|| anyhow::anyhow!("需要配置目录"))?,
                ))
            }
            Some("--version") => {
                println!("{APP_TITLE} {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            _ => {
                anyhow::bail!(
                    "用法 qterm-desktop [--config-dir <绝对路径>] [--high-contrast] [--smoke] [--version]"
                )
            }
        }
    }
    #[cfg(all(qterm_dev, target_os = "macos"))]
    platform::dev_bundle::launch()?;
    #[cfg(target_os = "linux")]
    anyhow::ensure!(
        ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
            .iter()
            .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty())),
        "未发现 X11 或 Wayland 桌面，请在图形会话中启动 {APP_TITLE}。无显示器的主机可使用 qterm-server。"
    );
    let temp = smoke.then(tempfile::tempdir).transpose()?;
    let path = temp.as_ref().map(|p| p.path().to_owned()).or(root);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("qterm-io")
        .build()?;
    let host = match path {
        Some(path) => Desktop::open(path, runtime.handle().clone())?,
        None => PROFILE.open(runtime.handle().clone())?,
    };
    let local = host.local.clone();
    let error = std::sync::Arc::new(std::sync::OnceLock::<String>::new());
    let startup = error.clone();
    // GPUI can panic before invoking its callback if the platform cannot
    // initialize a graphics device. Surface that error in the native launcher.
    // Never reinterpret a panic in the running app as a GPU failure.
    let started = std::rc::Rc::new(std::cell::Cell::new(false));
    let launched = started.clone();
    if let Err(cause) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let app = gpui_platform::application().with_assets(icons::Icons);
        app.run(move |cx| {
            launched.set(true);
            // The window app_id alone cannot identify an unpackaged Windows
            // notifier. Match the MSI shortcut and the Linux/Mac app identity.
            cx.set_app_identity(APP_ID, APP_NAME);
            theme::configure_fonts(cx);
            platform::window::setup(cx);
            let bounds = platform::window::restore(&host, cx);
            let options = WindowOptions {
                window_bounds: Some(bounds),
                window_min_size: Some(size(px(design::size::MAIN_MIN_WIDTH), px(410.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(APP_TITLE.into()),
                    appears_transparent: cfg!(any(windows, target_os = "macos")),
                    traffic_light_position: Some(point(
                        px(design::size::MAC_TRAFFIC_LIGHT_LEFT),
                        px(design::size::MAC_TRAFFIC_LIGHT_TOP),
                    )),
                }),
                app_owns_titlebar_drag: cfg!(target_os = "macos"),
                app_id: Some(APP_ID.into()),
                ..Default::default()
            };
            let opening = cx.open_window(options, move |window, cx| {
                let primary = window.window_handle().window_id();
                cx.on_window_closed(move |cx, id| {
                    if id == primary {
                        cx.quit()
                    }
                })
                .detach();
                cx.new(|cx| {
                    #[cfg(all(qterm_dev, target_os = "linux"))]
                    platform::window::dev_icon::install(window);
                    let view = Workbench::new(host, smoke, high_contrast, window, cx);
                    if smoke {
                        smoke::run(window.window_handle(), cx);
                    }
                    view
                })
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opening.await {
                    let _ = startup.set(format!("无法创建窗口，请检查图形环境 · {error}"));
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
    })) {
        if started.get() {
            std::panic::resume_unwind(cause);
        }
        anyhow::bail!("图形环境初始化失败，请检查显卡驱动并在图形桌面中重试。");
    }
    // Let in-flight connections finish before shutting down the executor.
    // Retained remote sessions are independent of this local PTY manager.
    let reaped = local.shutdown(std::time::Duration::from_secs(5));
    runtime.shutdown_timeout(std::time::Duration::from_secs(3));
    if !reaped {
        eprintln!("部分本机终端未在退出前结束");
        anyhow::ensure!(!smoke, "本机终端退出超时");
    }
    if let Some(error) = error.get() {
        anyhow::bail!("{error}")
    }
    if let Some(tmp) = temp {
        anyhow::ensure!(
            tmp.path().join("smoke.ok").is_file(),
            "未通过 GPUI 窗口验证"
        );
        if std::fs::read(tmp.path().join("smoke.ok"))? == b"closing" {
            let doc = std::fs::read_to_string(tmp.path().join("device/workspaces.json"))?;
            anyhow::ensure!(doc.contains("saved-on-close"), "退出前未完成最后一次保存");
            eprintln!("GPUI close deferred, failed safely, retried and flushed the final layout");
        }
    }
    Ok(())
}
