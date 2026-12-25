use crate::{dialogs::Dialog, workbench::Workbench};
use gpui::Context;
use qterm_client::{Access, Client, Error};
use std::sync::Arc;
use uuid::Uuid;
use zeroize::Zeroizing;

impl Workbench {
    pub fn servers(&mut self, cx: &mut Context<Self>) {
        let mut menu = Dialog::new("服务环境")
            .action("plus", "连接 Qterm Server", |v, _, _, cx| {
                v.login_form(String::new(), cx)
            })
            .action("server", "已保存的服务器", |v, _, _, cx| v.book(cx));
        for e in std::iter::once(&self.env).chain(&self.parked) {
            let id = e.id;
            let name = e.title();
            let label = if e.locked {
                format!("{name}  ·  已遮蔽")
            } else {
                name
            };
            let icon = if id == self.env.id {
                "check"
            } else if e.remote.is_none() {
                "computer"
            } else {
                "server"
            };
            menu = menu.action(icon, label, move |v, _, _, cx| v.switch(id, cx))
        }
        if let Some(client) = self.remote_client() {
            if client.access() == Access::Ready {
                menu = menu.action(
                    "refresh",
                    "重新加载服务端工作区",
                    |v, _, _, cx| {
                        v.show(
                            Dialog::new("重新加载工作区？")
                                .description("会丢弃本地尚未保存的布局，服务器上的终端仍会保留。")
                                .action("close", "取消", |_, _, _, _| {})
                                .action("refresh", "重新加载", |v, _, _, cx| {
                                    if v.env
                                        .queue
                                        .as_ref()
                                        .is_some_and(|q| q.pending() && q.error.is_none())
                                    {
                                        v.message("正在保存工作区，请稍后重试", cx);
                                        return;
                                    }
                                    if v.env
                                        .tools
                                        .values()
                                        .any(|t| t.files.dirty() || t.files.unsent())
                                    {
                                        return v
                                            .message("请先保存或放弃文件修改并确认草稿已同步", cx);
                                    }
                                    v.access_epoch = v.access_epoch.wrapping_add(1);
                                    v.pasting = None;
                                    v.env.locked = true;
                                    v.env.panes.clear();
                                    v.env.pause_tools();
                                    v.load_server(v.env.id, true, cx);
                                }),
                            cx,
                        )
                    },
                );
                if !self.env.locked {
                    menu = menu
                        .action("terminal", "保留会话", |v, _, _, cx| {
                            v.session_inventory(cx)
                        })
                        .action("history", "访问记录", |v, _, _, cx| {
                            v.access_log(Default::default(), cx)
                        });
                }
            }
            menu = menu.action("logout", "断开当前服务", |v, _, _, cx| {
                v.leave_server(false, cx)
            });
        }
        self.show(menu, cx)
    }

    pub(super) fn login_form(&mut self, address: String, cx: &mut Context<Self>) {
        self.show(
            Dialog::new("连接 Qterm Server")
                .field("服务器地址", address)
                .secret("登录密码")
                .action("connect", "登录", |v, f, _, cx| {
                    let address = f[0].take();
                    let password = Zeroizing::new(f[1].take());
                    match qterm_client::endpoint(&address, false) {
                        Ok(_) => v.initialize_server(address, password, false, cx),
                        Err(Error::Unencrypted) => v.show(
                            Dialog::new("连接未加密的服务器？")
                                .description(
                                    "HTTP 将明文传送密码和会话凭证。仅在已确认安全的网络使用。",
                                )
                                .action("close", "取消", |_, _, _, _| {})
                                .action("connect", "继续使用 HTTP", move |v, _, _, cx| {
                                    v.initialize_server(address, password, true, cx)
                                }),
                            cx,
                        ),
                        Err(e) => v.message(e.to_string(), cx),
                    }
                }),
            cx,
        )
    }
    fn initialize_server(
        &mut self,
        address: String,
        password: Zeroizing<String>,
        cleartext_confirmed: bool,
        cx: &mut Context<Self>,
    ) {
        // Reading the OS trust store may block. The ordinary IO guard also
        // drops the temporary secret if this environment locks or switches.
        self.io(
            cx,
            move |_| Client::new(&address, cleartext_confirmed).map_err(|e| e.to_string()),
            move |view, client, cx| view.admission(client, Some(password), cx),
        );
    }

    pub(crate) fn admission(
        &mut self,
        client: Arc<Client>,
        password: Option<Zeroizing<String>>,
        cx: &mut Context<Self>,
    ) {
        if std::iter::once(&self.env).chain(&self.parked).any(|e| {
            e.remote.as_ref().is_some_and(|r| {
                r.client.origin() == client.origin()
                    && !matches!(
                        r.access,
                        Access::Expired | Access::Replaced | Access::Closed
                    )
            })
        }) {
            self.message("此服务已连接，请从服务环境切换", cx);
            return;
        }
        let connecting = client.clone();
        let epoch = self.access_epoch;
        let task = self.host.handle.spawn(async move {
            if let Some(password) = password {
                connecting.login(password).await
            } else {
                connecting.takeover().await
            }
        });
        self.message("正在验证服务器与登录权限…", cx);
        cx.spawn(async move |view, cx| {
            let outcome = task.await.unwrap_or(Err(Error::Disconnected));
            let _ = view.update(cx, |v, cx| {
                if epoch != v.access_epoch {
                    client.disconnect();
                    return;
                }
                match outcome {
                    Ok(Access::Occupied) => {
                        let origin = client.origin();
                        v.show(
                            Dialog::new("已有客户端在线")
                                .description(format!(
                                    "接管 {origin} 会立即撤销另一客户端的访问权，保留服务器会话。"
                                ))
                                .action("close", "取消", |_, _, _, _| {})
                                .action("connect", "确认接管", move |v, _, _, cx| {
                                    v.admission(client, None, cx)
                                }),
                            cx,
                        )
                    }
                    Ok(Access::Ready | Access::Locked) => v.use_client(client, cx),
                    Ok(_) => v.message("服务器登录状态已变化，请重试", cx),
                    Err(error) => {
                        v.login_form(client.origin(), cx);
                        v.message(error.to_string(), cx);
                    }
                }
            });
        })
        .detach();
    }

