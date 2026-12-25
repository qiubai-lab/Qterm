use super::Action;
use super::*;
use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    popover::Popover,
    theme::{mono, tabular_figures},
    ui::{ButtonTone, HoverTipExt, action_button, icon, status_badge, tool},
};
use gpui::{prelude::*, *};
use qterm_protocol::git::{GitBranchDto, GitBranchKindDto, GitCommitDto};

#[derive(Clone)]
pub struct FolderEntry {
    pub name: SharedString,
    pub path: String,
    pub modified: SharedString,
}

pub struct GitRepoDialog {
    pub block_id: String,
    pub target_label: String,
    pub is_local: bool,
    pub init_mode: bool,
    pub current_path: String,
    pub history: Vec<String>,
    pub forward: Vec<String>,
    pub entries: Vec<FolderEntry>,
    pub selected: Option<usize>,
    pub loading: bool,
    pub load_error: Option<String>,
    pub request_id: u64,
    pub scroll: UniformListScrollHandle,
}

impl GitRepoDialog {
    pub fn effective_path(&self, field_value: &str) -> String {
        if let Some(entry) = self.selected.and_then(|i| self.entries.get(i)) {
            return entry.path.clone();
        }
        let typed = field_value.trim();
        if !typed.is_empty() {
            typed.to_owned()
        } else {
            self.current_path.clone()
        }
    }
}

fn format_folder_modified(timestamp: Option<u64>) -> SharedString {
    let text = timestamp
        .and_then(|n| i64::try_from(n).ok())
        .and_then(|n| chrono::DateTime::from_timestamp(n, 0))
        .map_or_else(
            || "—".into(),
            |dt| {
                dt.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            },
        );
    SharedString::from(text)
}

impl Workbench {
    pub(super) fn repository_history(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(node) = model::lookup(&self.env.doc, &id) else {
            return;
        };
        let (profile, current) = binding(node);
        let mut menu = Popover::new(self.last_pointer)
            .title("最近打开的仓库")
            .width(340.);
        for item in &self.env.doc.recent_git_repositories {
            let path = match item {
                Recent::Local { path } if profile.is_none() => path,
                Recent::Remote { profile_id, path } if Some(profile_id) == profile.as_ref() => path,
                _ => continue,
            };
            let label = path
                .rsplit(['/', '\\'])
                .find(|s| !s.is_empty())
                .unwrap_or(path);
            let icon = if current.as_ref() == Some(path) {
                "check"
            } else {
                "git"
            };
            let key = id.clone();
            let value = path.clone();
            menu = menu.detail_item(icon, label, path.clone(), move |v, _, cx| {
                v.git_operation(&key, Action::Snapshot { path: value }, cx)
            });
        }
        if let Some(s) = self
            .env
            .tools
            .get(&id)
            .and_then(|t| t.git.snapshot.as_ref())
        {
            for sub in &s.submodules {
                if !sub.initialized || sub.issue.is_some() {
                    continue;
                }
                let key = id.clone();
                let path = format!("{}/{}", s.repository_path.trim_end_matches('/'), sub.path);
                menu = menu.detail_item(
                    "submodule",
                    sub.name.clone(),
                    path.clone(),
                    move |v, _, cx| v.git_operation(&key, Action::Snapshot { path }, cx),
                );
            }
        }
        menu = menu
            .item("files", "打开其他仓库…", move |v, _, cx| {
                v.repository_menu(id, cx)
            })
            .divider();
        self.open_popover(menu, cx);
    }

    pub(super) fn branch_switcher_popover(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(s) = self
            .env
            .tools
            .get(&id)
            .and_then(|t| t.git.snapshot.as_ref())
            .cloned()
        else {
            return;
        };
        let repo = s.repository_path.clone();
        let mut menu = Popover::new(self.last_pointer)
            .title("切换分支")
            .width(260.);
        let create_id = id.clone();
        let create_repo = repo.clone();
        menu = menu.item("plus", "从当前 HEAD 新建分支…", move |v, _, cx| {
            v.branch_name(create_id, create_repo, None, None, cx)
        });
        let local_branches: Vec<_> = s
            .branches
            .iter()
            .filter(|b| matches!(b.kind, GitBranchKindDto::Local))
            .cloned()
            .collect();
        let remote_branches: Vec<_> = s
            .branches
            .iter()
            .filter(|b| matches!(b.kind, GitBranchKindDto::Remote))
            .cloned()
            .collect();
        let local_count = local_branches.len();
        let mut first_local = true;
        for branch in local_branches {
            let key = id.clone();
            let repository = repo.clone();
            let name = branch.name.clone();
            let current = branch.current;
            let detail = branch
                .upstream
                .clone()
                .unwrap_or_else(|| "本地分支".to_owned());
            menu = menu.detail_item(
                if current { "check" } else { "git" },
                branch.name.clone(),
                detail,
                move |v, _, cx| {
                    if !current {
                        v.git_operation(&key, Action::SwitchBranch { repository, name }, cx);
                    }
                },
            );
            if first_local {
                menu = menu.section(format!("本地分支 · {local_count}"));
                first_local = false;
            }
        }
        let remote_count = remote_branches.len();
        let mut first_remote = true;
        for branch in remote_branches {
            let key = id.clone();
            let repository = repo.clone();
            let ref_name = branch.ref_name.clone();
            menu = menu.detail_item(
                "network",
                branch.name.clone(),
                "远程分支",
                move |v, _, cx| {
                    v.git_operation(
                        &key,
                        Action::TrackRemoteBranch {
                            repository,
                            ref_name,
                        },
                        cx,
                    );
                },
            );
            if first_remote {
                menu = menu.section(format!("远程分支 · {remote_count}"));
                first_remote = false;
            }
        }
        self.open_popover(menu, cx);
    }

