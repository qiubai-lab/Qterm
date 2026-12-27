//! Tab deck layout (128/40 px cards) powered by GPUI's native analytical springs.
use crate::design::space;
use gpui::{SpringConfig, SpringState};
use std::ops::RangeInclusive;
use std::time::Instant;

pub const FULL: f32 = 128.;
const MIN: f32 = 40.;
const GAP: f32 = 3.;
const OVERLAP: f32 = 8.;
const ARROWS: f32 = 2. * (26. + GAP);

/// Critically damped spring for stacked tab expansion/collapse (~190ms settle).
const CARD_SPRING: SpringConfig = SpringConfig::new(420.0, 41.0, 1.0);
// Make room quickly without overshooting a slot when the pointer reverses.
const REORDER_SPRING: SpringConfig = SpringConfig::new(900., 60., 1.);
/// Tactile slightly-underdamped spring for the floating selection pill (preserves velocity).
const PILL_SPRING: SpringConfig = SpringConfig::new(460.0, 38.0, 1.0);
/// Critically damped spring for smooth horizontal strip scroll reveal.
const SCROLL_SPRING: SpringConfig = SpringConfig::new(360.0, 38.0, 1.0);

const POSITION_EPSILON: f32 = 0.15;
const EXPANSION_EPSILON: f32 = 0.002;

#[derive(Clone, Copy)]
pub struct Card {
    pub x: f32,
    pub width: f32,
    pub expanded: bool,
    // A compact card can already paint at FULL when the overlap is small.
    // Keep the title's alignment independent of the painted width.
    pub expansion: f32,
}

struct CardMotion {
    x: SpringState,
    width: SpringState,
    expansion: SpringState,
}

impl CardMotion {
    fn at(card: &Card) -> Self {
        let resting = |position| SpringState {
            position,
            velocity: 0.,
        };
        Self {
            x: resting(card.x),
            width: resting(card.width),
            expansion: resting(card.expansion),
        }
    }
}

pub struct Deck {
    pub cards: Vec<Card>,
    pub viewport: f32,
    pub max_offset: f32,
    pub stacked: bool,
    pub arrows: bool,
    stride: f32,
    dragging: bool,
}

/// Keep the initial grab point in viewport coordinates. Vertical motion never
/// starts a reorder and cannot move the card out of the title bar.
pub struct Drag {
    pub from: usize,
    group: RangeInclusive<usize>,
    down: f32,
    left: f32,
    pub x: Option<f32>,
    last_frame: Option<Instant>,
}

impl Drag {
    pub fn new(from: usize, group: RangeInclusive<usize>, down: f32, left: f32) -> Self {
        Self {
            from,
            group,
            down,
            left,
            x: None,
            last_frame: None,
        }
    }

    pub fn track(&mut self, pointer: f32) {
        let dx = pointer - self.down;
        if self.x.is_some() || dx.abs() >= space::XS {
            self.x = Some(self.left + dx);
        }
    }

    pub fn scroll(&mut self, deck: &Deck, offset: f32, now: Instant) -> f32 {
        let Some(x) = self.x else { return offset };
        // Scroll while held at an edge, independently of mouse polling rate.
        let dt = self.last_frame.replace(now).map_or(1. / 60., |previous| {
            now.saturating_duration_since(previous)
                .as_secs_f32()
                .min(1. / 30.)
        });
        let overflow = x - x.clamp(0., deck.viewport - FULL);
        let step = (overflow * 12.).clamp(-480., 480.) * dt;
        let first = *self.group.start() as f32 * deck.stride;
        let last = *self.group.end() as f32 * deck.stride + FULL - deck.viewport;
        (offset + step)
            .clamp(first.min(offset), last.max(offset))
            .clamp(0., deck.max_offset)
    }
}

