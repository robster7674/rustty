# macOS platform shims

The SwiftUI app was removed; the platform-specific behaviours it carried are now narrow shims around the Rune UI.

## Secure keyboard input

`crates/rustty-rune/src/platform.rs` enables and disables macOS secure keyboard input through Carbon's `EnableSecureEventInput` / `DisableSecureEventInput` (framework-linked on `target_os = "macos"`, no-op elsewhere). `State::sync_secure_input` requests it only while the window is focused and the focused terminal's `RenderState` reports `cursor.password_input` (the same signal the old Swift `SecureInput` scoped to a surface). State is released on focus loss, when the password prompt ends, and in `State::drop`.

## AppleScript, App Intents and Shortcuts

Rune's desktop host delivers open-URL, open-file, reopen and focus hooks on every platform. `crates/rustty-rune/src/lib.rs` wires them to `State`:

- `rustty://new-tab` (also `new-window`) opens a tab.
- `rustty://split-right`, `rustty://split-down`, `rustty://split?dir=down` split the focused pane.
- `rustty://close-pane`, `rustty://next-pane`, `rustty://prev-pane` manage panes.
- `rustty://command-palette`, `rustty://settings`, `rustty://about`, `rustty://quick-terminal` open overlays.
- `rustty://input-text?text=hello%20world` sends text to the focused terminal (AppleScript `input text` equivalent).
- `rustty://perform-action?id=font.bigger` runs a palette action by id or label.
- `rustty://open?path=/tmp` opens a directory/file parent in a new tab.
- `rustty://quit` quits the app.

These commands work from Shortcuts/App Intents ("Open URLs"), AppleScript `open location "rustty://..."` (or `do shell script "open -a Rustty rustty://..."`), and the CLI. Full Cocoa `NSScriptCommand`/`sdef` dictionary handlers and native AppIntents entity registration are not reimplemented; the URL bridge is the stable automation contract for the Rune app.

## Services and Finder opens

- Rune's `on_open_files` hook turns Finder "Open With"/Dock file drops into new tabs at the file's parent directory (matching the old `ServiceProvider` behaviour of truncating files to directories).
- File → "Open Clipboard in New Tab" reads clipboard file URLs or plain-text paths via `Tx::read_clipboard` and opens tabs at those directories (the NSServices `openTab` equivalent).
- `on_reopen` opens a new tab when the Dock icon/Spotlight reopens a running app.

## Not yet ported

- Cocoa scripting dictionary (`Rustty.sdef`) and `NSScriptCommand` handler registration.
- Native AppIntents entity/command registration (requires a Swift extension target; Shortcuts can use the URL commands above).
- Custom app icon/Dock tile plugin and Sparkle update UI.