    pub(super) fn branch_manage_popover(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(s) = self
            .env
            .tools
            .get(&id)
            .and_then(|t| t.git.snapshot.as_ref())
            .cloned()
        else {
            return;
        };
        let mut menu = Popover::new(self.last_pointer)
            .title("分支管理")
            .width(260.);
        let local_branches: Vec<_> = s
            .branches
            .iter()
            .filter(|b| matches!(b.kind, GitBranchKindDto::Local))
            .cloned()
            .collect();
        let remote_branches: Vec<_> = s
            .branches
            .iter()
            .filter(|b| matches!(b.kind, GitBranchKindDto::Remote))
            .cloned()
            .collect();
        let local_count = local_branches.len();
        let mut first_local = true;
        for branch in local_branches {
            let key = id.clone();
            let detail = branch
                .upstream
                .clone()
                .unwrap_or_else(|| "本地分支".to_owned());
            let current = branch.current;
            let name = branch.name.clone();
            menu = menu.detail_item(
                if current { "check" } else { "git" },
                name,
                detail,
                move |v, _, cx| v.branch_menu(key, branch, cx),
            );
            if first_local {
                menu = menu.section(format!("本地分支 · {local_count}"));
                first_local = false;
            }
        }
        let remote_count = remote_branches.len();
        let mut first_remote = true;
        for branch in remote_branches {
            let key = id.clone();
            let name = branch.name.clone();
            menu = menu.detail_item("network", name, "远程分支", move |v, _, cx| {
                v.branch_menu(key, branch, cx)
            });
            if first_remote {
                menu = menu.section(format!("远程分支 · {remote_count}"));
                first_remote = false;
            }
        }
        self.open_popover(menu, cx);
    }

    pub(super) fn primary_alternative_menu(
        &mut self,
        id: String,
        unstaged: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(repository) = self.repository(&id) else {
            return;
        };
        let menu = Popover::new(self.last_pointer).width(220.).item(
            "plus",
            format!("暂存其余 {unstaged} 项更改"),
            move |v, _, cx| v.git_operation(&id, Action::StageAll { repository }, cx),
        );
        self.open_popover(menu, cx);
    }

    pub(super) fn git_primary(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(tool) = self.env.tools.get(&id) else {
            return;
        };
        let Some(s) = tool.git.snapshot.as_ref().cloned() else {
            return;
        };
        let busy = tool.running.is_some();
        let message = tool.git.commit_message.value().to_owned();
        let primary = Primary::derive(&s, &message, busy);
        if primary.disabled {
            return;
        }
        let repository = s.repository_path.clone();
        match primary.kind {
            PrimaryKind::Idle(_) | PrimaryKind::Blocked(_) => {}
            PrimaryKind::StageAll { .. } => {
                self.git_operation(&id, Action::StageAll { repository }, cx)
            }
            PrimaryKind::Commit { .. } => {
                let trimmed = message.trim().to_owned();
                if !trimmed.is_empty() {
                    self.git_operation(
                        &id,
                        Action::Commit {
                            repository,
                            message: trimmed,
                        },
                        cx,
                    );
                }
            }
            PrimaryKind::Push { .. } => self.git_operation(
                &id,
                Action::Push {
                    repository,
                    remote: None,
                },
                cx,
            ),
            PrimaryKind::Pull { .. } => self.git_operation(&id, Action::Pull { repository }, cx),
            PrimaryKind::Publish { remote } => self.git_operation(
                &id,
                Action::Push {
                    repository,
                    remote: Some(remote),
                },
                cx,
            ),
            PrimaryKind::ChooseRemote => {
                let mut menu = Popover::new(self.last_pointer).title("发布分支并设置上游");
                for remote in s.remotes.clone() {
                    let key = id.clone();
                    let repo = repository.clone();
                    menu = menu.item("upload", remote.clone(), move |v, _, cx| {
                        v.git_operation(
                            &key,
                            Action::Push {
                                repository: repo,
                                remote: Some(remote),
                            },
                            cx,
                        )
                    });
                }
                self.open_popover(menu, cx)
            }
        }
    }

