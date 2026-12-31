//! Connection Manager shell (Scheme 2 — clean architectural layout):
//! 48px header, 236px sidebar, live connection summary strip, C-scheme
//! spring-animated 3-tab bar, global overlay scrollbar, and quiet footer.
use super::manager::{ConnectionEditor, EditorTab, auth_short_label};
use crate::{
    design::{Type, Typography, radius, size, space},
    dialogs::Dialog,
    theme::{mono, tabular_figures},
    ui::{ButtonTone, ScrollMetrics, action_button, icon, overlay_scrollbar, tool, transition},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_runtime::account::profiles::Edit;

const TAB_SPRING: SpringConfig = SpringConfig::new(560.0, 44.0, 1.0);
const TONE_SPRING: SpringConfig = SpringConfig::new(480.0, 42.0, 1.0);

impl Workbench {
    pub(crate) fn connection_editor_view(
        &self,
        d: &Dialog,
        ed: &ConnectionEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let unlocked = ed.vault_unlocked();
        let remote = self.env.remote.is_some();

        let header_actions = div()
            .flex()
            .items_center()
            .gap(px(space::SM))
            .child(
                div()
                    .id("conn-vault-status")
                    .role(Role::Button)
                    .aria_label(if unlocked {
                        "凭证库已解锁"
                    } else {
                        "凭证库已锁定"
                    })
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .h(px(size::CONTROL_SM + 2.))
                    .px(px(space::MD + 2.))
                    .rounded_full()
                    .cursor_pointer()
                    .bg(rgb(t.surface))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .typo(Type::CAPTION)
                    .text_color(rgb(if unlocked { t.success_ink() } else { t.muted }))
                    .hover(move |s| s.bg(t.sidebar_hover_pill_bg()))
                    .child(div().size(px(6.)).rounded_full().bg(rgb(if unlocked {
                        t.success_ink()
                    } else {
                        t.dim
                    })))
                    .child(if unlocked {
                        "凭证库已解锁"
                    } else {
                        "凭证库已锁定"
                    })
                    .on_click(cx.listener(|v, _, _, cx| v.credentials(cx))),
            )
            .child(
                div()
                    .id("conn-header-import")
                    .role(Role::Button)
                    .aria_label("导入")
                    .flex()
                    .items_center()
                    .gap(px(space::XS + 1.))
                    .h(px(size::CONTROL_SM + 2.))
                    .px(px(space::MD + 2.))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                    .text_color(rgb(if remote { t.text_disabled } else { t.muted }))
                    .when(!remote, |d| {
                        d.cursor_pointer()
                            .hover(move |s| {
                                s.bg(t.sidebar_hover_pill_bg())
                                    .text_color(rgb(t.text_strong))
                            })
                            .on_click(cx.listener(|v, _, _, cx| v.choose_ssh_config(cx)))
                    })
                    .child(icon(
                        "upload",
                        12.,
                        if remote { t.text_disabled } else { t.muted },
                    ))
                    .child("导入"),
            )
            .child(
                tool("dialog-dismiss", "close", "", t, false)
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            );

        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::LG))
            .h(px(48.))
            .px(px(space::XL))
            .bg(t.dialog_header_bg(false))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .min_w_0()
                    .child(
                        div()
                            .size(px(size::CONTROL_SM))
                            .rounded(px(radius::MD))
                            .bg(rgb(t.surface))
                            .border_1()
                            .border_color(rgb(t.subtle))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon("computer", size::ICON_SM, t.muted)),
                    )
                    .child(
                        div()
                            .typo(Type::TITLE_SM)
                            .text_color(rgb(t.text_strong))
                            .child("连接管理"),
                    )
                    .child(
                        div()
                            .h(px(18.))
                            .px(px(space::SM))
                            .rounded(px(radius::SM))
                            .bg(rgb(t.canvas))
                            .border_1()
                            .border_color(rgb(t.subtle))
                            .flex()
                            .items_center()
                            .typo(Type::MICRO)
                            .text_color(rgb(t.muted))
                            .child(self.env.title()),
                    ),
            )
            .child(header_actions);

        let sidebar = self.connection_sidebar(ed, cx);
        let editor_pane = self.connection_detail(d, ed, a11y, cx);

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label("连接管理")
            .flex()
            .flex_col()
            .w(px(840.))
            .max_w(relative(0.94))
            .h(px(548.))
            .max_h(relative(0.88))
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar)
                    .child(editor_pane),
            );

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .child(panel)
            .when(ed.saving, |d| d.child(div().absolute().inset_0().occlude()))
            .into_any_element()
    }

    fn connection_detail(
        &self,
        d: &Dialog,
        ed: &ConnectionEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let dim = t.muted;
        let strong = t.segmented_thumb_fg();

        // Live connection summary header
        let name_preview = ed.fields[0].value().trim();
        let title_display = if name_preview.is_empty() {
            "新建连接".to_owned()
        } else {
            name_preview.to_owned()
        };
        let host_preview = ed.fields[1].value().trim();
        let port_preview = ed.fields[2].value().trim();
        let user_preview = ed.fields[3].value().trim();
        let endpoint_preview = if host_preview.is_empty() {
            "填写主机地址与登录信息".to_owned()
        } else {
            let user = if user_preview.is_empty() {
                "user"
            } else {
                user_preview
            };
            let port = if port_preview.is_empty() {
                "22"
            } else {
                port_preview
            };
            format!("{user}@{host_preview}:{port}")
        };
        let auth_label = auth_short_label(ed.mode);

        let summary_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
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
                            .min_w_0()
                            .child(
                                div()
                                    .typo(Type::TITLE_SM)
                                    .text_color(rgb(t.text_strong))
                                    .truncate()
                                    .child(title_display),
                            )
                            .child(
                                div()
                                    .h(px(18.))
                                    .px(px(space::SM))
                                    .rounded(px(radius::SM))
                                    .bg(rgb(t.canvas))
                                    .border_1()
                                    .border_color(rgb(t.subtle))
                                    .flex()
                                    .items_center()
                                    .flex_shrink_0()
                                    .typo(Type::MICRO)
                                    .text_color(rgb(t.muted))
                                    .child(auth_label),
                            ),
                    )
                    .child(
                        div()
                            .font_family(mono())
                            .font_features(tabular_figures())
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.dim))
                            .truncate()
                            .child(endpoint_preview),
                    ),
            )
            .child(
                div()
                    .h(px(20.))
                    .px(px(space::MD))
                    .rounded_full()
                    .bg(rgb(t.panel_bg()))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .typo(Type::MICRO)
                    .text_color(rgb(t.muted))
                    .child(ed.group_name().to_owned()),
            );

        let mut tab_track = div()
            .relative()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(relative(1.0 / 3.0))
                    .rounded(px(radius::MD))
                    .bg(t.segmented_thumb_bg())
                    .border_1()
                    .border_color(t.segmented_thumb_border())
                    .shadow(t.segmented_thumb_shadow())
                    .with_spring(
                        "conn-tab-pill",
                        SpringAnimation::new(TAB_SPRING)
                            .to(ed.tab as usize as f32)
                            .with_epsilon(0.005),
                        |el, pos| el.left(relative(pos / 3.0)),
                    ),
            );

        for (tab, label, experimental) in [
            (EditorTab::Basic, "连接信息", false),
            (EditorTab::Auth, "认证方式", false),
            (EditorTab::Jump, "跳板连接", true),
        ] {
            let active = ed.tab == tab;
            tab_track = tab_track.child(
                div()
                    .id(("conn-tab", tab as usize))
                    .role(Role::Tab)
                    .aria_selected(active)
                    .flex_1()
                    .h_full()
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(space::SM))
                    .child(
                        div()
                            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                            .child(label)
                            .with_spring(
                                ("conn-tab-tone", tab as usize),
                                SpringAnimation::new(TONE_SPRING)
                                    .to(active)
                                    .with_epsilon(0.01),
                                move |el, phase| {
                                    el.text_color(crate::theme::blend_rgb(
                                        dim,
                                        strong,
                                        phase.interpolate_clamped(0., 1.),
                                    ))
                                },
                            ),
                    )
                    .when(experimental, |row| {
                        row.child(
                            div()
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(radius::SM))
                                .bg(rgb(t.warning_bg))
                                .border_1()
                                .border_color(rgb(t.subtle))
                                .typo(Type::MICRO)
                                .text_color(rgb(t.warning))
                                .child("实验"),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, _, cx| {
                            if let Some(editor) = v
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.connection_editor.as_mut())
                            {
                                editor.select_tab(tab);
                            }
                            v.marked.abandon();
                            cx.notify();
                        }),
                    ),
            );
        }

        let tabs = div()
            .flex()
            .flex_shrink_0()
            .h(px(32.))
            .p(px(space::XXS))
            .rounded(px(radius::LG))
            .bg(rgb(t.canvas))
            .border_1()
            .border_color(rgb(t.subtle))
            .child(tab_track);

        let detail_top = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(space::LG))
            .px(px(space::XXL))
            .pt(px(space::XL))
            .pb(px(space::LG))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(summary_row)
            .child(tabs);

        let mut animated_body = ed.pages.pages(
            ed.tab,
            point(ed.tab_dir, 0.),
            cx.reduce_motion(),
            |tab, active| {
                let a11y = a11y && active;
                let body = match tab {
                    EditorTab::Basic => self.connection_basic_tab(ed, a11y, cx),
                    EditorTab::Auth => self.connection_auth_tab(ed, cx),
                    EditorTab::Jump => self.connection_jump_tab(ed, cx),
                };
                body.into_any_element()
            },
        );
        // Keep a single live form. A departing profile must never retain a
        // second set of focusable fields or publish a stale IME caret.
        if let Some((direction, entry)) = &ed.profile_entry
            && let Some(mut frame) = entry.frame(true, transition::PAGE, cx.reduce_motion())
            && frame.moving
        {
            let offset = direction * space::MD * (1. - frame.opacity);
            frame.opacity = 0.4 + 0.6 * frame.opacity;
            animated_body = frame.apply(animated_body.top(px(offset)));
        }
        let scroll = div()
            .id("conn-editor-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&ed.detail_scroll)
            .on_scroll(cx.listener(|v, _, _, cx| v.reveal_conn_scroll(false, cx)))
            .px(px(space::XXL))
            .py(px(space::XL))
            .child(animated_body);

        let scroll_wrap = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .child(scroll)
            .child(overlay_scrollbar(
                "conn-detail-scrollbar",
                ScrollMetrics::Handle(ed.detail_scroll.clone()),
                ed.detail_scroll_reveal,
                t,
            ));

        let status_text = d.error.as_ref().or(self.notice.as_ref()).cloned();
        let status_is_error = d.error.is_some();

        let delete_btn = ed.editing_id.clone().map(|id| {
            let name = ed.fields[0].value().to_owned();
            action_button("conn-delete", "trash", "删除", ButtonTone::Danger, t, false)
                .h(px(size::CONTROL_MD))
                .px(px(space::LG))
                .on_click(cx.listener(move |v, _, _, cx| {
                    let id = id.clone();
                    v.show(
                        Dialog::new("删除连接？")
                            .subtitle(name.clone())
                            .description("删除后将同时移除此连接及其关联的网络转发规则；共享凭证保持不变。此操作无法撤销。")
                            .footer()
                            .action("close", "取消", |_, _, _, _| {})
                            .danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                                v.close_top_dialog(cx);
                                v.edit_directory(Edit::Remove(id), cx);
                            }),
                        cx,
                    );
                }))
        });

        let save_btn = div()
            .id("conn-save")
            .role(Role::Button)
            .h(px(size::CONTROL_MD))
            .px(px(space::LG + 2.))
            .rounded(px(radius::MD))
            .bg(t.segmented_thumb_bg())
            .border_1()
            .border_color(t.segmented_thumb_border())
            .shadow(t.segmented_thumb_shadow())
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(space::SM))
            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
            .text_color(rgb(t.segmented_thumb_fg()))
            .hover(move |s| s.opacity(0.9))
            .child(icon("save", size::ICON_XS, t.segmented_thumb_fg()))
            .child(if ed.saving {
                "保存中…"
            } else {
                "保存配置"
            })
            .on_click(cx.listener(|v, _, _, cx| v.save_inline_profile(cx)));

        let footer = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .h(px(size::DIALOG_FOOTER))
            .px(px(space::XXL))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .flex_1()
                    .min_w_0()
                    .children(delete_btn)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(size::FEEDBACK_LINE))
                            .flex()
                            .items_center()
                            .typo(Type::CAPTION)
                            .text_color(rgb(if status_is_error {
                                t.danger
                            } else {
                                t.success_ink()
                            }))
                            .truncate()
                            .child(status_text.unwrap_or_default()),
                    ),
            )
            .child(save_btn);

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(t.surface))
            .child(detail_top)
            .child(scroll_wrap)
            .child(footer)
    }
}
