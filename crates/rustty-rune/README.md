# rustty-rune

Cross-platform UI shell for Rustty built on [Rune](https://github.com/anomalyco/rune), replacing the per-platform native UI bindings (macOS SwiftUI app and the Linux/FreeBSD GTK backend) with one Rust UI.

This is the Phase 1 vertical slice described in [`docs/rune-ui/PRD.md`](../../docs/rune-ui/PRD.md) and [`docs/rune-ui/PLAN.md`](../../docs/rune-ui/PLAN.md).

## What is here

- `src/terminal.rs` — `rustty-vt` `Terminal` + `RenderState` adapter; converts viewport rows/cells/styles/cursor into plain snapshots for Rune.
- `src/pty.rs` — Unix PTY session: `rustty-os::pty` open/fork/exec of `$SHELL`, reader thread feeding Rune's `Waker`, buffered input writes, `TIOCSWINSZ` resize. (Windows ConPTY is Phase 5.)
- `src/keys.rs` — Rune `KeyEvent` → `rustty-vt` key encoder, respecting terminal modes (application cursor keys, kitty keyboard protocol, etc.).
- `src/lib.rs` — Rune `AppSpec`, tab strip, terminal surface, cursor overlay, status bar, `demo` scene, tests.

## Run

The fork's `rust-toolchain.toml` is pinned to Rust 1.99.1 because Rune's manifests require that toolchain's resolver.

```sh
# interactive shell tab (Unix)
cargo run -p rustty-rune

# deterministic headless demo + snapshot + element tree
cargo run -p rustty-rune -- --scene demo --snap /tmp/rustty-rune.png --tree /tmp/rustty-rune.json
```

In the app: `Ctrl+Shift+T` opens a tab, `Ctrl+Shift+W` closes the active tab, clicking tabs switches them. Keyboard input is forwarded to the active tab's shell through `rustty-vt`'s key encoder.

## Tests

```sh
cargo test -p rustty-rune
```
