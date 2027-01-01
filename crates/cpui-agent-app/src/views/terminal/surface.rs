//! Draw the PTY grid at native cell positions. Input goes straight to the
//! shell, including committed IME text. No local line editor or echo.
use crate::terminal::{Cell, Tab};
use cpui::{Color, Font, Key, KeyCode, Painter, Rect, Response, Sizing, Theme, Ui, t};
use cpui_agent_tools::terminal::{CellColor, Screen};

const HEIGHT: f32 = 20.0;
const LEFT: f32 = 15.0;
const TOP: f32 = 6.0;
const KEYS: &[(Key, &[u8])] = &[
    (Key::Enter, b"\r"),
    (Key::Backspace, b"\x7f"),
    (Key::Tab, b"\t"),
    (Key::Escape, b"\x1b"),
    (Key::Delete, b"\x1b[3~"),
    (Key::Insert, b"\x1b[2~"),
    (Key::Home, b"\x1b[H"),
    (Key::End, b"\x1b[F"),
    (Key::Up, b"\x1b[A"),
    (Key::Down, b"\x1b[B"),
    (Key::Right, b"\x1b[C"),
    (Key::Left, b"\x1b[D"),
    (Key::WordLeft, b"\x1b[1;5D"),
    (Key::WordRight, b"\x1b[1;5C"),
    (Key::PageUp, b"\x1b[5~"),
    (Key::PageDown, b"\x1b[6~"),
    (Key::F1, b"\x1bOP"),
    (Key::F2, b"\x1bOQ"),
    (Key::F3, b"\x1bOR"),
    (Key::F4, b"\x1bOS"),
    (Key::F5, b"\x1b[15~"),
    (Key::F6, b"\x1b[17~"),
    (Key::F7, b"\x1b[18~"),
    (Key::F8, b"\x1b[19~"),
    (Key::F9, b"\x1b[20~"),
    (Key::F10, b"\x1b[21~"),
    (Key::F11, b"\x1b[23~"),
    (Key::F12, b"\x1b[24~"),
    (Key::Copy, b"\x03"),
    (Key::SelectAll, b"\x01"),
    (Key::Cut, b"\x18"),
    (Key::Undo, b"\x1a"),
    (Key::Redo, b"\x19"),
];

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::hex((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b))
}

fn ansi(color: CellColor, theme: &Theme, default: Color) -> Color {
    match color {
        CellColor::Default => default,
        CellColor::Rgb(r, g, b) => rgb(r, g, b),
        CellColor::Idx(index @ 0..=15) => {
            // Map basic foreground colours to the active palette for readability.
            let base = match index % 8 {
                0 | 7 => theme.foreground,
                1 => theme.danger,
                2 => theme.success,
                3 => theme.warning,
                4 => theme.accent,
                5 => theme.accent.mix(theme.danger, 0.5),
                _ => theme.accent.mix(theme.success, 0.5),
            };
            if index == 8 {
                theme.muted_foreground
            } else {
                base
            }
        }
        CellColor::Idx(index @ 16..=231) => {
            let c = index - 16;
            let scale = |i: u8| if i == 0 { 0 } else { 55 + i * 40 };
            rgb(scale(c / 36), scale(c / 6 % 6), scale(c % 6))
        }
        CellColor::Idx(index) => {
            let gray = 8 + (index - 232) * 10;
            rgb(gray, gray, gray)
        }
    }
}

