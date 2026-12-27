use crate::design::motion;
use gpui::{AnyElement, Div, ParentElement, SpringAnimation, Styled, div, px, relative};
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
    pub(super) fn load(root: &Path) -> Self {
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
    const SINK_END: f32 = 0.42;
    const RISE_START: f32 = 0.20;
    const STAGGER: f32 = 0.28;
    const DEPTH: f32 = 0.34;

    pub fn new(progress: f32, has_snapshot: bool) -> Self {
        // Closing the active tab can remove the outgoing layout before render.
        let start = if has_snapshot {
            0.
        } else {
            Self::RISE_START + 0.075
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
        self.time < Self::SINK_END + self.stagger
    }

    pub fn outgoing(self) -> Depth {
        let p = (self.time / Self::SINK_END).clamp(0., 1.);
        Depth {
            scale: 1. - Self::DEPTH * p * p,
            opacity: 1. - smoothstep((p - 0.2) / 0.8),
        }
    }

    pub fn incoming(self) -> Depth {
        let p = ((self.time - Self::RISE_START) / (1. - Self::RISE_START - Self::STAGGER))
            .clamp(0., 1.);
        Depth {
            scale: 1. - Self::DEPTH * (1. - motion::ease_out_cubic(p)),
            opacity: smoothstep(p / 0.48),
        }
    }
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Depth {
    /// Only the read-only visual copy changes size, centered within its own
    /// pane. The live view underneath always keeps its actual input geometry.
    pub fn overlay(self, content: impl gpui::IntoElement) -> Div {
        let inset = relative((1. - self.scale) * 0.5);
        div()
            .absolute()
            .left(inset)
            .top(inset)
            .w(relative(self.scale))
            .h(relative(self.scale))
            .opacity(self.opacity)
            .child(content)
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
            assert!(frame.outgoing().opacity + frame.incoming().opacity > 0.4);
            previous = frame;
        }
        assert_eq!(previous.incoming().scale, 1.);
        assert_eq!(previous.incoming().opacity, 1.);
        assert_eq!(previous.outgoing().opacity, 0.);
        assert!(Cascade::new(0., false).incoming().opacity > 0.);
    }

    #[test]
    fn successive_panes_have_distinct_depth_and_finish_in_bounded_time() {
        let (first, rest) = Cascade::new(0.24, true).split();
        let (second, third) = rest.split();
        assert!(first.outgoing().scale < second.outgoing().scale);
        assert!(second.outgoing().scale < third.outgoing().scale);
        let (first, rest) = Cascade::new(0.5, true).split();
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
