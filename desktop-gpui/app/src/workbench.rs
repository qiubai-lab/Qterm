use crate::ime::Preedit;
use crate::{
    dialogs::Dialog,
    terminal::{Pane, Selection},
    theme::Theme,
    workspace::{
        SaveQueue,
        model::{self, Action},
    },
};
use gpui::{App, Context, FocusHandle, Focusable, Window};
use qterm_core::domain::{
    profile::ConnectionProfile,
    workspace::{LayoutNode, WorkspaceDocument},
};
use qterm_runtime::{Desktop, Target};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

const CURSOR_BLINK_INTERVAL: Duration = Duration::from_millis(530);

pub struct Environment {
    pub id: Uuid,
    pub settings: crate::settings::EnvironmentPreferences,
    pub doc: WorkspaceDocument,
    pub panes: HashMap<String, Pane>,
    pub tools: HashMap<String, crate::panels::ToolState>,
    pub queue: Option<SaveQueue>,
    pub profiles: Vec<ConnectionProfile>,
    pub locked: bool,
    pub remote: Option<crate::servers::Remote>,
    pub last_input: Instant,
}
impl Environment {
    pub fn active(&self) -> &str {
        &model::current(&self.doc).active_block_id
    }
    pub fn pane(&self) -> Option<&Pane> {
        self.panes.get(self.active())
    }
    pub fn label(&self, profile: &Option<String>) -> String {
        match profile {
            None if self.remote.is_some() => "服务器终端".into(),
            None => "本地终端".into(),
            Some(id) => self
                .profiles
                .iter()
                .find(|p| p.id().as_str() == id)
                .map(|p| p.name().to_owned())
                .unwrap_or_else(|| "SSH · 连接不可用".into()),
        }
    }
}

pub(crate) struct WindowSetup {
    pub host: Arc<Desktop>,
    pub env: Environment,
    pub owner: Option<gpui::WindowHandle<Workbench>>,
    pub app_settings: crate::settings::AppPreferences,
    pub notifications: crate::terminal::attention::Notifications,
    pub display: crate::platform::display::Preferences,
    pub smoke: bool,
    pub notice: Option<String>,
}

pub struct Workbench {
    pub(crate) owner: Option<gpui::WindowHandle<Workbench>>,
    pub host: Arc<Desktop>,
    pub device_store: qterm_runtime::device_trust::DeviceStore,
    pub display: crate::platform::display::Preferences,
    pub(crate) terminal_palette: qterm_terminal::Palette,
    pub app_settings: crate::settings::AppPreferences,
    pub(crate) settings_queue: std::collections::VecDeque<(Uuid, crate::settings::Setting)>,
    pub(crate) update_check: crate::configuration::UpdateCheckState,
    pub(crate) update_check_seq: u64,
    pub(crate) rail_hover: Option<&'static str>,
    pub env: Environment,
    pub parked: Vec<Environment>,
    pub(crate) remote_tabs: crate::servers::workspaces::RemoteTabs,
    pub(crate) server_login_seq: u64,
    pub server_icon_colors: HashMap<String, u32>,
    pub server_names: HashMap<String, String>,
    pub tab_ui: crate::workspace::tabs::TabUi,
    pub focus_ring: crate::workspace::focus_ring::FocusRing,
    pub stage_motion: crate::workspace::stage::StageMotion,
    pub focus: FocusHandle,
    pub active: bool,
    pub access_epoch: u64,
    pub dialogs: Vec<Dialog>,
    pub closing_dialogs: Vec<Dialog>,
    pub overlay_seq: u64,
    pub scrim: std::rc::Rc<crate::ui::transition::Transition>,
    pub(crate) lock_transition: std::rc::Rc<crate::ui::transition::Transition>,
    pub(crate) lock_backdrop: std::rc::Rc<crate::ui::transition::Transition>,
    pub lock_password: crate::dialogs::Field,
    pub lock_error: Option<String>,
    pub unlock_pending: bool,
    pub popover: Option<crate::popover::Popover>,
    pub closing_popovers: Vec<crate::popover::Popover>,
    pub hover_tip: gpui::Entity<crate::ui::HoverTipOverlay>,
    pub last_pointer: gpui::Point<gpui::Pixels>,
    pub marked: Preedit,
    pub caret: Option<gpui::Bounds<gpui::Pixels>>,
    pub caret_scale: f32,
    pub notice: Option<String>,
    pub notice_seq: u64,
    pub notice_motion: crate::ui::transition::Presence<String>,
    pub notice_hovered: bool,
    pub selection: Option<Selection>,
    pub(crate) field_drag: Option<crate::dialogs::field_line::FieldDrag>,
    pub(crate) password_reveal: Option<crate::dialogs::field_line::FieldLayout>,
    pub editor_selection: Option<uuid::Uuid>,
    pub divider: Option<crate::layout::Divider>,
    pub last_input: Instant,
    pub smoke: bool,
    pub pasting: Option<crate::terminal::paste::Flight>,
    pub notifications: crate::terminal::attention::Notifications,
    pub images: HashMap<gpui::ImageId, Arc<gpui::RenderImage>>,
}

