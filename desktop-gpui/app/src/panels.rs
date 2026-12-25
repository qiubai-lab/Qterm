mod files;
mod git;
mod jobs;
pub mod network;
mod targets;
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

#[derive(Default)]
pub struct ToolState {
    pub running: Option<Uuid>,
    pub initialized: bool,
    pub error: Option<String>,
    pub files: files::Files,
    pub git: git::Git,
    pub network_editor: network::Editor,
    pub network: Option<qterm_runtime::tools::network::Rules>,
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

    pub fn auxiliary_panel(&mut self, node: &LayoutNode, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let id = model::key(node);
        let phase = self.ensure_tool(node, cx);
        if phase == Phase::Ready && matches!(node, LayoutNode::Git { .. }) {
            self.observe_git(id, cx)
        }
        let state = &self.env.tools[id];
        let active = self.env.active() == id;
        let (name, label) = match node {
            LayoutNode::Files { .. } => ("files", "文件"),
            LayoutNode::Git { .. } => ("git", "Git"),
            _ => ("network", "网络"),
        };
        let target = binding(node).0;
        let title = if target.is_some() {
            format!("{label} · {}", self.env.label(&target))
        } else {
            label.to_owned()
        };
        let choose = id.to_owned();
        let choose_title = choose.clone();
        let close = id.to_owned();
        let refresh = id.to_owned();
        let focus = id.to_owned();
        let head = div()
            .flex()
            .items_center()
            .h(px(crate::design::HEADER_HEIGHT))
            .flex_shrink_0()
            .gap_2()
            .pl_2()
            .pr_1()
            .bg(t.block_header_background(active))
            .border_b_1()
            .border_color(rgb(if active {
                t.block_header_active_border
            } else {
                t.subtle
            }))
            .child(icon(
                name,
                14.,
                if active { t.selection_marker } else { t.icon },
            ))
            .child(
                div()
                    .id(SharedString::from(format!("tool-drag-{id}")))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(crate::design::Type::BODY_SM.size))
                    .line_height(px(crate::design::Type::BODY_SM.line))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(if active { t.selection_marker } else { t.muted }))
                    .cursor_pointer()
                    .on_click(
                        cx.listener(move |v, _, _, cx| v.tool_target(choose_title.clone(), cx)),
                    )
                    .on_drag(self.drag(id, &title, false), |item, _, _, cx| {
                        cx.new(|_| item.clone())
                    })
                    .child(title),
            )
            .when(state.running.is_some(), |d| {
                d.child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(t.muted))
                        .child("处理中"),
                )
            })
            .child(
                tool(format!("{id}-target"), "connect", "", t, false)
                    .on_click(cx.listener(move |v, _, _, cx| v.tool_target(choose.clone(), cx))),
            )
            .when(phase == Phase::Ready, |d| {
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
            .bg(rgb(t.surface))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, _, cx| v.change(Action::Focus(focus.clone()), cx)),
            )
            .child(head);
        let error_banner =
            state.error.as_ref().map(|err| {
                let clear = id.to_owned();
                div()
                    .absolute()
                    .bottom(px(crate::design::space::MD))
                    .left(px(crate::design::space::MD))
                    .right(px(crate::design::space::MD))
                    .flex()
                    .items_center()
                    .gap(px(crate::design::space::MD))
                    .px(px(crate::design::space::MD))
                    .py(px(crate::design::space::XS))
                    .rounded(px(crate::design::radius::MD))
                    .bg(t.floating_bg())
                    .border_1()
                    .border_color(rgb(t.danger))
                    .shadow(t.tooltip_shadow())
                    .text_color(rgb(t.danger))
                    .text_size(px(crate::design::Type::BODY_SM.size))
                    .line_height(px(crate::design::Type::BODY_SM.line))
                    .child(div().flex_1().min_w_0().truncate().child(err.clone()))
                    .child(tool(format!("clear-{id}"), "close", "", t, false).on_click(
                        cx.listener(move |v, _, _, cx| {
                            if let Some(t) = v.env.tools.get_mut(&clear) {
                                t.error = None;
                                cx.notify()
                            }
                        }),
                    ))
            });
        if phase != Phase::Ready {
            return body
                .child(self.phase_view(id, phase, cx))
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
                    .when_some(error_banner, |d, banner| d.child(banner))
                    .into_any_element();
            }
        }
        body.child(match node {
            LayoutNode::Files { path, .. } => self.file_view(id, path, cx),
            LayoutNode::Git { .. } => self.git_view(id, cx),
            LayoutNode::Network { profile_id, .. } => self.network_view(id, profile_id, cx),
            _ => div().into_any_element(),
        })
        .when_some(error_banner, |d, banner| d.child(banner))
        .into_any_element()
    }
}
