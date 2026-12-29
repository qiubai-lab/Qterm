//! Render-driven overlay transitions. The owner keeps its data until the last
//! visible frame. No cleanup timer can race a reopen or a change in preferences.
use crate::design::motion;
use gpui::{prelude::*, *};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub struct Timing {
    enter: u64,
    exit: u64,
    offset: f32,
    retreat: f32,
    enter_curve: fn(f32) -> f32,
}

impl Timing {
    const fn new(enter: u64, exit: u64, offset: f32, retreat: f32) -> Self {
        Self {
            enter,
            exit,
            offset,
            retreat,
            enter_curve: motion::ease_out_cubic,
        }
    }
}

pub const DIALOG: Timing = Timing::new(motion::DIALOG, motion::DIALOG_EXIT, 6., 4.);
pub const SCRIM: Timing = Timing::new(motion::SCRIM, motion::DIALOG_EXIT, 0., 0.);
pub const MENU: Timing = Timing::new(motion::POPOVER, motion::POPOVER_EXIT, 4., 3.);
pub const PICKER: Timing = Timing::new(motion::PICKER, motion::POPOVER_EXIT, 4., 3.);
pub const DRAWER: Timing = Timing::new(motion::PICKER, motion::DRAWER_EXIT, 8., 6.);
// Let the thumb return to its slim width before the longer fade finishes.
pub const SCROLLBAR: Timing = Timing::new(motion::FAST, motion::SLOW, 0., 0.);
pub const SCROLLBAR_EXPANSION: Timing = Timing {
    enter_curve: motion::ease_in_out_cubic,
    ..Timing::new(motion::SCROLLBAR_EXPAND, motion::FAST, 0., 0.)
};
pub const TIP: Timing = Timing::new(motion::TOOLTIP, motion::TOOLTIP_EXIT, 2., 2.);
pub const TOAST: Timing = Timing::new(motion::TOAST, motion::TOAST_EXIT, 6., 4.);
pub const BANNER: Timing = Timing::new(motion::BANNER, motion::BANNER_EXIT, 5., 4.);
// A pair of text-heavy pages needs complementary alpha curves. A faster
// entrance would leave both sets of labels almost opaque halfway through.
pub const PAGE: Timing = Timing {
    enter_curve: motion::ease_in_out_cubic,
    ..Timing::new(motion::PAGE, motion::PAGE, 3., 3.)
};

#[derive(Clone, Copy, Debug)]
struct Segment {
    start: Instant,
    duration: Duration,
    showing: bool,
    curve: fn(f32) -> f32,
    from: (f32, f32),
    to: (f32, f32),
}

impl Segment {
    fn sample(self, now: Instant) -> Frame {
        let elapsed = now.saturating_duration_since(self.start);
        let moving = elapsed < self.duration;
        let (opacity, offset) = if moving {
            let t = elapsed.as_secs_f32() / self.duration.as_secs_f32();
            let p = (self.curve)(t);
            (
                self.from.0 + (self.to.0 - self.from.0) * p,
                self.from.1 + (self.to.1 - self.from.1) * p,
            )
        } else {
            self.to
        };
        Frame {
            opacity,
            offset,
            moving,
            closing: !self.showing,
        }
    }
}

#[derive(Default, Debug)]
pub struct Transition(Cell<Option<Segment>>);

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub opacity: f32,
    pub offset: f32,
    pub moving: bool,
    pub closing: bool,
}

impl Transition {
    pub fn hidden(&self) -> bool {
        self.0.get().is_none()
    }

    pub fn frame(&self, open: bool, timing: Timing, reduced: bool) -> Option<Frame> {
        if !open && self.hidden() {
            return None;
        }
        self.at(open, timing, reduced, Instant::now())
    }

