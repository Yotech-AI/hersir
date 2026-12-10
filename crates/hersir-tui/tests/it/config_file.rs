//! hersir-tui's settings file and its state file (GA-416): `config.toml` read (every setting, its default without it, a
//! line for each wrong value with its default used, `--print-config`'s text read back), where both files are, `[keys]`
//! (a key moved in every view and in the Chief's pane, the command key too; refused with a line on a clash), the layout
//! (the Chief's pane left, right or off, its width, the start view), `[chief] runs_on` sent as `runsOn`, and
//! `state.toml` (the sidebar as it was at the last close; missing or broken: hidden).
use crate::support::{NOW, Screen, no_color};
use hersir_tui::app::App;
use hersir_tui::bindings::{Bindings, Chord};
use hersir_tui::config::{self, ChiefSide, Settings, Start, State, ThemeSetting, Width};
use hersir_tui::demo::{DEMO_TERMINAL, DemoSource};
use hersir_tui::live::Live;
use hersir_tui::source::{Answer, Connection, Source};
use hersir_tui::theme::{Colors, Mode};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Every call the app made, with its arguments, and output to add as Hersir would send it.
#[derive(Clone, Default)]
pub struct Rec {
    pub calls: Arc<Mutex<Vec<(String, Value)>>>,
    pub live: Arc<Mutex<Vec<Live>>>,
}

impl Rec {
    pub fn of(&self, cmd: &str) -> Vec<Value> {
        self.calls.lock().unwrap().iter().filter(|(c, _)| c == cmd).map(|(_, a)| a.clone()).collect()
    }

    pub fn inputs(&self) -> Vec<String> {
        self.of("terminal_input").iter().map(|a| a["data"].as_str().unwrap_or_default().to_string()).collect()
    }

    pub fn names(&self) -> Vec<String> {
        self.calls.lock().unwrap().iter().map(|(c, _)| c.clone()).collect()
    }
}

/// The demo data, every call recorded.
pub struct Recorded {
    pub demo: DemoSource,
    pub rec: Rec,
}

impl Source for Recorded {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        self.rec.calls.lock().unwrap().push((cmd.to_string(), args.clone()));
        self.demo.call(cmd, args)
    }

    fn connection(&self) -> Connection {
        Connection { text: "Test data".into(), problem: false }
    }

    fn attach(&self, terminal_id: &str) -> Answer<()> {
        self.demo.attach(terminal_id)
    }

    fn detach(&self, terminal_id: &str) -> Answer<()> {
        self.demo.detach(terminal_id)
    }

    fn take_live(&self) -> Vec<Live> {
        let mut live = self.demo.take_live();
        live.extend(std::mem::take(&mut *self.rec.live.lock().unwrap()));
        live
    }
}

/// hersir-tui with these settings set before its first draw (as `main.rs` does), at `w`×`h`.
pub fn configured(settings: Settings, w: u16, h: u16) -> (Screen, Rec) {
    let rec = Rec::default();
    let mut app = App::new(Box::new(Recorded { demo: DemoSource::at(NOW), rec: rec.clone() }), no_color());
    app.data.now = NOW;
    app.configure(settings);
    let term = Terminal::new(TestBackend::new(w, h)).expect("a test terminal");
    let mut s = Screen { app, term };
    s.draw();
    (s, rec)
}

/// `config.toml`'s text, which must have nothing wrong in it, read.
#[track_caller]
fn settings(text: &str) -> Settings {
    let loaded = config::parse(text);
    assert!(loaded.problems.is_empty(), "{text:?}: {:?}", loaded.problems);
    loaded.settings
}

/// Output from the Chief's CLI, as Hersir sends it, then a draw.
pub fn output(s: &mut Screen, rec: &Rec, bytes: &[u8]) {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(10_000);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    rec.live.lock().unwrap().push(Live::Output { id: DEMO_TERMINAL.into(), seq, data: bytes.to_vec() });
    s.draw();
}

/// A folder of its own under the target's temporary folder, empty.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ga416-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ---- config.toml read ----

