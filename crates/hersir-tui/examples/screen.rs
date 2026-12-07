//! Prints a screen of `hersir-tui --demo` as text, at a size and after some keys, without a terminal (ratatui's
//! TestBackend): to look at a view at a width while building it.
//!
//!   cargo run -p hersir-tui --example screen -- 120x40 l l Enter
//!
//! Keys: a character, or Enter, Esc, Tab, BackTab, Up, Down, Left, Right, PgUp, PgDn, Home, End, Space. `--light` and
//! `--color` (truecolor) set the colours; they don't show in text, but the screen is drawn with them.
//!
//! `--pictures` draws screenshots as a terminal with pictures would (in half blocks: text can't show the real ones), so
//! Enter on a screenshot shows it in the pane instead of handing it to the system viewer.
//!
//! `--hersir` shows the Hersir running on this computer instead (its data folder as hersir-tui finds it: set
//! HERSIR_DATA_DIR to a scratch Hersir's), without starting it. `--after <ms>` then waits that long after the keys for
//! what Hersir says changed, and prints the screen again: to see a change made meanwhile show up.
use hersir_tui::app::App;
use hersir_tui::demo::DemoSource;
use hersir_tui::hersir::{self, Options, Stop};
use hersir_tui::images::Images;
use hersir_tui::source::Source;
use hersir_tui::theme::{Colors, Mode, Theme};
use hersir_tui::ui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let size = args.next().unwrap_or_else(|| "120x40".into());
    let (w, h) = size.split_once('x').map(|(w, h)| (w.parse().unwrap_or(120), h.parse().unwrap_or(40))).unwrap_or((120, 40));
    let mut mode = Mode::Dark;
    let mut colors = Colors::Off;
    let mut keys = Vec::new();
    let mut real = false;
    let mut after = None;
    let mut pictures = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--light" => mode = Mode::Light,
            "--color" => colors = Colors::TrueColor,
            "--hersir" => real = true,
            "--pictures" => pictures = true,
            "--after" => after = args.next().and_then(|ms| ms.parse().ok()).map(Duration::from_millis),
            k => keys.push(key(k)),
        }
    }
    let (tx, rx) = mpsc::channel();
    let source: Box<dyn Source> = if real {
        if let Some(why) = hersir::debug_guard() {
            eprintln!("{why}");
            std::process::exit(2);
        }
        let options = Options { start: false, ..Options::from_env() };
        match hersir::open(options, &|s| eprintln!("{s}"), move |live| {
            let _ = tx.send(live);
        }) {
            Ok(s) => Box::new(s),
            Err(Stop(why)) => {
                eprintln!("{why}");
                std::process::exit(1);
            }
        }
    } else {
        Box::new(DemoSource::new())
    };
    let mut app = App::new(source, Theme::new(mode, colors));
    if pictures {
        app.data.images = Images::Draw(ratatui_image::picker::Picker::halfblocks());
    }
    let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("a test terminal");
    terminal.draw(|f| ui::draw(f, &mut app)).expect("draws");
    for k in keys {
        app.key(k);
        // what a key handed off (an editor, the system viewer) isn't done here: said instead
        if let Some(h) = app.handoff.take() {
            eprintln!("Hands off: {h:?}");
        }
        terminal.draw(|f| ui::draw(f, &mut app)).expect("draws");
    }
    print(&terminal);
    if let Some(after) = after {
        let until = Instant::now() + after;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(live) => app.live(live),
                Err(_) => break,
            }
        }
        app.refresh();
        terminal.draw(|f| ui::draw(f, &mut app)).expect("draws");
        println!("--- after {} ms ---", after.as_millis());
        print(&terminal);
    }
}

fn print(terminal: &Terminal<TestBackend>) {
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
