//! Dual-layer GPUI spring cross-slide & parallax cross-fade for workspace page switching.
use crate::{
    design,
    terminal::paint::{GridBox, Paint},
    theme::{Theme, mono},
    ui::icon,
    workbench::{Environment, Workbench},
    workspace::model,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SpringConfig, SpringState,
    Styled, canvas, div, prelude::*, px, relative, rgb,
};
use qterm_core::domain::workspace::{LayoutNode, SplitDirection};
use qterm_runtime::Phase;
use qterm_terminal::Frame;
use std::{sync::Arc, time::Instant};
use uuid::Uuid;

/// Critically damped silky page-glide spring (~280ms settle, zero text-jitter bounce).
const STAGE_SPRING: SpringConfig = SpringConfig::new(240.0, 31.0, 1.0);
const SETTLE_EPSILON: f32 = 0.002;
const INCOMING_TRAVEL: f32 = 34.0;
const OUTGOING_PARALLAX: f32 = 22.0;

#[derive(Clone, PartialEq, Eq)]
struct StageKey {
    env: Uuid,
    workspace: String,
    index: usize,
}

enum SnapshotNode {
    Split {
        horizontal: bool,
        ratio: f32,
        first: Box<SnapshotNode>,
        second: Box<SnapshotNode>,
    },
    Terminal {
        title: String,
        endpoint: String,
        status_dot: u32,
        is_ssh: bool,
        osc_badge: bool,
        active: bool,
        frame: Option<Arc<Frame>>,
    },
    Panel {
        title: &'static str,
        glyph: &'static str,
        active: bool,
    },
}

struct OutgoingStage {
    node: SnapshotNode,
    theme: Theme,
    font_size: u8,
}

struct StageTransition {
    outgoing: Option<OutgoingStage>,
    direction: f32,
    spring: SpringState,
    updated: Instant,
}

#[derive(Default)]
pub struct StageMotion {
    active: Option<StageKey>,
    transition: Option<StageTransition>,
}

impl StageMotion {
    pub fn cancel(&mut self) {
        self.transition = None;
    }

    pub fn is_animating(&self) -> bool {
        self.transition.is_some()
    }

    pub fn sync_from_workbench(workbench: &mut Workbench, suppress: bool, now: Instant) {
        let key = StageKey {
            env: workbench.env.id,
            workspace: workbench.env.doc.active_workspace_id.clone(),
            index: workbench.tab_ui.active_index(),
        };
        if suppress {
            workbench.stage_motion.transition = None;
            workbench.stage_motion.active = Some(key);
            return;
        }
        let changed = workbench
            .stage_motion
            .active
            .as_ref()
            .is_some_and(|prev| prev.env != key.env || prev.workspace != key.workspace);
        if changed {
            let prev = workbench.stage_motion.active.clone().unwrap();
            let direction = if prev.index <= key.index { 1.0 } else { -1.0 };
            let outgoing = capture_outgoing(workbench, &prev);
            let carry_velocity = workbench
                .stage_motion
                .transition
                .as_ref()
                .filter(|tr| (tr.direction - direction).abs() < 0.5)
                .map_or(0.0, |tr| (tr.spring.velocity * 0.30).clamp(0.0, 2.8));
            workbench.stage_motion.transition = Some(StageTransition {
                outgoing,
                direction,
                spring: SpringState {
                    position: 0.0,
                    velocity: carry_velocity,
                },
                updated: now,
            });
            workbench.stage_motion.active = Some(key);
        } else if workbench.stage_motion.active.is_none() {
            workbench.stage_motion.active = Some(key);
        } else if let Some(active) = &mut workbench.stage_motion.active {
            active.index = key.index;
        }

        if let Some(tr) = &mut workbench.stage_motion.transition {
            let dt = now
                .saturating_duration_since(tr.updated)
                .as_secs_f32()
                .min(1.0 / 30.0);
            tr.updated = now;
            if dt > 0.0 {
                tr.spring = STAGE_SPRING.step(tr.spring, 1.0, dt);
            }
            if STAGE_SPRING.is_settled(tr.spring, 1.0, SETTLE_EPSILON) {
                workbench.stage_motion.transition = None;
            }
        }
    }

