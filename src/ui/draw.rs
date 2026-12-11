//! Rendering the TUI.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Widget, Wrap};

use super::App;
use super::options::{self, Row};
use crate::mapgen::{Generated, MarkerKind};
use crate::render::{ViewMode, marker_rgb, player_rgb, tile_rgb};

const ACCENT: Color = Color::Rgb(240, 170, 60);
const DIM: Color = Color::Rgb(110, 110, 120);

fn rgb(c: (u8, u8, u8)) -> Color {
    Color::Rgb(c.0, c.1, c.2)
}

pub fn draw(f: &mut Frame, app: &App) {
    let [title, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(10),
        Constraint::Length(3),
    ])
    .areas(f.area());

    draw_title(f, app, title);

    let [left, right] = Layout::horizontal([Constraint::Length(50), Constraint::Min(20)]).areas(body);
    draw_options(f, app, left);

    let [preview, stats] = Layout::vertical([Constraint::Min(8), Constraint::Length(9)]).areas(right);
    draw_preview(f, app, preview);
    draw_stats(f, app, stats);
    draw_footer(f, app, footer);

    if app.show_help {
        draw_help(f);
    }
}

fn draw_title(f: &mut Frame, app: &App, area: Rect) {
    let state = if app.generating() {
        Span::styled(" generating… ", Style::new().fg(Color::Black).bg(ACCENT))
    } else {
        Span::styled(" ready ", Style::new().fg(Color::Black).bg(Color::Rgb(90, 180, 90)))
    };
    let line = Line::from(vec![
        Span::styled(" ZONEGEN 2100 ", Style::new().fg(Color::Black).bg(ACCENT).bold()),
        Span::raw("  random map generator for Warzone 2100   "),
        state,
    ]);
    f.render_widget(Paragraph::new(line), area);
}

fn draw_options(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(" Settings ")
        .title_style(Style::new().fg(ACCENT).bold());
    let inner = block.inner(area);
    f.render_widget(block, area);

    let height = inner.height as usize;
    let sel_row = app.items[app.sel];
    // Keep the selection visible, preferring to show its section header.
    let mut top = 0usize;
    if sel_row + 2 > height {
        top = sel_row + 2 - height;
    }
    let label_w = 20usize;
    let value_w = (inner.width as usize).saturating_sub(label_w + 5);

    let mut lines = Vec::new();
    for (ri, row) in app.rows.iter().enumerate().skip(top).take(height) {
        match row {
            Row::Header(h) => {
                let pad = "─".repeat((inner.width as usize).saturating_sub(h.len() + 3));
                lines.push(Line::from(vec![
                    Span::styled(format!(" {h} "), Style::new().fg(ACCENT).bold()),
                    Span::styled(pad, Style::new().fg(DIM)),
                ]));
            }
            &Row::Item(o) => {
                let selected = ri == sel_row;
                let enabled = o.enabled(&app.cfg);
                let mut value = options::value(o, &app.cfg, app.preset);
                if selected && let Some(buf) = &app.editing {
                    value = format!("{buf}▏");
                }
                let value: String = if value.chars().count() > value_w {
                    let skip = value.chars().count() - value_w + 1;
                    format!("…{}", value.chars().skip(skip).collect::<String>())
                } else {
                    value
                };
                let base = if !enabled {
                    Style::new().fg(DIM)
                } else if o.is_action() {
                    Style::new().fg(ACCENT)
                } else {
                    Style::new()
                };
                let style = if selected {
                    base.bg(Color::Rgb(50, 55, 75)).add_modifier(Modifier::BOLD)
                } else {
                    base
                };
                let arrows = if selected && app.editing.is_none() && !o.is_action() { ("◂", "▸") } else { (" ", " ") };
                let marker = if selected { "›" } else { " " };
                let value_style = if selected && app.editing.is_some() {
                    style.fg(Color::Black).bg(ACCENT)
                } else if enabled {
                    style.fg(Color::Rgb(150, 200, 255))
                } else {
                    style
                };
                lines.push(Line::from(vec![
                    Span::styled(format!("{marker}{:<label_w$}", o.label()), style),
                    Span::styled(arrows.0, style.fg(ACCENT)),
                    Span::styled(format!("{value:<value_w$}"), value_style),
                    Span::styled(arrows.1, style.fg(ACCENT)),
                ]));
            }
        }
    }
    f.render_widget(Paragraph::new(lines), inner);
}

