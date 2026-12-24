//! Translate Rune key events into terminal input bytes.
//!
//! Key encoding goes through `rustty-vt`'s key encoder so terminal modes
//! (application cursor keys, kitty keyboard protocol, modifyOtherKeys) match
//! the parity engine.

use rune::{Key, Mods};
use rustty_vt::input::key::{Action, Key as VtKey, KeyEvent as VtKeyEvent};
use rustty_vt::input::key_encode::{self, Options as EncodeOptions};
use rustty_vt::input::key_mods::Mods as VtMods;
use rustty_vt::modes::Mode;

/// Encode one Rune key press using the terminal's current modes.
pub fn encode_key(key: &Key, mods: Mods, terminal: &rustty_vt::terminal::Terminal) -> Vec<u8> {
    let mut opts = EncodeOptions::from_terminal(terminal);
    opts.macos_option_as_alt = key_encode::Options::default().macos_option_as_alt;
    let _ = Mode::CursorKeys;

    let vt_mods = VtMods {
        shift: mods.shift,
        ctrl: mods.ctrl,
        alt: mods.alt,
        super_: mods.logo,
        ..VtMods::default()
    };

    let mut event = VtKeyEvent {
        action: Action::Press,
        key: VtKey::Unidentified,
        mods: vt_mods,
        consumed_mods: VtMods::default(),
        composing: false,
        utf8: Vec::new(),
        unshifted_codepoint: 0,
    };

    match key {
        Key::Text(text) => {
            event.utf8 = text.as_bytes().to_vec();
            event.unshifted_codepoint = text.chars().next().map(|c| c as u32).unwrap_or(0);
            if text.chars().count() == 1 {
                if let Some(c) = text.chars().next() {
                    event.key = ascii_vt_key(c);
                }
            }
        }
        Key::Enter => event.key = VtKey::Enter,
        Key::Backspace => event.key = VtKey::Backspace,
        Key::Tab => event.key = VtKey::Tab,
        Key::Escape => event.key = VtKey::Escape,
        Key::Left => event.key = VtKey::ArrowLeft,
        Key::Right => event.key = VtKey::ArrowRight,
        Key::Up => event.key = VtKey::ArrowUp,
        Key::Down => event.key = VtKey::ArrowDown,
        Key::Home => event.key = VtKey::Home,
        Key::End => event.key = VtKey::End,
        Key::PageUp => event.key = VtKey::PageUp,
        Key::PageDown => event.key = VtKey::PageDown,
        Key::Delete => event.key = VtKey::Delete,
        Key::Insert => event.key = VtKey::Insert,
        Key::Function(n) => event.key = function_key(*n),
        Key::Command(c) => {
            // Primary-modifier chords that reach the terminal (Ctrl+letter on
            // Linux/Windows) become C0 control bytes.
            if mods.ctrl && !mods.alt && c.is_ascii() {
                let lower = c.to_ascii_lowercase();
                let byte = if lower == ' ' {
                    0
                } else if lower.is_ascii_lowercase() {
                    (lower as u8) & 0x1f
                } else if lower == '[' {
                    0x1b
                } else if lower == '\\' {
                    0x1c
                } else if lower == ']' {
                    0x1d
                } else if lower == '^' {
                    0x1e
                } else if lower == '_' {
                    0x1f
                } else {
                    0
                };
                if byte != 0 {
                    return vec![byte];
                }
            }
            if let Some(ch) = c.to_lowercase().next() {
                event.utf8 = ch.to_string().into_bytes();
            }
        }
        _ => {
            // Other keys do not produce terminal input in the vertical slice.
            return Vec::new();
        }
    }

    let mut out = Vec::new();
    let _ = key_encode::encode(&mut out, &event, opts);
    out
}

