//! Rustty on Rune — a cross-platform Rune UI shell over `rustty-vt`.
//!
//! This crate is additive and outside the Ghostty parity contract. It owns
//! application state (tabs, split panes, PTYs), the Rune view, key binding and
//! the deterministic scenes used for headless verification.

pub mod keys;
pub mod platform;
pub mod pty;
pub mod state;
pub mod terminal;
pub mod view;

use rune::{AppSpec, Cx, El, Key, KeyEvent, Tx, Waker};

use crate::state::{SplitDir, State};

fn shortcut_char(event: &KeyEvent) -> Option<char> {
    if !(event.mods.cmd && event.mods.shift) {
        return None;
    }
    match &event.key {
        Key::Command(c) => Some(c.to_ascii_lowercase()),
        Key::Text(t) => {
            let mut chars = t.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            Some(c.to_ascii_lowercase())
        }
        _ => None,
    }
}

fn on_open_url_hook(s: &mut State, url: &str, tx: &mut Tx) {
    s.handle_open_url(url, tx);
}

fn on_open_files_hook(s: &mut State, paths: &[std::path::PathBuf], _tx: &mut Tx) {
    s.open_paths(paths);
}

fn on_reopen_hook(s: &mut State, _has_visible_windows: bool, _tx: &mut Tx) -> bool {
    s.new_tab();
    true
}

fn on_focus_hook(s: &mut State, focused: bool, _tx: &mut Tx) {
    s.app_focused = focused;
    s.sync_secure_input();
}

fn setup(s: &mut State, waker: Waker) {
    s.waker = Some(waker);
    s.start_shells();
}

fn poll(s: &mut State, _now: f64, _tx: &mut Tx) -> bool {
    s.poll()
}

fn on_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    // Overlay dismissal first: Escape closes the active dialog.
    if matches!(&event.key, Key::Escape) && !event.mods.cmd {
        if s.palette.is_some() {
            s.palette = None;
            return true;
        }
        if s.settings_open {
            s.settings_open = false;
            return true;
        }
        if s.about_open {
            s.about_open = false;
            return true;
        }
    }

    if let Some(ch) = shortcut_char(event) {
        match ch {
            'p' => {
                if s.palette.is_some() {
                    s.palette = None;
                } else {
                    s.open_palette();
                }
                return true;
            }
            't' => {
                s.apply_action(state::ActionKind::NewTab, tx);
                return true;
            }
            'w' => {
                s.apply_action(state::ActionKind::ClosePane, tx);
                return true;
            }
            'd' => {
                s.split_focused(SplitDir::Horizontal);
                return true;
            }
            'e' => {
                s.split_focused(SplitDir::Vertical);
                return true;
            }
            ',' => {
                s.toggle_settings();
                return true;
            }
            '`' => {
                s.toggle_quick();
                return true;
            }
            ']' => {
                s.next_pane(1);
                return true;
            }
            '[' => {
                s.next_pane(-1);
                return true;
            }
            _ => {}
        }
    }

    // While a modal dialog is open, keys outside its controls do not reach the
    // terminal.
    if s.palette.is_some() || s.settings_open || s.about_open {
        return false;
    }

    // Shift+PageUp / PageDown scroll the terminal viewport through scrollback.
    if event.mods.shift && !event.mods.cmd {
        match &event.key {
            Key::PageUp => {
                s.scroll_focused(
                    -(s.active_tab()
                        .map(|t| t.focused_pane().map(|p| p.view.size().1).unwrap_or(24))
                        .unwrap_or(24) as isize
                        - 1)
                    .max(1),
                );
                return true;
            }
            Key::PageDown => {
                s.scroll_focused(
                    (s.active_tab()
                        .map(|t| t.focused_pane().map(|p| p.view.size().1).unwrap_or(24))
                        .unwrap_or(24) as isize
                        - 1)
                    .max(1),
                );
                return true;
            }
            _ => {}
        }
    }

    // Pure Cmd chords on macOS are application shortcuts, not terminal input.
    if let Key::Command(_) = &event.key {
        if event.mods.cmd && !event.mods.ctrl && !event.mods.alt {
            return true;
        }
    }

    if s.quick.is_some() && matches!(&event.key, Key::Escape) {
        s.close_quick();
        return true;
    }

    let Some(tab) = s.active_tab() else {
        return false;
    };
    let terminal = if let Some(quick) = &s.quick {
        quick.pane.view.terminal()
    } else if let Some(pane) = tab.focused_pane() {
        pane.view.terminal()
    } else {
        return false;
    };
    let bytes = keys::encode_key(&event.key, event.mods, terminal);
    if bytes.is_empty() {
        return false;
    }
    s.write_focused(&bytes);
    true
}

