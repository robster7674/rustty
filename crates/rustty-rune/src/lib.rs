//! Rustty on Rune — Phase 1 vertical slice.
//!
//! A Rune UI shell over `rustty-vt`: tabs, a terminal surface rendered from
//! `RenderState`, PTY input/output on Unix, and a deterministic `demo` scene
//! for headless snapshots. This crate is additive and outside the Ghostty
//! parity contract.

pub mod keys;
pub mod pty;
pub mod terminal;

use rune::tok::theme;
use rune::{col, el, row, text, Tx, Waker};
use rune::{AppSpec, Color, Cx, El, Key, KeyEvent, Span};

use crate::pty::PtySession;
use crate::terminal::{Rgb, ScreenSnapshot, TerminalView};

const CELL_W: f32 = 8.43;
const CELL_H: f32 = 18.0;
const TERM_COLS: u16 = 80;
const TERM_ROWS: u16 = 24;

const DEMO_ANSI: &[u8] = concat!(
    "\x1b[2J\x1b[H",
    "\x1b[1;38;2;137;180;250mrustty on rune\x1b[0m\r\n",
    "\x1b[38;2;166;173;200mCross-platform UI vertical slice — Rune renders the chrome,\r\n",
    "rustty-vt owns the terminal, and the PTY bridge keeps a real shell alive.\x1b[0m\r\n",
    "\r\n",
    "\x1b[1;38;2;249;226;175mStyles\x1b[0m  ",
    "\x1b[1mbold\x1b[0m ",
    "\x1b[3mitalic\x1b[0m ",
    "\x1b[4munderline\x1b[0m ",
    "\x1b[7minverse\x1b[0m\r\n",
    "\x1b[1;38;2;166;227;161mPalette\x1b[0m ",
    "\x1b[31mred\x1b[0m ",
    "\x1b[32mgreen\x1b[0m ",
    "\x1b[33myellow\x1b[0m ",
    "\x1b[34mblue\x1b[0m ",
    "\x1b[35mmagenta\x1b[0m ",
    "\x1b[36mcyan\x1b[0m\r\n",
    "\x1b[48;2;49;50;68m\x1b[38;2;205;214;244m cell background \x1b[0m ",
    "wide: \x1b[1;38;2;245;194;231m你好 →\x1b[0m\r\n",
    "\r\n",
    "\x1b[38;2;166;173;200mTabs are Rune elements; the grid below is drawn from rustty-vt RenderState.\x1b[0m\r\n",
    "\r\n",
    "\x1b[38;2;166;173;200m$ \x1b[0m"
).as_bytes();

struct Tab {
    title: String,
    view: TerminalView,
    pty: Option<PtySession>,
}

pub struct State {
    tabs: Vec<Tab>,
    active: usize,
    next_id: u32,
    waker: Option<Waker>,
    spawn_shell: bool,
    status: String,
}

impl State {
    pub fn new(spawn_shell: bool) -> State {
        let mut state = State {
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            waker: None,
            spawn_shell,
            status: "ready".to_owned(),
        };
        state.push_tab(None);
        state
    }

    fn push_tab(&mut self, shell: Option<&str>) -> usize {
        let view = TerminalView::new(TERM_COLS, TERM_ROWS);
        let pty = if self.spawn_shell {
            match PtySession::spawn(TERM_ROWS, TERM_COLS, shell, self.waker.clone()) {
                Ok(pty) => Some(pty),
                Err(err) => {
                    self.status = format!("shell failed: {err}");
                    None
                }
            }
        } else {
            None
        };
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab {
            title: format!("Terminal {id}"),
            view,
            pty,
        });
        let index = self.tabs.len() - 1;
        self.active = index;
        self.status = format!("{TERM_COLS}x{TERM_ROWS} · Rune UI · rustty-vt");
        index
    }

    pub fn new_tab(&mut self) {
        self.push_tab(None);
    }

    pub fn close_tab(&mut self, index: usize) {
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if self.active > index {
            self.active -= 1;
        }
    }

    fn start_shell(&mut self, index: usize) {
        if !self.spawn_shell {
            return;
        }
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        if tab.pty.is_some() {
            return;
        }
        let (cols, rows) = tab.view.size();
        tab.pty = PtySession::spawn(rows, cols, None, self.waker.clone()).ok();
    }

    fn write_active(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if let Some(tab) = self.tabs.get(self.active) {
            if let Some(pty) = &tab.pty {
                let _ = pty.write(bytes);
            }
        }
    }

    fn active_snapshot(&self) -> Option<ScreenSnapshot> {
        self.tabs.get(self.active).map(|tab| tab.view.snapshot())
    }
}