    pub fn leave_server(&mut self, discard: bool, cx: &mut Context<Self>) {
        let Some(client) = self.remote_client() else {
            return;
        };
        if !discard
            && self
                .env
                .tools
                .values()
                .any(|t| t.files.dirty() || t.files.unsent())
        {
            if self.env.locked {
                self.show(
                    Dialog::new("仍有本机草稿")
                        .description("断开后，未能同步到服务器的草稿将丢失。")
                        .action("back", "取消", |_, _, _, _| {})
                        .action("logout", "放弃本机更改并断开", |v, _, _, cx| {
                            v.leave_server(true, cx)
                        }),
                    cx,
                );
            } else {
                self.message("请先保存文件或在编辑器中放弃修改，等待草稿同步完成", cx);
            }
            return;
        }
        if !discard && let Some(q) = self.env.queue.as_ref().filter(|q| q.pending()) {
            if q.error.is_some() {
                self.show(
                    Dialog::new("有未保存的工作区更改")
                        .description("断开后将丢弃未保存的本地更改。")
                        .action("save", "重试保存", |v, _, _, _| v.save())
                        .action("logout", "丢弃并断开", |v, _, _, cx| {
                            v.leave_server(true, cx)
                        }),
                    cx,
                );
            } else {
                self.message("工作区仍在保存，请稍后重试", cx)
            }
            return;
        }
        let id = self.env.id;
        if let Some(local) = self.parked.iter().find(|e| e.remote.is_none()) {
            self.switch(local.id, cx);
        }
        self.parked.retain(|e| e.id != id);
        self.host.handle.spawn(async move {
            if matches!(client.access(), Access::Ready | Access::Locked) {
                let _ = client.logout().await;
            } else {
                client.disconnect()
            }
        });
    }

    pub fn server_lock(&mut self, client: Arc<Client>, cx: &mut Context<Self>) {
        let id = self.env.id;
        self.env.locked = true;
        self.cancel_pointer();
        self.dialogs.clear();
        self.marked.abandon();
        cx.notify();
        let task = self.host.handle.spawn(async move { client.lock().await });
        cx.spawn(async move |view, cx| {
            let result = task.await.unwrap_or(Err(Error::Disconnected));
            if let Err(error) = result {
                let _ = view.update(cx, |v, cx| {
                    if v.env.id == id {
                        v.message(format!("锁定失败 · {error}"), cx)
                    }
                });
            }
        })
        .detach();
    }

    pub fn server_unlock(&mut self, client: Arc<Client>, cx: &mut Context<Self>) {
        match client.access() {
            Access::Locked => self.show(
                Dialog::new("解锁服务端工作区")
                    .description(client.origin())
                    .secret("服务器凭证库主密码")
                    .action("key", "解锁", move |v, f, _, cx| {
                        let password = Zeroizing::new(f[0].take());
                        let job = v
                            .host
                            .handle
                            .spawn(async move { client.unlock(password).await });
                        let id = v.env.id;
                        cx.spawn(async move |view, cx| {
                            if let Err(error) = job.await.unwrap_or(Err(Error::Disconnected)) {
                                let _ = view.update(cx, |v, cx| {
                                    if v.env.id == id {
                                        v.unlock(cx);
                                        v.message(error.to_string(), cx)
                                    }
                                });
                            }
                        })
                        .detach();
                    }),
                cx,
            ),
            Access::Ready => self.load_server(self.env.id, false, cx),
            Access::Expired | Access::Closed | Access::Replaced => {
                let address = client.origin();
                self.leave_server(false, cx);
                if self.env.remote.is_none() {
                    self.login_form(address, cx);
                }
            }
            _ => self.servers(cx),
        }
    }

    pub fn api<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        run: impl FnOnce(
            Arc<Client>,
        )
            -> std::pin::Pin<Box<dyn Future<Output = qterm_client::Result<T>> + Send>>
        + Send
        + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let Some(client) = self.remote_client() else {
            return;
        };
        let Ok(scope) = client.scope() else { return };
        let epoch = self.access_epoch;
        let id: Uuid = self.env.id;
        let job = self.host.handle.spawn(run(client));
        cx.spawn(async move |view, cx| {
            let result = job.await.unwrap_or(Err(Error::Disconnected));
            let _ = view.update(cx, |v, cx| {
                if id != v.env.id || v.access_epoch != epoch || scope.is_cancelled() {
                    return;
                }
                match result {
                    Ok(value) => done(v, value, cx),
                    Err(error) => v.message(error.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
