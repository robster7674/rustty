# Rustty on Rune: Cross-Platform UI PRD

Status: Draft — v1.3 · Phase 2 core chrome implemented, GTK and SwiftUI backends removed, Rune is the only desktop runtime on branch `rune-ui` · 2026-12-24 · Repository: robster7674/rustty (fork of AirelyDev/rustty) · Rune pin: e03219e4bda8c263abf7883cf95a2f6a43a24687 (anomalyco/rune)

## 1. Summary

Rustty is a full-fidelity Rust port of Ghostty. Its terminal engine (`rustty-vt`), renderer, configuration, input and termio layers are shared Rust crates, but each desktop UI is a separate native binding: the macOS app is Swift/SwiftUI (162 Swift files, ~33.6k lines) over the librustty C ABI, the Linux/FreeBSD app is a GTK4/libadwaita backend (67 Rust files, ~42.1k lines) in `rustty-apprt`, and there is no native Windows app runtime (`Runtime::default_for` returns `None` outside Linux/FreeBSD).

This PRD proposes making **Rune** (`github.com/anomalyco/rune`, pinned to the revision above) the single cross-platform UI layer for Rustty. Rune is a native GPU-rendered Rust UI framework with its own windowing, layout, text shaping/font discovery, animation, renderer, accessibility bridges, native menus/tray/shortcuts/clipboard and headless PNG/tree tooling, targeting macOS, Windows, Linux/FreeBSD, iOS, Android and the web.

Rustty keeps `rustty-vt` as the terminal source of truth and keeps its core/config/termio/input crates. A new `crates/rustty-rune` crate owns the Rune application shell. In the first phase it renders the terminal viewport from `rustty-vt` render-state data using Rune elements; later phases add Rune-based chrome parity and retire the GTK and SwiftUI bindings.

## 2. Problem

1. **Two UI codebases, two feature sets.** Window/tab/split handling, command palette, quick terminal, settings, menus, clipboard confirmation, IME, theming and accessibility are implemented independently in SwiftUI and GTK. Fixes and features drift between them.
2. **Platform coverage is uneven.** Linux/FreeBSD have GTK; macOS has a separate Swift app built through Xcode; Windows has no native Rustty application, only embeddable libraries. Any new desktop target requires porting a whole native UI again.
3. **Native bindings carry heavy build and maintenance costs.** GTK4/libadwaita/blueprint-compiler and the gresource pipeline, or Xcode/Swift tooling, are required for the app UI. Neither binding serves the other platform.
4. **The C ABI is an embedding seam, not a UI.** `rustty-apprt-c` is for embedders; it cannot serve as the cross-platform app chrome.
5. **The parity contract must stay intact.** Rustty's port rules (R1–R5) and CI gates govern the Ghostty-parity crates. The UI migration must be additive and must not weaken those gates.

## 3. Goals

- One Rust/Rune UI codebase for Rustty's desktop app chrome on macOS, Linux/FreeBSD and Windows (and, where practical later, web/mobile).
- Keep terminal semantics, VT parsing, config and termio parity in the existing Rust crates; Rune owns presentation and app runtime.
- Reach behavioural parity with the current macOS + GTK UI: windows, tabs, splits, quick terminal, command palette, settings, themes, dialogs, clipboard/IME, menus and keybindings, accessibility, and platform-specific features where available.
- Remove GTK and SwiftUI native binding dependencies from default desktop builds once cut over.
- Provide deterministic headless validation (PNG snapshots, element tree dumps, scripted input) for UI work and CI.
- Make Windows a first-class Rustty desktop target.

## 4. Non-goals

- Rewriting terminal emulation, VT parsing, font shaping internals, or changing Ghostty parity behaviour.
- Replacing the `librustty-vt` / `rustty-apprt-c` embedding APIs.
- Shipping browser or mobile Rustty apps in the first milestones (Rune keeps those paths open).
- Pixel-identical reproduction of the current SwiftUI/GTK visuals; behavioural parity is required and the visual language may be unified.
- Removing genuinely platform-specific integrations (AppleScript, App Intents, systemd, portals); these stay behind narrow platform adapters.

## 5. Users and use cases

- **Terminal users** on Linux, macOS and Windows who expect a fast, feature-rich terminal with tabs, splits, themes, quick terminal and configurable keybindings.
- **Contributors** who want to build UI features once, in Rust, instead of twice in Swift and GTK Rust.
- **CI and coding agents** that need to verify UI changes headlessly with snapshots, trees and scripted input.

## 6. Requirements

### Functional

