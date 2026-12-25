use super::view::bytes;
use crate::{dialogs::Dialog, popover::Popover, ui::tool, workbench::Workbench, workspace::model};
use gpui::{prelude::*, *};
use qterm_protocol::files::Entry;
use qterm_runtime::tools::transfers::{Plan, State};
use std::{path::PathBuf, time::Duration};

fn progress(done: u64, total: u64) -> Option<f32> {
    (total != 0).then(|| (done.min(total) as f64 / total as f64) as f32)
}

impl Workbench {
    pub(super) fn supports_transfer(&self, id: &str) -> bool {
        self.env.remote.is_some()
            || model::lookup(&self.env.doc, id)
                .is_some_and(|n| super::super::binding(n).0.is_some())
    }
    pub(super) fn select_upload(&mut self, id: String, folder: String, cx: &mut Context<Self>) {
        let mut menu = Popover::new(self.last_pointer)
            .title("上传到当前目录")
            .width(180.);
        for (dir, name, glyph) in [(false, "上传文件…", "file"), (true, "上传文件夹…", "files")]
        {
            let id = id.clone();
            let folder = folder.clone();
            menu = menu.item(glyph, name, move |v, _, cx| {
                v.pick_paths(dir, true, cx, move |v, paths, cx| {
                    v.confirm_upload(id, folder, paths, cx)
                })
            });
        }
        self.open_popover(menu, cx)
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
        self.show(
            Dialog::new("确认上传？")
                .subtitle(format!("{target} · {title}"))
                .description(format!(
                    "将上传所选的 {} 项到以下目录。若存在同名文件可能会被覆盖。",
                    paths.len()
                ))
                .detail_card(folder.clone())
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .primary_action("upload", "开始上传", move |v, _, _, cx| {
                    v.begin_transfer(id, Plan::Upload { paths, folder }, cx)
                }),
            cx,
        )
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
        state.files.transfer_label = match &plan {
            Plan::Upload { paths, .. } => format!("上传 {} 项", paths.len()),
            Plan::Download { path, .. } => {
                format!("下载 {}", path.rsplit(['/', '\\']).next().unwrap_or(path))
            }
        };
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
        let label = &self.env.tools[id].files.transfer_label;
        let (title, active, color, fraction) = match &ticket.state {
            State::Active { done, total } => {
                let fraction = progress(*done, *total);
                let detail = fraction.map_or_else(
                    || bytes(*done),
                    |n| format!("{:.1}%  {} / {}", n * 100., bytes(*done), bytes(*total)),
                );
                (format!("{label} · {detail}"), true, t.text, fraction)
            }
            State::Complete => (format!("{label} · 已完成"), false, t.accent, Some(1.)),
            State::Cancelled => (format!("{label} · 已取消"), false, t.muted, None),
            State::Failed(msg) => (format!("{label} · {msg}"), false, t.danger, None),
        };
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .px_2()
                .text_size(px(12.))
                .gap_2()
                .bg(rgb(t.raised))
                .text_color(rgb(color))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .py_1()
                        .child(
                            div()
                                .id(SharedString::from(format!("transfer-{id}")))
                                .truncate()
                                .tooltip(crate::ui::tip(title.clone(), t))
                                .child(title),
                        )
                        .when_some(fraction, |d, n| {
                            d.child(
                                div()
                                    .w_full()
                                    .h(px(3.))
                                    .rounded(px(2.))
                                    .bg(rgb(t.subtle))
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(n))
                                            .rounded(px(2.))
                                            .bg(rgb(t.accent)),
                                    ),
                            )
                        }),
                )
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

#[cfg(test)]
mod tests {
    use super::progress;
    #[test]
    fn unknown_total_is_not_a_percentage_and_progress_is_clamped() {
        assert_eq!(progress(99, 0), None);
        assert_eq!(progress(25, 100), Some(0.25));
        assert_eq!(progress(u64::MAX, 1), Some(1.));
    }
}
