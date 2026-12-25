use super::{graph::SegmentKind, *};
use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    theme::{mono, tabular_figures},
    ui::{HoverTipExt, icon},
};
use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, ClickEvent, Context, Div, FontWeight,
    IntoElement, MouseButton, MouseDownEvent, PathBuilder, Render, Role, SharedString, Window,
    canvas, div, ease_out_quint, fill, point, prelude::*, px, rgb, size as gpui_size,
    transparent_black, uniform_list,
};
use qterm_protocol::git::GitCommitDto;
use std::ops::Range;

#[derive(Clone, Copy)]
enum GraphListRow {
    Commit(usize),
    Loading(usize),
    File { commit_idx: usize, file_idx: usize },
    EmptyFiles(usize),
}

fn format_relative_time(timestamp: i64) -> String {
    if timestamp <= 0 {
        return String::new();
    }
    let now = chrono::Utc::now().timestamp();
    let diff = (now - timestamp).max(0);
    if diff < 60 {
        "刚刚".into()
    } else if diff < 3600 {
        format!("{} 分钟前", diff / 60)
    } else if diff < 86400 {
        format!("{} 小时前", diff / 3600)
    } else if diff < 86400 * 30 {
        format!("{} 天前", diff / 86400)
    } else if diff < 86400 * 365 {
        format!("{} 个月前", diff / (86400 * 30))
    } else {
        format!("{} 年前", diff / (86400 * 365))
    }
}

fn format_exact_time(timestamp: i64) -> String {
    if timestamp <= 0 {
        return String::new();
    }
    chrono::DateTime::from_timestamp(timestamp, 0)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y/%m/%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

struct CommitTooltip {
    commit: GitCommitDto,
    file_count: Option<usize>,
    theme: crate::theme::Theme,
}

impl Render for CommitTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let commit = &self.commit;
        let duration =
            crate::design::motion::duration(crate::design::motion::TOOLTIP, cx.reduce_motion());
        let avatar_char = commit
            .author
            .trim()
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".into());
        let exact_time = format_exact_time(commit.timestamp);
        let body = commit.body.trim();
        let body_preview = if body.is_empty() {
            None
        } else {
            let trimmed: String = body.chars().take(280).collect();
            Some(if body.chars().count() > 280 {
                format!("{trimmed}…")
            } else {
                trimmed
            })
        };
        let parent_label = if commit.parents.is_empty() {
            "初始提交".to_owned()
        } else {
            format!("{} 个父提交", commit.parents.len())
        };
        let mut chips = vec![parent_label];
        if let Some(count) = self.file_count {
            chips.push(format!("{count} 个文件"));
        }
        for deco in commit.decorations.iter().take(4) {
            let clean = format_decoration(deco);
            if !clean.is_empty() {
                chips.push(clean.to_owned());
            }
        }
        let short_oid: String = commit.oid.chars().take(8).collect();

        div()
            .w(px(340.))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(space::MD))
            .rounded(px(radius::LG))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .min_w_0()
                    .child(
                        div()
                            .size(px(26.))
                            .flex_shrink_0()
                            .rounded(px(radius::MD))
                            .bg(rgb(t.accent_bg))
                            .border_1()
                            .border_color(rgb(t.group_heading_border()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .typo(Type::LABEL.weight(FontWeight::BOLD))
                            .text_color(rgb(t.accent))
                            .child(avatar_char),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_baseline()
                            .gap(px(space::SM))
                            .overflow_hidden()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .typo(Type::BODY_SM.weight(FontWeight::BOLD))
                                    .text_color(rgb(t.accent))
                                    .child(commit.author.clone()),
                            )
                            .when(!exact_time.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .typo(Type::CAPTION)
                                        .font_features(tabular_figures())
                                        .text_color(rgb(t.dim))
                                        .child(exact_time),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .typo(Type::BODY_STRONG.weight(FontWeight::SEMIBOLD))
                    .text_color(rgb(t.text_strong))
                    .child(commit.subject.clone()),
            )
            .when_some(body_preview, |d, text| {
                d.child(
                    div()
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.muted))
                        .child(text),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(space::XS))
                    .children(chips.into_iter().map(|label| {
                        div()
                            .h(px(20.))
                            .px(px(7.))
                            .rounded_full()
                            .bg(rgb(t.raised))
                            .border_1()
                            .border_color(rgb(t.border))
                            .flex()
                            .items_center()
                            .typo(Type::MICRO)
                            .text_color(rgb(t.muted))
                            .child(label)
                    })),
            )
            .child(
                div()
                    .pt(px(7.))
                    .border_t_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(icon("git", 11., t.accent))
                    .child(
                        div()
                            .font_family(mono())
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.accent))
                            .child(short_oid),
                    ),
            )
            .with_animation(
                "commit-tooltip-in",
                Animation::new(duration).with_easing(ease_out_quint()),
                |d, p| d.opacity(0.45 + 0.55 * p),
            )
    }
}

fn commit_tooltip(
    commit: GitCommitDto,
    file_count: Option<usize>,
    theme: crate::theme::Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| {
        cx.new(|_| CommitTooltip {
            commit: commit.clone(),
            file_count,
            theme,
        })
        .into()
    }
}

