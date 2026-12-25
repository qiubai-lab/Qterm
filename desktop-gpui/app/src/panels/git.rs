mod changes;
mod discard;
mod graph;
mod header;
use changes::{ChangeRow, Changes, Group, Primary, stageable};
mod menus;
mod preview;
mod view;
use super::{Environment, Workbench, binding, model};
use crate::dialogs::Dialog;
use gpui::Context;
use qterm_client::Scope;
use qterm_core::domain::workspace::{GitTarget, LayoutNode, RecentGitRepository as Recent};
use qterm_protocol::git::{
    GitCommitFileDto, GitConflictResolutionDto as Resolution, GitSnapshotDto as Snapshot,
    RemoteGitActionDto as Action,
};
use qterm_runtime::tools::git::Diff;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Tab {
    #[default]
    Changes,
    History,
    Branches,
}
struct Watch {
    id: Uuid,
    stop: Scope,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.cancel()
    }
}
struct Preview {
    path: String,
    diff: Arc<Diff>,
    conflict: bool,
    staged: bool,
    revision: Option<String>,
    numbers: Arc<Vec<(usize, usize)>>,
    widest: Option<usize>,
}
#[derive(Default)]
pub struct Git {
    pub(crate) snapshot: Option<Arc<Snapshot>>,
    pub(crate) graph: Arc<Vec<graph::GraphRow>>,
    changes: Changes,
    watch: Option<Watch>,
    preview: Option<Preview>,
    tab: Tab,
    history: Option<(String, Arc<Vec<GitCommitFileDto>>)>,
    observation_error: bool,
}
impl Git {
    fn update_snapshot(&mut self, next: Arc<Snapshot>) {
        let same_repository = self
            .snapshot
            .as_ref()
            .is_some_and(|old| old.repository_path == next.repository_path);
        if !same_repository {
            self.tab = Tab::Changes;
            self.changes = Changes::default();
        }
        let unchanged = same_repository
            && self.snapshot.as_ref().is_some_and(|old| {
                old.changes.len() == next.changes.len()
                    && old.changes.iter().zip(&next.changes).all(|(a, b)| {
                        a.path == b.path
                            && a.status == b.status
                            && a.staged == b.staged
                            && a.conflict == b.conflict
                    })
            });
        if !unchanged {
            self.changes.reset(&next.changes);
        }
        self.graph = Arc::new(graph::build_graph_rows(&next.commits));
        self.snapshot = Some(next);
    }
    pub(crate) fn difference(&self) -> Option<(usize, usize)> {
        self.preview
            .as_ref()
            .map(|d| (d.diff.added, d.diff.removed))
    }
    pub fn pause(&mut self) {
        self.watch = None
    }
}

fn line_numbers(diff: &Diff) -> Vec<(usize, usize)> {
    use qterm_runtime::tools::git::Kind;
    let (mut old, mut new) = (0, 0);
    diff.lines
        .iter()
        .map(|line| match line.kind {
            Kind::Context => {
                old += 1;
                new += 1;
                (old, new)
            }
            Kind::Insert => {
                new += 1;
                (0, new)
            }
            Kind::Delete => {
                old += 1;
                (old, 0)
            }
            Kind::Info => (0, 0),
        })
        .collect()
}

