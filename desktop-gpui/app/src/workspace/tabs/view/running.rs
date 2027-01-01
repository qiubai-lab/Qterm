//! Workspace running-activity pixel starfield, 2x2 pixel pulse icon, and buoyant subtitle slot.
use super::sidebar;
use crate::{
    design::{Type, Typography, space},
    theme::Theme,
};
use gpui::{prelude::*, *};
use std::{
    collections::hash_map::DefaultHasher,
    f32::consts::TAU,
    hash::{Hash, Hasher},
    sync::OnceLock,
    time::Instant,
};

/// Critically-damped slow buoyant spring (~560 ms settle, zero overshoot)
/// for underwater emergence of the running badge and pixel starfield.
const RUNNING_EMERGE_SPRING: SpringConfig = SpringConfig::new(110.0, 21.0, 1.0);

/// Number of stationary crisp pixel stars per card ("较密" density).
const STAR_COUNT: usize = 42;
const STAR_COLS: usize = 14;
const STAR_ROWS: usize = 3;

/// Running subtitle label shown while a workspace has an active task.
const RUNNING_LABEL: &str = "任务运行中";
const UNREAD_LABEL: &str = "新通知";
const UNREAD_ICON_SLOT_WIDTH: f32 = 15.0;
const UNREAD_ICON_SIZE: f32 = 11.0;
const RUNNING_ICON_SIZE: f32 = 9.0;
const REDUCED_STATIC_TIME: f32 = 1.6;

static ANIMATION_EPOCH: OnceLock<Instant> = OnceLock::new();

fn elapsed_secs(reduced: bool) -> f32 {
    if reduced {
        REDUCED_STATIC_TIME
    } else {
        ANIMATION_EPOCH
            .get_or_init(Instant::now)
            .elapsed()
            .as_secs_f32()
    }
}

#[derive(Clone, Copy, Debug)]
struct PixelStar {
    x: f32,
    y: f32,
    depth: f32,
    size: f32,
    phase: f32,
    rate: f32,
}

struct SeededRng(u32);

impl SeededRng {
    fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f32) / (u32::MAX as f32)
    }
}

pub(super) fn seed_for_tab(key: &impl Hash) -> u32 {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    let bits = h.finish();
    (bits ^ (bits >> 32)) as u32
}

fn generate_stars(seed: u32) -> [PixelStar; STAR_COUNT] {
    let mut rng = SeededRng(8191_u32.wrapping_add(seed.wrapping_mul(4099)));
    std::array::from_fn(|i| {
        let col = (i % STAR_COLS) as f32;
        let row = (i / STAR_COLS) as f32;
        let x = ((col + 0.15 + rng.next_f32() * 0.70) / STAR_COLS as f32).clamp(0.03, 0.97);
        let y = ((row + 0.18 + rng.next_f32() * 0.64) / STAR_ROWS as f32).clamp(0.08, 0.92);
        let depth = rng.next_f32();
        let size = if depth > 0.58 { 2.0 } else { 1.5 };
        let phase = rng.next_f32() * TAU;
        let rate = 1.15 + rng.next_f32() * 1.15;
        PixelStar {
            x,
            y,
            depth,
            size,
            phase,
            rate,
        }
    })
}

/// Evaluate the pure-opacity twinkle & breathing wave for one stationary star.
/// Returns `(alpha, highlight)` where `alpha` stays above a visible floor so the
/// starfield never completely darkens while running.
fn sample_star(star: PixelStar, time: f32, presence: f32) -> (f32, f32) {
    let breath = 0.66 + 0.34 * (0.5 + 0.5 * (time * TAU / 3.0).sin());
    let wave = 0.5 + 0.5 * (star.x * 7.0 + star.y * 3.0 - time * 2.0).sin();
    let crest = wave * wave * (3.0 - 2.0 * wave);
    let local_twinkle = 0.5 + 0.5 * (time * star.rate + star.phase).sin();
    let sparkle = 0.22 + (crest * 0.68 + local_twinkle * 0.32) * 0.78;

    let legibility = 0.22 + 0.78 * ((star.x - 0.05) / 0.62).clamp(0.0, 1.0);
    let edge_fade = (star.x / 0.06)
        .min((1.0 - star.x) / 0.06)
        .min(star.y / 0.10)
        .min((1.0 - star.y) / 0.10)
        .clamp(0.0, 1.0);

    // Keep the starfield whisper-soft so it adds atmospheric texture without
    // competing against the workspace title, status text, or leaf counter.
    let alpha = sparkle
        * (0.28 + star.depth * 0.22)
        * breath
        * legibility
        * edge_fade
        * presence.clamp(0., 1.);
    let highlight = ((sparkle - 0.45) / 0.55).clamp(0.0, 1.0) * 0.45;
    (alpha, highlight)
}

