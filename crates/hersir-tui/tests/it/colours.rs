//! The colours: NO_COLOR draws without any, dark and light are both readable in truecolor and in 256 colours, and
//! "working", "needs you" and focus each have their own colour.
use crate::support::{NOW, Screen};
use hersir_tui::demo::DemoSource;
use hersir_tui::theme::{self, Colors, Ground, Mode, Theme, nearest_256};
use ratatui::style::{Color, Modifier};

fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
}

/// The screens to look at: the board, the board with the team picker, a card (GFW-1, every kind of Markdown), the keys.
const STATES: &[&str] = &["", "j", "t", "p", "l l j Enter", "l j Enter", "?", "/ m o l"];

fn screens(theme: Theme, w: u16, h: u16) -> Vec<(String, Screen)> {
    STATES.iter().map(|keys| {
        let mut s = Screen::with(Box::new(DemoSource::at(NOW)), theme, w, h);
        s.keys(keys);
        (keys.to_string(), s)
    }).collect()
}

#[test]
fn no_color_turns_colour_off_and_colorterm_picks_truecolor() {
    assert_eq!(Theme::detect(Mode::Dark, env(&[("NO_COLOR", "1")])).colors, Colors::Off);
    assert_eq!(Theme::detect(Mode::Light, env(&[("NO_COLOR", "1"), ("COLORTERM", "truecolor")])).colors, Colors::Off);
    // NO_COLOR set but empty doesn't count (no-color.org)
    assert_eq!(Theme::detect(Mode::Dark, env(&[("NO_COLOR", ""), ("COLORTERM", "truecolor")])).colors, Colors::TrueColor);
    assert_eq!(Theme::detect(Mode::Dark, env(&[("COLORTERM", "24bit")])).colors, Colors::TrueColor);
    assert_eq!(Theme::detect(Mode::Dark, env(&[("COLORTERM", "yes")])).colors, Colors::Ansi256);
    assert_eq!(Theme::detect(Mode::Dark, env(&[])).colors, Colors::Ansi256);
}

/// With NO_COLOR not a cell has a colour, not even the background; the marks keep their shapes, the selected card is
/// reversed, focus and headings are bold.
#[test]
fn no_color_draws_without_colour() {
    let theme = Theme::detect(Mode::Dark, env(&[("NO_COLOR", "1"), ("COLORTERM", "truecolor")]));
    for (w, h) in [(120, 40), (60, 24)] {
        for (keys, s) in screens(theme, w, h) {
            for y in 0..h {
                for x in 0..w {
                    let c = s.cell(x, y);
                    assert!(c.fg == Color::Reset && c.bg == Color::Reset, "a colour at {x},{y} after {keys:?} at {w}: {c:?}");
                }
            }
        }
    }
    let s = Screen::with(Box::new(DemoSource::at(NOW)), theme, 160, 30);
    s.assert_shows("● GFW-1");
    s.assert_shows("◆ GFW-5");
    let (x, y) = s.find("KADE-4").unwrap();
    assert!(s.cell(x, y).modifier.contains(Modifier::REVERSED), "the selected card is reversed");
    let (x, y) = s.find("Backlog").unwrap();
    assert!(s.cell(x, y).modifier.contains(Modifier::BOLD), "the selected column's name is bold");
    // the light theme without colour is the same screen
    let light = Screen::with(Box::new(DemoSource::at(NOW)), Theme::detect(Mode::Light, env(&[("NO_COLOR", "1")])), 160, 30);
    assert_eq!(light.text(), s.text());
}

/// An Indexed colour as RGB: the 6×6×6 cube and the greys (the first 16 are the terminal's own, so never).
fn rgb(c: Color) -> (u8, u8, u8) {
    match c {
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Indexed(i) if (16..232).contains(&i) => {
            const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
            let i = i - 16;
            (LEVELS[(i / 36) as usize], LEVELS[(i / 6 % 6) as usize], LEVELS[(i % 6) as usize])
        }
        Color::Indexed(i) if i >= 232 => {
            let v = 8 + 10 * (i - 232);
            (v, v, v)
        }
        other => panic!("not a colour of Hersir's: {other:?}"),
    }
}

fn luminance((r, g, b): (u8, u8, u8)) -> f64 {
    let ch = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
}

