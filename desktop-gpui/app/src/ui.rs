use crate::theme::Theme;
use gpui::{prelude::*, *};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ButtonTone {
    #[default]
    Default,
    Primary,
    Danger,
    DangerFilled,
}

pub fn icon(name: &'static str, side: f32, color: u32) -> impl IntoElement {
    svg()
        .path(format!("{name}.svg"))
        .text_color(rgb(color))
        .size(px(side))
        .flex_shrink_0()
}

pub fn badge(label: impl Into<SharedString>, fg: u32, bg: u32, border: u32) -> Div {
    div()
        .flex_shrink_0()
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .text_size(px(10.))
        .line_height(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(fg))
        .child(label.into())
}

pub fn action_button(
    id: impl Into<ElementId>,
    name: &'static str,
    label: impl Into<SharedString>,
    tone: ButtonTone,
    t: Theme,
    focused: bool,
) -> Stateful<Div> {
    let (bg, fg, border, hover_bg) = match tone {
        ButtonTone::Default => (t.raised, t.text, t.border, t.hover),
        ButtonTone::Primary => (
            t.primary_action,
            t.primary_action_contrast,
            t.primary_action,
            t.primary_action,
        ),
        ButtonTone::Danger => (t.surface, t.danger, t.danger, t.danger_bg),
        ButtonTone::DangerFilled => (t.danger, t.accent_contrast, t.danger, t.danger),
    };
    let label = label.into();
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(label.clone())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(32.))
        .px_3()
        .flex_shrink_0()
        .rounded_md()
        .cursor_pointer()
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(if focused { t.focus } else { border }))
        .text_size(px(12.))
        .font_weight(
            if matches!(tone, ButtonTone::Primary | ButtonTone::DangerFilled) {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            },
        )
        .text_color(rgb(fg))
        .hover(move |s| s.bg(rgb(hover_bg)))
        .active(|s| s.opacity(0.76))
        .when(!name.is_empty(), |d| d.child(icon(name, 14., fg)))
        .child(label)
}

pub fn tool(
    id: impl Into<SharedString>,
    name: &'static str,
    label: impl Into<SharedString>,
    t: Theme,
    selected: bool,
) -> Stateful<Div> {
    let label = label.into();
    let description = if label.is_empty() {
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
            "files" => "文件管理",
            "git" => "Git 管理",
            "network" => "网络管理",
            "unlock" => "解锁",
            "lock" => "锁定",
            "expand" => "展开",
            "forward" => "前进",
            "cancel" => "取消",
            "up" => "上一个",
            "down" => "下一个",
            "check" => "确认",
            "help" => "关于",
            "pin" => "置顶窗口",
            other => other,
        })
    } else {
        label.clone()
    };
    tool_with_hint(id, name, label, t, selected, description)
}

pub fn tool_with_hint(
    id: impl Into<SharedString>,
    name: &'static str,
    label: impl Into<SharedString>,
    t: Theme,
    selected: bool,
    hint: impl Into<SharedString>,
) -> Stateful<Div> {
    let description = hint.into();
    let label = label.into();
    let is_close = name == "close";
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(description.clone())
        .tooltip(tip(description, t))
        .active(move |s| s.bg(rgb(t.selection_surface)))
        .flex()
        .items_center()
        .justify_center()
        .h(px(26.))
        .min_w(px(26.))
        .gap_1()
        .flex_shrink_0()
        .rounded_md()
        .cursor_pointer()
        .text_size(px(12.))
        .text_color(rgb(if selected { t.accent } else { t.muted }))
        .when(selected, |d| d.bg(rgb(t.accent_bg)))
        .hover(move |s| {
            if is_close {
                s.bg(rgb(t.danger_bg)).text_color(rgb(t.danger))
            } else {
                s.bg(rgb(t.hover)).text_color(rgb(t.text))
            }
        })
        .when(!name.is_empty(), |d| {
            d.child(icon(name, 14., if selected { t.accent } else { t.icon }))
        })
        .when(!label.is_empty(), |d| d.px_2().child(label))
}

struct Hint(SharedString, Theme);
impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.1;
        div()
            .max_w(px(340.))
            .px(px(8.))
            .py(px(4.5))
            .rounded(px(5.))
            .bg(t.floating_bg())
            .border_1()
            .border_color(rgb(t.group_heading_border()))
            .shadow(t.floating_shadow())
            .text_size(px(10.))
            .line_height(px(14.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(t.text_strong))
            .child(self.0.clone())
    }
}
pub fn tip(
    label: impl Into<SharedString>,
    t: Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let label = label.into();
    move |_, cx| cx.new(|_| Hint(label.clone(), t)).into()
}
