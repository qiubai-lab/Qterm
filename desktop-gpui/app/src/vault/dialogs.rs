//! compact vault dialogs: MasterPassword, ChangeMasterPassword,
//! RecoveryMasterPassword, DeleteCredential, and ClearVault.
use crate::{
    dialogs::{Dialog, Field},
    workbench::Workbench,
};
use gpui::Context;
use qterm_core::domain::auth::SecretText;
use qterm_runtime::account::vault::{Action, CONFIRM_CLEAR};
use std::path::PathBuf;

impl Workbench {
    pub(crate) fn show_unlock_vault_dialog(&mut self, cx: &mut Context<Self>) {
        let mut dialog = Dialog::new("解锁密码保险库")
            .subtitle("本次操作需要重新验证主密码")
            .description("应用不会保存主密码；忘记后可使用初始化时保存的恢复密钥文件重置。")
            .footer();
        dialog
            .fields
            .push(Field::new("主密码", String::new(), true).required());
        self.show(
            dialog
                .action("close", "取消", |_, _, _, _| {})
                .submit_action("unlock", "验证", "验证中", |v, f, submission, cx| {
                    if f[0].value().len() < 12 {
                        return submission.fail(v, "主密码至少需要 12 个字符", cx);
                    }
                    v.submit_vault(Action::Unlock(SecretText::new(f[0].take())), submission, cx);
                }),
            cx,
        );
    }

    pub(crate) fn show_change_master_dialog(&mut self, cx: &mut Context<Self>) {
        let mut dialog = Dialog::new("修改主密码")
            .subtitle("修改后所有凭证将使用新主密码重新加密")
            .description("不会改变已有连接引用。请妥善记住新主密码，恢复密钥保持不变。")
            .footer();
        dialog
            .fields
            .push(Field::new("当前主密码", String::new(), true).required());
        dialog
            .fields
            .push(Field::new("新主密码（至少 12 位）", String::new(), true).required());
        dialog
            .fields
            .push(Field::new("确认新主密码", String::new(), true).required());
        self.show(
            dialog
                .action("close", "取消", |_, _, _, _| {})
                .submit_action(
                    "save",
                    "修改主密码",
                    "修改中",
                    |v, f, submission, cx| {
                        if f[1].value().len() < 12 {
                            return submission.fail(v, "新主密码至少需要 12 个字符", cx);
                        }
                        if f[1].value() != f[2].value() {
                            return submission.fail(v, "两次输入的新主密码不一致", cx);
                        }
                        v.submit_vault(
                            Action::Change(
                                SecretText::new(f[0].take()),
                                SecretText::new(f[1].take()),
                            ),
                            submission,
                            cx,
                        );
                    },
                ),
            cx,
        );
    }

    pub(crate) fn show_delete_credential_dialog(
        &mut self,
        id: String,
        name: String,
        cx: &mut Context<Self>,
    ) {
        let count = super::references(&self.env.profiles, &id).len();
        let desc = if count > 0 {
            format!("凭证将永久删除。引用它的 {count} 个连接会保留，但下次连接前需要重新选择凭证。")
        } else {
            "凭证将永久删除。引用它的连接会保留，但下次连接前需要重新选择凭证。".to_owned()
        };
        self.show(
            Dialog::new("删除凭证？")
                .subtitle(name)
                .description(desc)
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                    v.vault_request(Action::Delete(id), cx);
                }),
            cx,
        );
    }

    pub(crate) fn clear_vault(&mut self, cx: &mut Context<Self>) {
        self.show(
            Dialog::new("清除整个凭证库？")
                .subtitle("此操作无法撤销")
                .description(
                    "主密钥、全部密码、私钥和连接中的凭证引用都会被清除，连接本身不会删除。",
                )
                .field(&format!("请输入“{CONFIRM_CLEAR}”以继续"), "")
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .danger_filled_action("trash", "永久清除", |v, f, _, cx| {
                    let confirmation = f[0].take();
                    if confirmation != CONFIRM_CLEAR {
                        v.clear_vault(cx);
                        if let Some(d) = v.dialogs.last_mut() {
                            d.error = Some(format!("请输入“{CONFIRM_CLEAR}”以确认清除"));
                        }
                        return;
                    }
                    v.vault_request(Action::Clear(confirmation), cx);
                }),
            cx,
        );
    }

    pub(crate) fn recover_vault(&mut self, cx: &mut Context<Self>) {
        self.pick_paths(false, false, cx, |v, mut files, cx| {
            v.setup_password(Some(files.remove(0)), cx)
        })
    }

    pub(crate) fn setup_password(&mut self, current: Option<PathBuf>, cx: &mut Context<Self>) {
        let remote = self.env.remote.is_some();
        let recovering = current.is_some();
        let title = if recovering {
            "使用恢复密钥重置主密码"
        } else {
            "初始化密码保险库"
        };
        let subtitle = if recovering {
            "验证旧恢复密钥并生成新的恢复密钥文件"
        } else {
            "主密码与恢复密钥共同保护本地凭证"
        };
        let mut desc = if recovering {
            "请为新的恢复密钥选择新文件。重设成功后旧恢复密钥文件会立即失效。".to_owned()
        } else {
            "初始化时将保存一份恢复密钥文件。请与 secrets.vault 分开、离线保管；任何同时取得两者的人都可以重置主密码。".to_owned()
        };
        if remote && recovering {
            desc.push_str("\n当前恢复密钥将发送给该服务器以验证身份。");
        }
        let mut form = Dialog::new(title)
            .subtitle(subtitle)
            .description(desc)
            .footer();
        form.fields
            .push(Field::new("主密码（至少 12 位）", String::new(), true).required());
        form.fields
            .push(Field::new("确认主密码", String::new(), true).required());
        self.show(
            form.action("close", "取消", |_, _, _, _| {}).submit_action(
                "save",
                if recovering {
                    "保存新恢复密钥并重置"
                } else {
                    "保存到本地并初始化"
                },
                if recovering {
                    "重置中"
                } else {
                    "初始化中"
                },
                move |v, f, submission, cx| {
                    if f[0].value().len() < 12 {
                        return submission.fail(v, "主密码至少需要 12 个字符", cx);
                    }
                    if f[0].value() != f[1].value() {
                        return submission.fail(v, "两次输入的主密码不一致", cx);
                    }
                    let password = SecretText::new(f[0].take());
                    let current = current.clone();
                    let name = if remote {
                        "qterm-server-recovery.key"
                    } else {
                        "qterm-recovery.key"
                    };
                    v.save_path(name, cx, move |v, path, cx| {
                        let Some(replacement) = path.filter(|_| submission.is_current(v)) else {
                            if let Some(form) = submission.resume(v, cx) {
                                for field in &mut form.fields {
                                    field.insert(password.expose());
                                }
                            }
                            return;
                        };
                        v.submit_vault(
                            Action::SetPassword {
                                current,
                                replacement,
                                password,
                            },
                            submission,
                            cx,
                        );
                    });
                },
            ),
            cx,
        );
    }
}