impl Focusable for Workbench {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Workbench {
    pub fn new(
        host: Arc<Desktop>,
        smoke: bool,
        high_contrast: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut notice = None;
        let env_id = Uuid::new_v4();
        let (doc, queue) = match host.workspaces.load() {
            Ok(doc) => {
                let (queue, events) = SaveQueue::local(host.clone());
                Self::track_save(env_id, queue.id, events, cx);
                (doc.unwrap_or_else(model::initial), Some(queue))
            }
            Err(error) => {
                notice = Some(format!("工作区读取失败，已禁止覆盖原文件 · {error}"));
                (model::initial(), None)
            }
        };
        let profiles = host.profiles.list().unwrap_or_else(|error| {
            notice = Some(error.to_string());
            Vec::new()
        });
        let env = Environment {
            id: env_id,
            remote: None,
            last_input: Instant::now(),
            doc,
            settings: crate::settings::EnvironmentPreferences::local(&host, &mut notice),
            panes: HashMap::new(),
            tools: HashMap::new(),
            queue,
            profiles,
            locked: false,
        };
        let notifications =
            crate::terminal::attention::Notifications::load(&host.root, &mut notice);
        let app_settings = crate::settings::AppPreferences::load(&host, &mut notice);
        crate::theme::set_font_preset(app_settings.font_preset);
        Self::start_idle(cx);
        let display = crate::platform::display::Preferences::load(high_contrast);
        display.sync(cx);
        let mut view = Self::for_window(
            WindowSetup {
                host,
                env,
                owner: None,
                app_settings,
                notifications,
                display,
                smoke,
                notice,
            },
            window,
            cx,
        );
        view.restore_remote_tabs();
        if !smoke && view.notice.is_none() {
            let marker = view.host.root.join("device/onboarding-gpui.json");
            if !marker.exists() {
                view.guide(cx);
                view.io(
                    cx,
                    move |_| {
                        use std::io::Write;
                        let mut file =
                            std::fs::File::create_new(marker).map_err(|_| "无法保存引导状态")?;
                        file.write_all(br#"{"schemaVersion":1}"#)
                            .map_err(|_| "无法保存引导状态".to_string())
                    },
                    |_, _, _| {},
                );
            }
        }
        view
    }

    // Input, IME, pointer tracking and overlays belong to each native window.
    // Profile loading, idle locking and layout persistence belong to the owner.
    pub(crate) fn for_window(
        setup: WindowSetup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let WindowSetup {
            host,
            env,
            owner,
            app_settings,
            notifications,
            display,
            smoke,
            notice,
        } = setup;
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        #[cfg(windows)]
        let mut notice = notice;
        #[cfg(windows)]
        let marked = crate::ime::windows::observe(window, cx).unwrap_or_else(|| {
            notice = Some("无法接收输入法结束通知，取消候选词后请检查输入状态".into());
            Preedit::default()
        });
        #[cfg(not(windows))]
        let marked = Preedit::default();
        cx.observe_window_activation(window, |view, window, cx| {
            view.active = window.is_window_active();
            view.report_focus(view.active);
            if view.active {
                view.touch_owner(cx);
                view.display = crate::platform::display::Preferences::load(view.display.manual);
                view.display.sync(cx);
                view.clear_unread();
            } else {
                view.cancel_pointer();
                view.blur_tab_rename(cx);
                view.close_popover(cx);
                crate::ui::clear_hover_tip(&view.hover_tip, cx);
            }
            cx.notify();
        })
        .detach();
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |view, cx| view.request_close(window, cx))
                .unwrap_or(true)
        });
        if !smoke {
            Self::start_cursor_blink(cx);
        }
        let hover_tip = crate::ui::HoverTipOverlay::new(cx);
        Self {
            owner,
            terminal_palette: display
                .apply(app_settings.appearance.theme.into())
                .terminal_palette(),
            display,
            app_settings,
            settings_queue: Default::default(),
            update_check: Default::default(),
            update_check_seq: 0,
            rail_hover: None,
            stage_motion: Default::default(),
            device_store: qterm_runtime::device_trust::DeviceStore::new(&host.root, smoke),
            host,
            tab_ui: Default::default(),
            focus_ring: Default::default(),
            focus,
            access_epoch: 0,
            notifications,
            images: Default::default(),
            pasting: None,
            active: window.is_window_active(),
            env,
            parked: Vec::new(),
            remote_tabs: Default::default(),
            server_login_seq: 0,
            server_icon_colors: HashMap::new(),
            server_names: HashMap::new(),
            notice,
            notice_seq: 0,
            notice_motion: Default::default(),
            notice_hovered: false,
            dialogs: Vec::new(),
            closing_dialogs: Vec::new(),
            overlay_seq: 0,
            scrim: Default::default(),
            lock_transition: Default::default(),
            lock_backdrop: Default::default(),
            lock_password: crate::dialogs::Field::new("主密码", String::new(), true),
            lock_error: None,
            unlock_pending: false,
            popover: None,
            closing_popovers: Vec::new(),
            hover_tip,
            last_pointer: gpui::point(gpui::px(80.), gpui::px(56.)),
            marked,
            caret: None,
            caret_scale: window.scale_factor(),
            divider: None,
            selection: None,
            field_drag: None,
            password_reveal: None,
            editor_selection: None,
            last_input: Instant::now(),
            smoke,
        }
    }

    pub fn theme(&self) -> Theme {
        Theme {
            floating_window: self.owner.is_some(),
            ..self
                .display
                .apply(self.app_settings.appearance.theme.into())
        }
    }
    pub fn message(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        let message = message.into();
        if let Some(form) = self.dialogs.last_mut() {
            form.error = Some(message);
            cx.notify();
            return;
        }
        let is_warn = message.contains("失败")
            || message.contains("错误")
            || message.contains("无法")
            || message.contains("中断")
            || message.contains("未保存")
            || message.contains("拒绝");
        let delay = if is_warn {
            crate::design::motion::NOTICE_DISMISS_WARN_MS
        } else {
            crate::design::motion::NOTICE_DISMISS_INFO_MS
        };
        self.notice_seq = self.notice_seq.wrapping_add(1);
        self.notice_hovered = false;
        self.notice = Some(message);
        self.schedule_notice_dismiss(self.notice_seq, delay, cx);
        cx.notify();
    }

    pub fn schedule_notice_dismiss(&mut self, seq: u64, delay_ms: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(delay_ms))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.notice_seq == seq && v.notice.is_some() && !v.notice_hovered {
                    v.dismiss_notice(cx);
                }
            });
        })
        .detach();
    }

    pub fn dismiss_notice(&mut self, cx: &mut Context<Self>) {
        if self.notice.take().is_some() {
            self.notice_hovered = false;
            cx.notify();
        }
    }

    /// A locked or different environment must not retain outgoing surfaces.
    pub fn clear_overlays(&mut self, cx: &mut Context<Self>) {
        self.unlock_pending = false;
        self.overlay_seq = self.overlay_seq.wrapping_add(1);
        self.dialogs.clear();
        self.closing_dialogs.clear();
        self.scrim = Default::default();
        self.popover = None;
        self.closing_popovers.clear();
        self.notice_motion = Default::default();
        crate::ui::clear_hover_tip(&self.hover_tip, cx);
    }

    pub fn cancel_pointer(&mut self) {
        self.tab_ui.cancel_drag();
        self.field_drag = None;
        self.password_reveal = None;
        self.selection = None;
        self.editor_selection = None;
        self.divider = None;
    }

    pub fn change(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.owner.is_some() || self.protect_edits(&action, cx) {
            return;
        }
        // Only an explicit close may stop an unmounted, matching server
        // session. Orphaned or mismatched entries belong to the inventory.
        let closable: HashSet<String> = self
            .env
            .remote
            .iter()
            .flat_map(|remote| remote.inventory.iter())
            .filter(|(key, item)| {
                model::lookup(&self.env.doc, key)
                    .is_some_and(|node| crate::panels::matches_retained(node, item))
            })
            .map(|(key, _)| key.clone())
            .collect();
        let before = self.env.active().to_owned();
        let replacing = matches!(&action, Action::Replace(_));
        match model::apply(&mut self.env.doc, action) {
            Ok(true) => {
                if replacing || before != self.env.active() {
                    self.pasting = None;
                    self.cancel_pointer();
                    self.marked.abandon();
                    self.caret = None;
                }
                if before != self.env.active() {
                    if let Some(old) = self.env.panes.get(&before) {
                        old.focus(false)
                    }
                    self.report_focus(true);
                    self.clear_unread();
                }
                let ids: HashSet<_> = self
                    .env
                    .doc
                    .workspaces
                    .iter()
                    .flat_map(|w| model::all(&w.layout))
                    .map(model::key)
                    .collect();
                self.env.tools.retain(|id, _| ids.contains(id.as_str()));
                self.env.panes.retain(|id, p| {
                    if ids.contains(id.as_str()) {
                        return true;
                    }
                    if let Some(session) = p.session.take() {
                        Self::watch_termination(session, self.env.id, cx)
                    }
                    false
                });
                self.env.sync_visible_blocks(true);
                if let Some(server) = &mut self.env.remote {
                    let client = server.client.clone();
                    let env = self.env.id;
                    server.inventory.retain(|key, item| {
                        if ids.contains(key.as_str()) || !closable.contains(key) {
                            return true;
                        }
                        let c = client.clone();
                        let sid = item.session_id.clone();
                        let job = self.host.handle.spawn(async move { c.stop(&sid).await });
                        cx.spawn(async move |this, cx| {
                            if !matches!(job.await, Ok(Ok(()))) {
                                let _ = this.update(cx, |v, cx| {
                                    if v.env.id == env {
                                        v.message("无法结束服务端会话，请稍后重试", cx)
                                    }
                                });
                            }
                        })
                        .detach();
                        false
                    });
                }
                self.save();
                cx.notify();
            }
            Ok(false) => {}
            Err(e) => self.message(e, cx),
        }
    }
    pub fn save(&mut self) {
        if let Some(queue) = &mut self.env.queue {
            queue.enqueue(&self.env.doc)
        }
    }

    pub fn reconnect(&mut self, target: Target, cx: &mut Context<Self>) {
        let id = self.env.active().to_owned();
        let size = self
            .env
            .pane()
            .and_then(|p| p.grid)
            .map(|g| g.size())
            .unwrap_or_else(|| qterm_terminal::Size::new(80, 24));
        self.env.panes.remove(&id);
        self.start(&id, target, size, cx);
    }

    pub fn split(
        &mut self,
        direction: qterm_core::domain::workspace::SplitDirection,
        cx: &mut Context<Self>,
    ) {
        let node = model::block(&self.env.doc);
        let (profile, dir) = match node {
            LayoutNode::Terminal { profile_id, .. } => {
                (profile_id.clone(), self.current_directory())
            }
            LayoutNode::Files { profile_id, .. } | LayoutNode::Network { profile_id, .. } => {
                (profile_id.clone(), None)
            }
            _ => (None, None),
        };
        let next = model::terminal(profile, dir);
        self.split_with_auth(next, direction, cx);
    }

    // Only the active progress dialog authorizes a deferred close. Dismissal,
    // a lock or an environment switch invalidates that intent. Save results
    // already notify the view, so there is no polling or timeout-based discard.
    pub fn finish_close(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.dialogs.last().is_some_and(|d| d.close_after_save)
            || std::iter::once(&self.env)
                .chain(&self.parked)
                .filter_map(|env| env.queue.as_ref())
                .any(|q| q.pending() && q.error.is_none())
        {
            return;
        }
        cx.defer_in(window, |v, w, cx| {
            if v.dialogs.last().is_some_and(|d| d.close_after_save) {
                v.dismiss(w, cx);
                if v.request_close(w, cx) {
                    w.remove_window();
                }
            }
        });
    }

    pub fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.owner.is_some() {
            return true;
        }
        if self.dialogs.iter().any(|d| d.close_after_save) {
            return false;
        }
        if let Some(id) = std::iter::once(&self.env)
            .chain(&self.parked)
            .find(|e| {
                e.tools
                    .values()
                    .any(|t| t.files.dirty() || t.files.unsent())
            })
            .map(|e| e.id)
        {
            self.switch(id, cx);
            if self.env.locked {
                self.unlock(cx)
            } else {
                self.message("请先保存正在编辑的文件，或在编辑器中放弃修改", cx)
            }
            return false;
        }
        let pending = std::iter::once(&self.env)
            .chain(&self.parked)
            .filter_map(|env| {
                env.queue
                    .as_ref()
                    .filter(|q| q.pending())
                    .map(|q| (env, q.error.as_deref()))
            })
            .collect::<Vec<_>>();
        if pending.iter().any(|(_, err)| err.is_none()) {
            let mut progress = Dialog::new("正在保存工作区")
                .description("保存完成后将自动退出。")
                .action("back", "取消退出", |_, _, _, _| {});
            progress.close_after_save = true;
            self.show(progress, cx);
            return false;
        }
        if let Some(&(env, Some(error))) = pending.first() {
            self.show(
                Dialog::unsaved_workspace(env, error, self.env.id, pending.len()),
                cx,
            );
            return false;
        }
        self.save_placement(window);
        true
    }

    pub(crate) fn cursor_blink_visible(&self, cx: &App) -> bool {
        self.smoke
            || cx.reduce_motion()
            || !self.marked.is_empty()
            || (self.last_input.elapsed().as_millis() / CURSOR_BLINK_INTERVAL.as_millis())
                .is_multiple_of(2)
    }

    fn start_cursor_blink(cx: &mut Context<Self>) {
        // Keep blinking independent of the display refresh rate. In particular,
        // an uncached file editor need not rebuild every frame to blink.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CURSOR_BLINK_INTERVAL).await;
                let keep = this.update(cx, |view, cx| {
                    if view.active
                        && !view.env.locked
                        && view.dialogs.is_empty()
                        && view.popover.is_none()
                        && !cx.reduce_motion()
                        && (view.tab_ui.editing()
                            || view.env.pane().is_some()
                            || view
                                .env
                                .tools
                                .get(view.env.active())
                                .is_some_and(|t| t.files.editing_text()))
                    {
                        cx.notify();
                    }
                });
                if keep.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn scroll_reveal_mut(
        &mut self,
        env_id: Uuid,
        block_id: &str,
        slot: ScrollSlot,
    ) -> Option<&mut crate::ui::ScrollReveal> {
        let env = self.environment(env_id)?;
        match slot {
            ScrollSlot::Terminal => env.panes.get_mut(block_id).map(|p| &mut p.scroll_reveal),
            ScrollSlot::Files => env
                .tools
                .get_mut(block_id)
                .map(|t| &mut t.files.scroll_reveal),
            ScrollSlot::Editor => env
                .tools
                .get_mut(block_id)
                .map(|t| &mut t.files.editor_scroll_reveal),
            ScrollSlot::GitChanges => env
                .tools
                .get_mut(block_id)
                .map(|t| &mut t.git.changes_scroll_reveal),
            ScrollSlot::GitGraph => env
                .tools
                .get_mut(block_id)
                .map(|t| &mut t.git.graph_scroll_reveal),
            ScrollSlot::Network => env
                .tools
                .get_mut(block_id)
                .map(|t| &mut t.network_editor.scroll_reveal),
        }
    }

    pub fn poke_scroll(&mut self, block_id: String, slot: ScrollSlot, cx: &mut Context<Self>) {
        let env_id = self.env.id;
        let Some(reveal) = self.scroll_reveal_mut(env_id, &block_id, slot) else {
            return;
        };
        let seq = reveal.trigger();
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(
                    crate::design::motion::SCROLLBAR_HOLD,
                ))
                .await;
            let _ = this.update(cx, |v, cx| {
                if let Some(r) = v.scroll_reveal_mut(env_id, &block_id, slot)
                    && r.seq == seq
                {
                    r.visible = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScrollSlot {
    Terminal,
    Files,
    Editor,
    GitChanges,
    GitGraph,
    Network,
}
