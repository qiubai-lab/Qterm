use super::*;
use crate::ui::{icon, tool};
use gpui::relative;
use gpui::{
    AnyElement, Context, IntoElement, SharedString, div, prelude::*, px, rgb, rgba, uniform_list,
};
use qterm_runtime::tools::git::Kind;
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
        let commit = id.to_owned();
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
                        tool(format!("change-repo-{id}"), "files", "", t, false)
                            .flex_1()
                            .justify_start()
                            .min_w_0()
                            .child(div().min_w_0().truncate().child(s.repository_name.clone()))
                            .on_click(
                                cx.listener(move |v, _, _, cx| v.repository_menu(key.clone(), cx)),
                            ),
                    )
                    .child(
                        div()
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
                    .child(
                        tool(format!("commit-{id}"), "check", "提交", t, true).on_click(
                            cx.listener(move |v, _, _, cx| v.commit_menu(commit.clone(), cx)),
                        ),
                    )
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
            Tab::Changes => s.changes.len(),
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
        if count == 0 {
            return view
                .child(div().p_4().text_color(rgb(t.muted)).child(match state.tab {
                    Tab::Changes => "工作区干净",
                    Tab::History => "没有提交记录",
                    Tab::Branches => "没有分支",
                }))
                .into_any_element();
        }
        let key = id.to_owned();
        let list = uniform_list(
            SharedString::from(format!("git-list-{id}-{}", state.tab as u8)),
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
                let Some(c) = s.changes.get(i) else {
                    return row.into_any_element();
                };
                let path = c.path.clone();
                let staged = c.staged;
                let conflict = c.conflict;
                let stage = id.to_owned();
                let file = path.clone();
                let repo = s.repository_path.clone();
                let discard = id.to_owned();
                let discard_file = path.clone();
                row.child(
                    div()
                        .min_w(px(21.))
                        .text_color(rgb(if conflict {
                            t.danger
                        } else if staged {
                            t.accent
                        } else {
                            t.ansi[3]
                        }))
                        .child(c.status.clone()),
                )
                .child(label().child(path.clone()))
                .when(!conflict && !staged, |d| {
                    d.child(
                        tool(format!("git-trash-{id}-{i}"), "trash", "", t, false).on_click(
                            cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.discard_git(discard.clone(), discard_file.clone(), cx)
                            }),
                        ),
                    )
                })
                .when(!conflict, |d| {
                    d.child(
                        tool(
                            format!("stage-{id}-{i}"),
                            if staged { "back" } else { "plus" },
                            if staged { "取消暂存" } else { "暂存" },
                            t,
                            staged,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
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
                        })),
                    )
                })
                .on_click(cx.listener(move |v, _, _, cx| {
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
                    row.child(item.status.clone())
                        .child(label().child(path.clone()))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.git_diff(&key, path.clone(), false, false, Some(oid.clone()), cx)
                        }))
                } else {
                    let Some(commit) = s.commits.get(i) else {
                        return row.into_any_element();
                    };
                    let oid = commit.oid.clone();
                    row.child(
                        div()
                            .text_color(rgb(t.accent))
                            .child(oid.chars().take(7).collect::<String>()),
                    )
                    .child(label().child(commit.subject.clone()))
                    .child(
                        div()
                            .max_w(relative(0.25))
                            .truncate()
                            .text_color(rgb(t.muted))
                            .child(commit.author.clone()),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.commit_files(&key, oid.clone(), cx)))
                }
            }
            Tab::Branches => {
                let Some(branch) = s.branches.get(i).cloned() else {
                    return row.into_any_element();
                };
                row.child(icon(
                    if branch.current { "check" } else { "git" },
                    14.,
                    if branch.current { t.accent } else { t.muted },
                ))
                .child(label().child(branch.name.clone()))
                .child(
                    div()
                        .max_w(relative(0.4))
                        .truncate()
                        .text_color(rgb(t.muted))
                        .child(branch.upstream.clone().unwrap_or_default()),
                )
                .on_click(
                    cx.listener(move |v, _, _, cx| v.branch_menu(key.clone(), branch.clone(), cx)),
                )
            }
        }
        .into_any_element()
    }

    fn git_preview(&self, id: &str, p: &Preview, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let key = id.to_owned();
        let diff = p.diff.clone();
        let count = diff.lines.len();
        let row_height = px(self.env.settings.appearance.git_font_size.pixels() as f32 + 10.);
        let mut head = div()
            .flex()
            .items_center()
            .gap_2()
            .px_1()
            .h(px(33.))
            .flex_shrink_0()
            .border_y_1()
            .border_color(rgb(t.border))
            .child(
                tool(format!("git-return-{id}"), "back", "", t, false).on_click(cx.listener(
                    move |v, _, _, cx| {
                        if let Some(t) = v.env.tools.get_mut(&key) {
                            t.git.preview = None;
                            cx.notify()
                        }
                    },
                )),
            )
            .child(div().flex_1().min_w_0().truncate().child(p.path.clone()))
            .child(
                div()
                    .text_color(rgb(t.accent))
                    .child(format!("+{}", diff.added)),
            )
            .child(
                div()
                    .text_color(rgb(t.danger))
                    .child(format!("−{}", diff.removed)),
            );
        if p.conflict {
            let key = id.to_owned();
            let path = p.path.clone();
            head = head.child(
                tool(
                    format!("resolve-{id}"),
                    "mergeConflict",
                    "解决冲突",
                    t,
                    true,
                )
                .on_click(
                    cx.listener(move |v, _, _, cx| v.resolve_menu(key.clone(), path.clone(), cx)),
                ),
            );
        }
        let list = uniform_list(
            SharedString::from(format!("git-diff-{id}")),
            count,
            move |rows, _, _| {
                rows.map(|i| {
                    let line = &diff.lines[i];
                    let (prefix, color) = match line.kind {
                        Kind::Context => (" ", t.foreground),
                        Kind::Insert => ("+", t.ansi[2]),
                        Kind::Delete => ("-", t.ansi[1]),
                        Kind::Info => ("·", t.muted),
                    };
                    div()
                        .w_full()
                        .h(row_height)
                        .flex()
                        .items_center()
                        .gap_2()
                        .font_family(crate::theme::mono())
                        .bg(rgb(t.canvas))
                        .text_color(rgb(color))
                        .when(matches!(line.kind, Kind::Insert | Kind::Delete), |d| {
                            d.bg(rgba(color << 8 | 22))
                        })
                        .child(
                            div()
                                .w(px(42.))
                                .flex_shrink_0()
                                .text_right()
                                .text_color(rgb(t.dim))
                                .child(line.number.to_string()),
                        )
                        .child(prefix)
                        .child(
                            div()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .child(line.text.clone()),
                        )
                })
                .collect()
            },
        )
        .flex_1()
        .min_h_0();
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .flex_1()
            .child(head)
            .child(list)
            .into_any_element()
    }
}
