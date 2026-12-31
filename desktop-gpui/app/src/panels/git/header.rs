//! Legacy-aligned Git accordion section header, empty state, and Repository section.
use super::*;
use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    theme::{Theme, mono, tabular_figures},
    ui::{self, ButtonTone, HoverTipExt, icon},
};
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, IntoElement, Role, SharedString, Window,
    container_query, div, prelude::*, px, rgb, transparent_black,
};

/// Minimum width to show both labeled Git empty-state buttons side by side.
const EMPTY_ACTIONS_WIDTH: f32 = 264.;

/// Layered miniature diagram matching the floating terminal placeholder,
/// pairing a quiet repository card with an elevated Git accent badge.
fn git_empty_preview(t: Theme) -> Div {
    let back = div()
        .absolute()
        .top_0()
        .left_0()
        .right(px(space::XL))
        .bottom(px(space::LG))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(rgb(t.border))
        .bg(rgb(t.surface))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .h(px(space::XL))
                .px(px(space::MD))
                .gap(px(space::XS))
                .border_b_1()
                .border_color(rgb(t.subtle))
                .children(
                    [t.dim, t.border, t.border]
                        .map(|ink| div().size(px(space::XS)).rounded_full().bg(rgb(ink))),
                ),
        )
        .child(
            div()
                .p(px(space::MD))
                .flex()
                .flex_col()
                .gap(px(space::XS))
                .children([space::XXXL, space::XL].map(|width| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::XS))
                        .child(div().size(px(space::XS)).rounded_full().bg(rgb(t.dim)))
                        .child(
                            div()
                                .h(px(space::XXS))
                                .w(px(width))
                                .rounded_full()
                                .bg(rgb(t.border)),
                        )
                })),
        );
    let front = div()
        .absolute()
        .bottom_0()
        .right_0()
        .w(px(size::FLOAT_PREVIEW_WIDTH / 2.))
        .h(px(size::CONTROL_LG))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(t.accent_bg))
        .border_1()
        .border_color(rgb(t.accent))
        .rounded(px(radius::MD))
        .shadow(t.tooltip_shadow())
        .child(ui::icon("git", size::ICON_LG, t.accent));
    div()
        .relative()
        .flex_shrink_0()
        .w(px(size::FLOAT_PREVIEW_WIDTH))
        .h(px(size::FLOAT_PREVIEW_HEIGHT))
        .child(back)
        .child(front)
}

pub(super) struct SectionHeader {
    pub id: SharedString,
    pub title: SharedString,
    pub meta: Option<String>,
    pub collapsed: bool,
    pub top_border: bool,
    pub actions: Vec<AnyElement>,
}

type EmptyClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut gpui::App)>;

struct EmptyAction {
    id: SharedString,
    icon: &'static str,
    label: &'static str,
    tone: ButtonTone,
    on_click: EmptyClick,
}

