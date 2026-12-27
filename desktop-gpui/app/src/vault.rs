//! Credential Manager façade & async vault orchestration.
mod create_view;
mod detail_view;
mod dialogs;
pub mod editor;
mod key_generation;
pub(crate) use key_generation::KeyAlgorithmPicker;
mod view;

use crate::{
    dialogs::{Dialog, Submission},
    ui::ReadOnlyText,
    workbench::Workbench,
};
use editor::{CredentialManager, CredentialView, PrivateKeyDraft, VaultMode};
use gpui::{ClipboardItem, Context};
use qterm_core::domain::auth::SecretText;
use qterm_runtime::account::{
    profiles::Edit,
    vault::{Action, Kind, Outcome},
};
use std::path::PathBuf;
use zeroize::Zeroizing;

pub(crate) fn references<'a>(
    profiles: &'a [qterm_core::domain::profile::ConnectionProfile],
    id: &str,
) -> Vec<&'a str> {
    profiles
        .iter()
        .filter(|p| p.credential_id().is_some_and(|c| c.as_str() == id))
        .map(|p| p.name())
        .collect()
}

impl Workbench {
    pub fn credentials(&mut self, cx: &mut Context<Self>) {
        self.vault_request(Action::View, cx)
    }

    fn submit_vault(&mut self, action: Action, submission: Submission, cx: &mut Context<Self>) {
        let security = self.env.settings.security;
        let (forget_device, feedback) = match &action {
            Action::Change(..) => (true, Some("主密码已修改，凭证已完成迁移")),
            Action::SetPassword {
                current: Some(_), ..
            } => (true, Some("主密码已重置，新的恢复密钥已保存")),
            Action::SetPassword { .. } => (false, Some("凭证库已初始化，恢复密钥已保存")),
            _ => (false, None),
        };
        self.account_result(
            cx,
            move |a| a.vault(action, security),
            move |v, result, cx| {
                if let Err(error) = result {
                    return submission.fail(v, error, cx);
                }
                if forget_device {
                    v.forget_current_device(cx);
                }
                submission.close(v, cx);
                v.refresh_credential_manager(None, feedback, cx);
            },
        );
    }

