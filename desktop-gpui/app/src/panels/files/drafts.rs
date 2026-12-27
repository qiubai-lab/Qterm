//! Only the last confirmed snapshot can serve as the base for a text edit.
use super::{Editor, Files, Workbench, preview::Preview};
use crate::{dialogs::Dialog, workspace::model};
use gpui::Context;
use qterm_client::{Client, Error};
use qterm_core::domain::{files::MAX_TEXT_FILE_BYTES, workspace::LayoutNode};
use qterm_protocol::files::{Entry, Text};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
struct Stamp(Uuid, u64, String, bool);
#[derive(Default)]
pub struct Draft {
    pub token: Option<Uuid>,
    pub loaded: bool,
    pub error: Option<String>,
    revision: Option<u64>,
    sent: Option<Stamp>,
    base: Option<Arc<Value>>,
}
impl Files {
    fn stamp(&self) -> Option<Stamp> {
        self.editor
            .as_ref()
            .map(|e| Stamp(e.id, e.buffer.version, e.revision.clone(), e.editing))
            .or_else(|| {
                self.image
                    .as_ref()
                    .map(|p| Stamp(p.id, 0, String::new(), false))
            })
    }
    pub fn unsent(&self) -> bool {
        self.draft.revision.is_some() && self.draft.sent != self.stamp()
    }
    pub fn paused(&mut self) {
        self.draft.token = None;
        self.draft.loaded = false;
        self.draft.error = None;
    }
    fn snapshot(&self) -> Value {
        match &self.editor {
            Some(e) => {
                json!({"entry":e.entry,"kind":e.kind(),"mode":if e.editing {"edit"} else {"preview"},"loading":false,"error":"",
                "content":e.buffer.text,"original":e.buffer.original,"revision":e.revision,"imageUrl":""})
            }
            None => self.image.as_ref().map_or(Value::Null, |p| {
                json!({"entry":p.entry,
                "kind":"image","mode":"preview","loading":false,"error":"","content":"",
                "original":"","revision":"","imageUrl":""})
            }),
        }
    }
    fn restore(&mut self, revision: u64, value: Value) -> Result<(), String> {
        if self.unsent() || self.dirty() {
            if self.draft.revision == Some(revision) {
                self.draft.loaded = true;
                return Ok(());
            }
            if self.snapshot() != value {
                return Err("服务端草稿有新版本。当前草稿仍保留，请先保存文件再处理。".into());
            }
        }
        if self.draft.revision != Some(revision) {
            let mut image = None;
            let mut editor = None;
            if !value.is_null() {
                let parse = || "无法读取旧草稿，已禁止自动覆盖".to_owned();
                let entry: Entry =
                    serde_json::from_value(value["entry"].clone()).map_err(|_| parse())?;
                if entry.is_directory || entry.path.is_empty() {
                    return Err(parse());
                }
                if value["kind"] == "image" {
                    image = Some(Preview {
                        id: Uuid::new_v4(),
                        entry,
                        picture: None,
                    });
                } else {
                    let content = value["content"].as_str().ok_or_else(parse)?;
                    let original = value["original"].as_str().ok_or_else(parse)?.to_owned();
                    let revision = value["revision"].as_str().ok_or_else(parse)?.to_owned();
                    if (content.len().max(original.len()) as u64) > MAX_TEXT_FILE_BYTES {
                        return Err(parse());
                    }
                    let mut doc = Editor::new(
                        entry,
                        Text {
                            content: content.into(),
                            revision,
                            size: content.len() as u64,
                            modified_at: None,
                        },
                    );
                    doc.buffer.original = original;
                    doc.set_editing(value["mode"] != "preview");
                    editor = Some(doc);
                }
            }
            self.input = None;
            self.editor = editor;
            self.image = image;
        }
        self.draft.base = Some(Arc::new(value));
        self.draft.sent = self.stamp();
        self.draft.revision = Some(revision);
        self.draft.loaded = true;
        Ok(())
    }
}

