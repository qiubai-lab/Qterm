use super::{Action, GitTarget, LayoutNode, Workbench, model};
use gpui::Context;

impl Workbench {
    pub fn tool_target(&mut self, id: String, cx: &mut Context<Self>) {
        self.change(Action::Focus(id.clone()), cx);
        if self.env.active() != id {
            return;
        }
        self.open_picker(cx);
    }

    pub(crate) fn can_change_target(&mut self, cx: &mut Context<Self>) -> bool {
        if self.env.locked {
            return false;
        }
        let Some(state) = self.env.tools.get(self.env.active()) else {
            return true;
        };
        if state.files.dirty() || state.files.unsent() {
            self.message("切换连接前请先保存文件或放弃修改，并等待草稿同步", cx);
            return false;
        }
        if state.network_editor.editing() {
            self.message("请先完成或取消规则编辑", cx);
            return false;
        }
        if state.running.is_some() || state.files.ticket.is_some() {
            self.message("请等待操作结束，或取消当前传输", cx);
            return false;
        }
        true
    }

    pub(crate) fn replace_tool(
        &mut self,
        block_id: String,
        profile_id: Option<String>,
        auth: Option<super::AuthRequest>,
        cx: &mut Context<Self>,
    ) {
        if self.env.active() != block_id || !self.can_change_target(cx) {
            return;
        }
        let node = match model::block(&self.env.doc) {
            LayoutNode::Files { .. } => LayoutNode::Files {
                block_id: block_id.clone(),
                profile_id: profile_id.clone(),
                path: if profile_id.is_some() {
                    ".".into()
                } else {
                    "~".into()
                },
            },
            LayoutNode::Git { .. } => LayoutNode::Git {
                block_id: block_id.clone(),
                target: match profile_id {
                    Some(profile_id) => GitTarget::Remote {
                        profile_id,
                        path: ".".into(),
                    },
                    None => GitTarget::Unbound,
                },
            },
            LayoutNode::Network { .. } => LayoutNode::Network {
                block_id: block_id.clone(),
                profile_id,
            },
            _ => return,
        };
        if let Err(err) = model::apply(&mut self.env.doc.clone(), Action::Replace(node.clone())) {
            return self.message(err, cx);
        }
        self.after_disconnect(cx, move |v, cx| {
            if v.env.active() != block_id || !v.can_change_target(cx) {
                return;
            }
            v.change(Action::Replace(node.clone()), cx);
            if model::block(&v.env.doc) != &node {
                return;
            }
            v.env.panes.remove(&block_id);
            v.env.tools.remove(&block_id);
            if auth.is_some() {
                v.start_tool(&block_id, auth, cx);
            }
        });
    }
}