fn draw(p: &mut Painter<'_>, screen: &Screen, selection: Option<(Cell, Cell)>, width: f32) {
    let (w, h) = p.size();
    let (rows, cols) = screen.size();
    let font = Font::mono(14.0);
    let (bg, fg, accent, border) = {
        let t = p.theme();
        (t.surface, t.foreground, t.accent, t.border)
    };
    p.rect(Rect::new(0.0, 0.0, w, h), bg);
    for row in 0..rows.get() {
        let y = TOP + f32::from(row) * HEIGHT;
        if y + HEIGHT > h + 1.0 {
            break;
        }
        for col in 0..cols.get() {
            let x = LEFT + f32::from(col) * width;
            if x + width > w {
                break;
            }
            let Some(c) = screen.cell(row, col) else {
                continue;
            };
            if c.is_wide_continuation() {
                continue;
            }
            let selected =
                selection.is_some_and(|(a, b)| (a.min(b)..a.max(b)).contains(&(row, col)));
            let advance = if c.is_wide() { 2.0 * width } else { width };
            let mut ink = ansi(c.fgcolor(), p.theme(), fg);
            let mut paper = ansi(c.bgcolor(), p.theme(), bg);
            if c.inverse() {
                std::mem::swap(&mut ink, &mut paper);
            }
            if selected {
                paper = bg.mix(accent, 0.23);
                ink = fg;
            }
            if selected || c.inverse() || c.bgcolor() != CellColor::Default {
                p.rect(Rect::new(x, y, advance, HEIGHT), paper);
            }
            if c.dim() {
                ink = ink.mix(paper, 0.38);
            }
            if c.has_contents() && c.contents() != " " {
                let font = if c.bold() { font.bold() } else { font };
                p.text(font, (x, y + 1.0), c.contents(), ink);
            }
            if c.underline() {
                p.line(
                    (x, y + HEIGHT - 2.0),
                    (x + advance, y + HEIGHT - 2.0),
                    1.0,
                    ink,
                );
            }
        }
    }
    if screen.scrollback() > 0 {
        let cap = screen.scrollback_len().max(1) as f32;
        let track = (h - 10.0).max(20.0);
        let extent = (track * f32::from(rows.get()) / (cap + f32::from(rows.get()))).max(18.0);
        let y = 5.0 + (track - extent) * (1.0 - screen.scrollback() as f32 / cap);
        p.rounded(
            Rect::new(w - 7.0, y, 4.0, extent),
            2.0,
            border.mix(fg, 0.24),
        );
    } else if !screen.hide_cursor() {
        let (row, col) = screen.cursor_position();
        let (x, y) = (LEFT + f32::from(col) * width, TOP + f32::from(row) * HEIGHT);
        let caret = Rect::new(x, y + 1.0, 2.0, HEIGHT - 2.0);
        if let Some(ime) = p.ime() {
            let preedit = ime.preedit();
            let end = x + p.measure(font, preedit);
            if !preedit.is_empty() {
                p.rect(Rect::new(x, y, end - x, HEIGHT), bg);
                p.text(font, (x, y + 1.0), preedit, fg);
                p.line((x, y + HEIGHT - 1.0), (end, y + HEIGHT - 1.0), 1.0, accent);
            }
            p.rect(Rect::new(end, y + 1.0, 2.0, HEIGHT - 2.0), accent);
            p.ime_caret(caret);
        } else {
            p.rect(Rect::new(x, y + HEIGHT - 3.0, width, 2.0), fg.alpha(0.55));
        }
    }
}