async fn load(c: &Client, path: &str) -> Result<(u64, Value), String> {
    let mut response = c.get(path).await.map_err(|e| e.to_string())?;
    let revision = response["revision"].as_u64().ok_or("服务端草稿缺少版本")?;
    let value = response
        .get_mut("value")
        .ok_or("服务端草稿缺少内容")?
        .take();
    Ok((revision, value))
}

impl Workbench {
    pub fn sync_drafts(&mut self, cx: &mut Context<Self>) {
        for env in std::iter::once(&mut self.env).chain(&mut self.parked) {
            let Some(server) = &env.remote else { continue };
            if env.locked {
                continue;
            }
            for (id, tool) in &mut env.tools {
                let files = &mut tool.files;
                let read = !files.draft.loaded;
                if files.draft.token.is_some()
                    || files.draft.error.is_some()
                    || (!read && !files.unsent())
                {
                    continue;
                }
                let Some(LayoutNode::Files { profile_id, .. }) = model::lookup(&env.doc, id) else {
                    continue;
                };
                let Ok(scope) = server.client.scope() else {
                    continue;
                };
                let key = format!("{id}:{}", profile_id.as_deref().unwrap_or("local"));
                let client = server.client.clone();
                let host = self.host.handle.clone();
                let block = id.clone();
                let environment = env.id;
                let token = Uuid::new_v4();
                files.draft.token = Some(token);
                cx.spawn(async move |this, cx| {
                    let mut sent = None;
                    let mut sent_base = None;
                    let result = if read {
                        let job = host.spawn(async move {
                            load(&client, &format!("/runtime/panes/{key}")).await
                        });
                        job.await
                            .unwrap_or_else(|_| Err("草稿读取失败".into()))
                            .map(|(rev, value)| (rev, Some(value)))
                    } else {
                        cx.background_executor()
                            .timer(Duration::from_millis(180))
                            .await;
                        let Ok(Some((revision, version, value, base))) = this.update(cx, |v, _| {
                            let f = &v.environment(environment)?.tools.get(&block)?.files;
                            if f.draft.token != Some(token) || scope.is_cancelled() {
                                return None;
                            }
                            Some((
                                f.draft.revision?,
                                f.stamp(),
                                Arc::new(f.snapshot()),
                                f.draft.base.clone(),
                            ))
                        }) else {
                            return;
                        };
                        sent = version;
                        sent_base = Some(value.clone());
                        let request_scope = scope.clone();
                        let job = host.spawn(async move {
                            client
                                .save_draft(&request_scope, &key, revision, base.as_deref(), &value)
                                .await
                        });
                        job.await
                            .unwrap_or(Err(Error::Disconnected))
                            .map(|rev| (rev, None))
                            .map_err(|e| match e {
                                Error::Server { status: 409, .. } => {
                                    "服务器草稿已有新版本，当前草稿仍保留".into()
                                }
                                _ => e.to_string(),
                            })
                    };
                    let _ = this.update(cx, |v, cx| {
                        let Some(t) = v
                            .environment(environment)
                            .and_then(|e| e.tools.get_mut(&block))
                        else {
                            return;
                        };
                        let f = &mut t.files;
                        if f.draft.token != Some(token) {
                            return;
                        }
                        f.draft.token = None;
                        if scope.is_cancelled() {
                            return;
                        }
                        let applied = result.and_then(|(rev, remote)| match remote {
                            Some(data) => f.restore(rev, data),
                            None => {
                                f.draft.revision = Some(rev);
                                f.draft.sent = sent;
                                f.draft.base = sent_base;
                                Ok(())
                            }
                        });
                        if let Err(err) = applied {
                            f.draft.error = Some(err)
                        }
                        cx.notify();
                    });
                })
                .detach()
            }
        }
    }

