use crate::{dialogs::Dialog, workbench::Workbench};
use gpui::Context;

impl Workbench {
    pub(crate) fn backup(&mut self, cx: &mut Context<Self>) {
        self.show(
            Dialog::new("创建配置备份")
                .description("将连接、加密凭证库、已知主机、规则和设备设置复制到新目录。请选择受保护的位置。临时会话、草稿与缓存不包含在内。")
                .footer()
                .danger_action("close", "取消", |_, _, _, _| {})
                .primary_action("files", "选择备份位置", |v, _, _, cx| {
                    v.pick_paths(true, false, cx, |v, mut paths, cx| {
                        if v.env
                            .queue
                            .as_ref()
                            .is_none_or(|q| q.pending() || q.error.is_some())
                        {
                            return v.message("工作区尚未保存，请等待保存或处理错误", cx);
                        }
                        let parent = paths.remove(0);
                        v.io(
                            cx,
                            move |h| h.backup(&parent),
                            |v, path, cx| {
                                v.show(
                                    Dialog::new("已创建独立备份")
                                        .description(path.display().to_string())
                                        .footer()
                                        .action("close", "关闭", |_, _, _, _| {})
                                        .primary_action("files", "查看备份", move |_, _, _, cx| {
                                            cx.reveal_path(&path)
                                        }),
                                    cx,
                                )
                            },
                        )
                    })
                }),
            cx,
        )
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
