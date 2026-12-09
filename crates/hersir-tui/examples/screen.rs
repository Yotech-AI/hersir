//! Prints a screen of `hersir-tui --demo` as text, at a size and after some keys, without a terminal (ratatui's
//! TestBackend): to look at a view at a width while building it.
//!
//!   cargo run -p hersir-tui --example screen -- 120x40 l l Enter
//!
//! Keys: a character, or Enter, Esc, Tab, BackTab, Up, Down, Left, Right, PgUp, PgDn, Home, End, Space, Backspace,
//! Ctrl+<c> (`Ctrl+]` leaves the Chief's pane, `Ctrl+d` ends the demo's Chief session), Alt+<c>, Ctrl+PgDn and Ctrl+PgUp
//! (the Chief's tabs). `--chief` shows only the Chief's pane, as `hersir-tui chief`; `--session <name>` with it opens it on
//! that session (`hersir-tui chief DSO`). `--light` and `--color` (truecolor) set the colours; they don't show in text,
//! but the screen is drawn with them.
//!
//! `--pictures` draws screenshots as a terminal with pictures would (in half blocks: text can't show the real ones), so
//! Enter on a screenshot shows it in the pane instead of handing it to the system viewer.
//!
//! `--config <path>` reads a settings file as `hersir-tui --config` does (the layout, your keys, the Chief's CLI) and
//! prints the lines it would show for what is wrong in it.
//!
//! `--folder <dir>` gives the demo's projects this folder, to try `>edit` on a real one (`>edit GFW`).
//!
//! `--finder <n>` opens the fuzzy finder over n made-up file paths first (as `>edit` on a big repository), then types
//! the keys, and says how long the longest key and its draw took and when the matching was done: in a release build
//! (`cargo run --release -p hersir-tui --example screen -- 120x40 --finder 50000 s r c m a i n`) a key never waits for
//! the matching.
//!
//! `--hersir` shows the Hersir running on this computer instead (its data folder as hersir-tui finds it: set
//! HERSIR_DATA_DIR to a scratch Hersir's), without starting it. `--after <ms>` then waits that long after the keys for
//! what Hersir says changed, and prints the screen again: to see a change made meanwhile show up.
use hersir_tui::app::App;
use hersir_tui::cmdline::{CmdLine, Pick, Preview};
use hersir_tui::finder::{Finder, Item};
use hersir_tui::views::{Ctx, Reply};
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
    let mut folder = None;
    let mut finder = None;
    let mut chief = false;
    let mut session: Option<String> = None;
    let mut config_at = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--light" => mode = Mode::Light,
            "--color" => colors = Colors::TrueColor,
            "--hersir" => real = true,
            "--pictures" => pictures = true,
            "--chief" => chief = true,
            "--session" => session = args.next(),
            "--after" => after = args.next().and_then(|ms| ms.parse().ok()).map(Duration::from_millis),
            "--folder" => folder = args.next(),
            "--config" => config_at = args.next(),
            "--finder" => finder = args.next().and_then(|n| n.parse::<usize>().ok()),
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
    if let Some(path) = config_at {
        let loaded = hersir_tui::config::load(std::path::Path::new(&path));
        for line in &loaded.problems {
            eprintln!("{line}");
        }
        app.configure(loaded.settings);
    }
    if chief {
        app.chief_only_on(session.as_deref());
    }
    if pictures {
        app.data.images = Images::Draw(ratatui_image::picker::Picker::halfblocks());
    }
    if let Some(dir) = folder {
        for p in &mut app.data.projects {
            p.repo_path = Some(dir.clone());
        }
    }
    let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("a test terminal");
    let started = Instant::now();
    if let Some(n) = finder {
        app.cmd = Some(made_up(&app, n));
    }
    terminal.draw(|f| ui::draw(f, &mut app)).expect("draws");
    let mut longest = Duration::ZERO;
    for k in keys {
        let at = Instant::now();
        app.key(k);
        // what a key handed off (an editor, the system viewer) isn't done here: said instead
        if let Some(h) = app.handoff.take() {
            eprintln!("Hands off: {h:?}");
        }
        terminal.draw(|f| ui::draw(f, &mut app)).expect("draws");
        longest = longest.max(at.elapsed());
    }
    // what the finder still matches (or a folder still lists), as the program does between draws, for at most 10 s
    let until = Instant::now() + Duration::from_secs(10);
    while app.busy() && Instant::now() < until {
        let at = Instant::now();
        app.tick();
        terminal.draw(|f| ui::draw(f, &mut app)).expect("draws");
        longest = longest.max(at.elapsed());
        std::thread::sleep(Duration::from_millis(2));
    }
    if finder.is_some() {
        eprintln!("The longest key or draw took {} ms; the matching was done after {} ms.", longest.as_millis(), started.elapsed().as_millis());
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

/// The finder over `n` made-up paths (`src/part_12/module_345/file_6789.rs` and the like), as a pick.
fn made_up(app: &App, n: usize) -> CmdLine {
    let words = ["app", "src", "lib", "views", "http", "models", "tests", "resources", "jobs", "mail", "admin", "orders"];
    let ends = ["rs", "php", "ts", "tsx", "blade.php", "md", "json"];
    let items = (0..n).map(|i| {
        let path = format!("{}/{}_{}/{}_{}.{}", words[i % words.len()], words[(i / 7) % words.len()], i / 100, words[(i / 3) % words.len()], i, ends[i % ends.len()]);
        Item::new(path.clone(), path.clone(), path, "")
    }).collect();
    let pick = Pick { title: "Files".into(), prompt: ">edit ".into(), finder: Finder::new(items), then: Box::new(|_| Reply::Done), preview: Preview::None, at: None };
    let about = app.about();
    let ctx = Ctx { source: &*app.source, data: &app.data, theme: &app.theme, focused: true };
    CmdLine::pick(pick, &ctx, &about)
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
        "Backspace" => KeyCode::Backspace,
        "Ctrl+PgDn" => return KeyEvent::new(KeyCode::PageDown, KeyModifiers::CONTROL),
        "Ctrl+PgUp" => return KeyEvent::new(KeyCode::PageUp, KeyModifiers::CONTROL),
        s if s.starts_with("Alt+") && s.len() > 4 => return KeyEvent::new(KeyCode::Char(s[4..].chars().next().unwrap_or(' ')), KeyModifiers::ALT),
        s => match s.strip_prefix("Ctrl+").and_then(|c| c.chars().next()) {
            Some(c) => return KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL),
            None => KeyCode::Char(s.chars().next().unwrap_or(' ')),
        },
    };
    KeyEvent::new(code, KeyModifiers::NONE)
}