    pub fn draft_problem(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(state) = self.env.tools.get(&id) else {
            return;
        };
        let Some(msg) = state.files.draft.error.clone() else {
            return;
        };
        let retry = id.clone();
        let copy = id.clone();
        self.show(
            Dialog::new("草稿尚未同步")
                .description(msg)
                .action("refresh", "重试同步", move |v, _, _, cx| {
                    if let Some(t) = v.env.tools.get_mut(&retry) {
                        t.files.paused();
                        cx.notify()
                    }
                })
                .action("copy", "复制本机草稿", move |v, _, _, cx| {
                    if let Some(doc) = v.env.tools.get(&copy).and_then(|t| t.files.editor.as_ref())
                    {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                            doc.buffer.text.clone(),
                        ))
                    }
                })
                .action(
                    "back",
                    "放弃本机草稿，重新读取服务端内容",
                    move |v, _, _, cx| {
                        if let Some(t) = v.env.tools.get_mut(&id) {
                            t.files.editor = None;
                            t.files.image = None;
                            t.files.draft = Draft::default();
                            cx.notify()
                        }
                    },
                ),
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmed_snapshot_restores_and_does_not_replace_a_newer_local_edit() {
        let mut f = Files::default();
        let data = json!({"entry":{"path":"/doc","name":"doc","isDirectory":false,"isSymlink":false,"size":3},"kind":"text","mode":"edit","original":"abc","revision":"r","content":"draft"});
        f.restore(2, data.clone()).unwrap();
        assert!(f.dirty());
        assert!(!f.unsent());
        assert_eq!(f.snapshot()["content"], "draft");
        f.paused();
        assert!(f.restore(3, Value::Null).is_err());
        assert_eq!(f.snapshot()["content"], "draft");
        f.restore(2, data.clone()).unwrap();
        f.editor.as_mut().unwrap().buffer.replace("一").unwrap();
        assert!(f.unsent());
        assert!(f.restore(3, data).is_err());
        assert_eq!(f.snapshot()["content"], "一draft");
        f.restore(3, f.snapshot()).unwrap();
        assert!(!f.unsent());
    }
    #[test]
    fn markdown_preview_search_and_mode_switch_do_not_replace_source_or_draft() {
        let mut f = Files::default();
        let source = "# 标题\n[文档](https://example.org) · 文档";
        let data = json!({"entry":{"path":"/README.md","name":"README.md","isDirectory":false,"isSymlink":false,"size":45},"kind":"markdown","mode":"preview","original":"older","revision":"r","content":source});
        f.restore(7, data).unwrap();
        assert!(f.dirty());
        let editor = f.editor.as_mut().unwrap();
        assert!(!editor.editing);
        editor.search = "example.org".into();
        assert!(!editor.find_match(false, true));
        editor.search = "文档".into();
        assert!(editor.find_match(false, true));
        assert_eq!(editor.match_label(), "1 / 2");
        assert!(editor.find_match(true, false));
        assert_eq!(editor.match_label(), "2 / 2");
        assert_eq!(editor.buffer.text, source);
        assert!(!f.unsent());
        f.editor.as_mut().unwrap().set_editing(true);
        assert!(f.unsent());
        let snapshot = f.snapshot();
        assert_eq!(snapshot["kind"], "markdown");
        assert_eq!(snapshot["mode"], "edit");
        assert_eq!(snapshot["content"], source);
        assert_eq!(snapshot["original"], "older");
    }
    #[test]
    fn retained_picture_is_a_reference_until_an_explicit_open() {
        let mut f = Files::default();
        let data = json!({"entry":{"path":"/a.png","name":"a.png","isDirectory":false,"isSymlink":false,"size":5},
            "kind":"image","imageUrl":"https://example.org/picture"});
        f.restore(5, data).unwrap();
        assert!(f.image.as_ref().unwrap().picture.is_none());
        assert!(!f.unsent());
        assert_eq!(f.snapshot()["imageUrl"], "");
        f.image = None;
        assert!(f.unsent());
        assert_eq!(f.snapshot(), Value::Null);
    }
}
