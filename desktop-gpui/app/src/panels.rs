pub(crate) mod files;
mod folder_navigation;
pub(crate) mod git;
mod jobs;
pub mod network;
mod targets;
use crate::ui::HoverTipExt;
use crate::{
    dialogs::Dialog,
    ui::{icon, tool},
    workbench::{Environment, Workbench},
    workspace::model::{self, Action},
};
use gpui::{prelude::*, *};
use qterm_core::domain::{
    auth::AuthRequest,
    workspace::{GitTarget, LayoutNode, SplitDirection},
};
use qterm_runtime::{Phase, SessionPurpose, Target};
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
enum SurfaceKind {
    Files(String),
    Git,
    GitChanges,
}

/// Cached child Entity isolating Files and Git panel rendering from high-frequency
/// Workbench animations (tab sliding, focus ring springs, popovers, terminal output).
pub struct PanelSurface {
    workbench: WeakEntity<Workbench>,
    block_id: String,
    kind: SurfaceKind,
    last_sig: u64,
}

impl Render for PanelSurface {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(workbench) = self.workbench.upgrade() else {
            return div().into_any_element();
        };
        let block_id = self.block_id.clone();
        let kind = self.kind.clone();
        let content = workbench.update(cx, |v, cx| match &kind {
            SurfaceKind::Files(path) => v.file_view(&block_id, path, cx),
            SurfaceKind::Git => v.git_view(&block_id, None, cx),
            SurfaceKind::GitChanges => v.git_changes_list(&block_id, cx),
        });
        div()
            .id(SharedString::from(format!(
                "panel-surface-{}",
                self.block_id
            )))
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .on_mouse_move(cx.listener(|_, _, _, cx| cx.notify()))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.notify()))
            .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, cx| cx.notify()))
            .child(content)
            .into_any_element()
    }
}

#[derive(Default)]
pub struct ToolState {
    phase_motion: crate::ui::transition::Presence<Phase>,
    error_motion: crate::ui::transition::Presence<String>,
    pub running: Option<Uuid>,
    pub initialized: bool,
    pub error: Option<String>,
    pub files: files::Files,
    pub git: git::Git,
    pub network_editor: network::Editor,
    pub network: Option<qterm_runtime::tools::network::Rules>,
    surface: Option<Entity<PanelSurface>>,
}

impl Environment {
    pub fn pause_tools(&mut self) {
        for t in self.tools.values_mut() {
            t.running = None;
            t.git.pause();
            t.network = None;
            t.network_editor = Default::default();
            t.initialized = false;
            t.files.paused();
        }
    }
    pub fn update_leaf(&mut self, block: &str, update: impl FnOnce(&mut LayoutNode)) {
        let mut next = self.doc.clone();
        let Some(n) = next
            .workspaces
            .iter_mut()
            .find_map(|w| model::find_mut(&mut w.layout, block))
        else {
            return;
        };
        update(n);
        if next != self.doc && next.validate().is_ok() {
            self.doc = next;
            if let Some(q) = &mut self.queue {
                q.enqueue(&self.doc)
            }
        }
    }
}

pub(crate) fn binding(node: &LayoutNode) -> (Option<String>, Option<String>) {
    match node {
        LayoutNode::Terminal {
            profile_id,
            restore_directory,
            ..
        } => (profile_id.clone(), restore_directory.clone()),
        LayoutNode::Files {
            profile_id, path, ..
        } => (profile_id.clone(), Some(path.clone())),
        LayoutNode::Network { profile_id, .. } => (profile_id.clone(), None),
        LayoutNode::Git {
            target: GitTarget::Local { path },
            ..
        } => (None, Some(path.clone())),
        LayoutNode::Git {
            target: GitTarget::Remote { profile_id, path },
            ..
        } => (Some(profile_id.clone()), Some(path.clone())),
        _ => (None, None),
    }
}
pub fn matches_retained(node: &LayoutNode, item: &qterm_client::Retained) -> bool {
    let profile = binding(node).0;
    let expected = match node {
        LayoutNode::Terminal { .. } if profile.is_none() => "local",
        LayoutNode::Terminal { .. } => "terminal",
        LayoutNode::Network { .. } if profile.is_some() => "network",
        LayoutNode::Files { .. } if profile.is_some() => "files",
        LayoutNode::Git { .. } if profile.is_some() => "git",
        _ => return false,
    };
    expected == item.kind && profile == item.profile_id
}
fn purpose(node: &LayoutNode) -> SessionPurpose {
    match node {
        LayoutNode::Files { .. } => SessionPurpose::Files,
        LayoutNode::Network { .. } => SessionPurpose::Network,
        LayoutNode::Git { .. } => SessionPurpose::Git,
        _ => SessionPurpose::Terminal,
    }
}

