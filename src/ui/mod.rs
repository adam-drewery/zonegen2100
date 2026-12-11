//! Interactive terminal UI.

mod draw;
mod options;
mod svg;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::config::{Config, Preset};
use crate::mapgen::{self, Generated};
use crate::render::ViewMode;
use crate::rng::Rng;
use options::{Opt, Row};

pub struct App {
    pub cfg: Config,
    pub preset: Preset,
    pub rows: Vec<Row>,
    /// Indices into `rows` of selectable items.
    pub items: Vec<usize>,
    pub sel: usize,
    pub editing: Option<String>,
    pub view: ViewMode,
    pub show_objects: bool,
    pub show_help: bool,
    pub current: Option<Generated>,
    pub req_id: u64,
    pub shown_id: u64,
    pub status: String,
    pub status_is_error: bool,
    /// Leave out the generation time (it changes every run), for screenshots.
    pub hide_timing: bool,
    confirm_overwrite: Option<PathBuf>,
    tx: Sender<(u64, Config)>,
    rx: Receiver<(u64, Generated)>,
    quit: bool,
}

impl App {
    fn new(cfg: Config) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<(u64, Config)>();
        let (res_tx, res_rx) = mpsc::channel::<(u64, Generated)>();
        std::thread::spawn(move || {
            while let Ok(mut req) = req_rx.recv() {
                // Skip straight to the newest request if the user is holding a key.
                while let Ok(newer) = req_rx.try_recv() {
                    req = newer;
                }
                let g = mapgen::generate(&req.1);
                if res_tx.send((req.0, g)).is_err() {
                    break;
                }
            }
        });
        let rows = options::rows();
        let items = rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| matches!(r, Row::Item(_)).then_some(i))
            .collect();
        let mut app = Self {
            cfg,
            preset: Preset::Custom,
            rows,
            items,
            sel: 0,
            editing: None,
            view: ViewMode::Terrain,
            show_objects: true,
            show_help: false,
            current: None,
            req_id: 0,
            shown_id: 0,
            status: "Welcome! ↑↓ pick an option, ←→ change it, s saves the map, ? for help.".into(),
            status_is_error: false,
            hide_timing: false,
            confirm_overwrite: None,
            tx: req_tx,
            rx: res_rx,
            quit: false,
        };
        app.regenerate();
        app
    }

    pub fn selected(&self) -> Opt {
        match self.rows[self.items[self.sel]] {
            Row::Item(o) => o,
            Row::Header(_) => unreachable!("items only index item rows"),
        }
    }

    pub fn generating(&self) -> bool {
        self.shown_id != self.req_id
    }

    fn regenerate(&mut self) {
        self.req_id += 1;
        self.confirm_overwrite = None;
        let _ = self.tx.send((self.req_id, self.cfg.clone()));
    }

    fn info(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_is_error = false;
    }

    fn error(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_is_error = true;
    }

    fn poll_results(&mut self) {
        while let Ok((id, g)) = self.rx.try_recv() {
            if id >= self.shown_id {
                self.shown_id = id;
                self.current = Some(g);
            }
        }
    }

    fn change(&mut self, d: i32) {
        let o = self.selected();
        if !o.enabled(&self.cfg) {
            self.info(format!("{} has no effect with the current settings.", o.label()));
        }
        if options::adjust(o, &mut self.cfg, &mut self.preset, d) {
            self.regenerate();
        }
    }

    fn new_seed(&mut self) {
        let mut rng = Rng::new(self.cfg.seed ^ now_nanos());
        self.cfg.seed = rng.next_u64() % 1_000_000_000;
        self.info(format!("New seed {}", self.cfg.seed));
        self.regenerate();
    }

    fn surprise(&mut self) {
        let mut rng = Rng::new(self.cfg.seed ^ now_nanos());
        self.cfg.randomize(&mut rng);
        self.preset = Preset::Custom;
        self.info("Rerolled terrain, water, oil and scavenger settings.");
        self.regenerate();
    }

    fn save(&mut self) {
        let path = crate::export::map_path(&self.cfg);
        if path.exists() && self.confirm_overwrite.as_ref() != Some(&path) {
            self.error(format!("{} exists. Press s again to overwrite.", path.display()));
            self.confirm_overwrite = Some(path);
            return;
        }
        self.confirm_overwrite = None;
        // Generate synchronously so the file always matches the current settings.
        let g = match &self.current {
            Some(g) if !self.generating() => g.clone(),
            _ => mapgen::generate(&self.cfg),
        };
        if let Err(e) = crate::export::save_map(&g, &path) {
            self.error(format!("Save failed: {e}"));
            return;
        }
        let mut extra = String::new();
        if self.cfg.save_png {
            let png = path.with_extension("png");
            match crate::render::write_png(&g, &png, 4, ViewMode::Terrain) {
                Ok(()) => extra = " (+ PNG preview)".into(),
                Err(e) => extra = format!(" (PNG failed: {e})"),
            }
        }
        crate::export::save_last(&self.cfg);
        self.info(format!("Saved {}{extra}", path.display()));
    }

    fn activate(&mut self) {
        let o = self.selected();
        match o {
            Opt::ActionSave => self.save(),
            Opt::ActionRandomize => self.surprise(),
            _ if o.is_text() => self.editing = Some(options::value(o, &self.cfg, self.preset)),
            _ => self.change(1),
        }
    }

    fn handle_edit_key(&mut self, key: KeyEvent) {
        let o = self.selected();
        let Some(buf) = self.editing.as_mut() else { return };
        match key.code {
            KeyCode::Esc => self.editing = None,
            KeyCode::Enter => {
                let text = buf.clone();
                self.editing = None;
                let before = self.cfg.clone();
                match options::set_text(o, &mut self.cfg, &text) {
                    Ok(()) => {
                        if serde_json::to_string(&before).ok() != serde_json::to_string(&self.cfg).ok() {
                            self.regenerate();
                        }
                    }
                    Err(e) => self.error(e),
                }
            }
            KeyCode::Backspace => {
                buf.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => buf.clear(),
            KeyCode::Char(c) => {
                if !o.is_numeric_text() || c.is_ascii_digit() {
                    buf.push(c);
                }
            }
            _ => {}
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if self.editing.is_some() {
            self.handle_edit_key(key);
            return;
        }
        if self.show_help {
            self.show_help = false;
            return;
        }
        let big = if key.modifiers.contains(KeyModifiers::SHIFT) { 5 } else { 1 };
        let n = self.items.len();
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => self.quit = true,
            KeyCode::Up | KeyCode::Char('k') => self.sel = (self.sel + n - 1) % n,
            KeyCode::Down | KeyCode::Char('j') => self.sel = (self.sel + 1) % n,
            KeyCode::PageUp => self.jump_section(-1),
            KeyCode::PageDown => self.jump_section(1),
            KeyCode::Home => self.sel = 0,
            KeyCode::End => self.sel = n - 1,
            KeyCode::Left | KeyCode::Char('h' | '-') => self.change(-big),
            KeyCode::Right | KeyCode::Char('l' | '+' | '=') => self.change(big),
            KeyCode::Enter | KeyCode::Char(' ') => self.activate(),
            KeyCode::Char('r') => self.new_seed(),
            KeyCode::Char('R') => self.surprise(),
            KeyCode::Char('s') => self.save(),
            KeyCode::Char('S') if key.modifiers.contains(KeyModifiers::CONTROL) => self.save(),
            KeyCode::Tab => self.view = self.view.next(),
            KeyCode::Char('o') => self.show_objects = !self.show_objects,
            KeyCode::Char('?') | KeyCode::F(1) => self.show_help = true,
            _ => {}
        }
    }

    fn jump_section(&mut self, dir: i32) {
        let row = self.items[self.sel];
        let headers: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| matches!(r, Row::Header(_)).then_some(i))
            .collect();
        let target = if dir > 0 {
            headers.iter().find(|&&h| h > row).copied()
        } else {
            let current = headers.iter().rev().find(|&&h| h < row).copied().unwrap_or(0);
            headers.iter().rev().find(|&&h| h < current).copied().or(Some(0))
        };
        if let Some(h) = target
            && let Some(pos) = self.items.iter().position(|&i| i > h)
        {
            self.sel = pos;
        }
    }
}