/// Evaluate one dot of the 2x2 clockwise pixel pulse icon (`0.48..=1.0`, never dark).
fn sample_icon_dot(dot_index: usize, time: f32, reduced: bool) -> f32 {
    if reduced {
        return [1.0, 0.68, 0.68, 0.92][dot_index];
    }
    // Clockwise order for [TL, TR, BL, BR]
    const PHASE_FRACTION: [f32; 4] = [0.0, 0.25, 0.75, 0.50];
    let cycle = (time / 1.5 + PHASE_FRACTION[dot_index]).fract();
    let wave = 0.5 + 0.5 * (cycle * TAU).cos();
    0.48 + 0.52 * wave
}

/// Stationary dense pixel-star overlay with borderless wave twinkling and buoyant fade-in/out.
pub(super) fn starfield(id: &str, seed: u32, running: bool, reduced: bool, t: Theme) -> AnyElement {
    let target = if running { 1.0_f32 } else { 0.0 };
    if reduced {
        if !running {
            return div().into_any_element();
        }
        return starfield_canvas(seed, 1.0, true, t);
    }
    div()
        .absolute()
        .inset_0()
        .with_spring(
            SharedString::from(format!("{id}-running-stars")),
            SpringAnimation::new(RUNNING_EMERGE_SPRING)
                .to(target)
                .with_epsilon(0.005),
            move |el, amount| {
                let presence = amount.clamp(0., 1.);
                if presence <= 0.005 {
                    el
                } else {
                    el.child(starfield_canvas(seed, presence, false, t))
                }
            },
        )
        .into_any_element()
}

fn starfield_canvas(seed: u32, presence: f32, reduced: bool, t: Theme) -> AnyElement {
    let stars = generate_stars(seed);
    let phase_offset = (seed % 1000) as f32 * 0.013;
    canvas(
        move |_, window, _| {
            if !reduced {
                window.request_animation_frame();
            }
        },
        move |bounds, _, window, _| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w < 2. || h < 2. {
                return;
            }
            let time = elapsed_secs(reduced) + phase_offset;
            for star in stars {
                let (alpha, highlight) = sample_star(star, time, presence);
                if alpha < 0.015 {
                    continue;
                }
                let x = bounds.left() + px((star.x * w).round());
                let y = bounds.top() + px((star.y * h).round());
                let color = t.tab_running_star_color(highlight, alpha);
                window.paint_quad(fill(
                    Bounds::new(point(x, y), size(px(star.size), px(star.size))),
                    color,
                ));
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// Crisp 2x2 clockwise-pulsing pixel dot icon (never goes dark).
pub(super) fn pixel_icon(side: f32, reduced: bool, t: Theme) -> AnyElement {
    canvas(
        move |_, window, _| {
            if !reduced {
                window.request_animation_frame();
            }
        },
        move |bounds, _, window, _| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            let side = w.min(h);
            if side < 4. {
                return;
            }
            let gap = (side * 0.16).max(1.2);
            let dot = ((side - gap) * 0.5).max(1.5);
            let origin_x = bounds.left() + px((w - (dot * 2. + gap)) * 0.5);
            let origin_y = bounds.top() + px((h - (dot * 2. + gap)) * 0.5);
            let time = elapsed_secs(reduced);
            let offsets = [
                (0., 0.),
                (dot + gap, 0.),
                (0., dot + gap),
                (dot + gap, dot + gap),
            ];
            for (i, (dx, dy)) in offsets.into_iter().enumerate() {
                let alpha = sample_icon_dot(i, time, reduced);
                let color = t.tab_running_star_color(0.0, alpha);
                let mut quad = fill(
                    Bounds::new(
                        point(origin_x + px(dx), origin_y + px(dy)),
                        size(px(dot), px(dot)),
                    ),
                    color,
                );
                quad.corner_radii = Corners::all(px(0.8));
                window.paint_quad(quad);
            }
        },
    )
    .size(px(side))
    .flex_shrink_0()
    .into_any_element()
}

/// Sidebar subtitle slot that cross-transitions between the idle workspace summary
/// and `[2x2 icon] 任务运行中` with an underwater buoyant rise/sink effect.
pub(super) fn subtitle(
    id: &str,
    running: bool,
    current: bool,
    reduced: bool,
    detail: String,
    t: Theme,
) -> AnyElement {
    let detail_color = if current { t.muted } else { t.dim };
    let running_row = move |progress: f32| {
        let p = progress.clamp(0., 1.);
        let rise = (1.0 - p) * 7.0;
        let alpha = p * p.sqrt();
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .whitespace_nowrap()
            .top(px(rise))
            .opacity(alpha)
            .child(pixel_icon(RUNNING_ICON_SIZE, reduced, t))
            .child(
                div()
                    .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                    .text_color(rgb(t.accent))
                    .child(RUNNING_LABEL),
            )
    };

    if reduced {
        return div()
            .relative()
            .h(px(Type::CAPTION.line))
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .typo(Type::CAPTION)
            .font_features(crate::theme::tabular_figures())
            .text_color(rgb(detail_color))
            .when_else(
                running,
                |d| d.child(running_row(1.0)),
                |d| d.child(div().min_w_0().truncate().child(detail)),
            )
            .into_any_element();
    }

    let target = if running { 1.0_f32 } else { 0.0 };
    div()
        .relative()
        .h(px(Type::CAPTION.line))
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .typo(Type::CAPTION)
        .font_features(crate::theme::tabular_figures())
        .text_color(rgb(detail_color))
        .with_spring(
            SharedString::from(format!("{id}-running-subtitle")),
            SpringAnimation::new(RUNNING_EMERGE_SPRING)
                .to(target)
                .with_epsilon(0.005),
            move |el, amount| {
                let p = amount.clamp(0., 1.);
                let idle_alpha = (1.0 - p * 1.35).clamp(0., 1.);
                let idle_shift = -p * 5.0;
                el.when(idle_alpha > 0.01, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .top(px(idle_shift))
                            .opacity(idle_alpha)
                            .flex()
                            .items_center()
                            .child(div().min_w_0().truncate().child(detail.clone())),
                    )
                })
                .when(p > 0.01, |d| d.child(running_row(p)))
            },
        )
        .into_any_element()
}

