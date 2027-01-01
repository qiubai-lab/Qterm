mod actions;
pub mod attention;
pub(crate) mod floating;
pub(crate) mod header;
pub mod input;
mod links;
pub mod paint;
pub mod paste;
mod pointer;
mod protocol;
mod refresh;
mod view;

use crate::{
    workbench::Workbench,
    workspace::model::{self, Action},
};
use gpui::{ClipboardItem, Context};
use paint::GridBox;
pub use pointer::Selection;
use qterm_core::domain::workspace::LayoutNode;
use qterm_runtime::{Edit, Session, SessionView, Target};
use qterm_terminal::{ActivityProtocol, Frame, Modes, Size};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

type SearchDisplay = (String, (usize, usize));

pub(crate) const GRID_PADDING_Y: f32 = 5.;

#[derive(Default)]
pub struct Pane {
    pub session: Option<Session>,
    /// Only populated on the layout owner while the terminal is detached.
    pub floating: Option<gpui::WindowHandle<Workbench>>,
    /// Refresh placeholder tools on connection changes, not on every PTY frame.
    pub(crate) tools_ready: bool,
    /// Only populated on the floating surface, which cannot stop a session.
    pub(crate) borrowed: Option<SessionView>,
    pub grid: Option<GridBox>,
    pub frame: Option<Arc<Frame>>,
    pub unread: bool,
    pub(crate) task_running: bool,
    pub search: Option<crate::dialogs::Field>,
    pub(crate) search_motion: crate::ui::transition::Presence<SearchDisplay>,
    pub(crate) paste_motion: crate::ui::transition::Presence<paste::Status>,
    pub(crate) paste_status: Option<paste::Status>,
    pub(crate) phase_motion: crate::ui::transition::Presence<qterm_runtime::Phase>,
    pub debounce: Option<Size>,
    pub local: bool,
    pub damaged: bool,
    pub resize_token: u64,
    pub recent: attention::Recent,
    pub scroll: f32,
    pub scroll_reveal: crate::ui::ScrollReveal,
    pub error: Option<String>,
    pub stopping: bool,
}
impl Pane {
    pub(crate) fn viewer(&self) -> Option<&SessionView> {
        if self.floating.is_some() {
            return None;
        }
        self.session_view()
    }

    pub(crate) fn session_view(&self) -> Option<&SessionView> {
        self.borrowed.as_ref().or(self.session.as_deref())
    }

    pub fn modes(&self) -> Modes {
        self.frame.as_ref().map_or_else(Modes::default, |f| f.modes)
    }
    pub fn focus(&self, active: bool) {
        if self.modes().focus
            && let Some(session) = self.viewer()
        {
            let _ = session.write(if active { "\x1b[I" } else { "\x1b[O" });
        }
    }
    pub fn generation(&self) -> Option<Uuid> {
        self.session_view().map(|s| s.generation)
    }
    pub fn selection(&self) -> Option<&str> {
        self.frame
            .as_ref()?
            .selection
            .as_deref()
            .filter(|s| !s.is_empty())
    }
}

