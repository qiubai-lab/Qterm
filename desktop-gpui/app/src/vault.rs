use crate::{
    dialogs::{
        Dialog, Field,
        manager::{Manager, ManagerItem},
    },
    ui::ButtonTone,
    workbench::Workbench,
};
use gpui::{ClipboardItem, Context};
use qterm_core::domain::{auth::SecretText, credential::GeneratedPrivateKeyAlgorithm as Algorithm};
use qterm_runtime::account::{
    profiles::Edit,
    vault::{Action, CONFIRM_CLEAR, Item, Kind, Outcome},
};
use std::path::PathBuf;

fn references<'a>(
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
    fn vault_request(&mut self, action: Action, cx: &mut Context<Self>) {
        let refresh = matches!(action, Action::Clear(_) | Action::Delete(_));
        let lock = matches!(action, Action::Lock);
        let clear = matches!(action, Action::Clear(_));
        let preferred = match &action {
            Action::Rename(id, _) | Action::Copy(id, _) => Some(id.clone()),
            _ => None,
        };
        let security = self.env.settings.security;
        self.account(
            cx,
            move |a| a.vault(action, security),
            move |v, outcome, cx| {
                let title = format!("{} · 凭证库", v.env.title());
                match outcome {
                    Outcome::Empty => v.setup_password(None, None, cx),
                    Outcome::Locked { legacy:true } => v.show(
                        Dialog::new("检测到旧版凭证库").subtitle(title)
                            .description("当前版本无法解锁或迁移旧版凭证库。清除后可重新设置主密码，现有连接、分组和工作区会保留。")
                            .footer().action("close","关闭",|_,_,_,_|{})
                            .danger_action("trash","清除旧版凭证库…",|v,_,_,cx|v.clear_vault(cx)),cx
                    ),
                    Outcome::Locked { legacy:false } => {
                        let form = Dialog::new(format!("解锁{title}"))
                            .subtitle("输入主密码以访问和修改已保存的密码或 SSH 私钥。")
                            .status_pill("已锁定", false)
                            .secret("主密码")
                            .primary_action("unlock", "解锁凭证库", |v, f, _, cx| {
                                v.vault_request(Action::Unlock(SecretText::new(f[0].take())), cx)
                            }).action(
                                "refresh",
                                "用恢复密钥重设主密码",
                                |v, _, _, cx| v.recover_vault(cx),
                            );
                        v.show(
                            form.danger_action("trash", "清除凭证库…", |v, _, _, cx| {
                                v.clear_vault(cx)
                            }),
                            cx,
                        )
                    }
                    Outcome::Items(rows) => v.vault_menu(title, rows,None, cx),
                    Outcome::Copied(value) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(value.expose().to_owned()));
                        v.return_to_credential(preferred,Some("已复制到系统剪贴板"),cx)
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
                    Outcome::Saved => v.return_to_credential(preferred,None,cx),
                }
            },
        )
    }

    fn return_to_credential(
        &mut self,
        id: Option<String>,
        notice: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let security = self.env.settings.security;
        self.account(
            cx,
            move |a| a.vault(Action::View, security),
            move |v, result, cx| {
                if let Outcome::Items(rows) = result {
                    v.vault_menu(format!("{} · 凭证库", v.env.title()), rows, id, cx);
                    if let Some(text) = notice {
                        v.message(text, cx)
                    }
                } else {
                    v.credentials(cx)
                }
            },
        );
    }

    fn show_public_key(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let security = self.env.settings.security;
        let key = id.clone();
        self.account(
            cx,
            move |a| a.vault(Action::Copy(key, Kind::PrivateKey), security),
            move |v, result, cx| {
                if let Outcome::Copied(public) = result {
                    let back = id.clone();
                    v.show(
                        Dialog::new("OpenSSH 公钥")
                            .wide()
                            .subtitle(name)
                            .description("可将此公钥添加至目标用户的 authorized_keys。")
                            .detail_card(public.expose().to_owned())
                            .footer()
                            .action("back", "返回", move |v, _, _, cx| {
                                v.return_to_credential(Some(back), None, cx)
                            })
                            .primary_action("copy", "复制公钥", move |v, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    public.expose().to_owned(),
                                ));
                                v.return_to_credential(Some(id), Some("已复制公钥"), cx)
                            })
                            .cancel(|v, _, _, cx| v.credentials(cx)),
                        cx,
                    )
                }
            },
        );
    }

    fn vault_menu(
        &mut self,
        title: String,
        mut rows: Vec<Item>,
        preferred: Option<String>,
        cx: &mut Context<Self>,
    ) {
        rows.sort_by_key(|item| matches!(item.kind, Kind::PrivateKey));
        let active = rows
            .iter()
            .position(|row| Some(&row.id) == preferred.as_ref())
            .unwrap_or(0);
        let count = rows.len();
        let mut manager = Manager::new(
            "凭证库为空",
            "点击左上角添加密码、导入 SSH 私钥，或直接生成 Ed25519 / ECDSA 密钥对。",
        )
        .toolbar_button(
            "plus",
            "添加密码",
            ButtonTone::Primary,
            |v, _, _, cx| {
                v.show(
                    Dialog::new("添加密码凭证")
                        .subtitle("密码将使用 AES-256-GCM 加密保存在当前环境的凭证库中。")
                        .field("名称", "")
                        .secret("密码")
                        .footer()
                        .danger_action("close", "取消", |v, _, _, cx| v.credentials(cx))
                        .primary_action("save", "保存", |v, f, _, cx| {
                            let name = f[0].take();
                            let password = SecretText::new(f[1].take());
                            v.vault_request(Action::NewPassword(name, password), cx)
                        })
                        .cancel(|v, _, _, cx| v.credentials(cx)),
                    cx,
                )
            },
        )
        .toolbar_button(
            "download",
            "导入私钥",
            ButtonTone::Default,
            |v, _, _, cx| v.import_key(cx),
        )
        .toolbar_button("key", "生成密钥", ButtonTone::Default, |v, _, _, cx| {
            v.generate_key(cx)
        })
        .footer_button(
            "settings",
            "安全与恢复",
            ButtonTone::Default,
            |v, _, _, cx| v.vault_security(cx),
        )
        .footer_button("lock", "锁定", ButtonTone::Default, |v, _, _, cx| {
            v.vault_request(Action::Lock, cx)
        })
        .footer_button("trash", "清除", ButtonTone::Danger, |v, _, _, cx| {
            v.clear_vault(cx)
        });

        for item in rows {
            let password = matches!(item.kind, Kind::Password);
            let kind_label = match item.kind {
                Kind::Password => "密码",
                Kind::PrivateKey => item.detail.as_deref().unwrap_or("SSH 私钥"),
            };
            let id_copy = item.id.clone();
            let id_rename = item.id.clone();
            let id_delete = item.id.clone();
            let reference_names = references(&self.env.profiles, &item.id);
            let refs = if reference_names.is_empty() {
                "暂无引用".into()
            } else {
                reference_names.join("、")
            };
            let reference_count = reference_names.len();
            let name_delete = item.name.clone();
            let kind = item.kind;
            let mut entry = ManagerItem::new(if password {"lock"}else{"key"}, item.name.clone())
                .secondary(kind_label)
                .badge(format!("{} 个连接",reference_count))
                .detail_title(item.name.clone())
                .detail_subtitle("凭证正文始终加密保存于本地或服务端保险库，不进入连接配置与日志。")
                .meta("凭证类型", kind_label, false)
                .meta("引用连接",refs,false)
                .detail_notice(if password {"密码默认隐藏。仅在确认后才会复制到系统剪贴板。"}else{"可查看和复制 OpenSSH 公钥。私钥正文不会显示在界面中。"})
                .meta(
                    "存储策略",
                    if password {
                        "AES-256-GCM 独立加密，仅明确确认后复制到剪贴板"
                    } else {
                        "私钥正文永不导出，可按需派生并复制 OpenSSH 公钥"
                    },
                    false,
                )
                .action(
                    "copy",
                    if password {
                        "复制密码…"
                    } else {
                        "复制公钥"
                    },
                    ButtonTone::Primary,
                    move |v, _, _, cx| {
                        let copy = Action::Copy(id_copy, kind);
                        if password {
                            v.show(
                                Dialog::new("将密码复制到系统剪贴板？")
                                    .description("其他应用或剪贴板历史记录可能读取该密码。")
                                    .footer()
                                    .action("close", "取消", |v, _, _, cx| v.credentials(cx)).cancel(|v,_,_,cx|v.credentials(cx))
                                    .primary_action("copy", "复制密码", move |v, _, _, cx| {
                                        v.vault_request(copy, cx)
                                    }),
                                cx,
                            )
                        } else {
                            v.vault_request(copy, cx)
                        }
                    },
                )
                .rename_action(move |v,f,_,cx|v.vault_request(Action::Rename(id_rename,f[0].take()),cx))
                .action(
                    "trash",
                    "删除凭证",
                    ButtonTone::Danger,
                    move |v, _, _, cx| {
                        v.show(
                            Dialog::new(format!("删除凭证「{name_delete}」？"))
                                .description(format!("该操作不可撤销。将保留 {reference_count} 个引用此凭证的连接，下次连接前需要重新设置认证方式。"))
                                .footer()
                                .action("close", "取消", |v, _, _, cx| v.credentials(cx)).cancel(|v,_,_,cx|v.credentials(cx))
                                .danger_filled_action(
                                    "trash",
                                    "确认删除",
                                    move |v, _, _, cx| {
                                        v.vault_request(Action::Delete(id_delete), cx)
                                    },
                                ),
                            cx,
                        )
                    },
                );
            if password {
                entry = entry.meta("凭证密码", "••••••••••••", true);
            } else {
                entry = entry.action(
                    "eye",
                    "查看公钥",
                    ButtonTone::Default,
                    move |v, _, _, cx| v.show_public_key(item.id, item.name, cx),
                );
            }
            manager = manager.item(entry);
        }

        self.show(
            Dialog::new("凭证管理")
                .subtitle(format!("{title} · {count} 项凭证"))
                .status_pill("已解锁", true)
                .manager(manager.initial_item(active)),
            cx,
        )
    }

    fn generate_key(&mut self, cx: &mut Context<Self>) {
        let mut form = Dialog::new(format!("在{}生成密钥对", self.env.title()))
            .subtitle("在 Rust 内通过系统 CSPRNG 生成并直接加密存入凭证库。")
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
                    .footer()
                    .danger_action("close", "取消", |v, _, _, cx| v.credentials(cx))
                    .primary_action("save", "确认导入", move |v, f, _, cx| {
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
                .subtitle(self.env.title())
                .action("edit", "修改主密码", |v, _, _, cx| {
                    v.show(
                        Dialog::new("修改主密码")
                            .secret("当前主密码")
                            .secret("新主密码")
                            .secret("重复新主密码")
                            .footer()
                            .danger_action("close", "取消", |v, _, _, cx| v.credentials(cx))
                            .primary_action("save", "保存", |v, f, _, cx| {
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
                .danger_action("trash", "清除凭证库…", |v, _, _, cx| {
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
                .footer()
                .action("close", "取消", |v, _, _, cx| v.credentials(cx))
                .cancel(|v, _, _, cx| v.credentials(cx))
                .danger_filled_action("trash", "永久清除", |v, f, _, cx| {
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
        let mut form = Dialog::new(format!("{} · {title}", self.env.title()))
            .description(text)
            .footer();
        for label in ["主密码", "重复主密码"] {
            form.fields.push(Field::new(
                label,
                draft.as_ref().map_or("", SecretText::expose).into(),
                true,
            ))
        }
        self.show(
            form.primary_action("save", "保存恢复密钥并继续", move |v, f, _, cx| {
                if f[0].value() != f[1].value() || f[0].value().is_empty() {
                    v.setup_password(current, None, cx);
                    return v.message("请输入主密码并确保两次输入一致", cx);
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
