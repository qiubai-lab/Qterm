//! Shared vertical overlay. The hit target stays in place while the thumb fades.
use super::transition;
use crate::{
    design::{radius, size, space},
    theme::Theme,
};
use gpui::{prelude::*, *};
use std::rc::Rc;

/// The wheel keeps the slim thumb visible for a short time after the last event.
/// Hover and drag are independent, so this timeout cannot interrupt either one.
#[derive(Default, Clone, Copy, Debug)]
pub struct ScrollReveal {
    pub visible: bool,
    pub seq: u64,
}

impl ScrollReveal {
    pub fn trigger(&mut self) -> u64 {
        self.visible = true;
        self.seq = self.seq.wrapping_add(1);
        self.seq
    }
}

type Seek<T> = Rc<dyn Fn(T, &mut App)>;

#[derive(Clone)]
pub enum ScrollMetrics {
    Handle(ScrollHandle),
    List(ListState),
    Terminal {
        rows: usize,
        history: usize,
        offset: usize,
        seek: Seek<usize>,
    },
    Pixels {
        range: f32,
        offset: f32,
        seek: Seek<f32>,
    },
}

impl ScrollMetrics {
    pub fn uniform_list(list: &UniformListScrollHandle) -> Self {
        Self::Handle(list.0.borrow().base_handle.clone())
    }

    // Measure after the content has laid out, including the first frame of a cached panel.
    fn track(&self, bounds: Bounds<Pixels>) -> Option<Track> {
        let (viewport, range, position) = match self {
            Self::Handle(h) => (
                f32::from(h.bounds().size.height),
                f32::from(h.max_offset().y),
                -f32::from(h.offset().y),
            ),
            Self::List(l) => (
                f32::from(l.viewport_bounds().size.height),
                f32::from(l.max_offset_for_scrollbar().y),
                -f32::from(l.scroll_px_offset_for_scrollbar().y),
            ),
            Self::Pixels { range, offset, .. } => (f32::from(bounds.size.height), *range, *offset),
            Self::Terminal {
                rows,
                history,
                offset,
                ..
            } => (
                *rows as f32,
                *history as f32,
                history.saturating_sub(*offset) as f32,
            ),
        };
        Track::new(bounds, viewport, range, position)
    }

    fn seek(&self, progress: f32, cx: &mut App) {
        match self {
            Self::Handle(h) => h.set_offset(point(h.offset().x, -h.max_offset().y * progress)),
            Self::List(l) if progress >= 1. => l.scroll_to_end(),
            Self::List(l) => l.set_offset_from_scrollbar(l.max_offset_for_scrollbar() * -progress),
            Self::Pixels { range, seek, .. } => seek(progress * range, cx),
            Self::Terminal { history, seek, .. } => {
                seek(((1. - progress) * *history as f32).round() as usize, cx)
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Track {
    start: Pixels,
    travel: Pixels,
    top: Pixels,
    height: Pixels,
}

impl Track {
    fn new(bounds: Bounds<Pixels>, viewport: f32, range: f32, position: f32) -> Option<Self> {
        let start = bounds.top() + px(space::XS);
        let length = bounds.bottom() - px(space::XS) - start;
        if viewport <= 0. || range <= 0.5 || length <= px(space::MD) {
            return None;
        }
        let min = px(size::SCROLLBAR_MIN_THUMB).min(length / 2.);
        let height = (length * (viewport / (viewport + range))).clamp(min, length - px(1.));
        let travel = length - height;
        let top = start + travel * (position / range).clamp(0., 1.);
        Some(Self {
            start,
            travel,
            top,
            height,
        })
    }

    // Preserve a press within the thumb. A track press brings its center to the pointer.
    fn press(self, y: Pixels) -> (Pixels, Option<f32>) {
        if (self.top..=self.top + self.height).contains(&y) {
            return (y - self.top, None);
        }
        let progress = self.progress(y, self.height / 2.);
        // Near either end the thumb can't center on the pointer. Anchor it
        // where it actually lands so dragging back responds immediately.
        (y - (self.start + self.travel * progress), Some(progress))
    }

    fn progress(self, y: Pixels, grab: Pixels) -> f32 {
        ((y - self.start - grab) / self.travel).clamp(0., 1.)
    }
}

struct Drag {
    grab: Pixels,
    last_y: Pixels,
    list: Option<ListState>,
    _activation: Subscription,
}

impl Drag {
    fn move_to(&mut self, y: Pixels, track: Track, metrics: &ScrollMetrics, cx: &mut App) {
        if self.last_y != y {
            self.last_y = y;
            metrics.seek(track.progress(y, self.grab), cx);
        }
    }
}

// An editor can be closed mid-drag. Always unfreeze GPUI's measured list height.
impl Drop for Drag {
    fn drop(&mut self) {
        if let Some(list) = &self.list {
            list.scrollbar_drag_ended();
        }
    }
}

#[derive(Default)]
struct Interaction {
    hovered: bool,
    drag: Option<Drag>,
    visibility: transition::Transition,
    expansion: transition::Transition,
}

impl Interaction {
    fn bind(
        state: Entity<Self>,
        hitbox: Hitbox,
        track: Track,
        metrics: ScrollMetrics,
        window: &mut Window,
    ) {
        let down = state.clone();
        let target = metrics.clone();
        let edge = hitbox.id;
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if phase.bubble() && e.button == MouseButton::Left && edge.is_hovered(window) {
                let y = e.position.y;
                let (grab, seek) = track.press(y);
                down.update(cx, |s, cx| {
                    s.drag = None;
                    let list = if let ScrollMetrics::List(l) = &target {
                        l.scrollbar_drag_started();
                        Some(l.clone())
                    } else {
                        None
                    };
                    s.drag = Some(Drag {
                        grab,
                        last_y: y,
                        list,
                        _activation: cx.observe_window_activation(window, |s, window, cx| {
                            if !window.is_window_active() {
                                s.drag = None;
                                s.hovered = false;
                                cx.notify();
                            }
                        }),
                    });
                    cx.notify();
                });
                if let Some(progress) = seek {
                    target.seek(progress, cx);
                }
                cx.stop_propagation();
            }
        });

        // Keep ownership across redraws, including moves and release outside the track.
        let moving = state.clone();
        let target = metrics.clone();
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if !phase.capture() {
                return;
            }
            let hovered = e.pressed_button.is_none() && edge.is_hovered(window);
            let current = moving.read(cx);
            if current.drag.is_none() && current.hovered == hovered {
                return;
            }
            moving.update(cx, |s, cx| {
                s.hovered = hovered;
                if e.pressed_button != Some(MouseButton::Left) {
                    s.drag = None;
                } else if let Some(drag) = &mut s.drag {
                    cx.stop_propagation();
                    drag.move_to(e.position.y, track, &target, cx);
                }
                cx.notify();
            });
        });
        let release = state.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
            if phase.capture() && e.button == MouseButton::Left && release.read(cx).drag.is_some() {
                release.update(cx, |s, cx| {
                    if let Some(mut drag) = s.drag.take() {
                        drag.move_to(e.position.y, track, &metrics, cx);
                    }
                    s.hovered = edge.is_hovered(window);
                    cx.notify();
                });
                cx.stop_propagation();
            }
        });
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            if phase.capture() && state.read(cx).hovered {
                state.update(cx, |s, cx| {
                    s.hovered = false;
                    cx.notify();
                });
            }
        });
    }
}

