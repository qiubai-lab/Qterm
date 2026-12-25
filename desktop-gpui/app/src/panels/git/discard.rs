use super::*;
use qterm_protocol::git::GitChangeDto;

#[derive(Debug, Default, PartialEq)]
struct Impact {
    restored: Vec<String>,
    deleted: Vec<String>,
}

// Mirror the domain discard plan for the confirmation. The backend still
// validates the working tree when it executes the operation.
fn impact(changes: &[GitChangeDto], paths: &[String]) -> Option<Impact> {
    if paths.is_empty() {
        return None;
    }
    let mut plan = Impact::default();
    for path in paths {
        let change = changes
            .iter()
            .find(|c| c.path == *path && !c.staged && !c.conflict && c.submodule.is_none())?;
        match change.status.as_str() {
            "U" => plan.deleted.push(path.clone()),
            "R" | "C" => {
                plan.restored.push(change.original_path.clone()?);
                plan.deleted.push(path.clone());
            }
            _ => plan.restored.push(path.clone()),
        }
    }
    Some(plan)
}

impl Workbench {
    fn discard_impact(&self, id: &str, action: &Action) -> Option<Impact> {
        let Action::Discard { repository, paths } = action else {
            return None;
        };
        let snapshot = self.env.tools.get(id)?.git.snapshot.as_ref()?;
        if snapshot.repository_path != *repository {
            return None;
        }
        impact(&snapshot.changes, paths)
    }

    pub(super) fn confirm_discard(&mut self, id: String, action: Action, cx: &mut Context<Self>) {
        let Some(plan) = self.discard_impact(&id, &action) else {
            return self.message("文件状态已变化，请刷新后重新选择", cx);
        };
        let repository = self.repository(&id).unwrap_or_default();
        let mut details = Vec::new();
        for (label, items) in [("永久删除", &plan.deleted), ("恢复", &plan.restored)] {
            for path in items {
                let path = path.replace('\n', "\\n").replace('\r', "\\r");
                details.push(format!("{label}   {path}"));
            }
        }
        let description = format!(
            "{repository}\n恢复 {} 个路径，永久删除 {} 个路径。未暂存的内容将丢失。",
            plan.restored.len(),
            plan.deleted.len()
        );
        self.show(
            Dialog::new("丢弃所选更改？")
                .description(description)
                .detail_card(details.join("\n"))
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .danger_filled_action("trash", "确认丢弃", move |v, _, _, cx| {
                    if v.discard_impact(&id, &action).as_ref() != Some(&plan) {
                        return v.message("仓库或文件状态已变化，未执行丢弃。请重新选择", cx);
                    }
                    v.git_operation(&id, action, cx)
                }),
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn preview_accounts_for_rename_and_untracked_deletion_and_rejects_stale_selection() {
        let mut changes: Vec<GitChangeDto> = serde_json::from_value(json!([
            {"path":"new","originalPath":"old","status":"R","staged":false,"conflict":false},
            {"path":"extra","status":"U","staged":false,"conflict":false},
            {"path":"config","status":"M","staged":false,"conflict":false}
        ]))
        .unwrap();
        let paths = ["new", "extra", "config"].map(String::from);
        let plan = impact(&changes, &paths).unwrap();
        assert_eq!(plan.deleted, ["new", "extra"]);
        assert_eq!(plan.restored, ["old", "config"]);
        changes[0].original_path = None;
        assert!(impact(&changes, &paths).is_none());
        changes[0].status = "M".into();
        assert_ne!(impact(&changes, &paths).unwrap(), plan);
        changes[1].staged = true;
        assert!(impact(&changes, &paths).is_none());
        changes[1].staged = false;
        changes[1].conflict = true;
        assert!(impact(&changes, &paths).is_none());
    }
}
