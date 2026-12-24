//! PTY smoke tests: spawn a short-lived command, read its output through the
//! reader thread, and exercise resize. Unix uses the openpty path; Windows uses
//! the ConPTY path in `pty.rs`.

use std::time::{Duration, Instant};

#[cfg(any(unix, windows))]
fn wait_for(session: &rustty_rune::pty::PtySession, needle: &[u8]) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut got = Vec::new();
    while Instant::now() < deadline && !got.windows(needle.len()).any(|w| w == needle) {
        got.extend_from_slice(&session.drain());
        std::thread::sleep(Duration::from_millis(20));
    }
    got
}

#[cfg(unix)]
#[test]
fn pty_command_output_arrives_and_resize_succeeds() {
    let session = rustty_rune::pty::PtySession::spawn_command(
        "sh",
        &["-c", "printf 'ready-pty'"],
        24,
        80,
        None,
    )
    .expect("spawn sh in pty");
    session.resize(30, 100);
    let got = wait_for(&session, b"ready-pty");
    let text = String::from_utf8_lossy(&got);
    assert!(text.contains("ready-pty"), "expected output, got: {text:?}");
}

#[cfg(windows)]
#[test]
fn conpty_command_output_arrives_and_resize_succeeds() {
    let session = rustty_rune::pty::PtySession::spawn_command(
        "cmd.exe",
        &["/C", "echo ready-pty"],
        24,
        80,
        None,
    )
    .expect("spawn cmd.exe in ConPTY");
    session.resize(30, 100);
    let got = wait_for(&session, b"ready-pty");
    let text = String::from_utf8_lossy(&got);
    assert!(text.contains("ready-pty"), "expected output, got: {text:?}");
}
