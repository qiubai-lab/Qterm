//! Tauri-faithful Connection Manager shell: DialogFrame wide header, 210px sidebar,
//! GPUI spring-animated 3-tab bar with dot indicators, and status-slot footer.
use super::manager::{ConnectionEditor, EditorTab};
use crate::{
    dialogs::Dialog,
    ui::{ButtonTone, action_button, icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_runtime::account::profiles::Edit;
use std::time::Duration;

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
            .gap(px(6.))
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
                    .gap(px(6.))
                    .h(px(26.))
                    .px(px(9.))
                    .rounded_full()
                    .cursor_pointer()
                    .bg(rgb(if unlocked { t.accent_bg } else { t.panel_bg() }))
                    .border_1()
                    .border_color(rgb(if unlocked {
                        t.group_heading_border()
                    } else {
                        t.border
                    }))
                    .text_size(px(10.))
                    .text_color(rgb(if unlocked { t.accent } else { t.muted }))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(div().size(px(5.)).rounded_full().bg(rgb(if unlocked {
                        t.accent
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
                    .gap(px(5.))
                    .h(px(26.))
                    .px(px(9.))
                    .rounded(px(6.))
                    .bg(rgb(t.panel_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .text_size(px(10.))
                    .text_color(rgb(if remote { t.text_disabled } else { t.text }))
                    .when(!remote, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .on_click(cx.listener(|v, _, _, cx| v.choose_ssh_config(cx)))
                    })
                    .child(icon(
                        "upload",
                        12.,
                        if remote { t.text_disabled } else { t.icon },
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
            .gap_4()
            .px(px(18.))
            .py(px(13.))
            .border_b_1()
            .border_color(rgb(t.border))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(14.))
                                    .line_height(px(19.))
                                    .text_color(rgb(t.text_strong))
                                    .child("连接管理"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(15.))
                                    .text_color(rgb(t.muted))
                                    .child(self.env.title()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .text_color(rgb(t.dim))
                            .child("管理 SSH 连接配置"),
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
            .w(px(790.))
            .max_w(relative(0.94))
            .h(px(548.))
            .max_h(relative(0.88))
            .overflow_hidden()
            .rounded(px(10.))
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

        let reduced = cx.reduce_motion();
        let closing = d.closing;
        crate::ui::animate_backdrop(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(t.scrim_bg())
                .occlude()
                .child(crate::ui::animate_modal_panel(
                    panel,
                    if closing {
                        "connections-out"
                    } else {
                        "connections-in"
                    },
                    closing,
                    reduced,
                ))
                .when(ed.saving, |d| d.child(div().absolute().inset_0().occlude())),
            if closing {
                "connections-scrim-out"
            } else {
                "connections-scrim-in"
            },
            closing,
            reduced,
        )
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
        let dim = Hsla::from(rgb(t.dim));
        let strong = Hsla::from(rgb(t.segmented_thumb_fg()));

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
                    .rounded(px(crate::design::radius::MD))
                    .bg(t.segmented_thumb_bg())
                    .border_1()
                    .border_color(rgb(t.selection_border()))
                    .shadow(t.button_surface_shadow(false))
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
                    .rounded(px(6.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(7.))
                    .child(
                        div()
                            .size(px(4.))
                            .rounded_full()
                            .bg(rgb(if active { t.selection_marker } else { t.dim }))
                            .when(!active, |d| d.opacity(0.42)),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label)
                            .with_spring(
                                ("conn-tab-tone", tab as usize),
                                SpringAnimation::new(TONE_SPRING)
                                    .to(active)
                                    .with_epsilon(0.01),
                                move |el, phase| {
                                    el.text_color(phase.interpolate_clamped(dim, strong))
                                },
                            ),
                    )
                    .when(experimental, |row| {
                        row.child(
                            div()
                                .px(px(5.))
                                .py(px(1.))
                                .rounded_full()
                                .bg(rgb(t.warning_bg))
                                .border_1()
                                .border_color(rgb(t.warning))
                                .text_size(px(9.))
                                .line_height(px(10.))
                                .font_weight(FontWeight::BOLD)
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
            .mx(px(17.))
            .mt(px(11.))
            .h(px(36.))
            .p(px(3.))
            .rounded(px(9.))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.border))
            .child(tab_track);

        let body = match ed.tab {
            EditorTab::Basic => self.connection_basic_tab(ed, a11y, cx),
            EditorTab::Auth => self.connection_auth_tab(ed, cx),
            EditorTab::Jump => self.connection_jump_tab(ed, cx),
        };
        let dir = ed.tab_dir;
        let animated_body = div().relative().child(body).with_animation(
            ("conn-tab-stage", ed.tab_seq as usize),
            Animation::new(Duration::from_millis(crate::design::motion::BASE))
                .with_easing(crate::design::motion::ease_out_cubic),
            move |el, p| el.left(px(dir * 7.0 * (1.0 - p))).opacity(0.35 + 0.65 * p),
        );

        let scroll = div()
            .id("conn-editor-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&ed.detail_scroll)
            .px(px(17.))
            .pt(px(14.))
            .pb(px(8.))
            .child(animated_body);

        let status_text = d.error.as_ref().or(self.notice.as_ref()).cloned();
        let status_is_error = d.error.is_some();

        let mut footer_buttons = div().flex().items_center().gap(px(8.));
        if let Some(id) = ed.editing_id.clone() {
            let name = ed.fields[0].value().to_owned();
            footer_buttons = footer_buttons.child(
                action_button("conn-delete", "trash", "删除", ButtonTone::Danger, t, false)
                    .h(px(30.))
                    .px(px(12.))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        let id = id.clone();
                        v.show(
                            Dialog::new("删除连接？")
                                .subtitle(name.clone())
                                .description("删除后将同时移除此连接及其关联的网络转发规则；共享凭证保持不变。此操作无法撤销。")
                                .footer()
                                .action("close", "取消", |_, _, _, _| {})
                                .danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                                    v.dialogs.pop();
                                    v.edit_directory(Edit::Remove(id), cx);
                                }),
                            cx,
                        );
                    })),
            );
        }
        footer_buttons = footer_buttons.child(
            action_button(
                "conn-save",
                "save",
                if ed.saving {
                    "保存中…"
                } else {
                    "保存配置"
                },
                ButtonTone::Primary,
                t,
                false,
            )
            .h(px(30.))
            .px(px(14.))
            .on_click(cx.listener(|v, _, _, cx| v.save_inline_profile(cx))),
        );

        let footer = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_3()
            .px(px(17.))
            .pt(px(11.))
            .pb(px(14.))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .bg(rgb(t.raised))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .text_size(px(10.))
                    .text_color(rgb(if status_is_error { t.danger } else { t.accent }))
                    .truncate()
                    .child(status_text.unwrap_or_default()),
            )
            .child(footer_buttons);

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(t.raised))
            .child(tabs)
            .child(scroll)
            .child(footer)
    }
}