fn c(rgb: Rgb) -> Color {
    Color::srgb_u8(rgb.r, rgb.g, rgb.b)
}

fn terminal_surface(snapshot: &ScreenSnapshot) -> El {
    let mut surface = col()
        .key("terminal-surface")
        .w(snapshot.cols_count as f32 * CELL_W)
        .h(snapshot.rows_count as f32 * CELL_H)
        .fill(c(snapshot.default_bg))
        .pt(6.0)
        .pl(8.0);

    for (y, row_snap) in snapshot.rows.iter().enumerate() {
        let mut spans: Vec<Span> = Vec::with_capacity(row_snap.runs.len());
        for run in &row_snap.runs {
            let mut span = Span::new(run.start as usize, run.end as usize).color(c(run.fg));
            if run.bg != snapshot.default_bg {
                span = span.bg(c(run.bg), 0.0);
            }
            if run.bold {
                span = span.bold();
            }
            if run.italic {
                span = span.italic();
            }
            if run.underline {
                span = span.underline(c(run.fg));
            }
            spans.push(span);
        }
        let row_text = text(row_snap.text.clone())
            .font(rune::TextStyle::new(14.0, 400.0).mono().lh(CELL_H))
            .color(c(snapshot.default_fg))
            .h(CELL_H)
            .spans(spans)
            .span_radius(0.0);
        surface = surface.child(row_text.key(format!("terminal-row-{y}")));
    }

    if snapshot.cursor.visible {
        let x = 8.0 + snapshot.cursor.x as f32 * CELL_W;
        let y = 6.0 + snapshot.cursor.y as f32 * CELL_H;
        let cursor = el()
            .key("terminal-cursor")
            .absolute(x, y)
            .size(CELL_W, CELL_H)
            .border(2.0, Color::srgb_u8(137, 180, 250))
            .fill(Color::srgb_u8(137, 180, 250).alpha(0.25));
        surface = surface.child(cursor);
    }

    surface
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = theme(true);
    let mut tab_bar = row()
        .key("tab-bar")
        .w_full()
        .h(36.0)
        .px(6.0)
        .gap(4.0)
        .items_center()
        .fill(Color::srgb_u8(24, 24, 37));

    for (i, tab) in s.tabs.iter().enumerate() {
        let active = i == s.active;
        let title = tab.title.clone();
        let tab_el = row()
            .key(format!("tab-{i}"))
            .role("tab")
            .focusable(true)
            .h(28.0)
            .px(10.0)
            .gap(8.0)
            .items_center()
            .radius(7.0)
            .fill(if active {
                Color::srgb_u8(49, 50, 68)
            } else {
                Color::srgb_u8(30, 30, 46)
            })
            .on_press(move |s: &mut State| {
                s.active = i;
            })
            .child(text(title).font(rune::tok::type_::LABEL).color(if active {
                Color::WHITE
            } else {
                t.text_secondary
            }))
            .child(
                el().key(format!("tab-close-{i}"))
                    .role("button")
                    .label(format!("Close tab {}", i + 1))
                    .px(4.0)
                    .radius(4.0)
                    .on_press(move |s: &mut State| s.close_tab(i))
                    .child(
                        text("×")
                            .font(rune::tok::type_::LABEL)
                            .color(t.text_secondary),
                    ),
            );
        tab_bar = tab_bar.child(tab_el);
    }

    tab_bar = tab_bar.child(
        el().key("tab-new")
            .role("button")
            .label("New tab")
            .px(8.0)
            .h(28.0)
            .items_center()
            .radius(7.0)
            .fill(Color::srgb_u8(30, 30, 46))
            .on_press(|s: &mut State| s.new_tab())
            .child(text("+").font(rune::tok::type_::TITLE).color(t.text)),
    );

    let body = if let Some(snapshot) = s.active_snapshot() {
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .fill(c(snapshot.default_bg))
            .child(terminal_surface(&snapshot))
    } else {
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .fill(t.bg)
            .child(text("no tab"))
    };

    let footer = row()
        .key("status-bar")
        .w_full()
        .h(24.0)
        .px(10.0)
        .items_center()
        .justify_between()
        .fill(Color::srgb_u8(24, 24, 37))
        .child(
            text(s.status.clone())
                .font(rune::tok::type_::LABEL)
                .color(t.text_secondary),
        )
        .child(
            text("Ctrl+Shift+T new tab · Ctrl+Shift+W close")
                .font(rune::tok::type_::LABEL)
                .color(t.text_secondary),
        );

    col()
        .key("app-root")
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(tab_bar)
        .child(body)
        .child(footer)
}