- **FR-1 Window and tab management:** open/close/reorder/rename tabs, tab colors, close confirmation, multi-window support.
- **FR-2 Splits and panes:** vertical/horizontal splits, focus movement, resize, drag/drop of tabs/splits.
- **FR-3 Terminal surface:** render the `rustty-vt` viewport with default/palette/RGB colours, bold/italic/underline/inverse/faint, cursor (block/bar/underline, visible, blink), wide characters, scrollback, selection and copy; resize the PTY/grid; encode keyboard and mouse input through `rustty-vt` input; IME composition; focus reporting.
- **FR-4 Application chrome:** tab/title bars, command palette, quick terminal, settings UI, about/update, crash report and config-error diagnostics.
- **FR-5 Platform integration:** native menus and keybindings, tray, notifications, global shortcuts, secure input and AppleScript/App Intents on macOS; systemd/portal integration on Linux; ConPTY on Windows.
- **FR-6 Accessibility:** roles, labels, focus order and terminal text for assistive technologies.
- **FR-7 CLI compatibility:** existing `rustty` headless CLI actions and flags keep working; the Rune runtime is opt-in first, then default.
- **FR-8 Config and persistence:** read existing Rustty/Ghostty configuration; persist UI state without moving config semantics out of `rustty-config`.

### Non-functional

- Startup, input latency and rendering performance within the existing native UI budget; idle windows draw nothing and do no background rewrite churn.
- No file I/O in the frame loop; follow Rune's launch, memory and live-value rules.
- Default desktop builds have no GTK or SwiftUI native binding dependencies; platform-specific shims are isolated and optional.
- Headless snapshots and element trees are deterministic enough for CI.
- Linux, macOS and Windows build from the same UI crate; cross-platform compile checks are part of CI.
- No new secrets or credential handling; existing security boundaries (secure input, sandboxing) preserved.

## 7. Architecture

```text
rustty-vt (terminal state, render state)
   │
   ├── rustty-config / rustty-input / rustty-core (shared semantics)
   │
rustty-rune (Rune app: model, tabs/splits, actions, terminal view, chrome)
   │
Rune (layout, text, animation, GPU renderer, windowing, a11y, headless tooling)
   │
macOS (Metal/AppKit shims) · Linux/FreeBSD (Wayland/X11) · Windows (Win32) · WebGPU
```

- **`crates/rustty-rune`** is a new workspace member outside the parity contract. It owns the Rune `AppSpec`, application state (tabs, splits, actions, settings state), the terminal view widget, key/mouse translation and the Rune UI chrome.
- **Terminal data:** `rustty-vt::Terminal` + `RenderState` supply viewport rows, cells, styles, colours and cursor state. Phase 1 paints rows with Rune text/span elements and background/cursor nodes; Phase 2 adds a dedicated Rune paint/compositor or hosted-surface path for glyph-grid performance, chosen by benchmark.
- **PTY:** Unix uses `rustty-os::pty` with a minimal spawn/read/write/resize layer; Windows uses ConPTY through the existing termio/os Windows arm.
- **Input:** Rune key/pointer events are translated into `rustty-vt` key/mouse events and encoded by the existing VT input encoders; copy/paste uses Rune clipboard bridges.
- **Runtime wiring:** add `Runtime::Rune` to `rustty-build-config`, default on Linux/FreeBSD then Windows, and integrate with the `rustty` binary; the macOS app moves to a Rune-hosted window. Embedded C ABI surfaces remain unchanged.
- **Migration of existing actions:** the action set in `rustty-apprt-api` remains the command vocabulary; `rustty-rune` dispatches the initial subset natively and later reuses the core action handlers.

## 8. Current UI surface to replace

- **macOS SwiftUI app:** `macos/Sources` — 162 files, ~33.6k lines. Feature folders: Terminal, Splits, Command Palette, Global Keybinds, QuickTerminal, Settings, About, AppleScript, App Intents, Services, Update, Custom App Icon, ClipboardConfirmation, Secure Input.
- **Linux/FreeBSD GTK app:** `crates/rustty-apprt/src/gtk` — 67 Rust files, ~42.1k lines, with GObject classes for application/window/surface, blueprints/gresources, Wayland/X11 protocol backends, portals, gsettings, command palette, dialogs and render-surface dmabuf fallback.
- **Selection:** `crates/rustty-build-config/src/apprt.rs` defines `Runtime::{None, Gtk}` and defaults to `Gtk` only on Linux/FreeBSD. The `rustty` binary dispatches GTK in `crates/rustty/src/main_rustty.rs`.

