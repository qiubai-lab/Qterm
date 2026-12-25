//! CPU-only comparison with scripts/terminal-oracle.mjs --bench.
use qterm_terminal::{Role, Screen, Size};
use std::time::Instant;

fn main() {
    let data = format!("{}\r\n", "x".repeat(78)).repeat(1024);
    let mut samples = Vec::new();
    for pass in 0..6 {
        let mut screen = Screen::new(Role::Desktop, Size::new(120, 36));
        let start = Instant::now();
        for _ in 0..1280 {
            assert!(screen.write(data.as_bytes()).is_empty());
        }
        let elapsed = start.elapsed().as_millis();
        let frame = screen.frame();
        assert_eq!(frame.history, 8000);
        assert_eq!(frame.text(34).trim_end(), "x".repeat(78));
        assert_eq!(frame.cursor.unwrap().0.row, 35);
        if pass != 0 {
            samples.push(elapsed);
        }
    }
    println!("100 MiB, qterm-terminal, elapsed ms {samples:?}");
}
