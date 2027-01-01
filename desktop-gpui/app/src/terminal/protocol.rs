//! Terminal protocol badge tooltip.
use crate::theme::{Theme, mono};
use gpui::{prelude::*, *};

pub(super) struct ProtocolTooltip {
    pub osc7_enabled: bool,
    pub workspace: crate::settings::WorkspacePreferences,
    pub directory: Option<String>,
    pub notifications_enabled: bool,
    pub theme: Theme,
}

impl Render for ProtocolTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let row = |code: &'static str, desc: &'static str| {
            div()
                .flex()
                .items_baseline()
                .gap(px(8.))
                .py(px(1.))
                .child(
                    div()
                        .w(px(48.))
                        .flex_shrink_0()
                        .font_family(mono())
                        .text_size(px(9.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(px(15.))
                        .text_color(rgb(t.text_strong))
                        .child(code),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(10.))
                        .line_height(px(15.))
                        .text_color(rgb(t.muted))
                        .child(desc),
                )
        };

        let mut protocols = div()
            .flex()
            .flex_col()
            .when(self.osc7_enabled, |d| {
                d.mt(px(5.))
                    .pt(px(5.))
                    .border_t_1()
                    .border_color(rgb(t.subtle))
            })
            .when(self.workspace.osc7501_enabled, |d| {
                d.child(row("OSC 7501", "程序上报的任务状态"))
            })
            .when(self.workspace.osc133_enabled, |d| {
                d.child(row("OSC 133", "Shell 命令执行状态"))
            })
            .when(self.workspace.osc9_4_enabled, |d| {
                d.child(row("OSC 9;4", "根据应用进度判断任务是否运行"))
            })
            .child(row("OSC 52", "应用复制到本机剪贴板 · 只写，不读取"))
            .child(row("OSC 8", "HTTP(S) 超链接，确认后打开"));

        if self.notifications_enabled {
            protocols = protocols
                .child(row("BEL", "响铃信号，提醒关注终端"))
                .child(row("OSC 9", "发送通知正文"))
                .child(row("OSC 777", "发送通知标题和正文"));
        }

        let mut card = div()
            .w(px(278.))
            .max_w(px(320.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(6.))
            .bg(t.floating_bg())
            .border_1()
            .border_color(rgb(t.group_heading_border()))
            .shadow(t.floating_shadow())
            .flex()
            .flex_col();

        if self.osc7_enabled {
            let ready = self.directory.is_some();
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .py(px(1.))
                            .child(
                                div()
                                    .w(px(48.))
                                    .flex_shrink_0()
                                    .font_family(mono())
                                    .text_size(px(9.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .line_height(px(15.))
                                    .text_color(rgb(t.text_strong))
                                    .child("OSC 7"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(4.))
                                    .text_size(px(10.))
                                    .line_height(px(15.))
                                    .child(div().text_color(rgb(t.muted)).child("同步当前目录 ·"))
                                    .child(
                                        div()
                                            .text_color(rgb(if ready { t.accent } else { t.dim }))
                                            .child(if ready {
                                                "已收到目录"
                                            } else {
                                                "等待目录上报"
                                            }),
                                    ),
                            ),
                    )
                    .when_some(self.directory.clone(), |col, cwd| {
                        col.child(
                            div()
                                .pl(px(56.))
                                .font_family(mono())
                                .text_size(px(9.))
                                .line_height(px(13.))
                                .text_color(rgb(t.dim))
                                .truncate()
                                .child(cwd),
                        )
                    }),
            );
        }

        card.child(protocols)
    }
}
