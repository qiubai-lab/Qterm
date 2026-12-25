//! 2D GPUI analytical spring focus-frame animation when switching active blocks within a workspace.
use crate::{design, theme::Theme, workbench::Workbench};
use gpui::{
    AnyElement, BorderStyle, Bounds, Context, Corners, Edges, IntoElement, PaintQuad,
    ParentElement, Pixels, SpringConfig, SpringState, Styled, canvas, div, point, px, rgb, rgba,
    size, transparent_black,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};
use uuid::Uuid;

/// Snappy, critically-damped 2D focus frame spring (~110ms visual travel, preserves velocity).
const FOCUS_SPRING: SpringConfig = SpringConfig::new(1400.0, 72.0, 1.0);
const SETTLE_EPSILON: f32 = 0.6;

#[derive(Clone, PartialEq, Eq)]
struct FocusKey {
    env: Uuid,
    workspace: String,
    block: String,
}

#[derive(Clone, Copy)]
struct RectSpring {
    x: SpringState,
    y: SpringState,
    w: SpringState,
    h: SpringState,
    updated: Instant,
}

impl RectSpring {
    fn from_bounds(bounds: Bounds<Pixels>, now: Instant) -> Self {
        let x: f32 = bounds.origin.x.into();
        let y: f32 = bounds.origin.y.into();
        let w: f32 = bounds.size.width.into();
        let h: f32 = bounds.size.height.into();
        Self {
            x: SpringState {
                position: x,
                velocity: 0.0,
            },
            y: SpringState {
                position: y,
                velocity: 0.0,
            },
            w: SpringState {
                position: w,
                velocity: 0.0,
            },
            h: SpringState {
                position: h,
                velocity: 0.0,
            },
            updated: now,
        }
    }

    fn current(&self) -> Bounds<Pixels> {
        Bounds::new(
            point(px(self.x.position), px(self.y.position)),
            size(px(self.w.position.max(1.0)), px(self.h.position.max(1.0))),
        )
    }

    fn step_toward(&mut self, target: Bounds<Pixels>, now: Instant) -> bool {
        let dt = now
            .saturating_duration_since(self.updated)
            .as_secs_f32()
            .min(1.0 / 30.0);
        self.updated = now;
        let tx: f32 = target.origin.x.into();
        let ty: f32 = target.origin.y.into();
        let tw: f32 = target.size.width.into();
        let th: f32 = target.size.height.into();
        if dt > 0.0 {
            let prop = FOCUS_SPRING.propagator(dt);
            advance(prop, &mut self.x, tx);
            advance(prop, &mut self.y, ty);
            advance(prop, &mut self.w, tw);
            advance(prop, &mut self.h, th);
        }
        let settled = FOCUS_SPRING.is_settled(self.x, tx, SETTLE_EPSILON)
            && FOCUS_SPRING.is_settled(self.y, ty, SETTLE_EPSILON)
            && FOCUS_SPRING.is_settled(self.w, tw, SETTLE_EPSILON)
            && FOCUS_SPRING.is_settled(self.h, th, SETTLE_EPSILON);
        !settled
    }
}

fn advance(prop: [[f32; 2]; 2], state: &mut SpringState, target: f32) {
    let displacement = state.position - target;
    let velocity = state.velocity;
    state.position = target + prop[0][0] * displacement + prop[0][1] * velocity;
    state.velocity = prop[1][0] * displacement + prop[1][1] * velocity;
}

#[derive(Default)]
pub struct FocusRing {
    bounds: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    active: Option<FocusKey>,
    spring: Option<RectSpring>,
}

impl FocusRing {
    pub fn cancel(&mut self) {
        self.spring = None;
    }

    pub fn is_animating(&self) -> bool {
        self.spring.is_some()
    }