/// No file, an empty one, and `--print-config`'s own text are every default, without a line.
#[test]
fn without_a_file_every_setting_is_its_default() {
    let want = Settings {
        theme: ThemeSetting::Auto,
        color: None,
        mouse: true,
        bell: false,
        title: true,
        status: true,
        chief: ChiefSide::Left,
        chief_width: Width::Auto,
        start: Start::Board,
        keys: Bindings::default(),
        runs_on: None,
    };
    assert_eq!(Settings::default(), want);
    let dir = temp_dir("missing");
    let missing = config::load(&dir.join("config.toml"));
    assert_eq!((missing.settings, missing.problems), (want.clone(), Vec::<String>::new()));
    assert_eq!(settings(""), want);
    assert_eq!(settings("# only a comment\n"), want);
    assert_eq!(settings(&config::print()), want, "--print-config's text read back is every default");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `--print-config` names every setting with its default, each after a comment line on what it does, in a file that
/// reads back without a line.
#[test]
fn print_config_has_every_setting_with_its_default_and_a_comment() {
    let text = config::print();
    let lines: Vec<&str> = text.lines().collect();
    for (setting, default) in [
        ("theme", "\"auto\""),
        ("color", "\"auto\""),
        ("mouse", "true"),
        ("bell", "false"),
        ("title", "true"),
        ("status", "true"),
        ("chief", "\"left\""),
        ("chief_width", "\"auto\""),
        ("start", "\"board\""),
        ("runs_on", "\"\""),
    ] {
        let at = lines.iter().position(|l| *l == format!("{setting} = {default}")).unwrap_or_else(|| panic!("{setting} = {default} in:\n{text}"));
        assert!(lines[at - 1].starts_with("# "), "a comment before {setting}: {:?}", lines[at - 1]);
    }
    for table in ["[layout]", "[keys]", "[chief]"] {
        let at = lines.iter().position(|l| *l == table).unwrap_or_else(|| panic!("{table} in:\n{text}"));
        assert!(lines[at + 1].starts_with("# "), "a comment under {table}");
    }
    // the example key is a comment, and as a line of its own it moves > to \
    let example = lines.iter().find(|l| l.contains("\">\" = ")).expect("the command key's example");
    let moved = settings(&format!("[keys]\n{}\n", example.trim_start_matches("# ")));
    assert_eq!(moved.keys.pairs(), [(">".to_string(), "\\".to_string())]);
    // design/terminal.md shows the same text
    let doc = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../design/terminal.md")).unwrap().replace("\r\n", "\n");
    let at = doc.find("`hersir-tui --print-config` prints every setting").expect("design/terminal.md → Settings");
    let start = at + doc[at..].find("```toml\n").unwrap() + "```toml\n".len();
    let end = start + doc[start..].find("```").unwrap();
    assert_eq!(&doc[start..end], text, "design/terminal.md's --print-config is the program's");
    // NO_COLOR, --theme, the three files' places and that hersir-tui never writes it
    for words in ["NO_COLOR", "--theme", "$XDG_CONFIG_HOME/hersir/config.toml", "%APPDATA%\\Hersir\\config.toml", "never writes"] {
        assert!(text.contains(words), "{words} in --print-config");
    }
}

/// Each setting's every value.
#[test]
fn every_value_of_every_setting_is_read() {
    assert_eq!(settings("theme = \"auto\"").theme, ThemeSetting::Auto);
    assert_eq!(settings("theme = \"dark\"").theme, ThemeSetting::Fixed(Mode::Dark));
    assert_eq!(settings("theme = \"light\"").theme, ThemeSetting::Fixed(Mode::Light));
    assert_eq!(settings("color = \"auto\"").color, None);
    assert_eq!(settings("color = \"truecolor\"").color, Some(Colors::TrueColor));
    assert_eq!(settings("color = \"256\"").color, Some(Colors::Ansi256));
    assert_eq!(settings("color = 256").color, Some(Colors::Ansi256), "256 as a number");
    assert_eq!(settings("color = \"none\"").color, Some(Colors::Off));
    let flags = settings("mouse = false\nbell = true\ntitle = false\nstatus = false\n");
    assert_eq!((flags.mouse, flags.bell, flags.title, flags.status), (false, true, false, false));
    let flags = settings("mouse = true\nbell = false\ntitle = true\nstatus = true\n");
    assert_eq!((flags.mouse, flags.bell, flags.title, flags.status), (true, false, true, true));
    for (side, want) in [("left", ChiefSide::Left), ("right", ChiefSide::Right), ("off", ChiefSide::Off)] {
        assert_eq!(settings(&format!("[layout]\nchief = \"{side}\"")).chief, want);
    }
    for (width, want) in [
        ("\"auto\"", Width::Auto),
        ("50", Width::Columns(50)),
        ("\"50\"", Width::Columns(50)),
        ("\"40%\"", Width::Percent(40)),
        ("\" 25 % \"", Width::Percent(25)),
        ("\"10%\"", Width::Percent(10)),
        ("\"90%\"", Width::Percent(90)),
        ("1", Width::Columns(1)),
        ("1000", Width::Columns(1000)),
    ] {
        assert_eq!(settings(&format!("[layout]\nchief_width = {width}")).chief_width, want, "{width}");
    }
    for (start, want) in [("board", Start::Board), ("inbox", Start::Inbox), ("chief", Start::Chief)] {
        assert_eq!(settings(&format!("[layout]\nstart = \"{start}\"")).start, want);
    }
    assert_eq!(settings("[chief]\nruns_on = \"Codex\"").runs_on.as_deref(), Some("Codex"));
    assert_eq!(settings("[chief]\nruns_on = \"  Codex \"").runs_on.as_deref(), Some("Codex"));
    assert_eq!(settings("[chief]\nruns_on = \"\"").runs_on, None, "empty: the Chief's own Runs on");
    assert_eq!(settings("[chief]\nruns_on = \"   \"").runs_on, None);
    // a whole file, as the docs' example
    let all = settings(
        "theme = \"light\"\ncolor = \"none\"\nmouse = false\nbell = true\n[layout]\nchief = \"right\"\nchief_width = \"40%\"\nstart = \"inbox\"\n\
         [keys]\n\">\" = \"\\\\\"\n[chief]\nruns_on = \"Codex\"\n",
    );
    assert_eq!(all.theme, ThemeSetting::Fixed(Mode::Light));
    assert_eq!(all.color, Some(Colors::Off));
    assert_eq!((all.chief, all.chief_width, all.start), (ChiefSide::Right, Width::Percent(40), Start::Inbox));
    assert_eq!(all.keys.pairs(), [(">".to_string(), "\\".to_string())]);
    assert_eq!(all.runs_on.as_deref(), Some("Codex"));
}

/// A wrong value is a line that names the setting and the default used; the other settings are still read.
#[test]
fn a_wrong_value_says_which_and_its_default_is_used() {
    let cases: &[(&str, &str)] = &[
        ("theme = \"blue\"", "config.toml: theme is auto, dark or light, not \"blue\"; auto is used"),
        ("theme = 3", "config.toml: theme is auto, dark or light, not 3; auto is used"),
        ("color = \"16\"", "config.toml: color is auto, truecolor, 256 or none, not \"16\"; auto is used"),
        ("color = 255", "config.toml: color is auto, truecolor, 256 or none, not 255; auto is used"),
        ("mouse = \"no\"", "config.toml: mouse is true or false, not \"no\"; true is used"),
        ("bell = 1", "config.toml: bell is true or false, not 1; false is used"),
        ("title = \"off\"", "config.toml: title is true or false, not \"off\"; true is used"),
        ("status = []", "config.toml: status is true or false, not a list; true is used"),
        ("layout = 3", "config.toml: layout is a table ([layout]), not 3"),
        ("[layout]\nchief = \"top\"", "config.toml: layout.chief is left, right or off, not \"top\"; left is used"),
        ("[layout]\nchief_width = 0", "config.toml: layout.chief_width is auto, a number of columns (50) or a share (\"40%\"), not 0; auto is used"),
        ("[layout]\nchief_width = \"95%\"", "not \"95%\"; auto is used"),
        ("[layout]\nchief_width = \"5%\"", "not \"5%\"; auto is used"),
        ("[layout]\nchief_width = \"wide\"", "not \"wide\"; auto is used"),
        ("[layout]\nchief_width = 1001", "not 1001; auto is used"),
        ("[layout]\nchief_width = true", "not true; auto is used"),
        ("[layout]\nstart = \"runs\"", "config.toml: layout.start is board, inbox or chief, not \"runs\"; board is used"),
        ("[layout]\nside = \"left\"", "config.toml has no setting layout.side"),
        ("[chief]\nruns_on = 3", "config.toml: chief.runs_on is a coding CLI's name in quotes (\"Codex\"), not 3; the Chief's own Runs on is used"),
        ("[chief]\ncli = \"Codex\"", "config.toml has no setting chief.cli"),
        ("chief = \"Codex\"", "config.toml: chief is a table ([chief]), not \"Codex\""),
        ("[keys]\n\">\" = 5", "config.toml: [keys] > takes a key in quotes, not 5; > stays"),
        ("colour = \"none\"", "config.toml has no setting colour"),
    ];
    for (text, line) in cases {
        let loaded = config::parse(&format!("{text}\n"));
        assert_eq!(loaded.problems.len(), 1, "{text:?}: {:?}", loaded.problems);
        assert!(loaded.problems[0].contains(line), "{text:?}: {:?} should contain {line:?}", loaded.problems[0]);
        assert_eq!(loaded.settings, Settings::default(), "{text:?}: the default is used");
    }
    // the good settings beside a wrong one are still read; each wrong one has its line
    let loaded = config::parse("theme = \"light\"\ncolor = \"lots\"\nbell = true\n[layout]\nstart = \"nowhere\"\nchief = \"right\"\n");
    assert_eq!(loaded.problems.len(), 2, "{:?}", loaded.problems);
    assert_eq!(loaded.settings.theme, ThemeSetting::Fixed(Mode::Light));
    assert_eq!(loaded.settings.color, None);
    assert!(loaded.settings.bell);
    assert_eq!((loaded.settings.start, loaded.settings.chief), (Start::Board, ChiefSide::Right));
}

/// A file that isn't TOML says on which line, and every setting is its default (the good lines too); one that can't be
/// read says so. Never a panic.
#[test]
fn a_file_that_isnt_toml_says_where_and_every_setting_is_its_default() {
    let loaded = config::parse("theme = \"light\"\nbell = true\ncolor = \n");
    assert_eq!(loaded.settings, Settings::default());
    assert_eq!(loaded.problems.len(), 1);
    assert!(loaded.problems[0].starts_with("config.toml isn't valid TOML on line 3 ("), "{:?}", loaded.problems);
    assert!(loaded.problems[0].ends_with("; every setting is its default"), "{:?}", loaded.problems);
    for text in ["[layout", "theme = \"dark\"\ntheme = \"light\"", "\u{0}", "= 3", "[keys]\n\">\" = \"\\q\""] {
        let loaded = config::parse(text);
        assert_eq!(loaded.settings, Settings::default(), "{text:?}");
        assert!(loaded.problems[0].contains("isn't valid TOML"), "{text:?}: {:?}", loaded.problems);
    }
    // a folder where the file should be
    let dir = temp_dir("unreadable");
    std::fs::create_dir_all(dir.join("config.toml")).unwrap();
    let loaded = config::load(&dir.join("config.toml"));
    assert_eq!(loaded.settings, Settings::default());
    assert!(loaded.problems[0].starts_with("config.toml can't be read ("), "{:?}", loaded.problems);
    // a file read from disk is the same as its text
    std::fs::write(dir.join("mine.toml"), "theme = \"dark\"\n[layout]\nchief = \"off\"\n").unwrap();
    let loaded = config::load(&dir.join("mine.toml"));
    assert_eq!((loaded.settings.theme, loaded.settings.chief), (ThemeSetting::Fixed(Mode::Dark), ChiefSide::Off));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `config.toml` and `state.toml`'s places: an absolute XDG folder, else under the home folder (a relative XDG folder
/// is ignored, as the spec says); without a home, none. Windows: `%APPDATA%\Hersir` and `%LOCALAPPDATA%\Hersir`.
#[test]
fn where_the_settings_and_the_state_are() {
    let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
    if cfg!(windows) {
        let e = env(&[("APPDATA", "C:\\Users\\j\\AppData\\Roaming"), ("LOCALAPPDATA", "C:\\Users\\j\\AppData\\Local")]);
        assert_eq!(config::config_path(e), Some(PathBuf::from("C:\\Users\\j\\AppData\\Roaming").join("Hersir").join("config.toml")));
        assert_eq!(config::state_path(e), Some(PathBuf::from("C:\\Users\\j\\AppData\\Local").join("Hersir").join("state.toml")));
        assert_eq!(config::config_path(env(&[])), None);
        return;
    }
    let e = env(&[("HOME", "/home/j"), ("XDG_CONFIG_HOME", "/cfg"), ("XDG_STATE_HOME", "/st")]);
    assert_eq!(config::config_path(e), Some(PathBuf::from("/cfg/hersir/config.toml")));
    assert_eq!(config::state_path(e), Some(PathBuf::from("/st/hersir/state.toml")));
    let e = env(&[("HOME", "/home/j")]);
    assert_eq!(config::config_path(e), Some(PathBuf::from("/home/j/.config/hersir/config.toml")));
    assert_eq!(config::state_path(e), Some(PathBuf::from("/home/j/.local/state/hersir/state.toml")));
    let e = env(&[("HOME", "/home/j"), ("XDG_CONFIG_HOME", "relative"), ("XDG_STATE_HOME", "")]);
    assert_eq!(config::config_path(e), Some(PathBuf::from("/home/j/.config/hersir/config.toml")));
    assert_eq!(config::state_path(e), Some(PathBuf::from("/home/j/.local/state/hersir/state.toml")));
    assert_eq!(config::config_path(env(&[])), None);
    assert_eq!(config::state_path(env(&[("HOME", "")])), None);
}

// ---- [keys] ----

/// A binding moves a key: the new key does what the old one did, and the old one does nothing.
#[test]
fn a_moved_key_works_and_its_old_key_does_nothing() {
    let (bindings, problems) = Bindings::from_pairs([(">", "\\"), ("?", "F1"), ("i", "Ctrl+N")]);
    assert!(problems.is_empty(), "{problems:?}");
    let k = |code, mods| KeyEvent::new(code, mods);
    assert_eq!(bindings.read(k(KeyCode::Char('\\'), KeyModifiers::NONE)).code, KeyCode::Char('>'));
    assert_eq!(bindings.read(k(KeyCode::Char('>'), KeyModifiers::NONE)).code, KeyCode::Null);
    assert_eq!(bindings.read(k(KeyCode::F(1), KeyModifiers::NONE)).code, KeyCode::Char('?'));
    assert_eq!(bindings.read(k(KeyCode::Char('?'), KeyModifiers::SHIFT)).code, KeyCode::Null, "? with Shift, as terminals send it");
    assert_eq!(bindings.read(k(KeyCode::Char('n'), KeyModifiers::CONTROL)).code, KeyCode::Char('i'));
    assert_eq!(bindings.read(k(KeyCode::Char('j'), KeyModifiers::NONE)), k(KeyCode::Char('j'), KeyModifiers::NONE), "others are themselves");
    assert!(bindings.is_command(&k(KeyCode::Char('\\'), KeyModifiers::NONE)));
    assert!(!bindings.is_command(&k(KeyCode::Char('>'), KeyModifiers::NONE)));
    // the key list writes each moved key as its new one
    assert_eq!(bindings.shown(">"), "\\");
    assert_eq!(bindings.shown("?"), "F1");
    assert_eq!(bindings.shown("q  Ctrl+C"), "q  Ctrl+C");
    assert_eq!(bindings.shown("i"), "Ctrl+n");
    // two keys swapped is no clash
    let (swapped, problems) = Bindings::from_pairs([("j", "k"), ("k", "j")]);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(swapped.read(k(KeyCode::Char('j'), KeyModifiers::NONE)).code, KeyCode::Char('k'));
    assert_eq!(swapped.read(k(KeyCode::Char('k'), KeyModifiers::NONE)).code, KeyCode::Char('j'));
    // a key moved to itself is nothing
    let (same, problems) = Bindings::from_pairs([("q", "q")]);
    assert!(problems.is_empty() && same.is_empty(), "{problems:?}");
}

/// A clash is refused with a line that says which, and the key stays where it was.
#[test]
fn a_clash_is_refused_with_a_line_that_says_which() {
    let cases: &[(&[(&str, &str)], &str)] = &[
        (&[("q", "j")], "[keys] j for q is taken: j already does something else; q stays"),
        (&[(">", "/")], "[keys] / for > is taken: / already does something else; > stays"),
        (&[(">", "Tab")], "[keys] Tab for > is taken"),
        (&[("q", "F5"), ("w", "F5")], "[keys] q and w both want F5; both stay"),
        (&[("q", "Ctrl+C")], "[keys] Ctrl+C always closes and can't be moved; q stays"),
        (&[("Ctrl+C", "F5")], "[keys] Ctrl+C always closes and can't be moved; Ctrl+C stays"),
        (&[("F9", "F10")], "[keys] F9 isn't one of hersir-tui's keys (? lists them)"),
        (&[("nonsense", "F10")], "[keys] \"nonsense\" isn't a key; it stays as it was"),
        (&[(">", "Ctrl+")], "[keys] \"Ctrl+\" for > isn't a key; > stays"),
        (&[(">", "F13")], "[keys] \"F13\" for > isn't a key; > stays"),
        (&[(">", "")], "[keys] \"\" for > isn't a key; > stays"),
    ];
    for (pairs, line) in cases {
        let (bindings, problems) = Bindings::from_pairs(pairs.iter().copied());
        assert!(bindings.is_empty(), "{pairs:?} moves nothing: {:?}", bindings.pairs());
        assert_eq!(problems.len(), if pairs.len() == 2 { 2 } else { 1 }, "{pairs:?}: {problems:?}");
        assert!(problems[0].starts_with(line), "{pairs:?}: {:?} should start with {line:?}", problems[0]);
    }
    // in config.toml, each line has config.toml before it, and the other bindings still count
    let loaded = config::parse("[keys]\n\"q\" = \"j\"\n\">\" = \"\\\\\"\n");
    assert_eq!(loaded.problems, ["config.toml: [keys] j for q is taken: j already does something else; q stays"]);
    assert_eq!(loaded.settings.keys.pairs(), [(">".to_string(), "\\".to_string())]);
}

/// How a key is written: a character, a name in any case, after Ctrl+, Alt+ or Shift+.
#[test]
fn keys_are_written_as_the_key_list_writes_them() {
    let c = |code, mods| Some(Chord { code, mods });
    assert_eq!(Chord::parse(">"), c(KeyCode::Char('>'), KeyModifiers::NONE));
    assert_eq!(Chord::parse("\\"), c(KeyCode::Char('\\'), KeyModifiers::NONE));
    assert_eq!(Chord::parse("enter"), c(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(Chord::parse("Shift+Tab"), c(KeyCode::BackTab, KeyModifiers::NONE));
    assert_eq!(Chord::parse("Shift+g"), c(KeyCode::Char('G'), KeyModifiers::NONE));
    assert_eq!(Chord::parse("Ctrl+]"), c(KeyCode::Char(']'), KeyModifiers::CONTROL));
    assert_eq!(Chord::parse("ctrl+alt+X"), c(KeyCode::Char('x'), KeyModifiers::CONTROL | KeyModifiers::ALT));
    assert_eq!(Chord::parse("F12"), c(KeyCode::F(12), KeyModifiers::NONE));
    assert_eq!(Chord::parse("↑"), c(KeyCode::Up, KeyModifiers::NONE));
    assert_eq!(Chord::parse("PgDn"), c(KeyCode::PageDown, KeyModifiers::NONE));
    assert_eq!(Chord::parse("Space"), c(KeyCode::Char(' '), KeyModifiers::NONE));
    assert_eq!(Chord::parse("Shift+?"), None, "Shift is in the character");
    assert_eq!(Chord::parse("F0"), None);
    assert_eq!(Chord::parse("\t"), None);
    for label in ["q", ">", "Enter", "Shift+Tab", "Ctrl+]", "F5", "↑", "PgUp", "Space", "Alt+x"] {
        assert_eq!(Chord::parse(label).unwrap().label(), label, "{label} written back as it was");
    }
    // Ctrl+] is also the Ctrl+5 crossterm reads its byte as
    let leave = Chord::parse("Ctrl+]").unwrap();
    assert!(leave.matches(&KeyEvent::new(KeyCode::Char('5'), KeyModifiers::CONTROL)));
}

/// `">" = "\"`: on the board `\` opens the command line and `>` does nothing; the status bar and `?` say `\`; in the
/// command line `\` and `>` are text.
#[test]
fn the_command_key_moved_works_on_the_board() {
    let (mut s, _) = configured(settings("[keys]\n\">\" = \"\\\\\"\n"), 160, 40);
    s.keys(">");
    assert!(s.app.cmd.is_none(), "> does nothing:\n{}", s.text());
    s.keys("\\");
    assert!(s.app.cmd.is_some(), "\\ opens the command line:\n{}", s.text());
    // what you type there is text, the moved key too
    s.typed("a\\>");
    let line = s.app.cmd.as_ref().unwrap().text.clone();
    assert_eq!(line, "a\\>");
    s.keys("Esc");
    // >sidebar from the moved key
    s.keys("\\");
    s.typed("sidebar");
    s.keys("Enter");
    assert!(s.app.side.shown, "\\sidebar runs >sidebar:\n{}", s.text());
    // ? lists the command key as \
    s.keys("?");
    assert!(s.app.help);
    let help = s.text();
    let line = help.lines().find(|l| l.contains("Commands: type to narrow them")).expect("the command key's line");
    assert!(line.contains("│ \\                   Commands"), "{help}");
    assert!(!help.lines().any(|l| l.contains("│ >                   Commands")), "{help}");
    s.keys("Esc");
    // ? moved: the status bar says where
    let (s, _) = configured(settings("[keys]\n\"?\" = \"F1\"\n"), 160, 40);
    let bar = s.row(s.height() - 1);
    assert!(bar.contains("F1 keys"), "{bar}");
    assert!(!bar.contains("? keys"), "{bar}");
}

/// Moved keys work in the other views too: the Inbox's `i`, and the moves (here j and k swapped), and q.
#[test]
fn moved_keys_work_in_every_view() {
    let (mut s, _) = configured(settings("[keys]\n\"i\" = \"I\"\n\"q\" = \"F10\"\n"), 160, 40);
    s.keys("i");
    assert_ne!(s.view(), "inbox", "i does nothing now");
    s.keys("I");
    assert_eq!(s.view(), "inbox");
    s.keys("q");
    assert!(!s.app.quit, "q does nothing now");
    s.key(KeyEvent::new(KeyCode::F(10), KeyModifiers::NONE));
    assert!(s.app.quit, "F10 closes");
    // Ctrl+C always closes
    let (mut s, _) = configured(settings("[keys]\n\"q\" = \"F10\"\n"), 160, 40);
    s.keys("Ctrl+c");
    assert!(s.app.quit);
    // j and k swapped: the board's selection moves the other way
    let (mut plain, _) = configured(Settings::default(), 160, 40);
    let (mut swapped, _) = configured(settings("[keys]\n\"j\" = \"k\"\n\"k\" = \"j\"\n"), 160, 40);
    plain.keys("j j");
    swapped.keys("k k");
    assert_eq!(plain.text(), swapped.text(), "k with j and k swapped moves as j");
}

/// In the Chief's pane every key is the CLI's but the command key, at any time (GA-429), and the leave key: moved, they
/// count where they were moved to, and the old ones go to the CLI.
#[test]
fn the_command_key_and_the_leave_key_moved_in_the_chiefs_pane() {
    let (mut s, rec) = configured(settings("[keys]\n\">\" = \"\\\\\"\n\"Ctrl+]\" = \"F2\"\n"), 160, 40);
    s.keys("Tab");
    assert_eq!((s.app.focus, s.view()), (0, "chief"));
    // > goes to the CLI, at a message's start and in the middle of one
    s.keys(">");
    assert!(s.app.cmd.is_none(), "> is the CLI's now");
    assert_eq!(rec.inputs().last().map(String::as_str), Some(">"));
    s.keys("x >");
    assert!(s.app.cmd.is_none(), "> is the CLI's in the middle of a message too");
    assert_eq!(rec.inputs()[rec.inputs().len() - 2..], ["x", ">"]);
    s.keys("Enter");
    // \ opens Hersir's command line, sending nothing
    let before = rec.inputs().len();
    s.keys("\\");
    assert!(s.app.cmd.is_some(), "\\ opens the command line from the pane:\n{}", s.text());
    assert_eq!(rec.inputs().len(), before);
    // \ again types one \ in the CLI (as >> types >)
    s.keys("\\");
    assert!(s.app.cmd.is_none());
    assert_eq!(rec.inputs()[before..], ["\\".to_string()]);
    // \ opens it at any time: after \\, a character, Backspace, Esc, an arrow, Tab, a permission prompt's answer, Ctrl+C
    for after in ["\\", "x", "Backspace", "Esc", "Up", "Down", "Tab", "1", "Ctrl+C"] {
        if after != "\\" {
            s.keys(after);
        }
        let sent = rec.inputs().len();
        s.keys("\\");
        assert!(s.app.cmd.is_some(), "\\ after {after} opens the command line:\n{}", s.text());
        assert_eq!(rec.inputs().len(), sent, "\\ after {after} sends nothing");
        s.keys("Esc");
        assert!(s.app.cmd.is_none());
        assert_eq!(rec.inputs().len(), sent, "Esc in it sends nothing");
    }
    // after a paste too
    s.app.paste("pasted");
    s.draw();
    assert_eq!(rec.inputs().last().map(String::as_str), Some("pasted"));
    s.keys("\\");
    assert!(s.app.cmd.is_some(), "\\ after a paste opens the command line");
    s.keys("Esc");
    // Ctrl+] goes to the CLI (byte 0x1d), F2 leaves the pane
    let before = rec.inputs().len();
    s.keys("Ctrl+]");
    assert_eq!(s.view(), "chief", "Ctrl+] is the CLI's now");
    assert_eq!(rec.inputs()[before..], ["\x1d".to_string()]);
    s.key(KeyEvent::new(KeyCode::F(2), KeyModifiers::NONE));
    assert_eq!(s.view(), "board", "F2 leaves the Chief's pane");
}

// ---- the layout ----

/// The Chief's pane on the left (the default), on the right, or off until `>chief`; its width as set.
#[test]
fn the_chiefs_pane_left_right_or_off() {
    // left, a third with 40 columns at least
    let (s, _) = configured(Settings::default(), 160, 40);
    let chief = s.app.pane_of("chief").unwrap();
    let board = s.app.pane_of("board").unwrap();
    assert_eq!(s.app.areas[chief].x, 0);
    assert_eq!(s.app.areas[chief].width, 53);
    assert!(s.app.areas[board].x > s.app.areas[chief].x);
    let (s, _) = configured(Settings::default(), 120, 30);
    assert_eq!(s.app.areas[s.app.pane_of("chief").unwrap()].width, 40);
    // right: after the board, for Tab too
    let (mut s, rec) = configured(settings("[layout]\nchief = \"right\""), 160, 40);
    let chief = s.app.pane_of("chief").unwrap();
    let board = s.app.pane_of("board").unwrap();
    assert!(s.app.areas[chief].x > s.app.areas[board].x, "{:?}", s.app.areas);
    assert_eq!(s.app.areas[chief].x + s.app.areas[chief].width, 160);
    assert_eq!(s.app.areas[chief].width, 53);
    assert!(s.row(0).trim_end().ends_with("1 Chief  +   Claude Code") || s.row(0).contains("1 Chief  +   Claude Code"), "{}", s.row(0));
    assert!(s.row(0).find("1 Chief  +").unwrap() > 80, "the Chief's header on the right: {}", s.row(0));
    assert_eq!(s.view(), "board", "the board has the focus");
    assert_eq!(rec.of("chief_terminal_open").len(), 1, "the session opens beside the board");
    s.keys("Tab");
    assert_eq!(s.view(), "chief");
    // off: hidden, its session not opened, until >chief
    let (mut s, rec) = configured(settings("[layout]\nchief = \"off\""), 160, 40);
    assert!(!s.shows("1 Chief  +"), "{}", s.text());
    assert!(rec.of("chief_terminal_open").is_empty(), "nothing opens while it's off");
    assert_eq!(s.app.areas[s.app.pane_of("board").unwrap()].width, 160);
    s.keys("Tab");
    assert_eq!(s.view(), "board", "Tab passes the hidden pane");
    s.keys(">");
    s.typed("chief");
    s.keys("Enter");
    assert!(s.shows("1 Chief  +   Claude Code"), ">chief shows it:\n{}", s.text());
    assert_eq!(rec.of("chief_terminal_open").len(), 1);
}

/// `chief_width`: columns, a share, or auto; at least 20 for the Chief and 20 for the board; under 120 columns one pane
/// shows, whatever it says.
#[test]
fn the_chiefs_pane_is_as_wide_as_set() {
    let width = |text: &str, w: u16| {
        let (s, _) = configured(settings(&format!("[layout]\nchief_width = {text}")), w, 40);
        let chief = s.app.pane_of("chief").unwrap();
        let board = s.app.pane_of("board").unwrap();
        (s.app.areas[chief].width, s.app.areas[board].width)
    };
    assert_eq!(width("50", 160), (50, 109));
    assert_eq!(width("\"50\"", 160), (50, 109));
    assert_eq!(width("\"40%\"", 160), (64, 95));
    assert_eq!(width("\"auto\"", 200), (66, 133));
    assert_eq!(width("10", 160).0, 20, "at least 20");
    assert_eq!(width("1000", 160), (139, 20), "20 left for the board");
    assert_eq!(width("\"90%\"", 160), (139, 20));
    // on the right, the same width
    let (s, _) = configured(settings("[layout]\nchief = \"right\"\nchief_width = 70"), 160, 40);
    assert_eq!(s.app.areas[s.app.pane_of("chief").unwrap()].width, 70);
    // under 120 columns one pane at a time, the board's
    let (s, _) = configured(settings("[layout]\nchief_width = 70"), 100, 30);
    assert_eq!(s.app.areas[s.app.pane_of("board").unwrap()].width, 100);
}

/// `start`: the board (the default), the Inbox in the board's pane, or the Chief's pane with the focus.
#[test]
fn the_view_it_opens_on() {
    let (s, _) = configured(Settings::default(), 160, 40);
    assert_eq!(s.view(), "board");
    let (s, _) = configured(settings("[layout]\nstart = \"inbox\""), 160, 40);
    assert_eq!(s.view(), "inbox");
    assert_eq!(s.app.focus, s.app.pane_of("board").unwrap(), "in the board's pane");
    let (mut s, _) = configured(settings("[layout]\nstart = \"inbox\""), 100, 30);
    assert_eq!(s.view(), "inbox", "narrow too");
    s.keys("Esc");
    assert_eq!(s.view(), "board", "Esc goes back to the board");
    let (s, _) = configured(settings("[layout]\nstart = \"chief\""), 160, 40);
    assert_eq!((s.app.focus, s.view()), (s.app.pane_of("chief").unwrap(), "chief"));
    assert!(s.app.view().terminal(), "its session open, the keys its");
    let (s, _) = configured(settings("[layout]\nstart = \"chief\""), 100, 30);
    assert_eq!(s.view(), "chief", "narrow: the Chief's pane shows");
    // off, but started on: it shows
    let (s, _) = configured(settings("[layout]\nchief = \"off\"\nstart = \"chief\""), 160, 40);
    assert_eq!(s.view(), "chief");
    assert!(s.shows("1 Chief  +   Claude Code"), "{}", s.text());
}

// ---- [chief] runs_on ----

/// `runs_on = "Codex"` is sent as `runsOn`, and the pane says Codex; empty or missing sends null (the Chief's own Runs
/// on). hersir-tui never writes Hersir's settings for it.
#[test]
fn runs_on_is_sent_as_runs_on_and_hersirs_runs_on_stays() {
    let (s, rec) = configured(settings("[chief]\nruns_on = \"Codex\""), 160, 40);
    let opens = rec.of("chief_terminal_open");
    assert_eq!(opens.len(), 1);
    assert_eq!(opens[0]["runsOn"], json!("Codex"));
    assert_eq!(opens[0]["fresh"], json!(false));
    assert!(s.row(0).contains("1 Chief  +   Codex"), "{}", s.row(0));
    let writes: Vec<String> = rec.names().into_iter().filter(|n| n.contains("setting") || n.starts_with("set_") || n.starts_with("save")).collect();
    assert!(writes.is_empty(), "no write of Hersir's settings: {writes:?}");
    for text in ["", "[chief]\nruns_on = \"\""] {
        let (s, rec) = configured(settings(text), 160, 40);
        assert_eq!(rec.of("chief_terminal_open")[0]["runsOn"], Value::Null, "{text:?}");
        assert!(s.row(0).contains("1 Chief  +   Claude Code"), "{}", s.row(0));
    }
    // >chief start (a new session) sends it too
    let (mut s, rec) = configured(settings("[chief]\nruns_on = \"Codex\""), 160, 40);
    s.keys(">");
    s.typed("chief start");
    s.keys("Enter");
    if s.app.form.is_some() {
        s.keys("y");
    }
    let opens = rec.of("chief_terminal_open");
    assert!(opens.iter().all(|o| o["runsOn"] == json!("Codex")), "{opens:?}");
}

// ---- state.toml ----

/// The state file: missing, unreadable or broken is the sidebar hidden; written whole, its folder made.
#[test]
fn the_state_file_read_and_written() {
    let dir = temp_dir("state");
    let path = dir.join("hersir").join("state.toml");
    assert_eq!(State::read(&path), State { sidebar: false }, "missing");
    State { sidebar: true }.write(&path).unwrap();
    assert_eq!(State::read(&path), State { sidebar: true });
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("sidebar = true\n") && text.contains("# "), "{text}");
    assert!(!dir.join("hersir").join("state.toml.tmp").exists(), "no temporary file left");
    State { sidebar: false }.write(&path).unwrap();
    assert_eq!(State::read(&path), State { sidebar: false });
    for broken in ["sidebar = ", "sidebar = \"yes\"", "sidebar = 1", "[sidebar]", "\u{0}\u{1}", "", "shown = true"] {
        std::fs::write(&path, broken).unwrap();
        assert_eq!(State::read(&path), State { sidebar: false }, "{broken:?}");
    }
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir_all(&path).unwrap();
    assert_eq!(State::read(&path), State { sidebar: false }, "a folder in its place");
    let _ = std::fs::remove_dir_all(&dir);
}

/// hersir-tui starts with the sidebar as it was at the last close: `>sidebar` writes it; a start reads it; missing or
/// broken starts it hidden; `hersir-tui chief` starts without it; `config.toml` beside it is never written.
#[test]
fn the_sidebar_is_remembered_in_state_toml() {
    let dir = temp_dir("sidebar");
    let path = dir.join("state").join("hersir").join("state.toml");
    let config_path = dir.join("config").join("hersir").join("config.toml");
    std::fs::create_dir_all(config_path.parent().unwrap()).unwrap();
    let mine = "# mine, with my comments\ntheme = \"dark\"\n";
    std::fs::write(&config_path, mine).unwrap();
    let start = |show: bool| {
        let loaded = config::load(&config_path);
        let (mut s, _) = configured(loaded.settings, 160, 40);
        s.app.keep_state_in(path.clone(), show);
        s.draw();
        s
    };
    // the first time: hidden, and nothing written until it changes
    let mut s = start(true);
    assert!(!s.app.side.shown);
    s.keys("j k l h");
    assert!(!path.exists(), "nothing written while the sidebar didn't change");
    s.keys(">");
    s.typed("sidebar");
    s.keys("Enter");
    assert!(s.app.side.shown);
    assert_eq!(State::read(&path), State { sidebar: true }, "written when >sidebar shows it");
    s.keys("q");
    // the next start: shown
    let mut s = start(true);
    assert!(s.app.side.shown, "shown, as at the last close:\n{}", s.text());
    s.keys(">");
    s.typed("sidebar");
    s.keys("Enter");
    assert!(!s.app.side.shown);
    assert_eq!(State::read(&path), State { sidebar: false });
    // hidden at the last close: hidden
    let s = start(true);
    assert!(!s.app.side.shown);
    // hersir-tui chief: without it, whatever was kept
    State { sidebar: true }.write(&path).unwrap();
    let s = start(false);
    assert!(!s.app.side.shown);
    // broken or missing: hidden, without a word
    std::fs::write(&path, "sidebar = [").unwrap();
    let s = start(true);
    assert!(!s.app.side.shown);
    assert_eq!(s.app.notice, None);
    std::fs::remove_file(&path).unwrap();
    let s = start(true);
    assert!(!s.app.side.shown);
    // config.toml is as it was
    assert_eq!(std::fs::read_to_string(&config_path).unwrap(), mine, "config.toml never written");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The floating sidebar under 80 columns hides after a pick: that is kept too.
#[test]
fn the_floating_sidebar_hiding_after_a_pick_is_kept() {
    let dir = temp_dir("floating");
    let path = dir.join("state.toml");
    State { sidebar: true }.write(&path).unwrap();
    let (mut s, _) = configured(Settings::default(), 70, 24);
    s.app.keep_state_in(path.clone(), true);
    s.draw();
    assert!(s.app.side.shown);
    // Tab to the sidebar, Enter on its first section
    if !s.app.side.focused {
        s.keys("Tab");
    }
    s.keys("Enter");
    assert!(!s.app.side.shown, "it hides after a pick:\n{}", s.text());
    assert_eq!(State::read(&path), State { sidebar: false });
    let _ = std::fs::remove_dir_all(&dir);
}

/// A state folder that can't be written: the sidebar still shows, and the status line says why.
#[test]
fn a_state_file_that_cant_be_written_says_so() {
    let dir = temp_dir("readonly");
    // a file where the state's folder should be
    std::fs::write(dir.join("hersir"), "a file").unwrap();
    let path = dir.join("hersir").join("state.toml");
    let (mut s, _) = configured(Settings::default(), 160, 40);
    s.app.keep_state_in(path.clone(), true);
    s.keys(">");
    s.typed("sidebar");
    s.keys("Enter");
    assert!(s.app.side.shown);
    let notice = s.app.notice.clone().unwrap_or_default();
    assert!(notice.starts_with("Couldn't keep whether the sidebar shows in "), "{notice:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
