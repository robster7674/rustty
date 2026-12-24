//! Application state for the Rune UI: tabs, split panes, PTY sessions,
//! command palette, settings and the quick terminal.

use std::collections::HashMap;

use rune::{TextEdit, Tx, Waker};

use crate::pty::PtySession;
use crate::terminal::TerminalView;

pub type PaneId = u64;

pub const BASE_CELL_W: f32 = 8.43;
pub const BASE_CELL_H: f32 = 18.0;
pub const BASE_FONT: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitDir {
    /// Side by side (left / right).
    Horizontal,
    /// Stacked (top / bottom).
    Vertical,
}

pub struct Pane {
    pub view: TerminalView,
    pub pty: Option<PtySession>,
}

impl Pane {
    pub fn write(&self, bytes: &[u8]) {
        if let Some(pty) = &self.pty {
            let _ = pty.write(bytes);
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let before = self.view.size();
        self.view.resize(cols, rows);
        if self.view.size() != before {
            if let Some(pty) = &self.pty {
                pty.resize(rows, cols);
            }
        }
    }

    pub fn drain_into_view(&mut self) -> bool {
        let bytes = self.pty.as_ref().map(|pty| pty.drain()).unwrap_or_default();
        if bytes.is_empty() {
            false
        } else {
            self.view.feed(&bytes);
            true
        }
    }
}

pub enum PaneLayout {
    Leaf(PaneId),
    Split {
        dir: SplitDir,
        ratio: f32,
        first: Box<PaneLayout>,
        second: Box<PaneLayout>,
    },
}

impl PaneLayout {
    pub fn leaf(&self) -> PaneId {
        match self {
            PaneLayout::Leaf(id) => *id,
            PaneLayout::Split { first, .. } => first.leaf(),
        }
    }

    pub fn collect(&self, out: &mut Vec<PaneId>) {
        match self {
            PaneLayout::Leaf(id) => out.push(*id),
            PaneLayout::Split { first, second, .. } => {
                first.collect(out);
                second.collect(out);
            }
        }
    }
}

pub struct Tab {
    pub title: String,
    pub layout: PaneLayout,
    pub panes: HashMap<PaneId, Pane>,
    pub focused: PaneId,
}

impl Tab {
    pub fn pane_ids(&self) -> Vec<PaneId> {
        let mut ids = Vec::new();
        self.layout.collect(&mut ids);
        ids
    }

    pub fn focused_pane(&self) -> Option<&Pane> {
        self.panes.get(&self.focused)
    }

    pub fn focused_pane_mut(&mut self) -> Option<&mut Pane> {
        let focused = self.focused;
        self.panes.get_mut(&focused)
    }

    pub fn split(&mut self, dir: SplitDir, new_id: PaneId, new_pane: Pane) -> bool {
        let Some(current) = self.panes.get(&self.focused) else {
            return false;
        };
        let (cols, rows) = current.view.size();
        let (old_size, new_size) = match dir {
            SplitDir::Horizontal => {
                let half = (cols / 2).max(10);
                let rest = cols.saturating_sub(half).max(10);
                ((half, rows), (rest, rows))
            }
            SplitDir::Vertical => {
                let half = (rows / 2).max(2);
                let rest = rows.saturating_sub(half).max(2);
                ((cols, half), (cols, rest))
            }
        };
        // Replace the focused leaf in place; it is guaranteed to exist.
        let old_focused = self.focused;
        let layout = std::mem::replace(&mut self.layout, PaneLayout::Leaf(new_id));
        self.layout = split_leaf(layout, old_focused, dir, new_id);
        self.panes.insert(new_id, new_pane);
        if let Some(pane) = self.panes.get_mut(&old_focused) {
            pane.resize(old_size.0, old_size.1);
        }
        if let Some(pane) = self.panes.get_mut(&new_id) {
            pane.resize(new_size.0, new_size.1);
        }
        self.focused = new_id;
        true
    }

