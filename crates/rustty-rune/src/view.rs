//! Rune view for Rustty on Rune: tabs, split panes, terminal surface,
//! command palette, settings, about and quick terminal.

use rune::tok::{theme, type_};
use rune::{
    col, el, row, text, text_input, Color, Cx, El, Key, KeyEvent, Span, TextStyle, Tx, WheelEvent,
};

use crate::state::{
    filtered_actions, ActionKind, PaletteState, PaneId, PaneLayout, State, Tab, ACTIONS, BASE_FONT,
};
use crate::terminal::{Rgb, ScreenSnapshot};

const ACCENT: Color = Color {
    r: 0.54,
    g: 0.71,
    b: 0.98,
    a: 1.0,
};
const BG: Color = Color {
    r: 0.118,
    g: 0.118,
    b: 0.18,
    a: 1.0,
};
const CHROME: Color = Color {
    r: 0.094,
    g: 0.094,
    b: 0.145,
    a: 1.0,
};
const BORDER: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.1,
};
const MUTED: Color = Color {
    r: 0.65,
    g: 0.68,
    b: 0.78,
    a: 1.0,
};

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
    "\x1b[38;2;166;173;200mTabs are Rune elements; the terminal viewport below is drawn from\r\n",
    "rustty-vt RenderState. Each glyph sits in one terminal cell; default-background\r\n",
    "cells share the terminal fill, so no cell lattice is drawn.\x1b[0m\r\n",
    "\r\n",
    "\x1b[38;2;166;173;200m$ \x1b[0m"
)
.as_bytes();

pub fn seed_demo(state: &mut State) {
    let tab = Tab {
        title: "demo".to_owned(),
        layout: PaneLayout::Leaf(1),
        panes: {
            let mut panes = std::collections::HashMap::new();
            let mut view = crate::terminal::TerminalView::new(80, 24);
            view.feed(DEMO_ANSI);
            panes.insert(1, crate::state::Pane { view, pty: None });
            panes
        },
        focused: 1,
    };
    state.tabs = vec![tab];
    state.active = 0;
    state.spawn_shell = false;
    state.palette = None;
    state.settings_open = false;
    state.about_open = false;
    state.quick = None;
    state.settings.font_size = BASE_FONT;
    state.status = "demo scene · 80x24 · Rune UI · rustty-vt".to_owned();
}

pub fn scene_split(state: &mut State) {
    seed_demo(state);
    state.split_focused(crate::state::SplitDir::Horizontal);
    if let Some(quick) = &mut state.quick {
        let _ = quick;
    }
    // Seed the new pane with a short shell-like message.
    let focused = state.active_tab().unwrap().focused;
    if let Some(tab) = state.active_tab_mut() {
        if let Some(pane) = tab.panes.get_mut(&focused) {
            pane.view
                .feed(b"\x1b[2J\x1b[H\x1b[1;38;2;166;227;161msecond pane\x1b[0m\r\n\x1b[38;2;166;173;200mCtrl+Shift+D / E split - Ctrl+Shift+W closes\x1b[0m\r\n$ ");
        }
    }
    state.status = "split scene · 2 panes · Rune UI · rustty-vt".to_owned();
}

pub fn scene_palette(state: &mut State) {
    seed_demo(state);
    state.open_palette();
    if let Some(pal) = &mut state.palette {
        pal.query = rune::TextEdit::new("split");
        pal.selected = 0;
    }
    state.status = "command palette".to_owned();
}

pub fn scene_settings(state: &mut State) {
    seed_demo(state);
    state.settings_open = true;
    state.status = "settings".to_owned();
}

pub fn scene_quick(state: &mut State) {
    seed_demo(state);
    state.toggle_quick();
    if let Some(quick) = &mut state.quick {
        quick.pane.view.feed(
            b"\x1b[2J\x1b[H\x1b[1;38;2;249;226;175mquick terminal\x1b[0m\r\n\x1b[38;2;166;173;200mToggled with Ctrl+Shift+` or the command palette.\x1b[0m\r\n$ ",
        );
    }
    state.status = "quick terminal".to_owned();
}

