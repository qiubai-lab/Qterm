use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

use crate::domain::credential::CredentialError;

pub(super) use qterm_core::infrastructure::persistence::recovery_file::{
    read_recovery_file, remove_uncommitted_recovery_file, write_recovery_file,
};

pub(super) async fn wait_for_dialog_result<T, F>(show: F) -> Result<T, CredentialError>
where
    T: Send + 'static,
    F: FnOnce(Box<dyn FnOnce(T) + Send>),
{
    let (sender, receiver) = oneshot::channel();
    show(Box::new(move |result| {
        let _ = sender.send(result);
    }));
    receiver
        .await
        .map_err(|_| CredentialError::RecoveryFileStorageUnavailable)
}

pub(super) async fn pick_recovery_save_path(
    app: &AppHandle,
    title: &str,
) -> Result<Option<PathBuf>, CredentialError> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let dialog = app
        .dialog()
        .file()
        .set_title(title)
        .set_file_name(recovery_file_name(timestamp))
        .add_filter("Qterm 恢复密钥", &["key"]);
    wait_for_dialog_result(move |complete| dialog.save_file(complete))
        .await
        .map(|file| file.and_then(|value| value.into_path().ok()))
}

pub(super) async fn pick_recovery_open_path(
    app: &AppHandle,
) -> Result<Option<PathBuf>, CredentialError> {
    let dialog = app
        .dialog()
        .file()
        .set_title("选择 Qterm 恢复密钥")
        .add_filter("Qterm 恢复密钥", &["key"]);
    wait_for_dialog_result(move |complete| dialog.pick_file(complete))
        .await
        .map(|file| file.and_then(|value| value.into_path().ok()))
}

pub(super) fn recovery_file_name(timestamp: u64) -> String {
    format!("qterm-recovery-{timestamp}.key")
}
