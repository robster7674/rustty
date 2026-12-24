//! Terminal view model: `rustty-vt` terminal state + render state, converted to
//! plain row/cell snapshots for the Rune view.

use rustty_vt::alloc::Global;
use rustty_vt::color;
use rustty_vt::page::Wide;
use rustty_vt::render::RenderState;
use rustty_vt::style::{BoldColor, ColorTag, Fg};
use rustty_vt::terminal::{Colors, Options, Resize, Terminal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }

    fn from_vt(rgb: color::RGB) -> Self {
        Rgb::new(rgb.r, rgb.g, rgb.b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub start: u32,
    pub end: u32,
    pub fg: Rgb,
    pub bg: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowSnapshot {
    pub text: String,
    pub runs: Vec<Run>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorSnapshot {
    pub x: u16,
    pub y: u16,
    pub visible: bool,
    pub password_input: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenSnapshot {
    pub rows: Vec<RowSnapshot>,
    pub cursor: CursorSnapshot,
    pub default_fg: Rgb,
    pub default_bg: Rgb,
    pub rows_count: u16,
    pub cols_count: u16,
}

pub struct TerminalView {
    terminal: Terminal,
    render: RenderState,
    rows: u16,
    cols: u16,
}

impl TerminalView {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self::new_with_scrollback(cols, rows, Some(10_000_000))
    }

    pub fn new_with_scrollback(cols: u16, rows: u16, max_scrollback_bytes: Option<usize>) -> Self {
        let opts = Options {
            cols,
            rows,
            max_scrollback_bytes,
            max_scrollback_lines: None,
            colors: Colors::default(),
            default_modes: rustty_vt::modes::ModePacked::default(),
            default_cursor_style: rustty_vt::screen::CursorStyle::Block,
            default_cursor_blink: Some(false),
            default_xt_checksum: Default::default(),
            kitty_image_storage_limit: 0,
            kitty_image_loading_limits: rustty_vt::kitty::graphics_image::Limits::DIRECT,
        };
        let terminal = Terminal::init(Global, opts).expect("rustty-vt terminal init");
        let mut view = TerminalView {
            terminal,
            render: RenderState::empty(),
            rows,
            cols,
        };
        view.refresh();
        view
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        {
            let mut stream = self.terminal.vt_stream();
            stream.next_slice(bytes);
        }
        self.refresh();
    }

    pub fn refresh(&mut self) {
        // A failed update leaves the previous render state; the next frame or
        // input retries, so an allocation failure is non-fatal here.
        let _ = self.render.update(Global, &mut self.terminal);
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        if cols == 0 || rows == 0 || (cols == self.cols && rows == self.rows) {
            return;
        }
        if self
            .terminal
            .resize(
                Global,
                Resize {
                    cols,
                    rows,
                    cell_size_px: None,
                },
            )
            .is_ok()
        {
            self.cols = cols;
            self.rows = rows;
            self.refresh();
        }
    }

    pub fn size(&self) -> (u16, u16) {
        (self.cols, self.rows)
    }

    pub fn terminal(&self) -> &Terminal {
        &self.terminal
    }

    /// Apply configured default colours to the terminal and refresh the
    /// rendered snapshot.
    pub fn set_default_colors(&mut self, fg: Option<Rgb>, bg: Option<Rgb>, cursor: Option<Rgb>) {
        let to_vt = |c: Rgb| color::RGB {
            r: c.r,
            g: c.g,
            b: c.b,
        };
        if let Some(fg) = fg {
            self.terminal.colors.foreground = color::DynamicRGB::init(to_vt(fg));
        }
        if let Some(bg) = bg {
            self.terminal.colors.background = color::DynamicRGB::init(to_vt(bg));
        }
        if let Some(cursor) = cursor {
            self.terminal.colors.cursor = color::DynamicRGB::init(to_vt(cursor));
        }
        self.refresh();
    }

    /// Scroll the viewport through scrollback (negative moves toward earlier
    /// history, positive toward the active area).
    pub fn scroll(&mut self, delta: isize) {
        self.terminal
            .scroll_viewport(rustty_vt::terminal::ScrollViewport::Delta(delta));
        self.refresh();
    }

    pub fn default_rgb(&self) -> (Rgb, Rgb) {
        let fg = Rgb::from_vt(self.render.colors.foreground);
        let bg = Rgb::from_vt(self.render.colors.background);
        (fg, bg)
    }

    pub fn snapshot(&self) -> ScreenSnapshot {
        let palette = &self.render.colors.palette;
        let default_fg_rgb = self.render.colors.foreground;
        let default_bg_rgb = self.render.colors.background;
        let default_fg = Rgb::from_vt(default_fg_rgb);
        let default_bg = Rgb::from_vt(default_bg_rgb);

        let cols = self.render.cols as usize;
        let rows = self.render.rows as usize;
        let mut out_rows = Vec::with_capacity(rows);

        for y in 0..rows {
            let Some(row) = self.render.row_data.get(y) else {
                out_rows.push(RowSnapshot {
                    text: String::new(),
                    runs: Vec::new(),
                });
                continue;
            };
            let cells = row.cells.slice();
            let raw_cells = cells.raw;
            let styles = cells.style;
            let mut text = String::new();
            let mut runs: Vec<Run> = Vec::new();
            let mut current: Option<Run> = None;

            for x in 0..cols.min(raw_cells.len()) {
                let raw = raw_cells[x];
                if raw.wide() == Wide::SpacerTail {
                    continue;
                }
                let style = styles.get(x).copied().unwrap_or_default();
                let cell_is_bg_only = !raw.has_text();
                let ch = if raw.has_grapheme() && !cells.grapheme(x).is_empty() {
                    cells
                        .grapheme(x)
                        .iter()
                        .filter_map(|&cp| char::from_u32(cp))
                        .collect::<String>()
                } else if cell_is_bg_only {
                    " ".to_owned()
                } else {
                    char::from_u32(raw.codepoint()).unwrap_or(' ').to_string()
                };

                let mut fg_rgb = style.fg(Fg {
                    default: default_fg_rgb,
                    palette,
                    bold: Some(BoldColor::Bright),
                });
                let mut bg_rgb = style.bg(&raw, palette).unwrap_or(default_bg_rgb);
                if style.flags.inverse {
                    std::mem::swap(&mut fg_rgb, &mut bg_rgb);
                }
                let mut fg = Rgb::from_vt(fg_rgb);
                let bg = Rgb::from_vt(bg_rgb);
                if style.flags.invisible {
                    fg = bg;
                }
                if style.flags.faint {
                    fg = Rgb::new(
                        ((fg.r as u16 + bg.r as u16) / 2) as u8,
                        ((fg.g as u16 + bg.g as u16) / 2) as u8,
                        ((fg.b as u16 + bg.b as u16) / 2) as u8,
                    );
                }

                let start = text.len() as u32;
                text.push_str(&ch);
                let end = text.len() as u32;
                let next = Run {
                    start,
                    end,
                    fg,
                    bg,
                    bold: style.flags.bold,
                    italic: style.flags.italic,
                    underline: style.flags.underline != rustty_vt::sgr::Underline::None,
                };
                match &mut current {
                    Some(run) if same_style(run, &next) => run.end = end,
                    Some(run) => {
                        runs.push(*run);
                        current = Some(next);
                    }
                    None => current = Some(next),
                }
            }
            if let Some(run) = current {
                runs.push(run);
            }
            out_rows.push(RowSnapshot { text, runs });
        }

        let cursor = match (
            self.render.cursor.visible,
            self.render.cursor.viewport.as_ref(),
        ) {
            (true, Some(vp)) => CursorSnapshot {
                x: vp.x,
                y: vp.y,
                visible: true,
                password_input: self.render.cursor.password_input,
            },
            _ => CursorSnapshot {
                x: 0,
                y: 0,
                visible: false,
                password_input: self.render.cursor.password_input,
            },
        };

        ScreenSnapshot {
            rows: out_rows,
            cursor,
            default_fg,
            default_bg,
            rows_count: self.render.rows,
            cols_count: self.render.cols,
        }
    }
}

fn same_style(a: &Run, b: &Run) -> bool {
    a.fg == b.fg
        && a.bg == b.bg
        && a.bold == b.bold
        && a.italic == b.italic
        && a.underline == b.underline
}

impl Drop for TerminalView {
    fn drop(&mut self) {
        self.render.deinit(Global);
        self.terminal.deinit(Global);
    }
}

/// Map a terminal style colour tag for callers/tests that want to know whether
/// a colour is explicitly set.
pub fn color_is_set(tag: ColorTag) -> bool {
    !matches!(tag, ColorTag::None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_and_cursor_are_captured() {
        let mut view = TerminalView::new(10, 2);
        view.feed(b"hello");
        let snap = view.snapshot();
        assert_eq!(snap.cols_count, 10);
        assert_eq!(snap.rows_count, 2);
        assert!(snap.rows[0].text.trim_end().starts_with("hello"));
        assert_eq!(snap.cursor.x, 5);
        assert_eq!(snap.cursor.y, 0);
        assert!(snap.cursor.visible);
    }

    #[test]
    fn ansi_colors_bold_and_cursor_move() {
        let mut view = TerminalView::new(12, 2);
        view.feed(b"\x1b[1;31mred\x1b[0m plain");
        let snap = view.snapshot();
        let row = &snap.rows[0];
        assert!(row.text.starts_with("red plain"));
        let red_run = row.runs.iter().find(|r| r.bold).expect("bold red run");
        assert_eq!(red_run.start, 0);
        assert_eq!(red_run.end, 3);
        assert_ne!(red_run.fg, red_run.bg);
        let plain_run = row.runs.iter().find(|r| r.start == 3).expect("plain run");
        assert!(!plain_run.bold);
        assert!(row.text[plain_run.start as usize..plain_run.end as usize].starts_with(" plain"));
    }

    #[test]
    fn resize_updates_view_snapshot() {
        let mut view = TerminalView::new(10, 2);
        view.resize(20, 4);
        assert_eq!(view.size(), (20, 4));
        let snap = view.snapshot();
        assert_eq!(snap.cols_count, 20);
        assert_eq!(snap.rows_count, 4);
    }
}