fn scene_demo(s: &mut State) {
    view::seed_demo(s);
}

fn scene_split(s: &mut State) {
    view::scene_split(s);
}

fn scene_palette(s: &mut State) {
    view::scene_palette(s);
}

fn scene_settings(s: &mut State) {
    view::scene_settings(s);
}

fn scene_quick(s: &mut State) {
    view::scene_quick(s);
}

fn headless_invocation() -> bool {
    std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--snap"
                | "--tree"
                | "--trace"
                | "--frames"
                | "--strip"
                | "--video"
                | "--html"
                | "--desktop"
                | "--script"
                | "--out"
        ) || a.starts_with("--snap=")
            || a.starts_with("--tree=")
    })
}

fn load_user_config() -> Option<rustty_config::Config> {
    let mut cfg = rustty_config::Config::default_config();
    let _ = cfg.load_default_files();
    let _ = cfg.load_recursive_files();
    cfg.finalize().ok()?;
    Some(cfg)
}

fn menu_items() -> Vec<rune::MenuItem<State>> {
    use rune::MenuItem;
    use state::ActionKind as A;

    let action = |title: &str, id: &str, menu: &str, kind: A| {
        MenuItem::with_action(title, move |s: &mut State, tx: &mut Tx| {
            s.apply_action(kind, tx);
        })
        .id(id)
        .menu(menu)
    };

    vec![
        action("New Tab", "tab.new", "File", A::NewTab),
        action("Close Pane or Tab", "pane.close", "File", A::ClosePane),
        MenuItem::<State>::separator().menu("File"),
        MenuItem::with_action("Command Palette", |s: &mut State, _tx: &mut Tx| {
            s.open_palette();
        })
        .id("palette.open")
        .menu("File"),
        MenuItem::with_action("Open Clipboard in New Tab", |s: &mut State, tx: &mut Tx| {
            s.open_clipboard_in_tab(tx);
        })
        .id("services.open-clipboard")
        .menu("File"),
        action("Settings", "settings.open", "File", A::ToggleSettings),
        MenuItem::<State>::separator().menu("File"),
        action("Quit Rustty", "app.quit", "File", A::Quit),
        action("Split Right", "pane.split-right", "View", A::SplitRight),
        action("Split Down", "pane.split-down", "View", A::SplitDown),
        action("Focus Next Pane", "pane.next", "View", A::NextPane),
        action("Focus Previous Pane", "pane.prev", "View", A::PrevPane),
        MenuItem::<State>::separator().menu("View"),
        action(
            "Toggle Quick Terminal",
            "quick.toggle",
            "View",
            A::ToggleQuickTerminal,
        ),
        MenuItem::<State>::separator().menu("View"),
        action("Increase Font Size", "font.bigger", "View", A::FontBigger),
        action("Decrease Font Size", "font.smaller", "View", A::FontSmaller),
        action("Reset Font Size", "font.reset", "View", A::FontReset),
        action("About Rustty on Rune", "about.show", "Help", A::About),
    ]
}

