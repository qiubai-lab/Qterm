use gpui::{
    AnyElement, Div, IntoElement, ParentElement, SpringAnimation, Styled, canvas, div, px, relative,
};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

/// A device preference shared by local and remote workspaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "effect", rename_all = "camelCase")]
pub(crate) enum SwitchEffect {
    #[default]
    Slide,
    Float,
}

const FILE: &str = "workspace-switch-gpui.json";
const INCOMING_TRAVEL: f32 = 34.;
const OUTGOING_PARALLAX: f32 = 22.;

impl SwitchEffect {
    pub(crate) fn load(root: &Path) -> Self {
        fs::File::open(root.join("device").join(FILE))
            .ok()
            .and_then(|file| serde_json::from_reader(file.take(4096)).ok())
            .unwrap_or_default()
    }

    pub(crate) fn save(self, root: &Path) -> io::Result<()> {
        let dir = root.join("device");
        fs::create_dir_all(&dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer(&mut temp, &self)?;
        temp.persist(dir.join(FILE))?;
        Ok(())
    }

    pub(crate) fn slide(
        progress: f32,
        direction: f32,
        layout: AnyElement,
        snapshot: impl FnOnce() -> Option<AnyElement>,
    ) -> Div {
        let p = progress.clamp(0., 1.);
        let mut stage = div().relative().size_full().overflow_hidden();
        let opacity = (1. - p * 1.45).max(0.);
        if opacity > 0.01
            && let Some(old) = snapshot()
        {
            stage = stage.child(
                div()
                    .absolute()
                    .size_full()
                    .top_0()
                    .left(px(-direction * OUTGOING_PARALLAX * p))
                    .opacity(opacity)
                    .child(old),
            );
        }
        stage.child(
            div()
                .relative()
                .size_full()
                .left(px(direction * INCOMING_TRAVEL * (1. - p)))
                .opacity(0.14 + 0.86 * p.powf(0.68))
                .child(layout),
        )
    }

    pub(crate) fn preview_spring() -> SpringAnimation<f32> {
        SpringAnimation::new(super::STAGE_SPRING)
            .to(1.)
            .from(0.)
            .with_epsilon(super::SETTLE_EPSILON)
    }
}

/// Each split divides the remaining stagger budget, so even heavily nested
/// workspaces finish in one pass. Both directions start in the top-left.
#[derive(Clone, Copy)]
pub(crate) struct Cascade {
    time: f32,
    stagger: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Depth {
    pub scale: f32,
    pub opacity: f32,
}

impl Cascade {
    pub const DURATION_MS: u64 = 480;
    const STAGGER: f32 = 0.28;
    const PANE_DURATION: f32 = 1. - Self::STAGGER;
    const FADE: f32 = Self::PANE_DURATION * 0.8;
    const DEPTH: f32 = 0.06;

    pub fn new(progress: f32, has_snapshot: bool) -> Self {
        // With no previous pane, skip the delay before the first fade-in.
        let start = if has_snapshot {
            0.
        } else {
            Self::PANE_DURATION - Self::FADE
        };
        Self {
            time: start + (1. - start) * progress,
            stagger: Self::STAGGER,
        }
    }

    pub fn split(self) -> (Self, Self) {
        let stagger = self.stagger * 0.5;
        (
            Self { stagger, ..self },
            Self {
                time: self.time - stagger,
                stagger,
            },
        )
    }

    pub fn branches(wave: Option<Self>) -> (Option<Self>, Option<Self>) {
        let Some(wave) = wave else {
            return (None, None);
        };
        let (a, b) = wave.split();
        (Some(a), Some(b))
    }

    pub(super) fn has_outgoing(self) -> bool {
        self.time < Self::FADE + self.stagger
    }

    pub fn outgoing(self) -> Depth {
        Self::recede(self.time)
    }

    // Retire text before the pane outline. Differently sized splits can
    // otherwise put two sets of glyphs on top of one another at the turn.
    pub(super) fn outgoing_content_opacity(self) -> f32 {
        1. - smoothstep(self.time / (Self::PANE_DURATION * 0.5))
    }

    pub fn incoming(self) -> Depth {
        Self::recede(Self::PANE_DURATION - self.time)
    }