    pub fn close_focused(&mut self) -> bool {
        if self.panes.len() <= 1 {
            return false;
        }
        let target = self.focused;
        let layout = std::mem::replace(&mut self.layout, PaneLayout::Leaf(target));
        let Some(layout) = remove_leaf(layout, target) else {
            return false;
        };
        self.layout = layout;
        self.panes.remove(&target);
        let ids = self.pane_ids();
        self.focused = ids.first().copied().unwrap_or(target);
        true
    }
}

fn split_leaf(node: PaneLayout, target: PaneId, dir: SplitDir, new_id: PaneId) -> PaneLayout {
    match node {
        PaneLayout::Leaf(id) if id == target => PaneLayout::Split {
            dir,
            ratio: 0.5,
            first: Box::new(PaneLayout::Leaf(id)),
            second: Box::new(PaneLayout::Leaf(new_id)),
        },
        PaneLayout::Leaf(id) => PaneLayout::Leaf(id),
        PaneLayout::Split {
            dir: d,
            ratio,
            first,
            second,
        } => PaneLayout::Split {
            dir: d,
            ratio,
            first: Box::new(split_leaf(*first, target, dir, new_id)),
            second: Box::new(split_leaf(*second, target, dir, new_id)),
        },
    }
}

fn remove_leaf(node: PaneLayout, target: PaneId) -> Option<PaneLayout> {
    match node {
        PaneLayout::Leaf(id) => {
            if id == target {
                None
            } else {
                Some(PaneLayout::Leaf(id))
            }
        }
        PaneLayout::Split {
            dir,
            ratio,
            first,
            second,
        } => match (remove_leaf(*first, target), remove_leaf(*second, target)) {
            (Some(a), Some(b)) => Some(PaneLayout::Split {
                dir,
                ratio,
                first: Box::new(a),
                second: Box::new(b),
            }),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        },
    }
}

pub struct QuickTerminal {
    pub pane: Pane,
}

pub struct Settings {
    pub font_size: f32,
    pub shell: TextEdit,
    pub scrollback_limit_bytes: Option<usize>,
    pub foreground: Option<crate::terminal::Rgb>,
    pub background: Option<crate::terminal::Rgb>,
    pub cursor: Option<crate::terminal::Rgb>,
}

impl Settings {
    pub fn cell_size(&self) -> (f32, f32) {
        let scale = self.font_size / BASE_FONT;
        (BASE_CELL_W * scale, BASE_CELL_H * scale)
    }
}

pub struct PaletteState {
    pub query: TextEdit,
    pub selected: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    NewTab,
    ClosePane,
    SplitRight,
    SplitDown,
    NextPane,
    PrevPane,
    ToggleSettings,
    ToggleQuickTerminal,
    About,
    Quit,
    FontBigger,
    FontSmaller,
    FontReset,
}

pub struct Action {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub kind: ActionKind,
}

pub const ACTIONS: &[Action] = &[
    Action {
        id: "tab.new",
        label: "New tab",
        hint: "Ctrl+Shift+T",
        kind: ActionKind::NewTab,
    },
    Action {
        id: "pane.close",
        label: "Close pane or tab",
        hint: "Ctrl+Shift+W",
        kind: ActionKind::ClosePane,
    },
    Action {
        id: "pane.split-right",
        label: "Split right",
        hint: "Ctrl+Shift+D",
        kind: ActionKind::SplitRight,
    },
    Action {
        id: "pane.split-down",
        label: "Split down",
        hint: "Ctrl+Shift+E",
        kind: ActionKind::SplitDown,
    },
    Action {
        id: "pane.next",
        label: "Focus next pane",
        hint: "Ctrl+Shift+]",
        kind: ActionKind::NextPane,
    },
    Action {
        id: "pane.prev",
        label: "Focus previous pane",
        hint: "Ctrl+Shift+[",
        kind: ActionKind::PrevPane,
    },
    Action {
        id: "quick.toggle",
        label: "Toggle quick terminal",
        hint: "Ctrl+Shift+`",
        kind: ActionKind::ToggleQuickTerminal,
    },
    Action {
        id: "settings.toggle",
        label: "Open settings",
        hint: "Ctrl+Shift+,",
        kind: ActionKind::ToggleSettings,
    },
    Action {
        id: "font.bigger",
        label: "Increase font size",
        hint: "",
        kind: ActionKind::FontBigger,
    },
    Action {
        id: "font.smaller",
        label: "Decrease font size",
        hint: "",
        kind: ActionKind::FontSmaller,
    },
    Action {
        id: "font.reset",
        label: "Reset font size",
        hint: "",
        kind: ActionKind::FontReset,
    },
    Action {
        id: "about.show",
        label: "About Rustty on Rune",
        hint: "",
        kind: ActionKind::About,
    },
    Action {
        id: "app.quit",
        label: "Quit",
        hint: "",
        kind: ActionKind::Quit,
    },
];

pub fn filtered_actions(query: &str) -> Vec<usize> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|t| t.to_ascii_lowercase())
        .collect();
    ACTIONS
        .iter()
        .enumerate()
        .filter(|(_, action)| {
            if terms.is_empty() {
                return true;
            }
            let hay =
                format!("{} {} {}", action.id, action.label, action.hint).to_ascii_lowercase();
            terms.iter().all(|term| hay.contains(term))
        })
        .map(|(i, _)| i)
        .collect()
}