fn ascii_vt_key(c: char) -> VtKey {
    match c {
        ' ' => VtKey::Space,
        'a' | 'A' => VtKey::KeyA,
        'b' | 'B' => VtKey::KeyB,
        'c' | 'C' => VtKey::KeyC,
        'd' | 'D' => VtKey::KeyD,
        'e' | 'E' => VtKey::KeyE,
        'f' | 'F' => VtKey::KeyF,
        'g' | 'G' => VtKey::KeyG,
        'h' | 'H' => VtKey::KeyH,
        'i' | 'I' => VtKey::KeyI,
        'j' | 'J' => VtKey::KeyJ,
        'k' | 'K' => VtKey::KeyK,
        'l' | 'L' => VtKey::KeyL,
        'm' | 'M' => VtKey::KeyM,
        'n' | 'N' => VtKey::KeyN,
        'o' | 'O' => VtKey::KeyO,
        'p' | 'P' => VtKey::KeyP,
        'q' | 'Q' => VtKey::KeyQ,
        'r' | 'R' => VtKey::KeyR,
        's' | 'S' => VtKey::KeyS,
        't' | 'T' => VtKey::KeyT,
        'u' | 'U' => VtKey::KeyU,
        'v' | 'V' => VtKey::KeyV,
        'w' | 'W' => VtKey::KeyW,
        'x' | 'X' => VtKey::KeyX,
        'y' | 'Y' => VtKey::KeyY,
        'z' | 'Z' => VtKey::KeyZ,
        '0' => VtKey::Digit0,
        '1' => VtKey::Digit1,
        '2' => VtKey::Digit2,
        '3' => VtKey::Digit3,
        '4' => VtKey::Digit4,
        '5' => VtKey::Digit5,
        '6' => VtKey::Digit6,
        '7' => VtKey::Digit7,
        '8' => VtKey::Digit8,
        '9' => VtKey::Digit9,
        ',' => VtKey::Comma,
        '.' => VtKey::Period,
        '/' => VtKey::Slash,
        ';' => VtKey::Semicolon,
        '\'' => VtKey::Quote,
        '-' => VtKey::Minus,
        '=' => VtKey::Equal,
        '[' => VtKey::BracketLeft,
        ']' => VtKey::BracketRight,
        '\\' => VtKey::Backslash,
        '`' => VtKey::Backquote,
        _ => VtKey::Unidentified,
    }
}

fn function_key(n: u8) -> VtKey {
    match n {
        1 => VtKey::F1,
        2 => VtKey::F2,
        3 => VtKey::F3,
        4 => VtKey::F4,
        5 => VtKey::F5,
        6 => VtKey::F6,
        7 => VtKey::F7,
        8 => VtKey::F8,
        9 => VtKey::F9,
        10 => VtKey::F10,
        11 => VtKey::F11,
        12 => VtKey::F12,
        _ => VtKey::Unidentified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustty_vt::alloc::Global;
    use rustty_vt::terminal::{Colors, Options, Terminal};

    fn terminal() -> Terminal {
        Terminal::init(
            Global,
            Options {
                cols: 80,
                rows: 24,
                max_scrollback_bytes: Some(1024),
                max_scrollback_lines: None,
                colors: Colors::default(),
                default_modes: rustty_vt::modes::ModePacked::default(),
                default_cursor_style: rustty_vt::screen::CursorStyle::Block,
                default_cursor_blink: Some(false),
                default_xt_checksum: Default::default(),
                kitty_image_storage_limit: 0,
                kitty_image_loading_limits: rustty_vt::kitty::graphics_image::Limits::DIRECT,
            },
        )
        .unwrap()
    }

    #[test]
    fn plain_text_and_control_keys_encode() {
        let t = terminal();
        let m = Mods::NONE;
        assert_eq!(encode_key(&Key::Text("a".into()), m, &t), b"a");
        assert_eq!(encode_key(&Key::Enter, m, &t), b"\r");
        assert_eq!(encode_key(&Key::Backspace, m, &t), b"\x7f");
        assert_eq!(encode_key(&Key::Escape, m, &t), b"\x1b");
        assert_eq!(encode_key(&Key::Up, m, &t), b"\x1b[A");
    }

    #[test]
    fn ctrl_c_on_primary_modifier_emits_etx() {
        let t = terminal();
        let mods = Mods {
            ctrl: true,
            cmd: true,
            ..Mods::NONE
        };
        assert_eq!(encode_key(&Key::Command('c'), mods, &t), vec![0x03]);
    }

    #[test]
    fn arrow_application_mode_changes_sequence() {
        let mut t = terminal();
        {
            let mut s = t.vt_stream();
            s.next_slice(b"\x1b[?1h");
        }
        let out = encode_key(&Key::Up, Mods::NONE, &t);
        assert_eq!(out, b"\x1bOA");
    }
}
