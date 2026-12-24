# Rustty on Rune — Migration Plan

Companion plan to [PRD.md](PRD.md). Branch: `rune-ui`. Rune pin: `e03219e4bda8c263abf7883cf95a2f6a43a24687` (`anomalyco/rune`).

Phase 1 demo snapshot: [phase1-demo.png](phase1-demo.png) (generated with `cargo run -p rustty-rune -- --scene demo --snap ... --tree ...`).

## Objective

Replace Rustty's per-platform native UI bindings (macOS SwiftUI app over the C ABI and the Linux/FreeBSD GTK4/libadwaita backend) with one cross-platform Rust UI built on Rune, while keeping `rustty-vt`, config, input and termio parity untouched.


## Execution status (2026-12-24)

| Phase | State | Notes |
| --- | --- | --- |
| 0 Foundation | Complete | Fork, clone, branch `rune-ui`, Rune pin, PRD + plan. |
| 1 Vertical slice | Complete | `rustty-rune`: `rustty-vt` render-state adapter, Unix PTY, key encoder, tabs, demo scene, headless PNG/tree, tests. |
| 2 Desktop chrome parity | Implemented core subset | Split panes, command palette, settings (font size, shell), in-window quick terminal, scrollback, selectable/copy/paste text, dynamic pane/PTY resize, accessibility roles/labels, native File/View/Help menus via Rune `MenuItem`, `rustty-config` loading for `font-size`, `command`, `background`, `foreground`, `cursor-color` and `scrollback-limit-bytes`, and scenes `split`/`palette`/`settings`/`quick`. Tray/notifications/global shortcuts and remaining config fields (palette overrides, keybindings, theme files, opacity/blur) are still open. |
| 3 Linux/FreeBSD cutover | Complete | `Runtime::Rune` is `default_for` on Linux/FreeBSD/Windows/macOS; `rustty` defaults to `rune` + `simd` and dispatches to `rustty_rune::run`. The GTK backend (`crates/rustty-apprt/src/gtk*`), its tests, features, gtk-rs/wayland/x11 deps, CLI GTK IPC branches and `Runtime::Gtk` variant were deleted. CI macos-app job now builds/tests `rustty-rune`. Old release packaging referencing the removed macOS scripts is still to be updated. |
| 4 macOS cutover | Backend removed; Rust/Rune shims added | SwiftUI app deleted. Added `platform.rs` with Carbon secure-input FFI, `on_open_url` automation scheme (`rustty://...`) for Shortcuts/App Intents/AppleScript `open location`, `on_open_files` Finder/Services opening, `on_reopen`, focus-driven secure input and File → Open Clipboard in New Tab. Full Cocoa sdef/NSScriptCommand handlers and native AppIntents registration remain open; see `docs/rune-ui/MACOS_SHIMS.md`. |
| 5 Windows | Complete (verified on GCP Windows VM) | Rune windowing is cross-platform and runtime default is Rune; Windows PTY uses ConPTY through target-gated `portable-pty` (`cfg(windows)`), with ConPTY DSR (`CSI 6n`) auto-reply. Verified on `dt-e2e-worker-win-euw4-1` (project `project-8b2d4704-2d55-4abc-910`, Windows Server 2025) with Rust 1.99.1 `x86_64-pc-windows-gnu`, MSYS2 ucrt64 binutils/gcc/clang-libs, `LIBCLANG_PATH=C:\msys64\ucrt64\bin`, and `BINDGEN_EXTRA_CLANG_ARGS="--target=x86_64-w64-windows-gnu -IC:/msys64/ucrt64/lib/clang/23/include -IC:/msys64/ucrt64/include -DWUFFS_CONFIG__AVOID_CPU_ARCH=1"`: 20 unit tests + ConPTY round-trip/resize test passed. |
| 6 Hardening/cleanup | In progress | Headless scenes and tests exist; terminal grid performance work, removal of dead native bindings and full CI matrix remain open. |

Screenshots: `phase1-demo.png`, `phase2-overview.png`.

## Guiding decisions

1. **`rustty-rune` is additive and outside the Ghostty parity contract.** It is a new workspace member; existing parity gates and crates are not weakened.
2. **`rustty-vt` remains the terminal source of truth.** Rune renders `RenderState` rows/cells/styles/cursor; all escape parsing and terminal semantics stay in `rustty-vt`.
3. **Phase 1 renders cells with Rune elements**, which is simple and verifiable headlessly. Phase 2 benchmarks and, if needed, moves glyph grids to a dedicated Rune paint/compositor path.
4. **Platform integration stays narrow.** AppleScript/App Intents/secure input/systemd/portal stay behind small adapters; no UI framework duplication.
5. **Headless first.** Every screen is checked with `--snap` PNGs, `--tree` dumps and unit tests.