/// WCAG's contrast ratio.
fn contrast(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Dark and light, truecolor and 256 colours: every character hersir-tui draws (not the rules and borders) has a
/// foreground and a background of Hersir's, at 3:1 at least (WCAG's floor for large text and UI parts); plain text on
/// the screen's background at 4.5:1 (WCAG AA).
#[test]
fn dark_and_light_are_readable() {
    let lines = "─│┌┐└┘";
    for mode in [Mode::Dark, Mode::Light] {
        for colors in [Colors::TrueColor, Colors::Ansi256] {
            let theme = Theme::new(mode, colors);
            let screen_bg = rgb(theme.base().bg.unwrap());
            let text_fg = rgb(theme.text().fg.unwrap());
            assert!(contrast(text_fg, screen_bg) >= 4.5, "text on the screen in {mode:?} {colors:?}: {:.2}", contrast(text_fg, screen_bg));
            let mut worst = (f64::MAX, String::new());
            for (keys, s) in screens(theme, 120, 40) {
                // the Chief's session (GA-413) shows the CLI's own colours: its first 16 are the terminal's theme, as
                // the CLI gets them on its own; its default colours are Hersir's, and checked as the rest
                let session = {
                    let a = s.app.areas[0];
                    ratatui::layout::Rect { y: a.y + 1, height: a.height.saturating_sub(1), ..a }
                };
                for y in 0..40 {
                    for x in 0..120 {
                        let c = s.cell(x, y);
                        let sym = c.symbol();
                        if sym.trim().is_empty() || lines.contains(sym) {
                            continue;
                        }
                        let clis_own = |c: Color| matches!(c, Color::Indexed(i) if i < 16);
                        if session.contains(ratatui::layout::Position { x, y }) && (clis_own(c.fg) || clis_own(c.bg)) {
                            continue;
                        }
                        if c.fg == Color::Reset || c.bg == Color::Reset {
                            panic!("{sym:?} at {x},{y} after {keys:?} in {mode:?} {colors:?} has the terminal's own colours: {c:?}");
                        }
                        let (fg, bg) = (rgb(c.fg), rgb(c.bg));
                        let (fg, bg) = if c.modifier.contains(Modifier::REVERSED) { (bg, fg) } else { (fg, bg) };
                        let ratio = contrast(fg, bg);
                        if ratio < worst.0 {
                            worst = (ratio, format!("{sym:?} at {x},{y} after {keys:?}: {:?} on {:?}", c.fg, c.bg));
                        }
                    }
                }
            }
            assert!(worst.0 >= 3.0, "{mode:?} {colors:?}: the least contrast is {:.2}, {}", worst.0, worst.1);
        }
    }
}

/// GA-430: a fixed theme (`--theme`, config.toml's `theme`) paints Hersir's own `island`, light too (so it reads the same
/// in a dark terminal), and so does auto when nothing said the terminal's background; auto with the background known
/// (OSC 11 or COLORFGBG) paints none: the terminal's own (Reset) shows.
#[test]
fn each_theme_paints_its_background() {
    let never = || -> Option<(u8, u8, u8)> { panic!("a fixed theme asks the terminal nothing") };
    let colorfgbg = env(&[("COLORFGBG", "15;0")]);
    let island_cases = [
        ("--theme dark", theme::pick(Some(Mode::Dark), never, &colorfgbg), Color::Rgb(0x18, 0x1a, 0x1c)),
        ("--theme light", theme::pick(Some(Mode::Light), never, &colorfgbg), Color::Rgb(0xff, 0xff, 0xff)),
        ("no OSC 11 answer, no COLORFGBG", theme::pick(None, || None, &env(&[])), Color::Rgb(0x18, 0x1a, 0x1c)),
    ];
    for (why, (mode, ground), bg) in island_cases {
        assert_eq!(ground, Ground::Island, "{why}");
        let s = Screen::with(Box::new(DemoSource::at(NOW)), Theme::new(mode, Colors::TrueColor).on(ground), 120, 30);
        // an empty spot in the Chief's pane
        assert_eq!(s.cell(2, 5).bg, bg, "{why}");
        assert_eq!(s.cell(2, 5).symbol(), " ");
        // Theme::new is on island too, as before
        let plain = Screen::with(Box::new(DemoSource::at(NOW)), Theme::new(mode, Colors::TrueColor), 120, 30);
        assert_eq!(plain.cell(2, 5).bg, bg, "{why}: Theme::new");
    }
    let known = [
        ("OSC 11 dark", theme::pick(None, || theme::parse_background(DARK_OSC11), &env(&[]))),
        ("OSC 11 light", theme::pick(None, || theme::parse_background(LIGHT_OSC11), &env(&[]))),
        ("COLORFGBG 15;0", theme::pick(None, || None, &colorfgbg)),
        ("COLORFGBG 0;15", theme::pick(None, || None, &env(&[("COLORFGBG", "0;15")]))),
    ];
    for (why, (mode, ground)) in known {
        assert!(matches!(ground, Ground::Terminal(_)), "{why}: {ground:?}");
        for colors in [Colors::TrueColor, Colors::Ansi256] {
            let t = Theme::new(mode, colors).on(ground);
            assert_eq!(t.base().bg, Some(Color::Reset), "{why} {colors:?}");
            assert_eq!(t.screen_color(), Color::Reset, "{why} {colors:?}");
            let s = Screen::with(Box::new(DemoSource::at(NOW)), t, 120, 30);
            assert_eq!(s.cell(2, 5).bg, Color::Reset, "{why} {colors:?}");
            assert_eq!(s.cell(2, 5).symbol(), " ");
        }
    }
}

// ---- GA-430: on the theme auto with the terminal's background known, hersir-tui draws on it ----

/// The card's example answers to OSC 11: a dark background (#1a1b26) and a light one (#fdf6e3).
const DARK_OSC11: &[u8] = b"\x1b]11;rgb:1a1a/1b1b/2626\x1b\\";
const LIGHT_OSC11: &[u8] = b"\x1b]11;rgb:fdfd/f6f6/e3e3\x07";

/// Lets a list's finder finish, drawing as the program does.
fn settle(s: &mut Screen) {
    for _ in 0..1000 {
        if !s.app.busy() {
            break;
        }
        s.app.tick();
    }
    s.draw();
}

/// A `>` command, as typed.
fn command(s: &mut Screen, line: &str) {
    s.keys(">").typed(line);
    settle(s);
    s.keys("Enter");
    settle(s);
}

/// The backgrounds on the screen, with how many cells have each.
fn backgrounds(s: &Screen) -> std::collections::BTreeMap<String, usize> {
    let mut seen = std::collections::BTreeMap::new();
    for y in 0..s.height() {
        for x in 0..s.width() {
            *seen.entry(format!("{:?}", s.cell(x, y).bg)).or_insert(0) += 1;
        }
    }
    seen
}

fn hex(v: u32) -> Color {
    Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// What `pick` chooses: a fixed theme first (the terminal isn't asked), then the terminal's OSC 11 answer, then
/// COLORFGBG, else dark on island.
#[test]
fn pick_chooses_dark_or_light_and_what_the_screen_is_drawn_on() {
    let none = env(&[]);
    assert_eq!(theme::pick(None, || theme::parse_background(DARK_OSC11), &none), (Mode::Dark, Ground::Terminal(Some((0x1a, 0x1b, 0x26)))));
    assert_eq!(theme::pick(None, || theme::parse_background(LIGHT_OSC11), &none), (Mode::Light, Ground::Terminal(Some((0xfd, 0xf6, 0xe3)))));
    // OSC 11 wins over COLORFGBG
    assert_eq!(
        theme::pick(None, || theme::parse_background(LIGHT_OSC11), &env(&[("COLORFGBG", "15;0")])),
        (Mode::Light, Ground::Terminal(Some((0xfd, 0xf6, 0xe3))))
    );
    // only COLORFGBG: dark or light from it, on the terminal's own background whose colour isn't known
    assert_eq!(theme::pick(None, || None, &env(&[("COLORFGBG", "15;0")])), (Mode::Dark, Ground::Terminal(None)));
    assert_eq!(theme::pick(None, || None, &env(&[("COLORFGBG", "0;15")])), (Mode::Light, Ground::Terminal(None)));
    // nothing said it: dark on island
    assert_eq!(theme::pick(None, || None, &none), (Mode::Dark, Ground::Island));
    assert_eq!(theme::pick(None, || None, &env(&[("COLORFGBG", "nonsense")])), (Mode::Dark, Ground::Island));
    // a fixed theme never asks and paints island, whatever COLORFGBG says
    let mut asked = false;
    assert_eq!(theme::pick(Some(Mode::Light), || { asked = true; theme::parse_background(DARK_OSC11) }, &env(&[("COLORFGBG", "15;0")])), (Mode::Light, Ground::Island));
    assert!(!asked, "a fixed theme asks the terminal nothing");
    assert_eq!(theme::pick(Some(Mode::Dark), || None, &env(&[("COLORFGBG", "0;15")])), (Mode::Dark, Ground::Island));
    // what a CLI asking OSC 11 gets: the terminal's own when it answered, else island
    let t = |ground| Theme::new(Mode::Dark, Colors::TrueColor).on(ground);
    assert_eq!(t(Ground::Terminal(Some((0x1a, 0x1b, 0x26)))).screen_rgb(), (0x1a, 0x1b, 0x26));
    assert_eq!(t(Ground::Terminal(None)).screen_rgb(), (0x18, 0x1a, 0x1c));
    assert_eq!(t(Ground::Island).screen_rgb(), (0x18, 0x1a, 0x1c));
    assert_eq!(Theme::new(Mode::Light, Colors::TrueColor).on(Ground::Terminal(None)).screen_rgb(), (0xff, 0xff, 0xff));
}

/// The card's views on a known dark (#1a1b26) and light (#fdf6e3) background, in truecolor and 256 colours: the board,
/// the Inbox, a card (KADE-? and GFW-1), the sidebar at 120×40 and the status bar paint no `island` anywhere, the
/// screen's empty cells and the status bar's are the terminal's own (Reset), and the only fills are the kept ones.
#[test]
fn on_a_known_background_the_views_paint_no_island() {
    for (osc, island, kept) in [
        // dark: selected, side, raised, float, diff-add-soft, diff-del-soft, diff-fold
        (DARK_OSC11, 0x181a1c_u32, [0x2e3138_u32, 0x141519, 0x1f2125, 0x22242a, 0x1d2b27, 0x2e2324, 0x202228]),
        // light (float is #ffffff, island's colour, so nothing floats in these views)
        (LIGHT_OSC11, 0xffffff, [0xe6e9f0, 0xf3f4f7, 0xf0f2f5, 0xffffff, 0xeaf8ef, 0xfdefef, 0xf1f3f8]),
    ] {
        let (mode, ground) = theme::pick(None, || theme::parse_background(osc), &env(&[]));
        assert!(matches!(ground, Ground::Terminal(Some(_))));
        for colors in [Colors::TrueColor, Colors::Ansi256] {
            let t = Theme::new(mode, colors).on(ground);
            let as_drawn = |v: u32| t.rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
            let kept: Vec<Color> = kept.iter().map(|&v| as_drawn(v)).collect();
            for (what, keys, sidebar) in [
                ("the board", "", false),
                ("the Inbox", "i", false),
                ("a card", "l j Enter", false),
                ("GFW-1", "l l j Enter", false),
                ("the sidebar", "", true),
            ] {
                let mut s = Screen::with(Box::new(DemoSource::at(NOW)), t, 120, 40);
                s.keys(keys);
                if sidebar {
                    command(&mut s, "sidebar");
                    assert!(s.app.side.area.width > 0, "the sidebar shows:\n{}", s.text());
                    let a = s.app.side.area;
                    assert_eq!(s.cell(a.x + a.width - 2, a.y + a.height - 1).bg, Color::Reset, "the sidebar's own cells: {mode:?} {colors:?}");
                }
                if keys == "i" {
                    assert_eq!(s.view(), "inbox", "{}", s.text());
                }
                let seen = backgrounds(&s);
                for y in 0..40 {
                    for x in 0..120 {
                        let bg = s.cell(x, y).bg;
                        // in 256 colours island's nearest can be a kept fill's too: there only Reset and the kept count
                        if colors == Colors::TrueColor {
                            assert_ne!(bg, hex(island), "island at {x},{y} on {what} in {mode:?}: {seen:?}\n{}", s.text());
                        }
                        assert!(bg == Color::Reset || kept.contains(&bg), "{bg:?} at {x},{y} on {what} in {mode:?} {colors:?} isn't a kept fill: {seen:?}");
                    }
                }
                // the status bar (the last row): its empty cells are the terminal's own
                let last = s.height() - 1;
                let blank = (0..120).rev().find(|&x| s.cell(x, last).symbol() == " ").expect("a blank cell in the status bar");
                assert_eq!(s.cell(blank, last).bg, Color::Reset, "the status bar on {what} in {mode:?} {colors:?}");
                // most of the screen is the terminal's own
                assert!(seen.get("Reset").copied().unwrap_or(0) > 120 * 40 / 2, "{what} in {mode:?} {colors:?}: {seen:?}");
            }
        }
    }
}

/// On a known background these keep their own fill, as before: the selected card, the keys (`?`), the command line's
/// list, a form, the sidebar under 80 columns (float), code blocks (side), `code` in text (raised), and the diff's added,
/// removed and folded lines.
#[test]
fn on_a_known_background_the_kept_fills_stay() {
    let (mode, ground) = theme::pick(None, || theme::parse_background(DARK_OSC11), &env(&[]));
    let t = Theme::new(mode, Colors::TrueColor).on(ground);
    let has = |s: &Screen, v: u32| backgrounds(s).contains_key(&format!("{:?}", hex(v)));
    let (selected, side, raised, float) = (0x2e3138, 0x141519, 0x1f2125, 0x22242a);
    // the selected card
    let s = Screen::with(Box::new(DemoSource::at(NOW)), t, 160, 40);
    let (x, y) = s.find("KADE-4").expect("the selected card");
    assert_eq!(s.cell(x, y).bg, hex(selected), "the selected card keeps selected");
    // the keys
    let mut s = Screen::with(Box::new(DemoSource::at(NOW)), t, 120, 40);
    s.keys("?");
    assert!(has(&s, float), "the keys float: {:?}", backgrounds(&s));
    // the command line's list
    let mut s = Screen::with(Box::new(DemoSource::at(NOW)), t, 120, 40);
    s.keys(">").typed("s");
    settle(&mut s);
    assert!(has(&s, float), "the command line's list floats: {:?}\n{}", backgrounds(&s), s.text());
    // a form
    let mut s = Screen::with(Box::new(DemoSource::at(NOW)), t, 120, 30);
    command(&mut s, "project add");
    assert!(s.app.form.is_some(), "a form opens:\n{}", s.text());
    assert!(has(&s, float), "a form floats: {:?}", backgrounds(&s));
    // the sidebar under 80 columns floats
    let mut s = Screen::with(Box::new(DemoSource::at(NOW)), t, 70, 30);
    command(&mut s, "sidebar");
    let a = s.app.side.area;
    assert!(a.width > 0, "the sidebar shows:\n{}", s.text());
    assert_eq!(s.cell(a.x + 1, a.y + a.height - 1).bg, hex(float), "the sidebar under 80 floats: {:?}", backgrounds(&s));
    // GFW-1's Markdown: a code block on side, code in text on raised
    let mut s = Screen::with(Box::new(DemoSource::at(NOW)), t, 160, 80);
    s.keys("l l j Enter");
    assert!(has(&s, side), "a code block keeps side: {:?}\n{}", backgrounds(&s), s.text());
    assert!(has(&s, raised), "code in text keeps raised: {:?}", backgrounds(&s));
    // GFW-1's changes: added and removed lines
    s.keys("c Enter");
    s.assert_shows("MollieWebhookController.php");
    let b = backgrounds(&s);
    for (what, v) in [("diff-add-soft", 0x1d2b27), ("diff-del-soft", 0x2e2324)] {
        assert!(has(&s, v), "{what} stays: {b:?}\n{}", s.text());
    }
    assert!(!has(&s, 0x181a1c), "and no island: {b:?}");
    // folded lines: a file of 200 lines with one change, so the unchanged ones fold
    let old: Vec<String> = (1..=200).map(|i| format!("line {i}")).collect();
    let mut new = old.clone();
    new[99] = "changed 100".into();
    let diff = serde_json::json!({ "path": "big.txt", "oldText": old.join("\n") + "\n", "newText": new.join("\n") + "\n",
        "hunks": [{"oldStart": 100, "oldLines": 1, "newStart": 100, "newLines": 1}], "patch": null, "binary": false,
        "tooLarge": false, "oldSize": 2000, "newSize": 2000, "crlf": false });
    let changes = serde_json::json!({ "source": "worktree", "from": "abc", "to": null, "baseLabel": "origin/main", "additions": 1,
        "deletions": 1, "files": [{ "path": "big.txt", "status": "modified", "additions": 1, "deletions": 1 }], "note": null });
    let source = BigDiff { demo: DemoSource::at(NOW), changes, diff };
    let mut s = Screen::with(Box::new(source), t, 160, 40);
    s.keys("l l j Enter c Enter");
    s.assert_shows("unchanged lines");
    let (x, y) = s.find("unchanged lines").unwrap();
    assert_eq!(s.cell(x, y).bg, hex(0x202228), "a fold keeps diff-fold:\n{}", s.text());
    assert!(!has(&s, 0x181a1c), "and no island: {:?}", backgrounds(&s));
}

/// The demo data, with a card's changes and its file's diff answered by the test.
struct BigDiff {
    demo: DemoSource,
    changes: serde_json::Value,
    diff: serde_json::Value,
}

impl hersir_tui::source::Source for BigDiff {
    fn call(&self, cmd: &str, args: serde_json::Value) -> hersir_tui::source::Answer<serde_json::Value> {
        match cmd {
            "card_changes" => Ok(self.changes.clone()),
            "card_file_diff" => Ok(self.diff.clone()),
            _ => self.demo.call(cmd, args),
        }
    }

    fn connection(&self) -> hersir_tui::source::Connection {
        self.demo.connection()
    }
}

/// NO_COLOR on a known background: no colour at all, as before.
#[test]
fn no_color_on_a_known_background_draws_without_colour() {
    let (mode, ground) = theme::pick(None, || theme::parse_background(DARK_OSC11), &env(&[]));
    let t = Theme::chosen(mode, Some(Colors::TrueColor), env(&[("NO_COLOR", "1"), ("COLORTERM", "truecolor")])).on(ground);
    assert_eq!(t.colors, Colors::Off);
    assert_eq!(t.base().bg, None, "the screen sets no background");
    for (keys, s) in screens(t, 120, 40) {
        for y in 0..40 {
            for x in 0..120 {
                let c = s.cell(x, y);
                assert!(c.fg == Color::Reset && c.bg == Color::Reset, "a colour at {x},{y} after {keys:?}: {c:?}");
            }
        }
    }
}

/// "Working" (teal), "needs you" (gold) and focus (blue) each have one colour, different from each other and from text,
/// in both themes; the marks on the board and in the status bar use them.
#[test]
fn working_needs_you_and_focus_have_their_own_colours() {
    for (mode, teal, gold, blue) in [
        (Mode::Dark, (0x2f, 0xd3, 0xc6), (0xf2, 0xa5, 0x3a), (0x8a, 0xab, 0xff)),
        (Mode::Light, (0x0b, 0x7d, 0x73), (0x9a, 0x58, 0x00), (0x2f, 0x5b, 0xdb)),
    ] {
        let theme = Theme::new(mode, Colors::TrueColor);
        let rgb = |(r, g, b): (u8, u8, u8)| Color::Rgb(r, g, b);
        assert_eq!(theme.live().fg, Some(rgb(teal)));
        assert_eq!(theme.needs().fg, Some(rgb(gold)));
        assert_eq!(theme.focus().fg, Some(rgb(blue)));
        let s = Screen::with(Box::new(DemoSource::at(NOW)), theme, 160, 30);
        let fg = |needle: &str| {
            let (x, y) = s.find(needle).unwrap_or_else(|| panic!("{needle}"));
            s.cell(x, y).fg
        };
        assert_eq!(fg("● GFW-1"), rgb(teal), "{mode:?}");
        assert_eq!(fg("● KADE-6"), rgb(teal));
        assert_eq!(fg("◆ GFW-5"), rgb(gold));
        assert_eq!(fg("◆ 8 need you"), rgb(gold));
        assert_eq!(fg("● 3 at work"), rgb(teal));
        assert_eq!(fg("On hold"), rgb(gold));
        // the focused board's selected column name and team are blue
        assert_eq!(fg("Backlog"), rgb(blue));
        assert_eq!(fg("My team"), rgb(blue));
        // the 256 colours keep them apart too
        let t256 = Theme::new(mode, Colors::Ansi256);
        let (l, n, f, t) = (t256.live().fg, t256.needs().fg, t256.focus().fg, t256.text().fg);
        assert!(l != n && n != f && l != f && l != t && n != t && f != t, "{mode:?}: {l:?} {n:?} {f:?} {t:?}");
        for c in [l, n, f, t] {
            assert!(matches!(c, Some(Color::Indexed(i)) if i >= 16), "never the terminal's own 16: {c:?}");
        }
    }
    assert_eq!(nearest_256(0, 0, 0), 16);
    assert_eq!(nearest_256(255, 255, 255), 231);
}