struct MapView<'a> {
    g: &'a Generated,
    mode: ViewMode,
    objects: bool,
}

impl Widget for MapView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let g = self.g;
        if area.width < 4 || area.height < 2 {
            return;
        }
        // Each terminal cell is one pixel wide and two pixels tall (▀ half blocks).
        let pw = area.width as f32;
        let ph = area.height as f32 * 2.0;
        let scale = (g.w as f32 / pw).max(g.h as f32 / ph);
        let img_w = ((g.w as f32 / scale).floor() as u16).max(1);
        let img_h = ((g.h as f32 / scale).floor() as u16).max(2);
        let ox = area.x + (area.width - img_w.min(area.width)) / 2;
        let oy = area.y + (area.height - (img_h / 2).min(area.height)) / 2;

        let mut pixels = vec![(0u8, 0u8, 0u8); img_w as usize * img_h as usize];
        for py in 0..img_h as usize {
            for px in 0..img_w as usize {
                let tx = (((px as f32 + 0.5) * scale) as usize).min(g.w - 1);
                let ty = (((py as f32 + 0.5) * scale) as usize).min(g.h - 1);
                pixels[py * img_w as usize + px] = tile_rgb(g, tx, ty, self.mode);
            }
        }
        let mut labels: Vec<(u16, u16, char, (u8, u8, u8))> = Vec::new();
        if self.objects {
            let order = [
                MarkerKind::Tree,
                MarkerKind::Boulder,
                MarkerKind::Ruin,
                MarkerKind::Drum,
                MarkerKind::ScavStructure,
                MarkerKind::Truck,
                MarkerKind::BaseStructure,
                MarkerKind::Oil,
                MarkerKind::Derrick,
            ];
            for kind in order {
                if matches!(kind, MarkerKind::Tree | MarkerKind::Boulder | MarkerKind::Ruin | MarkerKind::Truck)
                    && scale > 1.3
                {
                    continue;
                }
                for m in g.markers.iter().filter(|m| m.kind == kind) {
                    let px = (m.x / scale) as usize;
                    let py = (m.y / scale) as usize;
                    if px < img_w as usize && py < img_h as usize {
                        pixels[py * img_w as usize + px] = marker_rgb(m.kind, m.player);
                    }
                }
            }
        }
        for m in g.markers.iter().filter(|m| m.kind == MarkerKind::Start) {
            let px = (m.x / scale) as u16;
            let py = (m.y / scale) as u16 / 2;
            let p = m.player.unwrap_or(0);
            let ch = if p == 9 { '0' } else { char::from(b'1' + p as u8) };
            labels.push((px, py, ch, player_rgb(p)));
        }

        for cy in 0..(img_h / 2).min(area.height) {
            for cx in 0..img_w.min(area.width) {
                let top = pixels[(cy as usize * 2) * img_w as usize + cx as usize];
                let bot = pixels[(cy as usize * 2 + 1) * img_w as usize + cx as usize];
                if let Some(cell) = buf.cell_mut((ox + cx, oy + cy)) {
                    cell.set_char('▀').set_fg(rgb(top)).set_bg(rgb(bot));
                }
            }
        }
        for (px, py, ch, col) in labels {
            if px < img_w.min(area.width) && py < (img_h / 2).min(area.height)
                && let Some(cell) = buf.cell_mut((ox + px, oy + py))
            {
                let fg = if u32::from(col.0) + u32::from(col.1) + u32::from(col.2) > 300 { Color::Black } else { Color::White };
                cell.set_char(ch).set_fg(fg).set_bg(rgb(col)).set_style(Style::new().bold());
            }
        }
    }
}

