//! The `hersir-tui` program. On Linux and macOS `hersir` in a terminal runs it in its own place, and `hersir chief` runs
//! `hersir-tui chief`: only the Chief's pane, full screen (`App::chief_only`; GA-417, `gizai_lib::terminal_app`); GA-432:
//! `hersir chief DSO` on the Chief's session DSO (`App::chief_only_on`), its other sessions as tabs. On
//! Windows it is the terminal's command itself. The Chief's pane is drawn through hersir-tui's own terminal emulator
//! rather than relayed to the terminal as it comes, so the bar of calls that wait for your OK, `>` and its command line,
//! and `>board show` turning it into the full layout work the same in both.
//!
//! Without `--demo` it connects to the Hersir on this computer (`hersir::open`), starting it in the background when it
//! doesn't run; what it waits for and why it can't go on print in the terminal as it is, before the screen is
//! hersir-tui's. Then one loop takes the terminal's keys, the mouse and resizes (read on a thread of their own) and what
//! Hersir says changed, from one channel: it waits for either, never asks Hersir again by itself, and draws once per
//! batch. While an agent works it draws again each second as well, so how long a run has run keeps counting. When a
//! view asks for `$EDITOR`, the loop gives it the terminal (the reading thread paused) and takes it back after, the
//! screen drawn again as it was. `q` closes hersir-tui only: Hersir keeps running. While the fuzzy finder still matches
//! (or a folder's files still come in), the loop comes back every `WORK_EVERY` to match a little more and draw, so a
//! long list never holds up a key or a draw.
//!
//! What a view hands off (`App::handoff`) happens here: your editor or shell with the terminal given to it (keys not read
//! meanwhile) and everything drawn and loaded anew after; a file's app or the browser beside it. Whether the terminal
//! draws pictures is asked here too, once, when a view first wants them, with the keys' reading paused. One pause
//! (`term::Pause`) and one `term::suspend` and `term::resume` serve all three.
use hersir_tui::app::App;
use hersir_tui::config::{self, ThemeSetting};
use hersir_tui::demo::DemoSource;
use hersir_tui::editor;
use hersir_tui::images;
use hersir_tui::hersir::{self, Options, Stop};
use hersir_tui::live::Live;
use hersir_tui::outside::Outside;
use hersir_tui::source::Source;
use hersir_tui::term;
use hersir_tui::theme::{self, Mode, Theme};
use hersir_tui::ui;
use ratatui::crossterm::event::{self, Event, MouseEventKind};
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// How often the clock moves while an agent works: how long its run has run.
const CLOCK: Duration = Duration::from_secs(1);
/// How often the loop comes back while the fuzzy finder has work (`App::busy`).
const WORK_EVERY: Duration = Duration::from_millis(15);
/// How long `theme = "auto"` waits for the terminal to say its background (it answers at once; this is for one that
/// answers nothing).
const BACKGROUND_WAIT: Duration = Duration::from_millis(500);

const USAGE: &str = "hersir-tui: Hersir in the terminal

Usage: hersir-tui [chief [<name>]] [--demo] [--theme dark|light] [--config <path>] [--print-config]

Without --demo it shows the Hersir running on this computer, live, and starts Hersir in the background (without its
window) when it doesn't run.

  chief [<name>]    Only the Chief's sessions, full screen, on <name> (like DSO) or the default; Ctrl+] closes hersir-tui and the sessions keep running

  --demo            Show the board with sample data; no Hersir needed
  --theme <theme>   dark or light (else config.toml's theme; by default the terminal's background decides)
  --config <path>   Read the settings from this file rather than config.toml in ~/.config/hersir/
                    ($XDG_CONFIG_HOME/hersir/; on Windows %APPDATA%\\Hersir\\)
  --print-config    Print every setting with its default and what it does, as a config.toml to start from
  -h, --help        Show this
  -V, --version     Show the version

HERSIR_DATA_DIR picks Hersir's data folder, as it does for Hersir. NO_COLOR=1 draws without colour.
In hersir-tui, ? shows the keys and q closes it; Hersir keeps running. In the Chief's pane every key goes to the
Chief's CLI: Ctrl+] leaves it, and > opens Hersir's commands (>> types a >).";

/// What the loop waits for.
enum Input {
    /// The terminal: a key, the mouse, a resize; or why it can't be read.
    Term(io::Result<Event>),
    /// What Hersir said (`hersir::HersirSource`, from its thread).
    Live(Live),
}

