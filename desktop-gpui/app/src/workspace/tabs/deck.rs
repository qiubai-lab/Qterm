//! Lay out tabs along one axis. Both orientations use the same springs,
//! hit testing and constrained drag. Group headings never occupy a tab index.
use super::TabKey;
use crate::design::{size, space};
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
/// Fast critically-damped spring for sidebar hover capsule gliding between rows.
const HOVER_SPRING: SpringConfig = SpringConfig::new(520.0, 42.0, 1.0);
/// Smooth fade spring for hover capsule enter/exit.
const HOVER_FADE_SPRING: SpringConfig = SpringConfig::new(360.0, 34.0, 1.0);
/// Critically damped spring for smooth horizontal strip scroll reveal.
const SCROLL_SPRING: SpringConfig = SpringConfig::new(360.0, 38.0, 1.0);

const POSITION_EPSILON: f32 = 0.15;
const EXPANSION_EPSILON: f32 = 0.002;
const OPACITY_EPSILON: f32 = 0.01;

#[derive(Clone, Copy)]
pub struct Card {
    pub start: f32,
    pub extent: f32,
    pub expanded: bool,
    // A compact card can already paint at FULL when the overlap is small.
    // Keep the title's alignment independent of the painted width.
    pub expansion: f32,
}

struct CardMotion {
    start: SpringState,
    extent: SpringState,
    expansion: SpringState,
}