pub struct State {
    pub tabs: Vec<Tab>,
    pub active: usize,
    next_id: u32,
    next_pane_id: PaneId,
    pub waker: Option<Waker>,
    pub spawn_shell: bool,
    pub status: String,
    pub settings: Settings,
    pub palette: Option<PaletteState>,
    pub settings_open: bool,
    pub about_open: bool,
    pub quick: Option<QuickTerminal>,
    pub pending_commit: bool,
    pub app_focused: bool,
    pub secure_input: bool,
}

impl State {
    pub fn new(spawn_shell: bool) -> State {
        let shell = std::env::var("SHELL").unwrap_or_default();
        let mut state = State {
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            next_pane_id: 1,
            waker: None,
            spawn_shell,
            status: "ready".to_owned(),
            settings: Settings {
                font_size: BASE_FONT,
                shell: TextEdit::new(shell),
                scrollback_limit_bytes: Some(10_000_000),
                foreground: None,
                background: None,
                cursor: None,
            },
            palette: None,
            settings_open: false,
            about_open: false,
            quick: None,
            pending_commit: false,
            app_focused: true,
            secure_input: false,
        };
        state.push_tab(None);
        state
    }

    fn alloc_pane_id(&mut self) -> PaneId {
        let id = self.next_pane_id;
        self.next_pane_id += 1;
        id
    }

    fn spawn_pty(&self, cols: u16, rows: u16, cwd: Option<&str>) -> Option<PtySession> {
        if !self.spawn_shell {
            return None;
        }
        let waker = self.waker.clone()?;
        let shell = self.settings.shell.text.trim();
        let shell = if shell.is_empty() { None } else { Some(shell) };
        match PtySession::spawn(rows, cols, shell, cwd, Some(waker)) {
            Ok(pty) => Some(pty),
            Err(err) => {
                eprintln!("rustty-rune: shell spawn failed: {err}");
                None
            }
        }
    }

    fn create_pane(&mut self, cols: u16, rows: u16) -> Pane {
        self.create_pane_with_cwd(cols, rows, None)
    }

    fn create_pane_with_cwd(&mut self, cols: u16, rows: u16, cwd: Option<&str>) -> Pane {
        let mut view =
            TerminalView::new_with_scrollback(cols, rows, self.settings.scrollback_limit_bytes);
        view.set_default_colors(
            self.settings.foreground,
            self.settings.background,
            self.settings.cursor,
        );
        let pty = self.spawn_pty(cols, rows, cwd);
        Pane { view, pty }
    }

