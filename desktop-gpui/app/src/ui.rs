//! Shared, layout-stable UI primitives for Qterm GPUI.
//! Every control fixes its height from `crate::design::size` and keeps a
//! constant 1 px border so hover, focus and selection never shift layout.
#![allow(dead_code)]
use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    theme::Theme,
};
use gpui::{prelude::*, *};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ButtonTone {
    #[default]
    Default,
    Primary,
    Danger,
    DangerFilled,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BannerTone {
    Info,
    Warning,
    Danger,
}

/// Unified floating bottom-of-block status/error banner (zero layout shift).
/// Always mount inside a `.relative()` block container.
pub fn block_banner(
    tone: BannerTone,
    glyph: &'static str,
    message: impl Into<SharedString>,
    t: Theme,
) -> Div {
    let (accent, border_col, fg) = match tone {
        BannerTone::Danger => (t.danger, t.danger, t.danger),
        BannerTone::Warning => (t.warning, t.warning, t.warning),
        BannerTone::Info => (t.accent, t.group_heading_border(), t.text_strong),
    };
    div()
        .absolute()
        .bottom(px(space::MD))
        .left(px(space::MD))
        .right(px(space::MD))
        .overflow_hidden()
        .min_h(px(32.))
        .pl(px(10.))
        .pr(px(space::SM))
        .py(px(space::XS))
        .rounded(px(radius::MD))
        .bg(t.floating_bg())
        .border_1()
        .border_color(rgb(border_col))
        .shadow(t.tooltip_shadow())
        .flex()
        .items_center()
        .gap(px(space::MD))
        .child(icon(glyph, size::ICON_SM, accent))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                .text_color(rgb(fg))
                .truncate()
                .child(message.into()),
        )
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
        .flex()
        .items_center()
        .flex_shrink_0()
        .h(px(18.))
        .px(px(space::SM))
        .rounded(px(radius::SM))
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .typo(Type::MICRO)
        .text_color(rgb(fg))
        .child(label.into())
}

/// Fixed-height single-line feedback slot so validation errors never jump a form.
pub fn feedback_slot(message: Option<&str>, danger: bool, t: Theme) -> Div {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .min_w_0()
        .h(px(size::FEEDBACK_LINE))
        .typo(Type::CAPTION)
        .text_color(rgb(if danger { t.danger } else { t.muted }))
        .truncate()
        .child(message.unwrap_or("").to_owned())
}

pub fn hairline(t: Theme) -> Div {
    div().h(px(1.)).w_full().flex_shrink_0().bg(rgb(t.subtle))
}

/// Compact section overline used across Settings, Vault, Profiles, and Servers.
pub fn section_heading(label: impl Into<SharedString>, t: Theme) -> Div {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .h(px(20.))
        .typo(Type::LABEL)
        .text_color(rgb(t.muted))
        .child(label.into())
}

pub fn status_badge(
    label: impl Into<SharedString>,
    dot: Option<u32>,
    fg: u32,
    bg: u32,
    border: u32,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(space::XS))
        .flex_shrink_0()
        .h(px(18.))
        .px(px(space::SM))
        .rounded(px(radius::SM))
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .typo(Type::MICRO)
        .text_color(rgb(fg))
        .when_some(dot, |d, color| {
            d.child(
                div()
                    .size(px(5.))
                    .rounded_full()
                    .flex_shrink_0()
                    .bg(rgb(color)),
            )
        })
        .child(label.into())
}

/// 28 px square ghost icon button matching the specimen kit.
pub fn ghost_icon_button(
    id: impl Into<ElementId>,
    name: &'static str,
    hint: impl Into<SharedString>,
    t: Theme,
) -> Stateful<Div> {
    let hint = hint.into();
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(hint.clone())
        .tooltip(tip(hint, t))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(size::CONTROL_MD))
        .rounded(px(radius::MD))
        .bg(rgb(t.surface))
        .border_1()
        .border_color(rgb(t.border))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(t.hover)))
        .active(|s| s.opacity(opacity::PRESSED))
        .child(icon(name, size::ICON_SM, t.icon))
}

