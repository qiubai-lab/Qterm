//! A picker belongs to the window that opened it. Only the owning workspace
//! can persist a new binding, stop the old transport and start a replacement.
use crate::{
    workbench::Workbench,
    workspace::model::{self, Action},
};
use gpui::Context;
use qterm_core::domain::workspace::LayoutNode;
use qterm_runtime::{SessionPurpose, Target};

impl Workbench {
    pub(crate) fn replace_floating_connection(
        &mut self,
        target: Option<Target>,
        cx: &mut Context<Self>,
    ) {
        let Some(owner) = self.owner.and_then(|w| w.entity(cx).ok()) else {
            return;
        };
        if self.env.locked {
            return;
        }
        let env = self.env.id;
        let block = self.env.active().to_owned();
        let Some(surface) = self.env.pane() else {
            return;
        };
        let generation = surface.generation();
        let size = surface
            .grid
            .map(|g| g.size())
            .unwrap_or_else(|| qterm_terminal::Size::new(80, 24));
        let next = target.as_ref().and_then(|t| match t {
            Target::Ssh { profile_id, .. } => Some(profile_id.clone()),
            Target::Local { .. } => None,
        });
        let profile = next
            .as_ref()
            .and_then(|id| self.env.profiles.iter().find(|p| p.id().as_str() == id))
            .cloned();
        let current = crate::panels::binding(model::block(&self.env.doc)).0;
        let switching = target.is_some() && next != current;

        let result = owner.update(cx, |main, cx| {
            let source = main
                .environment(env)
                .filter(|e| !e.locked)
                .ok_or("工作区已锁定或关闭")?;
            let pane = source.panes.get(&block).ok_or("原终端已关闭")?;
            let Some(LayoutNode::Terminal { profile_id, .. }) = model::lookup(&source.doc, &block)
            else {
                return Err("原终端已关闭");
            };
            if pane.floating.is_none() || pane.generation() != generation || profile_id != &current
            {
                return Err("连接目标已变更，请重新选择");
            }
            if next.is_some()
                && !profile
                    .as_ref()
                    .is_some_and(|p| source.profiles.contains(p))
            {
                return Err("连接配置已变更，请重新选择");
            }
            main.disconnect_at(env, block.clone(), cx, move |main, cx| {
                let Some(source) = main.environment(env) else {
                    return;
                };
                let Some(pane) = source.panes.get_mut(&block) else {
                    return;
                };
                let Some(target) = target else {
                    pane.error = Some("已断开".into());
                    cx.notify();
                    return;
                };
                // A remote stop is asynchronous. Never send a pending password
                // to a profile edited or removed while waiting for the server.
                if profile
                    .as_ref()
                    .is_some_and(|p| !source.profiles.contains(p))
                {
                    pane.error = Some("连接配置已变更，请重新选择".into());
                    cx.notify();
                    return;
                }
                if switching {
                    let action = Action::SetTerminalProfile(block.clone(), next);
                    if let Err(reason) = model::apply(&mut source.doc, action) {
                        pane.error = Some(reason.into());
                        cx.notify();
                        return;
                    }
                    if let Some(queue) = &mut source.queue {
                        queue.enqueue(&source.doc);
                    }
                }
                main.start_in(env, &block, target, size, SessionPurpose::Terminal, cx);
            })
        });
        if let Err(reason) = result {
            self.message(reason, cx);
        }
    }
}