## 9. Delivery plan

- **Phase 0 — Foundation (complete):** fork and clone; PRD and plan; branch `rune-ui`.
- **Phase 1 — Vertical slice (this change):** new `rustty-rune` crate; Rune window with terminal view driven by `rustty-vt`; PTY shell; keyboard input; tabs (new/switch/close); headless `demo` scene, PNG snapshot and element tree; unit tests; docs.
- **Phase 2 — Desktop chrome parity:** splits and resize, command palette, quick terminal, settings, dialogs, themes, native menus/keymap, clipboard/IME, accessibility, configuration wiring; add `Runtime::Rune` and wire the `rustty` binary on Linux/FreeBSD behind a feature.
- **Phase 3 — Linux/FreeBSD cutover:** make Rune the default runtime, retire the GTK backend and its gtk/libadwaita/blueprint deps, update packaging and perf.
- **Phase 4 — macOS cutover:** Rune app bundle/Xcode integration, Metal rendering, AppleScript/App Intents/secure-input platform shims; retire SwiftUI sources.
- **Phase 5 — Windows:** ConPTY, Win32 integration via Rune, packaging; default runtime on Windows.
- **Phase 6 — Hardening and cleanup:** optimize terminal grid rendering on Rune's GPU path, remove dead native bindings and dependencies, finish docs and CI matrix.

## 10. Success metrics

- Linux, macOS and Windows build the same `rustty-rune` UI crate.
- Feature parity checklist against the current macOS + GTK apps is complete.
- Startup, input latency and frame performance meet or beat the native baseline within agreed tolerances.
- Headless snapshots and element trees cover the key screens in CI.
- Native binding code and dependencies in default desktop builds drop to zero.

## 11. Risks and mitigations

- **Rune is pre-release and API-churn heavy.** Pin one `dev` revision across the workspace, isolate Rune usage in `rustty-rune`, and upgrade deliberately with a verification pass.
- **Element-based terminal grid may not hit performance targets.** Phase 1 proves correctness; Phase 2 introduces a dedicated Rune paint/compositor or hosted-surface glyph grid, gated by benchmarks.
- **Rune platform gaps** (secure input, AppleScript, niche IME/tray behaviour). Keep narrow platform adapters and contribute fixes upstream rather than blocking the migration.
- **Parity gates and port rules.** Keep the new crate additive and outside the parity contract; never weaken gates.
- **Build cost and toolchain.** Rune's manifests require the Rust 1.99.1 toolchain (its pinned channel), so the fork bumps `rust-toolchain.toml` from 1.93.1 to 1.99.1; rustty crates keep `rust-version = 1.93`. Rune's default feature set is large; use workspace pinning, CI caching, and evaluate lean feature sets before release.
- **Cross-platform PTY work.** Unix first; Windows ConPTY handled explicitly in Phase 5.

## 12. Open questions

- macOS packaging ownership (Xcode target versus cargo-based bundle), signing and entitlements.
- Whether the long-term terminal grid renderer stays in `rustty-renderer` presented through Rune, or moves fully into Rune's GPU renderer after benchmarking.
- Minimum Rune feature set for release builds.
- Visual language: unified Rune design across platforms versus platform-conventional styling.
- Timeline and scope for web/mobile Rustty.

## Implementation status

Branch `rune-ui` carries the Phase 2 core chrome in `crates/rustty-rune`: tabs, split panes with dynamic resize, command palette, settings (font size, shell), in-window quick terminal, scrollback, selectable/copied/pasted terminal text, accessibility labels and roles, native File/View/Help menus via Rune `MenuItem`, `rustty-config` loading for `font-size`, `command`, `background`, `foreground`, `cursor-color` and `scrollback-limit-bytes`, and headless scenes `demo`, `split`, `palette`, `settings`, `quick`. `Runtime::Rune` is added and set as `default_for` on Linux, FreeBSD, Windows and macOS; the `rustty` binary defaults to the `rune` feature and hands off to `rustty_rune::run`, with the legacy GTK backend opt-in. The GTK backend (crates/rustty-apprt/src/gtk*, GTK tests, gtk-rs/wayland/x11 deps, CLI GTK IPC branches and Runtime::Gtk) and the SwiftUI macOS app (macos/ sources, Xcode project and build scripts) have been removed. Windows ConPTY is wired through a target-gated portable-pty dependency but has not been compiled or tested on Windows here; macOS platform shims (AppleScript, App Intents, secure input), release packaging updates and remaining config fields remain open.
