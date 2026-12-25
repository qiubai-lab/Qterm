use super::{graph::SegmentKind, *};
use crate::ui::tip;
use crate::{
    theme::mono,
    ui::{badge, icon, tool, tool_with_hint},
};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, PathBuilder, Role, SharedString, canvas, div,
    fill, point, prelude::*, px, relative, rgb, size, uniform_list,
};
use gpui::{ClickEvent, MouseButton, MouseDownEvent};
use std::ops::Range;

impl Workbench {
    pub(crate) fn git_view(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let state = &self.env.tools[id].git;
        let key = id.to_owned();
        let Some(s) = state.snapshot.as_ref() else {
            return div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(
                    tool(format!("choose-{id}"), "files", "打开仓库", t, true).on_click(
                        cx.listener(move |v, _, _, cx| v.repository_menu(key.clone(), cx)),
                    ),
                )
                .into_any_element();
        };
        let menu = id.to_owned();
        let branch_id = id.to_owned();
        let quick = id.to_owned();
        let primary = Primary::derive(s);
        let (primary_icon, primary_label) = primary.label();
        let busy = self.env.tools[id].running.is_some();
        let mut view = div()
            .flex()
            .flex_col()
            .min_h_0()
            .flex_1()
            .text_size(px(
                self.env.settings.appearance.git_font_size.pixels() as f32
            ))
            .child(
                div()
                    .h(px(33.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .px_1()
                    .gap_1()
                    .child(
                        tool_with_hint(
                            format!("change-repo-{id}"),
                            "files",
                            "",
                            t,
                            false,
                            s.repository_path.clone(),
                        )
                        .flex_shrink(1.)
                        .flex_1()
                        .justify_start()
                        .min_w_0()
                        .child(div().min_w_0().truncate().child(s.repository_name.clone()))
                        .on_click(
                            cx.listener(move |v, _, _, cx| v.repository_history(key.clone(), cx)),
                        ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("git-branch-picker-{id}")))
                            .cursor_pointer()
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
                            .max_w(relative(0.40))
                            .truncate()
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
                            tool(
                                format!("git-primary-{id}"),
                                primary_icon,
                                primary_label,
                                t,
                                true,
                            )
                            .on_click(
                                cx.listener(move |v, _, _, cx| v.git_primary(quick.clone(), cx)),
                            ),
                        )
                    })
                    .child(
                        tool(format!("git-menu-{id}"), "more", "", t, false).on_click(
                            cx.listener(move |v, _, _, cx| v.git_main_menu(menu.clone(), cx)),
                        ),
                    ),
            );
        if let Some(p) = &state.preview {
            return view.child(self.git_preview(id, p, cx)).into_any_element();
        }
        let mut tabs = div()
            .flex()
            .items_center()
            .gap_1()
            .px_1()
            .py_1()
            .flex_shrink_0()
            .border_y_1()
            .border_color(rgb(t.border));
        for (tab, name, label) in [
            (Tab::Changes, "file", format!("更改 {}", s.changes.len())),
            (Tab::History, "history", "历史".into()),
            (Tab::Branches, "git", "分支".into()),
        ] {
            let key = id.to_owned();
            tabs = tabs.child(
                tool(format!("git-{name}-{id}"), name, label, t, state.tab == tab).on_click(
                    cx.listener(move |v, _, _, cx| {
                        if let Some(t) = v.env.tools.get_mut(&key) {
                            t.git.tab = tab;
                            t.git.history = None;
                            cx.notify();
                        }
                    }),
                ),
            );
        }
        view = view.child(tabs);
        let count = match state.tab {
            Tab::Changes => state.changes.rows.len(),
            Tab::History => state
                .history
                .as_ref()
                .map_or(s.commits.len(), |(_, files)| files.len()),
            Tab::Branches => s.branches.len(),
        };
        if let Some((oid, _)) = &state.history {
            let repo = s.repository_path.clone();
            let revision = oid.clone();
            let key = id.to_owned();
            let back = id.to_owned();
            view = view.child(
                div()
                    .flex()
                    .items_center()
                    .px_1()
                    .gap_1()
                    .child(
                        tool(
                            format!("back-commit-{id}"),
                            "back",
                            oid.chars().take(10).collect::<String>(),
                            t,
                            false,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if let Some(t) = v.env.tools.get_mut(&back) {
                                t.git.history = None;
                                cx.notify()
                            }
                        })),
                    )
                    .child(
                        tool(format!("branch-commit-{id}"), "plus", "创建分支", t, false).on_click(
                            cx.listener(move |v, _, _, cx| {
                                v.branch_name(
                                    key.clone(),
                                    repo.clone(),
                                    None,
                                    Some(revision.clone()),
                                    cx,
                                )
                            }),
                        ),
                    ),
            );
        }
        if state.tab == Tab::Changes && s.merge_in_progress {
            let key = id.to_owned();
            let repository = s.repository_path.clone();
            view = view.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .text_color(rgb(t.warning))
                    .child(div().flex_1().truncate().child("正在合并"))
                    .child(
                        tool(format!("abort-merge-{id}"), "close", "中止合并", t, false).on_click(
                            cx.listener(move |v, _, _, cx| {
                                v.confirm_git(
                                    key.clone(),
                                    "中止合并？",
                                    Action::AbortMerge {
                                        repository: repository.clone(),
                                    },
                                    cx,
                                )
                            }),
                        ),
                    ),
            );
        }
        if count == 0 {
            return view
                .child(div().p_4().text_color(rgb(t.muted)).child(match state.tab {
                    Tab::Changes => match primary {
                        Primary::Idle(message) => message,
                        _ => "工作区干净",
                    },
                    Tab::History => "没有提交记录",
                    Tab::Branches => "没有分支",
                }))
                .into_any_element();
        }
        let key = id.to_owned();
        let list = uniform_list(
            SharedString::from(format!(
                "git-list-{id}-{}-{}",
                state.tab as u8,
                state.history.is_some()
            )),
            count,
            cx.processor(move |v, rows: Range<usize>, _, cx| {
                rows.map(|i| v.git_line(&key, i, cx)).collect()
            }),
        )
        .flex_1()
        .min_h_0();
        view.child(list).into_any_element()
    }
    fn git_line(&self, id: &str, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let key = id.to_owned();
        let g = &self.env.tools[id].git;
        let s = g.snapshot.as_ref().unwrap();
        let row = div()
            .id(SharedString::from(format!("git-row-{id}-{i}")))
            .w_full()
            .flex()
            .items_center()
            .h(px(31.))
            .pl_2()
            .pr_1()
            .gap_2()
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(t.hover)));
        let label = || div().flex_1().min_w_0().truncate();
        match g.tab {
            Tab::Changes => {
                let Some(&entry) = g.changes.rows.get(i) else {
                    return row.into_any_element();
                };
                let index = match entry {
                    ChangeRow::File(index) => index,
                    ChangeRow::Header(group, n) => {
                        let collapsed = g.changes.collapsed[group as usize];
                        let toggle = id.to_owned();
                        let repository = s.repository_path.clone();
                        let title = if group == Group::Index {
                            "全部取消暂存"
                        } else {
                            "全部暂存"
                        };
                        let can_stage = !s.changes.iter().any(|c| c.conflict)
                            && (group == Group::Index
                                || group == Group::Worktree
                                    && s.changes.iter().any(|c| !c.staged && stageable(c)));
                        return row
                            .bg(rgb(t.raised))
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(icon(
                                if collapsed { "forward" } else { "down" },
                                12.,
                                t.muted,
                            ))
                            .child(label().child(format!("{} · {n}", group.label())))
                            .when(can_stage, |d| {
                                d.child(
                                    tool(
                                        format!("git-group-{id}-{i}"),
                                        if group == Group::Index {
                                            "back"
                                        } else {
                                            "plus"
                                        },
                                        title,
                                        t,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |v, _, _, cx| {
                                            cx.stop_propagation();
                                            let repository = repository.clone();
                                            let action = if group == Group::Index {
                                                Action::UnstageAll { repository }
                                            } else {
                                                Action::StageAll { repository }
                                            };
                                            v.confirm_git(key.clone(), title, action, cx)
                                        },
                                    )),
                                )
                            })
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(t) = v.env.tools.get_mut(&toggle)
                                    && let Some(s) = &t.git.snapshot
                                {
                                    t.git.changes.collapsed[group as usize] = !collapsed;
                                    t.git.changes.rebuild(&s.changes);
                                    cx.notify();
                                }
                            }))
                            .into_any_element();
                    }
                };
                let c = &s.changes[index];
                let path = c.path.clone();
                let staged = c.staged;
                let conflict = c.conflict;
                let selected = g.changes.selected.contains(&index);
                let stage = id.to_owned();
                let file = path.clone();
                let repo = s.repository_path.clone();
                let discard = id.to_owned();
                let discard_file = path.clone();
                let context = id.to_owned();
                let display = c
                    .original_path
                    .as_ref()
                    .map_or_else(|| path.clone(), |old| format!("{old} → {path}"));
                let row_bg = if selected {
                    t.file_selection_surface
                } else {
                    t.surface
                };
                let hover_bg = if selected {
                    t.file_selection_surface
                } else {
                    t.file_active_surface
                };
                let row_border = if selected {
                    t.file_selection_marker
                } else {
                    t.surface
                };
                div()
                    .id(SharedString::from(format!("git-row-{id}-{i}")))
                    .role(Role::ListItem)
                    .tooltip(tip(display.clone(), t))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.last_pointer = e.position;
                            v.change_menu(context.clone(), index, cx);
                        }),
                    )
                    .aria_selected(selected)
                    .w_full()
                    .h(px(31.))
                    .px(px(4.))
                    .py(px(1.))
                    .child(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .pl_2()
                            .pr_1()
                            .gap_2()
                            .rounded(px(4.))
                            .cursor_pointer()
                            .bg(rgb(row_bg))
                            .border_1()
                            .border_color(rgb(row_border))
                            .text_color(rgb(if selected {
                                t.file_selection_fg
                            } else {
                                t.text
                            }))
                            .hover(move |s| s.bg(rgb(hover_bg)))
                            .child(
                                div()
                                    .min_w(px(21.))
                                    .font_family(mono())
                                    .text_color(rgb(if conflict {
                                        t.danger
                                    } else if staged {
                                        t.accent
                                    } else {
                                        t.warning
                                    }))
                                    .child(c.status.clone()),
                            )
                            .child(label().child(display))
                            .when(c.submodule.is_some(), |d| {
                                d.child(badge("子模块", t.muted, t.raised, t.subtle))
                            })
                            .when(conflict, |d| {
                                d.child(badge("冲突", t.danger, t.danger_bg, t.danger))
                            })
                            .when(!conflict && !staged && c.submodule.is_none(), |d| {
                                d.child(
                                    tool(format!("git-trash-{id}-{i}"), "trash", "", t, false)
                                        .on_click(cx.listener(move |v, _, _, cx| {
                                            cx.stop_propagation();
                                            v.discard_git(discard.clone(), discard_file.clone(), cx)
                                        })),
                                )
                            })
                            .when(stageable(c), |d| {
                                d.child(
                                    tool(
                                        format!("stage-{id}-{i}"),
                                        if staged { "back" } else { "plus" },
                                        if staged { "取消暂存" } else { "暂存" },
                                        t,
                                        staged,
                                    )
                                    .on_click(cx.listener(
                                        move |v, _, _, cx| {
                                            cx.stop_propagation();
                                            let repository = repo.clone();
                                            let paths = vec![file.clone()];
                                            v.git_operation(
                                                &stage,
                                                if staged {
                                                    Action::Unstage { repository, paths }
                                                } else {
                                                    Action::Stage { repository, paths }
                                                },
                                                cx,
                                            )
                                        },
                                    )),
                                )
                            }),
                    )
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
                        v.git_diff(&key, path.clone(), staged, conflict, None, cx)
                    }))
            }
            Tab::History => {
                if let Some((oid, files)) = &g.history {
                    let Some(item) = files.get(i) else {
                        return row.into_any_element();
                    };
                    let path = item.path.clone();
                    let oid = oid.clone();
                    row.child(
                        div()
                            .min_w(px(21.))
                            .font_family(mono())
                            .text_color(rgb(t.accent))
                            .child(item.status.clone()),
                    )
                    .child(label().child(path.clone()))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.git_diff(&key, path.clone(), false, false, Some(oid.clone()), cx)
                    }))
                } else {
                    let Some(commit) = s.commits.get(i) else {
                        return row.into_any_element();
                    };
                    let oid = commit.oid.clone();
                    let graph_row = g.graph.get(i).cloned();
                    let lane_step = 11.0_f32;
                    let lanes_width = graph_row.as_ref().map_or(16., |r| {
                        (r.lane_count.min(6) as f32 * lane_step + 8.).max(16.)
                    });
                    let lane_colors = t.git_graph_lanes;
                    let surface_bg = t.surface;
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
                                f32::from(bounds.origin.x) + 6. + (lane.min(5) as f32) * lane_step
                            };
                            if r.incoming {
                                let x = lane_x(r.current_lane);
                                let col = lane_colors[r.current_color % lane_colors.len()];
                                let mut path = PathBuilder::stroke(px(1.6));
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
                                let mut path = PathBuilder::stroke(px(1.6));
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
                                point(px(cx_pos - 3.5), px(mid_y - 3.5)),
                                size(px(7.), px(7.)),
                            );
                            window.paint_quad(
                                fill(outer, rgb(node_col))
                                    .corner_radii(gpui::Corners::all(px(3.5)))
                                    .border_widths(gpui::Edges::all(px(1.)))
                                    .border_color(rgb(surface_bg)),
                            );
                        },
                    )
                    .w(px(lanes_width))
                    .h_full()
                    .flex_shrink_0();

                    let context = id.to_owned();
                    let item = commit.clone();
                    let mut line = row
                        .tooltip(tip(
                            format!("{} · {} · {}", commit.subject, commit.author, commit.oid),
                            t,
                        ))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                                v.last_pointer = e.position;
                                v.commit_context(context.clone(), item.clone(), cx);
                            }),
                        )
                        .child(graph_canvas)
                        .child(
                            div()
                                .font_family(mono())
                                .text_color(rgb(t.accent))
                                .flex_shrink_0()
                                .child(oid.chars().take(7).collect::<String>()),
                        );
                    if let Some(tag) = commit.decorations.first() {
                        line = line.child(badge(
                            tag.clone(),
                            t.signature_contrast,
                            t.signature,
                            t.signature,
                        ));
                    }
                    line.child(label().child(commit.subject.clone()))
                        .child(
                            div()
                                .max_w(relative(0.22))
                                .truncate()
                                .text_color(rgb(t.muted))
                                .child(commit.author.clone()),
                        )
                        .on_click(
                            cx.listener(move |v, _, _, cx| v.commit_files(&key, oid.clone(), cx)),
                        )
                }
            }
            Tab::Branches => {
                let Some(branch) = s.branches.get(i).cloned() else {
                    return row.into_any_element();
                };
                let context = id.to_owned();
                let item = branch.clone();
                row.tooltip(tip(branch.ref_name.clone(), t))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.last_pointer = e.position;
                            v.branch_menu(context.clone(), item.clone(), cx);
                        }),
                    )
                    .child(icon(
                        if branch.current { "check" } else { "git" },
                        14.,
                        if branch.current { t.accent } else { t.muted },
                    ))
                    .child(label().child(branch.name.clone()))
                    .child(badge(
                        if matches!(branch.kind, qterm_protocol::git::GitBranchKindDto::Local) {
                            "本地"
                        } else {
                            "远程"
                        },
                        t.muted,
                        t.raised,
                        t.subtle,
                    ))
                    .child(
                        div()
                            .max_w(relative(0.4))
                            .truncate()
                            .text_color(rgb(t.muted))
                            .child(branch.upstream.clone().unwrap_or_default()),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.branch_menu(key.clone(), branch.clone(), cx)
                    }))
            }
        }
        .into_any_element()
    }
}