    pub(super) fn change_menu(&mut self, id: String, index: usize, cx: &mut Context<Self>) {
        let Some(tool) = self.env.tools.get_mut(&id) else {
            return;
        };
        let Some(s) = &tool.git.snapshot else { return };
        let Some(c) = s.changes.get(index) else {
            return;
        };
        if !tool.git.changes.selected.contains(&index) {
            tool.git.changes.select(&s.changes, index, false, false);
        }
        let selected = &tool.git.changes.selected;
        let rows: Vec<_> = s
            .changes
            .iter()
            .enumerate()
            .filter(|(i, _)| selected.contains(i))
            .map(|(_, c)| c)
            .collect();
        let paths: Vec<_> = rows.iter().map(|c| c.path.clone()).collect();
        let title = if paths.len() == 1 {
            c.path.clone()
        } else {
            format!("已选 {} 项", paths.len())
        };
        let mut menu = Popover::new(self.last_pointer).title(title);
        if paths.len() == 1 {
            let key = id.clone();
            let file = c.path.clone();
            let (staged, conflict) = (c.staged, c.conflict);
            menu = menu.item("file", "查看差异", move |v, _, cx| {
                v.git_diff(&key, file, staged, conflict, None, cx)
            });
        }
        if c.conflict {
            let key = id.clone();
            let file = c.path.clone();
            menu = menu.item("mergeConflict", "解决冲突…", move |v, _, cx| {
                v.resolve_menu(key, file, cx)
            });
        } else if rows.iter().all(|c| stageable(c)) {
            let repository = s.repository_path.clone();
            let action = if c.staged {
                Action::Unstage {
                    repository,
                    paths: paths.clone(),
                }
            } else {
                Action::Stage {
                    repository,
                    paths: paths.clone(),
                }
            };
            let key = id.clone();
            menu = menu.item(
                if c.staged { "back" } else { "plus" },
                if c.staged {
                    "取消暂存"
                } else {
                    "暂存所选更改"
                },
                move |v, _, cx| v.git_operation(&key, action, cx),
            );
        }
        let names = paths.join("\n");
        menu = menu.item("copy", "复制相对路径", move |_, _, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(names))
        });
        if !c.staged && rows.iter().all(|c| !c.conflict && c.submodule.is_none()) {
            let repository = s.repository_path.clone();
            let text = if paths.len() == 1 {
                format!("永久丢弃 {} 的更改？", c.path)
            } else {
                format!("永久丢弃所选 {} 项更改？", paths.len())
            };
            menu = menu
                .item("trash", "丢弃更改…", move |v, _, cx| {
                    v.confirm_git(id, &text, Action::Discard { repository, paths }, cx)
                })
                .danger()
                .divider();
        }
        self.open_popover(menu, cx);
    }
    pub(super) fn commit_context(
        &mut self,
        id: String,
        commit: GitCommitDto,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.repository(&id) else {
            return;
        };
        let oid = commit.oid.clone();
        let key = id.clone();
        let files = oid.clone();
        let copy = oid.clone();
        let date = chrono::DateTime::from_timestamp(commit.timestamp, 0)
            .map(|d| d.format("%Y-%m-%d %H:%M UTC").to_string())
            .unwrap_or_default();
        let menu = Popover::new(self.last_pointer)
            .title(commit.subject.clone())
            .width(320.)
            .detail_item("history", commit.author, date, move |v, _, cx| {
                v.show(
                    Dialog::new(commit.subject)
                        .subtitle("提交详情")
                        .description(commit.body)
                        .detail_card(format!("{}\n{}", copy, commit.decorations.join(" · ")))
                        .footer()
                        .action("close", "关闭", |_, _, _, _| {})
                        .primary_action("copy", "复制提交哈希", move |_, _, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy))
                        }),
                    cx,
                )
            })
            .item("files", "查看更改的文件", move |v, _, cx| {
                v.commit_files(&key, files, cx)
            })
            .item("copy", "复制提交哈希", move |_, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(commit.oid))
            })
            .item("plus", "从此提交创建分支…", move |v, _, cx| {
                v.branch_name(id, repo, None, Some(oid), cx)
            });
        self.open_popover(menu, cx);
    }
    pub(super) fn confirm_git(
        &mut self,
        id: String,
        title: &str,
        action: Action,
        cx: &mut Context<Self>,
    ) {
        if matches!(&action, Action::Discard { .. }) {
            return self.confirm_discard(id, action, cx);
        }
        let Some(repo) = self.repository(&id) else {
            return;
        };
        let description = format!("{} · {repo}", self.env.title());
        let destructive = matches!(
            &action,
            Action::DeleteBranch { .. } | Action::AbortMerge { .. }
        );
        let dialog = Dialog::new(title).description(description).footer().action(
            "close",
            "取消",
            |_, _, _, _| {},
        );
        if destructive {
            self.show(
                dialog.danger_filled_action("trash", "确认执行", move |v, _, _, cx| {
                    v.git_operation(&id, action, cx)
                }),
                cx,
            );
            return;
        }
        self.show(
            dialog.primary_action("check", "确认执行", move |v, _, _, cx| {
                v.git_operation(&id, action, cx)
            }),
            cx,
        )
    }

    pub(super) fn git_main_menu(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(repository) = self.repository(&id) else {
            self.repository_menu(id, cx);
            return;
        };
        let repo = repository.clone();
        let folder = id.clone();
        let mut menu = Popover::new(self.last_pointer)
            .width(210.)
            .title("仓库操作")
            .detail_item("files", "打开其他仓库", repo, move |v, _, cx| {
                v.repository_menu(folder, cx)
            });
        let key = id.clone();
        let repo = repository.clone();
        menu = menu.item("plus", "新建分支", move |v, _, cx| {
            v.branch_name(key, repo, None, None, cx)
        });
        let manage_id = id.clone();
        menu = menu.item("git", "管理分支…", move |v, _, cx| {
            v.branch_manage_popover(manage_id, cx)
        });
        let conflicts = self.env.tools[&id]
            .git
            .snapshot
            .as_ref()
            .is_some_and(|s| s.changes.iter().any(|c| c.conflict));
        for (label, icon, action) in [
            (
                "暂存全部",
                "plus",
                Action::StageAll {
                    repository: repository.clone(),
                },
            ),
            (
                "全部取消暂存",
                "back",
                Action::UnstageAll {
                    repository: repository.clone(),
                },
            ),
            (
                "获取远程更新",
                "download",
                Action::Fetch {
                    repository: repository.clone(),
                },
            ),
            (
                "拉取",
                "download",
                Action::Pull {
                    repository: repository.clone(),
                },
            ),
            (
                "推送",
                "upload",
                Action::Push {
                    repository: repository.clone(),
                    remote: None,
                },
            ),
        ] {
            if conflicts && matches!(action, Action::StageAll { .. } | Action::UnstageAll { .. }) {
                continue;
            }
            let key = id.clone();
            menu = menu.item(icon, label, move |v, _, cx| {
                v.confirm_git(key, label, action, cx)
            })
        }
        if let Some(snap) = self.env.tools[&id].git.snapshot.as_ref() {
            if snap.merge_in_progress {
                for (label, action) in [
                    (
                        "继续合并",
                        Action::ContinueMerge {
                            repository: repository.clone(),
                        },
                    ),
                    (
                        "中止合并",
                        Action::AbortMerge {
                            repository: repository.clone(),
                        },
                    ),
                ] {
                    if conflicts && matches!(action, Action::ContinueMerge { .. }) {
                        continue;
                    }
                    let key = id.clone();
                    menu = menu.item("mergeConflict", label, move |v, _, cx| {
                        v.confirm_git(key, label, action, cx)
                    });
                }
            }
            for sub in &snap.submodules {
                let key = id.clone();
                let repo = repository.clone();
                let path = sub.path.clone();
                let action = if sub.initialized {
                    Action::CheckoutSubmodule {
                        repository: repo,
                        path,
                    }
                } else {
                    Action::InitializeSubmodule {
                        repository: repo,
                        path,
                    }
                };
                let label = format!(
                    "{}子模块 · {}",
                    if sub.initialized {
                        "检出"
                    } else {
                        "初始化"
                    },
                    sub.path
                );
                menu = menu.item("submodule", label.clone(), move |v, _, cx| {
                    v.confirm_git(key, &label, action, cx)
                });
            }
        }
        self.open_popover(menu, cx)
    }
    pub(super) fn branch_name(
        &mut self,
        id: String,
        repository: String,
        source: Option<String>,
        oid: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let subtitle = if let Some(src) = &source {
            format!("基于分支 {src}")
        } else if let Some(rev) = &oid {
            format!("基于提交 {}", rev.chars().take(8).collect::<String>())
        } else {
            "从当前 HEAD 创建并切换".to_owned()
        };
        let mut dialog = Dialog::new("创建分支").subtitle(subtitle).footer();
        dialog
            .fields
            .push(crate::dialogs::Field::new("分支名称", String::new(), false).required());
        self.show(
            dialog
                .action("close", "取消", |_, _, _, _| {})
                .primary_action("plus", "创建分支", move |v, f, _, cx| {
                    let name = f[0].take();
                    if name.trim().is_empty() {
                        return;
                    }
                    let action = if let Some(source_ref) = source {
                        Action::CreateBranchFrom {
                            repository,
                            name,
                            source_ref,
                        }
                    } else if let Some(oid) = oid {
                        Action::CreateBranchFromCommit {
                            repository,
                            name,
                            oid,
                        }
                    } else {
                        Action::CreateBranch { repository, name }
                    };
                    v.git_operation(&id, action, cx)
                }),
            cx,
        )
    }
    pub(super) fn branch_menu(&mut self, id: String, branch: GitBranchDto, cx: &mut Context<Self>) {
        let Some(repo) = self.repository(&id) else {
            return;
        };
        let name = branch.name.clone();
        let mut menu = Popover::new(self.last_pointer)
            .title(branch.name.clone())
            .item("copy", "复制分支名", move |_, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(name))
            });
        let local = matches!(branch.kind, GitBranchKindDto::Local);
        if !branch.current {
            let key = id.clone();
            let action = if local {
                Action::SwitchBranch {
                    repository: repo.clone(),
                    name: branch.name.clone(),
                }
            } else {
                Action::TrackRemoteBranch {
                    repository: repo.clone(),
                    ref_name: branch.ref_name.clone(),
                }
            };
            menu = menu.item(
                "git",
                if local {
                    "切换到分支"
                } else {
                    "跟踪远程分支"
                },
                move |v, _, cx| v.confirm_git(key, "切换分支？", action, cx),
            );
            let key = id.clone();
            let action = Action::MergeBranch {
                repository: repo.clone(),
                source_ref: branch.ref_name.clone(),
            };
            menu = menu.item("mergeConflict", "合并到当前分支", move |v, _, cx| {
                v.confirm_git(key, "合并分支？", action, cx)
            })
        }
        let key = id.clone();
        let base = branch.ref_name.clone();
        let folder = repo.clone();
        menu = menu.item("plus", "从此分支创建", move |v, _, cx| {
            v.branch_name(key, folder, Some(base), None, cx)
        });
        if local {
            let key = id.clone();
            let rename = branch.ref_name.clone();
            let name = branch.name.clone();
            let folder = repo.clone();
            menu = menu.item("edit", "重命名", move |v, _, cx| {
                let mut dialog = Dialog::new("重命名分支").subtitle(name.clone()).footer();
                dialog
                    .fields
                    .push(crate::dialogs::Field::new("新分支名称", name, false).required());
                v.show(
                    dialog
                        .action("close", "取消", |_, _, _, _| {})
                        .primary_action("check", "保存名称", move |v, f, _, cx| {
                            v.git_operation(
                                &key,
                                Action::RenameBranch {
                                    repository: folder,
                                    ref_name: rename,
                                    new_name: f[0].take(),
                                },
                                cx,
                            )
                        }),
                    cx,
                )
            });
            if !branch.current {
                menu = menu.item("trash", "删除分支", move |v, _, cx| {
                    v.confirm_git(
                        id,
                        &format!("删除分支 {}？", branch.name),
                        Action::DeleteBranch {
                            repository: repo,
                            ref_name: branch.ref_name,
                        },
                        cx,
                    )
                })
            }
        }
        self.open_popover(menu, cx)
    }

    pub(crate) fn repository_menu(&mut self, id: String, cx: &mut Context<Self>) {
        self.open_git_folder_browser(id, false, cx);
    }

    pub(crate) fn open_git_folder_browser(
        &mut self,
        id: String,
        init_mode: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(node) = model::lookup(&self.env.doc, &id) else {
            return;
        };
        let (profile, bound_path) = binding(node);
        let is_local = profile.is_none() && self.env.remote.is_none();
        let initial_path = bound_path
            .or_else(|| {
                self.env
                    .tools
                    .get(&id)
                    .and_then(|t| t.git.uninitialized_path.clone())
            })
            .unwrap_or_default();
        let title = if init_mode {
            if is_local {
                "选择要初始化的本机目录"
            } else {
                "选择要初始化的远程目录"
            }
        } else if is_local {
            "选择本机仓库目录"
        } else {
            "选择服务主机仓库目录"
        };
        let form = Dialog::new(title)
            .field("仓库目录", initial_path.clone())
            .git_repo_dialog(GitRepoDialog {
                block_id: id.clone(),
                target_label: self.env.label(&profile),
                is_local,
                init_mode,
                current_path: initial_path.clone(),
                history: Vec::new(),
                forward: Vec::new(),
                entries: Vec::new(),
                selected: None,
                loading: true,
                load_error: None,
                request_id: 1,
                scroll: UniformListScrollHandle::new(),
            });
        self.show(form, cx);
        self.load_git_folder_browser(id, initial_path, 1, cx);
    }

    fn load_git_folder_browser(
        &mut self,
        block_id: String,
        path: String,
        request_id: u64,
        cx: &mut Context<Self>,
    ) {
        let Ok(endpoint) = self.endpoint(&block_id) else {
            if let Some(repo) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.git_repo_dialog.as_mut())
                && repo.request_id == request_id
            {
                repo.loading = false;
                repo.load_error = Some("无法连接到目标主机".into());
                cx.notify();
            }
            return;
        };
        let task = self
            .host
            .handle
            .spawn(async move { endpoint.browse_directories(path).await });
        cx.spawn(async move |this, cx| {
            let result = match task.await {
                Ok(res) => res,
                Err(_) => Err("读取目录任务中断".into()),
            };
            let _ = this.update(cx, |v, cx| {
                let Some(dialog) = v.dialogs.last_mut() else {
                    return;
                };
                let Some(repo) = dialog.git_repo_dialog.as_mut() else {
                    return;
                };
                if repo.request_id != request_id {
                    return;
                }
                repo.loading = false;
                match result {
                    Ok(dir) => {
                        repo.current_path = dir.path.clone();
                        repo.selected = None;
                        repo.load_error = None;
                        repo.scroll = UniformListScrollHandle::new();
                        let mut dirs: Vec<FolderEntry> = dir
                            .entries
                            .into_iter()
                            .filter(|e| e.is_directory)
                            .map(|e| FolderEntry {
                                name: SharedString::from(e.name),
                                path: e.path,
                                modified: format_folder_modified(e.modified_at),
                            })
                            .collect();
                        dirs.sort_by_key(|dir| dir.name.to_lowercase());
                        repo.entries = dirs;
                        if let Some(field) = dialog.fields.first_mut() {
                            *field.text = dir.path;
                            field.cursor = field.text.len();
                            field.anchor = field.cursor;
                        }
                        dialog.error = None;
                    }
                    Err(msg) => {
                        repo.load_error = Some(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn browse_git_folder(&mut self, path: String, push_history: bool, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialogs.last_mut() else {
            return;
        };
        let Some(repo) = dialog.git_repo_dialog.as_mut() else {
            return;
        };
        if push_history && !repo.current_path.is_empty() && repo.current_path != path {
            let prev = repo.current_path.clone();
            repo.history.push(prev);
            repo.forward.clear();
        }
        repo.loading = true;
        repo.load_error = None;
        repo.selected = None;
        repo.request_id = repo.request_id.wrapping_add(1);
        let req_id = repo.request_id;
        let block_id = repo.block_id.clone();
        if let Some(field) = dialog.fields.first_mut() {
            *field.text = path.clone();
            field.cursor = field.text.len();
            field.anchor = field.cursor;
        }
        cx.notify();
        self.load_git_folder_browser(block_id, path, req_id, cx);
    }

    fn git_folder_back(&mut self, cx: &mut Context<Self>) {
        let target = self
            .dialogs
            .last_mut()
            .and_then(|d| d.git_repo_dialog.as_mut())
            .and_then(|repo| {
                let prev = repo.history.pop()?;
                if !repo.current_path.is_empty() {
                    repo.forward.push(repo.current_path.clone());
                }
                Some(prev)
            });
        if let Some(path) = target {
            self.browse_git_folder(path, false, cx);
        }
    }

    fn git_folder_forward(&mut self, cx: &mut Context<Self>) {
        let target = self
            .dialogs
            .last_mut()
            .and_then(|d| d.git_repo_dialog.as_mut())
            .and_then(|repo| {
                let next = repo.forward.pop()?;
                if !repo.current_path.is_empty() {
                    repo.history.push(repo.current_path.clone());
                }
                Some(next)
            });
        if let Some(path) = target {
            self.browse_git_folder(path, false, cx);
        }
    }

    fn git_folder_up(&mut self, cx: &mut Context<Self>) {
        let target = self
            .dialogs
            .last()
            .and_then(|d| d.git_repo_dialog.as_ref())
            .and_then(|repo| {
                if repo.current_path.is_empty() {
                    return None;
                }
                let up = crate::panels::files::parent(&repo.current_path);
                (up != repo.current_path).then_some(up)
            });
        if let Some(path) = target {
            self.browse_git_folder(path, true, cx);
        }
    }

    pub(crate) fn submit_git_repo_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialogs.last_mut() else {
            return;
        };
        let Some(repo) = &dialog.git_repo_dialog else {
            return;
        };
        let typed = dialog
            .fields
            .first()
            .map(|f| f.value().trim().to_owned())
            .unwrap_or_default();
        // If user edited the path bar to a different directory, Enter navigates into it first.
        if !typed.is_empty() && typed != repo.current_path {
            self.browse_git_folder(typed, true, cx);
            return;
        }
        self.confirm_git_repo_dialog(window, cx);
    }

    fn confirm_git_repo_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialogs.last_mut() else {
            return;
        };
        let Some(repo) = &dialog.git_repo_dialog else {
            return;
        };
        let block_id = repo.block_id.clone();
        let init_mode = repo.init_mode;
        let field_val = dialog.fields.first().map(|f| f.value()).unwrap_or_default();
        let path = repo.effective_path(field_val);
        if path.is_empty() {
            dialog.error = Some("请选择或输入一个目录路径".into());
            cx.notify();
            return;
        }
        self.dismiss(window, cx);
        if init_mode {
            self.git_operation(&block_id, Action::Initialize { path }, cx);
        } else {
            self.git_operation(&block_id, Action::Snapshot { path }, cx);
        }
    }

    pub(crate) fn git_repo_dialog_view(
        &self,
        d: &Dialog,
        repo: &GitRepoDialog,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let field = &d.fields[0];
        let raw_path = field.value();
        let effective_path = repo.effective_path(raw_path);
        let subtitle_copy = if repo.is_local {
            "浏览本机目录，或直接输入路径"
        } else {
            "浏览服务主机目录，或直接输入路径"
        };

        // 1. Header
        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::LG))
            .px(px(space::XL))
            .py(px(space::MD + 2.))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::SM))
                            .child(
                                div()
                                    .typo(Type::TITLE)
                                    .text_color(rgb(t.text_strong))
                                    .child(d.title.clone()),
                            )
                            .child(status_badge(
                                repo.target_label.clone(),
                                Some(if repo.is_local { t.accent } else { t.signature }),
                                if repo.is_local { t.accent } else { t.text },
                                if repo.is_local { t.accent_bg } else { t.raised },
                                if repo.is_local {
                                    t.group_heading_border()
                                } else {
                                    t.border
                                },
                            )),
                    )
                    .child(
                        div()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.dim))
                            .child(subtitle_copy),
                    ),
            )
            .child(
                tool("dialog-dismiss", "close", "", t, false)
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            );

        // 2. Navigation + Editable Path Bar (reusing Files block design)
        let can_back = !repo.history.is_empty();
        let can_forward = !repo.forward.is_empty();
        let can_up = !repo.current_path.is_empty()
            && crate::panels::files::parent(&repo.current_path) != repo.current_path;
        let nav_btn =
            |btn_id: &'static str, icon_name: &'static str, label: &'static str, enabled: bool| {
                div()
                    .id(btn_id)
                    .role(Role::Button)
                    .aria_label(label)
                    .hover_tip(label, t)
                    .size(px(size::CONTROL_SM))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .rounded(px(radius::SM))
                    .border_1()
                    .border_color(transparent_black())
                    .when(!enabled, |d| d.opacity(opacity::DISABLED))
                    .when(enabled, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                    })
                    .child(icon(icon_name, size::ICON_XS, t.muted))
            };

        let range = field.range();
        let entity = cx.weak_entity();
        let mut input_content = div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .justify_end()
                    .child(field.visible(0..range.start)),
            )
            .when(!range.is_empty(), |d| {
                d.child(
                    div()
                        .bg(rgb(t.selection))
                        .child(field.visible(range.clone())),
                )
            })
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(rgb(t.accent))
                    .child(self.marked.to_string()),
            )
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let _ = entity.update(cx, |view, _| view.caret = Some(bounds));
                    },
                    move |bounds, _, window, _| {
                        window.paint_quad(fill(bounds, rgb(t.file_active_marker)))
                    },
                )
                .w(px(1.5))
                .h(px(14.))
                .flex_shrink_0(),
            )
            .child(field.visible(range.end..field.text.len()));
        if raw_path.is_empty() && self.marked.is_empty() {
            input_content = input_content.child(
                div()
                    .text_color(rgb(t.dim))
                    .child("输入路径后按 Enter 跳转…"),
            );
        }

        let path_bar = div()
            .h(px(40.))
            .flex_shrink_0()
            .px(px(space::LG))
            .bg(rgb(t.surface))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .flex()
            .items_center()
            .gap(px(space::XS))
            .child(
                nav_btn("git-folder-back", "back", "后退", can_back).when(can_back, |d| {
                    d.on_click(cx.listener(|v, _, _, cx| v.git_folder_back(cx)))
                }),
            )
            .child(
                nav_btn("git-folder-forward", "forward", "前进", can_forward)
                    .when(can_forward, |d| {
                        d.on_click(cx.listener(|v, _, _, cx| v.git_folder_forward(cx)))
                    }),
            )
            .child(
                nav_btn("git-folder-up", "up", "上一级目录", can_up).when(can_up, |d| {
                    d.on_click(cx.listener(|v, _, _, cx| v.git_folder_up(cx)))
                }),
            )
            .child(
                div()
                    .id("git-repo-path-input")
                    .role(Role::TextInput)
                    .aria_label("目录路径")
                    .when(a11y, |d| d.aria_value(raw_path.to_owned()))
                    .aria_active_descendant()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.))
                    .pl(px(space::MD))
                    .pr(px(space::XS))
                    .rounded(px(radius::SM))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(t.focus))
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .font_family(mono())
                    .typo(Type::BODY_SM)
                    .text_color(rgb(t.text_strong))
                    .cursor_text()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, ev: &MouseDownEvent, _, cx| {
                            if let Some(dialog) = v.dialogs.last_mut() {
                                if let Some(r) = dialog.git_repo_dialog.as_mut() {
                                    r.selected = None;
                                }
                                if let Some(f) = dialog.fields.first_mut() {
                                    if ev.click_count >= 2 {
                                        f.anchor = 0;
                                        f.cursor = f.text.len();
                                    } else {
                                        f.cursor = f.text.len();
                                        f.anchor = f.cursor;
                                    }
                                }
                                cx.notify();
                            }
                        }),
                    )
                    .child(icon("files", size::ICON_XS, t.dim))
                    .child(div().flex_1().min_w_0().child(input_content))
                    .child({
                        let go_path = raw_path.trim().to_owned();
                        let can_go = !go_path.is_empty() && !repo.loading;
                        div()
                            .id("git-folder-go")
                            .role(Role::Button)
                            .aria_label("前往此路径")
                            .hover_tip("前往此路径 (Enter)", t)
                            .size(px(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .rounded(px(radius::SM))
                            .when(!can_go, |d| d.opacity(opacity::DISABLED))
                            .when(can_go, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(rgb(t.hover)))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.browse_git_folder(go_path.clone(), true, cx);
                                    }))
                            })
                            .child(icon("forward", size::ICON_XS, t.accent))
                    }),
            )
            .child(
                nav_btn("git-folder-refresh", "refresh", "刷新目录", !repo.loading).when(
                    !repo.loading,
                    |d| {
                        let refresh_path = repo.current_path.clone();
                        d.on_click(cx.listener(move |v, _, _, cx| {
                            v.browse_git_folder(refresh_path.clone(), false, cx);
                        }))
                    },
                ),
            );

        // 3. Column Header (matching Files block & screenshot)
        let columns = div()
            .h(px(28.))
            .flex_shrink_0()
            .px(px(space::XL))
            .bg(rgb(t.canvas))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .flex()
            .items_center()
            .gap(px(space::MD))
            .typo(Type::MICRO)
            .text_color(rgb(t.dim))
            .child(div().flex_1().min_w_0().child("名称"))
            .child(div().w(px(72.)).flex_shrink_0().child("类型"))
            .child(
                div()
                    .w(px(124.))
                    .flex_shrink_0()
                    .text_right()
                    .child("修改时间"),
            );

        // 4. Virtualized Subdirectory Browser Body
        let list_body: AnyElement = if repo.loading {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .typo(Type::BODY_SM)
                .text_color(rgb(t.dim))
                .child("正在读取目录…")
                .into_any_element()
        } else if let Some(err) = &repo.load_error {
            let retry_path = repo.current_path.clone();
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(space::MD))
                .p(px(space::XL))
                .child(
                    div()
                        .typo(Type::BODY_STRONG)
                        .text_color(rgb(t.danger))
                        .child("无法读取目录"),
                )
                .child(
                    div()
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.muted))
                        .child(err.clone()),
                )
                .child(
                    action_button(
                        "git-folder-retry",
                        "refresh",
                        "重试",
                        ButtonTone::Default,
                        t,
                        false,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.browse_git_folder(retry_path.clone(), false, cx);
                    })),
                )
                .into_any_element()
        } else if repo.entries.is_empty() {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(space::SM))
                .p(px(space::XXL))
                .child(icon("files", 24., t.dim))
                .child(
                    div()
                        .typo(Type::BODY_STRONG)
                        .text_color(rgb(t.muted))
                        .child("此目录没有子目录"),
                )
                .child(
                    div()
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.dim))
                        .child("可以选择当前目录，或输入其他已有路径"),
                )
                .into_any_element()
        } else {
            let entries = repo.entries.clone();
            let selected = repo.selected;
            let count = entries.len();
            uniform_list(
                SharedString::from(format!("git-folder-list-{}", repo.request_id)),
                count,
                cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|i| {
                            let entry = &entries[i];
                            let is_sel = selected == Some(i);
                            let open_path = entry.path.clone();
                            div()
                                .id(("git-folder-row", i))
                                .role(Role::Button)
                                .h(px(30.))
                                .w_full()
                                .px(px(space::XL))
                                .relative()
                                .flex()
                                .items_center()
                                .gap(px(space::MD))
                                .cursor_pointer()
                                .when(is_sel, |row| row.bg(t.active_row_bg()))
                                .hover(move |s| s.bg(rgb(t.hover)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(space::SM))
                                        .child(icon(
                                            "files",
                                            size::ICON_XS,
                                            if is_sel {
                                                t.selection_marker
                                            } else {
                                                t.file_active_marker
                                            },
                                        ))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .typo(Type::BODY_SM)
                                                .text_color(rgb(if is_sel {
                                                    t.text_strong
                                                } else {
                                                    t.text
                                                }))
                                                .child(entry.name.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .w(px(72.))
                                        .flex_shrink_0()
                                        .typo(Type::CAPTION)
                                        .text_color(rgb(t.dim))
                                        .child("文件夹"),
                                )
                                .child(
                                    div()
                                        .w(px(124.))
                                        .flex_shrink_0()
                                        .text_right()
                                        .font_family(mono())
                                        .font_features(tabular_figures())
                                        .typo(Type::CAPTION)
                                        .text_color(rgb(t.dim))
                                        .child(entry.modified.clone()),
                                )
                                .on_click(cx.listener(move |v, ev: &ClickEvent, _, cx| {
                                    if ev.click_count() >= 2 {
                                        v.browse_git_folder(open_path.clone(), true, cx);
                                    } else if let Some(dialog) = v.dialogs.last_mut()
                                        && let Some(r) = dialog.git_repo_dialog.as_mut()
                                    {
                                        r.selected = Some(i);
                                        dialog.error = None;
                                        cx.notify();
                                    }
                                }))
                                .into_any_element()
                        })
                        .collect()
                }),
            )
            .track_scroll(&repo.scroll)
            .flex_1()
            .min_h_0()
            .bg(rgb(t.canvas))
            .into_any_element()
        };

        // 5. Footnote Strip
        let footnote = div()
            .h(px(28.))
            .flex_shrink_0()
            .px(px(space::XL))
            .bg(rgb(t.surface))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .items_center()
            .justify_between()
            .typo(Type::MICRO)
            .text_color(rgb(t.dim))
            .child(if repo.is_local {
                "目录属于当前本机设备 · 双击进入子目录"
            } else {
                "目录属于运行 Qterm 的远程主机 · 双击进入子目录"
            })
            .when_some(d.error.as_ref(), |bar, err| {
                bar.child(div().text_color(rgb(t.danger)).child(err.clone()))
            });

        // 6. Footer: Selected Path on left, Cancel + Confirm on right
        let confirm_label = if repo.init_mode {
            "初始化此路径"
        } else {
            "选择此路径"
        };
        let footer = div()
            .min_h(px(54.))
            .px(px(space::XL))
            .py(px(space::MD))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::LG))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .typo(Type::MICRO)
                            .text_color(rgb(t.dim))
                            .child("选择路径"),
                    )
                    .child(
                        div()
                            .truncate()
                            .font_family(mono())
                            .typo(Type::BODY_SM)
                            .text_color(rgb(t.text_strong))
                            .child(if effective_path.is_empty() {
                                "尚未选择目录".into()
                            } else {
                                effective_path
                            }),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .child(
                        action_button("git-repo-cancel", "", "取消", ButtonTone::Default, t, false)
                            .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
                    )
                    .child(
                        action_button(
                            "git-repo-open",
                            "",
                            confirm_label,
                            ButtonTone::Primary,
                            t,
                            true,
                        )
                        .on_click(cx.listener(|v, _, w, cx| v.confirm_git_repo_dialog(w, cx))),
                    ),
            );

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(d.title.clone())
            .flex()
            .flex_col()
            .w(relative(0.84))
            .max_w(px(860.))
            .h(relative(0.78))
            .max_h(px(620.))
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(path_bar)
            .child(columns)
            .child(list_body)
            .child(footnote)
            .child(footer);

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
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .when(!closing, |el| {
                    el.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
                    )
                })
                .child(crate::ui::animate_modal_panel(
                    panel,
                    if closing {
                        "git-repo-dialog-out"
                    } else {
                        "git-repo-dialog-in"
                    },
                    closing,
                    reduced,
                )),
            if closing {
                "git-repo-scrim-out"
            } else {
                "git-repo-scrim-in"
            },
            closing,
            reduced,
        )
        .into_any_element()
    }
}
