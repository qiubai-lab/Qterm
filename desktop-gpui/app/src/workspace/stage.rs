//! Workspace transitions keep live layout and input geometry independent of visual depth.
mod effect;
use crate::{
    design,
    terminal::{
        header::Heading,
        paint::{GridBox, Paint},
    },
    theme::Theme,
    ui::icon,
    workbench::{Environment, Workbench},
    workspace::model,
};
pub(crate) use effect::{Cascade, SwitchEffect};
use gpui::{
    AnyElement, Div, IntoElement, ParentElement, SpringConfig, SpringState, Styled, canvas, div,
    prelude::*, px, relative, rgb,
};
use qterm_core::domain::workspace::{LayoutNode, SplitDirection};
use qterm_runtime::Phase;
use qterm_terminal::Frame;
use std::{sync::Arc, time::Instant};
use uuid::Uuid;

/// Critically damped silky page-glide spring (~280ms settle, zero text-jitter bounce).
const STAGE_SPRING: SpringConfig = SpringConfig::new(240.0, 31.0, 1.0);
const SETTLE_EPSILON: f32 = 0.002;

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
        heading: Heading,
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
    playback: Playback,
}

enum Playback {
    Slide {
        direction: f32,
        spring: SpringState,
        updated: Instant,
    },
    Float {
        started: Instant,
        wave: Cascade,
    },
}

#[derive(Default)]
pub struct StageMotion {
    pub(crate) effect: SwitchEffect,
    active: Option<StageKey>,
    transition: Option<StageTransition>,
}