pub fn run() {
    let spawn_shell = !headless_invocation();
    let spec = AppSpec {
        scenes: &[
            ("demo", scene_demo),
            ("split", scene_split),
            ("palette", scene_palette),
            ("settings", scene_settings),
            ("quick", scene_quick),
        ],
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new(
            "Rustty on Rune",
            (960.0, 640.0),
            || State::new(false),
            view::view,
        )
    };
    let mut app = rune::App::new_with(spec, move || {
        let mut state = State::new(spawn_shell);
        if spawn_shell {
            if let Some(cfg) = load_user_config() {
                state.apply_config(&cfg);
            }
        }
        state
    });
    app = app
        .on_open_url(on_open_url_hook)
        .on_open_files(on_open_files_hook)
        .on_reopen(on_reopen_hook)
        .on_focus(on_focus_hook);
    if spawn_shell {
        app = app.app_menu_title("Rustty");
        for item in menu_items() {
            app = app.menu_item(item);
        }
    }
    app.run();
}

/// Build the deterministic demo state for tests.
pub fn demo_state() -> State {
    state::demo_state()
}

/// Expose the view for headless runtime tests.
pub fn view_fn(s: &State, cx: &mut Cx<State>) -> El {
    view::view(s, cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn demo_scene_has_expected_content() {
        let state = demo_state();
        let tab = state.active_tab().unwrap();
        let snap = tab.panes.values().next().unwrap().view.snapshot();
        assert_eq!(snap.rows_count, 24);
        assert_eq!(snap.cols_count, 80);
        assert!(snap.rows[0].text.starts_with("rustty on rune"));
        assert!(snap.rows.iter().any(|r| r.text.contains("Styles")));
        assert!(snap.cursor.visible);
    }

    #[test]
    fn headless_runtime_renders_tabs_and_terminal() {
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut rt = Runtime::new(demo_state(), view_fn, (960.0, 640.0), env);
        rt.frame(0.0);
        assert!(rt.find("app-root").is_some());
        assert!(rt.find("tab-0").is_some());
        assert!(rt.find("terminal-surface").is_some());
        assert!(rt.find("terminal-cursor").is_some());
    }

    #[test]
    fn split_scene_renders_two_panes() {
        let mut state = State::new(false);
        view::scene_split(&mut state);
        assert_eq!(state.active_tab().unwrap().panes.len(), 2);
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut rt = Runtime::new(state, view_fn, (960.0, 640.0), env);
        rt.frame(0.0);
        assert!(rt.find("pane-1").is_some());
        assert!(rt.find("pane-2").is_some());
    }

    #[test]
    fn palette_scene_renders_overlay() {
        let mut state = State::new(false);
        view::scene_palette(&mut state);
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut rt = Runtime::new(state, view_fn, (960.0, 640.0), env);
        rt.frame(0.0);
        assert!(rt.find("palette-panel").is_some());
        assert!(rt.find("palette-query").is_some());
    }

    #[test]
    fn settings_and_quick_scenes_render() {
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut state = State::new(false);
        view::scene_settings(&mut state);
        let mut rt = Runtime::new(state, view_fn, (960.0, 640.0), env);
        rt.frame(0.0);
        assert!(rt.find("settings-panel").is_some());
        assert!(rt.find("settings-shell").is_some());

        let mut state = State::new(false);
        view::scene_quick(&mut state);
        let mut rt = Runtime::new(state, view_fn, (960.0, 640.0), env);
        rt.frame(0.0);
        assert!(rt.find("quick-terminal").is_some());
    }

    #[test]
    fn shortcut_char_recognizes_shifted_primary_chords() {
        let mods = rune::Mods {
            cmd: true,
            shift: true,
            ..rune::Mods::NONE
        };
        let ev = KeyEvent {
            key: Key::Command('p'),
            mods,
        };
        assert_eq!(shortcut_char(&ev), Some('p'));
        let ev = KeyEvent {
            key: Key::Text("T".into()),
            mods,
        };
        assert_eq!(shortcut_char(&ev), Some('t'));
        let plain = KeyEvent {
            key: Key::Text("t".into()),
            mods: rune::Mods::NONE,
        };
        assert_eq!(shortcut_char(&plain), None);
    }

    #[test]
    fn new_tab_and_close_tab_update_state() {
        let mut state = State::new(false);
        assert_eq!(state.tabs.len(), 1);
        state.new_tab();
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.active, 1);
        state.close_tab(1);
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(state.active, 0);
        state.close_tab(0);
        assert_eq!(state.tabs.len(), 1);
    }
}
