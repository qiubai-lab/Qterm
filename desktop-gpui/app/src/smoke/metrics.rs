//! Opt-in real-window measurements. The latency clock stops at terminal paint,
//! not at swap-chain presentation. No shell contents or host paths are logged.
use super::{Action, Workbench, model, type_text};
use anyhow::{Context, Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, WeakEntity};
use qterm_core::domain::workspace::SplitDirection::{Horizontal, Vertical};
use qterm_runtime::Phase;
use qterm_terminal::Frame;
use serde_json::json;
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

type View = WeakEntity<Workbench>;

#[derive(Default)]
struct Watch {
    paints: u64,
    pending: Option<(String, async_channel::Sender<Instant>)>,
}
thread_local! {static WATCH:RefCell<Watch>=RefCell::default();}

pub fn painted(frame: &Frame) {
    WATCH.with_borrow_mut(|s| {
        s.paints += 1;
        let Some((wanted, tx)) = &s.pending else {
            return;
        };
        let now = Instant::now();
        if !wanted.is_empty() {
            let mut text = String::new();
            for row in 0..frame.size.rows {
                text.push_str(frame.text(row).trim_end());
            }
            if !text.contains(wanted) {
                return;
            }
        }
        let _ = tx.try_send(now);
        s.pending = None;
    });
}
fn signal(expected: String) -> async_channel::Receiver<Instant> {
    let (tx, rx) = async_channel::bounded(1);
    WATCH.with_borrow_mut(|s| s.pending = Some((expected, tx)));
    rx
}
async fn wait(rx: async_channel::Receiver<Instant>, cx: &mut AsyncApp) -> Result<Instant> {
    let timer = cx.background_executor().timer(Duration::from_secs(6));
    futures_lite::future::race(
        async { rx.recv().await.context("paint listener dropped") },
        async {
            timer.await;
            anyhow::bail!("timed out waiting for a terminal paint")
        },
    )
    .await
}
async fn sleep(cx: &mut AsyncApp, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}
fn report(value: serde_json::Value) {
    println!("QTERM_METRIC {value}");
}
async fn ready(view: &View, cx: &mut AsyncApp, count: usize) -> Result<()> {
    for _ in 0..500 {
        if view.update(cx, |v, _| {
            v.env.panes.len() == count
                && v.env.panes.values().all(|p| {
                    p.session
                        .as_ref()
                        .is_some_and(|s| s.status().phase == Phase::Ready)
                        && p.frame
                            .as_ref()
                            .is_some_and(|f| Some(f.size) == p.grid.map(|g| g.size()))
                })
        })? {
            return Ok(());
        }
        sleep(cx, 12).await;
    }
    let (len, mismatch, connected, failed) = view.update(cx, |v, _| {
        let panes = &v.env.panes;
        let mismatch = panes
            .values()
            .filter(|p| p.frame.as_ref().map(|f| f.size) != p.grid.map(|g| g.size()))
            .count();
        let connected = panes
            .values()
            .filter(|p| {
                p.session
                    .as_ref()
                    .is_some_and(|s| s.status().phase == Phase::Ready)
            })
            .count();
        let failed = panes
            .values()
            .filter(|p| {
                p.error.is_some() || p.session.as_ref().is_some_and(|s| s.status().phase.ended())
            })
            .count();
        (panes.len(), mismatch, connected, failed)
    })?;
    anyhow::bail!(
        "expected {count} terminals, got {len}, {mismatch} pending resizes, {connected} ready, {failed} failed"
    )
}

async fn echo(handle: AnyWindowHandle, cx: &mut AsyncApp, key: &str, wanted: &str) -> Result<u64> {
    let rx = signal(wanted.to_string());
    let start = Instant::now();
    type_text(handle, cx, key);
    Ok(wait(rx, cx).await?.duration_since(start).as_micros() as u64)
}

async fn input(handle: AnyWindowHandle, view: &View, cx: &mut AsyncApp, n: usize) -> Result<()> {
    #[cfg(feature = "frame-profile")]
    let profile = super::profile::Profile::start();
    let mut latencies = Vec::new();
    let mut frames = Vec::new();
    let mut last = None;
    let root = view.update(cx, |v, _| {
        model::key(&model::current(&v.env.doc).layout).to_owned()
    })?;
    for round in 0..4 {
        let mut target = format!("qq{n}a{round}");
        echo(handle, cx, &format!("echo {target}"), &target).await?;
        for _ in 0..16 {
            target.push('x');
            latencies.push(echo(handle, cx, "x", &target).await?);
        }
        type_text(handle, cx, "\r");
    }
    sleep(cx, 150).await;
    for tick in 0..125 {
        let rx = signal(String::new());
        view.update(cx, |v, cx| {
            if n > 1 {
                let ratio = 0.5 + 0.08 * (tick as f64 * std::f64::consts::PI / 30.0).sin();
                v.change(Action::Resize(root.clone(), ratio), cx);
            }
            cx.notify();
        })?;
        if tick % 4 == 0 {
            type_text(
                handle,
                cx,
                if tick % 32 == 0 {
                    "echo "
                } else if tick % 32 == 28 {
                    "\r"
                } else {
                    "q"
                },
            );
        }
        let instant = wait(rx, cx).await?;
        if let Some(previous) = last
            && tick >= 5
        {
            frames.push(instant.duration_since(previous).as_micros() as u64);
        }
        last = Some(instant);
    }
    if n > 1 {
        view.update(cx, |v, cx| v.change(Action::Resize(root, 0.5), cx))?;
    }
    ready(view, cx, n).await?;
    let record =
        json!({"event":"interactive","visible":n,"echoUs":latencies,"paintIntervalsUs":frames});
    #[cfg(feature = "frame-profile")]
    let record = profile.attach(record);
    report(record);
    Ok(())
}