fn keyboard(ui: &mut Ui<'_>, tab: &mut Tab, response: &Response) {
    let Some(ime) = ui.ime_on(response) else {
        return;
    };
    if !ime.preedit().is_empty() {
        return;
    }
    let text = ime.text();
    if !text.is_empty() {
        if ime.pasted()
            && (text.contains(['\r', '\n', '\x1b'])
                || text.chars().any(|c| c.is_control() && c != '\t'))
        {
            tab.take();
            tab.paste = Some(text.replace("\r\n", "\n").replace('\r', "\n"));
            return;
        }
        tab.write(text.as_bytes());
    } else if ui.key_pressed_on(response, Key::Space) {
        tab.write(b" ");
    }
    for &(key, bytes) in KEYS {
        if !ui.key_pressed_on(response, key) {
            continue;
        }
        if key == Key::Copy
            && let Some(s) = tab.selected_text()
        {
            ui.copy_text(s);
            tab.selection = None;
            return;
        }
        if ui.input().shift && matches!(key, Key::PageUp | Key::PageDown) {
            let n = usize::from(tab.live.screen().size().0.get()).saturating_sub(1);
            let offset = tab.live.screen().scrollback();
            tab.live.scroll(if key == Key::PageUp {
                offset + n
            } else {
                offset.saturating_sub(n)
            });
        } else if key == Key::Tab && ui.input().shift {
            tab.write(b"\x1b[Z");
        } else if tab.live.screen().application_cursor()
            && matches!(
                key,
                Key::Left | Key::Right | Key::Up | Key::Down | Key::End | Key::Home
            )
        {
            tab.write(&[27, b'O', bytes[2]]);
        } else {
            tab.write(bytes);
        }
        return;
    }
    for shortcut in &ui.input().shortcuts {
        if shortcut.mods.ctrl
            && !shortcut.mods.alt
            && let KeyCode::Char(c) = shortcut.key
            && c.is_ascii_alphabetic()
            && c != 'v'
        {
            tab.write(&[c.to_ascii_uppercase() as u8 - b'@']);
            break;
        }
    }
}

pub(super) fn show(ui: &mut Ui<'_>, tab: &mut Tab) {
    let width = ui.font_system().measure(Font::mono(14.0), "M").max(5.0);
    let keys: Vec<_> = KEYS.iter().map(|&(key, _)| key).collect();
    let response = ui
        .canvas(Sizing::FILL, Sizing::FILL)
        .ime()
        .keys(&keys)
        .track_pointer()
        .aria_role(cpui::accesskit::Role::MultilineTextInput)
        .aria_label(t!("terminal-screen"))
        .aria_value(tab.live.screen().contents())
        .paint(|p| draw(p, tab.live.screen(), tab.selection, width));
    let rect = response.rect();
    if rect.w > 100.0 && rect.h > 40.0 {
        let rows = ((rect.h - 2.0 * TOP) / HEIGHT).floor() as u16;
        let cols = ((rect.w - LEFT - 10.0) / width).floor() as u16;
        let previous = tab.live.screen().size();
        tab.live.resize(rows, cols);
        if tab.live.screen().size() != previous {
            // Selection cells from a wider grid may address past the new edge.
            tab.selection = None;
            tab.selecting = false;
        }
    }
    let locked = tab.paste.is_some() || tab.confirm_close;
    if tab.focus_prompt && !tab.editing && !locked {
        ui.focus(&response);
        tab.focus_prompt = false;
    }
    if locked {
        return;
    }
    if response.hovered() && ui.input().scroll.abs() > 0.0 {
        tab.wheel -= ui.input().scroll / HEIGHT;
        let dy = tab.wheel.trunc() as isize;
        tab.wheel -= dy as f32;
        let offset = tab.live.screen().scrollback().saturating_add_signed(dy);
        tab.live.scroll(offset);
        tab.selection = None;
        ui.request_repaint();
    }
    if !ui.input().down || ui.input().pressed {
        tab.selecting = false;
    }
    if let Some((x, y)) = ui.pointer() {
        let (rows, cols) = tab.live.screen().size();
        let pos = (
            (((y - rect.y - TOP) / HEIGHT).floor() as u16).min(rows.get() - 1),
            (((x - rect.x - LEFT) / width).round() as u16).min(cols.get()),
        );
        if response.hovered() && ui.input().pressed {
            tab.selecting = true;
            tab.selection = Some((pos, pos));
            tab.selection_rev = tab.live.revision();
        } else if tab.selecting
            && ui.input().down
            && let Some((_, end)) = tab.selection.as_mut()
            && *end != pos
        {
            *end = pos;
            ui.request_repaint();
        }
    }
    if response.double_clicked()
        && let Some((start, _)) = tab.selection
    {
        tab.selection = Some(((start.0, 0), (start.0, tab.live.screen().size().1.get())));
    }
    if !tab.editing {
        keyboard(ui, tab, &response);
    }
}