impl Workbench {
    pub(super) fn git_empty_view(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let key_open = id.to_owned();
        let key_init = id.to_owned();
        let uninit_path = self
            .env
            .tools
            .get(id)
            .and_then(|tool| tool.git.uninitialized_path.clone());
        let (title, subtitle, mono_subtitle, primary, secondary) = if let Some(path) = uninit_path {
            let init_path = path.clone();
            (
                "尚未初始化存储库",
                path,
                true,
                EmptyAction {
                    id: SharedString::from(format!("init-{id}")),
                    icon: "git",
                    label: "初始化存储库",
                    tone: ButtonTone::Primary,
                    on_click: Box::new(cx.listener(move |v, _, _, cx| {
                        v.git_operation(
                            &key_init,
                            Action::Initialize {
                                path: init_path.clone(),
                            },
                            cx,
                        );
                    })),
                },
                EmptyAction {
                    id: SharedString::from(format!("change-{id}")),
                    icon: "files",
                    label: "更换文件夹",
                    tone: ButtonTone::Default,
                    on_click: Box::new(cx.listener(move |v, _, _, cx| {
                        v.open_git_folder_browser(key_open.clone(), false, cx);
                    })),
                },
            )
        } else {
            (
                "选择工作区仓库",
                "管理本机或 SSH 工作区仓库".to_owned(),
                false,
                EmptyAction {
                    id: SharedString::from(format!("choose-{id}")),
                    icon: "files",
                    label: "选择文件夹",
                    tone: ButtonTone::Primary,
                    on_click: Box::new(cx.listener(move |v, _, _, cx| {
                        v.open_git_folder_browser(key_open.clone(), false, cx);
                    })),
                },
                EmptyAction {
                    id: SharedString::from(format!("init-choose-{id}")),
                    icon: "git",
                    label: "初始化仓库",
                    tone: ButtonTone::Default,
                    on_click: Box::new(cx.listener(move |v, _, _, cx| {
                        v.open_git_folder_browser(key_init.clone(), true, cx);
                    })),
                },
            )
        };
        let subtitle_id = SharedString::from(format!("git-empty-sub-{id}"));
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .overflow_hidden()
            .child(container_query(move |bounds, _, _| {
                let wide = bounds.width >= px(EMPTY_ACTIONS_WIDTH);
                let stack = bounds.width < px(2. * size::CONTROL_MD + space::MD + 2. * space::MD);
                let actions_height = if stack {
                    2. * size::CONTROL_MD + space::MD
                } else {
                    size::CONTROL_MD
                };
                let available = f32::from(bounds.height);
                let show_title = bounds.width >= px(size::FLOAT_PREVIEW_WIDTH)
                    && available >= actions_height + Type::TITLE.line + 2. * space::XL;
                let show_subtitle = show_title
                    && bounds.width >= px(size::FLOAT_PREVIEW_WIDTH + 2. * space::LG)
                    && available
                        >= actions_height
                            + Type::TITLE.line
                            + Type::CAPTION.line
                            + space::XS
                            + 3. * space::XL;
                let text_height = Type::TITLE.line
                    + if show_subtitle {
                        Type::CAPTION.line + space::XS
                    } else {
                        0.
                    };
                let show_illustration = show_title
                    && available
                        >= size::FLOAT_PREVIEW_HEIGHT
                            + text_height
                            + actions_height
                            + 4. * space::XL;
                let subtitle_max = px((f32::from(bounds.width) - 2. * space::LG).clamp(0., 320.));
                let render_action = |action: EmptyAction| {
                    let btn = if wide {
                        ui::action_button(
                            action.id,
                            action.icon,
                            action.label,
                            action.tone,
                            t,
                            false,
                        )
                    } else {
                        ui::ghost_icon_button(action.id, action.icon, action.label, t)
                    };
                    btn.on_click(action.on_click)
                };
                let actions = div()
                    .flex()
                    .when(stack, |d| d.flex_col())
                    .gap(px(space::MD))
                    .child(render_action(primary))
                    .child(render_action(secondary));
                div()
                    .size_full()
                    .px(px(space::LG))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(space::XL))
                    .when(show_illustration, |d| d.child(git_empty_preview(t)))
                    .when(show_title, |d| {
                        d.child(
                            div()
                                .max_w_full()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(space::XS))
                                .child(
                                    div()
                                        .max_w_full()
                                        .truncate()
                                        .typo(Type::TITLE)
                                        .text_color(rgb(t.text_strong))
                                        .child(title),
                                )
                                .when(show_subtitle, |col| {
                                    col.child(
                                        div()
                                            .id(subtitle_id)
                                            .max_w(subtitle_max)
                                            .truncate()
                                            .when(mono_subtitle, |s| {
                                                s.font_family(mono()).hover_tip(subtitle.clone(), t)
                                            })
                                            .typo(Type::CAPTION)
                                            .text_color(rgb(t.dim))
                                            .child(subtitle),
                                    )
                                }),
                        )
                    })
                    .child(actions)
            }))
            .into_any_element()
    }

    pub(super) fn git_section_header(
        &self,
        spec: SectionHeader,
        on_toggle: impl Fn(&mut Self, &gpui::ClickEvent, &mut gpui::Window, &mut Context<Self>)
        + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let SectionHeader {
            id: toggle_id,
            title: title_str,
            meta,
            collapsed,
            top_border,
            actions,
        } = spec;
        let mut header = div()
            .h(px(27.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .px(px(5.))
            .bg(rgb(t.raised))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .when(top_border, |d| d.border_t_1())
            .child(
                div()
                    .id(toggle_id)
                    .role(Role::Button)
                    .aria_expanded(!collapsed)
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .gap(px(space::XS))
                    .px(px(space::XS))
                    .cursor_pointer()
                    .text_color(rgb(t.text))
                    .hover(move |s| s.text_color(rgb(t.text_strong)))
                    .child(icon(
                        if collapsed { "forward" } else { "chevronDown" },
                        10.,
                        t.muted,
                    ))
                    .child(
                        div()
                            .flex_shrink_0()
                            .typo(Type::LABEL)
                            .font_features(tabular_figures())
                            .child(title_str),
                    )
                    .when_some(meta, |d, path| {
                        d.child(
                            div()
                                .h(px(11.))
                                .w(px(1.))
                                .mx(px(space::XS))
                                .flex_shrink_0()
                                .bg(rgb(t.border)),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("meta-{path}")))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_family(mono())
                                .typo(Type::CAPTION)
                                .text_color(rgb(t.muted))
                                .hover_tip(path.clone(), t)
                                .child(path),
                        )
                    })
                    .on_click(cx.listener(on_toggle)),
            );
        if !actions.is_empty() {
            header = header.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(space::XXS))
                    .children(actions),
            );
        }
        header
    }

    pub(super) fn git_repository_section(
        &self,
        id: &str,
        s: &Snapshot,
        collapsed: bool,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let toggle_id = id.to_owned();
        let header = self.git_section_header(
            SectionHeader {
                id: format!("git-sec-repo-{id}").into(),
                title: "存储库".into(),
                meta: Some(s.repository_path.clone()),
                collapsed,
                top_border: false,
                actions: Vec::new(),
            },
            move |v, _, _, cx| {
                if let Some(tool) = v.env.tools.get_mut(&toggle_id) {
                    tool.git.sections.toggle_repository();
                    cx.notify();
                }
            },
            cx,
        );

        let mut section = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .min_w_0()
            .child(header);
        if collapsed {
            return section;
        }

        let font_px = self.app_settings.appearance.git_font_size.pixels() as f32;
        let row_h = (font_px * 2.5 + 2.5).max(34.0);
        let branch_label = if s.head.detached {
            "detached HEAD".to_owned()
        } else {
            s.head
                .name
                .clone()
                .unwrap_or_else(|| "未命名分支".to_owned())
        };
        let has_upstream = s.head.upstream.is_some();
        let repo_history_id = id.to_owned();
        let branch_picker_id = id.to_owned();
        let show_changes_id = id.to_owned();
        let fetch_id = id.to_owned();
        let fetch_repo = s.repository_path.clone();
        let menu_id = id.to_owned();

        let branch_overflow = s.merge_in_progress || branch_label.chars().count() > 14;
        let branch_hint = if s.merge_in_progress {
            "完成或中止当前合并后才能切换分支".to_owned()
        } else {
            format!("切换分支 · {branch_label}")
        };
        let branch_btn = div()
            .id(SharedString::from(format!("git-branch-trigger-{id}")))
            .role(Role::Button)
            .aria_label(format!("切换分支，当前 {branch_label}"))
            .when(branch_overflow, |d| d.hover_tip(branch_hint, t))
            .h(px((font_px + 9.).max(22.)))
            .max_w(px(136.))
            .px(px(6.))
            .rounded(px(radius::SM + 1.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .bg(rgb(t.primary_action))
            .border_1()
            .border_color(rgb(t.primary_action))
            .text_color(rgb(t.primary_action_contrast))
            .when(busy || s.merge_in_progress, |d| {
                d.opacity(opacity::DISABLED)
            })
            .when(!busy && !s.merge_in_progress, |d| {
                d.cursor_pointer()
                    .active(|s| s.opacity(opacity::PRESSED))
                    .on_click(cx.listener(move |v, e: &gpui::ClickEvent, _, cx| {
                        v.last_pointer = gpui::point(e.position().x, e.position().y + px(6.));
                        v.branch_switcher_popover(branch_picker_id.clone(), cx);
                    }))
            })
            .child(icon("git", size::ICON_XS, t.primary_action_contrast))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px((font_px - 1.0).max(10.0)))
                    .line_height(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(branch_label),
            );

        let status_group = div()
            .h(px((font_px + 9.).max(22.)))
            .flex_shrink_0()
            .flex()
            .items_center()
            .overflow_hidden()
            .rounded(px(radius::SM))
            .bg(rgb(t.accent_bg))
            .border_1()
            .border_color(rgb(t.group_heading_border()))
            .text_color(rgb(t.accent))
            .child(
                div()
                    .id(SharedString::from(format!("git-repo-changes-pill-{id}")))
                    .role(Role::Button)
                    .h_full()
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(
                        div()
                            .text_size(px((font_px - 2.0).max(9.0)))
                            .line_height(px(12.))
                            .child("更改"),
                    )
                    .child(
                        div()
                            .font_family(mono())
                            .font_features(tabular_figures())
                            .text_size(px((font_px - 1.5).max(9.0)))
                            .line_height(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(s.changes.len().to_string()),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(tool) = v.env.tools.get_mut(&show_changes_id) {
                            tool.git.sections.show_changes();
                            cx.notify();
                        }
                    })),
            )
            .when(has_upstream, |d| {
                d.child(div().w(px(1.)).h_full().bg(rgb(t.group_heading_border())))
                    .child(
                        div()
                            .id(SharedString::from(format!("git-repo-sync-pill-{id}")))
                            .h_full()
                            .px(px(5.))
                            .flex()
                            .items_center()
                            .gap(px(3.))
                            .font_family(mono())
                            .font_features(tabular_figures())
                            .text_size(px((font_px - 2.0).max(9.0)))
                            .line_height(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .hover_tip(format!("领先 {} · 落后 {}", s.head.ahead, s.head.behind), t)
                            .child(format!("↑{} ↓{}", s.head.ahead, s.head.behind)),
                    )
            });

        let refresh_btn = div()
            .id(SharedString::from(format!("git-repo-sync-{id}")))
            .role(Role::Button)
            .aria_label("获取远程更新并刷新")
            .hover_tip("获取远程更新并刷新", t)
            .size(px(23.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::SM + 1.))
            .border_1()
            .border_color(transparent_black())
            .when(busy || s.merge_in_progress, |d| {
                d.opacity(opacity::DISABLED)
            })
            .when(!busy && !s.merge_in_progress, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                    .active(|s| s.opacity(opacity::PRESSED))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.git_operation(
                            &fetch_id,
                            Action::Fetch {
                                repository: fetch_repo.clone(),
                            },
                            cx,
                        )
                    }))
            })
            .child(icon("sync", size::ICON_SM, t.muted));

        let more_btn = div()
            .id(SharedString::from(format!("git-repo-more-{id}")))
            .role(Role::Button)
            .aria_label("Git 仓库操作")
            .hover_tip("Pull、Push、合并与分支管理", t)
            .size(px(23.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::SM + 1.))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
            .active(|s| s.opacity(opacity::PRESSED))
            .child(icon("more", size::ICON_SM, t.muted))
            .on_click(cx.listener(move |v, e: &gpui::ClickEvent, _, cx| {
                v.last_pointer = gpui::point(e.position().x, e.position().y + px(6.));
                v.git_main_menu(menu_id.clone(), cx);
            }));

        let parent_row = div()
            .h(px(row_h))
            .w_full()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .pl(px(space::MD))
            .pr(px(space::XS))
            .rounded(px(radius::SM))
            .bg(rgb(t.file_selection_surface))
            .border_1()
            .border_color(rgb(t.file_selection_marker))
            .child(
                div()
                    .id(SharedString::from(format!("git-repo-select-{id}")))
                    .role(Role::Button)
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .gap(px(space::SM))
                    .cursor_pointer()
                    .hover_tip(format!("{} · 点击切换最近仓库", s.repository_path), t)
                    .child(icon("git", size::ICON_SM, t.file_selection_marker))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .flex_1()
                            .gap(px(1.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px((font_px - 0.5).max(10.0)))
                                    .line_height(px(14.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(t.primary_action))
                                    .child(s.repository_name.clone()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_family(mono())
                                    .typo(Type::MICRO)
                                    .text_color(rgb(t.dim))
                                    .child("父仓库"),
                            ),
                    )
                    .on_click(cx.listener(move |v, e: &gpui::ClickEvent, _, cx| {
                        v.last_pointer = gpui::point(e.position().x, e.position().y + px(6.));
                        v.repository_history(repo_history_id.clone(), cx);
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(3.))
                    .child(branch_btn)
                    .child(status_group)
                    .child(refresh_btn)
                    .child(more_btn),
            );

        let mut card = div()
            .mx(px(space::MD))
            .my(px(5.))
            .p(px(3.))
            .flex()
            .flex_col()
            .gap(px(space::XXS))
            .rounded(px(radius::MD + 1.))
            .bg(rgb(t.raised))
            .border_1()
            .border_color(rgb(t.subtle))
            .child(parent_row);

        for (idx, sub) in s.submodules.iter().enumerate() {
            let sub_id = id.to_owned();
            let full_path = format!("{}/{}", s.repository_path.trim_end_matches('/'), sub.path);
            let parent_repo = s.repository_path.clone();
            let rel_path = sub.path.clone();
            let initialized = sub.initialized;
            let state_text = if !initialized {
                "未初始化"
            } else if sub.issue.is_some() {
                "异常"
            } else {
                "子仓库"
            };
            card = card.child(
                div()
                    .id(SharedString::from(format!("git-sub-{id}-{idx}")))
                    .h(px((row_h - 4.).max(28.)))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .pl(px(space::XL))
                    .pr(px(space::SM))
                    .rounded(px(radius::SM))
                    .border_1()
                    .border_color(transparent_black())
                    .when(initialized && sub.issue.is_none(), |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.file_active_surface)))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.git_operation(
                                    &sub_id,
                                    Action::Snapshot {
                                        path: full_path.clone(),
                                    },
                                    cx,
                                )
                            }))
                    })
                    .child(icon("submodule", size::ICON_XS, t.accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .typo(Type::BODY_SM)
                                    .text_color(rgb(t.text))
                                    .child(sub.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_family(mono())
                                    .typo(Type::MICRO)
                                    .text_color(rgb(t.dim))
                                    .child(sub.path.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .typo(Type::MICRO)
                            .text_color(rgb(if initialized && sub.issue.is_none() {
                                t.muted
                            } else {
                                t.warning
                            }))
                            .child(state_text),
                    )
                    .when(!initialized && !busy, |d| {
                        let init_id = id.to_owned();
                        d.child(
                            div()
                                .id(SharedString::from(format!("git-sub-init-{id}-{idx}")))
                                .role(Role::Button)
                                .h(px(20.))
                                .px(px(6.))
                                .rounded(px(radius::SM))
                                .bg(rgb(t.surface))
                                .border_1()
                                .border_color(rgb(t.border))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .typo(Type::MICRO)
                                .text_color(rgb(t.text))
                                .hover(move |s| s.bg(rgb(t.hover)))
                                .child("初始化")
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    cx.stop_propagation();
                                    v.git_operation(
                                        &init_id,
                                        Action::InitializeSubmodule {
                                            repository: parent_repo.clone(),
                                            path: rel_path.clone(),
                                        },
                                        cx,
                                    )
                                })),
                        )
                    }),
            );
        }

        section = section.child(card);
        section
    }
}
