use crate::{terminal::Pane, workbench::Workbench};
use gpui::Context;
use qterm_runtime::Session;
use uuid::Uuid;

impl Workbench {
    pub fn watch_termination(session: Session, env: Uuid, cx: &mut Context<Self>) {
        let Some(done) = session.terminate() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            if !matches!(done.await, Ok(Ok(()))) {
                let _ = this.update(cx, |v, cx| {
                    if v.env.id == env && !v.env.locked {
                        v.message("未能确认服务端会话已结束，请稍后重试", cx)
                    }
                });
            }
        })
        .detach();
    }

    pub fn cancel_connection(&mut self, cx: &mut Context<Self>) {
        if self.owner.is_some() {
            return self.replace_floating_connection(None, cx);
        }
        self.after_disconnect(cx, |v, cx| {
            let id = v.env.active().to_owned();
            v.env.panes.insert(
                id,
                Pane {
                    error: Some("连接已取消".into()),
                    ..Default::default()
                },
            );
            cx.notify();
        })
    }

    pub fn after_disconnect(
        &mut self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let id = self.env.active().to_owned();
        if self.env.pane().is_some_and(|p| p.floating.is_some()) {
            return self.message("请在悬浮窗口中更换连接", cx);
        }
        if let Err(reason) = self.disconnect_at(self.env.id, id, cx, then) {
            self.message(reason, cx);
        }
    }

    pub(crate) fn disconnect_at(
        &mut self,
        env: Uuid,
        id: String,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) -> Result<(), &'static str> {
        let source = self
            .environment(env)
            .filter(|e| !e.locked)
            .ok_or("工作区已锁定或关闭")?;
        let pane = source.panes.get(&id);
        if pane.is_some_and(|p| p.stopping) {
            return Err("正在等待服务器结束当前会话");
        }
        if source
            .remote
            .as_ref()
            .is_some_and(|s| s.inventory.contains_key(&id))
        {
            return Err("当前服务端会话尚未释放，请稍后再更换连接目标");
        }
        let floating = pane.and_then(|p| p.floating);
        let old = source.panes.get_mut(&id).and_then(|p| p.session.take());
        if floating.is_none() {
            self.marked.abandon();
            self.pasting = None;
            self.cancel_pointer();
        }
        let Some(done) = old.and_then(Session::terminate) else {
            then(self, cx);
            return Ok(());
        };
        let epoch = self.access_epoch;
        self.environment(env).unwrap().panes.insert(
            id.clone(),
            Pane {
                floating,
                stopping: true,
                error: Some("正在结束服务器会话".into()),
                ..Default::default()
            },
        );
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = done.await;
            let _ = this.update(cx, |v, cx| {
                let active = v.env.id == env && v.env.active() == id && v.access_epoch == epoch;
                let Some(source) = v.environment(env) else {
                    return;
                };
                let Some(pane) = source.panes.get_mut(&id).filter(|p| p.stopping) else {
                    return;
                };
                let current = !source.locked
                    && match floating {
                        Some(handle) => pane.floating == Some(handle),
                        None => active,
                    };
                pane.stopping = false;
                pane.error = Some("已断开".into());
                match result {
                    Ok(Ok(())) if current => then(v, cx),
                    Ok(Ok(())) => {}
                    _ => pane.error = Some("无法确认会话已结束，请重新加载服务端工作区".into()),
                }
                cx.notify();
            });
        })
        .detach();
        Ok(())
    }
}
