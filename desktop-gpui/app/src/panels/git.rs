mod changes;
mod discard;
mod graph;
mod header;
mod input;
use changes::{ChangeRow, Changes, Primary, PrimaryKind, StatusTone, present_status, stageable};
pub(crate) mod menus;
pub(crate) mod preview;
mod view;
use super::{Environment, Workbench, binding, model};
use crate::dialogs::{Dialog, Field};
use gpui::Context;
use preview::{GitPreviewDialog, PreviewEntry};
use qterm_client::Scope;
use qterm_core::domain::workspace::{GitTarget, LayoutNode, RecentGitRepository as Recent};
use qterm_protocol::git::{
    GitCommitFileDto, GitConflictResolutionDto as Resolution, GitSnapshotDto as Snapshot,
    RemoteGitActionDto as Action,
};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sections {
    pub repository_collapsed: bool,
    pub changes_collapsed: bool,
    pub graph_collapsed: bool,
}

impl Default for Sections {
    fn default() -> Self {
        Self {
            repository_collapsed: false,
            changes_collapsed: false,
            graph_collapsed: true,
        }
    }
}

impl Sections {
    pub fn toggle_repository(&mut self) {
        self.repository_collapsed = !self.repository_collapsed;
    }

    pub fn toggle_changes(&mut self) {
        if !self.changes_collapsed {
            self.changes_collapsed = true;
        } else {
            self.changes_collapsed = false;
            self.graph_collapsed = true;
        }
    }

    pub fn toggle_graph(&mut self) {
        if !self.graph_collapsed {
            self.graph_collapsed = true;
        } else {
            self.graph_collapsed = false;
            self.changes_collapsed = true;
        }
    }

    pub fn show_changes(&mut self) {
        self.changes_collapsed = false;
        self.graph_collapsed = true;
    }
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
pub struct Git {
    pub(crate) snapshot: Option<Arc<Snapshot>>,
    pub(crate) graph: Arc<Vec<graph::GraphRow>>,
    changes: Changes,
    watch: Option<Watch>,
    pub(super) last_diff: Option<(usize, usize)>,
    sections: Sections,
    commit_message: Field,
    commit_focused: bool,
    history: Option<(String, Arc<Vec<GitCommitFileDto>>)>,
    history_loading: Option<String>,
    observation_error: bool,
    pub(super) uninitialized_path: Option<String>,
    pub(crate) changes_scroll: gpui::UniformListScrollHandle,
    pub(crate) changes_scroll_reveal: crate::ui::ScrollReveal,
    pub(super) graph_list: gpui::ListState,
    pub(crate) graph_scroll_reveal: crate::ui::ScrollReveal,
}

impl Default for Git {
    fn default() -> Self {
        Self {
            snapshot: None,
            graph: Arc::default(),
            changes: Changes::default(),
            watch: None,
            last_diff: None,
            sections: Sections::default(),
            commit_message: Field::new("提交消息", String::new(), false),
            commit_focused: false,
            history: None,
            history_loading: None,
            observation_error: false,
            uninitialized_path: None,
            changes_scroll: Default::default(),
            changes_scroll_reveal: Default::default(),
            graph_list: gpui::ListState::new(0, gpui::ListAlignment::Top, gpui::px(160.)),
            graph_scroll_reveal: Default::default(),
        }
    }
}

impl Git {
    pub fn editing_text(&self) -> bool {
        self.commit_focused && !self.sections.changes_collapsed
    }

    pub(crate) fn commit_field(&self) -> &Field {
        &self.commit_message
    }