    fn push_tab(&mut self, cwd: Option<String>) -> usize {
        let id = self.alloc_pane_id();
        let pane = self.create_pane_with_cwd(80, 24, cwd.as_deref());
        let mut panes = HashMap::new();
        panes.insert(id, pane);
        let tab = Tab {
            title: format!("Terminal {}", self.next_id),
            layout: PaneLayout::Leaf(id),
            panes,
            focused: id,
        };
        self.next_id += 1;
        self.tabs.push(tab);
        let index = self.tabs.len() - 1;
        self.active = index;
        self.status = "80x24 · Rune UI · rustty-vt".to_owned();
        index
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    pub fn filtered_palette(&self) -> Vec<usize> {
        let query = self
            .palette
            .as_ref()
            .map(|p| p.query.text.as_str())
            .unwrap_or("");
        filtered_actions(query)
    }

    pub fn new_tab(&mut self) {
        self.new_tab_with_cwd(None);
    }

    pub fn new_tab_with_cwd(&mut self, cwd: Option<String>) {
        let id = self.alloc_pane_id();
        let pane = self.create_pane_with_cwd(80, 24, cwd.as_deref());
        let mut panes = HashMap::new();
        panes.insert(id, pane);
        self.tabs.push(Tab {
            title: format!("Terminal {}", self.next_id),
            layout: PaneLayout::Leaf(id),
            panes,
            focused: id,
        });
        self.next_id += 1;
        self.active = self.tabs.len() - 1;
        self.status = "new tab".to_owned();
    }

    /// Open files/directories as new tabs; files open at their parent directory
    /// (the Services "/ Finder "Open With" shim).
    pub fn open_paths(&mut self, paths: &[std::path::PathBuf]) -> bool {
        let mut opened = false;
        for path in paths {
            let dir = if path.is_dir() {
                path.clone()
            } else if let Some(parent) = path.parent() {
                parent.to_path_buf()
            } else {
                path.clone()
            };
            let cwd = dir.to_string_lossy().into_owned();
            self.new_tab_with_cwd(Some(cwd));
            opened = true;
        }
        if opened {
            self.status = format!("opened {} path(s)", paths.len());
        }
        opened
    }

    /// Handle a \`rustty://\` automation URL (Shortcuts/App Intents/AppleScript
    /// \`open location\` shim). Returns true when the URL matched a command.
    pub fn handle_open_url(&mut self, url: &str, tx: &mut Tx) -> bool {
        let rest = url
            .strip_prefix("rustty://")
            .or_else(|| url.strip_prefix("rustty-rune://"))
            .or_else(|| url.strip_prefix("rustty:"))
            .unwrap_or(url);
        let (target, query) = rest.split_once('?').unwrap_or((rest, ""));
        let target = target
            .trim_matches('/')
            .split('/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let param = |name: &str| -> Option<String> {
            query.split('&').find_map(|pair| {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                k.eq_ignore_ascii_case(name)
                    .then(|| crate::platform::url_decode(v))
            })
        };
        match target.as_str() {
            "new-tab" | "new-window" => {
                self.new_tab();
                true
            }
            "split-right" | "split" => {
                let down = target == "split"
                    && param("dir")
                        .map(|d| {
                            d.eq_ignore_ascii_case("down") || d.eq_ignore_ascii_case("vertical")
                        })
                        .unwrap_or(false);
                if down {
                    self.split_focused(SplitDir::Vertical);
                } else {
                    self.split_focused(SplitDir::Horizontal);
                }
                true
            }
            "split-down" => {
                self.split_focused(SplitDir::Vertical);
                true
            }
            "close-pane" | "close-tab" => {
                self.close_focused_pane();
                true
            }
            "next-pane" => {
                self.next_pane(1);
                true
            }
            "prev-pane" => {
                self.next_pane(-1);
                true
            }
            "command-palette" | "palette" => {
                self.open_palette();
                true
            }
            "settings" => {
                self.palette = None;
                self.about_open = false;
                self.settings_open = true;
                self.status = "settings".to_owned();
                true
            }
            "about" => {
                self.toggle_about();
                true
            }
            "quick-terminal" | "toggle-quick-terminal" => {
                self.toggle_quick();
                true
            }
            "input" | "input-text" | "send-text" => {
                if let Some(text) = param("text") {
                    self.write_focused(text.as_bytes());
                    true
                } else {
                    false
                }
            }
            "open" => {
                if let Some(path) = param("path") {
                    self.open_paths(&[std::path::PathBuf::from(path)])
                } else {
                    false
                }
            }
            "perform-action" | "action" => {
                let id = param("id").or_else(|| param("action"));
                let Some(id) = id else { return false };
                let lower = id.to_ascii_lowercase();
                if let Some(action) = ACTIONS
                    .iter()
                    .find(|a| a.id.eq_ignore_ascii_case(&id) || a.label.eq_ignore_ascii_case(&id))
                {
                    self.apply_action(action.kind, tx);
                    true
                } else if lower == "new-tab" {
                    self.apply_action(ActionKind::NewTab, tx);
                    true
                } else if lower == "settings" {
                    self.apply_action(ActionKind::ToggleSettings, tx);
                    true
                } else {
                    false
                }
            }
            "quit" => {
                tx.quit();
                true
            }
            _ => false,
        }
    }

    /// Services-like clipboard action: open file URLs or a path from the
    /// clipboard as a new tab.
    pub fn open_clipboard_in_tab(&mut self, tx: &mut Tx) {
        tx.read_clipboard(|s: &mut State, content, _tx: &mut Tx| {
            let mut paths: Vec<std::path::PathBuf> = content.files().to_vec();
            if paths.is_empty() {
                let text = content.text().trim();
                if !text.is_empty() {
                    let decoded = text
                        .strip_prefix("file://")
                        .map(crate::platform::url_decode)
                        .unwrap_or_else(|| text.to_owned());
                    for line in decoded.lines() {
                        let line = line.trim();
                        if !line.is_empty() {
                            paths.push(std::path::PathBuf::from(line));
                        }
                    }
                }
            }
            if paths.is_empty() {
                s.status = "clipboard has no file or path".to_owned();
            } else {
                s.open_paths(&paths);
            }
        });
    }

    /// Sync macOS secure keyboard input with the focused pane's password-input
    /// flag and window focus.
    pub fn sync_secure_input(&mut self) {
        let password = if let Some(quick) = &self.quick {
            quick.pane.view.snapshot().cursor.password_input
        } else if let Some(tab) = self.active_tab() {
            tab.focused_pane()
                .map(|pane| pane.view.snapshot().cursor.password_input)
                .unwrap_or(false)
        } else {
            false
        };
        let desired = self.app_focused && password;
        if desired != self.secure_input && crate::platform::set_secure_input(desired) {
            self.secure_input = desired;
        }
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

    pub fn focus_pane(&mut self, id: PaneId) {
        if let Some(tab) = self.active_tab_mut() {
            if tab.panes.contains_key(&id) {
                tab.focused = id;
                self.status = format!("pane {id} focused");
            }
        }
    }

    pub fn split_focused(&mut self, dir: SplitDir) {
        let new_id = self.alloc_pane_id();
        let (cols, rows) = self
            .active_tab()
            .and_then(|tab| tab.focused_pane())
            .map(|pane| pane.view.size())
            .unwrap_or((80, 24));
        let shell = self.settings.shell.text.trim().to_owned();
        let shell = if shell.is_empty() { None } else { Some(shell) };
        // Spawn the PTY at the parent's size; Tab::split then resizes both
        // panes (which also resizes the PTY through TIOCSWINSZ).
        let pty = if self.spawn_shell {
            self.waker.clone().and_then(|waker| {
                PtySession::spawn(rows, cols, shell.as_deref(), None, Some(waker)).ok()
            })
        } else {
            None
        };
        let new_pane = Pane {
            view: TerminalView::new(cols, rows),
            pty,
        };
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        tab.split(dir, new_id, new_pane);
        self.status = match dir {
            SplitDir::Horizontal => "split right".to_owned(),
            SplitDir::Vertical => "split down".to_owned(),
        };
    }

    pub fn close_focused_pane(&mut self) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if !tab.close_focused() {
            let active = self.active;
            self.close_tab(active);
        }
        self.status = "closed".to_owned();
    }

    pub fn next_pane(&mut self, delta: isize) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let ids = tab.pane_ids();
        if ids.len() <= 1 {
            return;
        }
        let pos = ids.iter().position(|id| *id == tab.focused).unwrap_or(0) as isize;
        let next = (pos + delta).rem_euclid(ids.len() as isize) as usize;
        tab.focused = ids[next];
        self.status = format!("pane {} focused", tab.focused);
    }

