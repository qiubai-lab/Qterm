//! Tab deck layout (128/40 px cards) powered by GPUI's native analytical springs.
use gpui::{SpringConfig, SpringState};
use std::time::Instant;

pub const FULL: f32 = 128.;
const MIN: f32 = 40.;
const GAP: f32 = 3.;
const OVERLAP: f32 = 8.;
const ARROWS: f32 = 2. * (26. + GAP);

/// Critically damped spring for stacked tab expansion/collapse (~190ms settle).
const CARD_SPRING: SpringConfig = SpringConfig::new(420.0, 41.0, 1.0);
/// Tactile slightly-underdamped spring for the floating selection pill (preserves velocity).
const PILL_SPRING: SpringConfig = SpringConfig::new(460.0, 38.0, 1.0);
/// Critically damped spring for smooth horizontal strip scroll reveal.
const SCROLL_SPRING: SpringConfig = SpringConfig::new(360.0, 38.0, 1.0);

const POSITION_EPSILON: f32 = 0.15;

#[derive(Clone, Copy)]
pub struct Card {
    pub x: f32,
    pub width: f32,
    pub expanded: bool,
}

pub struct Deck {
    pub cards: Vec<Card>,
    pub viewport: f32,
    pub max_offset: f32,
    pub stacked: bool,
    pub arrows: bool,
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
        }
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

fn settle(config: SpringConfig, state: &mut SpringState, target: f32) -> bool {
    if config.is_settled(*state, target, POSITION_EPSILON) {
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
    springs: Vec<(SpringState, SpringState)>,
    pill_x: SpringState,
    pill_w: SpringState,
    pill_initialized: bool,
    scroll: SpringState,
    scroll_initialized: bool,
    updated: Option<Instant>,
}

impl Motion {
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

        if snap || self.springs.len() != deck.cards.len() {
            self.springs = deck
                .cards
                .iter()
                .map(|c| {
                    (
                        SpringState {
                            position: c.x,
                            velocity: 0.0,
                        },
                        SpringState {
                            position: c.width,
                            velocity: 0.0,
                        },
                    )
                })
                .collect();
        } else if deck.stacked {
            let prop = CARD_SPRING.propagator(dt);
            for ((x, w), card) in self.springs.iter_mut().zip(&mut deck.cards) {
                step_with(prop, x, card.x);
                step_with(prop, w, card.width);
                moving |= settle(CARD_SPRING, x, card.x);
                moving |= settle(CARD_SPRING, w, card.width);
                card.x = x.position;
                card.width = w.position;
            }
        }

        let active_card = deck.cards[active];
        if snap || !self.pill_initialized {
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
            moving |= settle(PILL_SPRING, &mut self.pill_x, active_card.x);
            moving |= settle(PILL_SPRING, &mut self.pill_w, active_card.width);
        }

        if snap || !self.scroll_initialized {
            self.scroll = SpringState {
                position: target_scroll,
                velocity: 0.0,
            };
            self.scroll_initialized = true;
        } else {
            self.scroll = SCROLL_SPRING.step(self.scroll, target_scroll, dt);
            moving |= settle(SCROLL_SPRING, &mut self.scroll, target_scroll);
        }

        if !moving {
            self.updated = None;
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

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
