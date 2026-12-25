use super::*;
use qterm_protocol::git::{GitBranchDto, GitBranchKindDto};

impl Workbench {
    fn confirm_git(&mut self, id: String, title: &str, action: Action, cx: &mut Context<Self>) {
        let Some(repo) = self.repository(&id) else {
            return;
        };
        let description = format!("{} · {repo}", self.env.title());
        self.show(
            Dialog::new(title)
                .description(description)
                .footer()
                .danger_action("close", "取消", |_, _, _, _| {})
                .primary_action("check", "确认执行", move |v, _, _, cx| {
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
        let mut menu = Dialog::new("仓库操作").description(repo).action(
            "files",
            "打开其他仓库",
            move |v, _, _, cx| v.repository_menu(folder, cx),
        );
        let key = id.clone();
        let repo = repository.clone();
        menu = menu.action("plus", "新建分支", move |v, _, _, cx| {
            v.branch_name(key, repo, None, None, cx)
        });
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
            let key = id.clone();
            menu = menu.action(icon, label, move |v, _, _, cx| {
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
                    let key = id.clone();
                    menu = menu.action("mergeConflict", label, move |v, _, _, cx| {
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
                menu = menu.action("submodule", label.clone(), move |v, _, _, cx| {
                    v.confirm_git(key, &label, action, cx)
                });
            }
        }
        self.show(menu, cx)
    }
    pub(super) fn branch_name(
        &mut self,
        id: String,
        repository: String,
        source: Option<String>,
        oid: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.show(
            Dialog::new("新建分支").field("分支名称", "").action(
                "plus",
                "创建",
                move |v, f, _, cx| {
                    let name = f[0].take();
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
                },
            ),
            cx,
        )
    }
    pub(super) fn branch_menu(&mut self, id: String, branch: GitBranchDto, cx: &mut Context<Self>) {
        let Some(repo) = self.repository(&id) else {
            return;
        };
        let mut menu = Dialog::new(&branch.name).description(&branch.ref_name);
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
            menu = menu.action(
                "git",
                if local {
                    "切换到分支"
                } else {
                    "跟踪远程分支"
                },
                move |v, _, _, cx| v.confirm_git(key, "切换分支？", action, cx),
            );
            let key = id.clone();
            let action = Action::MergeBranch {
                repository: repo.clone(),
                source_ref: branch.ref_name.clone(),
            };
            menu = menu.action(
                "mergeConflict",
                "合并到当前分支",
                move |v, _, _, cx| v.confirm_git(key, "合并分支？", action, cx),
            )
        }
        let key = id.clone();
        let base = branch.ref_name.clone();
        let folder = repo.clone();
        menu = menu.action("plus", "从此分支创建", move |v, _, _, cx| {
            v.branch_name(key, folder, Some(base), None, cx)
        });
        if local {
            let key = id.clone();
            let rename = branch.ref_name.clone();
            let name = branch.name.clone();
            let folder = repo.clone();
            menu = menu.action("edit", "重命名", move |v, _, _, cx| {
                v.show(
                    Dialog::new("重命名分支").field("新名称", name).action(
                        "check",
                        "保存",
                        move |v, f, _, cx| {
                            v.git_operation(
                                &key,
                                Action::RenameBranch {
                                    repository: folder,
                                    ref_name: rename,
                                    new_name: f[0].take(),
                                },
                                cx,
                            )
                        },
                    ),
                    cx,
                )
            });
            if !branch.current {
                menu = menu.action("trash", "删除分支", move |v, _, _, cx| {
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
        self.show(menu, cx)
    }
    pub(super) fn commit_menu(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(repo) = self.repository(&id) else {
            return;
        };
        let snap = self.env.tools[&id].git.snapshot.as_ref().unwrap();
        let count = snap.changes.iter().filter(|c| c.staged).count();
        if count == 0 || snap.changes.iter().any(|c| c.conflict) {
            self.message("请先解决冲突并暂存要提交的文件", cx);
            return;
        }
        self.show(
            Dialog::new("提交已暂存的更改")
                .description(format!("{} · {} 个文件", snap.repository_path, count))
                .field("提交说明", "")
                .action("check", "提交", move |v, f, _, cx| {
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
            v.show(
                Dialog::new("初始化仓库？")
                    .description(path.clone())
                    .action("close", "取消", |_, _, _, _| {})
                    .action("git", "初始化", move |v, _, _, cx| {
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