fn setup(s: &mut State, waker: Waker) {
    s.waker = Some(waker);
    if s.spawn_shell {
        for i in 0..s.tabs.len() {
            s.start_shell(i);
        }
    }
}

fn poll(s: &mut State, _now: f64, _tx: &mut Tx) -> bool {
    let mut changed = false;
    for tab in &mut s.tabs {
        let bytes = tab.pty.as_ref().map(|pty| pty.drain()).unwrap_or_default();
        if !bytes.is_empty() {
            tab.view.feed(&bytes);
            changed = true;
        }
    }
    changed
}

fn on_key(s: &mut State, event: &KeyEvent, _tx: &mut Tx) -> bool {
    let mods = event.mods;
    if mods.cmd && mods.shift {
        match &event.key {
            Key::Command('t') => {
                s.new_tab();
                return true;
            }
            Key::Command('w') => {
                let active = s.active;
                s.close_tab(active);
                return true;
            }
            _ => {}
        }
    }
    if let Key::Command(c) = &event.key {
        // On macOS (and for pure Cmd chords elsewhere) application shortcuts
        // are not terminal input. Ctrl chords on Linux/Windows have ctrl set
        // and go through the VT encoder below.
        if mods.cmd && !mods.ctrl && !mods.alt {
            let _ = c;
            return true;
        }
    }
    let Some(tab) = s.tabs.get(s.active) else {
        return false;
    };
    let bytes = keys::encode_key(&event.key, event.mods, tab.view.terminal());
    if bytes.is_empty() {
        return false;
    }
    s.write_active(&bytes);
    true
}

fn scene_demo(s: &mut State) {
    let mut view = TerminalView::new(TERM_COLS, TERM_ROWS);
    view.feed(DEMO_ANSI);
    s.tabs = vec![Tab {
        title: "demo".to_owned(),
        view,
        pty: None,
    }];
    s.active = 0;
    s.spawn_shell = false;
    s.status = "demo scene · 80x24 · Rune UI · rustty-vt".to_owned();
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

pub fn run() {
    let spawn_shell = !headless_invocation();
    let spec = AppSpec {
        scenes: &[("demo", scene_demo)],
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("Rustty on Rune", (960.0, 640.0), || State::new(false), view)
    };
    rune::App::new_with(spec, move || State::new(spawn_shell)).run();
}

/// Build the deterministic demo state for tests.
pub fn demo_state() -> State {
    let mut state = State::new(false);
    scene_demo(&mut state);
    state
}

/// Expose the view for headless runtime tests.
pub fn view_fn(s: &State, cx: &mut Cx<State>) -> El {
    view(s, cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn demo_scene_has_expected_content() {
        let state = demo_state();
        let snap = state.active_snapshot().unwrap();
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