impl Workbench {
    pub fn open_tool(&mut self, name: &str, cx: &mut Context<Self>) {
        if name == "server" {
            self.servers(cx);
            return;
        }
        let anchor = model::block(&self.env.doc);
        let (profile_id, cwd) = match anchor {
            LayoutNode::Terminal { profile_id, .. } => {
                (profile_id.clone(), self.current_directory())
            }
            LayoutNode::Git { .. } if name != "git" => (None, None),
            _ => binding(anchor),
        };
        self.open_tool_at(name, profile_id, cwd, cx);
    }

    pub(crate) fn open_tool_at(
        &mut self,
        name: &str,
        profile_id: Option<String>,
        cwd: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let block_id = model::id("block");
        let node = match name {
            "files" => LayoutNode::Files {
                block_id,
                profile_id: profile_id.clone(),
                path: cwd.unwrap_or_else(|| {
                    if profile_id.is_some() {
                        ".".into()
                    } else {
                        "~".into()
                    }
                }),
            },
            "git" => LayoutNode::Git {
                block_id,
                target: match (profile_id, cwd) {
                    (Some(profile_id), path) => GitTarget::Remote {
                        profile_id,
                        path: path.unwrap_or_else(|| ".".into()),
                    },
                    (None, Some(path)) => GitTarget::Local { path },
                    _ => GitTarget::Unbound,
                },
            },
            "network" => LayoutNode::Network {
                block_id,
                profile_id,
            },
            _ => return,
        };
        self.split_with_auth(node, SplitDirection::Horizontal, cx);
    }

    pub(crate) fn split_with_auth(
        &mut self,
        node: LayoutNode,
        direction: SplitDirection,
        cx: &mut Context<Self>,
    ) {
        let (profile, directory) = binding(&node);
        let terminal = matches!(node, LayoutNode::Terminal { .. });
        let id = model::key(&node).to_owned();
        self.with_auth(profile, cx, move |v, profile, auth, cx| {
            v.change(Action::Split(node, direction), cx);
            if v.env.active() != id || auth.is_none() {
                return;
            }
            if terminal {
                if let Some(profile_id) = profile {
                    v.reconnect(
                        Target::Ssh {
                            profile_id,
                            auth,
                            directory,
                        },
                        cx,
                    );
                }
            } else {
                v.start_tool(&id, auth, cx);
            }
        });
    }

    fn start_tool(&mut self, id: &str, auth: Option<AuthRequest>, cx: &mut Context<Self>) {
        let Some(node) = model::lookup(&self.env.doc, id) else {
            return;
        };
        let kind = purpose(node);
        let (Some(profile_id), _) = binding(node) else {
            return;
        };
        if kind == SessionPurpose::Terminal {
            return;
        }
        self.start_for(
            id,
            Target::Ssh {
                profile_id,
                auth,
                directory: None,
            },
            qterm_terminal::Size::new(80, 24),
            kind,
            cx,
        )
    }
    pub fn retry_tool(&mut self, cx: &mut Context<Self>) {
        let id = self.env.active().to_owned();
        let (profile, _) = binding(model::block(&self.env.doc));
        self.with_auth(profile, cx, move |v, _, auth, cx| {
            v.after_disconnect(cx, move |v, cx| {
                if let Some(t) = v.env.tools.get_mut(&id) {
                    t.initialized = false;
                    t.files.paused();
                    t.running = None;
                    t.error = None
                }
                if auth.is_some() {
                    v.start_tool(&id, auth, cx)
                } else {
                    v.env.panes.remove(&id);
                }
                cx.notify()
            });
        });
    }