fn now_nanos() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
}

/// Draw the UI as it first appears, `w`×`h` cells, and save it as an SVG.
pub fn screenshot(cfg: Config, path: &std::path::Path, w: u16, h: u16) -> Result<(), String> {
    let mut app = App::new(cfg);
    app.hide_timing = true;
    let start = std::time::Instant::now();
    while app.generating() || app.current.is_none() {
        if start.elapsed() > Duration::from_secs(60) {
            return Err("map generation timed out".into());
        }
        app.poll_results();
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).map_err(|e| e.to_string())?;
    t.draw(|f| draw::draw(f, &app)).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, svg::render(t.backend().buffer())).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn run(cfg: Config) -> Result<(), String> {
    let mut app = App::new(cfg);
    let mut terminal = ratatui::init();
    let result = (|| -> std::io::Result<()> {
        while !app.quit {
            app.poll_results();
            terminal.draw(|f| draw::draw(f, &app))?;
            if event::poll(Duration::from_millis(40))?
                && let Event::Key(key) = event::read()?
                && key.kind != KeyEventKind::Release
            {
                app.handle_key(key);
            }
        }
        Ok(())
    })();
    ratatui::restore();
    crate::export::save_last(&app.cfg);
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    pub(super) fn wait(app: &mut App) {
        for _ in 0..500 {
            app.poll_results();
            if !app.generating() && app.current.is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("generation timed out");
    }

    pub(super) fn screen(app: &App, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw::draw(f, app)).unwrap();
        let buf = t.backend().buffer().clone();
        let mut s = String::new();
        for y in 0..h {
            for x in 0..w {
                s.push_str(buf[(x, y)].symbol());
            }
            s.push('\n');
        }
        s
    }

    #[test]
    fn renders_and_reacts_to_keys() {
        let mut cfg = Config::default();
        cfg.output_dir = std::env::temp_dir().join("zonegen-ui-test").display().to_string();
        let mut app = App::new(cfg);
        wait(&mut app);
        let s = screen(&app, 150, 46);
        if std::env::var_os("ZONEGEN_SHOW").is_some() {
            println!("{s}");
        }
        assert!(s.contains("Settings"));
        assert!(s.contains("Map report"));

        // Move to Players and bump it; the map regenerates with 5 players.
        let key = |c| KeyEvent::new(c, KeyModifiers::NONE);
        while app.selected() != Opt::Players {
            app.handle_key(key(KeyCode::Down));
        }
        app.handle_key(key(KeyCode::Right));
        wait(&mut app);
        assert_eq!(app.current.as_ref().unwrap().cfg.players, 5);

        // Edit the name.
        while app.selected() != Opt::Name {
            app.handle_key(key(KeyCode::Up));
        }
        app.handle_key(key(KeyCode::Enter));
        app.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        for c in "Dunes".chars() {
            app.handle_key(key(KeyCode::Char(c)));
        }
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.cfg.name, "Dunes");

        // Help overlay, preview modes, and the asymmetric section.
        app.handle_key(key(KeyCode::Char('?')));
        assert!(screen(&app, 150, 46).contains("Fairness"));
        app.handle_key(key(KeyCode::Char('x')));
        app.handle_key(key(KeyCode::Tab));
        app.handle_key(key(KeyCode::PageDown));
        while app.selected() != Opt::Asymmetric {
            app.handle_key(key(KeyCode::Down));
        }
        app.handle_key(key(KeyCode::Enter));
        wait(&mut app);
        let s = screen(&app, 150, 46);
        if std::env::var_os("ZONEGEN_SHOW").is_some() {
            println!("{s}");
        }
        assert!(s.contains('★'));
    }
}

#[cfg(test)]
mod city_ui_tests {
    use super::*;
    use crate::config::StartCity;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn city_options_are_reachable_and_reported() {
        let cfg = Config {
            cities: 3,
            start_city: StartCity::Everybody,
            output_dir: std::env::temp_dir().join("zonegen-ui-test2").display().to_string(),
            ..Config::default()
        };
        let mut app = App::new(cfg);
        tests::wait(&mut app);
        let key = |c| KeyEvent::new(c, KeyModifiers::NONE);
        // Walk down to the Cities row: its help text appears in the footer.
        let mut found = false;
        for _ in 0..80 {
            app.handle_key(key(KeyCode::Down));
            if tests::screen(&app, 150, 46).contains("Towns with a street grid") {
                found = true;
                break;
            }
        }
        assert!(found, "Cities option not found");
        app.handle_key(key(KeyCode::Right));
        tests::wait(&mut app);
        let s = tests::screen(&app, 150, 46);
        if std::env::var_os("ZONEGEN_SHOW").is_some() {
            println!("{s}");
        }
        assert!(s.contains("CITIES"));
        assert!(s.contains("Cities "), "report line");
        assert!(app.cfg.cities == 4);
    }
}
