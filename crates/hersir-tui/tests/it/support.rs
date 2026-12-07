//! What the tests share: hersir-tui on a ratatui `TestBackend` at a size, with the demo data at a fixed time, keys and the
//! mouse sent the way the terminal sends them, the screen read back as text, and text snapshots in `tests/it/snapshots/`.
use hersir_tui::app::App;
use hersir_tui::demo::DemoSource;
use hersir_tui::source::{Answer, Connection, Source, SourceError};
use hersir_tui::theme::{Colors, Mode, Theme};
use hersir_tui::ui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Cell;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use serde_json::Value;
use std::path::PathBuf;

/// The demo data's "now" in every test: its times sit where make-demo.mjs put them ("2h ago" stays 2h ago).
pub const NOW: i64 = 1_800_000_000_000;

pub fn no_color() -> Theme {
    Theme::new(Mode::Dark, Colors::Off)
}

/// hersir-tui drawn on a TestBackend.
pub struct Screen {
    pub app: App,
    pub term: Terminal<TestBackend>,
}

impl Screen {
    /// The demo data, without colour, at `w`×`h`.
    pub fn new(w: u16, h: u16) -> Screen {
        Screen::with(Box::new(DemoSource::at(NOW)), no_color(), w, h)
    }

    pub fn with(source: Box<dyn Source>, theme: Theme, w: u16, h: u16) -> Screen {
        let mut app = App::new(source, theme);
        app.data.now = NOW;
        let term = Terminal::new(TestBackend::new(w, h)).expect("a test terminal");
        let mut s = Screen { app, term };
        s.draw();
        s
    }

    pub fn draw(&mut self) {
        let app = &mut self.app;
        self.term.draw(|f| ui::draw(f, app)).expect("draws");
    }

    /// Keys by name, separated by spaces, each followed by a draw (as the program does): a character, or Enter, Esc,
    /// Tab, BackTab, Up, Down, Left, Right, PgUp, PgDn, Home, End, Space, Backspace, Ctrl+<c>, Alt+<c>.
    pub fn keys(&mut self, keys: &str) -> &mut Screen {
        for name in keys.split_whitespace() {
            self.key(key(name));
        }
        self
    }

    /// Types text into what takes it (a search), a character at a time.
    pub fn typed(&mut self, text: &str) -> &mut Screen {
        for c in text.chars() {
            self.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
        self
    }

    pub fn key(&mut self, k: KeyEvent) {
        self.app.key(k);
        if !self.app.quit {
            self.draw();
        }
    }

    pub fn mouse(&mut self, kind: MouseEventKind, x: u16, y: u16, modifiers: KeyModifiers) {
        self.app.mouse(MouseEvent { kind, column: x, row: y, modifiers });
        self.draw();
    }

    pub fn click(&mut self, x: u16, y: u16) {
        self.mouse(MouseEventKind::Down(MouseButton::Left), x, y, KeyModifiers::NONE);
        self.mouse(MouseEventKind::Up(MouseButton::Left), x, y, KeyModifiers::NONE);
    }

    /// Clicks the first place `text` shows.
    pub fn click_on(&mut self, text: &str) {
        let (x, y) = self.find(text).unwrap_or_else(|| panic!("{text:?} isn't on the screen:\n{}", self.text()));
        self.click(x, y);
    }

    pub fn resize(&mut self, w: u16, h: u16) {
        self.term.backend_mut().resize(w, h);
        self.draw();
    }

    pub fn width(&self) -> u16 {
        self.term.backend().buffer().area.width
    }

    pub fn height(&self) -> u16 {
        self.term.backend().buffer().area.height
    }

    pub fn cell(&self, x: u16, y: u16) -> &Cell {
        &self.term.backend().buffer()[(x, y)]
    }

    /// Each row as it shows, every cell's symbol (one char per column for the text hersir-tui draws).
    pub fn rows(&self) -> Vec<String> {
        (0..self.height()).map(|y| (0..self.width()).map(|x| self.cell(x, y).symbol()).collect()).collect()
    }

    /// The screen as text, each row without its trailing spaces.
    pub fn text(&self) -> String {
        self.rows().iter().map(|r| r.trim_end()).collect::<Vec<_>>().join("\n") + "\n"
    }

    pub fn row(&self, y: u16) -> String {
        self.rows()[y as usize].clone()
    }

    /// Where `needle` first shows (its first column and its row).
    pub fn find(&self, needle: &str) -> Option<(u16, u16)> {
        self.rows().iter().enumerate().find_map(|(y, row)| {
            let chars: Vec<char> = row.chars().collect();
            let n: Vec<char> = needle.chars().collect();
            (0..chars.len().saturating_sub(n.len() - 1)).find(|&x| chars[x..].starts_with(&n)).map(|x| (x as u16, y as u16))
        })
    }

    pub fn shows(&self, needle: &str) -> bool {
        self.find(needle).is_some()
    }

    #[track_caller]
    pub fn assert_shows(&self, needle: &str) {
        assert!(self.shows(needle), "{needle:?} should show:\n{}", self.text());
    }

    #[track_caller]
    pub fn assert_hides(&self, needle: &str) {
        assert!(!self.shows(needle), "{needle:?} shouldn't show:\n{}", self.text());
    }

    /// The name of the focused pane's top view.
    pub fn view(&self) -> &'static str {
        self.app.view().info().name
    }

