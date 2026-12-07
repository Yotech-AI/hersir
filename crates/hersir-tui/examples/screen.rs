//! Prints a screen of `hersir-tui --demo` as text, at a size and after some keys, without a terminal (ratatui's
//! TestBackend): to look at a view at a width while building it.
//!
//!   cargo run -p hersir-tui --example screen -- 120x40 l l Enter
//!
//! Keys: a character, or Enter, Esc, Tab, BackTab, Up, Down, Left, Right, PgUp, PgDn, Home, End, Space. `--light` and
//! `--color` (truecolor) set the colours; they don't show in text, but the screen is drawn with them.
use hersir_tui::app::App;
use hersir_tui::demo::DemoSource;
use hersir_tui::theme::{Colors, Mode, Theme};
use hersir_tui::ui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn main() {
    let mut args = std::env::args().skip(1);
    let size = args.next().unwrap_or_else(|| "120x40".into());
    let (w, h) = size.split_once('x').map(|(w, h)| (w.parse().unwrap_or(120), h.parse().unwrap_or(40))).unwrap_or((120, 40));
    let mut mode = Mode::Dark;
    let mut colors = Colors::Off;
    let mut keys = Vec::new();
    for a in args {
        match a.as_str() {
            "--light" => mode = Mode::Light,
            "--color" => colors = Colors::TrueColor,
            k => keys.push(key(k)),
        }
    }
    let mut app = App::new(Box::new(DemoSource::new()), Theme::new(mode, colors));
    let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("a test terminal");
    terminal.draw(|f| ui::draw(f, &mut app)).expect("draws");
    for k in keys {
        app.key(k);
        terminal.draw(|f| ui::draw(f, &mut app)).expect("draws");
    }
    let buf = terminal.backend().buffer();
    for y in 0..buf.area.height {
        let mut line = String::new();
        for x in 0..buf.area.width {
            line.push_str(buf[(x, y)].symbol());
        }
        println!("{}", line.trim_end());
    }
}

fn key(name: &str) -> KeyEvent {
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
        s => KeyCode::Char(s.chars().next().unwrap_or(' ')),
    };
    KeyEvent::new(code, KeyModifiers::NONE)
}
