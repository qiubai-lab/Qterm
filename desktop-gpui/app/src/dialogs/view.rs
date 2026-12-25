use super::Field;
use crate::{
    design::{Type, Typography, motion, opacity, radius, size, space},
    theme::mono,
    ui::{ButtonTone, action_button, badge, feedback_slot, icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

impl Workbench {
    pub(crate) fn render_dialog_field(
        &self,
        i: usize,
        field: &Field,
        active: bool,
        a11y: bool,
        in_manager: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let range = field.range();
        let mut content = div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap();
        if active {
            let pre = field.visible(0..range.start);
            let marked = if field.secret {
                "•".repeat(self.marked.chars().count())
            } else {
                self.marked.to_string()
            };
            let entity = cx.weak_entity();
            content = content
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .justify_end()
                        .child(pre),
                )
                .when(!range.is_empty(), |d| {
                    d.child(
                        div()
                            .bg(rgb(t.selection))
                            .child(field.visible(range.clone())),
                    )
                })
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(rgb(t.accent))
                        .child(marked),
                )
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            let _ = entity.update(cx, |view, _| view.caret = Some(bounds));
                        },
                        move |bounds, _, window, _| window.paint_quad(fill(bounds, rgb(t.accent))),
                    )
                    .w(px(1.))
                    .h(px(16.))
                    .flex_shrink_0(),
                )
                .child(field.visible(range.end..field.text.len()));
        } else {
            content = content.child(field.visible(0..field.text.len()));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(space::XS))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::XXS))
                    .typo(Type::LABEL)
                    .text_color(rgb(t.muted))
                    .when(field.required, |row| {
                        row.child(
                            div()
                                .typo(Type::LABEL.weight(FontWeight::BOLD))
                                .text_color(rgb(t.danger))
                                .child("∗"),
                        )
                    })
                    .child(field.label.clone()),
            )
            .child(
                div()
                    .id(("field", i))
                    .role(if field.secret {
                        Role::PasswordInput
                    } else {
                        Role::TextInput
                    })
                    .aria_label(field.label.clone())
                    .when(a11y && !field.secret, |d| {
                        d.aria_value(field.value().to_owned())
                    })
                    .when(active, |d| d.aria_active_descendant())
                    .flex()
                    .items_center()
                    .h(px(size::CONTROL_MD))
                    .px(px(space::MD))
                    .rounded(px(radius::MD))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(if active { t.focus } else { t.border }))
                    .cursor_text()
                    .typo(Type::BODY_SM)
                    .text_color(rgb(t.text))
                    .child(content)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _, _, cx| {
                            if let Some(d) = view.dialogs.last_mut() {
                                if let Some(editor) = d.connection_editor.as_mut() {
                                    editor.active_field = Some(i);
                                } else if let Some(cm) = d.credential_manager.as_mut() {
                                    cm.active_field = Some(i);
                                } else if let Some(
                                    crate::panels::network::dialogs::NetworkDialog::EditRule(ed),
                                ) = d.network_dialog.as_mut()
                                {
                                    ed.active_field = i;
                                } else {
                                    let _ = in_manager;
                                    d.selected = i;
                                }
                            }
                            view.marked.abandon();
                            cx.notify();
                        }),
                    ),
            )
            .into_any_element()
    }

    pub fn dialog_view(&self, a11y: bool, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let Some(d) = self.dialogs.last() else {
            return div().into_any_element();
        };
        if let Some(conn) = &d.connection_editor {
            return self.connection_editor_view(d, conn, a11y, cx);
        }
        if let Some(cm) = &d.credential_manager {
            return self.credential_manager_view(d, cm, a11y, cx);
        }
        if let Some(nd) = &d.network_dialog {
            return self.network_dialog_view(d, nd, a11y, cx);
        }
        if let Some(sm) = &d.server_manager {
            return self.server_manager_view(d, sm, a11y, cx);
        }
        if let Some(em) = &d.env_menu {
            return self.env_menu_view(em, cx);
        }
        if let Some(settings) = &d.settings_editor {
            return self.settings_dialog_view(d, settings, a11y, cx);
        }
        if let Some(wizard) = &d.merge_wizard {
            return self.merge_wizard_view(d, wizard, a11y, cx);
        }
        let mut body = div()
            .id("dialog-content")
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&d.scroll)
            .gap_3()
            .px_4()
            .py_3();
        if !d.description.is_empty() {
            body = body.child(
                div()
                    .flex_shrink_0()
                    .text_color(rgb(t.muted))
                    .typo(Type::BODY)
                    .child(d.description.clone()),
            );
        }
        if let Some(card) = &d.detail_card {
            body = body.child(
                div()
                    .flex_shrink_0()
                    .p(px(space::LG))
                    .rounded(px(radius::MD))
                    .bg(rgb(t.canvas))
                    .border_1()
                    .border_color(rgb(t.border))
                    .font_family(mono())
                    .typo(Type::BODY_SM)
                    .text_color(rgb(t.text_strong))
                    .child(card.clone()),
            );
        }
        for (i, field) in d.fields.iter().enumerate() {
            let active = d.selected == i;
            body = body.child(self.render_dialog_field(i, field, active, a11y, false, cx));
        }
        let error = d.error.as_ref().or(self.notice.as_ref());
        if !d.footer_mode {
            // Reserve a fixed-height error line on form dialogs so validation
            // messages never push the choice buttons down.
            if !d.fields.is_empty() || error.is_some() {
                body = body.child(feedback_slot(error.map(String::as_str), true, t));
            }
            for (i, choice) in d.choices.iter().enumerate() {
                let active = i + d.fields.len() == d.selected;
                let primary = choice.tone == ButtonTone::Primary
                    || (choice.tone == ButtonTone::Default && i == 0 && !d.fields.is_empty());
                let danger = matches!(choice.tone, ButtonTone::Danger | ButtonTone::DangerFilled);
                let (bg, fg, border_col) = if choice.tone == ButtonTone::Primary {
                    (
                        t.primary_action,
                        t.primary_action_contrast,
                        t.primary_action,
                    )
                } else if choice.tone == ButtonTone::DangerFilled {
                    (t.danger, t.accent_contrast, t.danger)
                } else if danger {
                    (t.surface, t.danger, t.danger)
                } else if active || primary {
                    (t.accent_bg, t.accent, t.focus)
                } else {
                    (t.raised, t.text, t.subtle)
                };
                body =
                    body.child(
                        div()
                            .id(("choice", i))
                            .role(Role::Button)
                            .aria_label(choice.label.clone())
                            .when(active, |d| d.aria_active_descendant())
                            .flex()
                            .flex_shrink_0()
                            .gap(px(space::MD))
                            .items_center()
                            .h(px(size::CONTROL_MD))
                            .px(px(space::LG))
                            .rounded(px(radius::MD))
                            .cursor_pointer()
                            .border_1()
                            .border_color(rgb(if active { t.focus } else { border_col }))
                            .bg(rgb(bg))
                            .typo(Type::BODY_STRONG)
                            .text_color(rgb(fg))
                            .hover(move |style| {
                                style.bg(rgb(if danger {
                                    t.danger_bg
                                } else if choice.tone == ButtonTone::Primary {
                                    t.primary_action
                                } else {
                                    t.hover
                                }))
                            })
                            .child(icon(choice.icon, size::ICON_SM, fg))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(choice.label.clone()),
                            )
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.finish(Some(i), window, cx)
                            })),
                    );
            }
        }
        let header =
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap(px(space::LG))
                .px(px(space::XL))
                .py(px(space::LG))
                .border_b_1()
                .border_color(rgb(t.subtle))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .gap(px(space::XXS))
                        .child(
                            div()
                                .typo(Type::TITLE)
                                .text_color(rgb(t.text_strong))
                                .truncate()
                                .child(d.title.clone()),
                        )
                        .when_some(d.subtitle.clone(), |col, sub| {
                            col.child(
                                div()
                                    .typo(Type::BODY_SM)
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
                        .gap(px(space::MD))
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
        let mut panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(d.title.clone())
            .flex()
            .flex_col()
            .w(px(d.width))
            .max_w(relative(0.92))
            .max_h(relative(0.86))
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .child(header)
            .child(body);
        if d.footer_mode {
            let mut footer = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap(px(space::LG))
                .h(px(size::DIALOG_FOOTER))
                .px(px(space::XL))
                .border_t_1()
                .border_color(rgb(t.subtle))
                .child(feedback_slot(error.map(String::as_str), true, t).flex_1());
            let mut buttons = div().flex().items_center().gap(px(space::MD));
            for (i, choice) in d.choices.iter().enumerate() {
                let active = i + d.fields.len() == d.selected;
                buttons = buttons.child(
                    action_button(
                        ("choice", i),
                        choice.icon,
                        choice.label.clone(),
                        choice.tone,
                        t,
                        active,
                    )
                    .when(active, |btn| btn.aria_active_descendant())
                    .on_click(
                        cx.listener(move |view, _, window, cx| view.finish(Some(i), window, cx)),
                    ),
                );
            }
            footer = footer.child(buttons);
            panel = panel.child(footer);
        }
        let enter_duration = motion::duration(motion::BASE, cx.reduce_motion());
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(t.scrim_bg())
            .occlude()
            .child(
                panel.with_animation("dialog-in", Animation::new(enter_duration), |d, p| {
                    d.opacity(opacity::ENTER_FROM + (1. - opacity::ENTER_FROM) * p)
                }),
            )
            .into_any_element()
    }
}
