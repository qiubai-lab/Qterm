use crate::{
    dialogs::{Dialog, Field},
    workbench::Workbench,
};
use gpui::{ClipboardItem, Context};
use qterm_core::domain::{auth::SecretText, credential::GeneratedPrivateKeyAlgorithm as Algorithm};
use qterm_runtime::account::{
    profiles::Edit,
    vault::{Action, CONFIRM_CLEAR, Item, Kind, Outcome},
};
use std::path::PathBuf;

impl Workbench {
    pub fn credentials(&mut self, cx: &mut Context<Self>) {
        self.vault_request(Action::View, cx)
    }
    fn vault_request(&mut self, action: Action, cx: &mut Context<Self>) {
        let refresh = matches!(action, Action::Clear(_) | Action::Delete(_));
        let lock = matches!(action, Action::Lock);
        let clear = matches!(action, Action::Clear(_));
        let security = self.env.settings.security;
        self.account(
            cx,
            move |a| a.vault(action, security),
            move |v, outcome, cx| {
                let title = format!("{} · 凭证库", v.env.title());
                match outcome {
                    Outcome::Empty => v.setup_password(None, None, cx),
                    Outcome::Locked { legacy } => {
                        let mut form = Dialog::new(format!("解锁{title}")).secret("主密码").action(
                            "key",
                            "解锁",
                            |v, f, _, cx| {
                                v.vault_request(Action::Unlock(SecretText::new(f[0].take())), cx)
                            },
                        );
                        if !legacy {
                            form = form.action(
                                "refresh",
                                "用恢复密钥重设主密码",
                                |v, _, _, cx| v.recover_vault(cx),
                            )
                        }
                        v.show(
                            form.action("trash", "清除凭证库…", |v, _, _, cx| {
                                v.clear_vault(cx)
                            }),
                            cx,
                        )
                    }
                    Outcome::Items(rows) => v.vault_menu(title, rows, cx),
                    Outcome::Copied(value) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(value.expose().to_owned()));
                        v.message("已复制到系统剪贴板", cx)
                    }
                    Outcome::Saved if refresh => v.account(
                        cx,
                        |a| a.directory(Edit::Load),
                        move |v, d, cx| {
                            v.env.profiles = d.profiles;
                            if clear {
                                v.message("已清除凭证库和连接中的凭证引用", cx)
                            } else {
                                v.credentials(cx)
                            }
                        },
                    ),
                    Outcome::Saved if lock => v.message("凭证库已锁定", cx),
                    Outcome::Saved => v.credentials(cx),
                }
            },
        )
    }

    fn vault_menu(&mut self, title: String, rows: Vec<Item>, cx: &mut Context<Self>) {
        let mut menu = Dialog::new(title)
            .action("plus", "添加密码", |v, _, _, cx| {
                v.show(
                    Dialog::new("添加密码")
                        .field("名称", "")
                        .secret("密码")
                        .action("save", "保存", |v, f, _, cx| {
                            let name = f[0].take();
                            let password = SecretText::new(f[1].take());
                            v.vault_request(Action::NewPassword(name, password), cx)
                        })
                        .cancel(|v, _, _, cx| v.credentials(cx)),
                    cx,
                )
            })
            .action("download", "导入 SSH 私钥", |v, _, _, cx| {
                v.import_key(cx)
            })
            .action("key", "生成 SSH 密钥对", |v, _, _, cx| {
                v.generate_key(cx)
            })
            .action("settings", "安全设置与恢复", |v, _, _, cx| {
                v.vault_security(cx)
            })
            .action("lock", "锁定凭证库", |v, _, _, cx| {
                v.vault_request(Action::Lock, cx)
            });
        for item in rows {
            let kind = match item.kind {
                Kind::Password => "密码",
                Kind::PrivateKey => item.detail.as_deref().unwrap_or("SSH 私钥"),
            };
            menu = menu.action(
                "key",
                format!("{}    {kind}", item.name),
                move |v, _, _, cx| v.item_menu(item, cx),
            )
        }
        self.show(menu, cx)
    }

    fn item_menu(&mut self, item: Item, cx: &mut Context<Self>) {
        let id = item.id.clone();
        let rename = item.id.clone();
        let name = item.name.clone();
        let password = matches!(item.kind, Kind::Password);
        self.show(
            Dialog::new(&item.name)
                .action(
                    "copy",
                    if password {
                        "复制密码…"
                    } else {
                        "复制公钥"
                    },
                    move |v, _, _, cx| {
                        let copy = Action::Copy(id, item.kind);
                        if password {
                            v.show(
                                Dialog::new("将密码复制到系统剪贴板？")
                                    .description("其他应用或剪贴板历史记录可能读取该密码。")
                                    .action("close", "取消", |_, _, _, _| {})
                                    .action("copy", "复制密码", move |v, _, _, cx| {
                                        v.vault_request(copy, cx)
                                    }),
                                cx,
                            )
                        } else {
                            v.vault_request(copy, cx)
                        }
                    },
                )
                .action("edit", "重命名", move |v, _, _, cx| {
                    v.show(
                        Dialog::new("重命名凭证").field("名称", name).action(
                            "save",
                            "保存",
                            move |v, f, _, cx| {
                                v.vault_request(Action::Rename(rename, f[0].take()), cx)
                            },
                        ),
                        cx,
                    )
                })
                .action("trash", "删除凭证", move |v, _, _, cx| {
                    v.show(
                        Dialog::new(format!("删除「{}」？", item.name))
                            .description("该操作不可撤销。引用它的连接将需要重新设置认证方式。")
                            .action("close", "取消", |_, _, _, _| {})
                            .action("trash", "确认删除", move |v, _, _, cx| {
                                v.vault_request(Action::Delete(item.id), cx)
                            }),
                        cx,
                    )
                })
                .cancel(|v, _, _, cx| v.credentials(cx)),
            cx,
        )
    }
    fn generate_key(&mut self, cx: &mut Context<Self>) {
        let mut form = Dialog::new(format!("在{}生成密钥对", self.env.title()))
            .field("名称", "")
            .field("公钥注释", "qterm-generated");
        for (label, algorithm) in [
            ("Ed25519", Algorithm::Ed25519),
            ("ECDSA P-256", Algorithm::EcdsaP256),
            ("ECDSA P-384", Algorithm::EcdsaP384),
            ("ECDSA P-521", Algorithm::EcdsaP521),
        ] {
            form = form.action(
                "key",
                format!("生成并保存 · {label}"),
                move |v, f, _, cx| {
                    v.vault_request(
                        Action::Generate {
                            algorithm,
                            name: f[0].take(),
                            comment: f[1].take(),
                        },
                        cx,
                    )
                },
            )
        }
        self.show(form.cancel(|v, _, _, cx| v.credentials(cx)), cx)
    }
    fn import_key(&mut self, cx: &mut Context<Self>) {
        self.pick_paths(false, false, cx, |v, mut paths, cx| {
            let file = paths.remove(0);
            let name = file
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("SSH 私钥")
                .to_owned();
            let description = if v.env.remote.is_some() {
                format!(
                    "私钥和口令将发送到 {} 的凭证库。仅向你信任的服务器导入。",
                    v.env.title()
                )
            } else {
                file.display().to_string()
            };
            v.show(
                Dialog::new("导入 SSH 私钥")
                    .description(description)
                    .field("名称", name)
                    .secret("私钥口令（可选）")
                    .action("save", "确认导入", move |v, f, _, cx| {
                        let phrase =
                            (!f[1].value().is_empty()).then(|| SecretText::new(f[1].take()));
                        v.vault_request(
                            Action::Import {
                                name: f[0].take(),
                                file,
                                phrase,
                            },
                            cx,
                        )
                    })
                    .cancel(|v, _, _, cx| v.credentials(cx)),
                cx,
            )
        })
    }
    fn vault_security(&mut self, cx: &mut Context<Self>) {
        self.show(
            Dialog::new("安全设置与恢复")
                .action("edit", "修改主密码", |v, _, _, cx| {
                    v.show(
                        Dialog::new("修改主密码")
                            .secret("当前主密码")
                            .secret("新主密码")
                            .secret("重复新主密码")
                            .action("save", "保存", |v, f, _, cx| {
                                if f[1].value() != f[2].value() {
                                    return v.message("两次输入的主密码不同", cx);
                                }
                                let old = SecretText::new(f[0].take());
                                let new = SecretText::new(f[1].take());
                                v.vault_request(Action::Change(old, new), cx)
                            }),
                        cx,
                    )
                })
                .action(
                    "refresh",
                    "用恢复密钥重设主密码",
                    |v, _, _, cx| v.recover_vault(cx),
                )
                .action("trash", "清除凭证库…", |v, _, _, cx| {
                    v.clear_vault(cx)
                })
                .cancel(|v, _, _, cx| v.credentials(cx)),
            cx,
        )
    }
    fn clear_vault(&mut self, cx: &mut Context<Self>) {
        self.show(
            Dialog::new(format!("清除{}的凭证库？", self.env.title()))
                .description(
                    "所有凭证与连接中的凭证引用都将删除，恢复密钥也会失效。此操作不可撤销。",
                )
                .field(&format!("输入「{CONFIRM_CLEAR}」"), "")
                .action("close", "取消", |_, _, _, _| {})
                .action("trash", "永久清除", |v, f, _, cx| {
                    v.vault_request(Action::Clear(f[0].take()), cx)
                }),
            cx,
        )
    }
    fn recover_vault(&mut self, cx: &mut Context<Self>) {
        self.pick_paths(false, false, cx, |v, mut files, cx| {
            v.setup_password(Some(files.remove(0)), None, cx)
        })
    }
    fn setup_password(
        &mut self,
        current: Option<PathBuf>,
        draft: Option<SecretText>,
        cx: &mut Context<Self>,
    ) {
        let remote = self.env.remote.is_some();
        let mut text = if current.is_some() {
            "请为新的恢复密钥选择新文件。重设成功后旧密钥会失效。".to_owned()
        } else {
            "请将恢复密钥单独保存在安全位置。取消保存不会创建凭证库。".to_owned()
        };
        if remote && current.is_some() {
            text.push_str("\n当前恢复密钥将发送给该服务器以验证身份。")
        }
        let title = if current.is_some() {
            "重设主密码"
        } else {
            "设置主密码"
        };
        let mut form = Dialog::new(format!("{} · {title}", self.env.title())).description(text);
        for label in ["主密码", "重复主密码"] {
            form.fields.push(Field::new(
                label,
                draft.as_ref().map_or("", SecretText::expose).into(),
                true,
            ))
        }
        self.show(
            form.action("save", "保存恢复密钥并继续", move |v, f, _, cx| {
                if f[0].value() != f[1].value() {
                    return v.message("两次输入的主密码不同", cx);
                }
                let password = SecretText::new(f[0].take());
                let name = if remote {
                    "qterm-server-recovery.key"
                } else {
                    "qterm-recovery.key"
                };
                v.save_path(name, cx, move |v, path, cx| match path {
                    Some(replacement) => v.vault_request(
                        Action::SetPassword {
                            current,
                            replacement,
                            password,
                        },
                        cx,
                    ),
                    None => v.setup_password(current, Some(password), cx),
                });
            }),
            cx,
        )
    }
}