    /// Every line of the card shown in the focused pane, from top to bottom, at this width: drawn once on a screen tall
    /// enough for all of it, then back at this size (scrolled to the top).
    pub fn whole_card(&mut self) -> Vec<String> {
        let (w, h) = (self.width(), self.height());
        self.resize(w, 1000);
        let a = self.app.areas[self.app.focus];
        let mut lines: Vec<String> = (a.y + 1..a.y + a.height)
            .map(|y| self.row(y).chars().skip(a.x as usize).take(a.width as usize).collect::<String>().trim_end().to_string())
            .collect();
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        self.resize(w, h);
        lines
    }
}

/// A key by the name `Screen::keys` takes.
pub fn key(name: &str) -> KeyEvent {
    if let Some(c) = name.strip_prefix("Ctrl+") {
        return KeyEvent::new(KeyCode::Char(c.chars().next().unwrap().to_ascii_lowercase()), KeyModifiers::CONTROL);
    }
    if let Some(c) = name.strip_prefix("Alt+") {
        return KeyEvent::new(KeyCode::Char(c.chars().next().unwrap()), KeyModifiers::ALT);
    }
    let code = match name {
        "Enter" => KeyCode::Enter,
        "Esc" => KeyCode::Esc,
        "Tab" => KeyCode::Tab,
        "BackTab" => KeyCode::BackTab,
        "Up" => KeyCode::Up,
        "Down" => KeyCode::Down,
        "Left" => KeyCode::Left,
        "Right" => KeyCode::Right,
        "PgUp" => KeyCode::PageUp,
        "PgDn" => KeyCode::PageDown,
        "Home" => KeyCode::Home,
        "End" => KeyCode::End,
        "Space" => KeyCode::Char(' '),
        "Backspace" => KeyCode::Backspace,
        s => {
            assert_eq!(s.chars().count(), 1, "not a key name: {s}");
            KeyCode::Char(s.chars().next().unwrap())
        }
    };
    // Shift comes with capitals and ?, as terminals send them
    let shift = matches!(code, KeyCode::Char(c) if c.is_ascii_uppercase() || c == '?');
    KeyEvent::new(code, if shift { KeyModifiers::SHIFT } else { KeyModifiers::NONE })
}

/// Compares `text` with `tests/it/snapshots/<name>.txt`; `HERSIR_TUI_SNAPSHOTS=update` writes it instead.
#[track_caller]
pub fn snapshot(name: &str, text: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/it/snapshots").join(format!("{name}.txt"));
    if std::env::var("HERSIR_TUI_SNAPSHOTS").as_deref() == Ok("update") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("no snapshot {}: run with HERSIR_TUI_SNAPSHOTS=update to write it", path.display()))
        .replace("\r\n", "\n");
    if want != text {
        panic!("{name} differs from {}\n--- want\n{want}--- got\n{text}", path.display());
    }
}

/// A demo answer file, as JSON.
pub fn demo_json(cmd: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("demo").join(format!("{cmd}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The demo data with some answers changed: `edit` gets each command and its answer and may change the answer, or
/// fail the command with `Err`.
pub struct Edited<F: Fn(&str, &Value, Value) -> Answer<Value>> {
    pub demo: DemoSource,
    pub edit: F,
}

impl<F: Fn(&str, &Value, Value) -> Answer<Value>> Source for Edited<F> {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        let answer = self.demo.call(cmd, args.clone())?;
        (self.edit)(cmd, &args, answer)
    }

    fn connection(&self) -> Connection {
        Connection { text: "Test data".into(), problem: false }
    }
}

pub fn edited(edit: impl Fn(&str, &Value, Value) -> Answer<Value> + 'static) -> Box<dyn Source> {
    Box::new(Edited { demo: DemoSource::at(NOW), edit })
}

pub fn fail(msg: &str) -> SourceError {
    SourceError(msg.to_string())
}
