//! The `hersir-tui` program. Card 14 makes `hersir` start it.
//!
//! Without `--demo` it connects to the Hersir on this computer (`hersir::open`), starting it in the background when it
//! doesn't run; what it waits for and why it can't go on print in the terminal as it is, before the screen is
//! hersir-tui's. Then one loop takes the terminal's keys, the mouse and resizes (read on a thread of their own) and what
//! Hersir says changed, from one channel: it waits for either, never asks Hersir again by itself, and draws once per
//! batch. While an agent works it draws again each second as well, so how long a run has run keeps counting. `q` closes
//! hersir-tui only: Hersir keeps running.
//!
//! What a view hands off (`App::handoff`) happens here: your editor or shell with the terminal given to it (keys not read
//! meanwhile) and everything drawn and loaded anew after; a file's app or the browser beside it. Whether the terminal
//! draws pictures is asked here too, once, when a view first wants them, with the keys' reading paused.
use hersir_tui::app::App;
use hersir_tui::images;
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
use std::sync::{Arc, Condvar, Mutex, PoisonError};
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
    let reader = read_terminal(tx);
    let result = run(&mut terminal, &mut app, rx, &reader);
    term::restore();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hersir-tui stopped: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The thread that reads the terminal's events. While your editor or shell runs, or while the terminal is asked what it
/// draws, the input is theirs: `pause` stops the reading (and waits until it has stopped), `resume` starts it again.
struct Reader {
    state: Arc<(Mutex<Reading>, Condvar)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reading {
    On,
    PauseAsked,
    Paused,
}

impl Reader {
    fn pause(&self) {
        let (lock, cv) = &*self.state;
        let mut s = lock.lock().unwrap_or_else(PoisonError::into_inner);
        *s = Reading::PauseAsked;
        cv.notify_all();
        while *s == Reading::PauseAsked {
            s = cv.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn resume(&self) {
        let (lock, cv) = &*self.state;
        *lock.lock().unwrap_or_else(PoisonError::into_inner) = Reading::On;
        cv.notify_all();
    }
}

/// How long a wait for input lasts before the reading thread looks whether it should pause.
const READ_EVERY: Duration = Duration::from_millis(50);

/// Reads the terminal's events on a thread of its own, into the loop's channel, until it can't (that ends the loop).
fn read_terminal(tx: Sender<Input>) -> Reader {
    let state = Arc::new((Mutex::new(Reading::On), Condvar::new()));
    let shared = state.clone();
    std::thread::spawn(move || {
        let (lock, cv) = &*shared;
        loop {
            {
                let mut s = lock.lock().unwrap_or_else(PoisonError::into_inner);
                if *s == Reading::PauseAsked {
                    *s = Reading::Paused;
                    cv.notify_all();
                    while *s == Reading::Paused {
                        s = cv.wait(s).unwrap_or_else(PoisonError::into_inner);
                    }
                }
            }
            let read = match event::poll(READ_EVERY) {
                Ok(false) => continue,
                Ok(true) => event::read(),
                Err(e) => Err(e),
            };
            let failed = read.is_err();
            if tx.send(Input::Term(read)).is_err() || failed {
                // a pause asked meanwhile mustn't wait for a thread that has ended
                *lock.lock().unwrap_or_else(PoisonError::into_inner) = Reading::Paused;
                cv.notify_all();
                return;
            }
        }
    });
    Reader { state }
}

type Term = ratatui::Terminal<ratatui::backend::CrosstermBackend<io::Stdout>>;

/// Does what a view handed off. Your editor and shell get the terminal: hersir-tui stops reading keys, gives the
/// terminal back, waits for them to exit, then takes it again, clears it and loads everything again (a worktree may
/// have changed). Why it couldn't shows in the status line.
fn hand_off(terminal: &mut Term, app: &mut App, reader: &Reader) -> io::Result<()> {
    let Some(handoff) = app.handoff.take() else { return Ok(()) };
    if !handoff.takes_terminal() {
        if let Err(why) = handoff.run() {
            app.notice = Some(why);
        }
        return Ok(());
    }
    reader.pause();
    term::suspend()?;
    let result = handoff.run();
    let back = term::resume();
    reader.resume();
    back?;
    terminal.clear()?;
    if let Err(why) = result {
        app.notice = Some(why);
    }
    app.back_from_handoff();
    Ok(())
}

/// Asks the terminal once whether it draws pictures, when a view first wants them; its answer is input, so the keys'
/// reading pauses meanwhile.
fn ask_images(app: &mut App, reader: &Reader) {
    if !app.wants_images() {
        return;
    }
    reader.pause();
    app.data.images = images::detect(|k| std::env::var(k).ok());
    reader.resume();
}

fn run(terminal: &mut Term, app: &mut App, rx: Receiver<Input>, reader: &Reader) -> io::Result<()> {
    // To check that a panic gives the terminal back: it panics after the first draw.
    let panic_now = std::env::var_os("HERSIR_TUI_TEST_PANIC").is_some();
    draw(terminal, app)?;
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
                    draw(terminal, app)?;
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
        // what a view handed off, then pictures when a view wants them
        if app.handoff.is_some() {
            hand_off(terminal, app, reader)?;
            redraw = true;
        }
        ask_images(app, reader);
        // what Hersir said changed loads again once, before the draw
        redraw |= !app.pending.is_empty();
        app.refresh();
        if redraw {
            draw(terminal, app)?;
        }
    }
}

/// Draws; when a picture that showed has gone or changed, clears the screen and draws again, so no part of it stays
/// (sixel and iTerm2 pictures stay until each of their cells is written again).
fn draw(terminal: &mut Term, app: &mut App) -> io::Result<()> {
    let before = std::mem::take(&mut app.pictures);
    terminal.draw(|f| ui::draw(f, app))?;
    if !before.is_empty() && before != app.pictures {
        terminal.clear()?;
        terminal.draw(|f| ui::draw(f, app))?;
    }
    Ok(())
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
