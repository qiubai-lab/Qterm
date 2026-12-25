use super::{Action, GitTarget, LayoutNode, Workbench, binding, model};
use crate::popover::Popover;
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
        let network = matches!(node, LayoutNode::Network { .. });
        let title = if network {
            "选择网络转发目标（切换将停止当前转发）"
        } else {
            "选择面板目标"
        };
        let mut menu = Popover::new(self.last_pointer).title(title).width(284.);
        let current = binding(node).0;
        if !network && current.is_some() {
            let key = id.clone();
            menu = menu.item(
                "computer",
                if self.env.remote.is_some() {
                    "服务器本机"
                } else {
                    "本机"
                },
                move |v, _, cx| v.replace_tool(key, None, cx),
            );
        }
        for p in &self.env.profiles {
            let profile_id = p.id().as_str().to_owned();
            if Some(&profile_id) == current.as_ref() {
                continue;
            }
            let key = id.clone();
            let endpoint = format!("{}@{}:{}", p.username(), p.host(), p.port());
            menu = menu.detail_item("connect", p.name(), endpoint, move |v, _, cx| {
                v.replace_tool(key, Some(profile_id), cx)
            });
        }
        menu = menu
            .item("plus", "添加 SSH 连接", |v, _, cx| v.add_profile(cx))
            .divider()
            .item("settings", "打开连接管理…", |v, _, cx| {
                v.manage_profiles(cx)
            });
        self.open_popover(menu, cx);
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