    pub fn write_focused(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if let Some(quick) = &self.quick {
            quick.pane.write(bytes);
            return;
        }
        if let Some(tab) = self.active_tab() {
            if let Some(pane) = tab.focused_pane() {
                pane.write(bytes);
            }
        }
    }

    pub fn scroll_pane(&mut self, id: PaneId, delta: isize) {
        if let Some(tab) = self.active_tab_mut() {
            if let Some(pane) = tab.panes.get_mut(&id) {
                pane.view.scroll(delta);
            }
        }
    }

    pub fn scroll_focused(&mut self, delta: isize) {
        if let Some(quick) = &mut self.quick {
            quick.pane.view.scroll(delta);
            return;
        }
        if let Some(tab) = self.active_tab_mut() {
            if let Some(pane) = tab.focused_pane_mut() {
                pane.view.scroll(delta);
            }
        }
    }

    pub fn resize_pane(&mut self, id: PaneId, cols: u16, rows: u16) -> bool {
        let Some(tab) = self.active_tab_mut() else {
            return false;
        };
        let Some(pane) = tab.panes.get_mut(&id) else {
            return false;
        };
        let before = pane.view.size();
        if before == (cols, rows) || cols == 0 || rows == 0 {
            return false;
        }
        pane.resize(cols, rows);
        pane.view.size() != before
    }