/// Evaluate the breathing phase (`0.0..=1.0`) for the short unread rail bar.
fn sample_unread_rail_breath(time: f32, reduced: bool) -> f32 {
    if reduced {
        1.0
    } else {
        0.5 + 0.5 * (time * TAU / 2.2).sin()
    }
}

/// Short breathing coral rail bar on the sidebar guide line for inactive unread tabs.
pub(super) fn unread_rail(y: f32, height: f32, reduced: bool, t: Theme) -> AnyElement {
    let inset = 13.0;
    let rail_h = (height - 2. * inset).max(12.);
    canvas(
        move |_, window, _| {
            if !reduced {
                window.request_animation_frame();
            }
        },
        move |bounds, _, window, _| {
            let breath = sample_unread_rail_breath(elapsed_secs(reduced), reduced);
            let scale_y = if reduced { 1.0 } else { 0.84 + 0.16 * breath };
            let full_h: f32 = bounds.size.height.into();
            let h = (full_h * scale_y).max(6.);
            let dy = (full_h - h) * 0.5;
            let mut quad = fill(
                Bounds::new(
                    point(bounds.left(), bounds.top() + px(dy)),
                    size(bounds.size.width, px(h)),
                ),
                t.tab_unread_rail_color(breath),
            );
            quad.corner_radii = Corners::all(px(1.));
            window.paint_quad(quad);
        },
    )
    .absolute()
    .left(px(sidebar::RAIL_X - 0.5))
    .top(px(y + inset))
    .w(px(2.))
    .h(px(rail_h))
    .into_any_element()
}

/// Borderless left-to-right coral tint wash for unread OSC notification tabs.
pub(super) fn unread_wash(
    id: &str,
    unread: bool,
    corner_radius: f32,
    reduced: bool,
    t: Theme,
) -> AnyElement {
    if reduced {
        if !unread {
            return div().into_any_element();
        }
        return match t.tab_unread_wash(1.0) {
            Some(bg) => div()
                .absolute()
                .inset_0()
                .rounded(px(corner_radius))
                .bg(bg)
                .into_any_element(),
            None => div().into_any_element(),
        };
    }
    let target = if unread { 1.0_f32 } else { 0.0 };
    div()
        .absolute()
        .inset_0()
        .rounded(px(corner_radius))
        .with_spring(
            SharedString::from(format!("{id}-unread-wash")),
            SpringAnimation::new(RUNNING_EMERGE_SPRING)
                .to(target)
                .with_epsilon(0.005),
            move |el, amount| match t.tab_unread_wash(amount) {
                Some(bg) if amount > 0.005 => el.bg(bg),
                _ => el,
            },
        )
        .into_any_element()
}

