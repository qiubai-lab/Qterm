use super::Dialog;
use crate::{
    design::{Type, Typography, size, space},
    ui::{ReadOnlyText, read_only_frame, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_terminal::{Link, LinkSource};
use uuid::Uuid;

impl Workbench {
    pub(crate) fn confirm_terminal_link(
        &mut self,
        generation: Uuid,
        link: Link,
        cx: &mut Context<Self>,
    ) {
        let target = ReadOnlyText::new(link.uri);
        let uri = target.clone();
        let mut dialog = Dialog::new("打开链接？")
            .subtitle(match link.source {
                LinkSource::Osc8 => "终端 OSC 8 链接请求",
                LinkSource::Text => "终端文本链接请求",
            })
            .description("终端输出可能由远程主机或程序生成，请确认域名和路径可信。")
            .footer()
            .danger_action("close", "取消", |_, _, _, _| {})
            .primary_action(
                "externalLink",
                "外部浏览器打开",
                move |view, _, _, cx| {
                    if view.env.locked || view.terminal().is_none_or(|s| s.generation != generation)
                    {
                        return;
                    }
                    // Always use the address the user reviewed, never a fresh hit test.
                    if view.smoke {
                        std::fs::write(view.host.root.join("browser.request"), uri.value())
                            .unwrap();
                    } else {
                        cx.open_url(uri.value());
                    }
                },
            );
        dialog.link_target = Some(target);
        self.show(dialog, cx);
    }

    pub(super) fn link_target_view(&self, target: &ReadOnlyText, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let copy = target.clone();
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(space::XS))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(size::CONTROL_SM))
                    .typo(Type::LABEL)
                    .text_color(rgb(t.warning))
                    .child("实际访问地址")
                    .child(
                        tool("copy-terminal-url", "copy", "复制完整地址", t, false).on_click(
                            cx.listener(move |v, _, _, cx| {
                                if !v.smoke {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        copy.value().to_owned(),
                                    ));
                                }
                                copy.select_all();
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                read_only_frame(t, target.focused())
                    .min_h(px(size::READ_ONLY_TEXT_MIN))
                    .child(target.view("terminal-url", "实际访问地址", t, cx)),
            )
    }
}
