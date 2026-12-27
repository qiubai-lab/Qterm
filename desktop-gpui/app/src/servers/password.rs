use crate::{
    dialogs::{Dialog, Field},
    workbench::Workbench,
};
use gpui::Context;
use qterm_core::domain::auth::SecretText;
use qterm_protocol::remote::valid_login_password;

fn validate(fields: &[Field]) -> Result<(), &'static str> {
    let [old, master, new, confirm] = fields else {
        return Err("请填写全部密码");
    };
    if fields.iter().any(|field| field.value().is_empty()) {
        return Err("请填写全部密码");
    }
    if old.value().len() > 1024 || master.value().len() > 1024 {
        return Err("当前连接密码和主密码不能超过 1024 字节");
    }
    if !valid_login_password(new.value()) {
        return Err("新连接密码须为单行 12–1024 字节");
    }
    if new.value() != confirm.value() {
        return Err("两次输入的新连接密码不一致");
    }
    if new.value() == old.value() || new.value() == master.value() {
        return Err("新连接密码不能与当前连接密码或主密码相同");
    }
    Ok(())
}

fn password_dialog(origin: String) -> Dialog {
    let mut dialog = Dialog::new("修改连接密码")
        .subtitle(origin.clone())
        .description("修改后当前连接保持在线，设备信任将取消。下次连接请使用新密码。")
        .footer();
    for label in [
        "当前连接密码",
        "服务端主密码",
        "新连接密码（12–1024 字节）",
        "确认新连接密码",
    ] {
        dialog
            .fields
            .push(Field::new(label, String::new(), true).required());
    }
    dialog
        .action("close", "取消", |_, _, _, _| {})
        .submit_action(
            "save",
            "确认修改",
            "修改中",
            move |v, fields, submission, cx| {
                if let Err(error) = validate(fields) {
                    return submission.fail(v, error, cx);
                }
                if !v.remote_client().is_some_and(|c| c.origin() == origin) {
                    return submission.fail(v, "当前服务器已变化，请重新打开对话框", cx);
                }
                let old = SecretText::new(fields[0].take());
                let master = SecretText::new(fields[1].take());
                let new = SecretText::new(fields[2].take());
                let store = v.device_store.clone();
                v.account_result(
                    cx,
                    move |a| a.change_login_password(old, master, new, store),
                    move |v, result, cx| match result {
                        Ok(message) => {
                            let current = submission.is_current(v);
                            submission.close(v, cx);
                            if current {
                                v.message(message, cx);
                            }
                        }
                        Err(e) => submission.fail(v, e, cx),
                    },
                );
            },
        )
}

impl Workbench {
    pub(crate) fn show_login_password_change(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.remote_client() else {
            return;
        };
        let origin = client.origin();
        self.account(
            cx,
            |a| a.can_verify_server_master(),
            move |v, ready, cx| {
                if !v.dialogs.is_empty() {
                    return;
                }
                let dialog = if ready {
                    password_dialog(origin)
                } else {
                    Dialog::new("请先设置服务端主密码")
                        .subtitle(origin)
                        .description("修改连接密码需要验证服务端主密码。请先在「凭证」中完成设置。")
                        .action("close", "取消", |_, _, _, _| {})
                        .primary_action("key", "打开凭证", |v, _, _, cx| v.credentials(cx))
                };
                v.show(dialog, cx);
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_required_secret_fields_and_matching_distinct_passwords() {
        let mut dialog = password_dialog("https://example.test".into());
        assert_eq!(dialog.fields.len(), 4);
        assert!(dialog.fields.iter().all(|f| f.secret && f.required));
        let mut check = |new: &str, confirm: &str| {
            for (field, value) in
                dialog
                    .fields
                    .iter_mut()
                    .zip(["first password", "master password", new, confirm])
            {
                field.take();
                field.insert(value);
            }
            validate(&dialog.fields)
        };
        for invalid in [
            "",
            "too short",
            "first password",
            "master password",
            &"x".repeat(1025),
        ] {
            assert!(check(invalid, invalid).is_err());
        }
        assert!(check("new password", "wrong confirmation").is_err());
        assert!(check("新的密码", "新的密码").is_ok());
        assert!(check("  new password  ", "  new password  ").is_ok());
    }
}
