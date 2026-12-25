use super::Snapshot;
use qterm_protocol::git::GitChangeDto as Change;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Conflict,
    Index,
    Worktree,
}

impl Group {
    pub fn of(c: &Change) -> Self {
        if c.conflict {
            Self::Conflict
        } else if c.staged {
            Self::Index
        } else {
            Self::Worktree
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Conflict => "合并冲突",
            Self::Index => "暂存区",
            Self::Worktree => "工作区",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChangeRow {
    Header(Group, usize),
    File(usize),
}

pub(super) fn stageable(c: &Change) -> bool {
    !c.conflict && (c.staged || c.submodule.as_ref().is_none_or(|m| m.commit_changed))
}

#[derive(Default)]
pub(super) struct Changes {
    pub rows: Vec<ChangeRow>,
    pub collapsed: [bool; 3],
    pub selected: HashSet<usize>,
    anchor: Option<usize>,
}

impl Changes {
    pub fn rebuild(&mut self, changes: &[Change]) {
        self.rows.clear();
        for group in [Group::Conflict, Group::Index, Group::Worktree] {
            let entries = changes
                .iter()
                .enumerate()
                .filter(|(_, c)| Group::of(c) == group);
            let n = entries.clone().count();
            if n == 0 {
                continue;
            }
            self.rows.push(ChangeRow::Header(group, n));
            if !self.collapsed[group as usize] {
                self.rows.extend(entries.map(|(i, _)| ChangeRow::File(i)));
            }
        }
    }

    pub fn reset(&mut self, changes: &[Change]) {
        self.anchor = None;
        self.selected.clear();
        self.rebuild(changes)
    }

    pub fn select(&mut self, list: &[Change], index: usize, extend: bool, toggle: bool) {
        let Some(change) = list.get(index) else {
            return;
        };
        let group = Group::of(change);
        let anchor = self
            .anchor
            .filter(|&i| list.get(i).is_some_and(|c| Group::of(c) == group));
        if anchor.is_none() || !toggle || change.conflict {
            self.selected.clear()
        }
        if extend
            && !change.conflict
            && let Some(from) = anchor
        {
            self.selected.extend(
                (from.min(index)..=from.max(index)).filter(|&i| Group::of(&list[i]) == group),
            );
        } else {
            self.anchor = Some(index);
            if !toggle || !self.selected.remove(&index) {
                self.selected.insert(index);
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Primary {
    Idle(&'static str),
    Stage,
    Commit,
    Merge,
    Publish,
    Push,
    Pull,
}

impl Primary {
    pub fn derive(s: &Snapshot) -> Self {
        if s.changes.iter().any(|c| c.conflict) {
            return Self::Idle("请先解决冲突");
        }
        if s.merge_in_progress {
            return Self::Merge;
        }
        if s.changes.iter().any(|c| c.staged) {
            return Self::Commit;
        }
        if s.changes.iter().any(stageable) {
            return Self::Stage;
        }
        if !s.changes.is_empty() {
            return Self::Idle("请打开子仓库处理修改");
        }
        let h = &s.head;
        if h.unborn {
            return Self::Idle("等待首次提交");
        }
        if h.detached || h.name.is_none() {
            return Self::Idle("分离 HEAD 无法同步");
        }
        if h.upstream.is_none() {
            return if s.remotes.is_empty() {
                Self::Idle("未配置远端")
            } else {
                Self::Publish
            };
        }
        match (h.ahead, h.behind) {
            (0, 0) => Self::Idle("没有待同步内容"),
            (0, _) => Self::Pull,
            (_, 0) => Self::Push,
            _ => Self::Idle("分支已分叉"),
        }
    }
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Idle(l) => ("", l),
            Self::Stage => ("plus", "全部暂存"),
            Self::Commit => ("check", "提交"),
            Self::Merge => ("mergeConflict", "继续合并"),
            Self::Publish => ("upload", "发布分支…"),
            Self::Push => ("upload", "推送"),
            Self::Pull => ("download", "拉取"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Snapshot {
        serde_json::from_value(json!({
            "repositoryPath":"/repo","repositoryName":"repo",
            "head":{"name":"main","detached":false,"unborn":false,"ahead":0,"behind":0},
            "changes":[],"branches":[],"remotes":["origin"],"submodules":[],"commits":[],
            "mergeInProgress":false
        }))
        .unwrap()
    }

    #[test]
    fn selection_and_collapse_keep_index_and_worktree_separate() {
        let files: Vec<Change> = serde_json::from_value(json!([
            {"path":"file","status":"M","staged":false,"conflict":false},
            {"path":"file","status":"M","staged":true,"conflict":false},
            {"path":"other","status":"A","staged":false,"conflict":false},
            {"path":"both","status":"UU","staged":true,"conflict":true}
        ]))
        .unwrap();
        let mut state = Changes::default();
        state.collapsed[Group::Index as usize] = true;
        state.rebuild(&files);
        assert_eq!(state.rows[0], ChangeRow::Header(Group::Conflict, 1));
        assert!(!state.rows.contains(&ChangeRow::File(1)));
        state.select(&files, 0, false, false);
        state.select(&files, 2, true, false);
        assert_eq!(state.selected, HashSet::from([0, 2]));
        state.select(&files, 1, false, true);
        assert_eq!(state.selected, HashSet::from([1]));
    }

    #[test]
    fn branch_actions_do_not_push_diverged_or_detached_heads() {
        let mut s = sample();
        assert_eq!(Primary::derive(&s), Primary::Publish);
        s.head.upstream = Some("origin/main".into());
        s.head.ahead = 1;
        assert_eq!(Primary::derive(&s), Primary::Push);
        s.head.behind = 1;
        assert!(matches!(Primary::derive(&s), Primary::Idle(_)));
        s.head.ahead = 0;
        assert_eq!(Primary::derive(&s), Primary::Pull);
        s.head.detached = true;
        assert!(matches!(Primary::derive(&s), Primary::Idle(_)));
        s.merge_in_progress = true;
        assert_eq!(Primary::derive(&s), Primary::Merge);
    }
}
