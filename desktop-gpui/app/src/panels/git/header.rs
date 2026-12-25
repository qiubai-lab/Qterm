//! Tauri-faithful Git pane header bar, empty repository state, and GPUI spring segmented tabs.
use super::*;
use crate::ui::{ButtonTone, action_button, icon, tip, tool_with_hint};
use gpui::{
    AnimationExt, AnyElement, Context, Div, FontWeight, IntoElement, Role, SharedString,
    SpringAnimation, SpringConfig, div, prelude::*, px, relative, rgb,
};

const GIT_TAB_SPRING: SpringConfig = SpringConfig::new(560.0, 44.0, 1.0);

impl Workbench {
    pub(super) fn git_empty_view(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let key = id.to_owned();
        div()
            .flex()
            .flex_1()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .p(px(20.))
            .child(icon("git", 28., t.accent))
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.muted))
                    .child("选择工作区仓库"),
            )
            .child(
                div()
                    .max_w(px(300.))
                    .text_center()
                    .text_size(px(9.5))
                    .line_height(px(15.))
                    .text_color(rgb(t.dim))
                    .child("Git Block 一次管理一个本机或 SSH 工作区仓库。"),
            )
            .child(
                div().mt(px(4.)).child(
                    action_button(
                        format!("choose-{id}"),
                        "files",
                        "选择文件夹",
                        ButtonTone::Primary,
                        t,
                        false,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.repository_menu(key.clone(), cx))),
                ),
            )
            .into_any_element()
    }

    pub(super) fn git_header_bar(
        &self,
        id: &str,
        s: &Snapshot,
        primary: Primary,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let key = id.to_owned();
        let menu = id.to_owned();
        let branch_id = id.to_owned();
        let quick = id.to_owned();
        let fetch_id = id.to_owned();
        let fetch_repo = s.repository_path.clone();
        let (primary_icon, primary_label) = primary.label();

        div()
            .h(px(36.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .px(px(6.))
            .gap(px(5.))
            .bg(t.block_header_background(false))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                tool_with_hint(
                    format!("change-repo-{id}"),
                    "git",
                    "",
                    t,
                    false,
                    s.repository_path.clone(),
                )
                .flex_shrink(1.)
                .flex_1()
                .justify_start()
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.text_strong))
                        .child(s.repository_name.clone()),
                )
                .on_click(cx.listener(move |v, _, _, cx| v.repository_history(key.clone(), cx))),
            )
            .child(
                div()
                    .id(SharedString::from(format!("git-branch-picker-{id}")))
                    .cursor_pointer()
                    .h(px(23.))
                    .px(px(7.))
                    .rounded(px(5.))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .flex()
                    .items_center()
                    .tooltip(tip(
                        s.head.upstream.clone().unwrap_or_else(|| "切换分支".into()),
                        t,
                    ))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(t) = v.env.tools.get_mut(&branch_id) {
                            t.git.tab = Tab::Branches;
                            t.git.preview = None;
                            t.git.history = None;
                            cx.notify()
                        }
                    }))
                    .max_w(relative(0.38))
                    .truncate()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(t.accent))
                    .child(format!(
                        "{} ↑{} ↓{}",
                        s.head.name.as_deref().unwrap_or("HEAD"),
                        s.head.ahead,
                        s.head.behind
                    )),
            )
            .when(!busy && !matches!(primary, Primary::Idle(_)), |d| {
                d.child(
                    action_button(
                        format!("git-primary-{id}"),
                        primary_icon,
                        primary_label,
                        ButtonTone::Primary,
                        t,
                        false,
                    )
                    .h(px(23.))
                    .px(px(8.))
                    .text_size(px(9.5))
                    .on_click(cx.listener(move |v, _, _, cx| v.git_primary(quick.clone(), cx))),
                )
            })
            .child(
                tool_with_hint(
                    format!("git-fetch-{id}"),
                    "refresh",
                    "",
                    t,
                    false,
                    "获取远程更新 (Fetch)",
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.git_operation(
                        &fetch_id,
                        Action::Fetch {
                            repository: fetch_repo.clone(),
                        },
                        cx,
                    )
                })),
            )
            .child(
                tool_with_hint(format!("git-menu-{id}"), "more", "", t, false, "仓库操作")
                    .on_click(cx.listener(move |v, _, _, cx| v.git_main_menu(menu.clone(), cx))),
            )
    }

    pub(super) fn git_tab_bar(
        &self,
        id: &str,
        s: &Snapshot,
        current: Tab,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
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
                    .rounded(px(5.))
                    .bg(rgb(t.selection_surface))
                    .border_1()
                    .border_color(rgb(t.selection_border()))
                    .with_spring(
                        SharedString::from(format!("git-tab-pill-{id}")),
                        SpringAnimation::new(GIT_TAB_SPRING)
                            .to(current as usize as f32)
                            .with_epsilon(0.005),
                        |el, pos| el.left(relative(pos / 3.0)),
                    ),
            );
        for (tab, name, label) in [
            (Tab::Changes, "file", format!("更改 {}", s.changes.len())),
            (Tab::History, "history", "提交图".into()),
            (Tab::Branches, "git", "分支".into()),
        ] {
            let key = id.to_owned();
            let active = current == tab;
            tab_track = tab_track.child(
                div()
                    .id(SharedString::from(format!("git-{name}-{id}")))
                    .role(Role::Tab)
                    .aria_selected(active)
                    .flex_1()
                    .h_full()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(5.))
                    .text_size(px(10.))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if active { t.text_strong } else { t.muted }))
                    .child(icon(
                        name,
                        12.,
                        if active { t.selection_marker } else { t.icon },
                    ))
                    .child(label)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(t) = v.env.tools.get_mut(&key) {
                            t.git.tab = tab;
                            t.git.history = None;
                            cx.notify();
                        }
                    })),
            );
        }
        div()
            .flex_shrink_0()
            .px(px(6.))
            .py(px(5.))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .h(px(28.))
                    .p(px(2.))
                    .rounded(px(7.))
                    .bg(rgb(t.panel_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .flex()
                    .child(tab_track),
            )
    }
}