/// Buoyant notification bell icon that emerges before the workspace title on unread tabs.
pub(super) fn unread_title_icon(id: &str, unread: bool, reduced: bool, t: Theme) -> AnyElement {
    let build_inner = move |progress: f32| {
        let p = progress.clamp(0., 1.);
        let rise = (1.0 - p) * 5.0;
        let alpha = p * p.sqrt();
        div()
            .flex()
            .items_center()
            .pr(px(space::XS))
            .mt(px(rise))
            .opacity(alpha)
            .child(
                svg()
                    .path("bell.svg")
                    .size(px(UNREAD_ICON_SIZE))
                    .flex_shrink_0()
                    .text_color(rgb(t.danger)),
            )
    };

    if reduced {
        if !unread {
            return div().into_any_element();
        }
        return div()
            .w(px(UNREAD_ICON_SLOT_WIDTH))
            .h(px(Type::BODY_STRONG.line))
            .overflow_hidden()
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(build_inner(1.0))
            .into_any_element();
    }

    let target = if unread { 1.0_f32 } else { 0.0 };
    div()
        .h(px(Type::BODY_STRONG.line))
        .overflow_hidden()
        .flex()
        .items_center()
        .flex_shrink_0()
        .with_spring(
            SharedString::from(format!("{id}-unread-icon")),
            SpringAnimation::new(RUNNING_EMERGE_SPRING)
                .to(target)
                .with_epsilon(0.005),
            move |el, amount| {
                let p = amount.clamp(0., 1.);
                if p <= 0.01 {
                    el.w(px(0.))
                } else {
                    el.w(px(UNREAD_ICON_SLOT_WIDTH * p)).child(build_inner(p))
                }
            },
        )
        .into_any_element()
}

/// Compact `新通知` pill placed at the right end of the workspace title row,
/// cleanly yielding to the hover close button and staying clear of `任务运行中`.
pub(super) fn unread_title_pill(
    id: &str,
    unread: bool,
    hidden_by_close: bool,
    reduced: bool,
    t: Theme,
) -> AnyElement {
    let visible = unread && !hidden_by_close;
    let badge = move || {
        div()
            .px(px(5.))
            .py(px(1.))
            .rounded_full()
            .bg(t.tab_unread_badge_bg())
            .typo(Type::MICRO)
            .text_color(rgb(t.danger))
            .whitespace_nowrap()
            .child(UNREAD_LABEL)
    };

    if reduced {
        if !visible {
            return div().into_any_element();
        }
        return div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .child(badge())
            .into_any_element();
    }

    let target = if visible { 1.0_f32 } else { 0.0 };
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .with_spring(
            SharedString::from(format!("{id}-unread-pill")),
            SpringAnimation::new(crate::design::motion::SPRING_TONE)
                .to(target)
                .with_epsilon(0.01),
            move |el, amount| {
                let p = amount.clamp(0., 1.);
                if p <= 0.01 {
                    el
                } else {
                    el.mt(px((1.0 - p) * 3.0)).opacity(p).child(badge())
                }
            },
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{
        STAR_COUNT, generate_stars, sample_icon_dot, sample_star, sample_unread_rail_breath,
        seed_for_tab,
    };

    #[test]
    fn starfield_is_dense_stationary_and_in_bounds() {
        let stars_a = generate_stars(seed_for_tab(&"ws-1"));
        let stars_b = generate_stars(seed_for_tab(&"ws-2"));
        assert_eq!(stars_a.len(), STAR_COUNT);
        assert_ne!(stars_a[0].x, stars_b[0].x);
        for star in stars_a {
            assert!((0.03..=0.97).contains(&star.x));
            assert!((0.08..=0.92).contains(&star.y));
            assert!(star.size == 1.5 || star.size == 2.0);
        }
    }

    #[test]
    fn breathing_wave_never_completely_darkens_running_stars_or_icon() {
        let stars = generate_stars(seed_for_tab(&"ws-6"));
        let mid_star = stars
            .iter()
            .copied()
            .find(|s| s.x > 0.5 && s.x < 0.9 && s.y > 0.2 && s.y < 0.8)
            .expect("mid-right star");
        for step in 0..60 {
            let t = step as f32 * 0.1;
            let (alpha, _) = sample_star(mid_star, t, 1.0);
            assert!(
                alpha > 0.02 && alpha < 0.55,
                "star alpha out of restrained visible range at t={t}: alpha={alpha}"
            );
            for dot in 0..4 {
                let dot_alpha = sample_icon_dot(dot, t, false);
                assert!(
                    (0.47..=1.01).contains(&dot_alpha),
                    "icon dot {dot} out of range at t={t}: {dot_alpha}"
                );
            }
            let rail = sample_unread_rail_breath(t, false);
            assert!((0.0..=1.0).contains(&rail));
        }
        assert_eq!(sample_unread_rail_breath(0.0, true), 1.0);
    }
}
