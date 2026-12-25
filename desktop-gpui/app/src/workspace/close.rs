use super::model::{self, Action};
use crate::{dialogs::Dialog, workbench::Workbench};
use gpui::Context;
use qterm_core::domain::workspace::{LayoutNode, WorkspaceDocument};

pub(crate) fn closable(doc: &WorkspaceDocument, id: &str) -> bool {
    let nodes = model::all(&model::current(doc).layout);
    nodes.len() > 1
        && nodes.iter().any(|node| model::key(node) == id)
        && nodes
            .iter()
            .any(|node| model::key(node) != id && matches!(node, LayoutNode::Terminal { .. }))
}

impl Workbench {
    pub(crate) fn has_live_session(&self, id: &str) -> bool {
        self.env.panes.get(id).is_some_and(|p| {
            p.stopping
                || p.session
                    .as_ref()
                    .is_some_and(|s| !s.status().phase.ended())
        }) || self
            .env
            .remote
            .as_ref()
            .is_some_and(|r| r.inventory.contains_key(id))
            || self
                .env
                .tools
                .get(id)
                .is_some_and(|t| t.running.is_some() || t.files.ticket.is_some())
    }

    pub(crate) fn request_panel_close(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.env.locked || !self.dialogs.is_empty() || !closable(&self.env.doc, id) {
            return;
        }
        let action = Action::Close(id.to_owned());
        if self.protect_edits(&action, cx) {
            return;
        }
        if !self.has_live_session(id) {
            self.change(action, cx);
            return;
        }
        let (title, warning) = match model::lookup(&self.env.doc, id) {
            Some(LayoutNode::Network { .. }) => {
                ("关闭网络窗口？", "活动网络转发和 SSH 连接会同时停止。")
            }
            Some(LayoutNode::Files { .. }) => {
                ("关闭文件窗口？", "文件连接会断开，传输中的任务可能中断。")
            }
            Some(LayoutNode::Git { .. }) => {
                ("关闭 Git 窗口？", "活动 Git 连接会断开，仓库文件会保留。")
            }
            _ => (
                "关闭终端？",
                "终端会话将断开，正在运行的命令可能中断，未保存的终端输出无法恢复。",
            ),
        };
        let env = self.env.id;
        let epoch = self.access_epoch;
        let block = id.to_owned();
        let generation = self.env.panes.get(id).and_then(|p| p.generation());
        self.show(
            Dialog::new(title)
                .description(warning)
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .danger_filled_action("check", "关闭并断开", move |v, _, _, cx| {
                    if v.env.id == env
                        && !v.env.locked
                        && v.access_epoch == epoch
                        && closable(&v.env.doc, &block)
                        && v.env.panes.get(&block).and_then(|p| p.generation()) == generation
                    {
                        v.change(action, cx)
                    } else {
                        v.message("会话已变更，请重新确认关闭", cx)
                    }
                }),
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qterm_core::domain::workspace::SplitDirection;
    #[test]
    fn retain_a_terminal_even_with_tools_and_other_tabs() {
        let mut doc = model::initial();
        let first = model::current(&doc).active_block_id.clone();
        assert!(!closable(&doc, &first));
        model::apply(
            &mut doc,
            Action::Split(
                LayoutNode::Files {
                    block_id: "files".into(),
                    profile_id: None,
                    path: "~".into(),
                },
                SplitDirection::Horizontal,
            ),
        )
        .unwrap();
        assert!(closable(&doc, "files"));
        assert!(!closable(&doc, &first));
        model::apply(
            &mut doc,
            Action::Split(model::terminal(None, None), SplitDirection::Vertical),
        )
        .unwrap();
        assert!(closable(&doc, &first));
        model::apply(&mut doc, Action::Add).unwrap();
        assert!(!closable(&doc, &first));
        assert!(!closable(&doc, &model::current(&doc).active_block_id));
    }
}
