use super::{Grid, QUEUE_DEPTH, Session};
use qterm_terminal::{Role, Size};
use std::{
    io::Write,
    time::{Duration, Instant},
};

/// Full grid and bounded queue. Check every numbered line against the history
/// before the next batch can evict it. There is never a second live parser.
#[test]
#[ignore = "100 MiB release benchmark; run with --release --ignored --nocapture"]
fn ordered_log() {
    const BATCH: usize = 4096;
    const ROWS: usize = 1280 * 1024;
    let size = Size::new(120, 36);
    let (session, driver) = Session::create(Role::Desktop, size).unwrap();
    let sender = &driver.shared.grid;
    let mut peak = 0;
    let mut duration = Duration::ZERO;
    let mut input = Vec::with_capacity(BATCH * 80);
    let mut seed = 0;
    for base in (0..ROWS).step_by(BATCH) {
        input.clear();
        for line in base..base + BATCH {
            write!(&mut input, "{line:08}{}\r\n", "0123456789".repeat(7)).unwrap();
        }
        assert_eq!(input.len(), BATCH * 80);
        let start = Instant::now();
        let mut pending = input.as_slice();
        while !pending.is_empty() {
            let chunk = [1, 31, 255, 1021, 16383, 283, 4095][seed % 7];
            let (bytes, rest) = pending.split_at(pending.len().min(chunk));
            sender.send_blocking(Grid::Data(bytes.to_owned())).unwrap();
            peak = peak.max(sender.len());
            seed += 1;
            pending = rest;
        }
        let (ack, barrier) = tokio::sync::oneshot::channel();
        sender
            .send_blocking(Grid::Resize {
                size,
                conpty: false,
                done: ack,
            })
            .unwrap();
        barrier.blocking_recv().unwrap();
        duration += start.elapsed();
        assert!(sender.is_empty());
        let mut screen = driver.shared.screen.lock().unwrap();
        screen.select_all();
        let frame = screen.frame();
        assert_eq!(frame.history, (base + BATCH + 1 - size.rows).min(8000));
        let contents = frame.selection.unwrap();
        let mut rows = contents.trim_end_matches('\n').lines().rev();
        for expected in input.as_chunks::<80>().0.iter().rev() {
            assert_eq!(rows.next().unwrap().as_bytes(), &expected[..78]);
        }
        screen.deselect();
        screen.scroll(1500);
        assert_eq!(screen.frame().offset, 1500);
        screen.live();
    }
    assert!(peak <= QUEUE_DEPTH);
    assert_eq!(session.try_frame().unwrap().offset, 0);
    println!(
        "{} bytes · 0..{} · {} chunks · peak {peak}/{QUEUE_DEPTH} · drained {} · queue + parse {} ms",
        ROWS * 80,
        ROWS - 1,
        seed,
        sender.len(),
        duration.as_millis()
    );
}