fn remember(list: &mut Vec<Recent>, item: Recent) {
    let profile = |r: &Recent| match r {
        Recent::Local { .. } => None,
        Recent::Remote { profile_id, .. } => Some(profile_id.clone()),
    };
    let scope = profile(&item);
    let mut count = 1;
    list.retain(|r| {
        if r == &item {
            return false;
        }
        if profile(r) == scope {
            count += 1;
            count <= 8
        } else {
            true
        }
    });
    list.insert(0, item);
    list.truncate(64)
}
fn accept(env: &mut Environment, id: &str, snapshot: Snapshot) {
    let path = snapshot.repository_path.clone();
    let Some(t) = env.tools.get_mut(id) else {
        return;
    };
    t.git.watch = None;
    t.git.observation_error = false;
    t.git.preview = None;
    t.git.history = None;
    t.git.update_snapshot(Arc::new(snapshot));
    let Some(node) = model::lookup(&env.doc, id) else {
        return;
    };
    let (recent, target) = if let Some(profile_id) = binding(node).0 {
        (
            Recent::Remote {
                profile_id: profile_id.clone(),
                path: path.clone(),
            },
            GitTarget::Remote { profile_id, path },
        )
    } else {
        (
            Recent::Local { path: path.clone() },
            GitTarget::Local { path },
        )
    };
    let mut next = env.doc.clone();
    remember(&mut next.recent_git_repositories, recent);
    if let Some(LayoutNode::Git { target: dest, .. }) = next
        .workspaces
        .iter_mut()
        .find_map(|w| model::find_mut(&mut w.layout, id))
    {
        *dest = target;
        if next != env.doc && next.validate().is_ok() {
            env.doc = next;
            if let Some(q) = &mut env.queue {
                q.enqueue(&env.doc)
            }
        }
    }
}

