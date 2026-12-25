use crate::{dialogs::Dialog, workbench::Workbench};
use gpui::Context;
use qterm_core::domain::{
    auth::SecretText,
    configuration_merge::{MergeCategoryStatus, MergeOptions},
};
use qterm_runtime::{
    Desktop,
    configuration::{Prepared, Source},
};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

fn status(name: &str, category: &MergeCategoryStatus) -> String {
    format!(
        "{name} · {}",
        category
            .error
            .clone()
            .unwrap_or_else(|| category.count.to_string())
    )
}
impl Workbench {
    pub fn configuration(&mut self, cx: &mut Context<Self>) {
        if self.env.remote.is_some() {
            return;
        }
        self.io(
            cx,
            |host| host.next_directory(),
            |v, next, cx| {
                let pending = next != v.host.root;
                let mut description = format!("当前目录\n{}", v.host.root.display());
                if pending {
                    description.push_str(&format!("\n下次启动\n{}", next.display()))
                }
                if !v.host.location_managed() {
                    description.push_str("\n本次由 --config-dir 指定目录。")
                }
                let mut menu = Dialog::new("本机配置")
                    .description(description)
                    .action("files", "在文件管理器中打开", |v, _, _, cx| {
                        cx.reveal_path(&v.host.root)
                    })
                    .action("save", "创建独立备份", |v, _, _, cx| v.backup(cx));
                if !pending {
                    menu = menu.action("download", "合并其他配置", |v, _, _, cx| {
                        v.select_source(cx)
                    });
                }
                if v.host.location_managed() {
                    menu = menu.action("edit", "更改下次启动目录", |v, _, _, cx| {
                        v.pick_paths(true, false, cx, |v, mut paths, cx| {
                            v.change_directory(paths.remove(0), cx)
                        })
                    });
                    if let Ok(default) = Desktop::default_root() {
                        menu = menu.action(
                            "refresh",
                            "使用 GPUI 默认目录",
                            move |v, _, _, cx| v.change_directory(default, cx),
                        )
                    }
                    if pending {
                        menu = menu.action("back", "取消待生效的切换", |v, _, _, cx| {
                            v.change_directory(v.host.root.clone(), cx)
                        })
                    }
                }
                v.show(menu.cancel(|v, _, _, cx| v.settings(cx)), cx)
            },
        )
    }
    fn change_directory(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.show(
            Dialog::new("下次启动使用此目录？")
                .description(format!(
                    "{}\n当前文件不会移动。用备份恢复时，请选择包含 data 和 device 的备份目录。",
                    path.display()
                ))
                .action("close", "取消", |v, _, _, cx| v.configuration(cx))
                .action("check", "确认", move |v, _, _, cx| {
                    v.io(
                        cx,
                        move |host| host.change_location(&path),
                        |v, _, cx| v.configuration(cx),
                    )
                }),
            cx,
        )
    }
    fn backup(&mut self, cx: &mut Context<Self>) {
        self.show(Dialog::new("创建配置备份").description("将连接、加密凭证库、已知主机、规则和设备设置复制到新目录。请选择受保护的位置。临时会话、草稿与缓存不包含在内。")
            .action("files","选择备份位置",|v,_,_,cx|{
                v.pick_paths(true,false,cx,|v,mut paths,cx|{
                    if v.env.queue.as_ref().is_none_or(|q|q.pending() || q.error.is_some()){
                        return v.message("工作区尚未保存，请等待保存或处理错误",cx)
                    }
                    let parent=paths.remove(0);
                    v.io(cx,move|h|h.backup(&parent),|v,path,cx|v.show(Dialog::new("已创建独立备份").description(path.display().to_string())
                        .action("files","查看备份",move|_,_,_,cx|cx.reveal_path(&path)),cx))
                })
            }),cx)
    }
    fn select_source(&mut self, cx: &mut Context<Self>) {
        self.pick_paths(true, false, cx, |v, mut paths, cx| {
            let directory = paths.remove(0);
            v.io(
                cx,
                move |h| h.scan(&directory),
                |v, source, cx| v.merge_options(source, cx),
            )
        })
    }
    fn merge_options(&mut self, source: Source, cx: &mut Context<Self>) {
        let scan = &source.scan;
        let mut dialog = Dialog::new("合并到当前配置").description(format!(
            "{}\n{}\n{}\n{}\n仅合并所选数据。导入凭证前请先解锁当前凭证库。",
            scan.source,
            status("连接和分组", &scan.connections),
            status("转发规则", &scan.network),
            status("凭证", &scan.credentials)
        ));
        let choices = [
            ("连接和分组", true, false, false),
            ("连接、分组和转发规则", true, true, false),
            ("仅凭证", false, false, true),
            ("连接、分组和凭证", true, false, true),
            ("全部合并", true, true, true),
        ];
        let shared = Rc::new(RefCell::new(Some(source)));
        for (title, connections, network, credentials) in choices {
            let source = shared.clone();
            dialog = dialog.action("forward", title, move |v, _, _, cx| {
                let Some(source) = source.borrow_mut().take() else {
                    return;
                };
                let options = MergeOptions {
                    connections,
                    network,
                    credentials,
                };
                if credentials && source.scan.credentials.count > 0 {
                    v.show(
                        Dialog::new("解锁来源凭证库").secret("来源主密码").action(
                            "search",
                            "生成合并预览",
                            move |v, f, _, cx| {
                                v.preview_merge(
                                    source,
                                    options,
                                    Some(SecretText::new(f[0].take())),
                                    cx,
                                )
                            },
                        ),
                        cx,
                    )
                } else {
                    v.preview_merge(source, options, None, cx)
                }
            })
        }
        self.show(dialog, cx)
    }
    fn preview_merge(
        &mut self,
        source: Source,
        options: MergeOptions,
        password: Option<SecretText>,
        cx: &mut Context<Self>,
    ) {
        self.io(
            cx,
            move |h| source.preview(&h, options, password),
            |v, prepared, cx| v.confirm_merge(prepared, cx),
        )
    }
    fn confirm_merge(&mut self, prepared: Prepared, cx: &mut Context<Self>) {
        let mut rows = vec![format!(
            "共 {} 项。现有连接和凭证保留，转发规则需手动启动。",
            prepared.details.len()
        )];
        for item in &prepared.details {
            let category = match item.category {
                "connections" => "连接",
                "groups" => "分组",
                "credentials" => "凭证",
                "network" => "转发",
                other => other,
            };
            let outcome = match item.outcome {
                "added" => "新增",
                "skipped" => "跳过",
                "renamed" => "重命名",
                "invalid" => "无效",
                other => other,
            };
            let mut row = format!("{outcome} · {category} · {}", item.name);
            if item.target_name != item.name {
                row.push_str(&format!(" → {}", item.target_name))
            }
            if !item.note.is_empty() {
                row.push_str(&format!("（{}）", item.note))
            }
            rows.push(row);
        }
        let mut dialog = Dialog::new("合并预览").description(rows.join("\n")).action(
            "close",
            "取消",
            |_, _, _, _| {},
        );
        if prepared.changed {
            dialog = dialog.action("check", "确认合并", move |v, _, _, cx| {
                v.io(
                    cx,
                    move |h| {
                        prepared.commit(&h)?;
                        h.profiles.list().map_err(|e| e.to_string())
                    },
                    |v, profiles, cx| {
                        v.env.profiles = profiles;
                        for t in v.env.tools.values_mut() {
                            if t.network.is_some() {
                                t.initialized = false
                            }
                        }
                        v.message("配置合并完成", cx)
                    },
                )
            });
        }
        self.show(dialog, cx)
    }