impl CardMotion {
    fn at(card: &Card) -> Self {
        let resting = |position| SpringState {
            position,
            velocity: 0.,
        };
        Self {
            start: resting(card.start),
            extent: resting(card.extent),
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
    pub headings: Vec<(usize, f32)>,
    pub group_rails: Vec<(f32, f32)>,
    stride: f32,
    drag_extent: f32,
    shift: f32,
    dragging: bool,
}

/// The grab point is relative to the visible strip, independent of scrolling.
pub struct Drag {
    pub from: usize,
    group: RangeInclusive<usize>,
    down: f32,
    start: f32,
    pub position: Option<f32>,
    last_frame: Option<Instant>,
}

impl Drag {
    pub fn new(from: usize, group: RangeInclusive<usize>, down: f32, start: f32) -> Self {
        Self {
            from,
            group,
            down,
            start,
            position: None,
            last_frame: None,
        }
    }

    pub fn track(&mut self, pointer: f32) {
        let delta = pointer - self.down;
        if self.position.is_some() || delta.abs() >= space::XS {
            self.position = Some(self.start + delta);
        }
    }

    pub fn scroll(&mut self, deck: &Deck, offset: f32, now: Instant) -> f32 {
        let Some(x) = self.position else {
            return offset;
        };
        // Scroll while held at an edge, independently of mouse polling rate.
        let dt = self.last_frame.replace(now).map_or(1. / 60., |previous| {
            now.saturating_duration_since(previous)
                .as_secs_f32()
                .min(1. / 30.)
        });
        let overflow = x - x.clamp(0., deck.viewport - deck.drag_extent);
        let step = (overflow * 12.).clamp(-480., 480.) * dt;
        let (first, end) = deck.limits(self);
        let last = end + deck.drag_extent - deck.viewport;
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
                    start: x,
                    extent: if expanded {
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
            headings: Vec::new(),
            group_rails: Vec::new(),
            drag_extent: FULL,
            shift: FULL + GAP,
            stride: if stacked { compact + GAP } else { FULL + GAP },
            dragging: false,
        }
    }

    pub fn sidebar(viewport: f32, keys: &[TabKey]) -> Self {
        let viewport = viewport.max(size::WORKSPACE_ROW);
        let stride = size::WORKSPACE_ROW + size::WORKSPACE_ROW_GAP;
        let mut headings = Vec::new();
        let mut group_rails: Vec<(f32, f32)> = Vec::new();
        let mut start = size::WORKSPACE_LIST_TOP;
        let cards = keys
            .iter()
            .enumerate()
            .map(|(i, key)| {
                if i == 0 || key.env != keys[i - 1].env {
                    if i > 0 {
                        start += size::WORKSPACE_GROUP_GAP;
                    }
                    headings.push((i, start));
                    start += size::WORKSPACE_GROUP + space::SM;
                    group_rails.push((start, start + size::WORKSPACE_ROW));
                } else if let Some(rail) = group_rails.last_mut() {
                    rail.1 = start + size::WORKSPACE_ROW;
                }
                let card = Card {
                    start,
                    extent: size::WORKSPACE_ROW,
                    expanded: true,
                    expansion: 1.,
                };
                start += stride;
                card
            })
            .collect();
        Self {
            cards,
            viewport,
            headings,
            group_rails,
            max_offset: (start + space::MD - viewport).max(0.),
            stacked: false,
            arrows: false,
            dragging: false,
            stride,
            drag_extent: size::WORKSPACE_ROW,
            shift: stride,
        }
    }

    // With only the dragged tab expanded, all preceding tabs are compact.
    // A sidebar group starts immediately after its pinned-in-place heading.
    fn limits(&self, drag: &Drag) -> (f32, f32) {
        let first = *drag.group.start();
        let start = self.cards[first].start;
        (
            start,
            start + (*drag.group.end() - first) as f32 * self.stride,
        )
    }

    /// Hit-test against fixed slots, never against moving neighbors.
    pub fn preview(&mut self, drag: &Drag, offset: f32) -> usize {
        let Some(position) = drag.position else {
            return drag.from;
        };
        self.dragging = true;
        let (first, last) = self.limits(drag);
        let start = (position + offset)
            .clamp(first, last)
            .clamp(offset, offset + (self.viewport - self.drag_extent));
        let to = (*drag.group.start() + ((start - first) / self.stride).round() as usize)
            .min(*drag.group.end());
        if to > drag.from {
            for card in &mut self.cards[drag.from + 1..=to] {
                card.start -= self.shift;
            }
        } else {
            for card in &mut self.cards[to..drag.from] {
                card.start += self.shift;
            }
        }
        self.cards[drag.from].start = start;
        to
    }

    pub fn reveal(&self, index: usize, offset: f32) -> f32 {
        let card = self.cards[index];
        let start = self
            .headings
            .iter()
            .find(|(i, _)| *i == index)
            .map_or(card.start, |&(_, top)| if index == 0 { 0. } else { top });
        offset
            .min(start)
            .max(card.start + card.extent - self.viewport)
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
    hover_pos: SpringState,
    hover_opacity: SpringState,
    hover_initialized: bool,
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

    /// Returns the animated `(y, height)` of the sidebar active frosted capsule,
    /// with restrained vertical elastic stretch while gliding between rows.
    pub fn sidebar_pill_rect(&self) -> (f32, f32) {
        let velocity = self.pill_x.velocity;
        let stretch = (velocity.abs() * 0.009).min(6.0);
        let shift = if velocity > 0.0 {
            -stretch * 0.65
        } else {
            -stretch * 0.35
        };
        (self.pill_x.position + shift, self.pill_w.position + stretch)
    }

    /// Returns the animated `(y, opacity)` of the gliding sidebar hover capsule.
    pub fn hover_pill(&self) -> (f32, f32) {
        (
            self.hover_pos.position,
            self.hover_opacity.position.clamp(0.0, 1.0),
        )
    }

    pub fn scroll_offset(&self) -> f32 {
        self.scroll.position
    }

    pub fn update(
        &mut self,
        deck: &mut Deck,
        active: usize,
        hover: Option<usize>,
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
                    (&mut state.start, &mut card.start, POSITION_EPSILON),
                    (&mut state.extent, &mut card.extent, POSITION_EPSILON),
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
                position: active_card.start,
                velocity: 0.0,
            };
            self.pill_w = SpringState {
                position: active_card.extent,
                velocity: 0.0,
            };
            self.pill_initialized = true;
        } else {
            let prop = PILL_SPRING.propagator(dt);
            step_with(prop, &mut self.pill_x, active_card.start);
            step_with(prop, &mut self.pill_w, active_card.extent);
            moving |= settle(
                PILL_SPRING,
                &mut self.pill_x,
                active_card.start,
                POSITION_EPSILON,
            );
            moving |= settle(
                PILL_SPRING,
                &mut self.pill_w,
                active_card.extent,
                POSITION_EPSILON,
            );
        }

        if !deck.headings.is_empty() {
            let target_hover = hover
                .filter(|&i| {
                    i < deck.cards.len() && i != active && !deck.dragging && !self.reordering
                })
                .map(|i| deck.cards[i].start);
            let target_opacity = if target_hover.is_some() { 1.0 } else { 0.0 };
            if snap {
                self.hover_opacity = SpringState {
                    position: target_opacity,
                    velocity: 0.0,
                };
                if let Some(y) = target_hover {
                    self.hover_pos = SpringState {
                        position: y,
                        velocity: 0.0,
                    };
                    self.hover_initialized = true;
                }
            } else {
                let fade_prop = HOVER_FADE_SPRING.propagator(dt);
                step_with(fade_prop, &mut self.hover_opacity, target_opacity);
                moving |= settle(
                    HOVER_FADE_SPRING,
                    &mut self.hover_opacity,
                    target_opacity,
                    OPACITY_EPSILON,
                );
                if let Some(y) = target_hover {
                    if !self.hover_initialized || self.hover_opacity.position < 0.05 {
                        self.hover_pos = SpringState {
                            position: y,
                            velocity: 0.0,
                        };
                        self.hover_initialized = true;
                    } else {
                        let hov_prop = HOVER_SPRING.propagator(dt);
                        step_with(hov_prop, &mut self.hover_pos, y);
                        moving |= settle(HOVER_SPRING, &mut self.hover_pos, y, POSITION_EPSILON);
                    }
                }
            }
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

    fn groups(lengths: &[usize]) -> Vec<TabKey> {
        lengths
            .iter()
            .flat_map(|&len| {
                let env = uuid::Uuid::new_v4();
                (0..len).map(move |i| TabKey {
                    env,
                    id: i.to_string(),
                })
            })
            .collect()
    }

    #[test]
    fn vertical_reorders_skip_headings_and_cannot_cross_origins() {
        let keys = groups(&[2, 3, 1]);
        let layout = || Deck::sidebar(500., &keys);
        let initial = layout();
        assert_eq!(
            initial.headings.iter().map(|h| h.0).collect::<Vec<_>>(),
            [0, 2, 5]
        );
        for from in 2_usize..=4 {
            let step = size::WORKSPACE_ROW + size::WORKSPACE_ROW_GAP;
            for (pointer, expected) in [
                (-500., 2),
                (-step, (from - 1).max(2)),
                (step, (from + 1).min(4)),
                (500., 4),
            ] {
                let mut deck = layout();
                let mut drag = Drag::new(from, 2..=4, 0., deck.cards[from].start);
                drag.track(pointer);
                let to = deck.preview(&drag, 0.);
                assert_eq!(to, expected);
                let moved = deck.cards.remove(from);
                deck.cards.insert(to, moved);
                for (a, b) in deck.cards.iter().zip(&initial.cards) {
                    assert_eq!(a.start, b.start);
                }
                assert_eq!(initial.headings, deck.headings);
            }
        }
    }

    #[test]
    fn sidebar_switch_animates_active_pill_and_hover_springs() {
        let mut deck = Deck::sidebar(500., &groups(&[3]));
        let mut motion = Motion::default();
        let mut now = Instant::now();
        assert!(!motion.update(&mut deck, 0, None, 0., false, now));
        assert_eq!(
            motion.sidebar_pill_rect(),
            (deck.cards[0].start, size::WORKSPACE_ROW)
        );

        // Switching active row glides the sidebar pill smoothly.
        now += Duration::from_millis(16);
        assert!(motion.update(&mut deck, 2, None, 0., false, now));
        for _ in 0..80 {
            now += Duration::from_millis(16);
            if !motion.update(&mut deck, 2, None, 0., false, now) {
                break;
            }
        }
        assert_eq!(
            motion.sidebar_pill_rect(),
            (deck.cards[2].start, size::WORKSPACE_ROW)
        );

        // Hovering an inactive row starts at that row, fades in on the next frame,
        // and then glides smoothly to another row.
        now += Duration::from_millis(16);
        assert!(motion.update(&mut deck, 2, Some(0), 0., false, now));
        now += Duration::from_millis(16);
        assert!(motion.update(&mut deck, 2, Some(0), 0., false, now));
        let (hov_y, hov_op) = motion.hover_pill();
        assert_eq!(hov_y, deck.cards[0].start);
        assert!(hov_op > 0.0);
        for _ in 0..20 {
            now += Duration::from_millis(16);
            motion.update(&mut deck, 2, Some(0), 0., false, now);
        }
        now += Duration::from_millis(16);
        assert!(motion.update(&mut deck, 2, Some(1), 0., false, now));
        now += Duration::from_millis(16);
        motion.update(&mut deck, 2, Some(1), 0., false, now);
        let (mid_y, _) = motion.hover_pill();
        assert!(mid_y > deck.cards[0].start && mid_y < deck.cards[1].start);

        // Reduced motion snaps both active pill and hover capsule immediately.
        assert!(!motion.update(&mut deck, 1, Some(0), 0., true, now));
        assert_eq!(
            motion.sidebar_pill_rect(),
            (deck.cards[1].start, size::WORKSPACE_ROW)
        );
        assert_eq!(motion.hover_pill(), (deck.cards[0].start, 1.0));
    }

    #[test]
    fn sidebar_scroll_and_reveal_keep_the_selected_row_visible() {
        let keys = groups(&[5, 10, 5]);
        let deck = Deck::sidebar(175., &keys);
        let mut now = Instant::now();
        for (i, card) in deck.cards.iter().enumerate() {
            for old in [0., deck.max_offset] {
                let offset = deck.reveal(i, old);
                assert!(card.start >= offset && card.start + card.extent <= offset + deck.viewport);
            }
        }
        for &(i, top) in &deck.headings {
            let expected = if i == 0 { 0. } else { top.min(deck.max_offset) };
            assert_eq!(deck.reveal(i, deck.max_offset), expected);
        }
        let mut offset = deck.cards[5].start;
        let mut drag = Drag::new(5, 5..=14, 0., 0.);
        for (pointer, expected) in [
            (
                1000.,
                deck.cards[14].start + size::WORKSPACE_ROW - deck.viewport,
            ),
            (-1000., deck.cards[5].start),
        ] {
            drag.track(pointer);
            for _ in 0..80 {
                now += Duration::from_millis(16);
                offset = drag.scroll(&deck, offset, now);
            }
            assert_eq!(offset, expected);
        }
    }

    #[test]
    fn reorder_uses_horizontal_threshold_and_stays_in_its_origin_group() {
        let mut drag = Drag::new(1, 1..=3, 200., FULL + GAP);
        let deck = || Deck::new(800., 5, 1, None);
        drag.track(202.);
        assert!(drag.position.is_none());
        for (pointer, to, x) in [
            (0., 1, 131.),
            (265., 1, 196.),
            (266., 2, 197.),
            (900., 3, 393.),
        ] {
            drag.track(pointer);
            let mut preview = deck();
            assert_eq!(preview.preview(&drag, 0.), to);
            assert_eq!(preview.cards[1].start, x);
            assert_eq!(preview.cards[0].start, 0.);
            assert_eq!(preview.cards[4].start, 524.);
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
                    let mut drag = Drag::new(from, 0..=9, 0., deck.cards[from].start - offset);
                    drag.track(final_deck.cards[to].start - deck.cards[from].start);
                    assert_eq!(deck.preview(&drag, offset), to);
                    let source = deck.cards.remove(from);
                    deck.cards.insert(to, source);
                    for (card, expected) in deck.cards.iter().zip(final_deck.cards) {
                        assert!((card.start - expected.start).abs() < 0.01);
                    }
                    for edge in [-5000., 5000.] {
                        let mut deck = Deck::new(width, 10, from, None);
                        drag.track(edge);
                        let scrolled = drag.scroll(&deck, offset, Instant::now());
                        deck.preview(&drag, scrolled);
                        let x = deck.cards[from].start - scrolled;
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
        let mut offset = deck.cards[3].start;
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
        assert_eq!(offset, deck.cards[3].start);
    }

    #[test]
    fn neighboring_cards_slide_and_keep_their_positions_on_release() {
        let mut motion = Motion::default();
        let mut now = Instant::now();
        let deck = |active| Deck::new(600., 3, active, None);
        motion.update(&mut deck(0), 0, None, 0., false, now);
        let mut drag = Drag::new(0, 0..=2, 0., 0.);
        drag.track(100.);
        let mut preview = deck(0);
        for _ in 0..4 {
            now += Duration::from_millis(16);
            preview = deck(0);
            assert_eq!(preview.preview(&drag, 0.), 1);
            assert!(motion.update(&mut preview, 0, None, 0., false, now));
            assert_eq!(preview.cards[0].start, 100.);
        }
        let sliding = preview.cards[1].start;
        assert!(sliding > 0. && sliding < FULL + GAP);
        motion.reorder(0, 1);
        let mut released = deck(1);
        assert!(motion.update(&mut released, 1, None, 0., false, now));
        assert!((released.cards[0].start - sliding).abs() < 0.01);
        assert_eq!(released.cards[1].start, 100.);
        for _ in 0..50 {
            now += Duration::from_millis(16);
            released = deck(1);
            motion.update(&mut released, 1, None, 0., false, now);
        }
        assert!(!motion.reordering());
        assert_eq!(released.cards[0].start, 0.);
        assert_eq!(released.cards[1].start, FULL + GAP);
        assert_eq!(motion.pill_rect(), (FULL + GAP, FULL));
    }

    #[test]
    fn reduced_motion_keeps_direct_tracking_and_snaps_other_cards() {
        let mut motion = Motion::default();
        let mut drag = Drag::new(1, 0..=1, 131., 131.);
        drag.track(20.);
        let mut deck = Deck::new(600., 2, 1, None);
        assert_eq!(deck.preview(&drag, 0.), 0);
        assert!(!motion.update(&mut deck, 1, None, 0., true, Instant::now()));
        assert_eq!(deck.cards[0].start, FULL + GAP);
        assert_eq!(deck.cards[1].start, 20.);
    }

    #[test]
    fn every_active_card_can_be_revealed_even_with_multiple_origins() {
        for n in [1, 2, 5, 10, 30] {
            for i in 0..n {
                for width in [190., 258., 410., 700., 1650.] {
                    let deck = Deck::new(width, n, i, None);
                    let card = deck.cards[i];
                    assert_eq!(card.extent, FULL);
                    for old in [0., 8000.] {
                        let offset = deck.reveal(i, old);
                        assert!(card.start >= offset - 0.01);
                        assert!(card.start + card.extent <= offset + deck.viewport + 0.01);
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
        assert_eq!(deck.cards[1].extent, FULL);
        assert_eq!(deck.cards[4].extent, FULL);
        assert_eq!(deck.cards[2].extent, MIN + OVERLAP);
        assert_eq!(deck.cards[3].start - deck.cards[2].start, MIN + GAP);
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
            assert_eq!(start.cards[1].extent == FULL, width == 772.);
            assert!(!motion.update(&mut start, 0, None, 0., false, now));

            let mut previous = 0.;
            for frame in 0..60 {
                let mut hover = deck(Some(1));
                let moving = motion.update(&mut hover, 0, None, 0., false, now);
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
            motion.update(&mut next, 0, None, 0., false, now);
            now += Duration::from_millis(32);
            let mut next = deck(Some(2));
            motion.update(&mut next, 0, None, 0., false, now);
            let mut back = deck(Some(1));
            assert!(motion.update(&mut back, 0, None, 0., false, now));
            for i in [1, 2] {
                let interrupted = next.cards[i].expansion;
                assert!(interrupted > 0. && interrupted < 1.);
                assert!((back.cards[i].expansion - interrupted).abs() < 0.0001);
            }
            let mut reduced = deck(Some(1));
            assert!(!motion.update(&mut reduced, 0, None, 0., true, now));
            assert_eq!(reduced.cards[1].expansion, 1.);
            assert_eq!(reduced.cards[2].expansion, 0.);
        }
    }

    #[test]
    fn pill_spring_preserves_velocity_on_retarget_and_settles_cleanly() {
        let mut motion = Motion::default();
        let t0 = Instant::now();
        let mut deck = Deck::new(600., 3, 0, None);
        assert!(!motion.update(&mut deck, 0, None, 0., false, t0));
        assert_eq!(motion.pill_rect(), (0., FULL));

        let mut deck = Deck::new(600., 3, 2, None);
        assert!(motion.update(
            &mut deck,
            2,
            None,
            0.,
            false,
            t0 + Duration::from_millis(16)
        ));
        assert!(motion.update(
            &mut deck,
            2,
            None,
            0.,
            false,
            t0 + Duration::from_millis(48)
        ));
        let (mid_x, mid_w) = motion.pill_rect();
        assert!(mid_x > 0. && mid_x < deck.cards[2].start);
        assert!(mid_w > FULL);

        // Retarget to tab 1 while moving right: velocity stays continuous (no hard reset).
        let mut deck = Deck::new(600., 3, 1, None);
        let mut now = t0 + Duration::from_millis(64);
        assert!(motion.update(&mut deck, 1, None, 0., false, now));
        for _ in 0..80 {
            now += Duration::from_millis(16);
            if !motion.update(&mut deck, 1, None, 0., false, now) {
                break;
            }
        }
        assert!(!motion.update(
            &mut deck,
            1,
            None,
            0.,
            false,
            now + Duration::from_millis(16)
        ));
        assert_eq!(motion.pill_rect(), (deck.cards[1].start, FULL));
    }
}