    fn refresh_tool(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(node) = model::lookup(&self.env.doc, id) else {
            return;
        };
        match node {
            LayoutNode::Files { path, .. } => self.browse(id, path.clone(), cx),
            LayoutNode::Git { .. } => self.refresh_git(id, cx),
            LayoutNode::Network {
                profile_id: Some(_),
                ..
            } => self.network_request(id, qterm_runtime::tools::network::Command::List, cx),
            _ => {}
        }
    }
    fn ensure_tool(&mut self, node: &LayoutNode, cx: &mut Context<Self>) -> Phase {
        let id = model::key(node);
        self.env.tools.entry(id.to_owned()).or_default();
        if binding(node).0.is_some() {
            if !self.env.panes.contains_key(id) {
                self.start_tool(id, None, cx)
            }
            if let Some(pane) = self.env.panes.get(id) {
                if let Some(err) = &pane.error {
                    return Phase::Failed(err.clone());
                }
                let Some(session) = &pane.session else {
                    return Phase::Closed;
                };
                let status = session.status();
                if status.phase != Phase::Ready {
                    return status.phase;
                }
                if status.session_id.is_none() {
                    return Phase::Connecting("正在绑定会话".into());
                }
            } else {
                return Phase::Closed;
            }
        }
        if !self.env.tools[id].initialized {
            self.env.tools.get_mut(id).unwrap().initialized = true;
            self.refresh_tool(id, cx)
        }
        Phase::Ready
    }

    pub(crate) fn panel_input_focused(&self, id: &str) -> bool {
        self.active
            && !self.env.locked
            && self.env.active() == id
            && !self.tab_ui.editing()
            && self.dialogs.is_empty()
            && self.popover.is_none()
    }