impl StageMotion {
    pub fn load(root: &std::path::Path) -> Self {
        Self {
            effect: SwitchEffect::load(root),
            ..Self::default()
        }
    }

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
            let outgoing = capture_outgoing(workbench, &prev);
            let playback = match workbench.stage_motion.effect {
                SwitchEffect::Slide => {
                    let direction = if prev.index <= key.index { 1. } else { -1. };
                    let velocity = match workbench
                        .stage_motion
                        .transition
                        .as_ref()
                        .map(|tr| &tr.playback)
                    {
                        Some(Playback::Slide {
                            direction: last,
                            spring,
                            ..
                        }) if *last == direction => (spring.velocity * 0.30).clamp(0., 2.8),
                        _ => 0.,
                    };
                    Playback::Slide {
                        direction,
                        spring: SpringState {
                            position: 0.,
                            velocity,
                        },
                        updated: now,
                    }
                }
                SwitchEffect::Float => Playback::Float {
                    started: now,
                    wave: Cascade::new(0., outgoing.is_some()),
                },
            };
            workbench.stage_motion.transition = Some(StageTransition { outgoing, playback });
            workbench.stage_motion.active = Some(key);
        } else if workbench.stage_motion.active.is_none() {
            workbench.stage_motion.active = Some(key);
        } else if let Some(active) = &mut workbench.stage_motion.active {
            active.index = key.index;
        }

        if let Some(tr) = &mut workbench.stage_motion.transition {
            let settled = match &mut tr.playback {
                Playback::Slide {
                    spring, updated, ..
                } => {
                    let dt = now
                        .saturating_duration_since(*updated)
                        .as_secs_f32()
                        .min(1. / 30.);
                    *updated = now;
                    if dt > 0. {
                        *spring = STAGE_SPRING.step(*spring, 1., dt);
                    }
                    STAGE_SPRING.is_settled(*spring, 1., SETTLE_EPSILON)
                }
                Playback::Float { started, wave } => {
                    let progress = now.saturating_duration_since(*started).as_secs_f32()
                        / design::motion::duration(Cascade::DURATION_MS, false).as_secs_f32();
                    *wave = Cascade::new(progress, tr.outgoing.is_some());
                    progress >= 1.
                }
            };
            if settled {
                workbench.stage_motion.transition = None;
            }
        }
    }

    pub fn cascade(&self) -> Option<Cascade> {
        match self.transition.as_ref()?.playback {
            Playback::Float { wave, .. } => Some(wave),
            Playback::Slide { .. } => None,
        }
    }

    pub fn wrap(&self, layout: AnyElement) -> AnyElement {
        let Some(tr) = &self.transition else {
            return layout;
        };
        let snapshot = |wave| {
            tr.outgoing.as_ref().map(|outgoing| {
                render_snapshot(&outgoing.node, outgoing.theme, outgoing.font_size, wave)
            })
        };
        let stage = match tr.playback {
            Playback::Slide {
                direction, spring, ..
            } => SwitchEffect::slide(spring.position, direction, layout, || snapshot(None)),
            Playback::Float { wave, .. } => {
                let mut stage = div().relative().size_full().overflow_hidden();
                if wave.has_outgoing()
                    && let Some(old) = snapshot(Some(wave))
                {
                    stage = stage.child(div().absolute().inset_0().child(old));
                }
                stage.child(layout)
            }
        };
        stage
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
            let status = pane.and_then(|p| p.session.as_ref()).map(|s| s.status());
            let phase = if let Some(error) = pane.and_then(|p| p.error.as_ref()) {
                &Phase::Failed(error.clone())
            } else {
                status.as_ref().map_or(&Phase::Closed, |s| &s.phase)
            };
            SnapshotNode::Terminal {
                heading: Heading::new(
                    env,
                    block_id,
                    profile_id,
                    block_id == active_block_id,
                    phase,
                    status.as_ref().is_some_and(|s| s.cwd.is_some()),
                    t,
                ),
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

impl Cascade {
    pub fn arrive_tool(
        self,
        body: AnyElement,
        node: &LayoutNode,
        env: &Environment,
        t: Theme,
    ) -> AnyElement {
        let mut depth = self.incoming();
        if depth.scale >= 0.999 && depth.opacity >= 0.995 {
            return body;
        }
        // Tool snapshots only contain a header. Bring their actual content
        // into view during the rise to avoid a blank panel followed by a cut.
        let reveal = depth.tool_reveal();
        let live = depth.opacity * reveal;
        depth.opacity *= 1. - reveal;
        let mut layer = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(div().size_full().opacity(live).child(body));
        if depth.opacity > 0.01 {
            let current = model::current(&env.doc);
            let snapshot = snapshot_node(node, &current.active_block_id, env, t);
            let content = render_block(
                &snapshot,
                t,
                env.settings.appearance.terminal_font_size.pixels(),
                depth.scale,
                1.,
            );
            layer = layer.child(depth.overlay(content));
        }
        layer.into_any_element()
    }
}

fn render_snapshot(
    node: &SnapshotNode,
    t: Theme,
    font_size: u8,
    wave: Option<Cascade>,
) -> AnyElement {
    match node {
        SnapshotNode::Split {
            horizontal,
            ratio,
            first,
            second,
        } => {
            let (a, b) = Cascade::branches(wave);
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
                        .child(render_snapshot(first, t, font_size, a)),
                )
                .child(divider)
                .child(
                    div()
                        .min_h_0()
                        .min_w_0()
                        .overflow_hidden()
                        .flex_1()
                        .child(render_snapshot(second, t, font_size, b)),
                )
                .into_any_element()
        }
        _ => {
            let Some(wave) = wave else {
                return render_block(node, t, font_size, 1., 1.);
            };
            let depth = wave.outgoing();
            let mut layer = div().relative().size_full();
            if depth.opacity > 0.01 {
                layer = layer.child(depth.overlay(render_block(
                    node,
                    t,
                    font_size,
                    depth.scale,
                    wave.outgoing_content_opacity(),
                )));
            }
            layer.into_any_element()
        }
    }
}

fn render_block(
    node: &SnapshotNode,
    t: Theme,
    font_size: u8,
    scale: f32,
    content_opacity: f32,
) -> AnyElement {
    let scaled = |value: f32| px(value * scale);
    // Keep the glyph atlas bounded across switches with different frame times.
    // Cell spacing still follows the exact scale to preserve column alignment.
    let glyph_size = move |value: f32| px((value * scale * 2.).round() * 0.5);
    match node {
        SnapshotNode::Split { .. } => unreachable!("only leaves paint a block"),
        SnapshotNode::Terminal { heading, frame } => {
            let active = heading.active;
            let frame = frame.clone();
            let header = heading.snapshot(t);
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
                .rounded(scaled(design::BLOCK_RADIUS))
                .border_1()
                .border_color(rgb(if active {
                    t.block_border_active
                } else {
                    t.block_border
                }))
                .bg(rgb(t.canvas))
                .child(header.opacity(content_opacity))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .py(px(crate::terminal::GRID_PADDING_Y))
                        .px(px(design::TERMINAL_PADDING))
                        .opacity(content_opacity)
                        .when(content_opacity > 0., |d| d.child(grid)),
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
            .rounded(scaled(design::BLOCK_RADIUS))
            .border_1()
            .border_color(rgb(if *active {
                t.block_border_active
            } else {
                t.block_border
            }))
            .bg(rgb(t.surface))
            .child(
                div()
                    .h(scaled(design::HEADER_HEIGHT))
                    .opacity(content_opacity)
                    .px(scaled(10.))
                    .bg(t.block_header_background(*active))
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .gap(scaled(6.))
                    .text_size(glyph_size(design::Type::BODY_SM.size))
                    .line_height(scaled(design::Type::BODY_SM.line))
                    .text_color(rgb(if *active { t.text_strong } else { t.muted }))
                    .child(icon(
                        glyph,
                        design::size::ICON_XS * scale,
                        if *active { t.accent } else { t.icon },
                    ))
                    .child(*title),
            )
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Cascade, Playback, SETTLE_EPSILON, STAGE_SPRING, StageKey, StageMotion, StageTransition,
    };
    use gpui::SpringState;
    use std::time::Instant;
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
            effect: super::SwitchEffect::Float,
            active: Some(StageKey {
                env: Uuid::new_v4(),
                workspace: "ws-1".into(),
                index: 0,
            }),
            transition: Some(StageTransition {
                outgoing: None,
                playback: Playback::Float {
                    started: Instant::now(),
                    wave: Cascade::new(0., false),
                },
            }),
        };
        assert!(motion.is_animating());
        motion.cancel();
        assert!(!motion.is_animating());
    }
}
