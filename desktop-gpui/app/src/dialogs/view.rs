use super::Dialog;
use super::Field;
use crate::ui::transition;
use crate::{
    design::{Type, Typography, opacity, radius, size, space},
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
                            .text_color(rgb(t.selection_foreground))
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
        if field.value().is_empty()
            && (!active || self.marked.is_empty())
            && let Some(hint) = field.placeholder
        {
            content = content.child(div().text_color(rgb(t.dim)).truncate().child(hint));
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
                    .h(px(size::CONTROL_LG))
                    .px(px(space::MD + 2.))
                    .rounded(px(radius::MD))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(if active { t.focus } else { t.border }))
                    .when(active, |d| d.shadow(t.input_focus_shadow()))
                    .cursor_text()
                    .typo(Type::BODY)
                    .text_color(rgb(t.text_strong))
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

    pub(crate) fn dialog_layers(&mut self, a11y: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let reduced = cx.reduce_motion();
        let mut layers = Vec::new();
        // One scrim stays put through child dialogs, replacements and reversals.
        let modal = self
            .dialogs
            .last()
            .filter(|d| d.env_menu.is_none() && d.host_info_dialog.is_none());
        if modal.is_some() || !self.scrim.hidden() {
            let dim = modal.is_some();
            let anchor = modal
                .and_then(|d| d.guide.as_ref())
                .map(|guide| guide.anchor.clone());
            let scrim = self.scrim.clone();
            let mut color = self.theme().scrim_bg();
            layers.push(
                canvas(
                    move |_, window, _| {
                        // The target is measured earlier in the same prepaint. If a
                        // pane is missing, dim behind the centered fallback card.
                        let centered = anchor.as_ref().is_none_or(|a| a.get().is_none());
                        let frame = scrim.frame(dim && centered, transition::SCRIM, reduced)?;
                        if frame.moving {
                            window.request_animation_frame();
                        }
                        Some(frame.opacity)
                    },
                    move |bounds, opacity, window, _| {
                        if let Some(opacity) = opacity {
                            color.a *= opacity;
                            window.paint_quad(fill(bounds, color));
                        }
                    },
                )
                .absolute()
                .inset_0()
                .into_any_element(),
            );
        }
        for d in self.closing_dialogs.iter().chain(&self.dialogs) {
            let anchored = d.env_menu.is_some() || d.host_info_dialog.is_some();
            let timing = if anchored {
                transition::MENU
            } else {
                transition::DIALOG
            };
            let Some(frame) = d.transition.frame(!d.closing, timing, reduced) else {
                continue;
            };
            let offset = if d.guide.is_some() {
                0.
            } else if d
                .host_info_dialog
                .as_ref()
                .is_some_and(|info| info.open_above)
            {
                frame.offset
            } else if anchored {
                -frame.offset
            } else {
                frame.offset
            };
            let panel = self.render_dialog_entry(d, a11y && !d.closing, cx);
            let content = div()
                .absolute()
                .size_full()
                .top(px(offset))
                .left_0()
                .child(panel);
            layers.push(Self::overlay_layer(d.layer_id, frame, content, cx));
        }
        self.closing_dialogs.retain(|d| !d.transition.hidden());
        layers
    }

    fn render_dialog_entry(&self, d: &Dialog, a11y: bool, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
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
            return self.env_menu_view(d.closing, em, cx);
        }
        if let Some(login) = &d.server_login_dialog {
            return self.server_login_dialog_view(d, login, a11y, cx);
        }
        if let Some(settings) = &d.settings_editor {
            return self.settings_dialog_view(d, settings, a11y, cx);
        }
        if let Some(wizard) = &d.merge_wizard {
            return self.merge_wizard_view(d, wizard, a11y, cx);
        }
        if let Some(repo) = &d.git_repo_dialog {
            return self.git_repo_dialog_view(d, repo, a11y, cx);
        }
        if let Some(preview) = &d.git_preview_dialog {
            return self.git_preview_dialog_view(d.closing, preview, cx);
        }
        if let Some(picker) = &d.workspace_origin_dialog {
            return self.workspace_origin_dialog_view(d, picker, cx);
        }
        if let Some(log) = &d.access_log_dialog {
            return self.access_log_dialog_view(d, log, cx);
        }
        if let Some(info) = &d.host_info_dialog {
            return self.host_info_dialog_view(info, cx);
        }
        if let Some(upload) = &d.upload_confirm_dialog {
            return self.upload_confirm_dialog_view(d.closing, upload, cx);
        }
        if let Some(guide) = &d.guide {
            return self.guide_view(d, guide, cx);
        }
        if d.about_dialog {
            return self.about_dialog_view(d, cx);
        }
        let is_danger = d
            .choices
            .iter()
            .any(|c| matches!(c.tone, ButtonTone::DangerFilled));
        let is_compact_confirm = d.fields.is_empty()
            && d.detail_card.is_none()
            && d.link_target.is_none()
            && d.footer_mode
            && d.width <= 440.;
        let panel_width = if is_compact_confirm {
            364.
        } else if !d.fields.is_empty() && d.detail_card.is_none() && d.width <= 440. {
            396.
        } else {
            d.width
        };
        let header_icon = if d.server_color.is_some() {
            "server"
        } else if is_danger {
            d.choices
                .iter()
                .find(|c| matches!(c.tone, ButtonTone::DangerFilled))
                .map(|c| c.icon)
                .filter(|&name| matches!(name, "trash" | "logout" | "disconnect" | "alertCircle"))
                .unwrap_or("alertCircle")
        } else {
            d.choices
                .iter()
                .find(|c| c.tone == ButtonTone::Primary)
                .or_else(|| d.choices.first())
                .map(|c| c.icon)
                .filter(|&name| {
                    matches!(
                        name,
                        "key"
                            | "git"
                            | "connect"
                            | "refresh"
                            | "files"
                            | "lock"
                            | "save"
                            | "plus"
                            | "edit"
                            | "server"
                            | "mergeConflict"
                            | "externalLink"
                    )
                })
                .unwrap_or("alertCircle")
        };
        let (badge_fg, badge_bg, badge_border) = if is_danger {
            (t.danger, t.danger_bg, t.danger)
        } else if d.server_color.is_some() {
            let color = super::server_color::parse_color(d.fields[0].value());
            (
                color.map_or(t.dim, |c| t.server_icon(c)),
                t.workspace_tab_active_bg,
                t.workspace_tab_active_border,
            )
        } else {
            (t.accent, t.accent_bg, t.group_heading_border())
        };

        let mut body = div()
            .id("dialog-content")
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&d.scroll)
            .gap(px(space::LG))
            .px(px(space::XL))
            .py(px(if is_compact_confirm {
                space::XL
            } else {
                space::LG + 2.
            }));
        if !d.description.is_empty() {
            body = body.child(
                div()
                    .flex_shrink_0()
                    .text_color(rgb(t.muted))
                    .typo(Type::BODY)
                    .line_height(px(19.))
                    .child(d.description.clone()),
            );
        }
        if let Some(target) = &d.link_target {
            body = body.child(self.link_target_view(target, cx));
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
        if let Some(picker) = &d.key_algorithm {
            let group_index = d.fields.len() + d.choices.len();
            body = body.child(self.key_algorithm_view(
                picker,
                d.selected == group_index,
                group_index,
                cx,
            ));
        }
        if let Some(picker) = &d.server_color {
            body = body.child(self.server_color_controls(d, picker, cx));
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
                            .relative()
                            .overflow_hidden()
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
                            .shadow(t.button_surface_shadow(matches!(
                                choice.tone,
                                ButtonTone::Primary | ButtonTone::DangerFilled
                            )))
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
                .gap(px(space::MD))
                .px(px(space::XL))
                .py(px(space::LG + 2.))
                .rounded_t(px(radius::XL - 1.))
                .bg(t.dialog_header_bg(is_danger))
                .border_b_1()
                .border_color(rgb(t.subtle))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::MD))
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .size(px(30.))
                                .flex_shrink_0()
                                .rounded(px(radius::MD))
                                .bg(rgb(badge_bg))
                                .border_1()
                                .border_color(rgb(badge_border))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(header_icon, size::ICON_MD, badge_fg)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .gap(px(1.))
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
                                            .typo(Type::CAPTION)
                                            .text_color(rgb(t.muted))
                                            .truncate()
                                            .child(sub),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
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
            .w(px(panel_width))
            .max_w(relative(0.92))
            .max_h(relative(0.86))
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(body);
        if d.footer_mode {
            let invalid_color = d.invalid_server_color();
            let mut footer = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap(px(space::MD))
                .h(px(50.))
                .px(px(space::XL))
                .rounded_b(px(radius::XL - 1.))
                .bg(rgb(t.raised))
                .border_t_1()
                .border_color(rgb(t.subtle))
                .child(
                    feedback_slot(
                        if invalid_color {
                            Some("请输入 6 位 HEX 色值")
                        } else {
                            error.map(String::as_str)
                        },
                        true,
                        t,
                    )
                    .flex_1(),
                );
            let mut buttons = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(space::MD));
            for (i, choice) in d.choices.iter().enumerate() {
                let active = i + d.fields.len() == d.selected;
                let prominent =
                    matches!(choice.tone, ButtonTone::Primary | ButtonTone::DangerFilled);
                let disabled = invalid_color && choice.tone == ButtonTone::Primary;
                buttons =
                    buttons.child(
                        action_button(
                            ("choice", i),
                            choice.icon,
                            choice.label.clone(),
                            choice.tone,
                            t,
                            active,
                        )
                        .h(px(30.))
                        .when(prominent, |btn| btn.px(px(14.)))
                        .when(active, |btn| btn.aria_active_descendant())
                        .when(disabled, |btn| {
                            btn.opacity(opacity::DISABLED).cursor(CursorStyle::Arrow)
                        })
                        .when(!disabled, |btn| {
                            btn.on_click(cx.listener(move |view, _, window, cx| {
                                view.finish(Some(i), window, cx)
                            }))
                        }),
                    );
            }
            footer = footer.child(buttons);
            panel = panel.child(footer);
        }
        let persistent = d.persistent;
        let closing = d.closing;
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .when(d.server_color.is_some() && !closing, |layer| {
                Self::server_color_drag_layer(layer, cx)
            })
            .when(!persistent && !closing, |backdrop| {
                backdrop.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|view, _, window, cx| view.dismiss(window, cx)),
                )
            })
            .child(panel)
            .into_any_element()
    }
}