fn c(rgb: Rgb) -> Color {
    Color::srgb_u8(rgb.r, rgb.g, rgb.b)
}

fn render_terminal_surface(
    snapshot: &ScreenSnapshot,
    font_size: f32,
    cell_w: f32,
    cell_h: f32,
) -> El {
    let mut surface = col()
        .key("terminal-surface")
        .w(snapshot.cols_count as f32 * cell_w + 16.0)
        .h(snapshot.rows_count as f32 * cell_h + 12.0)
        .fill(c(snapshot.default_bg))
        .pt(6.0)
        .pl(8.0)
        .selection_group(true);

    let font = TextStyle::new(font_size, 400.0).mono().lh(cell_h);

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
            .font(font)
            .color(c(snapshot.default_fg))
            .h(cell_h)
            .spans(spans)
            .span_radius(0.0)
            .selectable(true);
        surface = surface.child(row_text.key(format!("terminal-row-{y}")));
    }

    if snapshot.cursor.visible {
        let x = 8.0 + snapshot.cursor.x as f32 * cell_w;
        let y = 6.0 + snapshot.cursor.y as f32 * cell_h;
        let cursor = el()
            .key("terminal-cursor")
            .absolute(x, y)
            .size(cell_w, cell_h)
            .border(2.0, ACCENT)
            .fill(ACCENT.alpha(0.25));
        surface = surface.child(cursor);
    }

    surface
}

fn render_pane(
    state: &State,
    tab: &Tab,
    id: PaneId,
    font_size: f32,
    cell_w: f32,
    cell_h: f32,
) -> El {
    let Some(pane) = tab.panes.get(&id) else {
        return el().key(format!("pane-{id}")).w_full().h_full();
    };
    let snapshot = pane.view.snapshot();
    let bg = c(snapshot.default_bg);
    let focused = tab.focused == id;
    let _ = state;

    let mut pane_el = col()
        .key(format!("pane-{id}"))
        .role("group")
        .label(format!("Terminal pane {id}"))
        .w_full()
        .h_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .fill(bg)
        .clip_soft(0.0)
        .on_press(move |s: &mut State| s.focus_pane(id))
        .on_wheel(move |s: &mut State, ev: WheelEvent, _tx: &mut Tx| {
            if ev.dy == 0.0 {
                return false;
            }
            let lines = if ev.dy > 0.0 { 3 } else { -3 };
            s.scroll_pane(id, lines);
            true
        })
        .on_drawn_layout_tx(move |s: &mut State, rect: [f32; 4], tx: &mut Tx| {
            if rect[2] < 32.0 || rect[3] < 32.0 {
                return;
            }
            let cols = (((rect[2] - 16.0) / cell_w).floor().max(10.0)) as u16;
            let rows = (((rect[3] - 12.0) / cell_h).floor().max(2.0)) as u16;
            if s.resize_pane(id, cols, rows) {
                s.pending_commit = true;
                tx.request_poll();
            }
        })
        .child(render_terminal_surface(
            &snapshot, font_size, cell_w, cell_h,
        ));

    if focused {
        pane_el = pane_el.border(1.0, ACCENT);
    }
    pane_el
}

fn render_layout(
    state: &State,
    tab: &Tab,
    node: &PaneLayout,
    font_size: f32,
    cell_w: f32,
    cell_h: f32,
) -> El {
    match node {
        PaneLayout::Leaf(id) => render_pane(state, tab, *id, font_size, cell_w, cell_h),
        PaneLayout::Split {
            dir,
            ratio,
            first,
            second,
        } => {
            let a = render_layout(state, tab, first, font_size, cell_w, cell_h);
            let b = render_layout(state, tab, second, font_size, cell_w, cell_h);
            match dir {
                crate::state::SplitDir::Horizontal => row()
                    .w_full()
                    .h_full()
                    .grow(1.0)
                    .min_w(0.0)
                    .min_h(0.0)
                    .child(col().grow(*ratio).h_full().min_w(0.0).min_h(0.0).child(a))
                    .child(
                        col()
                            .grow(1.0 - *ratio)
                            .h_full()
                            .min_w(0.0)
                            .min_h(0.0)
                            .child(b),
                    ),
                crate::state::SplitDir::Vertical => col()
                    .w_full()
                    .h_full()
                    .grow(1.0)
                    .min_w(0.0)
                    .min_h(0.0)
                    .child(row().grow(*ratio).w_full().min_w(0.0).min_h(0.0).child(a))
                    .child(
                        row()
                            .grow(1.0 - *ratio)
                            .w_full()
                            .min_w(0.0)
                            .min_h(0.0)
                            .child(b),
                    ),
            }
        }
    }
}