    pub fn recorder(&self, block_id: &str) -> impl Fn(Bounds<Pixels>) + 'static {
        let bounds = self.bounds.clone();
        let id = block_id.to_owned();
        move |rect| {
            if !rect.is_empty() {
                bounds.borrow_mut().insert(id.clone(), rect);
            }
        }
    }

    pub fn sync(&mut self, env: Uuid, workspace: &str, block: &str, suppress: bool, now: Instant) {
        let key = FocusKey {
            env,
            workspace: workspace.to_owned(),
            block: block.to_owned(),
        };
        if suppress {
            self.spring = None;
            if self
                .active
                .as_ref()
                .is_some_and(|prev| prev.env != key.env || prev.workspace != key.workspace)
            {
                self.bounds.borrow_mut().clear();
            }
            self.active = Some(key);
            return;
        }

        if self.active.as_ref() != Some(&key) {
            let same_workspace = self
                .active
                .as_ref()
                .is_some_and(|prev| prev.env == key.env && prev.workspace == key.workspace);
            if same_workspace {
                if let Some(prev) = &self.active {
                    let prev_bounds = self.bounds.borrow().get(&prev.block).copied();
                    let next_bounds = self.bounds.borrow().get(&key.block).copied();
                    if let Some(spring) = &mut self.spring {
                        // Advance to `now` before retargeting so 2D velocity stays continuous.
                        if let Some(prev_target) = prev_bounds {
                            spring.step_toward(prev_target, now);
                        } else {
                            spring.updated = now;
                        }
                    } else if let Some(from) = prev_bounds
                        && !from.is_empty()
                        && !next_bounds.is_some_and(|to| bounds_close(from, to))
                    {
                        self.spring = Some(RectSpring::from_bounds(from, now));
                    }
                }
            } else {
                self.spring = None;
                if self.active.is_some() {
                    self.bounds.borrow_mut().clear();
                }
            }
            self.active = Some(key);
        }

        if let Some(spring) = &mut self.spring
            && let Some(target) = self
                .active
                .as_ref()
                .and_then(|k| self.bounds.borrow().get(&k.block).copied())
            && !target.is_empty()
            && !spring.step_toward(target, now)
        {
            self.spring = None;
        }
    }

    pub fn wrap(
        &self,
        layout: AnyElement,
        active_block: &str,
        theme: Theme,
        _cx: &mut Context<Workbench>,
    ) -> AnyElement {
        let Some(spring) = self.spring else {
            return layout;
        };
        let bounds = self.bounds.clone();
        let active_id = active_block.to_owned();
        let radii = Corners::all(px(design::BLOCK_RADIUS));
        let shadows = theme.block_active_shadow();
        let border_color = rgb(theme.block_border_active);
        let halo_color = rgba((theme.block_border_active << 8) | 0x33);
        let high_contrast = theme.high_contrast;
        div()
            .relative()
            .size_full()
            .child(layout)
            .child(
                canvas(
                    |_, window, _| window.request_animation_frame(),
                    move |_, _, window, _| {
                        let Some(target) = bounds.borrow().get(&active_id).copied() else {
                            return;
                        };
                        if target.is_empty() {
                            return;
                        }
                        let mut live = spring;
                        live.step_toward(target, Instant::now());
                        let rect = live.current();
                        if !shadows.is_empty() {
                            window.paint_inset_shadows(rect, radii, &shadows);
                        }
                        if !high_contrast {
                            window.paint_quad(PaintQuad {
                                bounds: rect.dilate(px(1.5)),
                                corner_radii: Corners::all(px(design::BLOCK_RADIUS + 1.5)),
                                background: transparent_black().into(),
                                border_widths: Edges::all(px(2.)),
                                border_color: halo_color.into(),
                                border_style: BorderStyle::Solid,
                            });
                        }
                        window.paint_quad(PaintQuad {
                            bounds: rect,
                            corner_radii: radii,
                            background: transparent_black().into(),
                            border_widths: Edges::all(px(1.5)),
                            border_color: border_color.into(),
                            border_style: BorderStyle::Solid,
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }
}

fn bounds_close(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    let close = |x: Pixels, y: Pixels| {
        let x: f32 = x.into();
        let y: f32 = y.into();
        (x - y).abs() < 0.5
    };
    close(a.origin.x, b.origin.x)
        && close(a.origin.y, b.origin.y)
        && close(a.size.width, b.size.width)
        && close(a.size.height, b.size.height)
}

#[cfg(test)]
mod tests {
    use super::FocusRing;
    use gpui::{Bounds, Pixels, point, px, size};
    use std::time::{Duration, Instant};
    use uuid::Uuid;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn focus_switch_within_workspace_animates_with_2d_spring_and_preserves_velocity() {
        let env = Uuid::new_v4();
        let mut now = Instant::now();
        let mut ring = FocusRing::default();
        ring.recorder("a")(rect(0., 0., 400., 600.));
        ring.recorder("b")(rect(405., 0., 400., 600.));
        ring.recorder("c")(rect(405., 305., 400., 295.));

        ring.sync(env, "ws-1", "a", false, now);
        assert!(!ring.is_animating());

        now += Duration::from_millis(16);
        ring.sync(env, "ws-1", "b", false, now);
        assert!(ring.is_animating());

        now += Duration::from_millis(24);
        ring.sync(env, "ws-1", "b", false, now);
        let mid_x: f32 = ring.spring.unwrap().x.position;
        let vel_x = ring.spring.unwrap().x.velocity;
        assert!(mid_x > 0. && mid_x < 405.);
        assert!(vel_x > 0., "spring should carry rightward momentum");

        // Retarget mid-flight to c: x velocity stays continuous while y starts moving down.
        now += Duration::from_millis(16);
        ring.sync(env, "ws-1", "c", false, now);
        assert!(ring.is_animating());
        assert!(ring.spring.unwrap().x.velocity > 0.);

        for _ in 0..30 {
            now += Duration::from_millis(16);
            ring.sync(env, "ws-1", "c", false, now);
            if !ring.is_animating() {
                break;
            }
        }
        assert!(!ring.is_animating());
    }

    #[test]
    fn workspace_change_or_suppressed_motion_cancels_focus_slide() {
        let env = Uuid::new_v4();
        let t0 = Instant::now();
        let mut ring = FocusRing::default();
        ring.recorder("a")(rect(0., 0., 400., 600.));
        ring.recorder("b")(rect(405., 0., 400., 600.));

        ring.sync(env, "ws-1", "a", false, t0);
        ring.sync(env, "ws-1", "b", false, t0 + Duration::from_millis(16));
        assert!(ring.is_animating());

        ring.sync(env, "ws-2", "x", false, t0 + Duration::from_millis(32));
        assert!(!ring.is_animating());

        ring.recorder("x")(rect(0., 0., 400., 600.));
        ring.recorder("y")(rect(405., 0., 400., 600.));
        ring.sync(env, "ws-2", "y", true, t0 + Duration::from_millis(48));
        assert!(!ring.is_animating());
    }
}
