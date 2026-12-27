//! Shared, layout-stable UI primitives for Qterm GPUI.
//! Every control fixes its height from `crate::design::size` and keeps a
//! constant 1 px border so hover, focus and selection never shift layout.
#![allow(dead_code)]
mod read_only_text;
pub(crate) use read_only_text::{ReadOnlyText, read_only_frame};
pub mod transition;
use crate::{
    design::{Type, Typography, motion, opacity, radius, size, space},
    theme::Theme,
};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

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

pub fn bytes(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{:.1} KiB", n as f64 / 1024.),
        1_048_576..=1_073_741_823 => format!("{:.1} MiB", n as f64 / 1_048_576.),
        _ => format!("{:.1} GiB", n as f64 / 1_073_741_824.),
    }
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
        .hover_tip(hint, t)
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
                s.bg(t.row_hover_bg())
                    .border_color(t.row_hover_border())
                    .text_color(rgb(t.text_strong))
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

/// Keep the original icon and label in flow so the button still sizes to them.
/// The status only paints over the primary button's interior.
pub fn primary_progress(
    button: Stateful<Div>,
    status: &'static str,
    t: Theme,
    cx: &App,
) -> Stateful<Div> {
    let reduced = cx.reduce_motion();
    let spinner = svg()
        .path("spinner.svg")
        .size(px(size::ICON_SM))
        .flex_shrink_0()
        .text_color(rgb(t.primary_action_contrast))
        .when(!reduced, |svg| {
            svg.with_timed_transformation(TimedTransformation::rotation(
                motion::duration(motion::SPINNER, reduced),
                Transformation::default(),
            ))
        });
    button
        .relative()
        .aria_label(status)
        .cursor(CursorStyle::Arrow)
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(radius::MD))
                .bg(rgb(t.primary_action))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(space::XS))
                .child(spinner)
                .child(status),
        )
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
        .when(label.is_empty(), |d| d.hover_tip(description, t))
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

fn hint_frame(t: Theme) -> Div {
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
}

struct Hint(SharedString, Theme);
impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        hint_frame(self.1).child(self.0.clone())
    }
}

struct HoverTipGlobal(WeakEntity<HoverTipOverlay>);
impl Global for HoverTipGlobal {}

struct HoverTip {
    key: ElementId,
    view: AnyView,
    anchor: Bounds<Pixels>,
    transition: transition::Transition,
    visible: bool,
}

#[derive(Default)]
pub struct HoverTipOverlay {
    tips: Vec<HoverTip>,
}

impl HoverTipOverlay {
    pub fn new(cx: &mut App) -> Entity<Self> {
        let entity = cx.new(|_| Self::default());
        cx.set_global(HoverTipGlobal(entity.downgrade()));
        entity
    }

    fn handle(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<HoverTipGlobal>()?.0.upgrade()
    }

    fn show(key: ElementId, view: AnyView, anchor: Bounds<Pixels>, cx: &mut App) {
        let Some(handle) = Self::handle(cx) else {
            return;
        };
        handle.update(cx, |this, cx| {
            for tip in &mut this.tips {
                tip.visible = false;
            }
            let transition = this
                .tips
                .iter()
                .position(|tip| tip.key == key)
                .map(|i| this.tips.remove(i).transition)
                .unwrap_or_default();
            this.tips.push(HoverTip {
                key,
                view,
                anchor,
                transition,
                visible: true,
            });
            cx.notify();
        });
    }

    fn hide(key: &ElementId, cx: &mut App) {
        let Some(handle) = Self::handle(cx) else {
            return;
        };
        handle.update(cx, |this, cx| {
            if let Some(tip) = this
                .tips
                .iter_mut()
                .find(|tip| tip.key == *key && tip.visible)
            {
                tip.visible = false;
                cx.notify();
            }
        });
    }
}

pub fn clear_hover_tip(cx: &mut App) {
    if let Some(handle) = HoverTipOverlay::handle(cx) {
        handle.update(cx, |this, cx| {
            if !this.tips.is_empty() {
                this.tips.clear();
                cx.notify();
            }
        });
    }
}

impl Render for HoverTipOverlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut layers = Vec::new();
        self.tips.retain(|tip| {
            let Some(frame) =
                tip.transition
                    .frame(tip.visible, transition::TIP, cx.reduce_motion())
            else {
                return false;
            };
            if frame.moving {
                window.request_animation_frame();
            }
            let anchor = tip.anchor;
            let mut bubble = div()
                .opacity(frame.opacity)
                .child(tip.view.clone())
                .into_any_element();
            // Measure rich and text tips alike. Keep the bubble out of hit testing
            // so a fading tip never steals hover from its anchor.
            layers.push(
                canvas(
                    move |bounds, window, cx| {
                        let size = bubble.layout_as_root(
                            gpui::size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                            window,
                            cx,
                        );
                        let gap = px(6. - frame.offset);
                        let below = anchor.bottom() + gap;
                        let above = anchor.top() - gap - size.height;
                        let y = if anchor.bottom() + px(14.) + size.height > bounds.bottom()
                            && above >= px(8.)
                        {
                            above
                        } else {
                            below
                        };
                        let pos = crate::popover::clamp_origin(
                            point(anchor.center().x - size.width * 0.5, y),
                            size.width.into(),
                            size.height.into(),
                            bounds.size,
                        );
                        bubble.prepaint_at(pos, window, cx);
                        bubble
                    },
                    |_, mut el, window, cx| el.paint(window, cx),
                )
                .absolute()
                .inset_0(),
            );
            true
        });
        div().absolute().inset_0().children(layers)
    }
}