    fn at(&self, open: bool, timing: Timing, reduced: bool, now: Instant) -> Option<Frame> {
        let previous = self.0.get();
        if !open && (previous.is_none() || reduced) {
            self.0.set(None);
            return None;
        }
        let segment = match previous {
            Some(s) if s.showing == open && !reduced => s,
            _ => {
                let from = previous.map_or((0., timing.offset), |s| {
                    let f = s.sample(now);
                    (f.opacity, f.offset)
                });
                let (ms, to) = if open {
                    (timing.enter, (1., 0.))
                } else {
                    (timing.exit, (0., timing.retreat))
                };
                let duration = if reduced {
                    Duration::ZERO
                } else {
                    motion::duration(ms, false).mul_f64(f64::from((to.0 - from.0).abs()))
                };
                Segment {
                    start: now,
                    duration,
                    showing: open,
                    curve: if open {
                        timing.enter_curve
                    } else {
                        motion::ease_in_out_cubic
                    },
                    from,
                    to,
                }
            }
        };
        let frame = segment.sample(now);
        let visible = open || frame.moving;
        self.0.set(visible.then_some(segment));
        visible.then_some(frame)
    }
}

impl Frame {
    pub const VISIBLE: Self = Self {
        opacity: 1.,
        offset: 0.,
        moving: false,
        closing: false,
    };