    pub(crate) fn vault_request(&mut self, action: Action, cx: &mut Context<Self>) {
        let refresh_profiles = matches!(action, Action::Clear(_) | Action::Delete(_));
        let is_lock = matches!(action, Action::Lock);
        let is_clear = matches!(action, Action::Clear(_));
        let is_new_pass = matches!(action, Action::NewPassword(_, _));
        let is_new_key = matches!(action, Action::Import { .. } | Action::Generate { .. });
        let preferred = match &action {
            Action::Rename(id, _) | Action::Copy(id, _) => Some(id.clone()),
            _ => None,
        };
        let security = self.env.settings.security;
        self.account_result(
            cx,
            move |a| a.vault(action, security),
            move |v, result, cx| match result {
                Err(error) => {
                    if let Some(d) = v.dialogs.last_mut() {
                        d.error = Some(error.clone());
                        if let Some(m) = d.credential_manager.as_mut() {
                            m.busy = false;
                            m.feedback = Some((error, true));
                        }
                    } else {
                        v.notice = Some(error);
                    }
                    cx.notify();
                }
                Ok(outcome) => match outcome {
                    Outcome::Empty => v.present_credential_manager(
                        VaultMode::Uninitialized,
                        Vec::new(),
                        None,
                        None,
                        cx,
                    ),
                    Outcome::Locked { legacy: true } => {
                        v.present_credential_manager(VaultMode::Legacy, Vec::new(), None, None, cx)
                    }
                    Outcome::Locked { legacy: false } => {
                        v.present_credential_manager(VaultMode::Locked, Vec::new(), None, None, cx)
                    }
                    Outcome::Items(rows) => v.present_credential_manager(
                        VaultMode::Unlocked,
                        rows,
                        preferred.as_deref(),
                        None,
                        cx,
                    ),
                    Outcome::Copied(value) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(value.expose().to_owned()));
                        v.set_credential_feedback("已复制到系统剪贴板", false, cx);
                    }
                    Outcome::Saved if refresh_profiles => {
                        if is_clear {
                            v.forget_current_device(cx);
                        }
                        v.account(
                            cx,
                            |a| a.directory(Edit::Load),
                            move |v, d, cx| {
                                v.env.profiles = d.profiles;
                                let msg = if is_clear {
                                    "凭证库已清除，连接中的凭证引用已解除"
                                } else {
                                    "已删除凭证，相关连接已解除引用"
                                };
                                v.refresh_credential_manager(None, Some(msg), cx);
                            },
                        )
                    }
                    Outcome::Saved if is_lock => {
                        v.refresh_credential_manager(None, Some("凭证库已锁定"), cx)
                    }
                    Outcome::Saved => {
                        let msg = if is_new_pass {
                            Some("密码凭证已加密保存")
                        } else if is_new_key {
                            Some("私钥已加密保存")
                        } else if preferred.is_some() {
                            Some("凭证名称已修改")
                        } else {
                            None
                        };
                        v.refresh_credential_manager(preferred, msg, cx);
                    }
                },
            },
        );
    }

    fn refresh_credential_manager(
        &mut self,
        preferred: Option<String>,
        feedback: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let security = self.env.settings.security;
        self.account(
            cx,
            move |a| a.vault(Action::View, security),
            move |v, outcome, cx| match outcome {
                Outcome::Empty => v.present_credential_manager(
                    VaultMode::Uninitialized,
                    Vec::new(),
                    None,
                    feedback,
                    cx,
                ),
                Outcome::Locked { legacy: true } => {
                    v.present_credential_manager(VaultMode::Legacy, Vec::new(), None, feedback, cx)
                }
                Outcome::Locked { legacy: false } => {
                    v.present_credential_manager(VaultMode::Locked, Vec::new(), None, feedback, cx)
                }
                Outcome::Items(rows) => v.present_credential_manager(
                    VaultMode::Unlocked,
                    rows,
                    preferred.as_deref(),
                    feedback,
                    cx,
                ),
                _ => {}
            },
        );
    }

    fn present_credential_manager(
        &mut self,
        mode: VaultMode,
        items: Vec<qterm_runtime::account::vault::Item>,
        preferred: Option<&str>,
        feedback: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let mut mgr = CredentialManager::open(mode, items, preferred);
        if let Some(text) = feedback {
            mgr.feedback = Some((text.to_owned(), false));
        }
        let auto_pk_id = mgr
            .selected_item()
            .filter(|it| matches!(it.kind, Kind::PrivateKey))
            .map(|it| it.id.clone());

        if let Some(existing) = self
            .dialogs
            .iter_mut()
            .rev()
            .find(|d| d.credential_manager.is_some())
        {
            existing.error = None;
            existing.credential_manager = Some(mgr);
            cx.notify();
        } else {
            self.show(Dialog::new("凭证管理").credential_manager(mgr), cx);
        }

        if let Some(id) = auto_pk_id {
            self.load_credential_public_key(id, cx);
        }
    }

    pub(crate) fn select_credential_item(&mut self, index: usize, cx: &mut Context<Self>) {
        let pk_id = {
            let Some(m) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.credential_manager.as_mut())
            else {
                return;
            };
            m.select_item(index);
            m.selected_item()
                .filter(|it| matches!(it.kind, Kind::PrivateKey))
                .map(|it| it.id.clone())
        };
        self.marked.abandon();
        cx.notify();
        if let Some(id) = pk_id {
            self.load_credential_public_key(id, cx);
        }
    }

    pub(crate) fn set_credential_feedback(
        &mut self,
        text: impl Into<String>,
        is_error: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(m) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.credential_manager.as_mut())
        {
            m.feedback = Some((text.into(), is_error));
        }
        cx.notify();
    }

    pub(crate) fn toggle_credential_password_reveal(&mut self, id: String, cx: &mut Context<Self>) {
        let instance = {
            let Some(m) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.credential_manager.as_mut())
            else {
                return;
            };
            if m.revealed_password
                .as_ref()
                .is_some_and(|(cur, _)| cur == &id)
            {
                m.revealed_password = None;
                m.revealing_id = None;
                cx.notify();
                return;
            }
            m.revealing_id = Some(id.clone());
            m.instance
        };
        cx.notify();
        let security = self.env.settings.security;
        let target = id.clone();
        self.account_result(
            cx,
            move |a| a.vault(Action::Copy(target, Kind::Password), security),
            move |v, result, cx| {
                let Some(m) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.credential_manager.as_mut())
                    .filter(|m| m.instance == instance)
                else {
                    return;
                };
                m.revealing_id = None;
                match result {
                    Ok(Outcome::Copied(secret)) => {
                        m.revealed_password =
                            Some((id, Zeroizing::new(secret.expose().to_owned())));
                    }
                    Err(err) => m.feedback = Some((err, true)),
                    _ => {}
                }
                cx.notify();
            },
        );
    }

    pub(crate) fn load_credential_public_key(&mut self, id: String, cx: &mut Context<Self>) {
        let instance = {
            let Some(m) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.credential_manager.as_mut())
            else {
                return;
            };
            m.public_key_loading = Some(id.clone());
            m.instance
        };
        cx.notify();
        let security = self.env.settings.security;
        let target = id.clone();
        self.account_result(
            cx,
            move |a| a.vault(Action::Copy(target, Kind::PrivateKey), security),
            move |v, result, cx| {
                let Some(m) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.credential_manager.as_mut())
                    .filter(|m| {
                        m.instance == instance && m.public_key_loading.as_ref() == Some(&id)
                    })
                else {
                    return;
                };
                m.public_key_loading = None;
                match result {
                    Ok(Outcome::Copied(public)) => {
                        m.public_key = Some((id, ReadOnlyText::new(public.expose().to_owned())));
                    }
                    Err(err) => m.feedback = Some((err, true)),
                    _ => {}
                }
                cx.notify();
            },
        );
    }

    pub(crate) fn copy_public_key(&mut self, selection_only: bool, cx: &mut Context<Self>) {
        let Some(key) = self
            .dialogs
            .last()
            .and_then(|d| d.credential_manager.as_ref())
            .and_then(CredentialManager::current_public_key)
        else {
            return;
        };
        let (value, feedback) = if selection_only {
            let Some(text) = key.selected_text() else {
                return;
            };
            (text, "已复制选中内容")
        } else {
            (key.value(), "已复制完整公钥")
        };
        if !self.smoke {
            cx.write_to_clipboard(ClipboardItem::new_string(value.to_owned()));
        }
        self.set_credential_feedback(feedback, false, cx);
    }

    pub(crate) fn copy_credential_secret(
        &mut self,
        id: String,
        kind: Kind,
        cx: &mut Context<Self>,
    ) {
        self.vault_request(Action::Copy(id, kind), cx);
    }

    pub(crate) fn commit_credential_rename(&mut self, cx: &mut Context<Self>) {
        let (id, next_name) = {
            let Some(m) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.credential_manager.as_mut())
            else {
                return;
            };
            let Some((id, current_name)) = m
                .selected_item()
                .map(|item| (item.id.clone(), item.name.clone()))
            else {
                return;
            };
            let Some(field) = m.rename_field.as_mut() else {
                return;
            };
            let next = field.value().trim().to_owned();
            if next.is_empty() || next == current_name {
                m.cancel_rename();
                cx.notify();
                return;
            }
            m.busy = true;
            (id, next)
        };
        cx.notify();
        self.vault_request(Action::Rename(id, next_name), cx);
    }

    pub(crate) fn save_new_password_credential(&mut self, cx: &mut Context<Self>) {
        let (name, secret) = {
            let Some(m) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.credential_manager.as_mut())
            else {
                return;
            };
            if !m.can_save_password() {
                return;
            }
            m.busy = true;
            (
                m.name_field.value().trim().to_owned(),
                SecretText::new(m.secret_field.take()),
            )
        };
        cx.notify();
        self.vault_request(Action::NewPassword(name, secret), cx);
    }

    pub(crate) fn pick_private_key_file(&mut self, cx: &mut Context<Self>) {
        self.pick_paths(false, false, cx, |v, mut paths, cx| {
            if let Some(path) = paths.drain(..).next() {
                v.stage_private_key_file(path, cx);
            }
        });
    }

    pub(crate) fn stage_private_key_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(m) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.credential_manager.as_mut())
        {
            let label = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("SSH 私钥")
                .to_owned();
            if m.name_field.value().trim().is_empty() {
                m.name_field.insert(&label);
            }
            m.private_key_draft = Some(PrivateKeyDraft::File { path, label });
            m.view = CredentialView::CreatePrivateKey;
            m.feedback = None;
        }
        cx.notify();
    }

    pub(crate) fn save_new_private_key_credential(&mut self, cx: &mut Context<Self>) {
        let action = {
            let Some(m) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.credential_manager.as_mut())
            else {
                return;
            };
            if !m.can_save_private_key() {
                return;
            }
            let name = m.name_field.value().trim().to_owned();
            let draft = m.private_key_draft.clone();
            let phrase = (!m.passphrase_field.value().is_empty())
                .then(|| SecretText::new(m.passphrase_field.take()));
            m.busy = true;
            match draft {
                Some(PrivateKeyDraft::File { path, .. }) => Action::Import {
                    name,
                    file: path,
                    phrase,
                },
                Some(PrivateKeyDraft::Generated { algorithm, comment }) => Action::Generate {
                    algorithm,
                    name,
                    comment,
                },
                None => return,
            }
        };
        cx.notify();
        self.vault_request(action, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::references;
    use qterm_core::domain::{
        credential::CredentialId,
        profile::{AuthPreference, ConnectionProfile, ProfileId},
    };

    #[test]
    fn deletion_impact_uses_credential_ids_and_only_displays_profile_names() {
        let profile = |name: &str, id: &str| {
            ConnectionProfile::new(
                ProfileId::parse(name).unwrap(),
                name,
                "example.invalid",
                22,
                "user",
                AuthPreference::Password,
                Some(CredentialId::parse(id).unwrap()),
            )
            .unwrap()
        };
        let profiles = [
            profile("A", "shared"),
            profile("B", "other"),
            profile("C", "shared"),
        ];
        assert_eq!(references(&profiles, "shared"), ["A", "C"]);
        assert!(references(&profiles, "none").is_empty());
    }
}