/// Fixed-height, layout-stable list row with constant 1 px border, horizontal
/// active fade, and a 2 px left accent indicator bar.
pub fn list_row(id: impl Into<ElementId>, selected: bool, detail: bool, t: Theme) -> Stateful<Div> {
    div()
        .id(id.into())
        .relative()
        .overflow_hidden()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(px(space::MD))
        .h(px(if detail { size::ROW_DETAIL } else { size::ROW }))
        .px(px(space::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(transparent_black())
        .when(selected, |d| {
            d.bg(t.active_row_bg())
                .border_color(rgb(t.selection_border()))
        })
        .cursor_pointer()
        .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
        .text_color(rgb(if selected { t.text_strong } else { t.text }))
        .hover(move |s| {
            if selected {
                s
            } else {
                s.bg(rgb(t.hover)).text_color(rgb(t.text_strong))
            }
        })
}

/// Compact centered empty-state card with fixed iconography and typography.
pub fn empty_state(
    glyph: &'static str,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    t: Theme,
) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(space::MD))
        .p(px(space::XXL))
        .child(
            div()
                .size(px(36.))
                .rounded(px(radius::LG))
                .bg(rgb(t.panel_bg()))
                .border_1()
                .border_color(rgb(t.subtle))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(glyph, size::ICON_LG, t.icon)),
        )
        .child(
            div()
                .typo(Type::TITLE_SM)
                .text_color(rgb(t.text_strong))
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(320.))
                .typo(Type::BODY_SM)
                .text_color(rgb(t.muted))
                .child(subtitle.into()),
        )
}

/// Shared modal backdrop with theme-aware scrim and reduced-motion fade-in.
pub fn modal_backdrop(
    anim_id: &'static str,
    panel: impl IntoElement,
    t: Theme,
    reduce_motion: bool,
) -> Div {
    let duration = crate::design::motion::duration(crate::design::motion::DIALOG, reduce_motion);
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.scrim_bg())
        .occlude()
        .child(div().child(panel).with_animation(
            anim_id,
            Animation::new(duration).with_easing(ease_out_quint()),
            |d, p| d.opacity(opacity::ENTER_FROM + (1. - opacity::ENTER_FROM) * p),
        ))
}

/// Shared modal outer container with fixed width, max viewport bounds, and floating material.
pub fn dialog_shell(
    id: &'static str,
    title: impl Into<SharedString>,
    width: f32,
    t: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Dialog)
        .aria_label(title.into())
        .flex()
        .flex_col()
        .w(px(width))
        .max_w(relative(0.92))
        .max_h(relative(0.86))
        .overflow_hidden()
        .rounded(px(radius::XL))
        .bg(t.floating_bg())
        .border_1()
        .border_color(t.floating_border())
        .shadow(t.floating_shadow())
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
    let primary = matches!(tone, ButtonTone::Primary | ButtonTone::DangerFilled);
    let role = if primary {
        Type::BODY_STRONG.weight(FontWeight::SEMIBOLD)
    } else {
        Type::BODY_STRONG
    };
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(label.clone())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(space::SM))
        .h(px(size::CONTROL_MD))
        .px(px(space::LG))
        .flex_shrink_0()
        .rounded(px(radius::MD))
        .cursor_pointer()
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(if focused { t.focus } else { border }))
        .shadow(t.button_surface_shadow(primary))
        .typo(role)
        .text_color(rgb(fg))
        .hover(move |s| s.bg(rgb(hover_bg)))
        .active(|s| s.opacity(opacity::PRESSED))
        .when(!name.is_empty(), |d| d.child(icon(name, size::ICON_SM, fg)))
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
        .h(px(size::CONTROL_SM))
        .min_w(px(size::CONTROL_SM))
        .gap(px(space::XS))
        .flex_shrink_0()
        .rounded(px(radius::MD))
        .border_1()
        .border_color(if selected {
            rgb(t.group_heading_border()).into()
        } else {
            transparent_black()
        })
        .cursor_pointer()
        .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
        .text_color(rgb(if selected { t.accent } else { t.muted }))
        .when(selected, |d| d.bg(rgb(t.accent_bg)))
        .hover(move |s| {
            if is_close {
                s.bg(rgb(t.danger_bg)).text_color(rgb(t.danger))
            } else {
                s.bg(rgb(t.hover)).text_color(rgb(t.text_strong))
            }
        })
        .when(!name.is_empty(), |d| {
            d.child(icon(
                name,
                size::ICON_SM,
                if selected { t.accent } else { t.icon },
            ))
        })
        .when(!label.is_empty(), |d| d.px(px(space::MD)).child(label))
}

struct Hint(SharedString, Theme);
impl Render for Hint {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.1;
        let duration =
            crate::design::motion::duration(crate::design::motion::TOOLTIP, cx.reduce_motion());
        div()
            .max_w(px(size::TOOLTIP_MAX_WIDTH))
            .px(px(space::MD))
            .py(px(space::XS))
            .rounded(px(radius::MD))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.tooltip_shadow())
            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
            .text_color(rgb(t.text_strong))
            .child(self.0.clone())
            .with_animation(
                "tooltip-in",
                Animation::new(duration).with_easing(ease_out_quint()),
                |d, p| d.opacity(0.45 + 0.55 * p),
            )
    }
}

pub fn tip(
    label: impl Into<SharedString>,
    t: Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let label = label.into();
    move |_, cx| cx.new(|_| Hint(label.clone(), t)).into()
}
