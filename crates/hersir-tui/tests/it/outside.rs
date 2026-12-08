//! What hersir-tui tells the terminal around it (GA-416): the status as OSC 7501 (needs you while the Inbox has
//! something or the Chief's CLI waits, working while the Chief or an agent works, idle otherwise; through tmux's
//! passthrough inside tmux), the title ("Hersir · 2 need you", the terminal's own back at the exit), the bell (once for
//! something new while the terminal isn't focused, never by default), the Chief's CLI's own OSC 7501 kept by the pane,
//! and the colours and the theme chosen from the terminal (`COLORTERM`, `TERM`, `NO_COLOR`, its background).
use crate::config_file::{configured, output};
use hersir_tui::config::{self, Settings};
use hersir_tui::outside::{self, Outside, Reported, Status};
use hersir_tui::theme::{self, Colors, Mode, Theme};
use base64::Engine;

fn b64(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(s)
}

fn no_env(_: &str) -> Option<String> {
    None
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

// ---- the status ----

/// Needs you while the Inbox has something (as the status bar counts it), working while an agent works, idle otherwise.
#[test]
fn the_status_follows_the_inbox_and_the_agents() {
    let (mut s, _) = configured(Settings::default(), 160, 40);
    let n = s.app.data.needs_count();
    assert!(n > 1, "the demo has things that need you");
    assert!(s.app.data.at_work() > 0, "and agents at work");
    let want = Status { state: "blocked", kind: Some("question".into()), msg: Some(format!("{n} need you")) };
    assert_eq!(outside::status(&s.app), want, "needs you before working");
    assert_eq!(outside::title(&s.app), format!("Hersir · {n} need you"));
    no_card_needs_you(&mut s.app);
    s.app.data.chats.clear();
    assert_eq!(s.app.data.needs_count(), 0);
    let agents = s.app.data.at_work();
    assert_eq!(outside::status(&s.app), Status { state: "working", kind: None, msg: Some(format!("{agents} at work")) });
    assert_eq!(outside::title(&s.app), "Hersir");
    s.app.data.live.clear();
    assert_eq!(outside::status(&s.app), Status { state: "idle", kind: None, msg: None });
    s.draw();
    assert!(s.row(s.height() - 1).contains("Nothing needs you"), "the status bar agrees: {}", s.row(s.height() - 1));
}

/// One thing that needs you is "1 needs you".
#[test]
fn one_needs_you() {
    let (mut s, _) = configured(Settings::default(), 160, 40);
    s.app.data.chats.clear();
    let first = s.app.data.tasks.iter().position(|t| s.app.data.needs_you(t)).unwrap();
    let keep = s.app.data.tasks[first].clone();
    no_card_needs_you(&mut s.app);
    s.app.data.tasks.push(keep);
    assert_eq!(outside::status(&s.app).msg.as_deref(), Some("1 needs you"));
    assert_eq!(outside::title(&s.app), "Hersir · 1 needs you");
}

/// The Chief's CLI says what it does with its own OSC 7501 in the pane: working makes Hersir working; waiting for you
/// makes it needs you (its own kind, "The Chief waits for you", or one more beside the Inbox); cleared, it counts no
/// more. Its question whether the terminal reads OSC 7501 is answered.
#[test]
fn the_chiefs_cli_counts_by_its_own_osc_7501() {
    let (mut s, rec) = configured(Settings::default(), 160, 40);
    let inbox = s.app.data.needs_count();
    assert_eq!(s.app.chief_reported(), None, "it said nothing yet");
    // the CLI asks whether its terminal reads OSC 7501: yes
    output(&mut s, &rec, b"\x1b]7501;?\x1b\\");
    let answers = rec.inputs().join("");
    assert!(answers.contains("\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\"), "{answers:?}");
    // with nothing else going on
    no_card_needs_you(&mut s.app);
    s.app.data.chats.clear();
    s.app.data.live.clear();
    output(&mut s, &rec, b"\x1b]7501;state=working:app=claude\x1b\\");
    assert_eq!(s.app.chief_reported(), Some(Reported::Working));
    assert_eq!(outside::status(&s.app), Status { state: "working", kind: None, msg: Some("The Chief works".into()) });
    assert_eq!(outside::title(&s.app), "Hersir");
    output(&mut s, &rec, b"\x1b]7501;state=blocked:kind=permission:app=claude\x07");
    assert_eq!(s.app.chief_reported(), Some(Reported::Blocked { kind: Some("permission".into()) }));
    assert_eq!(
        outside::status(&s.app),
        Status { state: "blocked", kind: Some("permission".into()), msg: Some("The Chief waits for you".into()) }
    );
    assert_eq!(outside::title(&s.app), "Hersir · 1 needs you");
    output(&mut s, &rec, b"\x1b]7501;state=idle\x1b\\");
    assert_eq!(s.app.chief_reported(), Some(Reported::Idle));
    assert_eq!(outside::status(&s.app).state, "idle");
    output(&mut s, &rec, b"\x1b]7501;state=done\x1b\\");
    assert_eq!(s.app.chief_reported(), Some(Reported::Idle));
    // by record: blocked in one beats working in another; clearing it leaves the other
    output(&mut s, &rec, b"\x1b]7501;state=working:id=task1\x1b\\\x1b]7501;state=blocked:kind=question:id=task2\x1b\\");
    assert!(matches!(s.app.chief_reported(), Some(Reported::Blocked { .. })));
    output(&mut s, &rec, b"\x1b]7501;state=clear:id=task2\x1b\\");
    assert_eq!(s.app.chief_reported(), Some(Reported::Working));
    // clear without an id clears all of it
    output(&mut s, &rec, b"\x1b]7501;state=clear\x1b\\");
    assert_eq!(s.app.chief_reported(), None);
    // a state it doesn't know is ignored
    output(&mut s, &rec, b"\x1b]7501;state=sleepy\x1b\\");
    assert_eq!(s.app.chief_reported(), None);
    // with the Inbox too: the Chief waiting is one more, kind question
    let (mut s, rec) = configured(Settings::default(), 160, 40);
    output(&mut s, &rec, b"\x1b]7501;state=blocked:kind=auth\x1b\\");
    assert_eq!(outside::status(&s.app), Status { state: "blocked", kind: Some("question".into()), msg: Some(format!("{} need you", inbox + 1)) });
    assert_eq!(outside::title(&s.app), format!("Hersir · {} need you", inbox + 1));
}

/// The report's payload as the protocol reads it.
#[test]
fn an_osc_7501_report_read() {
    assert_eq!(outside::parse_report(b"state=working"), Some((String::new(), Some(Reported::Working))));
    assert_eq!(outside::parse_report(b"state=blocked:kind=permission:id=a/b"), Some(("a/b".into(), Some(Reported::Blocked { kind: Some("permission".into()) }))));
    assert_eq!(outside::parse_report(b"state=blocked:kind=lunch"), Some((String::new(), Some(Reported::Blocked { kind: None }))));
    assert_eq!(outside::parse_report(b"state=error"), Some((String::new(), Some(Reported::Idle))));
    assert_eq!(outside::parse_report(b"state=clear:id=x"), Some(("x".into(), None)));
    assert_eq!(outside::parse_report(b"app=claude"), None, "no state");
    assert_eq!(outside::parse_report(b"state=what"), None);
    assert_eq!(outside::parse_report(b"\xff\xfe"), None);
    assert_eq!(outside::together([&Reported::Idle, &Reported::Working]), Some(Reported::Working));
    assert_eq!(outside::together(std::iter::empty()), None);
}

/// The bytes: OSC 7501 with `app=hersir` and the message in base64, ended by ST; `state=clear` at the exit; inside tmux
/// wrapped in its passthrough with each ESC doubled.
#[test]
fn the_status_as_the_terminal_gets_it() {
    let st = Status { state: "blocked", kind: Some("question".into()), msg: Some("2 need you".into()) };
    let want = format!("\x1b]7501;state=blocked:kind=question:app=hersir:msg={}\x1b\\", b64("2 need you"));
    assert_eq!(text(&outside::status_bytes(Some(&st), false)), want);
    let idle = Status { state: "idle", kind: None, msg: None };
    assert_eq!(text(&outside::status_bytes(Some(&idle), false)), "\x1b]7501;state=idle:app=hersir\x1b\\");
    assert_eq!(text(&outside::status_bytes(None, false)), "\x1b]7501;state=clear\x1b\\");
    assert_eq!(
        text(&outside::status_bytes(None, true)),
        "\x1bPtmux;\x1b\x1b]7501;state=clear\x1b\x1b\\\x1b\\",
        "tmux's passthrough, each ESC doubled"
    );
    assert_eq!(text(&outside::title_bytes("Hersir · 2 need you")), "\x1b]2;Hersir · 2 need you\x07");
    assert_eq!(text(&outside::title_bytes("a\x1bb\x07c")), "\x1b]2;abc\x07", "no control characters in the title");
}

// ---- Outside: what is written, when ----

/// By default: the status and the title once, again only when they change; the title pushed first; at the exit the
/// status cleared and the terminal's own title back. Nothing for what didn't change.
#[test]
fn the_status_and_the_title_are_written_when_they_change_and_undone_at_the_exit() {
    let (mut s, _) = configured(Settings::default(), 160, 40);
    let mut out = Outside::new(&Settings::default(), no_env);
    assert_eq!(out.exit(), Vec::<u8>::new(), "nothing to undo before anything was written");
    let n = s.app.data.needs_count();
    let first = text(&out.update(&s.app));
    let status = format!("\x1b]7501;state=blocked:kind=question:app=hersir:msg={}\x1b\\", b64(&format!("{n} need you")));
    let title = format!("\x1b]2;Hersir · {n} need you\x07");
    assert_eq!(first, format!("{status}\x1b[22;0t{title}"));
    assert_eq!(out.update(&s.app), Vec::<u8>::new(), "nothing changed");
    // nothing needs you now: idle or working, and the title says Hersir
    no_card_needs_you(&mut s.app);
    s.app.data.chats.clear();
    s.app.data.live.clear();
    let next = text(&out.update(&s.app));
    assert_eq!(next, "\x1b]7501;state=idle:app=hersir\x1b\\\x1b]2;Hersir\x07", "no second push");
    assert_eq!(text(&out.exit()), "\x1b]7501;state=clear\x1b\\\x1b]2;\x07\x1b[23;0t");
    assert!(!first.contains("\x07\x07"));
}

/// `status = false` and `title = false`: neither is written, nor undone; inside tmux the status goes through its
/// passthrough and the title doesn't.
#[test]
fn status_and_title_off_and_inside_tmux() {
    let (s, _) = configured(Settings::default(), 160, 40);
    let off = config::parse("status = false\ntitle = false\n").settings;
    let mut out = Outside::new(&off, no_env);
    assert_eq!(out.update(&s.app), Vec::<u8>::new());
    assert_eq!(out.exit(), Vec::<u8>::new());
    let only_title = config::parse("status = false\n").settings;
    let mut out = Outside::new(&only_title, no_env);
    let t = text(&out.update(&s.app));
    assert!(t.starts_with("\x1b[22;0t\x1b]2;Hersir · ") && !t.contains("7501"), "{t:?}");
    let only_status = config::parse("title = false\n").settings;
    let mut out = Outside::new(&only_status, no_env);
    let t = text(&out.update(&s.app));
    assert!(t.starts_with("\x1b]7501;state=blocked") && !t.contains("\x1b]2;"), "{t:?}");
    assert_eq!(text(&out.exit()), "\x1b]7501;state=clear\x1b\\");
    // tmux
    let tmux = |k: &str| (k == "TMUX").then(|| "/tmp/tmux-1000/default,1234,0".to_string());
    let mut out = Outside::new(&Settings::default(), tmux);
    let t = text(&out.update(&s.app));
    assert!(t.starts_with("\x1bPtmux;\x1b\x1b]7501;state=blocked"), "{t:?}");
    assert!(t.contains("\x1b\x1b\\\x1b\\\x1b[22;0t\x1b]2;Hersir · "), "the title as it is: {t:?}");
    assert!(text(&out.exit()).starts_with("\x1bPtmux;\x1b\x1b]7501;state=clear"));
    // TMUX empty is not tmux
    let mut out = Outside::new(&Settings::default(), |k: &str| (k == "TMUX").then(String::new));
    assert!(text(&out.update(&s.app)).starts_with("\x1b]7501;"));
}

/// The bell: never by default; with `bell = true` once for something new that needs you while the terminal isn't
/// focused (or never said), not for what needed you at the start, not while focused, not twice.
#[test]
fn the_bell_rings_once_for_something_new_while_away() {
    let only_bell = config::parse("bell = true\ntitle = false\nstatus = false\n").settings;
    let (mut s, rec) = configured(Settings::default(), 160, 40);
    let mut bell = Outside::new(&only_bell, no_env);
    let mut quiet = Outside::new(&config::parse("title = false\nstatus = false\n").settings, no_env);
    assert_eq!(bell.update(&s.app), Vec::<u8>::new(), "nothing rings for what needed you at the start");
    assert_eq!(quiet.update(&s.app), Vec::<u8>::new());
    // a card that needs you goes, and comes back: it is new
    let i = s.app.data.tasks.iter().position(|t| s.app.data.needs_you(t)).unwrap();
    let card = s.app.data.tasks.remove(i);
    assert_eq!(bell.update(&s.app), Vec::<u8>::new(), "one less rings nothing");
    s.app.data.tasks.push(card.clone());
    s.app.terminal_focus = Some(false);
    assert_eq!(bell.update(&s.app), b"\x07", "once, away");
    assert_eq!(bell.update(&s.app), Vec::<u8>::new(), "not again for the same");
    // focused: nothing
    s.app.data.tasks.retain(|t| t.id != card.id);
    bell.update(&s.app);
    s.app.data.tasks.push(card.clone());
    s.app.terminal_focus = Some(true);
    assert_eq!(bell.update(&s.app), Vec::<u8>::new(), "not while focused");
    // never told: rings (a terminal without focus events)
    s.app.data.tasks.retain(|t| t.id != card.id);
    bell.update(&s.app);
    s.app.data.tasks.push(card.clone());
    s.app.terminal_focus = None;
    assert_eq!(bell.update(&s.app), b"\x07");
    // the Chief's CLI starting to wait is new too
    s.app.terminal_focus = Some(false);
    output(&mut s, &rec, b"\x1b]7501;state=blocked:kind=permission\x1b\\");
    assert_eq!(bell.update(&s.app), b"\x07");
    // a chat that waits is new too
    let chats = std::mem::take(&mut s.app.data.chats);
    bell.update(&s.app);
    s.app.data.chats = chats;
    if s.app.data.needs_count() > 0 && !hersir_tui::inbox::waiting_chats(&s.app.data.chats).is_empty() {
        assert_eq!(bell.update(&s.app), b"\x07");
    }
    // by default, never
    let (mut s, _) = configured(Settings::default(), 160, 40);
    s.app.terminal_focus = Some(false);
    let mut default = Outside::new(&Settings::default(), no_env);
    default.update(&s.app);
    let i = s.app.data.tasks.iter().position(|t| s.app.data.needs_you(t)).unwrap();
    let card = s.app.data.tasks.remove(i);
    default.update(&s.app);
    s.app.data.tasks.push(card);
    let t = text(&default.update(&s.app));
    assert!(!t.contains("\x07\x07") && t.matches('\x07').count() == t.matches("\x1b]2;").count(), "no BEL but the title's end: {t:?}");
    assert_eq!(quiet.update(&s.app), Vec::<u8>::new());
}

// ---- colours and the theme ----

/// `color = "auto"`: COLORTERM, then TERM (a -direct one, or a terminal known for 24-bit colour), TERM_PROGRAM and
/// Windows Terminal; `TERM=dumb` none; else 256.
#[test]
fn colours_from_the_terminal() {
    let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
    assert_eq!(theme::colors_from(&env(&[("COLORTERM", "truecolor"), ("TERM", "tmux-256color")])), Colors::TrueColor);
    assert_eq!(theme::colors_from(&env(&[("COLORTERM", "24bit")])), Colors::TrueColor);
    assert_eq!(theme::colors_from(&env(&[("COLORTERM", "yes"), ("TERM", "xterm-256color")])), Colors::Ansi256);
    for term in ["xterm-kitty", "xterm-ghostty", "alacritty", "wezterm", "foot", "xterm-direct", "tmux-direct"] {
        assert_eq!(theme::colors_from(&env(Box::leak(Box::new([("TERM", term)])))), Colors::TrueColor, "{term}");
    }
    for program in ["iTerm.app", "WezTerm", "ghostty", "vscode"] {
        let pairs: &'static [(&str, &str)] = Box::leak(Box::new([("TERM", "xterm-256color"), ("TERM_PROGRAM", program)]));
        assert_eq!(theme::colors_from(&env(pairs)), Colors::TrueColor, "{program}");
    }
    assert_eq!(theme::colors_from(&env(&[("TERM", "xterm-256color"), ("WT_SESSION", "abc")])), Colors::TrueColor);
    assert_eq!(theme::colors_from(&env(&[("TERM", "xterm-256color"), ("WT_SESSION", "")])), Colors::Ansi256);
    assert_eq!(theme::colors_from(&env(&[("TERM", "dumb")])), Colors::Off);
    for term in ["xterm-256color", "tmux-256color", "screen-256color", "linux", "xterm"] {
        let pairs: &'static [(&str, &str)] = Box::leak(Box::new([("TERM", term), ("TERM_PROGRAM", "Apple_Terminal")]));
        assert_eq!(theme::colors_from(&env(pairs)), Colors::Ansi256, "{term}");
    }
    assert_eq!(theme::colors_from(&env(&[])), Colors::Ansi256);
    // the setting wins over auto; NO_COLOR wins over both
    assert_eq!(Theme::chosen(Mode::Dark, Some(Colors::Ansi256), env(&[("COLORTERM", "truecolor")])).colors, Colors::Ansi256);
    assert_eq!(Theme::chosen(Mode::Dark, Some(Colors::TrueColor), env(&[("TERM", "linux")])).colors, Colors::TrueColor);
    assert_eq!(Theme::chosen(Mode::Dark, None, env(&[("COLORTERM", "truecolor")])).colors, Colors::TrueColor);
    assert_eq!(Theme::chosen(Mode::Dark, Some(Colors::TrueColor), env(&[("NO_COLOR", "1")])).colors, Colors::Off);
    assert_eq!(Theme::chosen(Mode::Dark, None, env(&[("NO_COLOR", "1"), ("COLORTERM", "truecolor")])).colors, Colors::Off);
    assert_eq!(Theme::chosen(Mode::Dark, None, env(&[("NO_COLOR", ""), ("COLORTERM", "truecolor")])).colors, Colors::TrueColor, "NO_COLOR empty counts as unset");
    assert_eq!(Theme::chosen(Mode::Light, Some(Colors::Off), env(&[])).mode, Mode::Light);
}

/// `theme = "auto"`: light or dark from the terminal's background (its OSC 11 answer), else COLORFGBG.
#[test]
fn the_theme_from_the_terminals_background() {
    assert_eq!(theme::parse_background(b"\x1b]11;rgb:ffff/ffff/ffff\x1b\\"), Some((255, 255, 255)));
    assert_eq!(theme::parse_background(b"\x1b]11;rgb:1e1e/1e1e/2e2e\x07"), Some((30, 30, 46)));
    assert_eq!(theme::parse_background(b"\x1b]11;rgb:ff/80/00\x07"), Some((255, 128, 0)));
    assert_eq!(theme::parse_background(b"\x1b]11;rgb:f/8/0\x07"), Some((255, 136, 0)));
    assert_eq!(theme::parse_background(b"\x1b[?62;22c\x1b]11;rgb:0000/0000/0000\x1b\\"), Some((0, 0, 0)), "anywhere in what came");
    assert_eq!(theme::parse_background(b"\x1b[?62;22c"), None, "only DA1: no background");
    assert_eq!(theme::parse_background(b"\x1b]11;rgb:zz/00/00\x07"), None);
    assert_eq!(theme::parse_background(b"\x1b]11;rgb:ff/ff\x07"), None);
    assert_eq!(theme::parse_background(b"\x1b]11;rgb:ffff/ffff/ffff"), None, "not ended");
    assert_eq!(theme::parse_background(b""), None);
    assert_eq!(theme::mode_of((255, 255, 255)), Mode::Light);
    assert_eq!(theme::mode_of((250, 244, 230)), Mode::Light);
    assert_eq!(theme::mode_of((0, 0, 0)), Mode::Dark);
    assert_eq!(theme::mode_of((30, 30, 46)), Mode::Dark);
    assert_eq!(theme::mode_of((0, 0, 255)), Mode::Dark, "blue is dark");
    let env = |v: &'static str| move |k: &str| (k == "COLORFGBG").then(|| v.to_string());
    assert_eq!(theme::mode_from_colorfgbg(&env("15;0")), Some(Mode::Dark));
    assert_eq!(theme::mode_from_colorfgbg(&env("0;15")), Some(Mode::Light));
    assert_eq!(theme::mode_from_colorfgbg(&env("0;default;15")), Some(Mode::Light));
    assert_eq!(theme::mode_from_colorfgbg(&env("0;7")), Some(Mode::Light));
    assert_eq!(theme::mode_from_colorfgbg(&env("15;8")), Some(Mode::Dark));
    assert_eq!(theme::mode_from_colorfgbg(&env("15;default")), None);
    assert_eq!(theme::mode_from_colorfgbg(&no_env), None);
}

/// Leaves out every card that needs you (the chats stay).
fn no_card_needs_you(app: &mut hersir_tui::app::App) {
    let you = app.data.you_id.clone();
    app.data.tasks.retain(|t| !hersir_tui::inbox::needs_you(t, &you));
}
