//! The `hersir-tui` program. Card 14 makes `hersir` start it.
use hersir_tui::app::App;
use hersir_tui::demo::DemoSource;
use hersir_tui::term;
use hersir_tui::theme::{Mode, Theme};
use hersir_tui::ui;
use ratatui::crossterm::event::{self, Event, MouseEventKind};
use std::io;
use std::process::ExitCode;

const USAGE: &str = "hersir-tui: Hersir in the terminal

Usage: hersir-tui --demo [--theme dark|light]

  --demo            Show the board with sample data; no Hersir needed
  --theme <theme>   dark (the default) or light
  -h, --help        Show this
  -V, --version     Show the version

NO_COLOR=1 draws without colour. In hersir-tui, ? shows the keys and q closes it.";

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
    if !demo {
        eprintln!("This hersir-tui can't reach Hersir yet. Run hersir-tui --demo to see the board with sample data.");
        return ExitCode::from(2);
    }
    let theme = Theme::detect(mode, |k| std::env::var(k).ok());
    let mut app = App::new(Box::new(DemoSource::new()), theme);
    let mut terminal = match term::enter() {
        Ok(t) => t,
        Err(e) => {
            term::restore();
            eprintln!("hersir-tui can't draw in this terminal: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = run(&mut terminal, &mut app);
    term::restore();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hersir-tui stopped: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(terminal: &mut ratatui::Terminal<ratatui::backend::CrosstermBackend<io::Stdout>>, app: &mut App) -> io::Result<()> {
    // To check that a panic gives the terminal back: it panics after the first draw.
    let panic_now = std::env::var_os("HERSIR_TUI_TEST_PANIC").is_some();
    terminal.draw(|f| ui::draw(f, app))?;
    if panic_now {
        panic!("HERSIR_TUI_TEST_PANIC is set, so hersir-tui panics after drawing once");
    }
    loop {
        match event::read()? {
            Event::Key(k) => app.key(k),
            // the pointer moving changes nothing: no redraw
            Event::Mouse(m) if m.kind == MouseEventKind::Moved => continue,
            Event::Mouse(m) => app.mouse(m),
            // a resize: the draw below fits the new size
            Event::Resize(..) => {}
            _ => continue,
        }
        if app.quit {
            return Ok(());
        }
        terminal.draw(|f| ui::draw(f, app))?;
    }
}