async fn expand(view: &View, cx: &mut AsyncApp, n: usize) -> Result<()> {
    view.update(cx, |v, cx| {
        let ids = model::all(&model::current(&v.env.doc).layout)
            .into_iter()
            .map(|node| model::key(node).to_owned())
            .collect::<Vec<_>>();
        for id in ids {
            v.change(Action::Focus(id), cx);
            v.split(if n == 4 { Vertical } else { Horizontal }, cx)
        }
    })?;
    ready(view, cx, n).await
}

async fn idle(view: &View, cx: &mut AsyncApp, ms: u64) -> Result<()> {
    for n in [1, 20] {
        if n > 1 {
            for page in 0..10 {
                view.update(cx, |v, cx| {
                    if page > 0 {
                        v.change(Action::Add, cx);
                    }
                    v.split(Horizontal, cx);
                })?;
                ready(view, cx, (page + 1) * 2).await?;
            }
        }
        sleep(cx, 1600).await;
        let before = WATCH.with_borrow(|s| s.paints);
        report(json!({"event":"idle-start","sessions":n}));
        sleep(cx, ms).await;
        let paints = WATCH.with_borrow(|s| s.paints) - before;
        ready(view, cx, n).await?;
        report(json!({"event":"idle-end","sessions":n,"paints":paints}));
        // Keep the process tree intact while the parent reads OS counters.
        sleep(cx, 1000).await;
    }
    Ok(())
}

async fn stress(view: &View, cx: &mut AsyncApp) -> Result<()> {
    let original = view.update(cx, |v, _| v.terminal().unwrap().generation)?;
    let mut seen = std::collections::HashSet::new();
    for i in 1..=100 {
        view.update(cx, |v, cx| v.split(Horizontal, cx))?;
        ready(view, cx, 2).await?;
        let old = view.update(cx, |v, cx| {
            let old = v.terminal().unwrap().generation;
            let block = v.env.active().to_owned();
            let onto = v
                .env
                .panes
                .keys()
                .find(|k| **k != block)
                .unwrap()
                .to_owned();
            v.change(
                Action::Move {
                    block,
                    onto,
                    direction: Vertical,
                    before: true,
                },
                cx,
            );
            old
        })?;
        ensure!(seen.insert(old), "duplicate terminal generation");
        view.update(cx, |v, cx| {
            ensure!(
                v.terminal().unwrap().generation == old,
                "move replaced the session"
            );
            v.restart(cx);
            Ok::<_, anyhow::Error>(())
        })??;
        ready(view, cx, 2).await?;
        let replacement = view.update(cx, |v, cx| {
            let generation = v.terminal().unwrap().generation;
            if i % 4 == 0 {
                v.send("exit 13\r", cx);
            }
            generation
        })?;
        ensure!(seen.insert(replacement), "restart reused generation");
        if i % 4 == 0 {
            let mut ended = false;
            for _ in 0..250 {
                if view.update(cx, |v, _| {
                    v.terminal().is_some_and(|s| s.status().phase.ended())
                })? {
                    ended = true;
                    break;
                }
                sleep(cx, 12).await;
            }
            ensure!(ended, "shell failed to exit");
        }
        // This benchmark measures termination after the test has authorized closing its own PTY.
        view.update(cx, |v, cx| {
            v.change(Action::Close(v.env.active().to_owned()), cx)
        })?;
        ensure!(
            view.update(cx, |v, _| v.env.panes.len() == 1
                && v.terminal().is_some_and(|s| s.generation == original))?,
            "original session was replaced"
        );
        if i % 10 == 0 {
            sleep(cx, 350).await;
            report(json!({"event":"cycle","count":i,"generations":seen.len()}));
        }
    }
    Ok(())
}

async fn measure(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
    mode: &str,
) -> Result<()> {
    ready(view, cx, 1).await?;
    report(json!({"event":"ready"}));
    echo(handle, cx, "echo qtermbench\r", "qtermbench").await?;
    match mode {
        "idle" => idle(view, cx, 60000).await?,
        "many" => idle(view, cx, 1000).await?,
        "stress" => stress(view, cx).await?,
        _ => {
            for n in [1, 2, 4, 8] {
                if n != 1 {
                    expand(view, cx, n).await?;
                }
                if n != 2 {
                    sleep(cx, 400).await;
                    input(handle, view, cx, n).await?;
                }
            }
        }
    }
    Ok(())
}
pub async fn run(handle: AnyWindowHandle, view: View, cx: &mut AsyncApp, mode: String) {
    let result = measure(handle, &view, cx, &mode).await;
    if let Err(e) = &result {
        eprintln!("Qterm benchmark failed · {e}")
    }
    if result.is_ok() && mode != "idle" {
        sleep(cx, 800).await;
    }
    let _ = view.update(cx, |v, cx| {
        if result.is_ok() {
            std::fs::write(v.host.root.join("smoke.ok"), "complete").unwrap();
        }
        v.env.panes.clear();
        cx.quit()
    });
}
