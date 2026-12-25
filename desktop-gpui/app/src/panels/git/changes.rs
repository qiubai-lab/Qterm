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
            Self::Conflict => "冲突",
            Self::Index => "暂存的更改",
            Self::Worktree => "更改",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatusTone {
    Added,
    Modified,
    Untracked,
    Deleted,
    Renamed,
    Copied,
    Conflict,
    Default,
}

pub(super) fn present_status(
    status: &str,
    conflict: bool,
    commit_context: bool,
) -> (&'static str, StatusTone) {
    let code = status
        .trim()
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or(' ');
    if conflict || code == '!' {
        return ("冲突", StatusTone::Conflict);
    }
    match code {
        'A' => ("新增", StatusTone::Added),
        'M' => ("修改", StatusTone::Modified),
        'U' if commit_context => ("冲突", StatusTone::Conflict),
        'U' | '?' => ("未跟踪", StatusTone::Untracked),
        'D' => ("删除", StatusTone::Deleted),
        'R' => ("重命名", StatusTone::Renamed),
        'C' => ("复制", StatusTone::Copied),
        'T' => ("类型变更", StatusTone::Modified),
        _ => ("未知状态", StatusTone::Default),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChangeRow {
    Header { group: Group, count: usize },
    File { index: usize, last: bool },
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
            let entries: Vec<usize> = changes
                .iter()
                .enumerate()
                .filter(|(_, c)| Group::of(c) == group)
                .map(|(i, _)| i)
                .collect();
            let count = entries.len();
            if count == 0 {
                continue;
            }
            self.rows.push(ChangeRow::Header { group, count });
            if !self.collapsed[group as usize] {
                for (pos, index) in entries.into_iter().enumerate() {
                    self.rows.push(ChangeRow::File {
                        index,
                        last: pos + 1 == count,
                    });
                }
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

#[derive(Debug, PartialEq, Eq, Clone)]
pub(super) enum PrimaryKind {
    Idle(&'static str),
    Blocked(&'static str),
    StageAll { count: usize },
    Commit { count: usize, unstaged: usize },
    Publish { remote: String },
    ChooseRemote,
    Push { ahead: u32 },
    Pull { behind: u32 },
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub(super) struct Primary {
    pub kind: PrimaryKind,
    pub show_message: bool,
    pub disabled: bool,
}

impl Primary {
    pub fn derive(s: &Snapshot, message: &str, busy: bool) -> Self {
        let staged_count = s.changes.iter().filter(|c| c.staged && !c.conflict).count();
        let unstaged_all: Vec<_> = s
            .changes
            .iter()
            .filter(|c| !c.staged && !c.conflict)
            .collect();
        let unstaged_count = unstaged_all
            .iter()
            .filter(|c| c.submodule.as_ref().is_none_or(|m| m.commit_changed))
            .count();
        let dirty_only_submodule = unstaged_all.len() - unstaged_count;
        let conflict_count = s.changes.iter().filter(|c| c.conflict).count();
        let show_message = !s.changes.is_empty() || s.merge_in_progress;

        if s.merge_in_progress || conflict_count > 0 {
            return Self {
                kind: PrimaryKind::Blocked(if s.merge_in_progress {
                    "请先完成合并"
                } else {
                    "请先解决冲突"
                }),
                show_message,
                disabled: true,
            };
        }
        if staged_count > 0 {
            return Self {
                kind: PrimaryKind::Commit {
                    count: staged_count,
                    unstaged: unstaged_count,
                },
                show_message: true,
                disabled: busy || message.trim().is_empty(),
            };
        }
        if unstaged_count > 0 {
            return Self {
                kind: PrimaryKind::StageAll {
                    count: unstaged_count,
                },
                show_message: true,
                disabled: busy,
            };
        }
        if dirty_only_submodule > 0 {
            return Self {
                kind: PrimaryKind::Blocked("请打开子仓库处理内部修改"),
                show_message: false,
                disabled: true,
            };
        }
        let h = &s.head;
        if h.unborn {
            return Self {
                kind: PrimaryKind::Idle("等待首次提交"),
                show_message: false,
                disabled: true,
            };
        }
        if h.detached || h.name.is_none() {
            return Self {
                kind: PrimaryKind::Blocked("分离 HEAD 无法同步"),
                show_message: false,
                disabled: true,
            };
        }
        if h.upstream.is_none() {
            if s.remotes.is_empty() {
                return Self {
                    kind: PrimaryKind::Idle("未配置远端"),
                    show_message: false,
                    disabled: true,
                };
            }
            if s.remotes.len() == 1 {
                return Self {
                    kind: PrimaryKind::Publish {
                        remote: s.remotes[0].clone(),
                    },
                    show_message: false,
                    disabled: busy,
                };
            }
            return Self {
                kind: PrimaryKind::ChooseRemote,
                show_message: false,
                disabled: busy,
            };
        }
        match (h.ahead, h.behind) {
            (0, 0) => Self {
                kind: PrimaryKind::Idle("没有待同步内容"),
                show_message: false,
                disabled: true,
            },
            (0, behind) => Self {
                kind: PrimaryKind::Pull { behind },
                show_message: false,
                disabled: busy,
            },
            (ahead, 0) => Self {
                kind: PrimaryKind::Push { ahead },
                show_message: false,
                disabled: busy,
            },
            _ => Self {
                kind: PrimaryKind::Blocked("分支已分叉"),
                show_message: false,
                disabled: true,
            },
        }
    }

    pub fn icon(&self) -> Option<&'static str> {
        match &self.kind {
            PrimaryKind::StageAll { .. } => Some("plus"),
            PrimaryKind::Commit { .. } => Some("check"),
            PrimaryKind::Publish { .. } | PrimaryKind::ChooseRemote | PrimaryKind::Push { .. } => {
                Some("upload")
            }
            PrimaryKind::Pull { .. } => Some("download"),
            PrimaryKind::Idle(_) | PrimaryKind::Blocked(_) => None,
        }
    }

    pub fn label(&self, busy: bool) -> String {
        if busy {
            return "正在处理…".into();
        }
        match &self.kind {
            PrimaryKind::Idle(l) | PrimaryKind::Blocked(l) => (*l).into(),
            PrimaryKind::StageAll { count } => format!("全部暂存 {count} 项更改"),
            PrimaryKind::Commit { count, .. } => format!("提交 {count} 项已暂存更改"),
            PrimaryKind::Publish { remote } => format!("发布到 {remote}"),
            PrimaryKind::ChooseRemote => "发布分支…".into(),
            PrimaryKind::Push { ahead } => format!("推送 {ahead} 个提交"),
            PrimaryKind::Pull { behind } => format!("拉取 {behind} 个提交"),
        }
    }

    pub fn alternative_unstaged(&self) -> Option<usize> {
        match self.kind {
            PrimaryKind::Commit { unstaged, .. } if unstaged > 0 => Some(unstaged),
            _ => None,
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
        assert_eq!(
            state.rows[0],
            ChangeRow::Header {
                group: Group::Conflict,
                count: 1
            }
        );
        assert!(!state.rows.contains(&ChangeRow::File {
            index: 1,
            last: true
        }));
        state.select(&files, 0, false, false);
        state.select(&files, 2, true, false);
        assert_eq!(state.selected, HashSet::from([0, 2]));
        state.select(&files, 1, false, true);
        assert_eq!(state.selected, HashSet::from([1]));
    }

    #[test]
    fn branch_actions_do_not_push_diverged_or_detached_heads() {
        let mut s = sample();
        assert_eq!(
            Primary::derive(&s, "", false).kind,
            PrimaryKind::Publish {
                remote: "origin".into()
            }
        );
        s.head.upstream = Some("origin/main".into());
        s.head.ahead = 1;
        assert_eq!(
            Primary::derive(&s, "", false).kind,
            PrimaryKind::Push { ahead: 1 }
        );
        s.head.behind = 1;
        assert!(matches!(
            Primary::derive(&s, "", false).kind,
            PrimaryKind::Blocked(_)
        ));
        s.head.ahead = 0;
        assert_eq!(
            Primary::derive(&s, "", false).kind,
            PrimaryKind::Pull { behind: 1 }
        );
        s.head.detached = true;
        assert!(matches!(
            Primary::derive(&s, "", false).kind,
            PrimaryKind::Blocked(_)
        ));
        s.merge_in_progress = true;
        assert!(matches!(
            Primary::derive(&s, "", false).kind,
            PrimaryKind::Blocked(_)
        ));
    }

    #[test]
    fn status_labels_match_legacy_git_status() {
        assert_eq!(present_status("M", false, false).0, "修改");
        assert_eq!(present_status("A", false, false).0, "新增");
        assert_eq!(present_status("U", false, false).0, "未跟踪");
        assert_eq!(present_status("U", false, true).0, "冲突");
        assert_eq!(present_status("D", false, false).0, "删除");
        assert_eq!(present_status("R", false, false).0, "重命名");
        assert_eq!(present_status("M", true, false).0, "冲突");
    }
}
