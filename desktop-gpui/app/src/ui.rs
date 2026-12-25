use crate::theme::Theme;
use gpui::{prelude::*, *};

pub fn icon(name: &'static str, side: f32, color: u32) -> impl IntoElement {
    svg()
        .path(format!("{name}.svg"))
        .text_color(rgb(color))
        .size(px(side))
        .flex_shrink_0()
}
pub fn tool(
    id: impl Into<SharedString>,
    name: &'static str,
    label: impl Into<SharedString>,
    t: Theme,
    selected: bool,
) -> Stateful<Div> {
    let label = label.into();
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(if label.is_empty() {
            SharedString::from(match name {
                "plus" => "新建",
                "close" => "关闭",
                "back" => "返回",
                "refresh" => "刷新",
                "search" => "查找",
                "more" => "更多操作",
                "connect" => "选择连接",
                "splitHorizontal" => "左右分屏",
                "splitVertical" => "上下分屏",
                "edit" => "编辑",
                "save" => "保存",
                "copy" => "复制",
                "trash" => "删除",
                "clear" => "清除",
                "folderPlus" => "新建目录",
                "filePlus" => "新建文件",
                "download" => "下载",
                "upload" => "上传",
                "minimize" | "windowMinimize" => "最小化",
                "maximize" | "windowMaximize" => "最大化或还原",
                "windowClose" => "关闭窗口",
                "server" => "服务环境",
                "workspace" => "工作区",
                "restore" => "还原",
                "terminal" => "终端",
                "network" => "网络",
                "unlock" => "解锁",
                "lock" => "锁定",
                "expand" => "展开",
                "forward" => "前进",
                "cancel" => "取消",
                "up" => "上一个",
                "down" => "下一个",
                "check" => "确认",
                other => other,
            })
        } else {
            label.clone()
        })
        .flex()
        .items_center()
        .justify_center()
        .h(px(28.))
        .min_w(px(28.))
        .gap_1()
        .flex_shrink_0()
        .rounded_md()
        .cursor_pointer()
        .text_size(px(12.))
        .text_color(rgb(if selected { t.accent } else { t.muted }))
        .when(selected, |d| d.bg(rgb(t.accent_bg)))
        .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text)))
        .when(!name.is_empty(), |d| {
            d.child(icon(name, 15., if selected { t.accent } else { t.muted }))
        })
        .when(!label.is_empty(), |d| d.px_2().child(label))
}
