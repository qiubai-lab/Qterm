//! Session events are already ordered by the parser. Apply the device policy
//! immediately before crossing into the OS, including for parked environments.
use crate::{
    workbench::{Environment, Workbench},
    workspace::model,
};
use gpui::{ClipboardItem, Context, SystemNotification};
use qterm_core::{
    application::notification_service::attention_message,
    domain::workspace::{LayoutNode, Workspace},
};
use qterm_runtime::{
    Alert,
    notifications::{Change, Preferences},
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Default)]
pub struct Notifications {
    pub preferences: Preferences,
    saving: bool,
    last: Option<Instant>,
    // Smoke tests record only the destination, never the notification text.
    pub(crate) smoke_delivery: Option<Uuid>,
}

#[derive(Default)]
pub struct Recent(Option<(u64, Instant)>);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Focus {
    Terminal,
    Visible,
    Background,
}

impl Focus {
    // Only the selected workspace in the foreground window is visible. A
    // parked server may even have the same block IDs as the current server.
    fn for_pane(visible: Option<&Workspace>, id: &str, dialog_open: bool) -> Self {
        let Some(workspace) = visible else {
            return Self::Background;
        };
        if workspace.active_block_id == id && !dialog_open {
            Self::Terminal
        } else if model::all(&workspace.layout)
            .iter()
            .any(|node| model::key(node) == id)
        {
            Self::Visible
        } else {
            Self::Background
        }
    }
}

#[derive(Clone, Copy)]
struct Destination {
    current: bool,
    locked: bool,
    focus: Focus,
}

impl Notifications {
    pub fn load(root: &std::path::Path, warning: &mut Option<String>) -> Self {
        let (preferences, failed) = Preferences::load(root);
        if failed {
            warning.get_or_insert("无法读取部分通知设置，已关闭对应选项".into());
        }
        Self {
            preferences,
            ..Self::default()
        }
    }

    // Unread state survives OS permission errors. Clipboard writes from an
    // inactive environment must never replace a user's local clipboard.
    fn route(
        &mut self,
        to: Destination,
        recent: &mut Recent,
        unread: &mut bool,
        alerts: impl Iterator<Item = Alert>,
        mut deliver: impl FnMut(Alert),
    ) {
        for event in alerts {
            if to.locked {
                continue;
            }
            match event {
                Alert::Clipboard(text) if to.current => deliver(Alert::Clipboard(text)),
                Alert::Attention(text)
                    if self.preferences.enabled && to.focus != Focus::Terminal =>
                {
                    *unread = true;
                    if to.focus == Focus::Background && self.allow(recent, &text, Instant::now()) {
                        deliver(Alert::Attention(text));
                    }
                }
                _ => {}
            }
        }
    }

    fn allow(&mut self, recent: &mut Recent, message: &str, now: Instant) -> bool {
        if self
            .last
            .is_some_and(|t| now.duration_since(t) < Duration::from_secs(2))
        {
            return false;
        }
        // Avoid retaining arbitrary terminal text after dispatch.
        let mut hash = DefaultHasher::new();
        message.hash(&mut hash);
        let value = hash.finish();
        if recent
            .0
            .is_some_and(|(v, t)| v == value && now.duration_since(t) < Duration::from_secs(5))
        {
            return false;
        }
        self.last = Some(now);
        recent.0 = Some((value, now));
        true
    }
}

fn title(env: &Environment, id: &str) -> String {
    for workspace in &env.doc.workspaces {
        for node in model::all(&workspace.layout) {
            if model::key(node) == id {
                let source = match node {
                    LayoutNode::Terminal { profile_id, .. } => env.label(profile_id),
                    _ => "Qterm".into(),
                };
                return format!("{source} · {}", workspace.name);
            }
        }
    }
    "Qterm".into()
}

impl Workbench {
    pub(super) fn consume_session_events(
        &mut self,
        env_id: Uuid,
        id: &str,
        generation: Uuid,
        cx: &mut Context<Self>,
    ) {
        let current = self.env.id == env_id;
        let env = if current {
            &mut self.env
        } else if let Some(parked) = self.parked.iter_mut().find(|e| e.id == env_id) {
            parked
        } else {
            return;
        };
        let Some(pane) = env.panes.get_mut(id) else {
            return;
        };
        let Some(session) = &pane.session else { return };
        if session.generation != generation {
            return;
        }
        pane.damaged = true;
        // A parked environment or hidden split has no visible grid to
        // invalidate. Only wake its tab on a change of activity.
        let running = session.task_running();
        if pane.task_running != running {
            pane.task_running = running;
            cx.notify();
        }
        let mut alerts = session.alerts().peekable();
        if alerts.peek().is_none() {
            return;
        }
        // A selected placeholder is not a focused terminal. Use the actual
        // input window even when its source workspace is parked.
        let focus = if let Some(window) = pane.floating {
            match window.read(cx) {
                Ok(view) if view.active && view.dialogs.is_empty() => Focus::Terminal,
                Ok(view) if view.active => Focus::Visible,
                _ => Focus::Background,
            }
        } else {
            let visible = (self.active && current).then(|| model::current(&env.doc));
            Focus::for_pane(visible, id, !self.dialogs.is_empty())
        };
        let mut send = None;
        let had_unread = pane.unread;
        self.notifications.route(
            Destination {
                current,
                locked: env.locked,
                focus,
            },
            &mut pane.recent,
            &mut pane.unread,
            alerts,
            |event| match event {
                Alert::Clipboard(text) if !self.smoke => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text))
                }
                Alert::Clipboard(_) => {}
                Alert::Attention(text) => send = Some(text),
            },
        );
        if had_unread != pane.unread {
            cx.notify();
        }
        if let Some(text) = send {
            if self.smoke {
                self.notifications.smoke_delivery = Some(generation);
                return;
            }
            let message =
                attention_message(&title(env, id), &text, self.notifications.preferences.body);
            cx.show_system_notification(SystemNotification {
                tag: format!("qterm-{generation}").into(),
                title: message.title.into(),
                body: message.body.into(),
                actions: Vec::new(),
            });
        }
    }

    pub(crate) fn save_notifications(&mut self, change: Change, cx: &mut Context<Self>) {
        if self.notifications.saving {
            return self.message("正在保存通知设置", cx);
        }
        self.notifications.saving = true;
        let root = self.host.root.clone();
        let job = self.host.handle.spawn_blocking(move || change.save(&root));
        // These are device settings. Keep them and the on-disk state in sync
        // even when a different environment is selected while saving.
        cx.spawn(async move |this, cx| {
            let success = matches!(job.await, Ok(Ok(())));
            let _ = this.update(cx, |v, cx| {
                v.notifications.saving = false;
                if success {
                    change.apply(&mut v.notifications.preferences);
                    if let Change::Enabled(on) = change {
                        v.notifications.last = None;
                        for env in std::iter::once(&mut v.env).chain(&mut v.parked) {
                            for pane in env.panes.values_mut() {
                                if let Some(session) = &pane.session {
                                    session.set_notifications(on);
                                }
                                pane.unread = false;
                                pane.recent = Recent::default();
                            }
                        }
                    }
                }
                if !v.env.locked {
                    let message = if success {
                        "已保存通知设置"
                    } else {
                        "保存通知设置失败"
                    };
                    if let Some(ed) = v
                        .dialogs
                        .last_mut()
                        .and_then(|d| d.settings_editor.as_mut())
                    {
                        ed.set_feedback(message, !success);
                    } else {
                        v.message(message, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests;