pub fn overlay_scrollbar(
    id: impl Into<SharedString>,
    metrics: ScrollMetrics,
    reveal: ScrollReveal,
    theme: Theme,
) -> impl IntoElement + Styled {
    let id = id.into();
    canvas(
        move |bounds, window, cx| {
            let track = metrics.track(bounds)?;
            let state = window.use_keyed_state(id, cx, |_, _| Interaction::default());
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            Some((state, track, hitbox, metrics))
        },
        move |bounds, layout, window, cx| {
            let Some((state, track, hitbox, metrics)) = layout else {
                return;
            };
            let interaction = state.read(cx);
            let dragging = interaction.drag.is_some();
            let expanded = dragging || interaction.hovered;
            if dragging {
                window.set_window_cursor_style(CursorStyle::ClosedHand);
            } else {
                window.set_cursor_style(CursorStyle::OpenHand, &hitbox);
            }

            // Keep a single right-aligned thumb through wheel, hover, drag and exit.
            // Each transition reverses from its current value, even mid-fade.
            let reduced = cx.reduce_motion();
            let expansion =
                interaction
                    .expansion
                    .frame(expanded, transition::SCROLLBAR_EXPANSION, reduced);
            let visibility = interaction.visibility.frame(
                expanded || reveal.visible,
                transition::SCROLLBAR,
                reduced,
            );
            Interaction::bind(state, hitbox, track, metrics, window);
            if expansion.is_some_and(|f| f.moving) || visibility.is_some_and(|f| f.moving) {
                window.request_animation_frame();
            }
            let Some(visibility) = visibility else { return };
            let progress = expansion.map_or(0., |f| f.opacity);
            let width =
                px(size::SCROLLBAR_SLIM
                    + (size::SCROLLBAR_EXPANDED - size::SCROLLBAR_SLIM) * progress);
            let thumb = Bounds::new(
                point(bounds.right() - px(space::XXS) - width, track.top),
                size(width, track.height),
            );
            let mut color = theme.scrollbar_thumb();
            color.a *= visibility.opacity;
            window.paint_quad(fill(thumb, color).corner_radii(Corners::all(px(radius::SM))));
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .right_0()
    .w(px(size::SCROLLBAR_EDGE))
}

#[cfg(test)]
mod tests {
    use super::Track;
    use crate::design::size;
    use gpui::{Bounds, Pixels, point, px, size};

    fn bounds(height: f32) -> Bounds<Pixels> {
        Bounds::new(
            point(px(40.), px(100.)),
            size(px(size::SCROLLBAR_EDGE), px(height)),
        )
    }

    #[test]
    fn no_hit_target_without_overflow_or_layout() {
        assert!(Track::new(bounds(200.), 50., 0., 0.).is_none());
        assert!(Track::new(bounds(200.), 0., 100., 0.).is_none());
        assert!(Track::new(bounds(8.), 50., 100., 0.).is_none());
    }

    #[test]
    fn thumb_press_preserves_the_grab_and_clamps_outside_the_pane() {
        for height in [20., 400.] {
            let track = Track::new(bounds(height), 10., 10000., 2500.).unwrap();
            for offset in [px(0.), track.height * 0.7, track.height] {
                let y = track.top + offset;
                let (grab, seek) = track.press(y);
                assert_eq!(seek, None);
                assert!((track.progress(y, grab) - 0.25).abs() < 0.0001);
                assert_eq!(track.progress(bounds(height).top(), grab), 0.);
                assert_eq!(track.progress(bounds(height).bottom(), grab), 1.);
            }
        }
    }

    #[test]
    fn track_press_centers_then_tracks_immediately_even_at_the_ends() {
        let b = bounds(400.);
        let track = Track::new(b, 100., 900., 900.).unwrap();
        let (grab, seek) = track.press(b.center().y);
        assert_eq!(seek, Some(0.5));
        assert!((grab - track.height / 2.).abs() < px(0.001));
        let (grab, seek) = track.press(b.top());
        assert_eq!(seek, Some(0.));
        assert!(track.progress(b.top() + px(1.), grab) > 0.);
    }
}