fn toolbar_button(
    key: &'static str,
    glyph: &'static str,
    label: &'static str,
    action: ActionKind,
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(28.0)
        .px(8.0)
        .items_center()
        .radius(7.0)
        .fill(Color::srgb_u8(30, 30, 46))
        .hover(Color::srgb_u8(49, 50, 68))
        .on_press(move |s: &mut State, tx: &mut Tx| s.apply_action(action, tx))
        .child(text(glyph).font(type_::LABEL).color(Color::WHITE))
}

fn palette_overlay(state: &State, pal: &PaletteState, ww: f32, wh: f32) -> El {
    let t = theme(true);
    let filtered = filtered_actions(&pal.query.text);
    let field = text_input(&pal.query, type_::BODY.lh(24.0))
        .key("palette-query")
        .label("Search commands")
        .single_line()
        .autofocus()
        .grow(1.0)
        .color(t.text)
        .placeholder("Type a command…", t.text_secondary)
        .on_edit(|s: &mut State| &mut s.palette.as_mut().expect("palette").query)
        .on_input_key(|s: &mut State, ev: &KeyEvent, _tx: &mut Tx| {
            if matches!(&ev.key, Key::Escape) {
                s.palette = None;
                return true;
            }
            let len = s.filtered_palette().len();
            let Some(p) = s.palette.as_mut() else {
                return false;
            };
            match &ev.key {
                Key::Down if len > 0 => {
                    p.selected = (p.selected + 1) % len;
                    true
                }
                Key::Up if len > 0 => {
                    p.selected = (p.selected + len - 1) % len;
                    true
                }
                _ => false,
            }
        })
        .on_input_change(|s: &mut State, _| {
            if let Some(p) = &mut s.palette {
                p.selected = 0;
            }
        })
        .on_submit(|s: &mut State, tx: &mut Tx| s.run_palette_selected(tx));

    let mut panel = col()
        .key("palette-panel")
        .w(560.0)
        .radius(12.0)
        .fill(t.card)
        .border(1.0, BORDER)
        .padding(12.0)
        .gap(8.0)
        .child(
            row()
                .h(40.0)
                .items_center()
                .gap(8.0)
                .child(text("⌘").font(type_::TITLE.lh(22.0)).color(MUTED))
                .child(field),
        );

    if filtered.is_empty() {
        panel = panel.child(
            text("No matching commands")
                .font(type_::BODY)
                .color(MUTED)
                .px(8.0)
                .py(10.0),
        );
    } else {
        let mut list = col().gap(2.0);
        for (rank, idx) in filtered.iter().enumerate().take(12) {
            let action = &ACTIONS[*idx];
            let selected = rank == pal.selected;
            let idx = *idx;
            let item = row()
                .key(format!("palette-item-{rank}"))
                .role("option")
                .label(action.label)
                .w_full()
                .h(34.0)
                .px(10.0)
                .items_center()
                .justify_between()
                .radius(7.0)
                .fill(if selected {
                    ACCENT.alpha(0.75)
                } else {
                    Color::TRANSPARENT
                })
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.palette = None;
                    s.apply_action(ACTIONS[idx].kind, tx);
                })
                .child(text(action.label).font(type_::BODY).color(if selected {
                    Color::WHITE
                } else {
                    t.text
                }))
                .child(text(action.hint).font(type_::LABEL).color(if selected {
                    Color::WHITE.alpha(0.85)
                } else {
                    MUTED
                }));
            list = list.child(item);
        }
        panel = panel.child(list);
    }

    let _ = state;
    el().key("palette-scrim")
        .absolute(0.0, 0.0)
        .size(ww, wh)
        .fill(Color::BLACK.alpha(0.45))
        .center()
        .modal::<State>(true, |s| s.palette = None)
        .child(panel)
}