    pub fn wrap(&self, layout: AnyElement, _cx: &mut Context<Workbench>) -> AnyElement {
        let Some(tr) = &self.transition else {
            return layout;
        };
        let p = tr.spring.position.clamp(0.0, 1.0);
        let remaining = 1.0 - p;
        let in_x = tr.direction * INCOMING_TRAVEL * remaining;
        let in_opacity = (0.14 + 0.86 * p.powf(0.68)).clamp(0.0, 1.0);
        let out_x = -tr.direction * OUTGOING_PARALLAX * p;
        let out_opacity = (1.0 - p * 1.45).clamp(0.0, 1.0);

        let mut container = div().relative().size_full().overflow_hidden();
        if let Some(outgoing) = &tr.outgoing
            && out_opacity > 0.01
        {
            container = container.child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(out_x))
                    .size_full()
                    .opacity(out_opacity)
                    .child(render_snapshot(
                        &outgoing.node,
                        outgoing.theme,
                        outgoing.font_size,
                    )),
            );
        }
        container
            .child(
                div()
                    .relative()
                    .size_full()
                    .left(px(in_x))
                    .opacity(in_opacity)
                    .child(layout),
            )
            .child(
                canvas(
                    |_, window, _| window.request_animation_frame(),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }
}

fn capture_outgoing(workbench: &Workbench, prev: &StageKey) -> Option<OutgoingStage> {
    let env = std::iter::once(&workbench.env)
        .chain(&workbench.parked)
        .find(|e| e.id == prev.env)?;
    if env.locked {
        return None;
    }
    let workspace = env.doc.workspaces.iter().find(|w| w.id == prev.workspace)?;
    let theme = workbench
        .display
        .apply(env.settings.appearance.theme.into());
    let font_size = env.settings.appearance.terminal_font_size.pixels();
    let node = snapshot_node(&workspace.layout, &workspace.active_block_id, env, theme);
    Some(OutgoingStage {
        node,
        theme,
        font_size,
    })
}

fn snapshot_node(
    node: &LayoutNode,
    active_block_id: &str,
    env: &Environment,
    t: Theme,
) -> SnapshotNode {
    match node {
        LayoutNode::Split {
            direction,
            ratio,
            first,
            second,
            ..
        } => SnapshotNode::Split {
            horizontal: *direction == SplitDirection::Horizontal,
            ratio: *ratio as f32,
            first: Box::new(snapshot_node(first, active_block_id, env, t)),
            second: Box::new(snapshot_node(second, active_block_id, env, t)),
        },
        LayoutNode::Terminal {
            block_id,
            profile_id,
            ..
        } => {
            let pane = env.panes.get(block_id);
            let phase = pane
                .and_then(|p| {
                    if let Some(error) = &p.error {
                        Some(Phase::Failed(error.clone()))
                    } else {
                        p.session.as_ref().map(|s| s.status().phase)
                    }
                })
                .unwrap_or(Phase::Closed);
            let status_dot = match &phase {
                Phase::Ready => 0x59d8bd,
                Phase::Connecting(_) | Phase::Verify(_) => 0xe7b65e,
                Phase::Failed(_) => t.danger,
                Phase::Closed => t.dim,
            };
            let endpoint = match profile_id {
                Some(pid) => env
                    .profiles
                    .iter()
                    .find(|p| p.id().as_str() == pid)
                    .map(|p| format!("{}@{}:{}", p.username(), p.host(), p.port()))
                    .unwrap_or_else(|| "SSH".to_owned()),
                None if env.remote.is_some() => "服务器".to_owned(),
                None => "本机".to_owned(),
            };
            SnapshotNode::Terminal {
                title: env.label(profile_id),
                endpoint,
                status_dot,
                is_ssh: profile_id.is_some(),
                osc_badge: env.settings.terminal.remote_shell_integration_enabled
                    && phase == Phase::Ready,
                active: block_id == active_block_id,
                frame: pane.and_then(|p| p.frame.clone()),
            }
        }
        other => {
            let (title, glyph) = match other {
                LayoutNode::Files { .. } => ("文件管理", "files"),
                LayoutNode::Git { .. } => ("Git 管理", "git"),
                LayoutNode::Network { .. } => ("网络管理", "network"),
                LayoutNode::Web { .. } => ("面板", "workspace"),
                LayoutNode::Split { .. } | LayoutNode::Terminal { .. } => ("终端", "terminal"),
            };
            SnapshotNode::Panel {
                title,
                glyph,
                active: model::key(other) == active_block_id,
            }
        }
    }
}

