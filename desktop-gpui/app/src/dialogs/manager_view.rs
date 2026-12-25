//! Presentation rendering for the two-column Manager dialog.
use super::{Dialog, manager::Manager};
use crate::{
    theme::mono,
    ui::{ButtonTone, action_button, badge, icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

impl Workbench {
    pub(super) fn manager_dialog_view(
        &self,
        d: &Dialog,
        m: &Manager,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let mut sidebar = div()
            .w(px(222.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(rgb(t.chrome))
            .border_r_1()
            .border_color(rgb(t.subtle));

        if !m.toolbar.is_empty() {
            let mut bar = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(5.))
                .p_2()
                .flex_shrink_0()
                .border_b_1()
                .border_color(rgb(t.subtle));
            for (i, btn) in m.toolbar.iter().enumerate() {
                let primary = btn.tone == ButtonTone::Primary;
                bar = bar.child(
                    div()
                        .id(("mgr-tb", i))
                        .role(Role::Button)
                        .aria_label(btn.label.clone())
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .h(px(27.))
                        .px_2()
                        .rounded(px(5.))
                        .cursor_pointer()
                        .text_size(px(11.))
                        .font_weight(if primary {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .bg(rgb(if primary { t.primary_action } else { t.raised }))
                        .border_1()
                        .border_color(rgb(if primary { t.primary_action } else { t.border }))
                        .text_color(rgb(if primary {
                            t.primary_action_contrast
                        } else {
                            t.text
                        }))
                        .hover(move |s| s.bg(rgb(if primary { t.primary_action } else { t.hover })))
                        .child(icon(
                            btn.icon,
                            13.,
                            if primary {
                                t.primary_action_contrast
                            } else {
                                t.icon
                            },
                        ))
                        .child(btn.label.clone())
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.trigger_manager_toolbar(i, false, w, cx)
                        })),
                );
            }
            sidebar = sidebar.child(bar);
        }

        let mut list = div()
            .id("manager-sidebar-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&m.sidebar_scroll)
            .flex()
            .flex_col()
            .gap(px(2.))
            .p_2();
        let mut last_group: Option<&str> = None;
        for (i, item) in m.items.iter().enumerate() {
            if let Some(group) = item.group.as_deref()
                && last_group != Some(group)
            {
                last_group = Some(group);
                list = list.child(
                    div()
                        .px_2()
                        .pt(px(if i == 0 { 2. } else { 8. }))
                        .pb(px(2.))
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.dim))
                        .child(group.to_owned()),
                );
            }
            let selected = m.active == i;
            let row = div()
                .id(("mgr-item", i))
                .role(Role::Tab)
                .aria_label(item.label.clone())
                .aria_selected(selected)
                .flex()
                .items_center()
                .gap_2()
                .min_h(px(if item.secondary.is_some() { 38. } else { 31. }))
                .px_2()
                .py(px(4.))
                .rounded(px(6.))
                .cursor_pointer()
                .bg(rgb(if selected {
                    t.selection_surface
                } else {
                    t.chrome
                }))
                .border_1()
                .border_color(rgb(if selected {
                    t.selection_marker
                } else {
                    t.chrome
                }))
                .hover(move |s| {
                    s.bg(rgb(if selected {
                        t.selection_surface
                    } else {
                        t.hover
                    }))
                })
                .child(icon(
                    item.icon,
                    14.,
                    if selected { t.selection_marker } else { t.icon },
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(if selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(rgb(if selected { t.text_strong } else { t.text }))
                                .truncate()
                                .child(item.label.clone()),
                        )
                        .when_some(item.secondary.clone(), |col, sec| {
                            col.child(
                                div()
                                    .text_size(px(10.))
                                    .font_family(mono())
                                    .text_color(rgb(t.muted))
                                    .truncate()
                                    .child(sec),
                            )
                        }),
                )
                .when_some(item.badge.clone(), |row, b| {
                    row.child(badge(b, t.muted, t.raised, t.subtle))
                })
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(dialog) = v.dialogs.last_mut()
                        && let Some(mgr) = dialog.manager.as_mut()
                    {
                        mgr.active = i;
                        mgr.field_index = mgr
                            .items
                            .get(i)
                            .and_then(|it| (!it.fields.is_empty()).then_some(0));
                        dialog.error = None;
                    }
                    v.marked.abandon();
                    cx.notify();
                }));
            list = list.child(row);
        }
        sidebar = sidebar.child(list);

        if !m.sidebar_footer.is_empty() {
            let mut foot = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(5.))
                .p_2()
                .flex_shrink_0()
                .border_t_1()
                .border_color(rgb(t.subtle));
            for (i, btn) in m.sidebar_footer.iter().enumerate() {
                let danger = matches!(btn.tone, ButtonTone::Danger | ButtonTone::DangerFilled);
                foot = foot.child(
                    div()
                        .id(("mgr-ft", i))
                        .role(Role::Button)
                        .aria_label(btn.label.clone())
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .h(px(26.))
                        .px_2()
                        .rounded(px(5.))
                        .cursor_pointer()
                        .text_size(px(11.))
                        .bg(rgb(t.raised))
                        .border_1()
                        .border_color(rgb(if danger { t.danger } else { t.border }))
                        .text_color(rgb(if danger { t.danger } else { t.muted }))
                        .hover(move |s| {
                            s.bg(rgb(if danger { t.danger_bg } else { t.hover }))
                                .text_color(rgb(if danger { t.danger } else { t.text }))
                        })
                        .child(icon(btn.icon, 13., if danger { t.danger } else { t.icon }))
                        .child(btn.label.clone())
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.trigger_manager_toolbar(i, true, w, cx)
                        })),
                );
            }
            sidebar = sidebar.child(foot);
        }

        let detail = self.manager_detail_view(d, m, a11y, cx);
        let header =
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap_3()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(rgb(t.subtle))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(15.))
                                .text_color(rgb(t.text_strong))
                                .truncate()
                                .child(d.title.clone()),
                        )
                        .when_some(d.subtitle.clone(), |col, sub| {
                            col.child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(t.muted))
                                    .truncate()
                                    .child(sub),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when_some(d.status_pill.clone(), |bar, (text, positive)| {
                            bar.child(badge(
                                text,
                                if positive { t.accent } else { t.muted },
                                if positive { t.accent_bg } else { t.raised },
                                if positive { t.accent } else { t.border },
                            ))
                        })
                        .when(!d.persistent, |bar| {
                            bar.child(tool("dialog-dismiss", "close", "", t, false).on_click(
                                cx.listener(|view, _, window, cx| view.dismiss(window, cx)),
                            ))
                        }),
                );

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(d.title.clone())
            .flex()
            .flex_col()
            .w(px(790.))
            .max_w(relative(0.94))
            .h(px(540.))
            .max_h(relative(0.88))
            .overflow_hidden()
            .rounded(px(13.))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.border))
            .shadow_lg()
            .child(header)
            .child(div().flex().flex_1().min_h_0().child(sidebar).child(detail));
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x0000007a))
            .occlude()
            .child(panel)
            .into_any_element()
    }

    fn manager_detail_view(
        &self,
        d: &Dialog,
        m: &Manager,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let Some(item) = m.items.get(m.active) else {
            return div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .p_6()
                .bg(rgb(t.surface))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.text_strong))
                        .child(m.empty_title.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .child(m.empty_body.clone()),
                );
        };
        let mut stage = div()
            .id("manager-detail-stage")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&m.detail_scroll)
            .p_5()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text_strong))
                            .child(item.detail_title.clone()),
                    )
                    .when_some(item.detail_subtitle.clone(), |col, sub| {
                        col.child(div().text_size(px(12.)).text_color(rgb(t.muted)).child(sub))
                    }),
            );
        if !item.meta.is_empty() {
            let mut card = div()
                .p_3()
                .rounded_md()
                .bg(rgb(t.raised))
                .border_1()
                .border_color(rgb(t.subtle))
                .flex()
                .flex_col()
                .gap_2();
            for row in &item.meta {
                let mut val = div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(rgb(t.text))
                    .truncate()
                    .child(row.value.clone());
                if row.monospace {
                    val = val.font_family(mono());
                }
                card = card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .w(px(96.))
                                .flex_shrink_0()
                                .text_size(px(11.))
                                .text_color(rgb(t.muted))
                                .child(row.label.clone()),
                        )
                        .child(val),
                );
            }
            stage = stage.child(card);
        }
        if let Some(notice) = &item.detail_notice {
            stage = stage.child(
                div()
                    .p_3()
                    .rounded_md()
                    .bg(rgb(t.canvas))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .text_size(px(11.))
                    .line_height(px(17.))
                    .text_color(rgb(t.muted))
                    .child(notice.clone()),
            );
        }
        for (fi, field) in item.fields.iter().enumerate() {
            let active = m.field_index == Some(fi);
            stage = stage.child(self.render_dialog_field(fi, field, active, a11y, true, cx));
        }
        let error_text = d.error.as_ref().or(self.notice.as_ref()).cloned();
        let mut buttons = div().flex().flex_wrap().items_center().gap_2();
        for (ai, action) in item.actions.iter().enumerate() {
            buttons = buttons.child(
                action_button(
                    ("mgr-act", ai),
                    action.icon,
                    action.label.clone(),
                    action.tone,
                    t,
                    false,
                )
                .on_click(cx.listener(move |v, _, w, cx| v.trigger_manager_action(ai, w, cx))),
            );
        }
        let action_bar = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_2()
            .px_5()
            .py_3()
            .border_t_1()
            .border_color(rgb(t.subtle))
            .bg(rgb(t.surface))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .text_size(px(11.))
                    .text_color(rgb(t.danger))
                    .truncate()
                    .child(error_text.unwrap_or_default()),
            )
            .child(buttons);
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(t.surface))
            .child(stage)
            .child(action_bar)
    }
}