impl Deck {
    /// Available space excludes the add button and native controls. Reserve
    /// navigation for the widest preview, so hovering never moves the arrows.
    pub fn new(available: f32, n: usize, active: usize, preview: Option<usize>) -> Self {
        let gaps = n.saturating_sub(1) as f32 * GAP;
        let natural = n as f32 * FULL + gaps;
        let stacked = n > 1 && natural > available;
        let preview_width = n.min(2) as f32 * FULL + n.saturating_sub(2) as f32 * MIN + gaps;
        let arrows = stacked && preview_width + OVERLAP > available;
        let viewport = if stacked {
            (available - if arrows { ARROWS } else { 0. }).max(FULL)
        } else {
            natural
        };
        let expanded = 1 + usize::from(preview.is_some_and(|i| i < n && i != active));
        let compact = ((viewport - OVERLAP - gaps - expanded as f32 * FULL)
            / n.saturating_sub(expanded).max(1) as f32)
            .clamp(MIN, FULL);
        let mut x = 0.;
        let cards = (0..n)
            .map(|i| {
                let expanded = !stacked || i == active || Some(i) == preview;
                let width = if expanded { FULL } else { compact };
                let card = Card {
                    x,
                    width: if expanded {
                        width
                    } else {
                        (width + OVERLAP).min(FULL)
                    },
                    expanded,
                    expansion: if expanded { 1. } else { 0. },
                };
                x += width + GAP;
                card
            })
            .collect();
        let max_offset = if stacked {
            (x - GAP + OVERLAP - viewport).max(0.)
        } else {
            0.
        };
        Self {
            cards,
            viewport,
            max_offset,
            stacked,
            arrows,
            stride: if stacked { compact + GAP } else { FULL + GAP },
            dragging: false,
        }
    }

    /// Hit-test against fixed slots, never against moving neighbors. Only the
    /// source is expanded while dragging, so every other slot has one stride.
    pub fn preview(&mut self, drag: &Drag, offset: f32) -> usize {
        let Some(left) = drag.x else { return drag.from };
        self.dragging = true;
        let first = *drag.group.start();
        let last = *drag.group.end();
        let x = (left + offset)
            .clamp(first as f32 * self.stride, last as f32 * self.stride)
            .clamp(offset, offset + (self.viewport - FULL));
        let to = ((x / self.stride).round() as usize).clamp(first, last);
        if to > drag.from {
            for card in &mut self.cards[drag.from + 1..=to] {
                card.x -= FULL + GAP;
            }
        } else {
            for card in &mut self.cards[to..drag.from] {
                card.x += FULL + GAP;
            }
        }
        self.cards[drag.from].x = x;
        to
    }

    pub fn reveal(&self, index: usize, offset: f32) -> f32 {
        let card = self.cards[index];
        offset
            .min(card.x)
            .max(card.x + card.width - self.viewport)
            .clamp(0., self.max_offset)
    }
}

fn step_with(propagator: [[f32; 2]; 2], state: &mut SpringState, target: f32) {
    let displacement = state.position - target;
    let velocity = state.velocity;
    state.position = target + propagator[0][0] * displacement + propagator[0][1] * velocity;
    state.velocity = propagator[1][0] * displacement + propagator[1][1] * velocity;
}

fn settle(config: SpringConfig, state: &mut SpringState, target: f32, epsilon: f32) -> bool {
    if config.is_settled(*state, target, epsilon) {
        *state = SpringState {
            position: target,
            velocity: 0.0,
        };
        false
    } else {
        true
    }
}

#[derive(Default)]
pub struct Motion {
    springs: Vec<CardMotion>,
    pill_x: SpringState,
    pill_w: SpringState,
    pill_initialized: bool,
    scroll: SpringState,
    scroll_initialized: bool,
    updated: Option<Instant>,
    reordering: bool,
}

impl Motion {
    /// Retain the position and velocity of each tab when the model commits.
    pub fn reorder(&mut self, from: usize, to: usize) {
        let spring = self.springs.remove(from);
        self.springs.insert(to, spring);
        self.reordering = true;
    }

    pub fn reordering(&self) -> bool {
        self.reordering
    }

    /// Snaps the visual scroll immediately (for direct trackpad wheel or drag-edge scrolling).
    pub fn snap_scroll(&mut self, offset: f32) {
        self.scroll = SpringState {
            position: offset,
            velocity: 0.0,
        };
        self.scroll_initialized = true;
    }

