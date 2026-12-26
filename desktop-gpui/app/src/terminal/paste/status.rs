use crate::{
    design::{Type, Typography, radius, size, space},
    theme::{Theme, tabular_figures},
    ui::{HoverTipExt, bytes, icon, tool_with_hint, transition},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone)]
pub(crate) struct Status {
    pub(super) id: Uuid,
    name: SharedString,
    remote: bool,
    pasted: bool,
    sent: u64,
    total: Option<u64>,
    speed: u64,
}

impl Status {
    pub(super) fn new(id: Uuid, name: SharedString, remote: bool) -> Self {
        Self {
            id,
            name,
            remote,
            pasted: false,
            sent: 0,
            total: None,
            speed: 0,
        }
    }

    pub(super) fn update(&mut self, sent: u64, total: u64, elapsed: Duration) {
        self.sent = sent.min(total);
        self.total = Some(total);
        self.speed = if elapsed.is_zero() {
            0
        } else {
            (self.sent as f64 / elapsed.as_secs_f64()).round() as u64
        };
    }

    // A small upload may finish before the first progress refresh.
    pub(super) fn finish(&mut self, last: Option<(u64, u64, Duration)>) {
        if let Some((_, total, elapsed)) = last {
            self.update(total, total, elapsed);
        }
        self.pasted = true;
    }

