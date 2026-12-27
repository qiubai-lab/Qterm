use crate::workbench::Workbench;
use gpui::Context;
use qterm_runtime::account::{Account, Result};
impl Workbench {
    pub fn account<T: Send + 'static, F: Future<Output = Result<T>> + Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(Account) -> F,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        self.account_result(cx, job, move |v, result, cx| match result {
            Ok(data) => done(v, data, cx),
            Err(error) => v.message(error, cx),
        })
    }
    pub fn account_result<T: Send + 'static, F: Future<Output = Result<T>> + Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(Account) -> F,
        done: impl FnOnce(&mut Self, Result<T>, &mut Context<Self>) + 'static,
    ) {
        if self.env.locked {
            return;
        }
        let id = self.env.id;
        let epoch = self.access_epoch;
        let account = match self.remote_client() {
            Some(c) => Account::Server(c),
            None => Account::Native(self.host.clone()),
        };
        let scope = match account.scope() {
            Ok(scope) => scope,
            Err(e) => return done(self, Err(e), cx),
        };
        let future = job(account);
        let task = self.host.handle.spawn(async move {
            match scope {
                None => future.await,
                Some(scope) => tokio::select! {
                    biased;
                    _=scope.cancelled()=>Err("访问已失效".into()),
                    value=future=>value,
                },
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await.unwrap_or_else(|_| Err("后台任务失败".into()));
            let _ = this.update(cx, |v, cx| {
                if v.env.id == id && v.access_epoch == epoch && !v.env.locked {
                    done(v, result, cx);
                    cx.notify()
                }
            });
        })
        .detach();
    }
}