fn main() -> ExitCode {
    let mut demo = false;
    let mut chief = false;
    // GA-432: `chief <name>`: the Chief's session it opens on (one name at most)
    let mut session: Option<String> = None;
    let mut mode = None;
    let mut config_at: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let theme = match arg.as_str() {
            "--demo" => {
                demo = true;
                continue;
            }
            "chief" if !chief => {
                chief = true;
                continue;
            }
            // the session's name, after `chief`: Hersir checks it (the pane shows why it refused one)
            name if chief && session.is_none() && !name.starts_with('-') => {
                session = Some(name.to_string());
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
            "--print-config" => {
                print!("{}", config::print());
                return ExitCode::SUCCESS;
            }
            "--config" => {
                let Some(path) = args.next() else {
                    eprintln!("--config takes the path of a settings file.");
                    return ExitCode::from(2);
                };
                config_at = Some(PathBuf::from(path));
                continue;
            }
            "--theme" => args.next(),
            other => {
                if let Some(path) = other.strip_prefix("--config=") {
                    config_at = Some(PathBuf::from(path));
                    continue;
                }
                match other.strip_prefix("--theme=") {
                    Some(t) => Some(t.to_string()),
                    None => {
                        eprintln!("hersir-tui doesn't know {other}.\n\n{USAGE}");
                        return ExitCode::from(2);
                    }
                }
            }
        };
        mode = match theme.as_deref() {
            Some("dark") => Some(Mode::Dark),
            Some("light") => Some(Mode::Light),
            _ => {
                eprintln!("--theme takes dark or light.");
                return ExitCode::from(2);
            }
        };
    }
    // the settings: config.toml (or --config's file); what is wrong in it shows in the status bar, its default used
    let env = |k: &str| std::env::var(k).ok();
    let mut loaded = match config_at.as_deref().or(config::config_path(env).as_deref()) {
        Some(path) => config::load(path),
        None => config::Loaded::default(),
    };
    if let Some(path) = &config_at
        && !path.exists()
    {
        loaded.problems.insert(0, format!("{} isn't there; every setting is its default", path.display()));
    }
    let settings = loaded.settings;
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
    // dark or light: --theme, else config.toml's theme, else the terminal's background (asked, then COLORFGBG), else
    // dark; on auto with the background known, drawn on the terminal's own background, else on Hersir's `island`
    let fixed = match settings.theme {
        ThemeSetting::Fixed(m) => Some(m),
        ThemeSetting::Auto => None,
    };
    let (mode, ground) = theme::pick(mode.or(fixed), || term::background(BACKGROUND_WAIT), &env);
    let theme = Theme::chosen(mode, settings.color, env).on(ground);
    let mut outside = Outside::new(&settings, env);
    term::configure(settings.mouse, settings.bell);
    let mut app = App::new(source, theme);
    app.configure(settings);
    if chief {
        app.chief_only_on(session.as_deref());
    }
    if let Some(path) = config::state_path(env) {
        app.keep_state_in(path, !chief);
    }
    if !loaded.problems.is_empty() {
        let mut said = loaded.problems.join(" · ");
        if let Some(notice) = app.notice.take() {
            said = format!("{notice} · {said}");
        }
        app.notice = Some(said);
    }
    // a new install: the first-time setup's questions, over the board
    if !demo && !chief {
        app.offer_setup();
    }
    let mut terminal = match term::enter() {
        Ok(t) => t,
        Err(e) => {
            term::restore();
            eprintln!("hersir-tui can't draw in this terminal: {e}");
            return ExitCode::FAILURE;
        }
    };
    let reader = term::Pause::default();
    read_terminal(tx, reader.clone());
    let result = run(&mut terminal, &mut app, &mut outside, rx, &reader);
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
/// While `pause` says so (an editor or a shell has the terminal, or the terminal is asked whether it draws pictures) it
/// reads nothing: it waits for a key at most `term::READ_EVERY` at a time, so a pause waits no longer than that. On
/// Windows, whose console gives no bracketed paste, keys that came together are one paste again (`term::gather`).
fn read_terminal(tx: Sender<Input>, pause: term::Pause) {
    std::thread::spawn(move || {
        loop {
            pause.wait_while_paused();
            let read = match event::poll(term::READ_EVERY) {
                Ok(false) => continue,
                Ok(true) => event::read(),
                Err(e) => Err(e),
            };
            let reads = match read {
                Ok(first) if cfg!(windows) => term::gather(first, |wait| event::poll(wait).ok()?.then(event::read)?.ok()).into_iter().map(Ok).collect(),
                read => vec![read],
            };
            for read in reads {
                let failed = read.is_err();
                if tx.send(Input::Term(read)).is_err() || failed {
                    return;
                }
            }
        }
    });
}

type Term = ratatui::Terminal<ratatui::backend::CrosstermBackend<io::Stdout>>;

/// Does what a view handed off. Your editor and shell get the terminal: hersir-tui stops reading keys, gives the
/// terminal back (`term::suspend`), waits for them to exit, then takes it again and clears it (`term::resume`) and loads
/// everything again (a worktree may have changed). Why it couldn't shows in the status line.
fn hand_off(terminal: &mut Term, app: &mut App, reader: &term::Pause) -> io::Result<()> {
    let Some(handoff) = app.handoff.take() else { return Ok(()) };
    if !handoff.takes_terminal() {
        if let Err(why) = handoff.run() {
            app.notice = Some(why);
        }
        return Ok(());
    }
    term::suspend(reader)?;
    let result = handoff.run();
    term::resume(terminal, reader)?;
    if let Err(why) = result {
        app.notice = Some(why);
    }
    app.back_from_handoff();
    Ok(())
}

/// Asks the terminal once whether it draws pictures, when a view first wants them; its answer is input, so the keys'
/// reading pauses meanwhile.
fn ask_images(app: &mut App, reader: &term::Pause) {
    if !app.wants_images() {
        return;
    }
    reader.pause();
    app.data.images = images::detect(|k| std::env::var(k).ok());
    reader.resume();
}

fn run(terminal: &mut Term, app: &mut App, outside: &mut Outside, rx: Receiver<Input>, reader: &term::Pause) -> io::Result<()> {
    // To check that a panic gives the terminal back: it panics after the first draw.
    let panic_now = std::env::var_os("HERSIR_TUI_TEST_PANIC").is_some();
    draw(terminal, app, outside)?;
    if panic_now {
        panic!("HERSIR_TUI_TEST_PANIC is set, so hersir-tui panics after drawing once");
    }
    loop {
        // wait for something, then take whatever else came meanwhile, and draw once for all of it
        let stopped = || io::Error::other("the terminal's events stopped");
        let mut wait = if app.busy() { Some(WORK_EVERY) } else if app.data.live.is_empty() { None } else { Some(CLOCK) };
        // a view wants to look again by then (Settings while a pairing or a sign-in waits)
        if let Some(due) = app.due() {
            let left = due.saturating_duration_since(Instant::now());
            wait = Some(wait.map_or(left, |w| w.min(left)));
        }
        let first = match wait {
            None => rx.recv().map_err(|_| stopped())?,
            Some(wait) => match rx.recv_timeout(wait) {
                Ok(input) => input,
                Err(RecvTimeoutError::Timeout) => {
                    app.data.now = hersir_tui::demo::now_ms();
                    app.tick();
                    draw(terminal, app, outside)?;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return Err(stopped()),
            },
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
        // a view asked for $EDITOR: the editor gets the terminal, then the screen is back as it was
        if let Some((pane, text)) = app.edit.take() {
            let edited = edit_in_terminal(terminal, reader, &text);
            app.edited(pane, edited);
            redraw = true;
        }
        ask_images(app, reader);
        // what Hersir said changed loads again once, before the draw
        redraw |= !app.pending.is_empty();
        app.refresh();
        if redraw {
            draw(terminal, app, outside)?;
        }
    }
}

/// Draws; when a picture that showed has gone or changed, clears the screen and draws again, so no part of it stays
/// (sixel and iTerm2 pictures stay until each of their cells is written again). Then the terminal around hersir-tui is
/// told what changed (the status, the title, the bell: `Outside`), and what undoes it at the exit is kept up to date.
fn draw(terminal: &mut Term, app: &mut App, outside: &mut Outside) -> io::Result<()> {
    let before = std::mem::take(&mut app.pictures);
    terminal.draw(|f| ui::draw(f, app))?;
    if !before.is_empty() && before != app.pictures {
        terminal.clear()?;
        terminal.draw(|f| ui::draw(f, app))?;
    }
    let told = outside.update(app);
    if !told.is_empty() {
        term::write(&told)?;
        term::on_exit(outside.exit());
    }
    Ok(())
}

/// Runs the editor on `text` with the terminal given to it, and takes the terminal back: what it saved, or why not.
fn edit_in_terminal(terminal: &mut Term, reader: &term::Pause, text: &str) -> Result<String, String> {
    if let Err(e) = term::suspend(reader) {
        let _ = term::resume(terminal, reader);
        return Err(format!("Couldn't give the terminal to the editor: {e}"));
    }
    let edited = editor::edit(text);
    term::resume(terminal, reader).map_err(|e| format!("Couldn't take the terminal back from the editor: {e}"))?;
    edited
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
            // the terminal's focus (asked for with `bell = true`): the bell rings only while it is away
            Event::FocusGained => {
                app.terminal_focus = Some(true);
                false
            }
            Event::FocusLost => {
                app.terminal_focus = Some(false);
                false
            }
            Event::Paste(text) => {
                app.paste(&text);
                true
            }
        },
        // a lost connection shows in the status bar; an event's change loads in `refresh`
        Input::Live(live) => {
            app.live(live);
            true
        }
    })
}