pub trait HoverTipExt: Sized {
    fn hover_tip(self, text: impl Into<SharedString>, t: Theme) -> Self {
        let text = text.into();
        self.hover_tip_view(move |_, cx| cx.new(|_| Hint(text.clone(), t)).into())
    }
    fn hover_tip_view(self, build: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self;
}

impl HoverTipExt for Stateful<Div> {
    fn hover_tip_view(
        mut self,
        build: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    ) -> Self {
        let Some(key) = self.interactivity().element_id.clone() else {
            return self;
        };
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let capture = bounds.clone();
        self.child(
            canvas(move |b, _, _| capture.set(b), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .on_mouse_down(MouseButton::Left, {
            let key = key.clone();
            move |_, _, cx| HoverTipOverlay::hide(&key, cx)
        })
        .on_hover(move |hovered, window, cx| {
            if *hovered {
                let anchor = bounds.get();
                if !anchor.is_empty() {
                    HoverTipOverlay::show(key.clone(), build(window, cx), anchor, cx);
                }
            } else {
                HoverTipOverlay::hide(&key, cx);
            }
        })
    }
}

/// Auto-hide reveal state for overlay block scrollbars (appear on scroll, delay then fade out).
#[derive(Default, Clone, Copy, Debug)]
pub struct ScrollReveal {
    pub seq: u64,
    pub enter_seq: u64,
    pub fade_seq: u64,
    pub visible: bool,
    pub fading: bool,
}

impl ScrollReveal {
    pub fn trigger(&mut self) -> u64 {
        if !self.visible || self.fading {
            self.enter_seq = self.enter_seq.wrapping_add(1);
        }
        self.visible = true;
        self.fading = false;
        self.seq = self.seq.wrapping_add(1);
        self.seq
    }

    pub fn begin_fade(&mut self, seq: u64) -> bool {
        if self.seq == seq && self.visible && !self.fading {
            self.fading = true;
            self.fade_seq = self.fade_seq.wrapping_add(1);
            true
        } else {
            false
        }
    }

    pub fn finish_fade(&mut self, seq: u64) -> bool {
        if self.seq == seq && self.fading {
            self.visible = false;
            self.fading = false;
            true
        } else {
            false
        }
    }
}

#[derive(Clone)]
pub enum ScrollMetrics {
    Handle(ScrollHandle),
    UniformList(UniformListScrollHandle),
    List(ListState),
    Fractional {
        ratio: f32,
        progress: f32,
        active: bool,
    },
}

impl ScrollMetrics {
    fn measure(&self) -> Option<(f32, f32, bool)> {
        match self {
            Self::Handle(h) => {
                let max_y = f32::from(h.max_offset().y);
                if max_y <= 0.5 {
                    return None;
                }
                let vp_h = f32::from(h.bounds().size.height).max(1.);
                let scroll_y = (-f32::from(h.offset().y)).clamp(0., max_y);
                Some((vp_h / (vp_h + max_y), scroll_y / max_y, false))
            }
            Self::UniformList(u) => {
                let h = u.0.borrow().base_handle.clone();
                Self::Handle(h).measure()
            }
            Self::List(l) => {
                let max_y = f32::from(l.max_offset_for_scrollbar().y);
                if max_y <= 0.5 {
                    return None;
                }
                let vp_h = f32::from(l.viewport_bounds().size.height).max(1.);
                let scroll_y = (-f32::from(l.scroll_px_offset_for_scrollbar().y)).clamp(0., max_y);
                Some((vp_h / (vp_h + max_y), scroll_y / max_y, false))
            }
            Self::Fractional {
                ratio,
                progress,
                active,
            } => Some((ratio.clamp(0.02, 1.0), progress.clamp(0.0, 1.0), *active)),
        }
    }
}

/// Unified slim auto-hide overlay scrollbar flush against the right border of a block.
pub fn overlay_scrollbar(
    id: impl Into<SharedString>,
    metrics: ScrollMetrics,
    reveal: ScrollReveal,
    t: Theme,
    reduced: bool,
) -> AnyElement {
    if !reveal.visible {
        return div().into_any_element();
    }
    let id = id.into();
    let fading = reveal.fading;
    let anim_id = SharedString::from(format!(
        "sb-{id}-{}-{}",
        if fading { "out" } else { "in" },
        if fading {
            reveal.fade_seq
        } else {
            reveal.enter_seq
        }
    ));
    let ms = if fading {
        crate::design::motion::SLOW
    } else {
        crate::design::motion::FAST
    };
    let track = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let Some((ratio, progress, active)) = metrics.measure() else {
                return;
            };
            let track_h = f32::from(bounds.size.height);
            if track_h <= 8. {
                return;
            }
            let thumb_h = (track_h * ratio).clamp(24., track_h);
            let top = (track_h - thumb_h) * progress;
            let thumb_w = 3.5_f32;
            let thumb = Bounds::new(
                point(bounds.right() - px(thumb_w), bounds.top() + px(top)),
                size(px(thumb_w), px(thumb_h)),
            );
            let mut quad = fill(thumb, t.scrollbar_thumb(active));
            quad.corner_radii = Corners::all(px(2.));
            window.paint_quad(quad);
        },
    )
    .size_full();

    div()
        .absolute()
        .top(px(4.))
        .bottom(px(4.))
        .right(px(2.))
        .w(px(4.))
        .child(track)
        .with_animation(
            anim_id,
            Animation::new(crate::design::motion::duration(ms, reduced))
                .with_easing(crate::design::motion::ease_out_cubic),
            move |d, p| d.opacity(if fading { 1.0 - p } else { p }),
        )
        .into_any_element()
}