fn draw_preview(f: &mut Frame, app: &App, area: Rect) {
    let title = match &app.current {
        Some(g) => format!(
            " {}  ·  {}×{}  ·  {} view{} ",
            g.cfg.file_stem(),
            g.w,
            g.h,
            app.view.label(),
            if app.show_objects { "" } else { " (objects hidden)" }
        ),
        None => " Preview ".into(),
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(title)
        .title_style(Style::new().fg(ACCENT).bold())
        .title_bottom(
            Line::from(" Tab: view  o: objects  r: new seed  R: surprise me ")
                .alignment(Alignment::Right)
                .style(Style::new().fg(DIM)),
        );
    let inner = block.inner(area);
    f.render_widget(block, area);
    match &app.current {
        Some(g) => f.render_widget(MapView { g, mode: app.view, objects: app.show_objects }, inner),
        None => f.render_widget(Paragraph::new("Generating first map…").alignment(Alignment::Center), inner),
    }
}

fn draw_stats(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(" Map report ")
        .title_style(Style::new().fg(ACCENT).bold());
    let inner = block.inner(area);
    f.render_widget(block, area);
    let Some(g) = &app.current else { return };
    let s = &g.stats;
    let k = |t: &str| Span::styled(t.to_string(), Style::new().fg(DIM));
    let v = |t: String| Span::styled(t, Style::new().fg(Color::White));

    let base_oil = match (s.base_oil_by_player.iter().min(), s.base_oil_by_player.iter().max()) {
        (Some(a), Some(b)) if a == b => format!("{a} in each base"),
        (Some(a), Some(b)) => format!("{a}-{b} per base"),
        _ => String::new(),
    };
    let mut oil_spans = vec![
        k("Oil "),
        v(format!("{} total, {base_oil}", s.total_oil)),
        k("  nearest per player: "),
    ];
    for (p, n) in s.oil_by_player.iter().enumerate() {
        let star = if s.favoured == Some(p) { "★" } else { "" };
        oil_spans.push(Span::styled(
            format!("{star}{}", p + 1),
            Style::new().fg(Color::Black).bg(rgb(player_rgb(p))),
        ));
        oil_spans.push(v(format!(" {n}  ")));
    }

    let reach = if s.hover_required {
        Span::styled("islands: hover units needed", Style::new().fg(Color::Rgb(120, 180, 255)))
    } else if s.connected {
        let ramps = if s.ramps_carved > 0 { format!(" ({} ramps carved)", s.ramps_carved) } else { String::new() };
        Span::styled(format!("all bases linked by land{ramps}"), Style::new().fg(Color::Rgb(120, 210, 120)))
    } else {
        Span::styled("some bases are cut off!", Style::new().fg(Color::Rgb(255, 110, 90)))
    };
    let valid = if s.problems == 0 {
        Span::styled(
            format!("valid ({} warnings)", s.warnings),
            Style::new().fg(Color::Rgb(120, 210, 120)),
        )
    } else {
        Span::styled(
            format!("{} problems, {} warnings", s.problems, s.warnings),
            Style::new().fg(Color::Rgb(255, 110, 90)),
        )
    };

    let mut first = vec![k("Symmetry "), v(s.symmetry.clone()), k("   Tileset "), v(g.cfg.tileset.wz_name().into())];
    if !app.hide_timing {
        first.extend([k("   Generated in "), v(format!("{} ms", s.millis))]);
    }
    let mut lines = vec![
        Line::from(first),
        Line::from(oil_spans),
        Line::from(vec![
            k("Scavengers "),
            v(if s.harass_camps > 0 {
                format!(
                    "{} camps + {} harassing / {} buildings",
                    s.scav_outposts - s.harass_camps,
                    s.harass_camps,
                    s.scav_structures
                )
            } else {
                format!("{} camps / {} buildings", s.scav_outposts, s.scav_structures)
            }),
            k("   Derricks "), v(s.derricks.to_string()),
            k("   Trucks "), v(s.trucks.to_string()),
            k("   Features "), v(s.features.to_string()),
        ]),
        Line::from(vec![
            k("Cities "), v(if s.cities == 0 { "none".into() } else { format!("{} with {} buildings", s.cities, s.city_buildings) }),
        ]),
        Line::from(vec![
            k("Water "), v(format!("{:.0}%", s.water_pct)),
            k("   Cliffs "), v(format!("{:.0}%", s.cliff_pct)),
            k("   Access "), reach,
            k("   Check "), valid,
        ]),
    ];
    for n in s.notes.iter().chain(s.issues.iter()).take(inner.height.saturating_sub(5) as usize) {
        lines.push(Line::from(Span::styled(format!("• {n}"), Style::new().fg(Color::Rgb(230, 200, 100)))));
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let o = app.selected();
    let help = Line::from(vec![
        Span::styled(format!(" {}: ", o.label()), Style::new().fg(ACCENT).bold()),
        Span::raw(o.help()),
    ]);
    let status_style = if app.status_is_error {
        Style::new().fg(Color::Rgb(255, 120, 100))
    } else {
        Style::new().fg(Color::Rgb(140, 220, 140))
    };
    let status = Line::from(Span::styled(format!(" {}", app.status), status_style));
    let keys = if app.editing.is_some() {
        " typing…  Enter: confirm  Esc: cancel  Ctrl+U: clear"
    } else {
        " ↑↓ select  ←→ change (Shift ×5)  Enter edit/toggle  PgUp/PgDn section  s save  r seed  R surprise  ? help  q quit"
    };
    let keys = Line::from(Span::styled(keys, Style::new().fg(DIM)));
    f.render_widget(Paragraph::new(vec![help, status, keys]), area);
}

fn draw_help(f: &mut Frame) {
    let area = f.area();
    let w = 74.min(area.width.saturating_sub(4));
    let h = 26.min(area.height.saturating_sub(2));
    let rect = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    f.render_widget(Clear, rect);
    let text = vec![
        Line::from("Keys".bold().fg(ACCENT)),
        Line::from("  ↑/↓ j/k        move between settings     PgUp/PgDn  jump section"),
        Line::from("  ←/→ h/l        change a value (hold Shift for big steps)"),
        Line::from("  Enter / Space  edit text, toggle, or run an action"),
        Line::from("  r              new random seed            R  surprise me"),
        Line::from("  s              save the map (.wz)         Tab  preview mode"),
        Line::from("  o              show/hide objects          q  quit"),
        Line::from(""),
        Line::from("Preview".bold().fg(ACCENT)),
        Line::from("  Numbers are start positions (lobby slots). ★ marks the favoured player."),
        Line::from("  Black dots: free oil   Yellow: derricks   Red: scavengers"),
        Line::from("  Orange: oil drums      Player colours: base buildings"),
        Line::from("  Passability view: green = walkable, red = cliff, blue = water."),
        Line::from(""),
        Line::from("Fairness".bold().fg(ACCENT)),
        Line::from("  Terrain and objects are mirrored by the chosen layout, so every start"),
        Line::from("  gets the same land and oil. Counts for map-wide items are rounded to"),
        Line::from("  keep that symmetry. Asymmetric mode deliberately breaks it for one"),
        Line::from("  player: pick their slot as 'Favoured player' in the game lobby."),
        Line::from(""),
        Line::from("Maps are saved as <players>c-<name>.wz in Warzone's maps folder (the default)"),
        Line::from("and show up in skirmish. See Output in the settings for where that is."),
        Line::from(""),
        Line::from("Press any key to close.".fg(DIM)),
    ];
    f.render_widget(
        Paragraph::new(text).block(
            Block::bordered()
                .border_type(BorderType::Rounded)
                .title(" Help ")
                .title_style(Style::new().fg(ACCENT).bold()),
        ),
        rect,
    );
}
