# rustty-rune

Cross-platform UI shell for Rustty built on [Rune](https://github.com/anomalyco/rune), replacing the per-platform native UI bindings with one Rust UI.

See [`docs/rune-ui/PRD.md`](../../docs/rune-ui/PRD.md) and [`docs/rune-ui/PLAN.md`](../../docs/rune-ui/PLAN.md).

## What is here

- `src/state.rs` — app state: tabs, split-pane layout tree, per-pane PTY sessions, command palette, settings, quick terminal, actions and the deterministic demo state.
- `src/view.rs` — Rune view: tab strip, split panes, terminal surface from `rustty-vt` `RenderState`, cursor overlay, command palette, settings, about and quick-terminal overlays, plus named scenes (`demo`, `split`, `palette`, `settings`, `quick`).
- `src/terminal.rs` — `rustty-vt` `Terminal` + `RenderState` adapter: rows, styled runs, palette/RGB colours, bold/italic/underline/inverse/faint, wide characters, cursor, scrollback.
- `src/pty.rs` — PTY session: Unix uses `rustty-os::pty` (open/fork/exec `$SHELL`, reader thread with Rune `Waker`, buffered input, `TIOCSWINSZ` resize); non-Unix is stubbed pending ConPTY.
- `src/keys.rs` — Rune `KeyEvent` → `rustty-vt` key encoder, respecting terminal modes (application cursor keys, kitty keyboard protocol, etc.).
- `src/lib.rs` — Rune `AppSpec`, keybindings, polling, scenes and tests.

## Current features

- Tabs: new, switch, close, per-tab title.
- Split panes: split right/down, focus next/previous, close; panes resize to their drawn rect and resize the PTY.
- Command palette (`Ctrl+Shift+P`): fuzzy substring search over actions, arrow-key navigation, Return to run.
- Settings (`Ctrl+Shift+,`): font size with live reflow, default shell for new tabs.
- Quick terminal (`Ctrl+Shift+` backtick): in-window terminal drawer with its own PTY.
- Terminal: scrollback via wheel and `Shift+PageUp/PageDown`; selectable/copyable text (Rune selection group); paste via root paste handler; ANSI colours, bold/italic/underline/inverse/faint, wide characters, cursor.
- Native desktop menus (File / View / Help) via Rune `MenuItem` in interactive runs.
- macOS shims: Carbon secure-input toggle driven by password-input/focus, `rustty://` automation URLs for Shortcuts/App Intents/AppleScript, Finder open-files, reopen, and clipboard Services action. See `docs/rune-ui/MACOS_SHIMS.md`.
- Config integration: reads the existing rustty/Ghostty config files through `rustty-config` for `font-size`, `command` (shell for new tabs), background/foreground/cursor colours and `scrollback-limit-bytes`.
- Windows ConPTY PTY path verified on Windows Server 2025 (Rust 1.99.1 GNU + MSYS2); answers the ConPTY `CSI 6n` startup query automatically.
- Accessibility: roles/labels on tabs, toolbar buttons, panes, dialogs and selectable terminal rows.
- Dynamic pane sizing via `on_drawn_layout_tx`; headless PNG snapshot and tree dump support from Rune.

## Run

The fork's `rust-toolchain.toml` is pinned to Rust 1.99.1 because Rune's manifests require that toolchain's resolver.

```sh
# interactive Rune app on Unix
cargo run -p rustty-rune

# deterministic headless scenes
cargo run -p rustty-rune -- --scene demo --snap /tmp/rustty-rune.png --tree /tmp/rustty-rune.json
cargo run -p rustty-rune -- --scene split --snap /tmp/split.png
cargo run -p rustty-rune -- --scene palette --snap /tmp/palette.png
cargo run -p rustty-rune -- --scene settings --snap /tmp/settings.png
cargo run -p rustty-rune -- --scene quick --snap /tmp/quick.png
```

The legacy `rustty` binary now selects `Runtime::Rune` by default on desktop targets and hands off to this crate when built with the default `rune` feature (`cargo run -p rustty`). The old GTK backend remains available as the opt-in `gtk` feature.

## Tests

```sh
cargo test -p rustty-rune
```

Snapshots: [phase1-demo.png](../../docs/rune-ui/phase1-demo.png), [phase2-overview.png](../../docs/rune-ui/phase2-overview.png).
