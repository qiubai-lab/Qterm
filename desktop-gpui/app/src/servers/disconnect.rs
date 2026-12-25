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
        if self.env.pane().is_some_and(|p| p.stopping) {
            self.message("正在等待服务器结束当前会话", cx);
            return;
        }
        if self
            .env
            .remote
            .as_ref()
            .is_some_and(|s| s.inventory.contains_key(&id))
        {
            self.message("当前服务端会话尚未释放，请稍后再更换连接目标", cx);
            return;
        }
        self.marked.abandon();
        self.pasting = None;
        self.cancel_pointer();
        let old = self.env.panes.get_mut(&id).and_then(|p| p.session.take());
        let Some(done) = old.and_then(Session::terminate) else {
            then(self, cx);
            return;
        };
        let epoch = self.access_epoch;
        let env = self.env.id;
        self.env.panes.insert(
            id.clone(),
            Pane {
                stopping: true,
                error: Some("正在结束服务器会话".into()),
                ..Default::default()
            },
        );
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = done.await;
            let _ = this.update(cx, |v, cx| {
                let current = v.env.id == env
                    && v.env.active() == id
                    && v.access_epoch == epoch
                    && !v.env.locked;
                let Some(pane) = v
                    .environment(env)
                    .and_then(|e| e.panes.get_mut(&id))
                    .filter(|p| p.stopping)
                else {
                    return;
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
    }
}