    pub fn auxiliary_panel(&mut self, node: &LayoutNode, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let id = model::key(node);
        let phase = self.ensure_tool(node, cx);
        if phase == Phase::Ready && matches!(node, LayoutNode::Git { .. }) {
            self.observe_git(id, cx)
        }
        let state = &self.env.tools[id];
        let active = self.env.active() == id;
        let (name, local_label, remote_label) = match node {
            LayoutNode::Files { .. } => ("files", "本机文件", "服务器文件"),
            LayoutNode::Git { .. } => ("git", "本机仓库", "服务器仓库"),
            _ => ("network", "本机网络", "服务器网络"),
        };
        let target = binding(node).0;
        let target_label = match &target {
            Some(_) => self.env.label(&target),
            None if self.env.remote.is_some() => remote_label.to_owned(),
            None => local_label.to_owned(),
        };
        let endpoint_meta = match &target {
            Some(pid) => self
                .env
                .profiles
                .iter()
                .find(|p| p.id().as_str() == pid)
                .map(|p| format!("{}@{}:{}", p.username(), p.host(), p.port()))
                .unwrap_or_else(|| "SSH".to_owned()),
            None if self.env.remote.is_some() => "服务器".to_owned(),
            None => local_label.to_owned(),
        };
        let status_dot = match &phase {
            Phase::Ready => t.accent,
            Phase::Connecting(_) | Phase::Verify(_) => t.warning,
            Phase::Failed(_) => t.danger,
            Phase::Closed => t.dim,
        };
        let remote_connected = target.is_some() && phase == Phase::Ready;
        let trigger_color = if active { t.selection_marker } else { t.text };
        let endpoint_color = if active && remote_connected {
            t.block_active_endpoint_text
        } else {
            t.dim
        };
        let is_git = matches!(node, LayoutNode::Git { .. });
        let choose = id.to_owned();
        let open_repo = id.to_owned();
        let close = id.to_owned();
        let refresh = id.to_owned();
        let focus = id.to_owned();
        let head = div()
            .id(SharedString::from(format!("tool-drag-{id}")))
            .on_drag(self.drag(id, &target_label), |item, _, _, cx| {
                cx.new(|_| item.clone())
            })
            .flex()
            .items_center()
            .h(px(crate::design::HEADER_HEIGHT))
            .flex_shrink_0()
            .gap(px(5.))
            .pl(px(8.))
            .pr(px(5.))
            .bg(t.block_header_background(active))
            .border_b_1()
            .border_color(rgb(if active {
                t.block_header_active_border
            } else {
                t.subtle
            }))
            .child(
                div()
                    .size(px(6.))
                    .rounded_full()
                    .flex_shrink_0()
                    .bg(rgb(status_dot)),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{id}-target")))
                    .role(Role::Button)
                    .aria_label("选择连接")
                    .flex()
                    .items_center()
                    .gap(px(crate::design::space::XS))
                    .h(px(crate::design::size::CONTROL_XS + 2.))
                    .px(px(crate::design::space::XS))
                    .rounded(px(crate::design::radius::SM))
                    .cursor_pointer()
                    .min_w_0()
                    .max_w(px(190.))
                    .overflow_hidden()
                    .hover(move |s| s.bg(rgb(t.selection_surface)))
                    .child(icon(name, crate::design::size::ICON_XS, trigger_color))
                    .child(
                        div()
                            .text_size(px(crate::design::Type::BODY_SM.size))
                            .line_height(px(crate::design::Type::BODY_SM.line))
                            .font_weight(FontWeight::SEMIBOLD)
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(trigger_color))
                            .child(target_label),
                    )
                    .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                        v.last_pointer = point(e.position().x, e.position().y + px(6.));
                        v.tool_target(choose.clone(), cx);
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::design::space::XS))
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .child(if let Some(pid) = target.clone() {
                        let info_block = id.to_owned();
                        div()
                            .id(SharedString::from(format!("{id}-endpoint")))
                            .role(Role::Button)
                            .aria_label("查看主机概要")
                            .hover_tip("查看主机概要并复制地址", t)
                            .h(px(20.))
                            .px(px(5.))
                            .rounded(px(crate::design::radius::SM))
                            .border_1()
                            .border_color(if active && remote_connected {
                                rgb(t.subtle).into()
                            } else {
                                transparent_black()
                            })
                            .flex()
                            .items_center()
                            .max_w(px(178.))
                            .min_w_0()
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_family(crate::theme::mono())
                                    .font_features(crate::theme::tabular_figures())
                                    .text_size(px(crate::design::Type::CAPTION.size))
                                    .line_height(px(crate::design::Type::CAPTION.line))
                                    .text_color(rgb(endpoint_color))
                                    .child(endpoint_meta),
                            )
                            .on_click(cx.listener(move |v, e: &ClickEvent, window, cx| {
                                cx.stop_propagation();
                                v.open_host_info(
                                    info_block.clone(),
                                    pid.clone(),
                                    e.position(),
                                    window,
                                    cx,
                                );
                            }))
                            .into_any_element()
                    } else {
                        div()
                            .max_w(px(170.))
                            .min_w_0()
                            .truncate()
                            .font_family(crate::theme::mono())
                            .font_features(crate::theme::tabular_figures())
                            .text_size(px(crate::design::Type::CAPTION.size))
                            .line_height(px(crate::design::Type::CAPTION.line))
                            .text_color(rgb(endpoint_color))
                            .child(endpoint_meta)
                            .into_any_element()
                    })
                    .when(state.running.is_some(), |d| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(crate::design::Type::CAPTION.size))
                                .line_height(px(crate::design::Type::CAPTION.line))
                                .text_color(rgb(t.muted))
                                .child("处理中"),
                        )
                    }),
            )
            .when(is_git && phase == Phase::Ready, |d| {
                d.child(tool(format!("{id}-repo"), "files", "", t, false).on_click(
                    cx.listener(move |v, _, _, cx| v.repository_menu(open_repo.clone(), cx)),
                ))
            })
            .when(phase == Phase::Ready && !is_git, |d| {
                d.child(
                    tool(format!("{id}-reload"), "refresh", "", t, false)
                        .on_click(cx.listener(move |v, _, _, cx| v.refresh_tool(&refresh, cx))),
                )
            })
            .child(
                tool(format!("{id}-close"), "close", "", t, false)
                    .on_click(cx.listener(move |v, _, _, cx| v.request_panel_close(&close, cx))),
            );
        let static_ring = active && !self.focus_ring.is_animating();
        let mut body = div()
            .id(SharedString::from(format!("panel-{id}")))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .rounded(px(crate::design::BLOCK_RADIUS))
            .border_1()
            .border_color(rgb(if static_ring {
                t.block_border_active
            } else {
                t.block_border
            }))
            .when(static_ring, |d| d.shadow(t.block_active_shadow()))
            .bg(rgb(t.canvas))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, _, cx| v.change(Action::Focus(focus.clone()), cx)),
            )
            .child(head);
        let reduced = cx.reduce_motion();
        let timing = crate::ui::transition::BANNER;
        let phase_banner = state
            .phase_motion
            .frame(
                (phase != Phase::Ready).then_some(phase.clone()),
                timing,
                reduced,
            )
            .map(|(phase, motion)| self.phase_view(id, phase, motion, cx));
        let error_banner = state
            .error_motion
            .frame(state.error.clone(), timing, reduced)
            .map(|(err, motion)| {
                let clear = id.to_owned();
                motion.apply(
                    crate::ui::block_banner(crate::ui::BannerTone::Danger, "alertCircle", err, t)
                        .bottom(px(crate::design::space::MD - motion.offset))
                        .child(tool(format!("clear-{id}"), "close", "", t, false).on_click(
                            cx.listener(move |v, _, _, cx| {
                                if let Some(t) = v.env.tools.get_mut(&clear) {
                                    t.error = None;
                                    cx.notify()
                                }
                            }),
                        )),
                )
            });
        if phase != Phase::Ready {
            return body
                .children(phase_banner)
                .when_some(error_banner, |d, banner| d.child(banner))
                .into_any_element();
        }
        if matches!(node, LayoutNode::Files { .. }) && self.env.remote.is_some() {
            if state.files.draft.error.is_some() {
                let key = id.to_owned();
                body = body.child(
                    tool(
                        format!("draft-{id}"),
                        "alertCircle",
                        "未同步 · 处理草稿",
                        t,
                        true,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.draft_problem(key.clone(), cx))),
                );
            }
            if !state.files.draft.loaded && state.files.editor.is_none() {
                if state.files.draft.error.is_none() {
                    body = body.child(div().p_3().child("正在读取服务端草稿"))
                }
                return body
                    .children(phase_banner)
                    .when_some(error_banner, |d, banner| d.child(banner))
                    .into_any_element();
            }
        }
        // A cached subtree can skip both the text update and caret measurement
        // on a Workbench frame. Keep the active input in this render pass, even
        // when a dialog temporarily hides its caret. The Git list stays cached.
        let content_elem = match node {
            LayoutNode::Files { path, .. } if active && state.files.editing_text() => {
                self.file_view(id, path, cx)
            }
            LayoutNode::Files { path, .. } => {
                self.cached_panel_surface(id, SurfaceKind::Files(path.clone()), active, cx)
            }
            LayoutNode::Git { .. } if active && state.git.editing_text() => {
                let list = self.cached_panel_surface(id, SurfaceKind::GitChanges, active, cx);
                self.git_view(id, Some(list), cx)
            }
            LayoutNode::Git { .. } => self.cached_panel_surface(id, SurfaceKind::Git, active, cx),
            LayoutNode::Network { profile_id, .. } => self.network_view(id, profile_id, cx),
            _ => div().into_any_element(),
        };
        body.child(content_elem)
            .children(phase_banner)
            .when_some(error_banner, |d, banner| d.child(banner))
            .into_any_element()
    }

    fn cached_panel_surface(
        &mut self,
        id: &str,
        kind: SurfaceKind,
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.app_settings.appearance.theme as u8).hash(&mut h);
        self.theme().high_contrast.hash(&mut h);
        crate::theme::current_font_preset().as_u8().hash(&mut h);
        active.hash(&mut h);
        if let Some(state) = self.env.tools.get(id) {
            state.running.hash(&mut h);
            match &kind {
                SurfaceKind::Files(path) => {
                    self.app_settings
                        .appearance
                        .file_browser_font_size
                        .pixels()
                        .hash(&mut h);
                    path.hash(&mut h);
                    state.files.render_signature().hash(&mut h);
                }
                SurfaceKind::Git | SurfaceKind::GitChanges => {
                    self.app_settings
                        .appearance
                        .git_font_size
                        .pixels()
                        .hash(&mut h);
                    state
                        .git
                        .render_signature(kind == SurfaceKind::GitChanges)
                        .hash(&mut h);
                }
            }
        }
        let sig = h.finish();

        let weak = cx.weak_entity();
        let state = self.env.tools.entry(id.to_owned()).or_default();
        let surface = match &state.surface {
            Some(existing) if existing.read(cx).kind == kind => {
                if existing.read(cx).last_sig != sig {
                    existing.update(cx, |s, _| s.last_sig = sig);
                    // Notify after parent render so even the last wheel timeout
                    // or an async file load schedules a fresh panel frame.
                    let panel = existing.entity_id();
                    cx.defer(move |cx| cx.notify(panel));
                }
                existing.clone()
            }
            _ => {
                let block_id = id.to_owned();
                let created = cx.new(|_| PanelSurface {
                    workbench: weak,
                    block_id,
                    kind,
                    last_sig: sig,
                });
                state.surface = Some(created.clone());
                created
            }
        };

        let style = StyleRefinement {
            size: gpui::SizeRefinement {
                width: Some(relative(1.).into()),
                height: Some(relative(1.).into()),
            },
            ..Default::default()
        };
        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .child(surface.cached(style))
            .into_any_element()
    }
}
