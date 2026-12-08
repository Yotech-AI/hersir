//! The keys: `?` lists them, every key in design/terminal.md does what it says, q and Ctrl+C close, Tab and Shift+Tab
//! move between panes, and the multiplexers' keys (tmux, Zellij, Herdr) do nothing.
use crate::support::{Screen, key};
use hersir_tui::keys::{GLOBAL, KeyHelp};
use hersir_tui::ui::MOUSE;
use hersir_tui::views::VIEWS;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers, MouseEventKind};

/// The text inside the keys' box, its rows joined and its spaces collapsed (wrapped lines read as one).
fn help_text(s: &Screen) -> String {
    let rows = s.rows();
    let top = rows.iter().position(|r| r.contains("┌") && r.contains(" Keys ")).unwrap_or_else(|| panic!("the keys show:\n{}", s.text()));
    let left = rows[top].chars().position(|c| c == '┌').unwrap();
    let right = rows[top].chars().position(|c| c == '┐').unwrap();
    let mut out = Vec::new();
    for row in &rows[top + 1..] {
        if row.chars().nth(left) == Some('└') {
            break;
        }
        out.push(row.chars().skip(left + 1).take(right - left - 1).collect::<String>());
    }
    out.join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn view_keys(name: &str) -> &'static [KeyHelp] {
    VIEWS.iter().find(|v| v.name == name).unwrap().keys
}

#[test]
fn question_mark_lists_every_views_keys_then_the_focused_views_then_the_mouse() {
    let mut s = Screen::new(120, 60);
    s.keys("?");
    assert!(s.app.help);
    let text = help_text(&s);
    for (section, keys) in [("Every view", GLOBAL), ("Board", view_keys("board")), ("Mouse", MOUSE)] {
        let at = text.find(section).unwrap_or_else(|| panic!("{section} in {text}"));
        for k in keys {
            let line = format!("{} {}", collapse(k.keys), collapse(k.what));
            assert!(text[at..].contains(&line), "{line:?} under {section}: {text}");
        }
    }
    assert!(!text.contains("Find in this card"), "only the focused view's own keys");
    // ? or Esc closes; q closes hersir-tui
    s.keys("?");
    assert!(!s.app.help);
    s.assert_hides(" Keys ");
    s.keys("? Esc");
    assert!(!s.app.help);
    // on a card: the card's keys
    s.keys("l j Enter ?");
    let text = help_text(&s);
    assert!(text.contains("Card"), "{text}");
    for k in view_keys("card") {
        assert!(text.contains(&format!("{} {}", collapse(k.keys), collapse(k.what))), "{k:?}: {text}");
    }
    assert!(!text.contains("Switch team"));
    // a click closes the keys
    s.click(1, 1);
    assert!(!s.app.help);
    s.keys("? q");
    assert!(s.app.quit, "q closes hersir-tui from the keys too");
}

/// In a short terminal the keys scroll: ↑ ↓ j k, g G, and the wheel.
#[test]
fn the_keys_scroll_when_the_terminal_is_short() {
    let mut s = Screen::new(60, 14);
    s.keys("?");
    s.assert_shows("↑ ↓ scroll · Esc or ? closes");
    let first = help_text(&s);
    assert!(first.starts_with("Every view"), "{first}");
    s.keys("j");
    assert_ne!(help_text(&s), first);
    s.keys("k");
    assert_eq!(help_text(&s), first);
    s.keys("G");
    // the commands come last, after the mouse (GA-419)
    assert!(help_text(&s).contains(">quit Close hersir-tui"), "the last lines: {}", help_text(&s));
    let mut ups = 0;
    // GA-414 and GA-415 made the commands a long list at 60 columns: more than 100 lines
    while !help_text(&s).contains("Scrolls (with Shift") && ups < 400 {
        s.keys("k");
        ups += 1;
    }
    assert!(help_text(&s).contains("Scrolls (with Shift"), "the mouse above the commands: {}", help_text(&s));
    assert!(ups > 0, "the commands follow the mouse");
    s.keys("G");
    s.keys("g");
    assert_eq!(help_text(&s), first);
    s.mouse(MouseEventKind::ScrollDown, 30, 7, KeyModifiers::NONE);
    assert_ne!(help_text(&s), first);
    s.mouse(MouseEventKind::ScrollUp, 30, 7, KeyModifiers::NONE);
    assert_eq!(help_text(&s), first);
    // everything else waits: h and Enter don't reach the board
    s.keys("h l Enter Tab");
    assert!(s.app.help);
    assert_eq!(s.view(), "board");
    s.keys("Esc");
    s.assert_hides("Esc or ? closes");
}