    pub fn resize_quick(&mut self, cols: u16, rows: u16) -> bool {
        let Some(quick) = &mut self.quick else {
            return false;
        };
        let before = quick.pane.view.size();
        if before == (cols, rows) || cols == 0 || rows == 0 {
            return false;
        }
        quick.pane.resize(cols, rows);
        quick.pane.view.size() != before
    }

    pub fn toggle_quick(&mut self) {
        if self.quick.is_some() {
            self.quick = None;
            self.status = "quick terminal hidden".to_owned();
            return;
        }
        let pane = self.create_pane(100, 12);
        self.quick = Some(QuickTerminal { pane });
        self.status = "quick terminal".to_owned();
    }

    pub fn close_quick(&mut self) {
        self.quick = None;
        self.status = "quick terminal hidden".to_owned();
    }

    pub fn open_palette(&mut self) {
        self.settings_open = false;
        self.about_open = false;
        self.palette = Some(PaletteState {
            query: TextEdit::new(""),
            selected: 0,
        });
        self.status = "command palette".to_owned();
    }

    pub fn close_palette(&mut self) {
        self.palette = None;
    }

    pub fn toggle_settings(&mut self) {
        self.palette = None;
        self.about_open = false;
        self.settings_open = !self.settings_open;
        self.status = if self.settings_open {
            "settings".to_owned()
        } else {
            "ready".to_owned()
        };
    }

    pub fn toggle_about(&mut self) {
        self.palette = None;
        self.settings_open = false;
        self.about_open = !self.about_open;
    }

    pub fn run_palette_selected(&mut self, tx: &mut Tx) {
        let filtered = self.filtered_palette();
        let selected = self.palette.as_ref().map(|p| p.selected).unwrap_or(0);
        if let Some(&idx) = filtered.get(selected) {
            self.palette = None;
            self.apply_action(ACTIONS[idx].kind, tx);
        }
    }

