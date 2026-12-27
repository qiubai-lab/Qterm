use super::{Filter, LogDialog, LogTab};
use crate::{
    design::{Type, Typography, radius, size, space},
    dialogs::Dialog,
    theme::tabular_figures,
    ui::{ButtonTone, HoverTipExt, action_button, dialog_shell, icon, status_badge, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

pub(super) struct Content {
    pub filters: Div,
    pub body: Div,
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

    pub(crate) fn log_dialog_view(
        &self,
        d: &Dialog,
        log: &LogDialog,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let narrow = viewport.width < px(780.);
        let Content {
            filters,
            body,
            actions,
            status,
            warning,
            hint,
        } = match log.tab {
            LogTab::Access => self.access_log_view(&log.access, narrow, cx),
            LogTab::Sync => self.sync_log_view(log, cx),
        };
        let mut tabs = div()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .h_full()
            .flex_shrink_0();
        for (i, (tab, label)) in [(LogTab::Access, "访问日志"), (LogTab::Sync, "同步记录")]
            .into_iter()
            .enumerate()
        {
            let active = log.tab == tab;
            tabs = tabs.child(
                div()
                    .id(("log-tab", i))
                    .role(Role::Tab)
                    .aria_label(label)
                    .aria_selected(active)
                    .flex()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .px(px(space::MD))
                    .border_b_2()
                    .typo(Type::BODY_STRONG)
                    .when(active, |el| {
                        el.border_color(rgb(t.accent)).text_color(rgb(t.accent))
                    })
                    .when(!active, |el| {
                        el.cursor_pointer()
                            .border_color(transparent_black())
                            .text_color(rgb(t.muted))
                            .hover(move |s| s.text_color(rgb(t.text_strong)))
                            .on_click(cx.listener(move |v, _, _, cx| v.select_log_tab(tab, cx)))
                    })
                    .child(label),
            );
        }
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
            .child(tabs)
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