    /// Returns the animated `(x, width)` of the floating active pill, including subtle
    /// velocity-coupled elastic stretch while gliding between tabs.
    pub fn pill_rect(&self) -> (f32, f32) {
        let velocity = self.pill_x.velocity;
        let stretch = (velocity.abs() * 0.010).min(14.0);
        let shift = if velocity > 0.0 {
            -stretch * 0.65
        } else {
            -stretch * 0.35
        };
        (self.pill_x.position + shift, self.pill_w.position + stretch)
    }

    pub fn scroll_offset(&self) -> f32 {
        self.scroll.position
    }

    pub fn update(
        &mut self,
        deck: &mut Deck,
        active: usize,
        target_scroll: f32,
        snap: bool,
        now: Instant,
    ) -> bool {
        let dt = self.updated.replace(now).map_or(0.0, |t| {
            now.saturating_duration_since(t).as_secs_f32().min(1. / 30.)
        });
        let mut moving = false;

        self.reordering |= deck.dragging;
        if snap || self.springs.len() != deck.cards.len() {
            self.springs = deck.cards.iter().map(CardMotion::at).collect();
        } else if deck.stacked || self.reordering {
            let spring = if self.reordering {
                REORDER_SPRING
            } else {
                CARD_SPRING
            };
            let prop = spring.propagator(dt);
            for (i, (state, card)) in self.springs.iter_mut().zip(&mut deck.cards).enumerate() {
                if deck.dragging && i == active {
                    *state = CardMotion::at(card);
                    continue;
                }
                for (value, target, epsilon) in [
                    (&mut state.x, &mut card.x, POSITION_EPSILON),
                    (&mut state.width, &mut card.width, POSITION_EPSILON),
                    (&mut state.expansion, &mut card.expansion, EXPANSION_EPSILON),
                ] {
                    step_with(prop, value, *target);
                    moving |= settle(spring, value, *target, epsilon);
                    *target = value.position;
                }
            }
        }

        let active_card = deck.cards[active];
        if snap || !self.pill_initialized || self.reordering {
            self.pill_x = SpringState {
                position: active_card.x,
                velocity: 0.0,
            };
            self.pill_w = SpringState {
                position: active_card.width,
                velocity: 0.0,
            };
            self.pill_initialized = true;
        } else {
            let prop = PILL_SPRING.propagator(dt);
            step_with(prop, &mut self.pill_x, active_card.x);
            step_with(prop, &mut self.pill_w, active_card.width);
            moving |= settle(
                PILL_SPRING,
                &mut self.pill_x,
                active_card.x,
                POSITION_EPSILON,
            );
            moving |= settle(
                PILL_SPRING,
                &mut self.pill_w,
                active_card.width,
                POSITION_EPSILON,
            );
        }

        if snap || !self.scroll_initialized {
            self.scroll = SpringState {
                position: target_scroll,
                velocity: 0.0,
            };
            self.scroll_initialized = true;
        } else {
            self.scroll = SCROLL_SPRING.step(self.scroll, target_scroll, dt);
            moving |= settle(
                SCROLL_SPRING,
                &mut self.scroll,
                target_scroll,
                POSITION_EPSILON,
            );
        }

        if !moving {
            self.updated = None;
            self.reordering = deck.dragging;
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn reorder_uses_horizontal_threshold_and_stays_in_its_origin_group() {
        let mut drag = Drag::new(1, 1..=3, 200., FULL + GAP);
        let deck = || Deck::new(800., 5, 1, None);
        drag.track(202.);
        assert!(drag.x.is_none());
        for (pointer, to, x) in [
            (0., 1, 131.),
            (265., 1, 196.),
            (266., 2, 197.),
            (900., 3, 393.),
        ] {
            drag.track(pointer);
            let mut preview = deck();
            assert_eq!(preview.preview(&drag, 0.), to);
            assert_eq!(preview.cards[1].x, x);
            assert_eq!(preview.cards[0].x, 0.);
            assert_eq!(preview.cards[4].x, 524.);
        }
    }

    #[test]
    fn stacked_preview_matches_committed_positions_and_never_leaves_viewport() {
        for width in [190., 430., 790., 1500.] {
            for from in 0..10 {
                for to in 0..10 {
                    let mut deck = Deck::new(width, 10, from, None);
                    let final_deck = Deck::new(width, 10, to, None);
                    let offset = final_deck.reveal(to, 0.);
                    let mut drag = Drag::new(from, 0..=9, 0., deck.cards[from].x - offset);
                    drag.track(final_deck.cards[to].x - deck.cards[from].x);
                    assert_eq!(deck.preview(&drag, offset), to);
                    let source = deck.cards.remove(from);
                    deck.cards.insert(to, source);
                    for (card, expected) in deck.cards.iter().zip(final_deck.cards) {
                        assert!((card.x - expected.x).abs() < 0.01);
                    }
                    for edge in [-5000., 5000.] {
                        let mut deck = Deck::new(width, 10, from, None);
                        drag.track(edge);
                        let scrolled = drag.scroll(&deck, offset, Instant::now());
                        deck.preview(&drag, scrolled);
                        let x = deck.cards[from].x - scrolled;
                        assert!(x >= -0.01 && x + FULL <= deck.viewport + 0.01);
                    }
                }
            }
        }
    }

    #[test]
    fn holding_at_a_clipped_edge_scrolls_only_to_the_end_of_the_group() {
        let deck = Deck::new(290., 15, 3, None);
        let mut drag = Drag::new(3, 3..=9, 0., 0.);
        let mut now = Instant::now();
        let mut offset = deck.cards[3].x;
        drag.track(800.);
        for _ in 0..60 {
            now += Duration::from_millis(16);
            offset = drag.scroll(&deck, offset, now);
        }
        assert_eq!(offset + deck.viewport, 9. * deck.stride + FULL);
        drag.track(-800.);
        for _ in 0..60 {
            now += Duration::from_millis(16);
            offset = drag.scroll(&deck, offset, now);
        }
        assert_eq!(offset, deck.cards[3].x);
    }

    #[test]
    fn neighboring_cards_slide_and_keep_their_positions_on_release() {
        let mut motion = Motion::default();
        let mut now = Instant::now();
        let deck = |active| Deck::new(600., 3, active, None);
        motion.update(&mut deck(0), 0, 0., false, now);
        let mut drag = Drag::new(0, 0..=2, 0., 0.);
        drag.track(100.);
        let mut preview = deck(0);
        for _ in 0..4 {
            now += Duration::from_millis(16);
            preview = deck(0);
            assert_eq!(preview.preview(&drag, 0.), 1);
            assert!(motion.update(&mut preview, 0, 0., false, now));
            assert_eq!(preview.cards[0].x, 100.);
        }
        let sliding = preview.cards[1].x;
        assert!(sliding > 0. && sliding < FULL + GAP);
        motion.reorder(0, 1);
        let mut released = deck(1);
        assert!(motion.update(&mut released, 1, 0., false, now));
        assert!((released.cards[0].x - sliding).abs() < 0.01);
        assert_eq!(released.cards[1].x, 100.);
        for _ in 0..50 {
            now += Duration::from_millis(16);
            released = deck(1);
            motion.update(&mut released, 1, 0., false, now);
        }
        assert!(!motion.reordering());
        assert_eq!(released.cards[0].x, 0.);
        assert_eq!(released.cards[1].x, FULL + GAP);
        assert_eq!(motion.pill_rect(), (FULL + GAP, FULL));
    }

    #[test]
    fn reduced_motion_keeps_direct_tracking_and_snaps_other_cards() {
        let mut motion = Motion::default();
        let mut drag = Drag::new(1, 0..=1, 131., 131.);
        drag.track(20.);
        let mut deck = Deck::new(600., 2, 1, None);
        assert_eq!(deck.preview(&drag, 0.), 0);
        assert!(!motion.update(&mut deck, 1, 0., true, Instant::now()));
        assert_eq!(deck.cards[0].x, FULL + GAP);
        assert_eq!(deck.cards[1].x, 20.);
    }

    #[test]
    fn every_active_card_can_be_revealed_even_with_multiple_origins() {
        for n in [1, 2, 5, 10, 30] {
            for i in 0..n {
                for width in [190., 258., 410., 700., 1650.] {
                    let deck = Deck::new(width, n, i, None);
                    let card = deck.cards[i];
                    assert_eq!(card.width, FULL);
                    for old in [0., 8000.] {
                        let offset = deck.reveal(i, old);
                        assert!(card.x >= offset - 0.01);
                        assert!(card.x + card.width <= offset + deck.viewport + 0.01);
                    }
                    assert_eq!(deck.arrows, Deck::new(width, n, i, Some(0)).arrows);
                }
            }
        }
    }

    #[test]
    fn stack_reserves_two_full_cards_and_preserves_the_minimum() {
        let deck = Deck::new(430., 6, 1, Some(4));
        assert!(deck.stacked && deck.arrows);
        assert_eq!(deck.cards[1].width, FULL);
        assert_eq!(deck.cards[4].width, FULL);
        assert_eq!(deck.cards[2].width, MIN + OVERLAP);
        assert_eq!(deck.cards[3].x - deck.cards[2].x, MIN + GAP);
        assert!(!Deck::new(259., 2, 1, None).stacked);
    }

    #[test]
    fn hover_animates_titles_even_when_compact_cards_already_paint_at_full_width() {
        for width in [772., 448.] {
            let mut motion = Motion::default();
            let mut now = Instant::now();
            let deck = |preview| Deck::new(width, 6, 0, preview);
            let mut start = deck(None);
            assert!(start.stacked);
            assert_eq!(start.cards[1].width == FULL, width == 772.);
            assert!(!motion.update(&mut start, 0, 0., false, now));

            let mut previous = 0.;
            for frame in 0..60 {
                let mut hover = deck(Some(1));
                let moving = motion.update(&mut hover, 0, 0., false, now);
                let progress = hover.cards[1].expansion;
                assert!((previous..=1.).contains(&progress));
                match frame {
                    0 => assert!(moving && progress == 0.),
                    1 => assert!(progress > 0. && progress < 0.1),
                    _ => {}
                }
                previous = progress;
                now += Duration::from_millis(16);
            }
            assert_eq!(previous, 1.);

            // Switch neighbors, then reverse before the first title has settled.
            let mut next = deck(Some(2));
            motion.update(&mut next, 0, 0., false, now);
            now += Duration::from_millis(32);
            let mut next = deck(Some(2));
            motion.update(&mut next, 0, 0., false, now);
            let mut back = deck(Some(1));
            assert!(motion.update(&mut back, 0, 0., false, now));
            for i in [1, 2] {
                let interrupted = next.cards[i].expansion;
                assert!(interrupted > 0. && interrupted < 1.);
                assert!((back.cards[i].expansion - interrupted).abs() < 0.0001);
            }
            let mut reduced = deck(Some(1));
            assert!(!motion.update(&mut reduced, 0, 0., true, now));
            assert_eq!(reduced.cards[1].expansion, 1.);
            assert_eq!(reduced.cards[2].expansion, 0.);
        }
    }

    #[test]
    fn pill_spring_preserves_velocity_on_retarget_and_settles_cleanly() {
        let mut motion = Motion::default();
        let t0 = Instant::now();
        let mut deck = Deck::new(600., 3, 0, None);
        assert!(!motion.update(&mut deck, 0, 0., false, t0));
        assert_eq!(motion.pill_rect(), (0., FULL));

        let mut deck = Deck::new(600., 3, 2, None);
        assert!(motion.update(&mut deck, 2, 0., false, t0 + Duration::from_millis(16)));
        assert!(motion.update(&mut deck, 2, 0., false, t0 + Duration::from_millis(48)));
        let (mid_x, mid_w) = motion.pill_rect();
        assert!(mid_x > 0. && mid_x < deck.cards[2].x);
        assert!(mid_w > FULL);

        // Retarget to tab 1 while moving right: velocity stays continuous (no hard reset).
        let mut deck = Deck::new(600., 3, 1, None);
        let mut now = t0 + Duration::from_millis(64);
        assert!(motion.update(&mut deck, 1, 0., false, now));
        for _ in 0..80 {
            now += Duration::from_millis(16);
            if !motion.update(&mut deck, 1, 0., false, now) {
                break;
            }
        }
        assert!(!motion.update(&mut deck, 1, 0., false, now + Duration::from_millis(16)));
        assert_eq!(motion.pill_rect(), (deck.cards[1].x, FULL));
    }
}
