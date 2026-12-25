//! Implementations for browser launch, persistence, SSH, known-hosts, terminal, and SFTP ports.

pub mod browser;
pub use qterm_clipboard as clipboard;
pub(crate) mod external_links;
pub use qterm_core::infrastructure::git_cli;
pub use qterm_core::infrastructure::local;
pub use qterm_core::infrastructure::persistence;
pub use qterm_core::infrastructure::ssh;
pub(crate) mod terminal_image;

pub mod notifications;

#[cfg(target_os = "macos")]
pub(crate) mod macos_menu;

pub(crate) mod remote_runtime;

#[cfg(windows)]
pub(crate) mod windows_focus;

pub fn trusted_handler(
    handler: impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    move |invoke| {
        if invoke.message.webview_ref().label() != "main" {
            invoke
                .resolver
                .reject("Guest webpages cannot invoke application commands");
            true
        } else {
            handler(invoke)
        }
    }
}