impl Workbench {
    fn git_operation(&mut self, id: &str, action: Action, cx: &mut Context<Self>) {
        if let Some(state) = self.env.tools.get_mut(id) {
            state.git.pause()
        }
        self.perform(id, cx, move |e| async move { e.git(action).await }, accept)
    }
    pub(super) fn refresh_git(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(path) = model::lookup(&self.env.doc, id).and_then(|n| binding(n).1) {
            self.git_operation(id, Action::Snapshot { path }, cx)
        }
    }
    pub(super) fn observe_git(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(tool) = self.env.tools.get(id) else {
            return;
        };
        if tool.running.is_some() || tool.git.watch.is_some() || tool.git.observation_error {
            return;
        }
        let Some(path) = tool
            .git
            .snapshot
            .as_ref()
            .map(|s| s.repository_path.clone())
        else {
            return;
        };
        let Ok(endpoint) = self.endpoint(id) else {
            return;
        };
        let (tx, mut rx) = tokio::sync::watch::channel(None);
        let stop = Scope::new();
        let token = Uuid::new_v4();
        self.env.tools.get_mut(id).unwrap().git.watch = Some(Watch {
            id: token,
            stop: stop.clone(),
        });
        self.host.handle.spawn(endpoint.observe(path, stop, tx));
        let env = self.env.id;
        let key = id.to_owned();
        cx.spawn(async move |this, cx| {
            while rx.changed().await.is_ok() {
                let Some(value) = rx.borrow_and_update().clone() else {
                    continue;
                };
                if !matches!(
                    this.update(cx, |v, cx| {
                        let Some(t) = v.environment(env).and_then(|e| e.tools.get_mut(&key)) else {
                            return false;
                        };
                        if t.git.watch.as_ref().is_none_or(|w| w.id != token) {
                            return false;
                        }
                        match value {
                            Ok(snapshot) => t.git.update_snapshot(snapshot),
                            Err(msg) => {
                                t.git.observation_error = true;
                                t.error = Some(format!("自动刷新中断 · {msg}，请手动刷新"));
                            }
                        }
                        cx.notify();
                        true
                    }),
                    Ok(true)
                ) {
                    break;
                }
            }
        })
        .detach();
    }
    pub(crate) fn git_diff(
        &mut self,
        id: &str,
        path: String,
        staged: bool,
        conflict: bool,
        commit: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(repository) = self.repository(id) else {
            return;
        };
        let file = path.clone();
        let revision = commit.clone();
        self.perform(
            id,
            cx,
            move |e| async move {
                let diff = if let Some(oid) = commit {
                    e.commit_diff(repository, oid, file).await
                } else if conflict {
                    e.conflict(repository, file).await
                } else {
                    e.change_diff(repository, file, staged).await
                }?;
                Ok(Preview {
                    path,
                    numbers: Arc::new(line_numbers(&diff)),
                    widest: diff
                        .lines
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, line)| {
                            unicode_width::UnicodeWidthStr::width(line.text.as_str())
                        })
                        .map(|(i, _)| i),
                    staged,
                    revision,
                    diff: Arc::new(diff),
                    conflict,
                })
            },
            move |env, id, preview| {
                env.tools.get_mut(id).unwrap().git.preview = Some(preview);
            },
        )
    }
    fn repository(&self, id: &str) -> Option<String> {
        Some(
            self.env
                .tools
                .get(id)?
                .git
                .snapshot
                .as_ref()?
                .repository_path
                .clone(),
        )
    }
    fn commit_files(&mut self, id: &str, oid: String, cx: &mut Context<Self>) {
        let Some(repo) = self.repository(id) else {
            return;
        };
        let revision = oid.clone();
        self.perform(
            id,
            cx,
            move |e| async move { e.commit_files(repo, revision).await },
            move |env, id, files| {
                let state = &mut env.tools.get_mut(id).unwrap().git;
                state.history = Some((oid, Arc::new(files)));
            },
        )
    }

    fn resolve_conflict(
        &mut self,
        id: String,
        path: String,
        title: &'static str,
        resolution: Resolution,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.repository(&id) else {
            return;
        };
        let is_delete = matches!(resolution, Resolution::Delete {});
        let mut dialog = Dialog::new(format!("{title}？"))
            .subtitle(path.clone())
            .description(format!("仓库：{repo}"))
            .footer()
            .danger_action("close", "取消", |_, _, _, _| {});
        dialog = if is_delete {
            dialog.danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                v.perform(
                    &id,
                    cx,
                    move |e| async move { e.resolve(repo, path, resolution).await },
                    accept,
                )
            })
        } else {
            dialog.primary_action("check", "确认应用", move |v, _, _, cx| {
                v.perform(
                    &id,
                    cx,
                    move |e| async move { e.resolve(repo, path, resolution).await },
                    accept,
                )
            })
        };
        self.show(dialog, cx);
    }

    fn resolve_menu(&mut self, id: String, path: String, cx: &mut Context<Self>) {
        let mut menu = Dialog::new("解决合并冲突")
            .subtitle(path.clone())
            .description("红色减号为当前版本，绿色加号为传入版本。手动编辑后可标记已解决。")
            .action("back", "返回", |_, _, _, _| {});
        for (title, resolution) in [
            ("采用当前版本", Resolution::UseCurrent {}),
            ("采用传入版本", Resolution::UseIncoming {}),
            ("标记手动合并已完成", Resolution::MarkResolved {}),
            ("删除冲突文件", Resolution::Delete {}),
        ] {
            let id = id.clone();
            let path = path.clone();
            menu = menu.action("mergeConflict", title, move |v, _, _, cx| {
                v.resolve_conflict(id, path, title, resolution, cx);
            })
        }
        self.show(menu, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_lines_have_independent_original_and_new_numbers() {
        use qterm_runtime::tools::git::{Kind, Line};
        let diff = Diff {
            lines: [
                Kind::Context,
                Kind::Delete,
                Kind::Delete,
                Kind::Insert,
                Kind::Context,
                Kind::Info,
            ]
            .into_iter()
            .map(|kind| Line {
                kind,
                number: 0,
                text: String::new(),
            })
            .collect(),
            added: 1,
            removed: 2,
        };
        assert_eq!(
            line_numbers(&diff),
            [(1, 1), (2, 0), (3, 0), (0, 2), (4, 3), (0, 0)]
        );
    }

    #[test]
    fn recents_are_bound_to_the_target_host() {
        let mut list = vec![Recent::Local {
            path: "/repo".into(),
        }];
        for i in 0..10 {
            remember(
                &mut list,
                Recent::Remote {
                    profile_id: "one".into(),
                    path: format!("/{i}"),
                },
            )
        }
        remember(
            &mut list,
            Recent::Remote {
                profile_id: "two".into(),
                path: "/repo".into(),
            },
        );
        assert_eq!(list.len(), 10);
        assert!(matches!(list.last(), Some(Recent::Local { .. })));
    }
}