    pub fn about(&mut self, cx: &mut Context<Self>) {
        let modifier = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+Shift+"
        };
        let close = if cfg!(target_os = "macos") {
            "⌘W"
        } else {
            "Ctrl+W"
        };
        let version = env!("CARGO_PKG_VERSION");
        let auto_check = self.env.settings.updates.auto_check_on_startup;
        let mut dialog = Dialog::new(format!("关于 Qterm GPUI  v{version}"))
            .wide()
            .subtitle("原生 GPUI 桌面工作台 · 纯 Rust SSH / SFTP / 远程 API")
            .description("顶部标签切换工作区，右侧工具栏打开面板，拖动面板标题可调整分屏布局。本机和每台服务器独立保存连接、凭证与工作区。")
            .detail_card(format!(
                "配置目录：{}\n启动检查更新：{}\n\n快捷键：\n{modifier}T  新建工作区    {modifier}D  左右分屏    {close}  关闭面板\nShift+F10  终端菜单    Ctrl+Tab  切换工作区",
                self.host.root.display(),
                if auto_check { "已开启" } else { "已关闭" }
            ))
            .footer();
        if self.env.remote.is_none() {
            dialog = dialog.action(
                "refresh",
                if auto_check {
                    "关闭启动检查更新"
                } else {
                    "开启启动检查更新"
                },
                move |v, _, _, cx| v.save_update_preference(!auto_check, cx),
            );
        }
        dialog = dialog
            .action("settings", "系统设置", |v, _, _, cx| v.settings(cx))
            .primary_action("check", "关闭", |_, _, _, _| {});
        self.show(dialog, cx);
    }

    pub fn guide(&mut self, cx: &mut Context<Self>) {
        let modifier = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+Shift+"
        };
        let close = if cfg!(target_os = "macos") {
            "⌘W"
        } else {
            "Ctrl+W"
        };
        let version = env!("CARGO_PKG_VERSION");
        self.show(Dialog::new(format!("Qterm GPUI  {version}")).description(format!(
            "顶部标签切换工作区，右侧工具栏打开面板。拖动面板标题可以调整布局。\n\n{modifier}T    新建工作区\n{modifier}D    左右分屏\n{close}    关闭面板\nShift+F10    终端菜单\n\n本机和每台服务器独立保存连接、凭证与工作区。"))
            .action("terminal","进入工作区",|_,_,_,_|{})
            .action("connect","选择或添加 SSH 连接",|v,_,_,cx|v.connections(cx))
            .action("server","连接 Qterm 服务器",|v,_,_,cx|v.servers(cx))
            .action("key","管理凭证库",|v,_,_,cx|v.credentials(cx)),cx)
    }
}