    pub(super) fn render_signature(&self, changes_only: bool) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.snapshot.as_ref().map(Arc::as_ptr).hash(&mut h);
        self.changes.rows.len().hash(&mut h);
        self.changes.collapsed.hash(&mut h);
        self.changes.selected.len().hash(&mut h);
        let selected_xor = self.changes.selected.iter().fold(0u64, |acc, s| {
            let mut sh = std::collections::hash_map::DefaultHasher::new();
            s.hash(&mut sh);
            acc ^ sh.finish()
        });
        selected_xor.hash(&mut h);
        self.changes_scroll_reveal.visible.hash(&mut h);
        if changes_only {
            return h.finish();
        }
        Arc::as_ptr(&self.graph).hash(&mut h);
        self.sections.repository_collapsed.hash(&mut h);
        self.sections.changes_collapsed.hash(&mut h);
        self.sections.graph_collapsed.hash(&mut h);
        self.commit_focused.hash(&mut h);
        self.commit_message.value().hash(&mut h);
        self.commit_message.cursor.hash(&mut h);
        self.commit_message.anchor.hash(&mut h);
        self.history.as_ref().map(|(s, _)| s).hash(&mut h);
        self.history_loading.hash(&mut h);
        self.observation_error.hash(&mut h);
        self.uninitialized_path.hash(&mut h);
        self.last_diff.hash(&mut h);
        self.graph_scroll_reveal.visible.hash(&mut h);
        h.finish()
    }
    fn update_snapshot(&mut self, next: Arc<Snapshot>) {
        let same_repository = self
            .snapshot
            .as_ref()
            .is_some_and(|old| old.repository_path == next.repository_path);
        let was_merging = self
            .snapshot
            .as_ref()
            .is_some_and(|old| old.merge_in_progress);
        if !same_repository {
            self.sections = Sections::default();
            self.changes = Changes::default();
            self.commit_message = Field::new("提交消息", String::new(), false);
            self.commit_focused = false;
            self.history = None;
            self.history_loading = None;
        } else if next.merge_in_progress && !was_merging {
            self.sections.show_changes();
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
        if self.commit_focused
            && !Primary::derive(&next, self.commit_message.value(), false).show_message
        {
            self.commit_focused = false;
        }
        self.graph = Arc::new(graph::build_graph_rows(&next.commits));
        self.snapshot = Some(next);
    }
    pub(crate) fn difference(&self) -> Option<(usize, usize)> {
        self.last_diff
    }
    pub fn pause(&mut self) {
        self.watch = None
    }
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
    t.git.uninitialized_path = None;
    t.git.last_diff = None;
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
            state.git.pause();
            if matches!(action, Action::Commit { .. }) {
                state.git.commit_focused = false;
            }
            if let Action::Snapshot { path } = &action {
                state.git.uninitialized_path = Some(path.clone());
            }
        }
        let clear_message = matches!(action, Action::Commit { .. });
        self.perform(
            id,
            cx,
            move |e| async move { e.git(action).await },
            move |env, id, snapshot| {
                if clear_message && let Some(t) = env.tools.get_mut(id) {
                    t.git.commit_message = Field::new("提交消息", String::new(), false);
                }
                accept(env, id, snapshot);
            },
        )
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
        let Some(tool) = self.env.tools.get(id) else {
            return;
        };
        let Some(snapshot) = tool.git.snapshot.as_ref().cloned() else {
            return;
        };
        let mut commit_subject = None;
        let entries: Vec<PreviewEntry> = if let Some(oid) = &commit {
            commit_subject = snapshot
                .commits
                .iter()
                .find(|c| &c.oid == oid)
                .map(|c| c.subject.clone());
            if let Some((hist_oid, files)) = &tool.git.history
                && hist_oid == oid
                && !files.is_empty()
            {
                files
                    .iter()
                    .map(|f| PreviewEntry {
                        path: f.path.clone(),
                        original_path: f.original_path.clone(),
                        status: f.status.clone(),
                        staged: false,
                        conflict: false,
                        revision: Some(oid.clone()),
                    })
                    .collect()
            } else {
                vec![PreviewEntry {
                    path: path.clone(),
                    original_path: None,
                    status: "M".into(),
                    staged: false,
                    conflict: false,
                    revision: Some(oid.clone()),
                }]
            }
        } else {
            let mut list: Vec<PreviewEntry> = Vec::new();
            for want_staged in [true, false] {
                for c in snapshot.changes.iter().filter(|c| {
                    c.submodule.is_none()
                        && ((conflict && c.conflict)
                            || (!conflict && !c.conflict && c.staged == want_staged))
                }) {
                    if conflict && !want_staged {
                        continue;
                    }
                    list.push(PreviewEntry {
                        path: c.path.clone(),
                        original_path: c.original_path.clone(),
                        status: c.status.clone(),
                        staged: c.staged,
                        conflict: c.conflict,
                        revision: None,
                    });
                }
            }
            if list.is_empty() {
                list.push(PreviewEntry {
                    path: path.clone(),
                    original_path: None,
                    status: if conflict { "!" } else { "M" }.into(),
                    staged,
                    conflict,
                    revision: None,
                });
            }
            list
        };
        let selected = entries
            .iter()
            .position(|e| {
                e.path == path
                    && e.staged == staged
                    && e.conflict == conflict
                    && e.revision == commit
            })
            .unwrap_or(0);
        let initial_entry = entries[selected].clone();
        let request_id = 1u64;
        let dialog = Dialog::new("预览 Git 更改").git_preview_dialog(GitPreviewDialog {
            block_id: id.to_owned(),
            repository_name: snapshot.repository_name.clone(),
            commit_subject,
            env_title: self.env.title().to_owned(),
            entries,
            selected,
            files_expanded: false,
            drawer_motion: Default::default(),
            loading: true,
            error: None,
            diff: None,
            scroll: gpui::ListState::new(0, gpui::ListAlignment::Top, gpui::px(240.)),
            request_id,
        });
        self.show(dialog, cx);
        self.load_git_preview_entry(id.to_owned(), initial_entry, request_id, cx);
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
    fn toggle_commit_files(&mut self, id: &str, oid: String, cx: &mut Context<Self>) {
        if let Some(t) = self.env.tools.get_mut(id) {
            if t.git.history.as_ref().is_some_and(|(o, _)| o == &oid)
                || t.git.history_loading.as_deref() == Some(oid.as_str())
            {
                t.git.history = None;
                t.git.history_loading = None;
                cx.notify();
                return;
            }
            t.git.history = None;
            t.git.history_loading = Some(oid.clone());
            cx.notify();
        }
        self.commit_files(id, oid, cx);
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
                state.history_loading = None;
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
    fn editing_the_message_keeps_the_changes_list_cached() {
        let mut git = Git {
            commit_focused: true,
            ..Default::default()
        };
        let list = git.render_signature(true);
        let full = git.render_signature(false);
        git.commit_message.insert("修复输入");
        assert_eq!(git.render_signature(true), list);
        assert_ne!(git.render_signature(false), full);
        git.changes.selected.insert(0);
        assert_ne!(git.render_signature(true), list);
        git.sections.toggle_graph();
        assert!(!git.editing_text());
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