fn render_snapshot(node: &SnapshotNode, t: Theme, font_size: u8) -> AnyElement {
    match node {
        SnapshotNode::Split {
            horizontal,
            ratio,
            first,
            second,
        } => {
            let mut split = div().size_full().overflow_hidden().flex();
            if !horizontal {
                split = split.flex_col();
            }
            let divider: Div = if *horizontal {
                div().flex_shrink_0().w(px(5.)).h_full()
            } else {
                div().flex_shrink_0().h(px(5.)).w_full()
            };
            split
                .child(
                    div()
                        .min_h_0()
                        .min_w_0()
                        .overflow_hidden()
                        .flex_shrink_0()
                        .flex_basis(relative(*ratio))
                        .child(render_snapshot(first, t, font_size)),
                )
                .child(divider)
                .child(
                    div()
                        .min_h_0()
                        .min_w_0()
                        .overflow_hidden()
                        .flex_1()
                        .child(render_snapshot(second, t, font_size)),
                )
                .into_any_element()
        }
        SnapshotNode::Terminal {
            title,
            endpoint,
            status_dot,
            is_ssh,
            osc_badge,
            active,
            frame,
        } => {
            let active = *active;
            let trigger_color = if active { t.selection_marker } else { t.text };
            let frame = frame.clone();
            let header = div()
                .h(px(design::HEADER_HEIGHT))
                .pl(px(8.))
                .pr(px(5.))
                .bg(t.block_header_background(active))
                .border_b_1()
                .border_color(rgb(if active {
                    t.block_header_active_border
                } else {
                    t.subtle
                }))
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap(px(5.))
                .child(
                    div()
                        .size(px(6.))
                        .rounded_full()
                        .flex_shrink_0()
                        .bg(rgb(*status_dot)),
                )
                .child(icon(
                    if *is_ssh { "connect" } else { "terminal" },
                    13.,
                    trigger_color,
                ))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .text_color(rgb(trigger_color))
                        .child(title.clone()),
                )
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(10.))
                        .truncate()
                        .text_color(rgb(t.dim))
                        .child(endpoint.clone()),
                )
                .when(*osc_badge, |row| {
                    row.child(
                        div()
                            .px(px(4.))
                            .py(px(1.))
                            .rounded(px(3.))
                            .border_1()
                            .border_color(rgb(t.osc_tag_border(active)))
                            .text_size(px(9.))
                            .line_height(px(10.))
                            .font_family(mono())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.osc_tag_text(active)))
                            .child("OSC"),
                    )
                });
            let grid = canvas(
                move |bounds, _, cx| GridBox::new(bounds, font_size, cx),
                move |_, grid, window, cx| {
                    if let Some(frame) = &frame {
                        Paint {
                            grid,
                            theme: t,
                            frame,
                            hovered_link: 0..0,
                            focused: false,
                            cursor_visible: false,
                            marked: "",
                        }
                        .draw(window, cx);
                    }
                },
            )
            .size_full();
            div()
                .size_full()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .rounded(px(design::BLOCK_RADIUS))
                .border_1()
                .border_color(rgb(if active {
                    t.block_border_active
                } else {
                    t.block_border
                }))
                .bg(rgb(t.canvas))
                .child(header)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .py(px(5.))
                        .px(px(design::TERMINAL_PADDING))
                        .child(grid),
                )
                .into_any_element()
        }
        SnapshotNode::Panel {
            title,
            glyph,
            active,
        } => div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .rounded(px(design::BLOCK_RADIUS))
            .border_1()
            .border_color(rgb(if *active {
                t.block_border_active
            } else {
                t.block_border
            }))
            .bg(rgb(t.surface))
            .child(
                div()
                    .h(px(design::HEADER_HEIGHT))
                    .px(px(10.))
                    .bg(t.block_header_background(*active))
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(11.))
                    .text_color(rgb(if *active { t.text_strong } else { t.muted }))
                    .child(icon(glyph, 13., if *active { t.accent } else { t.icon }))
                    .child(*title),
            )
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::{SETTLE_EPSILON, STAGE_SPRING, StageKey, StageMotion, StageTransition};
    use gpui::SpringState;
    use std::time::{Duration, Instant};
    use uuid::Uuid;

    #[test]
    fn stage_spring_advances_monotonically_without_overshoot_and_settles() {
        let mut state = SpringState {
            position: 0.0,
            velocity: 0.0,
        };
        let mut max_pos = 0.0_f32;
        let mut settled = false;
        for _ in 0..80 {
            state = STAGE_SPRING.step(state, 1.0, 1.0 / 60.0);
            max_pos = max_pos.max(state.position);
            if STAGE_SPRING.is_settled(state, 1.0, SETTLE_EPSILON) {
                settled = true;
                break;
            }
        }
        assert!(settled);
        assert!(
            max_pos <= 1.005,
            "expected critically-damped glide, got {max_pos}"
        );
    }

    #[test]
    fn stage_motion_cancel_drops_active_transition() {
        let mut motion = StageMotion {
            active: Some(StageKey {
                env: Uuid::new_v4(),
                workspace: "ws-1".into(),
                index: 0,
            }),
            transition: Some(StageTransition {
                outgoing: None,
                direction: 1.0,
                spring: SpringState::default(),
                updated: Instant::now() - Duration::from_millis(16),
            }),
        };
        assert!(motion.is_animating());
        motion.cancel();
        assert!(!motion.is_animating());
    }
}
