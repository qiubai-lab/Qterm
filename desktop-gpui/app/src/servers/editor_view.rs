//! Shared configuration pane for new and saved servers.
use super::manager::ServerManager;
use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    dialogs::{Dialog, Field},
    ui::{
        ButtonTone, HoverTipExt, action_button, feedback_slot, icon, section_heading, status_badge,
    },
    workbench::Workbench,
};
use gpui::{prelude::*, *};

impl Workbench {
    fn server_fields(
        &self,
        mgr: &ServerManager,
        index: Option<usize>,
        active: bool,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let selected = index.and_then(|i| mgr.entries.get(i));
        let connected = selected.is_some_and(|e| self.server_origin_connected(&e.origin));
        let a11y = a11y && active;
        let previous;
        let (endpoint, name, color) = if active {
            (&mgr.endpoint_field, &mgr.name_field, mgr.icon_color)
        } else {
            previous = ServerManager::fields(selected);
            (
                &previous.0,
                &previous.1,
                selected.and_then(|e| e.icon_color),
            )
        };
        let insecure = ServerManager::is_insecure_http(endpoint.value());
        let focused = active && mgr.active_field == ServerManager::COLOR_FIELD;
        let label = color.map_or_else(|| "跟随主题".to_owned(), |c| format!("#{c:06X}"));
        let color_button = div()
            .id("srv-icon-color")
            .role(Role::Button)
            .aria_label(format!("工作区标签图标颜色 · {label}"))
            .hover_tip(format!("选择工作区标签图标颜色 · {label}"), t)
            .h(px(size::CONTROL_MD))
            .flex_shrink_0()
            .px(px(space::MD))
            .flex()
            .items_center()
            .gap(px(space::SM))
            .bg(rgb(t.control_bg()))
            .border_1()
            .border_color(rgb(if focused { t.focus } else { t.border }))
            .rounded(px(radius::MD))
            .typo(Type::LABEL)
            .text_color(rgb(t.text))
            .when(focused, |el| {
                el.aria_active_descendant().shadow(t.input_focus_shadow())
            })
            .when(!mgr.busy && active, |el| {
                el.cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.focus)))
                    .on_click(cx.listener(|v, _, _, cx| v.open_server_color_picker(cx)))
            })
            .child(
                div()
                    .size(px(size::ICON_SM))
                    .flex_shrink_0()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(t.border))
                    .bg(rgb(color.unwrap_or(t.signature))),
            )
            .child("标签图标颜色")
            .child(icon("chevronDown", size::ICON_XS, t.muted));

        let heading =
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(space::MD))
                .child(
                    div()
                        .size(px(size::CONTROL_LG))
                        .flex_shrink_0()
                        .rounded(px(radius::LG))
                        .bg(rgb(t.server_icon_bg(color)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            if selected.is_some() || color.is_some() {
                                "server"
                            } else {
                                "plus"
                            },
                            size::ICON_MD,
                            color.map_or(t.accent, |c| t.server_icon(c)),
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(space::XXS))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(space::SM))
                                .child(
                                    div()
                                        .min_w_0()
                                        .typo(Type::TITLE_SM)
                                        .text_color(rgb(t.text_strong))
                                        .truncate()
                                        .child(selected.map_or_else(
                                            || "新服务器".to_owned(),
                                            |e| e.name.clone(),
                                        )),
                                )
                                .when(connected, |row| {
                                    row.child(status_badge(
                                        "已连接",
                                        None,
                                        t.accent,
                                        t.accent_bg,
                                        t.group_heading_border(),
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .typo(Type::CAPTION)
                                .text_color(rgb(t.muted))
                                .truncate()
                                .child(if connected {
                                    "正在使用此运行环境"
                                } else {
                                    "连接后登录"
                                }),
                        ),
                )
                .child(color_button);

        let inline_input =
            |idx: usize, field: &Field, placeholder: &'static str, disabled: bool| {
                let active = active && !disabled && mgr.active_field == idx;
                let range = field.range();
                let mut content = div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap();
                if active {
                    let entity = cx.weak_entity();
                    content = content
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .justify_end()
                                .child(field.visible(0..range.start)),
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
                                .child(self.marked.to_string()),
                        )
                        .child(
                            canvas(
                                move |bounds, _, cx| {
                                    let _ = entity.update(cx, |v, _| v.caret = Some(bounds));
                                },
                                move |bounds, _, w, _| w.paint_quad(fill(bounds, rgb(t.accent))),
                            )
                            .w(px(size::CARET_WIDTH))
                            .h(px(Type::CAPTION.line))
                            .flex_shrink_0(),
                        )
                        .child(field.visible(range.end..field.text.len()));
                } else if field.value().is_empty() {
                    content = content.child(div().text_color(rgb(t.dim)).child(placeholder));
                } else {
                    content = content.child(field.visible(0..field.text.len()));
                }

                div()
                    .id(("srv-field", idx))
                    .role(Role::TextInput)
                    .aria_label(field.label.clone())
                    .when(a11y, |d| d.aria_value(field.value().to_owned()))
                    .flex_1()
                    .min_w_0()
                    .h(px(size::CONTROL_MD))
                    .flex_shrink_0()
                    .px(px(space::MD))
                    .rounded(px(radius::MD))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(if active { t.focus } else { t.border }))
                    .when(active && !disabled, |d| d.shadow(t.input_focus_shadow()))
                    .flex()
                    .items_center()
                    .typo(Type::BODY_SM)
                    .text_color(rgb(if disabled { t.text_disabled } else { t.text }))
                    .when(disabled, |d| d.opacity(0.6))
                    .when(!disabled, |d| {
                        d.cursor_text().on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                if let Some(m) =
                                    v.dialogs.last_mut().and_then(|d| d.server_manager.as_mut())
                                {
                                    m.active_field = idx;
                                }
                                v.marked.abandon();
                                cx.notify();
                            }),
                        )
                    })
                    .child(content)
            };

        let card = || {
            div()
                .flex()
                .flex_col()
                .flex_grow(1.)
                .rounded(px(radius::LG))
                .bg(rgb(t.panel_bg()))
                .border_1()
                .border_color(rgb(t.border))
        };
        let row = |divider: bool| {
            div()
                .flex()
                .flex_grow(1.)
                .items_center()
                .px(px(space::MD))
                .gap(px(space::MD))
                .when(divider, |el| el.border_t_1().border_color(rgb(t.border)))
        };
        let label = || {
            div()
                .flex()
                .flex_shrink_0()
                .w(relative(0.2))
                .min_w(px(Type::CAPTION.size * 7.))
                .typo(Type::LABEL)
                .text_color(rgb(t.text))
        };
        let field_row = |idx, field: &Field, hint: &'static str, placeholder, disabled| {
            row(idx > 0)
                .min_h(px(size::ROW_DETAIL))
                .child(
                    label()
                        .flex_col()
                        .gap(px(space::XXS))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(space::XXS))
                                .when(field.required, |el| {
                                    el.child(div().text_color(rgb(t.danger)).child("∗"))
                                })
                                .child(field.label.clone()),
                        )
                        .child(div().typo(Type::CAPTION).text_color(rgb(t.dim)).child(hint)),
                )
                .child(inline_input(idx, field, placeholder, disabled))
        };
        let config_card = card()
            .child(field_row(
                0,
                endpoint,
                "HTTP / HTTPS",
                "https://qterm.example.com",
                connected,
            ))
            .child(field_row(
                1,
                name,
                "可选，便于识别",
                "例如：开发服务器",
                false,
            ));

        let info_row = |divider, glyph, title: &'static str, detail: &'static str| {
            row(divider)
                .min_h(px(size::CONTROL_SM))
                .child(
                    label()
                        .items_center()
                        .gap(px(space::SM))
                        .child(icon(glyph, size::ICON_SM, t.muted))
                        .child(title),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.muted))
                        .child(detail),
                )
        };
        let info_card = card()
            .child(info_row(
                false,
                "key",
                "身份验证",
                "连接后登录，密码不存入服务器列表",
            ))
            .child(info_row(
                true,
                "terminal",
                "运行环境",
                "终端、文件操作和网络转发均在远端",
            ));

        let note_color = if insecure { t.warning } else { t.muted };
        let transport_note = div()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .typo(Type::CAPTION)
            .text_color(rgb(note_color))
            .child(icon(
                if insecure { "alertCircle" } else { "lock" },
                size::ICON_XS,
                note_color,
            ))
            .child(if insecure {
                "HTTP 未加密，仅用于可信网络"
            } else {
                "建议使用 HTTPS 加密连接"
            });

        // Share spare height between the rows and the gaps. Short windows
        // keep both inputs at full size while giving up the extra padding.
        let section = || div().flex().flex_col().flex_grow(0.25).gap(px(space::XS));
        div()
            .flex()
            .flex_col()
            .flex_grow(1.)
            .justify_evenly()
            .gap(px(space::XS))
            .px(px(space::XL))
            .py(px(space::MD))
            .child(heading)
            .child(
                section()
                    .child(
                        section_heading("连接配置", t)
                            .justify_between()
                            .child(transport_note),
                    )
                    .child(config_card),
            )
            .child(
                section()
                    .child(section_heading("访问与运行", t))
                    .child(info_card),
            )
            .into_any_element()
    }

    pub(super) fn server_manager_editor(
        &self,
        d: &Dialog,
        mgr: &ServerManager,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let selected = mgr.selected_entry();
        let connected = selected.is_some_and(|e| self.server_origin_connected(&e.origin));
        let is_active = selected.is_some_and(|e| self.server_origin_is_active(&e.origin));
        let fields_stage = mgr
            .pages
            .pages(
                mgr.selected,
                point(0., mgr.stage_dir),
                cx.reduce_motion(),
                |index, active| self.server_fields(mgr, index, active, a11y, cx),
            )
            .min_h(relative(1.));

        let (status_msg, status_err) = if let Some(err) = &d.error {
            (Some(err.as_str()), true)
        } else if let Some((text, err)) = &mgr.status {
            (Some(text.as_str()), *err)
        } else {
            (None, false)
        };

        let mut footer_row = div().flex().items_center().gap(px(space::MD));
        if selected.is_some() {
            let del_disabled = mgr.busy || connected;
            footer_row = footer_row.child(
                action_button("srv-delete", "trash", "删除", ButtonTone::Danger, t, false)
                    .typo(Type::LABEL)
                    .when(del_disabled, |b| b.opacity(opacity::DISABLED))
                    .when(!del_disabled, |b| {
                        b.on_click(cx.listener(|v, _, _, cx| v.confirm_delete_server_entry(cx)))
                    }),
            );
        }
        footer_row = footer_row
            .child(div().flex_1())
            .child(
                action_button("srv-save", "save", "保存", ButtonTone::Default, t, false)
                    .typo(Type::LABEL)
                    .on_click(cx.listener(|v, _, _, cx| v.submit_server_manager(false, cx))),
            )
            .child(
                action_button(
                    "srv-connect",
                    "network",
                    if connected { "切换" } else { "连接" },
                    ButtonTone::Primary,
                    t,
                    false,
                )
                .typo(Type::LABEL)
                .when(is_active, |b| b.opacity(opacity::DISABLED))
                .when(!is_active, |b| {
                    b.on_click(cx.listener(|v, _, _, cx| v.submit_server_manager(true, cx)))
                }),
            );

        let footer = div()
            .flex()
            .flex_shrink_0()
            .flex_col()
            .gap(px(space::XS))
            .px(px(space::XL))
            .pt(px(space::XS))
            .pb(px(space::MD))
            .border_t_1()
            .border_color(rgb(t.border))
            .child(
                feedback_slot(status_msg, status_err, t)
                    .when(!status_err, |el| el.text_color(rgb(t.accent))),
            )
            .child(footer_row);

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(t.raised))
            .child(
                div()
                    .id("srv-editor-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&mgr.detail_scroll)
                    .child(fields_stage),
            )
            .child(footer)
    }
}
