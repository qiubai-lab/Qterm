//! First-run tour. Targets publish their bounds during prepaint so the card and
//! highlight follow the same frame even while the window or a split is resizing.
use super::Dialog;
use crate::{
    design::{Type, Typography, motion, radius, size, space},
    popover::clamp_origin,
    ui::{action_button, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc, time::Instant};

struct Step {
    target: &'static str,
    icon: &'static str,
    title: &'static str,
    body: &'static str,
}

const STEPS: &[Step] = &[
    Step {
        target: "",
        icon: "terminal",
        title: "欢迎使用 Qterm",
        body: "一起认识工作区、终端和右侧的常用工具。你可以随时跳过，之后在「关于」里重新开始。",
    },
    Step {
        target: "workspaces",
        icon: "workspace",
        title: "组织你的工作区",
        body: "点击标签或侧栏中的名称切换工作区，用加号新建一个。每个工作区都可以排列自己的终端和工具面板。",
    },
    Step {
        target: "connection",
        icon: "connect",
        title: "切换终端连接",
        body: "点击终端左上角的连接名称，选择本地终端或已保存的 SSH 连接。每个终端可以连接不同的主机。",
    },
    Step {
        target: "actions",
        icon: "splitHorizontal",
        title: "搜索输出与分屏",
        body: "终端标题栏右侧可以搜索或清除输出，也可以上下、左右分屏。窗口较窄时，点击省略号查看这些操作。",
    },
    Step {
        target: "files",
        icon: "files",
        title: "浏览与编辑文件",
        body: "点击「文件管理」浏览目录、预览和编辑文件。从终端标题栏打开文件夹，可以直接进入当前终端的目录。",
    },
    Step {
        target: "network",
        icon: "network",
        title: "管理端口转发",
        body: "通过「网络管理」为 SSH 连接配置本地转发、远程转发或 SOCKS5 代理，并查看规则的运行状态。",
    },
    Step {
        target: "git",
        icon: "git",
        title: "查看代码更改",
        body: "在「Git 管理」里查看仓库状态和文件差异，暂存更改并提交。也可以从终端标题栏打开当前仓库。",
    },
    Step {
        target: "about",
        icon: "help",
        title: "随时重看引导",
        body: "点击右侧工具栏底部的「关于」，再点右上角的「重新引导」，就能从头浏览。现在可以开始使用工作区了。",
    },
];

#[derive(Default)]
pub(super) struct Guide {
    index: usize,
    pub(super) anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
}

#[derive(Default)]
struct Highlight {
    bounds: crate::ui::transition::Presence<Bounds<Pixels>>,
    corners: Option<(CardSlide, CardSlide)>,
}

impl Highlight {
    fn sample(
        &mut self,
        target: Option<Bounds<Pixels>>,
        now: Instant,
        reduced: bool,
    ) -> Option<(Bounds<Pixels>, f32, bool)> {
        let Some((bounds, frame)) =
            self.bounds
                .frame(target, crate::ui::transition::PICKER, reduced)
        else {
            self.corners = None;
            return None;
        };
        let (start, end) = self.corners.get_or_insert_with(|| {
            (
                CardSlide::at(bounds.origin, now),
                CardSlide::at(bounds.bottom_right(), now),
            )
        });
        let from = start.move_to(bounds.origin, now, reduced);
        let to = end.move_to(bounds.bottom_right(), now, reduced);
        let current = Bounds::from_corners(from, to);
        Some((current, frame.opacity, frame.moving || current != bounds))
    }
}

struct CardSlide {
    from: Point<Pixels>,
    to: Point<Pixels>,
    started: Instant,
}

impl CardSlide {
    fn at(position: Point<Pixels>, now: Instant) -> Self {
        Self {
            from: position,
            to: position,
            started: now,
        }
    }

    fn sample(&self, now: Instant) -> Point<Pixels> {
        let elapsed = now.duration_since(self.started);
        let duration = motion::duration(motion::BASE, false);
        if elapsed >= duration {
            return self.to;
        }
        let progress = motion::ease_in_out_cubic(elapsed.as_secs_f32() / duration.as_secs_f32());
        self.from + (self.to - self.from) * progress
    }

    fn move_to(&mut self, target: Point<Pixels>, now: Instant, reduced: bool) -> Point<Pixels> {
        if reduced {
            *self = Self::at(target, now);
            return target;
        }
        let current = self.sample(now);
        if self.to != target {
            self.from = current;
            self.to = target;
            self.started = now;
        }
        current
    }
}

fn card_origin(
    viewport: Size<Pixels>,
    target: Option<Bounds<Pixels>>,
    beside: bool,
) -> Point<Pixels> {
    let w = px(size::GUIDE_WIDTH);
    let h = px(size::GUIDE_HEIGHT);
    let gap = px(space::LG);
    let pos = match target {
        Some(b) if beside => point(b.left() - w - gap, b.center().y - h / 2.),
        Some(b) => {
            let below = b.bottom() + gap;
            let y = if below + h + gap <= viewport.height {
                below
            } else {
                b.top() - gap - h
            };
            point(b.center().x - w / 2., y)
        }
        None => point(
            (viewport.width - px(size::RAIL_WIDTH) - w) / 2.,
            (viewport.height + px(size::TITLEBAR) - h) / 2.,
        ),
    };
    clamp_origin(pos, size::GUIDE_WIDTH, size::GUIDE_HEIGHT, viewport)
}

impl Workbench {
    pub fn guide(&mut self, cx: &mut Context<Self>) {
        self.show_guide_step(0, cx);
    }

    fn show_guide_step(&mut self, index: usize, cx: &mut Context<Self>) {
        let mut d = Dialog::new(STEPS[index].title).action("", "跳过", |_, _, _, _| {});
        if index > 0 {
            d = d.action("", "上一步", move |v, _, _, cx| {
                v.show_guide_step(index - 1, cx)
            });
        }
        let last = index + 1 == STEPS.len();
        let next = if last {
            "完成"
        } else if index == 0 {
            "开始引导"
        } else {
            "下一步"
        };
        d = d.primary_action(
            if last { "check" } else { "forward" },
            next,
            move |v, _, _, cx| {
                if !last {
                    v.show_guide_step(index + 1, cx);
                }
            },
        );
        d.selected = d.choices.len() - 1;
        d.guide = Some(Guide {
            index,
            ..Default::default()
        });
        self.show(d, cx);
    }

    pub(crate) fn guide_anchor(
        &self,
        target: &str,
        preferred: bool,
    ) -> Option<impl IntoElement + use<>> {
        let dialog = self
            .dialogs
            .last()
            .or_else(|| self.closing_dialogs.last())?;
        let guide = dialog.guide.as_ref()?;
        (STEPS[guide.index].target == target).then(|| {
            let anchor = guide.anchor.clone();
            canvas(
                move |b, window, _| {
                    let visible = b.intersect(&window.content_mask().bounds);
                    if !visible.is_empty() && (preferred || anchor.get().is_none()) {
                        anchor.set(Some(visible));
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        })
    }

    pub(super) fn guide_view(
        &self,
        d: &Dialog,
        guide: &Guide,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let step = &STEPS[guide.index];
        let step_number = guide.index + 1;
        let mut footer = div().flex().items_center().gap(px(space::XS));
        for (i, choice) in d.choices.iter().enumerate() {
            let primary = i + 1 == d.choices.len();
            let button = action_button(
                ("guide-action", i),
                choice.icon,
                choice.label.clone(),
                choice.tone,
                t,
                d.selected == i,
            )
            .when(!primary, |b| {
                b.bg(transparent_black())
                    .shadow(Vec::new())
                    .border_color(if d.selected == i {
                        rgb(t.focus).into()
                    } else {
                        transparent_black()
                    })
            })
            .on_click(cx.listener(move |v, _, window, cx| v.finish(Some(i), window, cx)));
            footer = footer.child(button);
            if i == 0 {
                footer = footer.child(div().flex_1());
            }
        }
        let progress =
            div()
                .flex()
                .items_center()
                .gap(px(space::XXS))
                .children((0..STEPS.len()).map(|i| {
                    div()
                        .w(px(space::MD))
                        .h(px(space::XXS))
                        .rounded_full()
                        .bg(rgb(if i < step_number {
                            t.signature
                        } else {
                            t.border
                        }))
                }));
        let card = div()
            .id("guide-card")
            .role(Role::Dialog)
            .aria_label(format!(
                "使用引导 · {step_number}/{} · {}",
                STEPS.len(),
                step.title
            ))
            .flex()
            .flex_col()
            .w(px(size::GUIDE_WIDTH))
            .h(px(size::GUIDE_HEIGHT))
            .p(px(space::XL))
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .shadow(t.floating_shadow())
            .border_1()
            .border_color(rgb(t.signature))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .child(icon(step.icon, size::ICON_SM, t.signature))
                    .child(
                        div()
                            .typo(Type::LABEL)
                            .font_features(crate::theme::tabular_figures())
                            .text_color(rgb(t.muted))
                            .child(format!("使用引导 · {step_number} / {}", STEPS.len())),
                    )
                    .child(div().flex_1())
                    .child(progress),
            )
            .child(
                div()
                    .mt(px(space::LG))
                    .typo(Type::DISPLAY)
                    .text_color(rgb(t.text_strong))
                    .child(step.title),
            )
            .child(
                div()
                    .mt(px(space::SM))
                    .typo(Type::BODY)
                    .text_color(rgb(t.text))
                    .child(step.body),
            )
            .child(div().flex_1())
            .when_some(d.error.clone(), |el, error| {
                el.child(
                    div()
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.danger))
                        .child(error),
                )
            })
            .child(footer);
        let anchor = guide.anchor.clone();
        let beside = matches!(step.target, "files" | "network" | "git" | "about");
        canvas(
            move |b, window, cx| {
                let target = anchor.take();
                let destination = card_origin(b.size, target, beside);
                let now = Instant::now();
                // A stable element key carries the card across steps, including reversals.
                let slide = window.use_keyed_state("guide-card-slide", cx, |_, _| {
                    CardSlide::at(destination, now)
                });
                let reduced = cx.reduce_motion();
                let pos = slide.update(cx, |slide, _| slide.move_to(destination, now, reduced));
                let highlight = window
                    .use_keyed_state("guide-highlight", cx, |_, _| Highlight::default())
                    .update(cx, |highlight, _| highlight.sample(target, now, reduced));
                if pos != destination || highlight.is_some_and(|(_, _, moving)| moving) {
                    window.request_animation_frame();
                }
                let pos = clamp_origin(pos, size::GUIDE_WIDTH, size::GUIDE_HEIGHT, b.size);
                let mut overlay = div()
                    .size_full()
                    .occlude()
                    .when_some(highlight, |el, (r, opacity, _)| {
                        el.child(
                            div()
                                .absolute()
                                .opacity(opacity)
                                .left(r.left())
                                .top(r.top())
                                .w(r.size.width)
                                .h(r.size.height)
                                .rounded(px(radius::MD))
                                .border_1()
                                .border_color(rgb(t.signature)),
                        )
                    })
                    .child(div().absolute().left(pos.x).top(pos.y).child(card))
                    .into_any_element();
                overlay.prepaint_as_root(b.origin, b.size.into(), window, cx);
                overlay
            },
            |_, mut overlay, window, cx| overlay.paint(window, cx),
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{CardSlide, Highlight, card_origin, motion, size};
    use gpui::{Bounds, point, px};
    use std::time::Instant;

    #[test]
    fn reversing_a_slide_starts_at_the_current_position() {
        let now = Instant::now();
        let home = point(px(40.), px(300.));
        let next = point(px(440.), px(60.));
        let mut slide = CardSlide::at(home, now);
        assert_eq!(slide.move_to(next, now, false), home);
        let duration = motion::duration(motion::BASE, false);
        let halfway = now + duration / 2;
        let mid = slide.move_to(next, halfway, false);
        assert!(mid.x > home.x && mid.x < next.x && mid.y < home.y && mid.y > next.y);
        assert_eq!(slide.move_to(home, halfway, false), mid);
        assert_eq!(slide.move_to(home, halfway + duration, false), home);
        assert_eq!(slide.move_to(next, halfway + duration, true), next);
    }

    #[test]
    fn highlight_interpolates_both_corners_and_can_reverse() {
        let a = Bounds::new(point(px(20.), px(60.)), gpui::size(px(120.), px(26.)));
        let b = Bounds::new(point(px(240.), px(88.)), gpui::size(px(40.), px(42.)));
        let now = Instant::now();
        let mut highlight = Highlight::default();
        highlight.sample(Some(a), now, true);
        assert_eq!(highlight.sample(Some(b), now, false).unwrap().0, a);
        let mid = now + motion::duration(motion::BASE, false) / 2;
        let halfway = highlight.sample(Some(b), mid, false).unwrap().0;
        assert_eq!(halfway.origin, point(px(130.), px(74.)));
        assert_eq!(halfway.size, gpui::size(px(80.), px(34.)));
        assert_eq!(highlight.sample(Some(a), mid, false).unwrap().0, halfway);
        assert!(highlight.sample(None, mid, true).is_none());
    }

    #[test]
    fn guide_fits_minimum_window_and_keeps_targets_visible() {
        let viewport = gpui::size(px(520.), px(410.));
        let card_size = gpui::size(px(size::GUIDE_WIDTH), px(size::GUIDE_HEIGHT));
        for (target, beside) in [
            (
                Bounds::new(point(px(154.), px(0.)), gpui::size(px(192.), px(35.))),
                false,
            ),
            (
                Bounds::new(point(px(275.), px(340.)), gpui::size(px(176.), px(24.))),
                false,
            ),
            (
                Bounds::new(point(px(465.), px(364.)), gpui::size(px(48.), px(42.))),
                true,
            ),
        ] {
            let card = Bounds::new(card_origin(viewport, Some(target), beside), card_size);
            assert!(card.left() >= px(0.) && card.top() >= px(0.));
            assert!(card.right() <= viewport.width && card.bottom() <= viewport.height);
            assert!(card.intersect(&target).is_empty());
        }
    }
}
