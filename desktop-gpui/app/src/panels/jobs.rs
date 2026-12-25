use super::{Environment, Workbench, binding, model, purpose};
use gpui::Context;
use qterm_runtime::{
    Phase, SessionPurpose,
    tools::{Endpoint, Ssh},
};
use uuid::Uuid;

impl Workbench {
    pub fn endpoint(&self, block: &str) -> Result<Endpoint, String> {
        let env = &self.env;
        if env.locked {
            return Err("工作区已锁定".into());
        }
        let node = model::lookup(&env.doc, block).ok_or("面板已关闭")?;
        let kind = purpose(node);
        if kind == SessionPurpose::Terminal {
            return Err("面板用途不符".into());
        }
        let ssh = if let Some(profile_id) = binding(node).0 {
            let status = env
                .panes
                .get(block)
                .and_then(|p| p.session.as_ref())
                .map(|s| s.status())
                .filter(|s| s.phase == Phase::Ready)
                .ok_or("等待 SSH 连接")?;
            let session_id = status.session_id.ok_or("缺少会话标识")?;
            Some(Ssh {
                profile_id,
                session_id,
            })
        } else {
            None
        };
        match self.remote_client() {
            Some(client) => Endpoint::server(client, kind, ssh),
            None => Ok(Endpoint::native(self.host.clone(), kind, ssh)),
        }
    }

    /// At most one foreground request per panel. Completion may update a
    /// parked environment but never the panel now occupying its screen space.
    pub fn perform<T: Send + 'static, F: Future<Output = Result<T, String>> + Send + 'static>(
        &mut self,
        block: &str,
        cx: &mut Context<Self>,
        request: impl FnOnce(Endpoint) -> F,
        apply: impl FnOnce(&mut Environment, &str, T) + 'static,
    ) {
        let endpoint = match self.endpoint(block) {
            Ok(e) => e,
            Err(err) => {
                self.message(err, cx);
                return;
            }
        };
        let Some(state) = self.env.tools.get_mut(block) else {
            return;
        };
        if state.running.is_some() {
            return;
        }
        let id = self.env.id;
        let key = block.to_owned();
        let token = Uuid::new_v4();
        state.error = None;
        state.running = Some(token);
        let job = self.host.handle.spawn(request(endpoint));
        cx.spawn(async move |this, cx| {
            let result = job.await.unwrap_or_else(|_| Err("操作未能完成".into()));
            let _ = this.update(cx, |v, cx| {
                let Some(env) = v.environment(id) else { return };
                let Some(state) = env.tools.get_mut(&key).filter(|t| t.running == Some(token))
                else {
                    return;
                };
                state.running = None;
                match result {
                    Ok(data) => apply(env, &key, data),
                    Err(err) => state.error = Some(err),
                }
                if v.env.id == id {
                    cx.notify()
                }
            });
        })
        .detach();
    }
}