    fn title(&self) -> &'static str {
        if self.pasted {
            "已粘贴"
        } else if !self.remote {
            "准备粘贴"
        } else if self.total.is_none() {
            "准备上传"
        } else if self.total == Some(self.sent) {
            "正在暂存"
        } else {
            "正在上传"
        }
    }

    fn progress(&self) -> (f32, String) {
        if !self.remote {
            return (0., self.total.map(bytes).unwrap_or_default());
        }
        if self.pasted || self.total == Some(self.sent) {
            return (1., "100%".into());
        }
        let Some(total) = self.total else {
            return (0., "0%".into());
        };
        let percent = u128::from(self.sent) * 100 / u128::from(total);
        (self.sent as f32 / total as f32, format!("{percent}%"))
    }

    pub(in crate::terminal) fn view(
        self,
        block: &str,
        width: f32,
        motion: transition::Frame,
        t: Theme,
        cx: &Context<Workbench>,
    ) -> impl IntoElement {
        let inset = space::MD + space::XXS;
        let width = (width - 2. * inset).clamp(0., size::PASTE_TOAST_WIDTH);
        let id = self.id;
        let title = self.title();
        let (fraction, info) = self.progress();
        let glyph = if self.pasted {
            "checkCircle"
        } else if self.remote {
            "upload"
        } else {
            "copy"
        };
        let hint = if self.pasted {
            "关闭提示"
        } else if self.remote {
            "取消上传 · Esc"
        } else {
            "取消粘贴 · Esc"
        };
        let block = block.to_owned();
        let row = div()
            .h(px(size::CONTROL_MD))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(space::SM))
            .when(width >= 200., |d| {
                d.child(
                    div()
                        .size(px(size::CONTROL_MD))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(rgb(t.group_heading_border()))
                        .bg(rgb(t.accent_bg))
                        .child(icon(glyph, size::ICON_SM, t.accent)),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::XS))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .typo(Type::LABEL.weight(FontWeight::SEMIBOLD))
                                    .text_color(rgb(t.selection_marker))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_color(rgb(t.accent))
                                    .font_features(tabular_figures())
                                    .child(info.clone()),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("paste-name-{id}")))
                            .truncate()
                            .hover_tip(self.name.clone(), t)
                            .child(self.name.clone()),
                    ),
            )
            .child(
                tool_with_hint(
                    SharedString::from(format!("paste-close-{id}")),
                    "close",
                    "",
                    t,
                    false,
                    hint,
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    if motion.closing {
                        return;
                    }
                    if let Some(pane) = v.env.panes.get_mut(&block)
                        && pane.paste_status.as_ref().is_some_and(|s| s.id == id)
                    {
                        pane.paste_status = None;
                        if v.pasting.as_ref().is_some_and(|f| f.id == id) {
                            v.pasting = None;
                        }
                        cx.notify();
                    }
                })),
            );
        let mut label = format!("{title} {} {info}", self.name);
        let mut card = div()
            .id(SharedString::from(format!("paste-status-{id}")))
            .absolute()
            .bottom(px(inset))
            .right(px(inset))
            .w(px(width))
            .p(px(space::MD))
            .flex()
            .flex_col()
            .gap(px(space::XS))
            .overflow_hidden()
            .rounded(px(radius::XL))
            .border_1()
            .border_color(rgb(t.group_heading_border()))
            .bg(t.floating_bg())
            .shadow(t.tooltip_shadow())
            .typo(Type::CAPTION)
            .text_color(rgb(t.muted))
            .occlude()
            .cursor_default()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(row);
        // The transfer row stays mounted even while preparing and after the
        // path is pasted. Only local paths skip it for their entire lifetime.
        if self.remote {
            let sizes = match self.total {
                Some(total) => format!("{} / {}", bytes(self.sent), bytes(total)),
                None if self.pasted => "已完成".into(),
                None => "正在计算文件大小…".into(),
            };
            let rate = if self.speed > 0 {
                format!("{}/s", bytes(self.speed))
            } else {
                String::new()
            };
            label.push_str(&format!(" {sizes} {rate}"));
            card = card
                .child(
                    div()
                        .h(px(space::XS))
                        .flex_shrink_0()
                        .w_full()
                        .rounded_full()
                        .overflow_hidden()
                        .bg(rgb(t.border))
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction))
                                .rounded_full()
                                .bg(rgb(t.accent)),
                        ),
                )
                .child(
                    div()
                        .h(px(Type::CAPTION.line))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(space::XS))
                        .font_features(tabular_figures())
                        .child(div().min_w_0().truncate().child(sizes))
                        .when(width >= 220., |d| {
                            d.child(div().flex_shrink_0().child(rate))
                        }),
                );
        }
        motion.apply(card.role(Role::Label).aria_label(label))
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Status, Uuid};

    #[test]
    fn transfer_stays_visible_with_final_metrics_until_dismissed() {
        let id = Uuid::new_v4();
        let mut status = Status::new(id, "clipboard.png".into(), true);
        assert_eq!(status.title(), "准备上传");
        assert_eq!(status.progress().0, 0.);
        status.update(1536, 4096, Duration::from_secs(2));
        assert_eq!(status.title(), "正在上传");
        assert_eq!(status.progress(), (0.375, "37%".into()));
        assert_eq!(status.speed, 768);
        status.update(4095, 4096, Duration::from_secs(3));
        assert_eq!(status.progress().1, "99%");
        let elapsed = Duration::from_secs(4);
        status.update(4096, 4096, elapsed);
        assert_eq!(status.title(), "正在暂存");
        status.finish(Some((4096, 4096, elapsed)));
        assert_eq!(status.id, id);
        assert!(status.remote);
        assert_eq!(status.title(), "已粘贴");
        assert_eq!(status.progress(), (1., "100%".into()));
        assert_eq!(
            (status.sent, status.total, status.speed),
            (4096, Some(4096), 1024)
        );
    }

    #[test]
    fn fast_and_empty_uploads_finish_before_the_first_refresh() {
        for size in [0, 32768] {
            let mut status = Status::new(Uuid::new_v4(), "file".into(), true);
            status.finish(Some((size, size, Duration::ZERO)));
            assert_eq!(status.progress(), (1., "100%".into()));
            assert_eq!(status.total, Some(size));
        }
        let mut local = Status::new(Uuid::new_v4(), "file".into(), false);
        local.finish(Some((0, 0, Duration::ZERO)));
        assert_eq!(local.title(), "已粘贴");
        assert_eq!(local.progress().1, "0 B");
        let mut directory = Status::new(Uuid::new_v4(), "folder".into(), false);
        directory.finish(None);
        assert!(directory.progress().1.is_empty());
    }
}