/// Every key the tables in design/terminal.md name for a view is in what `?` lists there.
#[test]
fn the_keys_in_design_terminal_md_are_the_ones_question_mark_lists() {
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/terminal.md")).unwrap();
    let keys_part = &doc[doc.find("## Keys").unwrap()..doc.find("## Colours").unwrap()];
    let table = |title: &str| -> Vec<String> {
        let start = keys_part.find(&format!("### {title}\n")).unwrap_or_else(|| panic!("### {title}"));
        let rest = &keys_part[start..];
        let end = rest[4..].find("\n### ").map(|e| e + 4).unwrap_or(rest.len());
        rest[..end].lines().filter(|l| l.starts_with("| `")).flat_map(|l| {
            let cell = l.split('|').nth(1).unwrap();
            cell.split('`').skip(1).step_by(2).map(str::to_string).collect::<Vec<_>>()
        }).collect()
    };
    for (title, keys) in [("Every view", vec!["board", "card"]), ("Board", vec!["board"]), ("Card", vec!["card"])] {
        let documented = table(title);
        assert!(!documented.is_empty(), "### {title} has keys");
        for view in keys {
            let mut s = Screen::new(120, 60);
            if view == "card" {
                s.keys("l j Enter");
            }
            s.keys("?");
            let text = help_text(&s);
            for k in &documented {
                assert!(text.contains(k.as_str()), "{k:?} ({title} in design/terminal.md) isn't in ? on the {view}: {text}");
            }
        }
    }
}

#[test]
fn q_and_ctrl_c_close_from_every_view() {
    for (keys, close) in [("", "q"), ("", "Ctrl+C"), ("l j Enter", "q"), ("l j Enter", "Ctrl+C"), ("Tab Ctrl+]", "q"), ("Tab Ctrl+]", "Ctrl+C"), ("/ a", "Ctrl+C"), ("l j Enter / a", "Ctrl+C"), ("t", "Ctrl+C"), ("?", "Ctrl+C")] {
        let mut s = Screen::new(120, 30);
        s.keys(keys);
        assert!(!s.app.quit);
        s.keys(close);
        assert!(s.app.quit, "{close} after {keys:?} closes hersir-tui");
    }
    // in the Chief's pane, its session open, q and Ctrl+C are its CLI's (GA-413): nothing closes
    for close in ["q", "Ctrl+C"] {
        let mut s = Screen::new(120, 30);
        s.keys("Tab");
        s.keys(close);
        assert!(!s.app.quit, "{close} in the Chief's pane goes to its CLI");
    }
    // a capital Q isn't q
    let mut s = Screen::new(120, 30);
    s.keys("Q");
    assert!(!s.app.quit);
}

