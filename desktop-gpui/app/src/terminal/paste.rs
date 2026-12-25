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
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use uuid::Uuid;

pub struct Flight {
    id: Uuid,
    generation: Uuid,
    slot: Option<Reservation>,
    cancel: Scope,
    bytes: Arc<AtomicU64>,
}
impl Drop for Flight {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}
impl Flight {
    pub fn label(&self) -> String {
        let kb = self.bytes.load(Ordering::Relaxed) / 1024;
        if kb == 0 {
            "粘贴中 · Esc 取消".into()
        } else {
            format!("已传输 {kb} KiB · Esc 取消")
        }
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
        let cache = self.host.root.join("cache/clipboard");
        self.pasting = Some(Flight {
            id,
            generation: session.generation,
            slot: Some(slot),
            cancel: Scope::new(),
            bytes: Default::default(),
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
                    Ok(Payload::Files(files)) => {
                        let local = v.env.pane().is_some_and(|p| p.local);
                        let description = if local {
                            format!("将在本机终端插入路径。\n{}", files.summary())
                        } else {
                            let label =
                                v.env
                                    .label(&match crate::workspace::model::block(&v.env.doc) {
                                        qterm_core::domain::workspace::LayoutNode::Terminal {
                                            profile_id,
                                            ..
                                        } => profile_id.clone(),
                                        _ => None,
                                    });
                            format!(
                                "将文件上传到 {} · {}，并在终端插入暂存路径。\n{}",
                                v.env.title(),
                                label,
                                files.summary()
                            )
                        };
                        v.show(
                            Dialog::new("粘贴文件或图片")
                                .description(description)
                                .footer()
                                .action("close", "取消", |v, _, _, _| v.pasting = None)
                                .primary_action(
                                    if local { "copy" } else { "upload" },
                                    if local {
                                        "插入路径"
                                    } else {
                                        "上传并插入路径"
                                    },
                                    move |v, _, _, cx| v.stage_files(id, files, cx),
                                )
                                .cancel(|v, _, _, _| v.pasting = None),
                            cx,
                        )
                    }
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
        let f = self.pasting.as_ref().unwrap();
        let cancel = f.cancel.clone();
        let bytes = f.bytes.clone();
        let mut job = self.host.handle.spawn(files.stage(
            target,
            cancel,
            Arc::new(move |n, _| bytes.store(n, Ordering::Relaxed)),
        ));
        cx.spawn(async move |this, cx| {
            while !job.is_finished() {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                if !matches!(
                    this.update(cx, |v, cx| {
                        cx.notify();
                        v.valid_paste(id)
                    }),
                    Ok(true)
                ) {
                    return;
                }
            }
            let result = (&mut job).await.unwrap_or_else(|_| Err("暂存中断".into()));
            let _ = this.update(cx, |v, cx| {
                if !v.valid_paste(id) {
                    return;
                }
                match result {
                    Ok(staged) => {
                        if v.commit_paste(id, &staged.text, cx) {
                            staged.accepted()
                        }
                    }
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
}