## Phases

### Phase 0 — Foundation (complete)

- Fork `AirelyDev/rustty` to `robster7674/rustty`, clone locally.
- Branch `rune-ui`.
- Write PRD (artifact + `docs/rune-ui/PRD.md`) and this plan.
- Pin Rune dependency in the workspace (`anomalyco/rune` rev `e03219e4bda8c263abf7883cf95a2f6a43a24687`) and bump `rust-toolchain.toml` to 1.99.1 (Rune's manifests reject 1.93's resolver) plus `libc` 0.2.192 in `Cargo.lock`.

### Phase 1 — Vertical slice (this change)

Deliver `crates/rustty-rune`:

- Workspace member with binary `rustty-rune` depending on pinned `rune`, `rustty-vt`, `rustty-os`, `libc`.
- Terminal model: `Terminal` + `RenderState` + viewport snapshot extraction to plain row/cell/color/style/cursor structs.
- PTY session on Unix: `rustty-os::pty::Pty` open/fork/exec, reader thread to the Rune waker, non-blocking buffered writes, `TIOCSWINSZ` resize, child reap on drop.
- Rune UI shell: window, tab strip with new/switch/close, focused terminal surface, cursor overlay, status/footer, keyboard handling (printable text, Enter, Backspace, Tab, Escape, arrows, Ctrl-C, Ctrl-D, Ctrl-L).
- Demo scene (`--scene demo`) seeded through ANSI bytes with colours, bold/italic/underline, wide text and a cursor, so snapshots work without a shell.
- Tests: render-state extraction, key encoding, PTY echo/resize (Unix), headless demo render.
- Docs: README section for running the Rune shell and producing snapshots.

Exit criteria: `cargo test -p rustty-rune` passes; `cargo run -p rustty-rune -- --scene demo --snap ... --tree ...` produces a readable terminal screenshot and tree; interactive mode starts a shell tab and accepts keyboard input.

### Phase 2 — Desktop chrome parity

- Panes/splits: binary split tree, focus next/previous, resize, pane close.
- Actions: port the subset of `rustty-apprt-api` actions used by desktop chrome; command palette; quick terminal; about/update/config errors; clipboard confirmation.
- Settings UI backed by `rustty-config`; theme picker; font size; keybind capture.
- Menus, keymap and shortcut labels via Rune native menus; system tray and notifications.
- Clipboard, drag/drop, IME composition, mouse reporting and selection on the terminal surface.
- Accessibility tree/labels for terminal + chrome.
- Integration: add `Runtime::Rune` to `rustty-build-config`, feature-gate it in the `rustty` binary on Linux/FreeBSD, keep GTK fallback.

### Phase 3 — Linux/FreeBSD cutover

- Make `Runtime::Rune` the default on Linux/FreeBSD.
- Remove the `gtk` feature wiring from default builds and the `rustty-apprt` GTK module/deps after packaging is updated.
- Update Flatpak/Snap/Nix/FreeBSD packaging and CI.

### Phase 4 — macOS cutover

- Build the Rune app bundle and Xcode integration; Metal/WKWebView-free path via Rune's Metal backend.
- Port platform adapters: AppleScript, App Intents, Services, secure input, QuickTerminal (Rune overlay/panel), menu bar.
- Retire `macos/Sources` SwiftUI code and `rustty-apprt-c` UI-only glue; keep librustty C ABI.

### Phase 5 — Windows

- Wire ConPTY from `rustty-termio`/`rustty-os` Windows arms into the terminal session.
- Win32 integration through Rune; packaging/installer.
- Default runtime on Windows.

### Phase 6 — Hardening and cleanup

- Terminal grid performance: benchmark element rendering vs custom Rune composite/glyph grid; adopt the winner.
- Remove dead native UI bindings and dependencies; update docs and port rules (UI no longer parity-gated).
- Full CI matrix: Linux, macOS, Windows builds + headless snapshots.

## Verification matrix

| Check | Command |
| --- | --- |
| Rune crate unit tests | `cargo test -p rustty-rune` |
| Demo snapshot | `cargo run -p rustty-rune -- --scene demo --snap /tmp/rustty-rune.png --tree /tmp/rustty-rune.json` |
| Workspace untouched | `cargo test -p rustty-vt <filter>` for touched parity crates (none expected) |
| Format/lint | `cargo fmt --check`, targeted clippy |

## Out of scope for Phase 1

- Splits, settings UI, command palette, quick terminal, native menus/tray, IME, accessibility, Windows ConPTY, removal of GTK/SwiftUI.