    /// Apply only paint properties. The caller offsets the existing anchor
    /// (top, bottom or side) without changing the element's positioning mode.
    pub fn apply<E: Styled + ParentElement>(self, element: E) -> E {
        let mut element = element.opacity(self.opacity);
        if self.moving {
            element = element.child(
                canvas(
                    |_, window, _| window.request_animation_frame(),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        }
        if self.closing {
            element = element.child(div().absolute().inset_0().occlude());
        }
        element
    }
}

/// Retain the last presentation value for transient surfaces whose model
/// disappears immediately, such as a search query or a transfer result.
#[derive(Debug)]
pub struct Presence<T> {
    transition: Transition,
    value: RefCell<Option<T>>,
}

impl<T> Default for Presence<T> {
    fn default() -> Self {
        Self {
            transition: Transition::default(),
            value: RefCell::new(None),
        }
    }
}

impl<T: Clone> Presence<T> {
    pub fn frame(&self, value: Option<T>, timing: Timing, reduced: bool) -> Option<(T, Frame)> {
        let frame = self.transition.frame(value.is_some(), timing, reduced);
        if value.is_some() || frame.is_none() {
            self.value.replace(value);
        }
        Some((self.value.borrow().clone()?, frame?))
    }
}

/// Only currently visible keys are kept. Switching back during an exit
/// reverses that same layer instead of introducing a duplicate.
pub struct Switch<K>(RefCell<Vec<(K, Transition)>>);

impl<K> Default for Switch<K> {
    fn default() -> Self {
        Self(RefCell::new(Vec::new()))
    }
}

impl<K: Clone + PartialEq> Switch<K> {
    pub fn layers(&self, selected: Option<K>, timing: Timing, reduced: bool) -> Vec<(K, Frame)> {
        let mut layers = self.0.borrow_mut();
        let now = Instant::now();
        if let Some(key) = selected.as_ref() {
            if let Some(i) = layers.iter().position(|(k, _)| k == key) {
                let layer = layers.remove(i);
                layers.push(layer);
            } else {
                layers.push((key.clone(), Transition::default()));
            }
        }
        let mut visible = Vec::new();
        layers.retain(|(k, transition)| {
            let active = Some(k) == selected.as_ref();
            if let Some(frame) = transition.at(active, timing, reduced, now) {
                visible.push((k.clone(), frame));
                true
            } else {
                false
            }
        });
        visible
    }
}

impl<K: Clone + PartialEq + std::fmt::Debug> Switch<K> {
    /// Only the destination participates in layout. Previous pages remain
    /// absolutely positioned inside the same clipped viewport during the blend.
    pub fn pages(
        &self,
        selected: K,
        direction: Point<f32>,
        reduced: bool,
        mut render: impl FnMut(K, bool) -> AnyElement,
    ) -> Div {
        let first = self.0.borrow().is_empty();
        let layers = self.layers(Some(selected), PAGE, reduced || first);
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .children(layers.into_iter().map(|(key, frame)| {
                let offset = if frame.closing {
                    -frame.offset
                } else {
                    frame.offset
                };
                let page = div()
                    .id(SharedString::from(format!("page-{key:?}")))
                    .flex()
                    .flex_col()
                    .flex_grow(1.)
                    .min_h_0()
                    .when(frame.closing, |page| {
                        page.absolute().size_full().overflow_hidden()
                    })
                    .left(px(direction.x * offset))
                    .top(px(direction.y * offset))
                    .child(render(key, !frame.closing));
                frame.apply(page)
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BANNER, DIALOG, DRAWER, Duration, Instant, MENU, PAGE, PICKER, Presence, SCRIM, SCROLLBAR,
        SCROLLBAR_EXPANSION, Switch, TIP, TOAST, Transition,
    };

    #[test]
    fn reversal_preserves_position_and_opacity_in_both_directions() {
        for timing in [
            DIALOG,
            SCRIM,
            MENU,
            PICKER,
            DRAWER,
            TIP,
            TOAST,
            BANNER,
            PAGE,
            SCROLLBAR,
            SCROLLBAR_EXPANSION,
        ] {
            let state = Transition::default();
            let start = Instant::now();
            assert!(state.at(false, timing, false, start).is_none());
            let enter = state.at(true, timing, false, start).unwrap();
            assert_eq!((enter.opacity, enter.offset), (0., timing.offset));
            let mid = start + Duration::from_millis(timing.enter / 3);
            let before = state.at(true, timing, false, mid).unwrap();
            let closing = state.at(false, timing, false, mid).unwrap();
            assert!(closing.closing && closing.moving && closing.opacity < 1.);
            assert_eq!(
                (before.opacity, before.offset),
                (closing.opacity, closing.offset)
            );

            let reopen = mid + Duration::from_millis(timing.exit / 12);
            let exiting = state.at(false, timing, false, reopen).unwrap();
            let entering = state.at(true, timing, false, reopen).unwrap();
            assert_eq!(
                (exiting.opacity, exiting.offset),
                (entering.opacity, entering.offset)
            );
            assert!(!entering.closing && entering.moving);
            let end = reopen + Duration::from_millis(timing.enter);
            let settled = state.at(true, timing, false, end).unwrap();
            assert_eq!((settled.opacity, settled.offset), (1., 0.));
            assert!(!settled.moving);
            assert!(state.at(false, timing, false, end).unwrap().closing);
            assert!(
                state
                    .at(
                        false,
                        timing,
                        false,
                        end + Duration::from_millis(timing.exit)
                    )
                    .is_none()
            );
            assert!(state.hidden());
        }
    }

    #[test]
    fn reduced_motion_interrupts_in_flight_animations_and_releases_content() {
        let state = Presence::default();
        state.frame(Some("first"), TIP, false);
        let (_, instant) = state.frame(Some("updated"), TIP, true).unwrap();
        assert_eq!((instant.opacity, instant.offset), (1., 0.));
        assert!(!instant.moving);
        let (last, exiting) = state.frame(None, TIP, false).unwrap();
        assert_eq!(last, "updated");
        assert!(exiting.closing);
        assert!(state.frame(None, TIP, true).is_none());
        assert!(state.value.borrow().is_none());
    }

    #[test]
    fn page_labels_use_complementary_opacity() {
        let old = Transition::default();
        let new = Transition::default();
        let start = Instant::now();
        old.at(true, PAGE, true, start);
        old.at(false, PAGE, false, start);
        new.at(true, PAGE, false, start);
        for step in 1..10 {
            let now = start + Duration::from_millis(PAGE.enter * step / 10);
            let outgoing = old.at(false, PAGE, false, now).unwrap();
            let incoming = new.at(true, PAGE, false, now).unwrap();
            assert!((outgoing.opacity + incoming.opacity - 1.).abs() < 0.001);
        }
    }

    #[test]
    fn revisiting_a_page_does_not_duplicate_it_or_lose_the_active_layer() {
        let pages = Switch::default();
        pages.layers(Some(0), PAGE, true);
        let next = pages.layers(Some(1), PAGE, false);
        assert_eq!(next.len(), 2);
        assert!(next[0].1.closing);
        assert!(!next[1].1.closing);
        let back = pages.layers(Some(0), PAGE, false);
        assert_eq!(back.iter().filter(|(key, _)| *key == 0).count(), 1);
        assert_eq!(back.last().unwrap().0, 0);
        assert_eq!(pages.layers(Some(2), PAGE, true).len(), 1);
        assert!(pages.layers(None, PAGE, true).is_empty());
    }
}
