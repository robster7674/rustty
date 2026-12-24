//! Unix PTY smoke test: spawn a short-lived command, read its output through
//! the reader thread, and exercise resize.

#![cfg(unix)]

use std::time::{Duration, Instant};

use rustty_rune::pty::PtySession;

#[test]
fn pty_command_output_arrives_and_resize_succeeds() {
    let session = PtySession::spawn_command("sh", &["-c", "printf 'ready-pty'"], 24, 80, None)
        .expect("spawn sh in pty");
    session.resize(30, 100);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut got = Vec::new();
    while Instant::now() < deadline && !got.windows(9).any(|w| w == b"ready-pty") {
        got.extend_from_slice(&session.drain());
        std::thread::sleep(Duration::from_millis(20));
    }
    let text = String::from_utf8_lossy(&got);
    assert!(text.contains("ready-pty"), "expected output, got: {text:?}");
}
