use super::{Filter, LogDialog, LogTab};
use crate::{
    design::{Type, Typography, motion, opacity, radius, size, space},
    dialogs::Dialog,
    theme::tabular_figures,
    ui::{ButtonTone, HoverTipExt, action_button, dialog_shell, icon, status_badge, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

pub(super) struct Controls {
    pub filters: Div,
    pub actions: Div,
    pub status: String,
    pub warning: bool,
    pub hint: String,
}

impl Workbench {
    pub(super) fn log_segments(
        &self,
        id: &'static str,
        labels: [&'static str; 3],
        selected: usize,
        change: impl Fn(&mut Self, usize, &mut Context<Self>) + Clone + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let mut group = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(size::CONTROL_SM))
            .p(px(space::XXS))
            .gap(px(space::XXS))
            .rounded(px(radius::MD))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.subtle));
        for (i, label) in labels.into_iter().enumerate() {
            let change = change.clone();
            group = group.child(
                div()
                    .id((id, i))
                    .role(Role::Tab)
                    .aria_label(label)
                    .aria_selected(selected == i)
                    .h_full()
                    .px(px(space::MD))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                    .when(selected == i, |el| {
                        el.bg(t.segmented_thumb_bg())
                            .text_color(rgb(t.segmented_thumb_fg()))
                    })
                    .when(selected != i, |el| {
                        el.text_color(rgb(t.muted))
                            .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text)))
                    })
                    .child(label)
                    .on_click(cx.listener(move |v, _, _, cx| change(v, i, cx))),
            );
        }
        group
    }

    fn log_tabs(&self, selected: LogTab, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        const TABS: [(LogTab, &str); 2] =
            [(LogTab::Access, "访问日志"), (LogTab::Sync, "同步记录")];
        const WIDTH: f32 = 4. * Type::LABEL.size + 2. * space::MD;
        let segment = || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .w(px(WIDTH))
                .flex_shrink_0()
                .typo(Type::LABEL)
        };

        let mut track = div().relative().flex().h_full();
        let mut labels = div()
            .absolute()
            .top_0()
            .bottom_0()
            .flex()
            .text_color(rgb(t.segmented_thumb_fg()));
        for (i, (tab, label)) in TABS.into_iter().enumerate() {
            let current = selected == tab;
            track = track.child(
                segment()
                    .id(("log-tab", i))
                    .role(Role::Tab)
                    .aria_label(label)
                    .aria_selected(current)
                    .rounded(px(radius::SM))
                    .text_color(rgb(t.muted))
                    .when(!current, |el| {
                        el.cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text_strong)))
                            .active(|s| s.opacity(opacity::PRESSED))
                            .on_click(cx.listener(move |v, _, _, cx| v.select_log_tab(tab, cx)))
                    })
                    .child(label),
            );
            labels = labels.child(segment().child(label));
        }
        // Clip the selected ink to the thumb. The text stays aligned with the fixed
        // buttons even while the thumb straddles both labels or reverses direction.
        let thumb = div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(WIDTH))
            .rounded(px(radius::SM))
            .bg(t.segmented_thumb_bg())
            .shadow(t.button_surface_shadow(false))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(radius::SM))
                    .border_1()
                    .border_color(rgb(t.selection_border())),
            )
            .with_spring(
                "log-tab-thumb",
                SpringAnimation::new(motion::SPRING_CONTROL)
                    .to(selected == LogTab::Sync)
                    .with_epsilon(0.005),
                move |el, phase| {
                    let offset = px(phase.interpolate_clamped(0., WIDTH));
                    el.left(offset).child(labels.left(-offset))
                },
            );
        div()
            .h(px(size::TAB))
            .flex_shrink_0()
            .p(px(space::XXS))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(t.border))
            .bg(rgb(t.panel_bg()))
            .child(track.child(thumb))
    }

    pub(crate) fn log_dialog_view(
        &self,
        d: &Dialog,
        log: &LogDialog,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let narrow = viewport.width < px(780.);
        let Controls {
            filters,
            actions,
            status,
            warning,
            hint,
        } = match log.tab {
            LogTab::Access => self.access_log_controls(&log.access, cx),
            LogTab::Sync => self.sync_log_controls(log, cx),
        };
        // Only the table and inspector travel. Controls always target the selected tab.
        let direction = if log.tab == LogTab::Sync { 1. } else { -1. };
        let body = log
            .pages
            .pages(
                log.tab,
                point(direction, 0.),
                cx.reduce_motion(),
                |tab, _| match tab {
                    LogTab::Access => self
                        .access_log_body(&log.access, narrow, cx)
                        .into_any_element(),
                    LogTab::Sync => self.sync_log_body(log, cx).into_any_element(),
                },
            )
            .flex_1()
            .min_h_0()
            .overflow_hidden();
        let ink = if warning { t.warning } else { t.accent };
        let mut header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(space::MD))
            .h(px(size::DIALOG_HEADER))
            .px(px(space::XL))
            .bg(t.dialog_header_bg(false))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .size(px(size::CONTROL_MD))
                    .rounded(px(radius::MD))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .child(icon("history", size::ICON_SM, t.accent)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .typo(Type::TITLE)
                    .text_color(rgb(t.text_strong))
                    .child(d.title.clone()),
            )
            .child(self.log_tabs(log.tab, cx))
            .child(
                status_badge(
                    status,
                    Some(ink),
                    ink,
                    if warning { t.warning_bg } else { t.accent_bg },
                    if warning {
                        ink
                    } else {
                        t.group_heading_border()
                    },
                )
                .font_features(tabular_figures()),
            )
            .child(div().flex_1().min_w_0());
        let mut extra_row = None;
        if narrow {
            extra_row = Some(
                div()
                    .px(px(space::XL))
                    .h(px(size::NOTICE_HEIGHT))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .child(filters),
            );
        } else {
            header = header.child(filters);
        }
        header = header.child(
            tool("dialog-dismiss", "close", "", t, false)
                .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
        );
        let tab = log.tab;
        let footer = div()
            .h(px(size::DIALOG_FOOTER))
            .px(px(space::XL))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(space::MD))
            .child(
                div()
                    .id("log-hint")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .typo(Type::CAPTION)
                    .text_color(rgb(t.dim))
                    .when(narrow || warning, |d| d.hover_tip(hint.clone(), t))
                    .child(hint),
            )
            .child(actions)
            .child(
                action_button(
                    "log-refresh",
                    "refresh",
                    "最新记录",
                    ButtonTone::Default,
                    t,
                    false,
                )
                .on_click(cx.listener(move |v, _, _, cx| match tab {
                    LogTab::Access => v.access_log(Filter::default(), cx),
                    LogTab::Sync => v.refresh_sync_log(cx),
                })),
            )
            .child(
                action_button("log-close", "check", "关闭", ButtonTone::Primary, t, true)
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            );
        let panel = dialog_shell("dialog", d.title.clone(), 740., t)
            .h(px(520.))
            .child(header)
            .children(extra_row)
            .child(body)
            .child(footer);
        self.dialog_backdrop(d, panel, cx)
    }
}
