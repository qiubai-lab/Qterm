use super::{Action, Dialog, GitTarget, LayoutNode, Workbench, binding, model};
use gpui::Context;
impl Workbench {
    pub fn tool_target(&mut self, id: String, cx: &mut Context<Self>) {
        self.change(Action::Focus(id.clone()), cx);
        if self.env.active() != id {
            return;
        }
        let node = model::block(&self.env.doc);
        let state = &self.env.tools[&id];
        if state.files.dirty() || state.files.unsent() {
            return self.message("切换连接前请先保存文件或放弃修改，并等待草稿同步", cx);
        }
        if state.running.is_some() || state.files.ticket.is_some() {
            return self.message("请等待操作结束，或取消当前传输", cx);
        }
        let mut dialog = Dialog::new("选择面板连接");
        let network = matches!(node, LayoutNode::Network { .. });
        if network {
            dialog = dialog
                .description("切换连接会停止本面板正在运行的转发。已保存的规则不会自动启动。");
        }
        let current = binding(node).0;
        if !network && current.is_some() {
            let key = id.clone();
            dialog = dialog.action(
                "computer",
                if self.env.remote.is_some() {
                    "服务器本机"
                } else {
                    "本机"
                },
                move |v, _, _, cx| v.replace_tool(key, None, cx),
            )
        }
        for p in &self.env.profiles {
            let profile_id = p.id().as_str().to_owned();
            if Some(&profile_id) == current.as_ref() {
                continue;
            }
            let key = id.clone();
            dialog = dialog.action(
                "connect",
                format!("{}    {}@{}:{}", p.name(), p.username(), p.host(), p.port()),
                move |v, _, _, cx| v.replace_tool(key, Some(profile_id), cx),
            );
        }
        self.show(
            dialog.action("plus", "添加 SSH 连接", |v, _, _, cx| v.add_profile(cx)),
            cx,
        );
    }

    fn replace_tool(
        &mut self,
        block_id: String,
        profile_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.env.active() != block_id {
            return;
        }
        let node = match model::block(&self.env.doc) {
            LayoutNode::Files { .. } => LayoutNode::Files {
                block_id: block_id.clone(),
                profile_id,
                path: "~".into(),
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
        self.after_disconnect(cx, move |v, cx| {
            v.env.panes.remove(&block_id);
            v.env.tools.remove(&block_id);
            v.change(Action::Replace(node), cx);
        });
    }
}
