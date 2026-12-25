use crate::{dialogs::Dialog, ui::tool, workbench::Workbench, workspace::model};
use gpui::{prelude::*, *};
use qterm_protocol::files::Entry;
use qterm_runtime::tools::transfers::{Plan, State};
use std::{path::PathBuf, time::Duration};

impl Workbench {
    pub(super) fn supports_transfer(&self, id: &str) -> bool {
        self.env.remote.is_some()
            || model::lookup(&self.env.doc, id)
                .is_some_and(|n| super::super::binding(n).0.is_some())
    }
    pub(super) fn select_upload(&mut self, id: String, folder: String, cx: &mut Context<Self>) {
        let mut menu = Dialog::new("上传到当前目录").description(folder.clone());
        for (dir, name, icon) in [(false, "选择文件", "file"), (true, "选择文件夹", "files")]
        {
            let id = id.clone();
            let folder = folder.clone();
            menu = menu.action(icon, name, move |v, _, _, cx| {
                v.pick_paths(dir, true, cx, move |v, paths, cx| {
                    v.confirm_upload(id, folder, paths, cx)
                })
            });
        }
        self.show(menu, cx)
    }
    pub(super) fn confirm_upload(
        &mut self,
        id: String,
        folder: String,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || self.env.locked || !self.dialogs.is_empty() {
            return;
        }
        let Some(node) = model::lookup(&self.env.doc, &id) else {
            return;
        };
        let (profile, _) = super::super::binding(node);
        let title = self.env.label(&profile);
        let target = self.env.title();
        self.show(Dialog::new("确认上传？")
            .description(format!("上传所选的 {} 项到 {target} · {title} · {folder}。可能覆盖目标目录中的同名文件。",paths.len()))
            .action("close","取消",|_,_,_,_|{})
            .action("upload","上传",move|v,_,_,cx|v.begin_transfer(id,Plan::Upload{paths,folder},cx)),cx)
    }
    pub(super) fn select_download(&mut self, id: String, entry: Entry, cx: &mut Context<Self>) {
        let archive = entry.is_directory && self.env.remote.is_some();
        let name = if archive {
            format!("{}.tar", entry.name)
        } else {
            entry.name
        };
        self.save_path(&name, cx, move |v, destination, cx| {
            if let Some(destination) = destination {
                v.begin_transfer(
                    id,
                    Plan::Download {
                        destination,
                        path: entry.path,
                        directory: entry.is_directory,
                    },
                    cx,
                )
            }
        });
    }

    fn begin_transfer(&mut self, id: String, plan: Plan, cx: &mut Context<Self>) {
        let endpoint = match self.endpoint(&id) {
            Ok(e) => e,
            Err(e) => {
                self.message(e, cx);
                return;
            }
        };
        let Some(state) = self.env.tools.get_mut(&id) else {
            return;
        };
        if state
            .files
            .ticket
            .as_ref()
            .is_some_and(|t| matches!(t.state, State::Active { .. }))
        {
            self.message("当前面板已有传输任务", cx);
            return;
        }
        let upload = matches!(plan, Plan::Upload { .. });
        let (ticket, mut events) = endpoint.transfer(plan, &self.host.handle);
        let token = ticket.id;
        state.files.ticket = Some(ticket);
        let env = self.env.id;
        cx.notify();
        cx.spawn(async move |this, cx| {
            while events.changed().await.is_ok() {
                cx.background_executor()
                    .timer(Duration::from_millis(65))
                    .await;
                let status = events.borrow_and_update().clone();
                let complete = matches!(status, State::Complete);
                let done = !matches!(status, State::Active { .. });
                let response = this.update(cx, |v, cx| {
                    let Some(current) = v.environment(env) else {
                        return false;
                    };
                    let Some(t) = current.tools.get_mut(&id) else {
                        return false;
                    };
                    let Some(job) = t.files.ticket.as_mut().filter(|ticket| ticket.id == token)
                    else {
                        return false;
                    };
                    job.state = status;
                    if upload && complete {
                        t.initialized = false
                    }
                    if v.env.id == env {
                        cx.notify()
                    }
                    !done
                });
                if !matches!(response, Ok(true)) {
                    break;
                }
            }
        })
        .detach()
    }

    pub(super) fn progress_view(&self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ticket = self.env.tools[id].files.ticket.as_ref()?;
        let t = self.theme();
        let key = id.to_owned();
        let token = ticket.id;
        let (title, active, color) = match &ticket.state {
            State::Active { done, total } => {
                let text = if *total == 0 {
                    format!("传输中  {} KiB", done / 1024)
                } else {
                    format!(
                        "传输中  {:.1}%    {} / {} KiB",
                        100. * (*done as f64 / *total as f64).min(1.),
                        done / 1024,
                        total / 1024
                    )
                };
                (text, true, t.text)
            }
            State::Complete => ("传输完成".to_owned(), false, t.accent),
            State::Cancelled => ("已取消传输".to_owned(), false, t.muted),
            State::Failed(msg) => (msg.clone(), false, t.danger),
        };
        Some(
            div()
                .flex()
                .items_center()
                .px_2()
                .text_size(px(12.))
                .gap_2()
                .bg(rgb(t.raised))
                .text_color(rgb(color))
                .child(div().flex_1().min_w_0().child(title))
                .child(
                    tool(
                        format!("cancel-{id}"),
                        "close",
                        if active { "取消" } else { "" },
                        t,
                        false,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(state) = v.env.tools.get_mut(&key)
                            && let Some(t) = state.files.ticket.as_ref().filter(|t| t.id == token)
                        {
                            if matches!(t.state, State::Active { .. }) {
                                t.cancel()
                            } else {
                                state.files.ticket = None
                            }
                            cx.notify();
                        }
                    })),
                )
                .into_any_element(),
        )
    }
}