fn format_decoration(decoration: &str) -> &str {
    decoration
        .strip_prefix("HEAD -> ")
        .or_else(|| decoration.strip_prefix("tag: "))
        .unwrap_or(decoration)
}

fn split_file_path(path: &str) -> (&str, &str) {
    match path.rfind(['/', '\\']) {
        Some(pos) => (&path[pos + 1..], &path[..pos]),
        None => (path, ""),
    }
}

fn status_color(tone: StatusTone, t: crate::theme::Theme) -> u32 {
    match tone {
        StatusTone::Modified => t.warning,
        StatusTone::Added | StatusTone::Untracked | StatusTone::Copied => t.accent,
        StatusTone::Deleted | StatusTone::Conflict => t.danger,
        StatusTone::Renamed => t.focus,
        StatusTone::Default => t.muted,
    }
}

fn build_graph_list(g: &Git, s: &Snapshot) -> Vec<GraphListRow> {
    let mut rows = Vec::with_capacity(s.commits.len());
    for (commit_idx, commit) in s.commits.iter().enumerate() {
        rows.push(GraphListRow::Commit(commit_idx));
        if g.history_loading.as_deref() == Some(commit.oid.as_str()) {
            rows.push(GraphListRow::Loading(commit_idx));
        } else if let Some((oid, files)) = &g.history
            && oid == &commit.oid
        {
            if files.is_empty() {
                rows.push(GraphListRow::EmptyFiles(commit_idx));
            } else {
                for file_idx in 0..files.len().min(500) {
                    rows.push(GraphListRow::File {
                        commit_idx,
                        file_idx,
                    });
                }
            }
        }
    }
    rows
}

impl Workbench {
    pub(crate) fn git_view(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.env.tools[id].git;
        let Some(s) = state.snapshot.as_ref() else {
            return self.git_empty_view(id, cx);
        };
        let busy = self.env.tools[id].running.is_some();
        let primary = Primary::derive(s, state.commit_message.value(), busy);
        let view = div()
            .flex()
            .flex_col()
            .min_h_0()
            .flex_1()
            .text_size(px(
                self.env.settings.appearance.git_font_size.pixels() as f32
            ))
            .child(self.git_repository_section(
                id,
                s,
                state.sections.repository_collapsed,
                busy,
                cx,
            ))
            .child(self.git_changes_section(id, s, &primary, busy, cx))
            .child(self.git_graph_section(id, s, cx));
        view.into_any_element()
    }

