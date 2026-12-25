use super::*;
use crate::popover::Popover;
use qterm_protocol::git::GitCommitDto;
use qterm_protocol::git::{GitBranchDto, GitBranchKindDto};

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

    pub(super) fn git_primary(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(s) = self
            .env
            .tools
            .get(&id)
            .and_then(|t| t.git.snapshot.as_ref())
        else {
            return;
        };
        let repository = s.repository_path.clone();
        match Primary::derive(s) {
            Primary::Idle(_) => {}
            Primary::Commit => self.commit_menu(id, cx),
            Primary::Merge => {
                self.confirm_git(id, "继续合并？", Action::ContinueMerge { repository }, cx)
            }
            Primary::Stage => {
                self.confirm_git(id, "暂存全部更改？", Action::StageAll { repository }, cx)
            }
            Primary::Push => self.confirm_git(
                id,
                "推送当前分支？",
                Action::Push {
                    repository,
                    remote: None,
                },
                cx,
            ),
            Primary::Pull => {
                self.confirm_git(id, "快进拉取当前分支？", Action::Pull { repository }, cx)
            }
            Primary::Publish => {
                let mut menu = Popover::new(self.last_pointer).title("发布分支并设置上游");
                for remote in s.remotes.clone() {
                    let key = id.clone();
                    let repo = repository.clone();
                    menu = menu.item("upload", remote.clone(), move |v, _, cx| {
                        v.confirm_git(
                            key,
                            &format!("发布到 {remote}？"),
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
            .width(290.)
            .title("仓库操作")
            .detail_item("files", "打开其他仓库", repo, move |v, _, cx| {
                v.repository_menu(folder, cx)
            });
        let key = id.clone();
        let repo = repository.clone();
        menu = menu.item("plus", "新建分支", move |v, _, cx| {
            v.branch_name(key, repo, None, None, cx)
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
    pub(super) fn commit_menu(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(repo) = self.repository(&id) else {
            return;
        };
        let snap = self.env.tools[&id].git.snapshot.as_ref().unwrap();
        let count = snap.changes.iter().filter(|c| c.staged).count();
        if count == 0 || snap.merge_in_progress || snap.changes.iter().any(|c| c.conflict) {
            self.message("请先解决冲突并暂存要提交的文件", cx);
            return;
        }
        let mut dialog = Dialog::new("提交已暂存的更改")
            .subtitle(format!(
                "{} · {} 个文件",
                snap.head.name.as_deref().unwrap_or("HEAD"),
                count
            ))
            .description(snap.repository_path.clone())
            .detail_card(
                snap.changes
                    .iter()
                    .filter(|c| c.staged)
                    .take(12)
                    .map(|c| format!("{}  {}", c.status, c.path))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
            .footer();
        dialog
            .fields
            .push(crate::dialogs::Field::new("提交说明", String::new(), false).required());
        self.show(
            dialog
                .action("close", "取消", |_, _, _, _| {})
                .primary_action("check", "提交", move |v, f, _, cx| {
                    if f[0].value().trim().is_empty() {
                        v.commit_menu(id, cx);
                        v.message("请填写提交说明", cx);
                        return;
                    }
                    v.git_operation(
                        &id,
                        Action::Commit {
                            repository: repo,
                            message: f[0].take(),
                        },
                        cx,
                    )
                }),
            cx,
        )
    }
    pub(super) fn discard_git(&mut self, id: String, path: String, cx: &mut Context<Self>) {
        let Some(repo) = self.repository(&id) else {
            return;
        };
        self.confirm_git(
            id,
            &format!("永久丢弃 {path} 的更改？"),
            Action::Discard {
                repository: repo,
                paths: vec![path],
            },
            cx,
        )
    }

    pub(super) fn repository_menu(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(node) = model::lookup(&self.env.doc, &id) else {
            return;
        };
        let (profile, path) = binding(node);
        let key = id.clone();
        let init = id.clone();
        let mut form = Dialog::new("打开 Git 仓库")
            .description(self.env.label(&profile))
            .field("目录", path.unwrap_or_default())
            .action("git", "打开", move |v, f, _, cx| {
                if f[0].value().trim().is_empty() {
                    v.repository_menu(key, cx);
                    v.message("请填写仓库目录", cx);
                    return;
                }
                v.git_operation(&key, Action::Snapshot { path: f[0].take() }, cx)
            });
        if profile.is_none() && self.env.remote.is_none() {
            let key = id.clone();
            form = form.action("files", "选择目录…", move |v, _, _, cx| {
                v.pick_paths(true, false, cx, move |v, paths, cx| {
                    v.git_operation(
                        &key,
                        Action::Snapshot {
                            path: paths[0].display().to_string(),
                        },
                        cx,
                    )
                })
            });
        }
        form = form.action("plus", "在该目录初始化 Git", move |v, f, _, cx| {
            let path = f[0].take();
            if path.trim().is_empty() {
                v.repository_menu(init, cx);
                v.message("请填写要初始化的目录", cx);
                return;
            }
            v.show(
                Dialog::new("初始化存储库？")
                    .subtitle(path.clone())
                    .description("将在该目录执行 git init，不会修改已有文件。")
                    .footer()
                    .action("close", "取消", |_, _, _, _| {})
                    .primary_action("git", "初始化存储库", move |v, _, _, cx| {
                        v.git_operation(&init, Action::Initialize { path }, cx)
                    }),
                cx,
            )
        });
        for recent in &self.env.doc.recent_git_repositories {
            let path = match recent {
                Recent::Local { path } if profile.is_none() => path,
                Recent::Remote { profile_id, path } if Some(profile_id) == profile.as_ref() => path,
                _ => continue,
            }
            .clone();
            let key = id.clone();
            form = form.action("history", path.clone(), move |v, _, _, cx| {
                v.git_operation(&key, Action::Snapshot { path }, cx)
            });
        }
        self.show(form, cx)
    }
}
