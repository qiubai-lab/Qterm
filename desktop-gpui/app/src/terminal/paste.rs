use super::{Pane, input};
use crate::{dialogs::Dialog, workbench::Workbench};
use gpui::Context;
use qterm_client::Scope;
use qterm_runtime::{
    Reservation,
    paste::{self, Payload, Target},
};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::watch;
use uuid::Uuid;

mod status;
pub(crate) use status::Status;

pub struct Flight {
    id: Uuid,
    generation: Uuid,
    slot: Option<Reservation>,
    cancel: Scope,
}
impl Drop for Flight {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl Workbench {
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        self.paste_paths(None, cx)
    }
    pub fn paste_paths(&mut self, paths: Option<Vec<PathBuf>>, cx: &mut Context<Self>) {
        if self.pasting.is_some() {
            return self.message("请先完成或取消上一次粘贴", cx);
        }
        if self.env.locked {
            return;
        }
        let Some(session) = self.terminal() else {
            return;
        };
        let id = Uuid::new_v4();
        let slot = match session.reserve_input() {
            Ok(s) => s,
            Err(e) => return self.message(e, cx),
        };
        let generation = session.generation;
        let block = self.env.active().to_owned();
        if let Some(pane) = self.env.panes.get_mut(&block) {
            pane.paste_status = None;
        }
        let cache = self.host.root.join("cache/clipboard");
        self.pasting = Some(Flight {
            id,
            generation,
            slot: Some(slot),
            cancel: Scope::new(),
        });
        cx.notify();
        let job = self.host.handle.spawn(paste::read(cache, paths));
        cx.spawn(async move |this, cx| {
            let payload = job.await.unwrap_or_else(|_| Err("剪贴板任务中断".into()));
            let _ = this.update(cx, |v, cx| {
                if !v.valid_paste(id) {
                    return;
                }
                if !v.dialogs.is_empty() {
                    v.pasting = None;
                    return;
                }
                match payload {
                    Ok(Payload::Text(text)) if text.len() > 4 * 1024 * 1024 => {
                        v.pasting = None;
                        v.message("一次最多粘贴 4 MiB", cx)
                    }
                    Ok(Payload::Text(text)) if input::confirm_paste(&text) => {
                        let msg = format!(
                            "剪贴板包含 {} 行、{} 个字符。确认后发送到当前终端。",
                            text.replace("\r\n", "\n").split(['\r', '\n']).count(),
                            text.encode_utf16().count()
                        );
                        v.show(
                            Dialog::new("确认粘贴")
                                .description(msg)
                                .footer()
                                .action("close", "取消", |v, _, _, _| v.pasting = None)
                                .primary_action("copy", "粘贴到终端", move |v, _, _, cx| {
                                    v.commit_paste(id, &text, cx);
                                })
                                .cancel(|v, _, _, _| v.pasting = None),
                            cx,
                        )
                    }
                    Ok(Payload::Text(text)) => {
                        v.commit_paste(id, &text, cx);
                    }
                    Ok(Payload::Files(files)) => v.stage_files(id, files, cx),
                    Ok(Payload::Empty) => v.pasting = None,
                    Err(e) => {
                        v.pasting = None;
                        v.message(e, cx)
                    }
                }
                cx.notify()
            });
        })
        .detach();
    }
    fn valid_paste(&mut self, id: Uuid) -> bool {
        let Some(f) = self.pasting.as_ref().filter(|f| f.id == id) else {
            return false;
        };
        if self.env.locked
            || self.terminal().is_none_or(|s| s.generation != f.generation)
            || f.slot.as_ref().is_none_or(Reservation::is_closed)
        {
            self.pasting = None;
            return false;
        }
        true
    }
    fn commit_paste(&mut self, id: Uuid, text: &str, cx: &mut Context<Self>) -> bool {
        if !self.valid_paste(id) {
            return false;
        }
        let bracketed = self.env.pane().map(Pane::modes).is_some_and(|m| m.paste);
        let Some(slot) = self.pasting.take().and_then(|mut f| f.slot.take()) else {
            return false;
        };
        if let Err(e) = slot.commit(input::paste(text, bracketed)) {
            self.message(e, cx);
            return false;
        }
        cx.notify();
        true
    }
    fn stage_files(&mut self, id: Uuid, files: paste::Files, cx: &mut Context<Self>) {
        if !self.valid_paste(id) {
            return;
        }
        let Some(session) = self.terminal().and_then(|s| s.status().session_id) else {
            self.pasting = None;
            return self.message("无法确认终端会话", cx);
        };
        let target = if let Some(c) = self.remote_client() {
            let Ok(scope) = c.scope() else {
                self.pasting = None;
                return;
            };
            Target::Server(c, session, scope)
        } else if self.env.pane().is_some_and(|p| p.local) {
            Target::Local
        } else {
            Target::Ssh(self.host.clone(), session)
        };
        let env = self.env.id;
        let block = self.env.active().to_owned();
        let cancel = self.pasting.as_ref().unwrap().cancel.clone();
        let remote = !matches!(target, Target::Local);
        self.env.panes.get_mut(&block).unwrap().paste_status =
            Some(Status::new(id, files.summary().into(), remote));
        let (tx, mut rx) = watch::channel(None);
        let started = Instant::now();
        let mut job = self.host.handle.spawn(files.stage(
            target,
            cancel.clone(),
            Arc::new(move |sent, total| {
                tx.send_replace(Some((sent, total, started.elapsed())));
            }),
        ));
        cx.spawn(async move |this, cx| {
            // Coalesce chunk callbacks without delaying short pastes. The pane
            // owns one status throughout preparation, transfer and dismissal.
            let result = loop {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => break None,
                    result = &mut job => break Some(result.unwrap_or_else(|_| Err("暂存中断".into()))),
                    _ = cx.background_executor().timer(Duration::from_millis(100)) => {}
                }
                if !matches!(this.update(cx, |v, cx| {
                    if !v.valid_paste(id) {
                        return false;
                    }
                    if rx.has_changed().unwrap_or(false)
                        && let Some((sent, total, elapsed)) = *rx.borrow_and_update()
                        && let Some(status) = v.env.panes.get_mut(&block).and_then(|p| p.paste_status.as_mut())
                    {
                        status.update(sent, total, elapsed);
                        cx.notify();
                    }
                    true
                }), Ok(true)) {
                    break None;
                }
            };
            let pasted = this.update(cx, |v, cx| {
                let Some(result) = result.filter(|_| v.valid_paste(id)) else { return false };
                let staged = match result {
                    Ok(staged) => staged,
                    Err(e) => {
                        v.pasting = None;
                        v.message(e, cx);
                        return false;
                    }
                };
                if !v.commit_paste(id, &staged.text, cx) {
                    return false;
                }
                staged.accepted();
                if let Some(status) = v.env.panes.get_mut(&block).and_then(|p| p.paste_status.as_mut()) {
                    status.finish(*rx.borrow());
                }
                true
            });
            if matches!(pasted, Ok(true)) {
                cx.background_executor()
                    .timer(Duration::from_millis(crate::design::motion::NOTICE_DISMISS_INFO_MS))
                    .await;
            }
            let _ = this.update(cx, |v, cx| {
                if let Some(pane) = v.environment(env).and_then(|e| e.panes.get_mut(&block))
                    && pane.paste_status.as_ref().is_some_and(|s| s.id == id)
                {
                    pane.paste_status = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