    fn git_changes_section(
        &self,
        id: &str,
        s: &Snapshot,
        primary: &Primary,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let state = &self.env.tools[id].git;
        let collapsed = state.sections.changes_collapsed;
        let conflicts_count = s.changes.iter().filter(|c| c.conflict).count();
        let staged_count = s.changes.iter().filter(|c| c.staged && !c.conflict).count();
        let can_stage_all = !busy
            && !(s.merge_in_progress && conflicts_count > 0)
            && s.changes.iter().any(|c| !c.staged && stageable(c));
        let can_unstage_all = !busy && staged_count > 0;

        let stage_all_id = id.to_owned();
        let stage_all_repo = s.repository_path.clone();
        let unstage_all_id = id.to_owned();
        let unstage_all_repo = s.repository_path.clone();

        let actions = vec![
            div()
                .id(SharedString::from(format!("git-sec-stage-all-{id}")))
                .role(Role::Button)
                .aria_label("暂存全部更改")
                .hover_tip(
                    if s.merge_in_progress && conflicts_count > 0 {
                        "合并冲突需要逐项解决"
                    } else {
                        "暂存全部可记录更改"
                    },
                    t,
                )
                .size(px(23.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::SM + 1.))
                .border_1()
                .border_color(transparent_black())
                .when(!can_stage_all, |d| d.opacity(opacity::DISABLED))
                .when(can_stage_all, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                        .active(|s| s.opacity(opacity::PRESSED))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.git_operation(
                                &stage_all_id,
                                Action::StageAll {
                                    repository: stage_all_repo.clone(),
                                },
                                cx,
                            )
                        }))
                })
                .child(icon("plus", size::ICON_XS, t.muted))
                .into_any_element(),
            div()
                .id(SharedString::from(format!("git-sec-unstage-all-{id}")))
                .role(Role::Button)
                .aria_label("取消暂存全部更改")
                .hover_tip("取消暂存全部", t)
                .size(px(23.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::SM + 1.))
                .border_1()
                .border_color(transparent_black())
                .when(!can_unstage_all, |d| d.opacity(opacity::DISABLED))
                .when(can_unstage_all, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                        .active(|s| s.opacity(opacity::PRESSED))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.git_operation(
                                &unstage_all_id,
                                Action::UnstageAll {
                                    repository: unstage_all_repo.clone(),
                                },
                                cx,
                            )
                        }))
                })
                .child(icon("clear", size::ICON_XS, t.muted))
                .into_any_element(),
        ];

        let toggle_id = id.to_owned();
        let header = self.git_section_header(
            header::SectionHeader {
                id: format!("git-sec-changes-{id}").into(),
                title: format!("更改 {}", s.changes.len()).into(),
                meta: None,
                collapsed,
                top_border: true,
                actions,
            },
            move |v, _, _, cx| {
                if let Some(tool) = v.env.tools.get_mut(&toggle_id) {
                    tool.git.sections.toggle_changes();
                    cx.notify();
                }
            },
            cx,
        );

        let mut section = div().flex().flex_col().min_w_0();
        if collapsed {
            return section.flex_shrink_0().child(header);
        }
        section = section.flex_1().min_h_0().child(header);

        // Merge-in-progress card
        if s.merge_in_progress {
            let cont_id = id.to_owned();
            let cont_repo = s.repository_path.clone();
            let abort_id = id.to_owned();
            let abort_repo = s.repository_path.clone();
            let can_continue = !busy && conflicts_count == 0;
            section = section.child(
                div()
                    .mx(px(space::MD))
                    .mt(px(7.))
                    .px(px(7.))
                    .py(px(6.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .rounded(px(radius::MD + 1.))
                    .bg(rgb(t.danger_bg))
                    .border_1()
                    .border_color(rgb(t.danger))
                    .child(icon("git", 15., t.danger))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .truncate()
                                    .typo(Type::LABEL)
                                    .text_color(rgb(t.text))
                                    .child("合并未完成"),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.muted))
                                    .child(if conflicts_count > 0 {
                                        format!("{conflicts_count} 个冲突等待解决")
                                    } else {
                                        "冲突已解决，可以继续合并".into()
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(space::XS))
                            .child(
                                div()
                                    .id(SharedString::from(format!("git-merge-continue-{id}")))
                                    .role(Role::Button)
                                    .h(px(24.))
                                    .px(px(7.))
                                    .rounded(px(radius::SM + 1.))
                                    .bg(rgb(t.raised))
                                    .border_1()
                                    .border_color(rgb(t.border))
                                    .flex()
                                    .items_center()
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.text))
                                    .when(!can_continue, |d| d.opacity(opacity::DISABLED))
                                    .when(can_continue, |d| {
                                        d.cursor_pointer()
                                            .hover(move |s| {
                                                s.bg(rgb(t.hover)).border_color(rgb(t.accent))
                                            })
                                            .on_click(cx.listener(move |v, _, _, cx| {
                                                v.git_operation(
                                                    &cont_id,
                                                    Action::ContinueMerge {
                                                        repository: cont_repo.clone(),
                                                    },
                                                    cx,
                                                )
                                            }))
                                    })
                                    .child("继续合并"),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("git-merge-abort-{id}")))
                                    .role(Role::Button)
                                    .h(px(24.))
                                    .px(px(7.))
                                    .rounded(px(radius::SM + 1.))
                                    .bg(rgb(t.raised))
                                    .border_1()
                                    .border_color(rgb(t.danger))
                                    .flex()
                                    .items_center()
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.danger))
                                    .when(busy, |d| d.opacity(opacity::DISABLED))
                                    .when(!busy, |d| {
                                        d.cursor_pointer()
                                            .hover(move |s| s.bg(rgb(t.hover)))
                                            .on_click(cx.listener(move |v, _, _, cx| {
                                                v.confirm_git(
                                                    abort_id.clone(),
                                                    "中止合并？",
                                                    Action::AbortMerge {
                                                        repository: abort_repo.clone(),
                                                    },
                                                    cx,
                                                )
                                            }))
                                    })
                                    .child("中止合并"),
                            ),
                    ),
            );
        }

        // Commit box card (inline commit message + full-width primary action button)
        let primary_disabled = primary.disabled;
        let primary_label = primary.label(busy);
        let primary_icon = primary.icon();
        let alt_unstaged = primary.alternative_unstaged().filter(|_| !busy);
        let primary_click_id = id.to_owned();
        let primary_fg = if primary_disabled {
            t.text_disabled
        } else {
            t.primary_action_contrast
        };
        let primary_bg = if primary_disabled {
            t.surface
        } else {
            t.primary_action
        };
        let primary_border = if primary_disabled {
            t.subtle
        } else {
            t.primary_action
        };

        let mut main_btn = div()
            .id(SharedString::from(format!("git-primary-action-{id}")))
            .role(Role::Button)
            .flex_1()
            .min_w_0()
            .h(px(size::CONTROL_MD))
            .px(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(5.))
            .bg(rgb(primary_bg))
            .border_1()
            .border_color(rgb(primary_border))
            .text_color(rgb(primary_fg))
            .typo(Type::BODY_SM)
            .font_weight(FontWeight::BOLD)
            .font_features(tabular_figures())
            .when(alt_unstaged.is_some(), |d| d.rounded_l(px(radius::SM + 1.)))
            .when(alt_unstaged.is_none(), |d| d.rounded(px(radius::SM + 1.)))
            .when(!primary_disabled, |d| {
                d.cursor_pointer()
                    .shadow(t.button_surface_shadow(true))
                    .active(|s| s.opacity(opacity::PRESSED))
                    .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                        v.last_pointer = point(e.position().x, e.position().y + px(6.));
                        v.git_primary(primary_click_id.clone(), cx);
                    }))
            });
        if let Some(icon_name) = primary_icon {
            main_btn = main_btn.child(icon(icon_name, size::ICON_XS, primary_fg));
        }
        main_btn = main_btn.child(div().min_w_0().truncate().child(primary_label));

        let mut action_row = div().w_full().flex().items_center().child(main_btn);
        if let Some(unstaged) = alt_unstaged {
            let alt_id = id.to_owned();
            action_row = action_row.child(
                div()
                    .id(SharedString::from(format!("git-primary-alt-{id}")))
                    .role(Role::Button)
                    .aria_label("更多提交操作")
                    .hover_tip(format!("暂存其余 {unstaged} 项更改"), t)
                    .w(px(30.))
                    .h(px(size::CONTROL_MD))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_r(px(radius::SM + 1.))
                    .bg(rgb(t.primary_action))
                    .border_y_1()
                    .border_r_1()
                    .border_l_1()
                    .border_color(rgb(t.primary_action))
                    .cursor_pointer()
                    .active(|s| s.opacity(opacity::PRESSED))
                    .child(icon("chevronDown", 11., t.primary_action_contrast))
                    .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                        v.last_pointer = point(e.position().x, e.position().y + px(6.));
                        v.primary_alternative_menu(alt_id.clone(), unstaged, cx);
                    })),
            );
        }

        let commit_box = div()
            .mx(px(space::MD))
            .mt(px(7.))
            .mb(px(5.))
            .p(px(7.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(5.))
            .rounded(px(radius::MD + 1.))
            .bg(rgb(t.raised))
            .border_1()
            .border_color(rgb(t.subtle))
            .when(primary.show_message, |d| {
                d.child(self.git_commit_input(id, cx))
            })
            .child(action_row);

        section = section.child(commit_box);

        // Changes list or clean state
        let row_count = state.changes.rows.len();
        if row_count == 0 {
            return section.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(space::SM))
                    .p(px(space::XL))
                    .typo(Type::BODY_SM)
                    .text_color(rgb(t.dim))
                    .child(icon("checkCircle", size::ICON_MD, t.accent))
                    .child("工作区干净"),
            );
        }

        let key = id.to_owned();
        let list = uniform_list(
            SharedString::from(format!("git-changes-list-{id}")),
            row_count,
            cx.processor(move |v, rows: Range<usize>, _, cx| {
                rows.map(|i| v.git_change_line(&key, i, cx)).collect()
            }),
        )
        .track_scroll(&state.changes_scroll)
        .flex_1()
        .min_h_0();

        let scroll_block = id.to_owned();
        let reduced = cx.reduce_motion();
        section.child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .on_scroll(cx.listener(move |v, _, _, cx| {
                    v.poke_scroll(
                        scroll_block.clone(),
                        crate::workbench::ScrollSlot::GitChanges,
                        cx,
                    )
                }))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .mx(px(space::MD))
                        .mb(px(7.))
                        .child(list),
                )
                .child(crate::ui::overlay_scrollbar(
                    format!("git-changes-{id}"),
                    crate::ui::ScrollMetrics::UniformList(state.changes_scroll.clone()),
                    state.changes_scroll_reveal,
                    t,
                    reduced,
                )),
        )
    }

    fn git_change_line(&self, id: &str, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let g = &self.env.tools[id].git;
        let s = g.snapshot.as_ref().unwrap();
        let font_px = self.env.settings.appearance.git_font_size.pixels() as f32;
        let row_h = (font_px + 17.).max(28.);
        let Some(&entry) = g.changes.rows.get(i) else {
            return div().h(px(row_h)).into_any_element();
        };

        match entry {
            ChangeRow::Header { group, count } => {
                let collapsed = g.changes.collapsed[group as usize];
                let toggle = id.to_owned();
                div()
                    .id(SharedString::from(format!("git-chg-hdr-{id}-{i}")))
                    .w_full()
                    .h(px(row_h))
                    .pt(px(if i == 0 { 0. } else { 4. }))
                    .child(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px(px(9.))
                            .bg(rgb(t.raised))
                            .border_1()
                            .border_color(rgb(t.subtle))
                            .rounded_t(px(radius::SM + 1.))
                            .when(collapsed, |d| d.rounded_b(px(radius::SM + 1.)))
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(space::XS))
                                    .typo(Type::LABEL)
                                    .text_color(rgb(t.muted))
                                    .child(group.label()),
                            )
                            .child(
                                div()
                                    .min_w(px(20.))
                                    .h(px(16.))
                                    .px(px(5.))
                                    .rounded(px(8.))
                                    .bg(rgb(t.surface))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .font_family(mono())
                                    .font_features(tabular_figures())
                                    .typo(Type::MICRO)
                                    .text_color(rgb(t.dim))
                                    .child(count.to_string()),
                            ),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(tool) = v.env.tools.get_mut(&toggle)
                            && let Some(s) = &tool.git.snapshot
                        {
                            tool.git.changes.collapsed[group as usize] = !collapsed;
                            tool.git.changes.rebuild(&s.changes);
                            cx.notify();
                        }
                    }))
                    .into_any_element()
            }
            ChangeRow::File { index, last } => {
                let c = &s.changes[index];
                let path = c.path.clone();
                let staged = c.staged;
                let conflict = c.conflict;
                let selected = g.changes.selected.contains(&index);
                let display = c
                    .original_path
                    .as_ref()
                    .map_or_else(|| path.clone(), |old| format!("{old} → {path}"));
                let (status_label, tone) = present_status(&c.status, conflict, false);
                let submodule_label = c.submodule.as_ref().map(|sub| {
                    let mut parts = Vec::new();
                    if sub.commit_changed {
                        parts.push("引用变化");
                    }
                    if sub.tracked_modified {
                        parts.push("内部修改");
                    }
                    if sub.untracked_content {
                        parts.push("内部未跟踪");
                    }
                    if parts.is_empty() {
                        "子模块".to_owned()
                    } else {
                        parts.join(" · ")
                    }
                });
                let status_text = submodule_label.unwrap_or_else(|| status_label.to_owned());
                let status_fg = status_color(tone, t);
                let file_icon = if conflict {
                    "mergeConflict"
                } else if c.submodule.is_some() {
                    "git"
                } else {
                    "file"
                };
                let file_icon_color = if conflict {
                    t.danger
                } else if selected {
                    t.selection_marker
                } else {
                    t.accent
                };

                let key = id.to_owned();
                let context = id.to_owned();
                let stage_id = id.to_owned();
                let stage_file = path.clone();
                let stage_repo = s.repository_path.clone();
                let resolve_id = id.to_owned();
                let resolve_file = path.clone();
                let can_stage = stageable(c);

                let action_btn = if conflict {
                    div()
                        .id(SharedString::from(format!("git-resolve-{id}-{i}")))
                        .role(Role::Button)
                        .h(px(22.))
                        .px(px(6.))
                        .rounded(px(radius::SM))
                        .flex()
                        .items_center()
                        .gap(px(3.))
                        .cursor_pointer()
                        .border_1()
                        .border_color(transparent_black())
                        .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                        .text_color(rgb(t.danger))
                        .typo(Type::MICRO)
                        .child(icon("mergeConflict", 11., t.danger))
                        .child("解决")
                        .on_click(cx.listener(move |v, _, _, cx| {
                            cx.stop_propagation();
                            v.resolve_menu(resolve_id.clone(), resolve_file.clone(), cx);
                        }))
                        .into_any_element()
                } else {
                    let action_icon = if staged { "clear" } else { "plus" };
                    let action_hint = if !can_stage {
                        "子仓库内部修改不会改变父仓库 gitlink"
                    } else if staged {
                        "取消暂存"
                    } else {
                        "暂存"
                    };
                    div()
                        .id(SharedString::from(format!("git-stage-{id}-{i}")))
                        .role(Role::Button)
                        .aria_label(action_hint)
                        .hover_tip(action_hint, t)
                        .size(px(23.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(radius::SM + 1.))
                        .border_1()
                        .border_color(transparent_black())
                        .when(!can_stage, |d| d.opacity(opacity::DISABLED))
                        .when(can_stage, |d| {
                            d.cursor_pointer()
                                .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                                .active(|s| s.opacity(opacity::PRESSED))
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    cx.stop_propagation();
                                    let repository = stage_repo.clone();
                                    let paths = vec![stage_file.clone()];
                                    v.git_operation(
                                        &stage_id,
                                        if staged {
                                            Action::Unstage { repository, paths }
                                        } else {
                                            Action::Stage { repository, paths }
                                        },
                                        cx,
                                    );
                                }))
                        })
                        .child(icon(action_icon, 11., t.muted))
                        .into_any_element()
                };

                let row_group = SharedString::from(format!("git-row-grp-{id}-{i}"));
                div()
                    .id(SharedString::from(format!("git-row-{id}-{i}")))
                    .group(row_group.clone())
                    .relative()
                    .overflow_hidden()
                    .role(Role::ListItem)
                    .aria_selected(selected)
                    .when(display.len() > 26, |d| d.hover_tip(display.clone(), t))
                    .w_full()
                    .h(px(row_h))
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .pl(px(10.))
                    .pr(px(5.))
                    .bg(if selected {
                        t.active_row_bg()
                    } else {
                        rgb(t.canvas).into()
                    })
                    .border_x_1()
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .when(last, |d| d.rounded_b(px(radius::SM + 1.)))
                    .cursor_pointer()
                    .hover(move |s| {
                        if selected {
                            s.bg(t.active_row_bg())
                        } else {
                            s.bg(t.row_hover_bg())
                        }
                    })
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(4.))
                            .bottom(px(4.))
                            .w(px(2.))
                            .rounded_r(px(2.))
                            .bg(if selected {
                                rgb(t.selection_marker).into()
                            } else {
                                transparent_black()
                            })
                            .when(!selected, |d| {
                                d.group_hover(row_group, move |s| s.bg(rgb(t.file_active_marker)))
                            }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.last_pointer = e.position;
                            v.change_menu(context.clone(), index, cx);
                        }),
                    )
                    .child(icon(file_icon, 13., file_icon_color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(mono())
                            .text_size(px((font_px - 1.0).max(10.0)))
                            .line_height(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if selected { t.text_strong } else { t.text }))
                            .child(display),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px((font_px - 1.5).max(9.5)))
                            .line_height(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(status_fg))
                            .child(status_text),
                    )
                    .child(action_btn)
                    .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                        let m = e.modifiers();
                        if let Some(tool) = v.env.tools.get_mut(&key)
                            && let Some(s) = &tool.git.snapshot
                        {
                            tool.git.changes.select(
                                &s.changes,
                                index,
                                m.shift,
                                m.platform || m.control,
                            );
                            cx.notify();
                        }
                        if m.shift || m.platform || m.control {
                            return;
                        }
                        v.git_diff(&key, path.clone(), staged, conflict, None, cx);
                    }))
                    .into_any_element()
            }
        }
    }

    fn git_graph_section(&self, id: &str, s: &Snapshot, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let state = &self.env.tools[id].git;
        let collapsed = state.sections.graph_collapsed;
        let toggle_id = id.to_owned();
        let header = self.git_section_header(
            header::SectionHeader {
                id: format!("git-sec-graph-{id}").into(),
                title: "图表".into(),
                meta: None,
                collapsed,
                top_border: true,
                actions: Vec::new(),
            },
            move |v, _, _, cx| {
                if let Some(tool) = v.env.tools.get_mut(&toggle_id) {
                    tool.git.sections.toggle_graph();
                    cx.notify();
                }
            },
            cx,
        );

        let mut section = div().flex().flex_col().min_w_0();
        if collapsed {
            return section
                .flex_shrink_0()
                .when(state.sections.changes_collapsed, |d| d.mt_auto())
                .child(header);
        }
        section = section.flex_1().min_h_0().child(header);

        let rows = std::rc::Rc::new(build_graph_list(state, s));
        if rows.is_empty() {
            return section.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(space::SM))
                    .p(px(space::XL))
                    .typo(Type::BODY_SM)
                    .text_color(rgb(t.dim))
                    .child(icon("git", size::ICON_MD, t.dim))
                    .child("提交后将在这里显示分支图"),
            );
        }

        if state.graph_list.item_count() != rows.len() {
            state.graph_list.reset(rows.len());
        }
        let list_state = state.graph_list.clone();
        let graph_metrics = crate::ui::ScrollMetrics::List(state.graph_list.clone());
        let entity = cx.entity();
        let key = id.to_owned();
        let scroll = gpui::list(list_state, move |i, _, cx| {
            let row = rows.get(i).copied();
            entity.update(cx, |v, cx| v.git_graph_line(&key, row, i, cx))
        })
        .flex_1()
        .min_h_0();

        let scroll_block = id.to_owned();
        let reduced = cx.reduce_motion();
        section.child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .on_scroll(cx.listener(move |v, _, _, cx| {
                    v.poke_scroll(
                        scroll_block.clone(),
                        crate::workbench::ScrollSlot::GitGraph,
                        cx,
                    )
                }))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .mx(px(space::MD))
                        .my(px(4.))
                        .child(scroll),
                )
                .child(crate::ui::overlay_scrollbar(
                    format!("git-graph-{id}"),
                    graph_metrics,
                    state.graph_scroll_reveal,
                    t,
                    reduced,
                )),
        )
    }

    fn git_graph_line(
        &self,
        id: &str,
        entry: Option<GraphListRow>,
        i: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let g = &self.env.tools[id].git;
        let s = g.snapshot.as_ref().unwrap();
        let font_px = self.env.settings.appearance.git_font_size.pixels() as f32;
        let commit_h = (font_px * 2.5 + 18.).max(46.);
        let file_h = (font_px + 13.).max(24.);
        let Some(entry) = entry else {
            return div().h(px(commit_h)).flex_shrink_0().into_any_element();
        };

        let lane_step = 11.0_f32;
        let lane_colors = t.git_graph_lanes;
        let surface_bg = t.surface;

        match entry {
            GraphListRow::Commit(commit_idx) => {
                let Some(commit) = s.commits.get(commit_idx) else {
                    return div().h(px(commit_h)).flex_shrink_0().into_any_element();
                };
                let oid = commit.oid.clone();
                let expanded = g.history.as_ref().is_some_and(|(o, _)| o == &oid)
                    || g.history_loading.as_deref() == Some(oid.as_str());
                let graph_row = g.graph.get(commit_idx).cloned();
                let lanes_width = graph_row.as_ref().map_or(18., |r| {
                    (r.lane_count.min(6) as f32 * lane_step + 10.).max(18.)
                });
                let graph_canvas = canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let Some(r) = &graph_row else {
                            return;
                        };
                        let top = f32::from(bounds.origin.y);
                        let mid_y = top + f32::from(bounds.size.height) * 0.5;
                        let bot = top + f32::from(bounds.size.height);
                        let lane_x = |lane: usize| {
                            f32::from(bounds.origin.x) + 7. + (lane.min(5) as f32) * lane_step
                        };
                        if r.incoming {
                            let x = lane_x(r.current_lane);
                            let col = lane_colors[r.current_color % lane_colors.len()];
                            let mut path = PathBuilder::stroke(px(1.5));
                            path.move_to(point(px(x), px(top)));
                            path.line_to(point(px(x), px(mid_y)));
                            if let Ok(built) = path.build() {
                                window.paint_path(built, rgb(col));
                            }
                        }
                        for seg in &r.segments {
                            let x1 = lane_x(seg.from);
                            let x2 = lane_x(seg.to);
                            let col = lane_colors[seg.color % lane_colors.len()];
                            let mut path = PathBuilder::stroke(px(1.5));
                            match seg.kind {
                                SegmentKind::Through => {
                                    path.move_to(point(px(x1), px(top)));
                                    path.line_to(point(px(x2), px(bot)));
                                }
                                SegmentKind::Parent => {
                                    path.move_to(point(px(x1), px(mid_y)));
                                    path.line_to(point(px(x2), px(bot)));
                                }
                            }
                            if let Ok(built) = path.build() {
                                window.paint_path(built, rgb(col));
                            }
                        }
                        let cx_pos = lane_x(r.current_lane);
                        let node_col = lane_colors[r.current_color % lane_colors.len()];
                        let outer = gpui::Bounds::new(
                            point(px(cx_pos - 4.0), px(mid_y - 4.0)),
                            gpui_size(px(8.), px(8.)),
                        );
                        window.paint_quad(
                            fill(outer, rgb(surface_bg))
                                .corner_radii(gpui::Corners::all(px(4.)))
                                .border_widths(gpui::Edges::all(px(2.)))
                                .border_color(rgb(node_col)),
                        );
                    },
                )
                .w(px(lanes_width))
                .h_full()
                .flex_shrink_0();

                let mut summary = div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .min_w_0()
                    .child(icon(
                        if expanded { "chevronDown" } else { "forward" },
                        9.,
                        if expanded { t.selection_marker } else { t.dim },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px((font_px - 0.5).max(10.0)))
                            .line_height(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(if expanded { t.selection_marker } else { t.text }))
                            .child(commit.subject.clone()),
                    );

                for deco in commit.decorations.iter().take(2) {
                    let is_head = deco.starts_with("HEAD -> ");
                    let is_tag = deco.starts_with("tag: ");
                    let is_remote = deco.contains("origin/");
                    let (fg, bg, border, deco_icon) = if is_head {
                        (t.signature_contrast, t.signature, t.signature, "git")
                    } else if is_tag {
                        (t.warning, t.warning_bg, t.warning, "git")
                    } else if is_remote {
                        (t.accent, t.accent_bg, t.accent, "network")
                    } else {
                        (t.accent, t.accent_bg, t.subtle, "git")
                    };
                    summary = summary.child(
                        div()
                            .flex_shrink_0()
                            .max_w(px(110.))
                            .h(px(16.))
                            .px(px(5.))
                            .rounded(px(8.))
                            .bg(rgb(bg))
                            .border_1()
                            .border_color(rgb(border))
                            .flex()
                            .items_center()
                            .gap(px(3.))
                            .text_color(rgb(fg))
                            .typo(Type::MICRO)
                            .child(icon(deco_icon, 9., fg))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(format_decoration(deco).to_owned()),
                            ),
                    );
                }

                let rel_time = format_relative_time(commit.timestamp);
                let short_oid: String = oid.chars().take(7).collect();
                let meta_text = if rel_time.is_empty() {
                    format!("{} · {}", commit.author, short_oid)
                } else {
                    format!("{} · {} · {}", commit.author, rel_time, short_oid)
                };

                let key = id.to_owned();
                let context = id.to_owned();
                let item = commit.clone();
                let tooltip_commit = commit.clone();
                let tooltip_file_count = g
                    .history
                    .as_ref()
                    .filter(|(o, _)| o == &oid)
                    .map(|(_, files)| files.len());
                let group_name = SharedString::from(format!("git-commit-grp-{id}-{i}"));
                div()
                    .id(SharedString::from(format!("git-commit-{id}-{i}")))
                    .group(group_name.clone())
                    .w_full()
                    .h(px(commit_h))
                    .flex_shrink_0()
                    .flex()
                    .items_stretch()
                    .cursor_pointer()
                    .tooltip(commit_tooltip(tooltip_commit, tooltip_file_count, t))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.last_pointer = e.position;
                            v.commit_context(context.clone(), item.clone(), cx);
                        }),
                    )
                    .child(graph_canvas)
                    .child(
                        div().flex_1().min_w_0().h_full().py(px(2.)).child(
                            div()
                                .size_full()
                                .overflow_hidden()
                                .px(px(space::MD))
                                .py(px(4.))
                                .flex()
                                .flex_col()
                                .justify_center()
                                .gap(px(2.))
                                .rounded(px(radius::MD))
                                .bg(rgb(if expanded {
                                    t.selection_surface
                                } else {
                                    t.raised
                                }))
                                .border_1()
                                .border_color(rgb(if expanded {
                                    t.selection_marker
                                } else {
                                    t.subtle
                                }))
                                .group_hover(group_name, move |s| {
                                    if expanded {
                                        s.bg(rgb(t.selection_surface))
                                            .border_color(rgb(t.selection_marker))
                                    } else {
                                        s.bg(rgb(t.file_active_surface))
                                            .border_color(rgb(t.file_active_marker))
                                    }
                                })
                                .child(summary)
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .typo(Type::CAPTION)
                                        .text_color(rgb(if expanded { t.muted } else { t.dim }))
                                        .child(meta_text),
                                ),
                        ),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.toggle_commit_files(&key, oid.clone(), cx);
                    }))
                    .into_any_element()
            }
            GraphListRow::Loading(commit_idx) | GraphListRow::EmptyFiles(commit_idx) => {
                let is_loading = matches!(entry, GraphListRow::Loading(_));
                let cont = self.graph_continuation_canvas(g.graph.get(commit_idx), lane_colors);
                div()
                    .w_full()
                    .h(px(file_h))
                    .flex_shrink_0()
                    .flex()
                    .items_stretch()
                    .child(cont)
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .px(px(space::MD))
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.dim))
                            .child(if is_loading {
                                "正在读取提交文件…"
                            } else {
                                "该提交没有可显示的文件变更"
                            }),
                    )
                    .into_any_element()
            }
            GraphListRow::File {
                commit_idx,
                file_idx,
            } => {
                let Some((oid, files)) = &g.history else {
                    return div().h(px(file_h)).flex_shrink_0().into_any_element();
                };
                let Some(file) = files.get(file_idx) else {
                    return div().h(px(file_h)).flex_shrink_0().into_any_element();
                };
                let cont = self.graph_continuation_canvas(g.graph.get(commit_idx), lane_colors);
                let (name, dir) = split_file_path(&file.path);
                let (status_label, tone) = present_status(&file.status, false, true);
                let status_fg = status_color(tone, t);
                let key = id.to_owned();
                let path = file.path.clone();
                let rev = oid.clone();

                let file_group = SharedString::from(format!("git-cfile-grp-{id}-{i}"));
                div()
                    .id(SharedString::from(format!("git-cfile-{id}-{i}")))
                    .group(file_group.clone())
                    .when(file.path.len() > 26, |d| d.hover_tip(file.path.clone(), t))
                    .w_full()
                    .h(px(file_h))
                    .flex_shrink_0()
                    .flex()
                    .items_stretch()
                    .cursor_pointer()
                    .child(cont)
                    .child(
                        div().flex_1().min_w_0().h_full().py(px(1.)).child(
                            div()
                                .size_full()
                                .px(px(7.))
                                .rounded(px(radius::SM))
                                .border_1()
                                .border_color(transparent_black())
                                .flex()
                                .items_center()
                                .gap(px(space::SM))
                                .group_hover(file_group, move |s| {
                                    s.bg(rgb(t.file_active_surface)).border_color(rgb(t.border))
                                })
                                .child(icon(
                                    if tone == StatusTone::Conflict {
                                        "mergeConflict"
                                    } else {
                                        "file"
                                    },
                                    size::ICON_XS,
                                    t.accent,
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .items_baseline()
                                        .gap(px(5.))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .font_family(mono())
                                                .typo(Type::BODY_SM)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(t.text))
                                                .child(name.to_owned()),
                                        )
                                        .when(!dir.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .font_family(mono())
                                                    .typo(Type::CAPTION)
                                                    .text_color(rgb(t.dim))
                                                    .child(dir.to_owned()),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .typo(Type::CAPTION)
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(status_fg))
                                        .child(status_label),
                                ),
                        ),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.git_diff(&key, path.clone(), false, false, Some(rev.clone()), cx);
                    }))
                    .into_any_element()
            }
        }
    }

    fn graph_continuation_canvas(
        &self,
        graph_row: Option<&graph::GraphRow>,
        lane_colors: [u32; 6],
    ) -> AnyElement {
        let lane_step = 11.0_f32;
        let lanes_width = graph_row.map_or(18., |r| {
            (r.lane_count.min(6) as f32 * lane_step + 10.).max(18.)
        });
        let continuing = graph_row
            .map(|r| r.continuing_lanes.clone())
            .unwrap_or_default();
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let top = f32::from(bounds.origin.y);
                let bot = top + f32::from(bounds.size.height);
                for &(lane, color) in &continuing {
                    let x = f32::from(bounds.origin.x) + 7. + (lane.min(5) as f32) * lane_step;
                    let col = lane_colors[color % lane_colors.len()];
                    let mut path = PathBuilder::stroke(px(1.5));
                    path.move_to(point(px(x), px(top)));
                    path.line_to(point(px(x), px(bot)));
                    if let Ok(built) = path.build() {
                        window.paint_path(built, rgb(col));
                    }
                }
            },
        )
        .w(px(lanes_width))
        .h_full()
        .flex_shrink_0()
        .into_any_element()
    }
}
