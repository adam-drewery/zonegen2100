//! Render a ratatui buffer as an SVG "screenshot".
//!
//! Text is drawn as text, but the block characters of the map preview and
//! the box-drawing lines of the panels are drawn as shapes, so the picture
//! looks the same whatever monospace font the viewer has.

use std::fmt::Write;

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

/// Cell size in pixels.
const CW: f32 = 9.0;
const CH: f32 = 19.0;
const FONT: f32 = 15.0;

const BG: (u8, u8, u8) = (24, 24, 30);
const FG: (u8, u8, u8) = (215, 215, 220);

fn rgb(c: Color, default: (u8, u8, u8)) -> (u8, u8, u8) {
    match c {
        Color::Reset => default,
        Color::Black => (24, 24, 30),
        Color::Red => (224, 108, 117),
        Color::Green => (152, 195, 121),
        Color::Yellow => (229, 192, 123),
        Color::Blue => (97, 175, 239),
        Color::Magenta => (198, 120, 221),
        Color::Cyan => (86, 182, 194),
        Color::Gray => (171, 178, 191),
        Color::DarkGray => (92, 99, 112),
        Color::LightRed => (240, 140, 150),
        Color::LightGreen => (180, 220, 150),
        Color::LightYellow => (240, 215, 150),
        Color::LightBlue => (140, 200, 250),
        Color::LightMagenta => (220, 160, 240),
        Color::LightCyan => (130, 210, 220),
        Color::White => (240, 240, 245),
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Indexed(i) => indexed(i),
    }
}

/// The xterm 256-colour palette.
fn indexed(i: u8) -> (u8, u8, u8) {
    const BASE: [Color; 16] = [
        Color::Black, Color::Red, Color::Green, Color::Yellow, Color::Blue, Color::Magenta, Color::Cyan, Color::Gray,
        Color::DarkGray, Color::LightRed, Color::LightGreen, Color::LightYellow, Color::LightBlue,
        Color::LightMagenta, Color::LightCyan, Color::White,
    ];
    match i {
        0..=15 => rgb(BASE[i as usize], FG),
        16..=231 => {
            let k = i - 16;
            let v = |n: u8| if n == 0 { 0 } else { 55 + n * 40 };
            (v(k / 36), v(k / 6 % 6), v(k % 6))
        }
        _ => {
            let g = 8 + (i - 232) * 10;
            (g, g, g)
        }
    }
}