    // Read this path backwards for the new pane. Both layers meet at the
    // same depth halfway through, with the fades extending past the turn.
    fn recede(time: f32) -> Depth {
        Depth {
            scale: 1. - Self::DEPTH * travel(time / (Self::PANE_DURATION * 0.5)),
            opacity: 1. - smoothstep(time / Self::FADE),
        }
    }
}

// Integrate a trapezoidal velocity profile: linear ramps around a steady glide.
fn travel(t: f32) -> f32 {
    const RAMP: f32 = 0.2;
    let t = t.clamp(0., 1.);
    let ramp = |x: f32| x * x / (2. * RAMP * (1. - RAMP));
    if t < RAMP {
        ramp(t)
    } else if t > 1. - RAMP {
        1. - ramp(1. - t)
    } else {
        (t - RAMP * 0.5) / (1. - RAMP)
    }
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Depth {
    // Blend tool contents by fade progress, independent of zoom distance.
    pub(super) fn tool_reveal(self) -> f32 {
        smoothstep((self.opacity - 0.3) / 0.65)
    }

    /// Center the presentation layer without changing its pane's allocation.
    pub fn overlay(self, content: impl IntoElement) -> Div {
        let inset = relative((1. - self.scale) * 0.5);
        // Resolve centered labels and half-pixel baselines relative to the
        // pane, not its changing fractional offset in the parent split.
        let mut pane = content.into_any_element();
        div()
            .absolute()
            .left(inset)
            .top(inset)
            .w(relative(self.scale))
            .h(relative(self.scale))
            .opacity(self.opacity)
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let bounds = window.pixel_snap_bounds(bounds);
                        pane.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                        pane
                    },
                    |_, mut pane, window, cx| pane.paint(window, cx),
                )
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_recedes_then_resurfaces_without_moving_the_block_center() {
        let mut previous = Cascade::new(0., true);
        assert_eq!(previous.outgoing().scale, 1.);
        assert_eq!(previous.outgoing().opacity, 1.);
        assert_eq!(previous.incoming().opacity, 0.);
        for tick in 1..=100 {
            let frame = Cascade::new(tick as f32 / 100., true);
            assert!(frame.outgoing().scale <= previous.outgoing().scale);
            assert!(frame.incoming().scale >= previous.incoming().scale);
            assert!(frame.outgoing().opacity <= previous.outgoing().opacity);
            assert!(frame.incoming().opacity >= previous.incoming().opacity);
            assert!(frame.outgoing().opacity + frame.incoming().opacity > 0.6);
            assert!(frame.outgoing().scale >= 0.94 && frame.incoming().scale >= 0.94);
            previous = frame;
        }
        assert_eq!(previous.incoming().scale, 1.);
        assert_eq!(previous.incoming().opacity, 1.);
        assert_eq!(previous.outgoing().opacity, 0.);
        assert_eq!(Cascade::new(0., false).incoming().opacity, 0.);
        assert!(Cascade::new(0.05, false).incoming().opacity > 0.);
    }

    #[test]
    fn fade_leads_the_rise_and_meets_the_sink_at_equal_depth() {
        let frame = |t| Cascade::new(t * Cascade::PANE_DURATION, true);
        let early = frame(0.3).incoming();
        assert!(early.opacity > 0. && early.opacity < 0.1);
        assert_eq!(early.tool_reveal(), 0.);
        assert_eq!(early.scale, frame(0.).incoming().scale);
        let mid = frame(0.5);
        assert_eq!(mid.incoming().scale, mid.outgoing().scale);
        assert_eq!(mid.incoming().opacity, mid.outgoing().opacity);
        assert_eq!(frame(0.).outgoing_content_opacity(), 1.);
        assert_eq!(mid.outgoing_content_opacity(), 0.);
        assert!(mid.outgoing().opacity > 0.);
        assert!(frame(0.7).outgoing().opacity < 0.1);
        assert_eq!(frame(1.).incoming().tool_reveal(), 1.);
    }

    #[test]
    fn depth_travel_has_a_constant_middle_speed_and_soft_ends() {
        let step = |t| travel(t + 0.1) - travel(t);
        let cruise = step(0.4);
        for t in [0.2, 0.3, 0.5, 0.6, 0.7] {
            assert!((step(t) - cruise).abs() < 1e-6);
        }
        assert!(step(0.) < step(0.1) && step(0.1) < cruise);
        assert!(cruise > step(0.8) && step(0.8) > step(0.9));
    }

    #[test]
    fn successive_panes_have_distinct_depth_and_finish_in_bounded_time() {
        let (first, rest) = Cascade::new(0.24, true).split();
        let (second, third) = rest.split();
        assert!(first.outgoing().scale < second.outgoing().scale);
        assert!(second.outgoing().scale < third.outgoing().scale);
        let (first, rest) = Cascade::new(0.6, true).split();
        let (second, third) = rest.split();
        assert!(first.incoming().scale > second.incoming().scale);
        assert!(second.incoming().scale > third.incoming().scale);
        let mut last = Cascade::new(1., true);
        for _ in 0..32 {
            last = last.split().1;
        }
        assert_eq!(last.incoming().scale, 1.);
        assert_eq!(last.incoming().opacity, 1.);
    }

    #[test]
    fn device_preference_round_trips_and_falls_back_to_slide() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        assert_eq!(SwitchEffect::load(root), SwitchEffect::Slide);
        for effect in [SwitchEffect::Float, SwitchEffect::Slide] {
            effect.save(root).unwrap();
            assert_eq!(SwitchEffect::load(root), effect);
        }
        let path = root.join("device").join(FILE);
        fs::write(&path, br#"{"effect":"future"}"#).unwrap();
        assert_eq!(SwitchEffect::load(root), SwitchEffect::Slide);
        assert_eq!(fs::read(path).unwrap(), br#"{"effect":"future"}"#);
        assert!(
            SwitchEffect::Float
                .save(&root.join("device").join(FILE))
                .is_err()
        );
    }
}