fn settings_overlay(state: &State, ww: f32, wh: f32) -> El {
    let t = theme(true);
    let font = state.settings.font_size;
    let row_font = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(
            col()
                .gap(2.0)
                .child(text("Font size").font(type_::TITLE).color(t.text))
                .child(
                    text("Terminal text size in points; panes reflow to fit")
                        .font(type_::LABEL)
                        .color(MUTED),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(6.0)
                .child(
                    el().key("font-smaller")
                        .role("button")
                        .label("Decrease font size")
                        .focusable(true)
                        .size(30.0, 30.0)
                        .center()
                        .radius(7.0)
                        .fill(Color::srgb_u8(30, 30, 46))
                        .on_press(|s: &mut State, tx: &mut Tx| {
                            s.apply_action(ActionKind::FontSmaller, tx)
                        })
                        .child(text("−").font(type_::TITLE).color(t.text)),
                )
                .child(
                    text(format!("{font:.0} pt"))
                        .font(type_::BODY)
                        .color(t.text)
                        .w(56.0)
                        .align(rune::Align::Center),
                )
                .child(
                    el().key("font-bigger")
                        .role("button")
                        .label("Increase font size")
                        .focusable(true)
                        .size(30.0, 30.0)
                        .center()
                        .radius(7.0)
                        .fill(Color::srgb_u8(30, 30, 46))
                        .on_press(|s: &mut State, tx: &mut Tx| {
                            s.apply_action(ActionKind::FontBigger, tx)
                        })
                        .child(text("+").font(type_::TITLE).color(t.text)),
                )
                .child(
                    el().key("font-reset")
                        .role("button")
                        .label("Reset font size")
                        .focusable(true)
                        .px(10.0)
                        .h(30.0)
                        .items_center()
                        .radius(7.0)
                        .fill(Color::srgb_u8(30, 30, 46))
                        .on_press(|s: &mut State, tx: &mut Tx| {
                            s.apply_action(ActionKind::FontReset, tx)
                        })
                        .child(text("Reset").font(type_::LABEL).color(t.text)),
                ),
        );

    let shell = text_input(&state.settings.shell, type_::BODY)
        .key("settings-shell")
        .label("Shell for new tabs")
        .single_line()
        .w_full()
        .h(36.0)
        .px(10.0)
        .radius(7.0)
        .fill(Color::srgb_u8(24, 24, 37))
        .border(1.0, BORDER)
        .color(t.text)
        .placeholder("/bin/sh (uses $SHELL when empty)", t.text_secondary)
        .on_edit(|s: &mut State| &mut s.settings.shell);

    let panel = col()
        .key("settings-panel")
        .w(520.0)
        .radius(12.0)
        .fill(t.card)
        .border(1.0, BORDER)
        .padding(16.0)
        .gap(14.0)
        .child(
            row().w_full().items_center().justify_between()
                .child(text("Settings").font(type_::TITLE.lh(22.0)).color(t.text))
                .child(
                    el()
                        .key("settings-close")
                        .role("button")
                        .label("Close settings")
                        .focusable(true)
                        .px(8.0)
                        .h(26.0)
                        .items_center()
                        .radius(6.0)
                        .fill(Color::srgb_u8(30, 30, 46))
                        .on_press(|s: &mut State| s.toggle_settings())
                        .child(text("Done").font(type_::LABEL).color(t.text)),
                ),
        )
        .child(el().h(1.0).w_full().fill(BORDER))
        .child(row_font)
        .child(
            col().w_full().gap(6.0)
                .child(text("Shell").font(type_::TITLE).color(t.text))
                .child(shell),
        )
        .child(el().h(1.0).w_full().fill(BORDER))
        .child(
            col().w_full().gap(4.0)
                .child(text("Keyboard").font(type_::TITLE).color(t.text))
                .child(
                    text("Ctrl+Shift+T new tab · W close pane · D split right · E split down")
                        .font(type_::LABEL)
                        .color(MUTED),
                )
                .child(
                    text("Ctrl+Shift+P command palette · , settings · ` quick terminal · ] / [ panes")
                        .font(type_::LABEL)
                        .color(MUTED),
                )
                .child(
                    text("Shift+PageUp/PageDown or wheel scrolls scrollback · select text to copy")
                        .font(type_::LABEL)
                        .color(MUTED),
                ),
        );

    el().key("settings-scrim")
        .absolute(0.0, 0.0)
        .size(ww, wh)
        .fill(Color::BLACK.alpha(0.45))
        .center()
        .modal::<State>(true, |s| s.settings_open = false)
        .child(panel)
}

fn about_overlay(ww: f32, wh: f32) -> El {
    let t = theme(true);
    let panel = col()
        .key("about-panel")
        .w(460.0)
        .radius(12.0)
        .fill(t.card)
        .border(1.0, BORDER)
        .padding(18.0)
        .gap(10.0)
        .child(text("Rustty on Rune").font(type_::TITLE.lh(22.0)).color(t.text))
        .child(
            text(format!("Rustty {}", env!("CARGO_PKG_VERSION")))
                .font(type_::BODY)
                .color(MUTED),
        )
        .child(
            text("UI: Rune (pinned e03219e4b) · Terminal: rustty-vt · PTY: rustty-os")
                .font(type_::LABEL)
                .color(MUTED),
        )
        .child(
            text("Phase 2 Rune UI: tabs, split panes, command palette, settings, quick terminal, scrollback and selectable terminal text.")
                .font(type_::BODY)
                .color(t.text)
                .wrap(),
        )
        .child(
            row().w_full().justify_end().child(
                el()
                    .key("about-close")
                    .role("button")
                    .label("Close about")
                    .focusable(true)
                    .px(10.0)
                    .h(28.0)
                    .items_center()
                    .radius(7.0)
                    .fill(Color::srgb_u8(30, 30, 46))
                    .on_press(|s: &mut State| s.toggle_about())
                    .child(text("Close").font(type_::LABEL).color(t.text)),
            ),
        );

    el().key("about-scrim")
        .absolute(0.0, 0.0)
        .size(ww, wh)
        .fill(Color::BLACK.alpha(0.45))
        .center()
        .modal::<State>(true, |s| s.about_open = false)
        .child(panel)
}

fn quick_overlay(state: &State, font_size: f32, cell_w: f32, cell_h: f32) -> Option<El> {
    let quick = state.quick.as_ref()?;
    let snapshot = quick.pane.view.snapshot();
    let bg = c(snapshot.default_bg);
    let surface = render_terminal_surface(&snapshot, font_size, cell_w, cell_h);
    Some(
        col()
            .key("quick-terminal")
            .role("dialog")
            .label("Quick terminal")
            .absolute(0.0, 36.0)
            .w_full()
            .h(268.0)
            .fill(bg)
            .border(1.0, ACCENT)
            .on_drawn_layout_tx(move |s: &mut State, rect: [f32; 4], tx: &mut Tx| {
                if rect[2] < 32.0 || rect[3] < 32.0 {
                    return;
                }
                let cols = (((rect[2] - 16.0) / cell_w).floor().max(10.0)) as u16;
                let rows = (((rect[3] - 36.0 - 12.0) / cell_h).floor().max(2.0)) as u16;
                if s.resize_quick(cols, rows) {
                    s.pending_commit = true;
                    tx.request_poll();
                }
            })
            .child(
                row()
                    .w_full()
                    .h(28.0)
                    .px(10.0)
                    .items_center()
                    .justify_between()
                    .fill(CHROME)
                    .child(text("Quick terminal").font(type_::LABEL).color(MUTED))
                    .child(
                        el().key("quick-terminal-close")
                            .role("button")
                            .label("Hide quick terminal")
                            .focusable(true)
                            .px(6.0)
                            .radius(5.0)
                            .on_press(|s: &mut State| s.close_quick())
                            .child(text("×").font(type_::LABEL).color(t_text())),
                    ),
            )
            .child(surface),
    )
}

fn t_text() -> Color {
    Color::srgb_u8(205, 214, 244)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = theme(true);
    let (ww, wh) = cx.window_size();
    let font_size = s.settings.font_size;
    let (cell_w, cell_h) = s.settings.cell_size();

    let mut tab_bar = row()
        .key("tab-bar")
        .w_full()
        .h(36.0)
        .px(6.0)
        .gap(4.0)
        .items_center()
        .fill(CHROME);

    for (i, tab) in s.tabs.iter().enumerate() {
        let active = i == s.active;
        let title = tab.title.clone();
        let title_text = if tab.panes.len() > 1 {
            format!("{title} · {} panes", tab.panes.len())
        } else {
            title
        };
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
            .child(text(title_text).font(type_::LABEL).color(if active {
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
                    .child(text("×").font(type_::LABEL).color(t.text_secondary)),
            );
        tab_bar = tab_bar.child(tab_el);
    }

    tab_bar = tab_bar
        .child(
            el().key("tab-new")
                .role("button")
                .label("New tab")
                .focusable(true)
                .px(8.0)
                .h(28.0)
                .items_center()
                .radius(7.0)
                .fill(Color::srgb_u8(30, 30, 46))
                .on_press(|s: &mut State| s.new_tab())
                .child(text("+").font(type_::TITLE).color(t.text)),
        )
        .child(el().grow(1.0).h(1.0))
        .child(toolbar_button(
            "toolbar-split-right",
            "◫",
            "Split right",
            ActionKind::SplitRight,
        ))
        .child(toolbar_button(
            "toolbar-split-down",
            "⊟",
            "Split down",
            ActionKind::SplitDown,
        ))
        .child(
            el().key("toolbar-palette-btn")
                .role("button")
                .label("Command palette")
                .focusable(true)
                .h(28.0)
                .px(8.0)
                .items_center()
                .radius(7.0)
                .fill(Color::srgb_u8(30, 30, 46))
                .on_press(|s: &mut State| s.open_palette())
                .child(text("⌘").font(type_::LABEL).color(Color::WHITE)),
        )
        .child(toolbar_button(
            "toolbar-quick",
            "▾",
            "Quick terminal",
            ActionKind::ToggleQuickTerminal,
        ))
        .child(toolbar_button(
            "toolbar-settings",
            "⚙",
            "Settings",
            ActionKind::ToggleSettings,
        ));

    let body = if let Some(tab) = s.active_tab() {
        col()
            .key("terminal-body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .fill(BG)
            .child(render_layout(
                s,
                tab,
                &tab.layout,
                font_size,
                cell_w,
                cell_h,
            ))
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
        .fill(CHROME)
        .child(
            text(s.status.clone())
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .child(
            text("Ctrl+Shift+P palette · D split · ` quick · , settings")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );

    let mut root = col()
        .key("app-root")
        .w_full()
        .h_full()
        .fill(t.bg)
        .on_paste(|s: &mut State, text: &str, _tx: &mut Tx| {
            s.write_focused(text.as_bytes());
        })
        .child(tab_bar)
        .child(body)
        .child(footer);

    if let Some(quick) = quick_overlay(s, font_size, cell_w, cell_h) {
        root = root.child(quick);
    }
    if let Some(pal) = &s.palette {
        root = root.child(palette_overlay(s, pal, ww, wh));
    }
    if s.settings_open {
        root = root.child(settings_overlay(s, ww, wh));
    }
    if s.about_open {
        root = root.child(about_overlay(ww, wh));
    }
    root
}

#[cfg(test)]
mod tests {

    #[test]
    fn seed_demo_has_demo_tab_and_message() {
        let state = crate::state::demo_state();
        let tab = state.active_tab().unwrap();
        assert_eq!(tab.title, "demo");
        let snap = tab.panes.get(&1).unwrap().view.snapshot();
        assert!(snap.rows[0].text.starts_with("rustty on rune"));
        assert!(snap
            .rows
            .iter()
            .any(|r| r.text.contains("terminal viewport below")));
        assert!(!snap.rows.iter().any(|r| r.text.contains("grid below")));
    }
}