    pub fn apply_action(&mut self, kind: ActionKind, tx: &mut Tx) {
        match kind {
            ActionKind::NewTab => self.new_tab(),
            ActionKind::ClosePane => self.close_focused_pane(),
            ActionKind::SplitRight => self.split_focused(SplitDir::Horizontal),
            ActionKind::SplitDown => self.split_focused(SplitDir::Vertical),
            ActionKind::NextPane => self.next_pane(1),
            ActionKind::PrevPane => self.next_pane(-1),
            ActionKind::ToggleSettings => self.toggle_settings(),
            ActionKind::ToggleQuickTerminal => self.toggle_quick(),
            ActionKind::About => self.toggle_about(),
            ActionKind::Quit => tx.quit(),
            ActionKind::FontBigger => {
                self.settings.font_size = (self.settings.font_size + 1.0).min(24.0);
                self.status = format!("font {:.0} pt", self.settings.font_size);
            }
            ActionKind::FontSmaller => {
                self.settings.font_size = (self.settings.font_size - 1.0).max(9.0);
                self.status = format!("font {:.0} pt", self.settings.font_size);
            }
            ActionKind::FontReset => {
                self.settings.font_size = BASE_FONT;
                self.status = "font reset".to_owned();
            }
        }
    }

    /// Start PTYs for the initial tab (and quick terminal if present) once the
    /// Rune waker is available.
    /// Apply user configuration (font size, shell command, colours and
    /// scrollback limit) loaded from the existing rustty/Ghostty config files.
    pub fn apply_config(&mut self, cfg: &rustty_config::Config) {
        if cfg.font_size.is_finite() && cfg.font_size > 0.0 {
            self.settings.font_size = cfg.font_size.clamp(9.0, 24.0);
        }
        self.settings.scrollback_limit_bytes = cfg.scrollback_limit_bytes.optional();
        let fg = cfg.foreground.to_terminal_rgb();
        let bg = cfg.background.to_terminal_rgb();
        self.settings.foreground = Some(crate::terminal::Rgb::new(fg.r, fg.g, fg.b));
        self.settings.background = Some(crate::terminal::Rgb::new(bg.r, bg.g, bg.b));
        self.settings.cursor = cfg
            .cursor_color
            .and_then(|c| c.to_terminal_rgb())
            .map(|c| crate::terminal::Rgb::new(c.r, c.g, c.b));
        for tab in &mut self.tabs {
            for pane in tab.panes.values_mut() {
                pane.view.set_default_colors(
                    self.settings.foreground,
                    self.settings.background,
                    self.settings.cursor,
                );
            }
        }
        if let Some(quick) = &mut self.quick {
            quick.pane.view.set_default_colors(
                self.settings.foreground,
                self.settings.background,
                self.settings.cursor,
            );
        }
        if let Some(command) = &cfg.command {
            let shell = match command {
                rustty_config::Command::Shell(bytes) => {
                    String::from_utf8_lossy(bytes).trim().to_owned()
                }
                rustty_config::Command::Direct(argv) => argv
                    .first()
                    .map(|b| String::from_utf8_lossy(b).trim().to_owned())
                    .unwrap_or_default(),
            };
            if !shell.is_empty() {
                self.settings.shell = TextEdit::new(shell);
            }
        }
        self.status = format!(
            "config applied · {:.0} pt · {}",
            self.settings.font_size, self.settings.shell.text
        );
    }

    pub fn start_shells(&mut self) {
        if !self.spawn_shell {
            return;
        }
        let Some(waker) = self.waker.clone() else {
            return;
        };
        let shell = self.settings.shell.text.trim();
        let shell = if shell.is_empty() { None } else { Some(shell) };
        for tab in &mut self.tabs {
            for pane in tab.panes.values_mut() {
                if pane.pty.is_none() {
                    let (cols, rows) = pane.view.size();
                    pane.pty = PtySession::spawn(rows, cols, shell, None, Some(waker.clone())).ok();
                }
            }
        }
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        for tab in &mut self.tabs {
            for pane in tab.panes.values_mut() {
                if pane.drain_into_view() {
                    changed = true;
                }
            }
        }
        if let Some(quick) = &mut self.quick {
            if quick.pane.drain_into_view() {
                changed = true;
            }
        }
        if self.pending_commit {
            self.pending_commit = false;
            changed = true;
        }
        let was_secure = self.secure_input;
        self.sync_secure_input();
        if self.secure_input != was_secure {
            changed = true;
        }
        changed
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if self.secure_input {
            let _ = crate::platform::set_secure_input(false);
        }
    }
}