impl Workbench {
    /// A restored directory is a launch hint. Only a live OSC report may
    /// authorize inheriting a working directory in a new pane.
    pub(crate) fn current_directory(&self) -> Option<String> {
        if !self.env.settings.terminal.remote_shell_integration_enabled {
            return None;
        }
        // Tools and splits inherit the session's cwd even when its interactive
        // surface belongs to the floating window.
        let status = self.env.pane()?.session_view()?.status();
        if status.phase != qterm_runtime::Phase::Ready {
            return None;
        }
        status
            .cwd
            .filter(|s| !s.trim().is_empty() && !s.contains(['\0', '\r', '\n']) && s.len() <= 4096)
    }
    pub fn clear_unread(&mut self) {
        if self.env.locked || !self.active || !self.dialogs.is_empty() {
            return;
        }
        let id = self.env.active().to_owned();
        if let Some(p) = self.env.panes.get_mut(&id)
            && p.floating.is_none()
        {
            p.unread = false;
        }
    }
    pub fn report_focus(&self, active: bool) {
        if let Some(p) = self.env.pane() {
            p.focus(
                active
                    && !self.env.locked
                    && self.dialogs.is_empty()
                    && self.popover.is_none()
                    && !self.tab_ui.editing(),
            );
        }
    }
    pub fn terminal(&self) -> Option<&SessionView> {
        if !matches!(model::block(&self.env.doc), LayoutNode::Terminal { .. }) {
            return None;
        }
        self.env.pane()?.viewer()
    }
    pub fn send(&mut self, bytes: impl Into<Vec<u8>>, cx: &mut Context<Self>) {
        if self.env.locked {
            return;
        }
        if let Some(s) = self.terminal()
            && let Err(error) = s.write(bytes)
        {
            self.message(error, cx)
        }
    }
    pub fn edit(&self, edit: Edit) {
        if let Some(s) = self.terminal() {
            s.edit(edit);
        }
    }
    pub fn copy(&self, cx: &mut Context<Self>) -> bool {
        if self.env.locked {
            return false;
        }
        if let Some(text) = self.env.pane().and_then(Pane::selection) {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
            true
        } else {
            false
        }
    }
    pub(crate) fn sync_terminal_palette(&mut self, palette: qterm_terminal::Palette) {
        if self.terminal_palette == palette {
            return;
        }
        self.terminal_palette = palette;
        for env in std::iter::once(&mut self.env).chain(&mut self.parked) {
            for pane in env.panes.values_mut() {
                if let Some(session) = &pane.session {
                    session.set_palette(palette);
                    pane.damaged = true;
                }
            }
        }
    }

    pub fn start(&mut self, id: &str, target: Target, size: Size, cx: &mut Context<Self>) {
        self.start_for(
            id,
            target,
            size,
            qterm_runtime::SessionPurpose::Terminal,
            cx,
        );
    }
    pub fn start_for(
        &mut self,
        id: &str,
        target: Target,
        size: Size,
        purpose: qterm_runtime::SessionPurpose,
        cx: &mut Context<Self>,
    ) {
        if id == self.env.active() {
            self.pasting = None;
            if self.dialogs.is_empty() {
                self.marked.abandon();
            }
        }
        self.start_in(self.env.id, id, target, size, purpose, cx);
    }

