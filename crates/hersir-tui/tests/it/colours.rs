//! The colours: NO_COLOR draws without any, dark and light are both readable in truecolor and in 256 colours, and
//! "working", "needs you" and focus each have their own colour.
use crate::support::{NOW, Screen};
use hersir_tui::demo::DemoSource;
use hersir_tui::theme::{Colors, Mode, Theme, nearest_256};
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

/// Light paints its own background (so it reads the same in a dark terminal), and dark its own.
#[test]
fn each_theme_paints_its_background() {
    for (mode, bg) in [(Mode::Dark, Color::Rgb(0x18, 0x1a, 0x1c)), (Mode::Light, Color::Rgb(0xff, 0xff, 0xff))] {
        let s = Screen::with(Box::new(DemoSource::at(NOW)), Theme::new(mode, Colors::TrueColor), 120, 30);
        // an empty spot in the Chief's pane
        assert_eq!(s.cell(2, 5).bg, bg, "{mode:?}");
        assert_eq!(s.cell(2, 5).symbol(), " ");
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