/// Build the deterministic demo state for tests and snapshots.
pub fn demo_state() -> State {
    let mut state = State::new(false);
    crate::view::seed_demo(&mut state);
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtered_actions_filters_by_terms() {
        let all = filtered_actions("");
        assert!(all.len() >= 10);
        let split = filtered_actions("split right");
        assert_eq!(split.len(), 1);
        assert_eq!(ACTIONS[split[0]].id, "pane.split-right");
        let font = filtered_actions("font");
        assert_eq!(font.len(), 3);
        assert!(filtered_actions("no-such-action").is_empty());
    }

    #[test]
    fn apply_config_sets_font_shell_colors_and_scrollback() {
        let mut state = State::new(false);
        let mut cfg = rustty_config::Config::default_config();
        cfg.font_size = 17.0;
        cfg.command = Some(rustty_config::Command::Shell(b"/bin/zsh".to_vec()));
        cfg.foreground = rustty_config::value_types::Color { r: 1, g: 2, b: 3 };
        cfg.background = rustty_config::value_types::Color { r: 4, g: 5, b: 6 };
        cfg.scrollback_limit_bytes =
            rustty_config::value_types::ScrollbackLimitBytes::parse_cli(Some(b"1048576")).unwrap();
        state.apply_config(&cfg);
        assert_eq!(state.settings.font_size, 17.0);
        assert_eq!(state.settings.shell.text, "/bin/zsh");
        assert_eq!(
            state.settings.foreground,
            Some(crate::terminal::Rgb::new(1, 2, 3))
        );
        assert_eq!(
            state.settings.background,
            Some(crate::terminal::Rgb::new(4, 5, 6))
        );
        assert_eq!(state.settings.scrollback_limit_bytes, Some(1_048_576));
    }

    #[test]
    fn open_paths_opens_tabs_and_secure_input_defaults_off() {
        let mut state = State::new(false);
        let dir = std::env::temp_dir();
        assert!(state.open_paths(&[dir]));
        assert_eq!(state.tabs.len(), 2);
        state.sync_secure_input();
        assert!(!state.secure_input);
        state.app_focused = false;
        state.sync_secure_input();
        assert!(!state.secure_input);
    }

    #[test]
    fn split_and_close_panes_preserve_layout() {
        let mut state = State::new(false);
        let first = state.active_tab().unwrap().focused;
        state.split_focused(SplitDir::Horizontal);
        let tab = state.active_tab().unwrap();
        assert_eq!(tab.panes.len(), 2);
        assert_eq!(tab.pane_ids().len(), 2);
        assert_ne!(tab.focused, first);
        state.split_focused(SplitDir::Vertical);
        assert_eq!(state.active_tab().unwrap().panes.len(), 3);
        state.close_focused_pane();
        assert_eq!(state.active_tab().unwrap().panes.len(), 2);
        state.next_pane(1);
        state.next_pane(1);
        state.close_focused_pane();
        assert_eq!(state.active_tab().unwrap().panes.len(), 1);
    }

    #[test]
    fn palette_query_filters_selected_action() {
        let mut state = State::new(false);
        state.open_palette();
        {
            let p = state.palette.as_mut().unwrap();
            p.query = TextEdit::new("new tab");
        }
        assert_eq!(state.filtered_palette().len(), 1);
        assert_eq!(
            ACTIONS[state.filtered_palette()[0]].kind,
            ActionKind::NewTab
        );
    }
}