    // A floating terminal can belong to a parked environment. Its owner
    // remains the sole consumer of session updates, even after reconnect.
    pub(super) fn start_in(
        &mut self,
        env_id: Uuid,
        id: &str,
        target: Target,
        size: Size,
        purpose: qterm_runtime::SessionPurpose,
        cx: &mut Context<Self>,
    ) {
        let host = self.host.clone();
        let palette = self.theme().terminal_palette();
        let Some(env) = self.environment(env_id).filter(|e| !e.locked) else {
            return;
        };
        let previous = env.panes.get(id);
        let mut pane = Pane {
            local: env.remote.is_none() && matches!(target, Target::Local { .. }),
            grid: previous.and_then(|p| p.grid),
            floating: previous.and_then(|p| p.floating),
            ..Default::default()
        };
        let result = env.open_for(&host, id, target, size, purpose, palette);
        match result {
            Ok(session) => {
                session.set_notifications(self.notifications.preferences.enabled);
                for protocol in ActivityProtocol::ALL {
                    session.set_activity_enabled(
                        protocol,
                        self.app_settings.workspace.activity_enabled(protocol),
                    );
                }
                let updates = session.updates();
                let block = id.to_owned();
                let generation = session.generation;
                cx.spawn(async move |this, cx| {
                    let mut refresh = refresh::Refresh::default();
                    while updates.recv().await.is_ok() {
                        let delay = refresh.delay(Instant::now());
                        if !delay.is_zero() {
                            cx.background_executor().timer(delay).await;
                        }
                        refresh.sent(Instant::now());
                        while updates.try_recv().is_ok() {}
                        if this
                            .update(cx, |view, cx| {
                                view.consume_session_events(env_id, &block, generation, cx);
                                view.refresh_floating(env_id, &block, generation, cx);
                                if view.env.id == env_id {
                                    view.receive(&block, generation, cx);
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .detach();
                pane.session = Some(session);
            }
            Err(error) => pane.error = Some(error.to_string()),
        }
        if let Some(env) = self.environment(env_id) {
            env.panes.insert(id.to_owned(), pane);
        }
        cx.notify();
    }

    fn receive(&mut self, id: &str, generation: Uuid, cx: &mut Context<Self>) {
        let visible = !self.env.locked
            && model::all(&model::current(&self.env.doc).layout)
                .iter()
                .any(|n| model::key(n) == id);
        let Some(pane) = self.env.panes.get_mut(id) else {
            return;
        };
        let Some(session) = &pane.session else { return };
        if session.generation != generation {
            return;
        }
        pane.damaged = true;
        if pane.floating.is_none()
            && let Some(warning) = session.take_warning()
        {
            self.notice = Some(warning)
        }
        let status = session.status();
        let ready = status.phase == qterm_runtime::Phase::Ready;
        let redraw = visible && (pane.floating.is_none() || ready != pane.tools_ready);
        pane.tools_ready = ready;
        if self.env.settings.terminal.remote_shell_integration_enabled
            && let Some(cwd) = status
                .cwd
                .filter(|s| !s.contains('\0') && s.len() <= 4096 && !s.is_empty())
        {
            let previous = self
                .env
                .doc
                .workspaces
                .iter()
                .flat_map(|w| model::all(&w.layout))
                .find(|n| model::key(n) == id);
            if matches!(previous,Some(LayoutNode::Terminal{restore_directory,..}) if restore_directory.as_deref()!=Some(cwd.as_str()))
            {
                self.change(Action::Directory(id.to_owned(), Some(cwd)), cx);
            }
        }
        if redraw {
            cx.notify();
        }
    }

    pub fn measured(&mut self, id: &str, grid: GridBox, cx: &mut Context<Self>) {
        if self.env.locked
            || self.env.panes.get(id).is_some_and(|p| p.floating.is_some())
            || grid.bounds.size.width < gpui::px(24.)
            || grid.bounds.size.height < grid.height
        {
            return;
        }
        let mut size = grid.size();
        if self.env.remote.is_some() {
            size = Size::new(size.columns.min(500), size.rows.min(300));
        }
        if self.owner.is_none() && !self.env.panes.contains_key(id) {
            let node = model::all(&model::current(&self.env.doc).layout)
                .into_iter()
                .find(|n| model::key(n) == id);
            if let Some(LayoutNode::Terminal {
                profile_id,
                restore_directory,
                ..
            }) = node
            {
                let target = if let Some(profile_id) = profile_id {
                    Target::Ssh {
                        profile_id: profile_id.clone(),
                        auth: None,
                        directory: restore_directory.clone(),
                    }
                } else {
                    Target::Local {
                        directory: if self.smoke && self.env.remote.is_none() {
                            Some(self.host.root.clone())
                        } else {
                            restore_directory.as_ref().map(Into::into)
                        },
                    }
                };
                self.start(id, target, size, cx);
            }
        }
        let Some(pane) = self.env.panes.get_mut(id) else {
            return;
        };
        pane.grid = Some(grid);
        let Some(session) = pane.viewer() else { return };
        if self.tab_ui.sidebar_animating() || !session.needs_resize(size) {
            if pane.debounce.take().is_some() {
                pane.resize_token = pane.resize_token.wrapping_add(1);
            }
            return;
        }
        if pane.local && cfg!(windows) {
            if pane.debounce == Some(size) {
                return;
            }
            let generation = session.generation;
            pane.debounce = Some(size);
            pane.resize_token = pane.resize_token.wrapping_add(1);
            let token = pane.resize_token;
            let block = id.to_owned();
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    let Some(p) = view.env.panes.get_mut(&block) else {
                        return;
                    };
                    if p.resize_token != token || p.generation() != Some(generation) {
                        return;
                    }
                    p.debounce = None;
                    if view.env.locked {
                        return;
                    }
                    if !p.viewer().is_some_and(|s| s.resize(size)) {
                        cx.notify();
                    }
                });
            })
            .detach();
        } else if !session.resize(size) {
            cx.notify();
        }
    }
}
