//! The `hersir-tui` program. Card 14 makes `hersir` start it.
//!
//! Without `--demo` it connects to the Hersir on this computer (`hersir::open`), starting it in the background when it
//! doesn't run; what it waits for and why it can't go on print in the terminal as it is, before the screen is
//! hersir-tui's. Then one loop takes the terminal's keys, the mouse and resizes (read on a thread of their own) and what
//! Hersir says changed, from one channel: it waits for either, never asks Hersir again by itself, and draws once per
//! batch. While an agent works it draws again each second as well, so how long a run has run keeps counting. `q` closes
//! hersir-tui only: Hersir keeps running.
use hersir_tui::app::App;
use hersir_tui::demo::DemoSource;
use hersir_tui::hersir::{self, Options, Stop};
use hersir_tui::live::Live;
use hersir_tui::source::Source;
use hersir_tui::term;
use hersir_tui::theme::{Mode, Theme};
use hersir_tui::ui;
use ratatui::crossterm::event::{self, Event, MouseEventKind};
use std::io;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

/// How often the clock moves while an agent works: how long its run has run.
const CLOCK: Duration = Duration::from_secs(1);

const USAGE: &str = "hersir-tui: Hersir in the terminal

Usage: hersir-tui [--demo] [--theme dark|light]

Without --demo it shows the Hersir running on this computer, live, and starts Hersir in the background (without its
window) when it doesn't run.

  --demo            Show the board with sample data; no Hersir needed
  --theme <theme>   dark (the default) or light
  -h, --help        Show this
  -V, --version     Show the version

HERSIR_DATA_DIR picks Hersir's data folder, as it does for Hersir. NO_COLOR=1 draws without colour.
In hersir-tui, ? shows the keys and q closes it; Hersir keeps running.";

/// What the loop waits for.
enum Input {
    /// The terminal: a key, the mouse, a resize; or why it can't be read.
    Term(io::Result<Event>),
    /// What Hersir said (`hersir::HersirSource`, from its thread).
    Live(Live),
}

fn main() -> ExitCode {
    let mut demo = false;
    let mut mode = Mode::Dark;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let theme = match arg.as_str() {
            "--demo" => {
                demo = true;
                continue;
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("hersir-tui {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--theme" => args.next(),
            other => match other.strip_prefix("--theme=") {
                Some(t) => Some(t.to_string()),
                None => {
                    eprintln!("hersir-tui doesn't know {other}.\n\n{USAGE}");
                    return ExitCode::from(2);
                }
            },
        };
        mode = match theme.as_deref() {
            Some("dark") => Mode::Dark,
            Some("light") => Mode::Light,
            _ => {
                eprintln!("--theme takes dark or light.");
                return ExitCode::from(2);
            }
        };
    }
    if !demo && let Some(why) = hersir::debug_guard() {
        eprintln!("{why}");
        return ExitCode::from(2);
    }
    let (tx, rx) = mpsc::channel();
    let source: Box<dyn Source> = if demo {
        Box::new(DemoSource::new())
    } else {
        let to_loop = tx.clone();
        match hersir::open(Options::from_env(), &|s| eprintln!("{s}"), move |live| {
            let _ = to_loop.send(Input::Live(live));
        }) {
            Ok(source) => Box::new(source),
            Err(Stop(why)) => {
                eprintln!("{why}");
                return ExitCode::from(1);
            }
        }
    };
    let theme = Theme::detect(mode, |k| std::env::var(k).ok());
    let mut app = App::new(source, theme);
    let mut terminal = match term::enter() {
        Ok(t) => t,
        Err(e) => {
            term::restore();
            eprintln!("hersir-tui can't draw in this terminal: {e}");
            return ExitCode::FAILURE;
        }
    };
    read_terminal(tx);
    let result = run(&mut terminal, &mut app, rx);
    term::restore();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hersir-tui stopped: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Reads the terminal's events on a thread of its own, into the loop's channel, until it can't (that ends the loop).
fn read_terminal(tx: Sender<Input>) {
    std::thread::spawn(move || {
        loop {
            let read = event::read();
            let failed = read.is_err();
            if tx.send(Input::Term(read)).is_err() || failed {
                return;
            }
        }
    });
}

fn run(terminal: &mut ratatui::Terminal<ratatui::backend::CrosstermBackend<io::Stdout>>, app: &mut App, rx: Receiver<Input>) -> io::Result<()> {
    // To check that a panic gives the terminal back: it panics after the first draw.
    let panic_now = std::env::var_os("HERSIR_TUI_TEST_PANIC").is_some();
    terminal.draw(|f| ui::draw(f, app))?;
    if panic_now {
        panic!("HERSIR_TUI_TEST_PANIC is set, so hersir-tui panics after drawing once");
    }
    loop {
        // wait for something, then take whatever else came meanwhile, and draw once for all of it
        let stopped = || io::Error::other("the terminal's events stopped");
        let first = if app.data.live.is_empty() {
            rx.recv().map_err(|_| stopped())?
        } else {
            match rx.recv_timeout(CLOCK) {
                Ok(input) => input,
                Err(RecvTimeoutError::Timeout) => {
                    app.data.now = hersir_tui::demo::now_ms();
                    terminal.draw(|f| ui::draw(f, app))?;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return Err(stopped()),
            }
        };
        let mut redraw = take(app, first)?;
        while !app.quit
            && let Ok(more) = rx.try_recv()
        {
            redraw |= take(app, more)?;
        }
        if app.quit {
            return Ok(());
        }
        // what Hersir said changed loads again once, before the draw
        redraw |= !app.pending.is_empty();
        app.refresh();
        if redraw {
            terminal.draw(|f| ui::draw(f, app))?;
        }
    }
}

/// Hands one input to the app; whether the screen should be drawn again for it.
fn take(app: &mut App, input: Input) -> io::Result<bool> {
    Ok(match input {
        Input::Term(read) => match read? {
            Event::Key(k) => {
                app.key(k);
                true
            }
            // the pointer moving changes nothing: no redraw
            Event::Mouse(m) if m.kind == MouseEventKind::Moved => false,
            Event::Mouse(m) => {
                app.mouse(m);
                true
            }
            // a resize: the draw fits the new size
            Event::Resize(..) => true,
            _ => false,
        },
        // a lost connection shows in the status bar; an event's change loads in `refresh`
        Input::Live(live) => {
            app.live(live);
            true
        }
    })
}
