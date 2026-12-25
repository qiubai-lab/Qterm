//! Opt-in release measurements. Only report durations. Never trace terminal
//! content, filenames, key events or OS identifiers in the resulting JSON.
use gpui::profiler::{self, FrameEvent, FrameTimingCollector};
use serde_json::{Value, json};
use std::{cell::RefCell, time::Instant};

#[derive(Default)]
struct Counters {
    shape: Vec<u64>,
    copy: Vec<u64>,
}

thread_local! {
    static CURRENT: RefCell<Option<Counters>> = const { RefCell::new(None) };
}

pub struct Profile {
    collector: FrameTimingCollector,
    enabled_here: bool,
}

#[derive(Clone, Copy)]
pub enum Stage {
    Shape,
    Copy,
}

impl Stage {
    pub fn timed<T>(self, f: impl FnOnce() -> T) -> T {
        if !CURRENT.with_borrow(Option::is_some) {
            return f();
        }
        let start = Instant::now();
        let out = f();
        let nanos = start.elapsed().as_nanos() as u64;
        CURRENT.with_borrow_mut(|c| {
            if let Some(c) = c {
                match self {
                    Self::Shape => c.shape.push(nanos),
                    Self::Copy => c.copy.push(nanos),
                }
            }
        });
        out
    }
}

fn stats(mut nanos: Vec<u64>) -> Value {
    nanos.sort_unstable();
    let n = nanos.len();
    if n == 0 {
        return json!({"count":0});
    }
    let at = |p: usize| nanos[(n * p).div_ceil(100) - 1];
    json!({"count":n, "p50Ns":at(50), "p95Ns":at(95), "maxNs":at(100),
        "totalNs":nanos.iter().sum::<u64>()})
}

impl Profile {
    pub fn start() -> Self {
        let enabled_here = profiler::set_trace_enabled(true);
        CURRENT.replace(Some(Counters::default()));
        Self {
            enabled_here,
            collector: FrameTimingCollector::new(),
        }
    }

    pub fn attach(mut self, mut record: Value) -> Value {
        let counters = CURRENT.take().unwrap_or_default();
        let mut draw = Vec::new();
        let mut prepaint = Vec::new();
        let mut paint = Vec::new();
        let mut layout = Vec::new();
        let mut present = Vec::new();
        let mut pending = Vec::new();
        let mut refresh = Vec::new();
        for event in self.collector.collect_unseen() {
            match event {
                FrameEvent::Draw(frame) => {
                    draw.push(frame.draw_duration().as_nanos() as u64);
                    prepaint.push(frame.phases.prepaint.as_nanos() as u64);
                    paint.push(frame.phases.paint.as_nanos() as u64);
                    layout.push(frame.phases.request_layout.as_nanos() as u64);
                    if let Some(d) = frame.dirty_to_draw_duration() {
                        pending.push(d.as_nanos() as u64);
                    }
                    if let Some(d) = frame.refresh_interval {
                        refresh.push(d.as_nanos() as u64);
                    }
                }
                FrameEvent::Present(frame) => {
                    present.push(frame.present_duration().as_nanos() as u64);
                }
            }
        }
        record["stages"] = json!({
            "tryFrame":stats(counters.copy), "shapeLine":stats(counters.shape),
            "draw":stats(draw), "layout":stats(layout), "prepaint":stats(prepaint),
            "paint":stats(paint), "present":stats(present), "pending":stats(pending),
            "refresh":stats(refresh)
        });
        record
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        CURRENT.take();
        if self.enabled_here {
            profiler::set_trace_enabled(false);
        }
    }
}