/// Wide: Tab and Shift+Tab move the focus from the board to the Chief's pane; there, its session open, they are its
/// CLI's (GA-413), and Ctrl+] or a click on the board moves it back. Narrow: they show the other pane; Ctrl+] the board.
#[test]
fn tab_and_shift_tab_move_between_panes() {
    let mut s = Screen::new(120, 30);
    assert_eq!(s.app.focus, 1, "the board has the focus at the start");
    s.keys("Tab");
    assert_eq!(s.app.focus, 0);
    assert_eq!(s.view(), "chief");
    // keys for the board don't reach it while the Chief's pane has the focus (they go to its CLI)
    let board = |s: &Screen| s.rows().iter().map(|r| r.chars().skip(41).collect::<String>()).collect::<Vec<_>>();
    let before = board(&s);
    s.keys("j l Enter");
    assert_eq!(board(&s), before);
    // Tab and Shift+Tab are the CLI's in its pane
    s.keys("Tab BackTab");
    s.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT));
    assert_eq!(s.app.focus, 0, "Tab and Shift+Tab go to the Chief's CLI");
    s.keys("Ctrl+]");
    assert_eq!(s.app.focus, 1, "Ctrl+] leaves the pane");
    s.keys("BackTab");
    assert_eq!(s.app.focus, 0);
    s.keys("Ctrl+]");
    s.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT));
    assert_eq!(s.app.focus, 0, "Tab with Shift is Shift+Tab");
    // a click on a pane focuses it
    s.click(100, 5);
    assert_eq!(s.app.focus, 1);
    s.click(5, 5);
    assert_eq!(s.app.focus, 0);

    let mut s = Screen::new(80, 24);
    s.assert_hides("Split GA-403's plan");
    s.keys("Tab");
    s.assert_shows("Split GA-403's plan");
    s.assert_hides("Backlog 3");
    s.keys("Ctrl+]");
    s.assert_shows("Backlog 3");
    s.keys("BackTab");
    s.assert_shows("Split GA-403's plan");
    // a click on a pane's name shows it
    s.click_on("Board");
    s.assert_shows("Backlog 3");
    s.click_on("Chief");
    s.assert_shows("Split GA-403's plan");
    // the card stays open under Tab
    s.keys("Ctrl+] l j Enter Tab Ctrl+]");
    s.assert_shows("GFW-5 · Groene Fiets webshop");
}

/// Esc goes back to the view under this one, and on the board (with no search or project) does nothing.
#[test]
fn esc_goes_back() {
    let mut s = Screen::new(80, 24);
    let board = s.text();
    s.keys("Esc Esc");
    assert_eq!(s.text(), board);
    assert!(!s.app.quit);
    s.keys("Enter");
    assert_eq!(s.view(), "card");
    s.keys("Esc");
    assert_eq!(s.view(), "board");
    assert_eq!(s.text(), board);
}

/// No Ctrl or Alt chord does anything: tmux's prefix (Ctrl+B), Zellij's modes and Alt keys, Herdr's prefix reach the
/// multiplexer and never change hersir-tui.
#[test]
fn the_multiplexers_keys_do_nothing() {
    let chords = ["Ctrl+B", "Ctrl+G", "Ctrl+P", "Ctrl+T", "Ctrl+N", "Ctrl+H", "Ctrl+S", "Ctrl+O", "Ctrl+Q", "Ctrl+A", "Ctrl+J", "Ctrl+K", "Ctrl+L",
        "Alt+h", "Alt+j", "Alt+k", "Alt+l", "Alt+n", "Alt+f", "Alt+i", "Alt+o", "Alt+[", "Alt+]", "Alt+=", "Alt+-", "Alt+q", "Alt+?", "Alt+/", "Ctrl+/"];
    // in the Chief's pane (Tab), its session open, every chord is its CLI's (GA-413): the board's side stays as it was
    let board = |s: &Screen| s.rows().iter().map(|r| r.chars().skip(41).collect::<String>()).collect::<Vec<_>>().join("\n");
    for start in ["", "l j Enter", "Tab"] {
        let mut s = Screen::new(120, 30);
        s.keys(start);
        let seen = |s: &Screen| if start == "Tab" { board(s) } else { s.text() };
        let (before, focus, view) = (seen(&s), s.app.focus, s.view());
        for c in chords {
            s.keys(c);
            assert!(!s.app.quit, "{c} closed hersir-tui");
            assert!(!s.app.help, "{c} showed the keys");
            assert_eq!((seen(&s), s.app.focus, s.view()), (before.clone(), focus, view), "{c} changed something after {start:?}");
        }
    }
}

/// A key's release (Windows sends one for each press) does nothing: each key acts once.
#[test]
fn a_key_release_does_nothing() {
    let mut s = Screen::new(120, 30);
    let before = s.text();
    for k in ["j", "l", "Enter", "Tab", "q", "?", "/"] {
        let mut ev = key(k);
        ev.kind = KeyEventKind::Release;
        ev.state = KeyEventState::NONE;
        s.key(ev);
    }
    assert_eq!(s.text(), before);
    assert!(!s.app.quit);
}