fn hex(c: (u8, u8, u8)) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Which edges of the cell a box-drawing character joins (up, right,
/// down, left).
fn box_arms(s: &str) -> Option<[bool; 4]> {
    Some(match s {
        "─" | "━" | "═" => [false, true, false, true],
        "│" | "┃" | "║" => [true, false, true, false],
        "╭" | "┌" | "╔" => [false, true, true, false],
        "╮" | "┐" | "╗" => [false, false, true, true],
        "╰" | "└" | "╚" => [true, true, false, false],
        "╯" | "┘" | "╝" => [true, false, false, true],
        "├" => [true, true, true, false],
        "┤" => [true, false, true, true],
        "┬" => [false, true, true, true],
        "┴" => [true, true, false, true],
        "┼" => [true, true, true, true],
        _ => return None,
    })
}

struct Cell {
    sym: String,
    fg: (u8, u8, u8),
    bg: (u8, u8, u8),
    bold: bool,
}

pub fn render(buf: &Buffer) -> String {
    let (w, h) = (buf.area.width as usize, buf.area.height as usize);
    let cells: Vec<Vec<Cell>> = (0..h)
        .map(|y| {
            (0..w)
                .map(|x| {
                    let c = &buf[(x as u16, y as u16)];
                    let (mut fg, mut bg) = (rgb(c.fg, FG), rgb(c.bg, BG));
                    if c.modifier.contains(Modifier::REVERSED) {
                        std::mem::swap(&mut fg, &mut bg);
                    }
                    if c.modifier.contains(Modifier::DIM) {
                        fg = ((fg.0 as u16 * 2 / 3) as u8, (fg.1 as u16 * 2 / 3) as u8, (fg.2 as u16 * 2 / 3) as u8);
                    }
                    Cell { sym: c.symbol().to_string(), fg, bg, bold: c.modifier.contains(Modifier::BOLD) }
                })
                .collect()
        })
        .collect();

    let (pw, ph) = (w as f32 * CW, h as f32 * CH);
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{pw}" height="{ph}" viewBox="0 0 {pw} {ph}" shape-rendering="crispEdges">"#
    );
    let _ = write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, hex(BG));

    // Backgrounds, as runs of one colour, plus the block characters.
    for (y, row) in cells.iter().enumerate() {
        let py = y as f32 * CH;
        let mut x = 0;
        while x < w {
            let c = &row[x];
            let mut end = x + 1;
            while end < w && row[end].bg == c.bg {
                end += 1;
            }
            if c.bg != BG {
                let _ = write!(
                    out,
                    r#"<rect x="{}" y="{py}" width="{}" height="{CH}" fill="{}"/>"#,
                    x as f32 * CW,
                    (end - x) as f32 * CW,
                    hex(c.bg)
                );
            }
            x = end;
        }
        for (x, c) in row.iter().enumerate() {
            let px = x as f32 * CW;
            let block = match c.sym.as_str() {
                "▀" => Some((0.0, 0.5)),
                "▄" => Some((0.5, 0.5)),
                "█" => Some((0.0, 1.0)),
                _ => None,
            };
            if let Some((top, frac)) = block {
                let _ = write!(
                    out,
                    r#"<rect x="{px}" y="{}" width="{CW}" height="{}" fill="{}"/>"#,
                    py + top * CH,
                    frac * CH,
                    hex(c.fg)
                );
            }
        }
    }

    // Panel borders.
    let _ = write!(out, r#"<g stroke-width="1.2" fill="none">"#);
    for (y, row) in cells.iter().enumerate() {
        for (x, c) in row.iter().enumerate() {
            if let Some(arms) = box_arms(&c.sym) {
                let (cx, cy) = (x as f32 * CW + CW / 2.0, y as f32 * CH + CH / 2.0);
                let ends = [(cx, y as f32 * CH), (x as f32 * CW + CW, cy), (cx, y as f32 * CH + CH), (x as f32 * CW, cy)];
                let mut d = String::new();
                for (k, &(ex, ey)) in ends.iter().enumerate() {
                    if arms[k] {
                        let _ = write!(d, "M{cx} {cy}L{ex} {ey}");
                    }
                }
                let _ = write!(out, r#"<path d="{d}" stroke="{}"/>"#, hex(c.fg));
            }
        }
    }
    out.push_str("</g>");

    // Text, as runs of one colour and weight. Each run is stretched to its
    // cells so it lines up with everything else.
    let _ = write!(
        out,
        r#"<g font-family="DejaVu Sans Mono, Menlo, Consolas, monospace" font-size="{FONT}" xml:space="preserve">"#
    );
    for (y, row) in cells.iter().enumerate() {
        let base = y as f32 * CH + CH * 0.75;
        let mut x = 0;
        while x < w {
            let plain = |c: &Cell| box_arms(&c.sym).is_none() && !matches!(c.sym.as_str(), "▀" | "▄" | "█");
            if !plain(&row[x]) {
                x += 1;
                continue;
            }
            let (fg, bold) = (row[x].fg, row[x].bold);
            let mut end = x;
            let mut text = String::new();
            while end < w && plain(&row[end]) && row[end].fg == fg && row[end].bold == bold {
                text.push_str(if row[end].sym.is_empty() { "" } else { &row[end].sym });
                end += 1;
            }
            let trimmed = text.trim_end();
            if !trimmed.trim().is_empty() {
                let lead = trimmed.chars().take_while(|c| *c == ' ').count();
                let body = &trimmed[lead..];
                let len = body.chars().count();
                let _ = write!(
                    out,
                    r#"<text x="{}" y="{base}" fill="{}"{} textLength="{}" lengthAdjust="spacingAndGlyphs">{}</text>"#,
                    (x + lead) as f32 * CW,
                    hex(fg),
                    if bold { r#" font-weight="bold""# } else { "" },
                    len as f32 * CW,
                    escape(body)
                );
            }
            x = end;
        }
    }
    out.push_str("</g></svg>\n");
    out
}
