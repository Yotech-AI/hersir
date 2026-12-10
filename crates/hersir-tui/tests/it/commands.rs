//! Hersir's commands (GA-419): the command line (`>`) in every view, narrowing, Tab, Enter, a click, an unknown command
//! and the history; the search (`/`) over every card, also from words after `>` that aren't a command; the fuzzy
//! finder's look (bold matched letters, `n of m`) and that 50,000 file names never hold up a key or a draw; `>card`,
//! `>board show`, `>board hide`, the card's commands through the card's own code; the sidebar; `>edit` on a git folder
//! and on another (and, in a real terminal, the editor started in the project's folder and hersir-tui back fully
//! drawn); `?` and design/terminal.md's Commands table; and snapshots of the command line, the finder and the sidebar at
//! 160, 120, 80 and 60 columns.
use crate::fake::Folder;
use crate::support::{Screen, demo_json, edited, no_color, snapshot};
use hersir_tui::cmdline::{CmdLine, Pick, Preview};
use hersir_tui::finder::{Finder, Item};
use hersir_tui::handoff::Handoff;
use hersir_tui::source::Source;
use hersir_tui::views::{Ctx, Reply};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Modifier;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SIZES: &[(u16, u16)] = &[(160, 30), (120, 30), (80, 24), (60, 24)];

/// The bottom row, without its trailing spaces.
fn bottom(s: &Screen) -> String {
    s.row(s.height() - 1).trim_end().to_string()
}

/// What is typed in the command line now.
fn typed(s: &Screen) -> String {
    s.app.cmd.as_ref().map(|c| c.text.clone()).unwrap_or_else(|| panic!("the command line is open:\n{}", s.text()))
}

/// `>` and a command line, then Enter.
fn run(s: &mut Screen, line: &str) {
    s.keys(">").typed(line).keys("Enter");
}

/// The rows of the command line's list: the text between the box's borders, each trimmed, top to bottom.
fn list_rows(s: &Screen) -> Vec<String> {
    let rows = s.rows();
    let top = rows.iter().rposition(|r| r.starts_with('┌')).unwrap_or_else(|| panic!("the list shows:\n{}", s.text()));
    rows[top + 1..]
        .iter()
        .take_while(|r| !r.starts_with('└'))
        .map(|r| r.chars().skip(1).collect::<String>().trim_end().trim_end_matches('│').trim().to_string())
        .collect()
}

/// The list's title row (its top border).
fn list_title(s: &Screen) -> String {
    let rows = s.rows();
    rows.iter().rposition(|r| r.starts_with('┌')).map(|y| rows[y].clone()).unwrap_or_default()
}

/// Lets the finder finish (a folder's files come in on a thread), drawing between as the program does.
fn settle(s: &mut Screen) {
    let until = Instant::now() + Duration::from_secs(20);
    while s.app.busy() {
        assert!(Instant::now() < until, "the finder never finished:\n{}", s.text());
        s.app.tick();
        s.draw();
        std::thread::sleep(Duration::from_millis(2));
    }
    s.draw();
}

/// The demo data with GFW's folder at `dir` (KADE and KDA have none).
fn with_folder(dir: &Path) -> Box<dyn Source> {
    let dir = dir.to_string_lossy().into_owned();
    edited(move |cmd, _, mut answer| {
        if cmd == "list_projects" {
            for p in answer.as_array_mut().unwrap() {
                if p["key"] == "GFW" {
                    p["repoPath"] = serde_json::json!(dir);
                }
            }
        }
        Ok(answer)
    })
}

fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git").arg("-C").arg(dir).args(args).output().expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// A git folder: tracked files, a new one, and ignored ones.
fn git_folder() -> Folder {
    let f = Folder::new("edit-git");
    let d = &f.0;
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::create_dir_all(d.join("build")).unwrap();
    std::fs::write(d.join("src/main.rs"), "fn main() {\n    println!(\"Groene Fiets\");\n}\n").unwrap();
    std::fs::write(d.join("README.md"), "# Groene Fiets\n").unwrap();
    std::fs::write(d.join(".gitignore"), "*.log\nbuild/\n").unwrap();
    std::fs::write(d.join("new.txt"), "not added yet\n").unwrap();
    std::fs::write(d.join("debug.log"), "ignored\n").unwrap();
    std::fs::write(d.join("build/out.js"), "ignored\n").unwrap();
    git(d, &["init", "-q"]);
    git(d, &["add", "src/main.rs", "README.md", ".gitignore"]);
    f
}

// ---------------------------------------------------------------------------------------------------------------------
// The command line

/// On the board, a card, the Inbox and the runs, `>` opens the prompt on the bottom line with the commands above it;
/// Esc, or Backspace on an empty prompt, closes it and nothing changes.
#[test]
fn gt_opens_the_command_line_in_every_view_and_esc_changes_nothing() {
    for (name, keys, view) in [("the board", "", "board"), ("a card", "l j Enter", "card"), ("the Inbox", "i", "inbox"), ("the runs", "w", "work")] {
        for &(w, h) in &[(120, 30), (80, 24)] {
            let mut s = Screen::new(w, h);
            s.keys(keys);
            assert_eq!(s.view(), view, "{name}");
            let before = s.text();
            s.keys(">");
            assert!(s.app.cmd.is_some(), "> opens the command line on {name}");
            assert_eq!(bottom(&s), " >", "the prompt on the bottom line, over the status bar, on {name} at {w}");
            assert!(list_title(&s).contains(" Commands "), "{name}:\n{}", s.text());
            s.assert_shows(">board show");
            s.keys("Esc");
            assert!(s.app.cmd.is_none());
            assert_eq!(s.text(), before, "Esc on {name} at {w} changes nothing");
            assert_eq!(s.view(), view);

            s.keys(">").typed("ca").keys("Backspace Backspace");
            assert!(s.app.cmd.is_some(), "Backspace removes what is typed first");
            s.keys("Backspace");
            assert!(s.app.cmd.is_none(), "Backspace on an empty prompt closes it");
            assert_eq!(s.text(), before, "Backspace on {name} changes nothing");
        }
    }
}

/// While the command line is open every character is text: q, ?, i, w, j, k, g, G and > too.
#[test]
fn every_character_is_text_in_the_command_line() {
    let mut s = Screen::new(120, 30);
    s.keys(">").typed("q?iwjkgG>");
    assert!(!s.app.quit, "q is text");
    assert!(!s.app.help, "? is text");
    assert_eq!(s.view(), "board", "i and w are text");
    assert_eq!(typed(&s), "q?iwjkgG>");
    assert_eq!(bottom(&s), " >q?iwjkgG>");
    s.keys("Esc");
    assert!(!s.app.quit);
}

/// `>bo` narrows to the three board commands, each with its description; Tab completes the chosen row; Enter runs it; a
/// click on a row runs it and a click outside the box closes it.
#[test]
fn typing_narrows_the_commands_tab_completes_enter_and_a_click_run() {
    let mut s = Screen::new(120, 30);
    s.keys(">").typed("bo");
    assert_eq!(
        list_rows(&s),
        [
            ">board show [project]   Show the board, with focus; with a project only its cards (as p)",
            ">board [project]        The same as >board show",
            ">board hide             Hide the board: the Chief's pane takes its width",
        ]
    );
    // Tab completes the chosen (first) row: its words and a space, as it takes a project; the projects list then
    s.keys("Tab");
    assert_eq!(typed(&s), "board show ");
    assert!(list_title(&s).contains(" Project 3 of 3 "), "{}", s.text());
    assert_eq!(list_rows(&s)[0], "All projects");
    // Tab on an item puts its key after the command
    s.typed("groene").keys("Tab");
    assert_eq!(typed(&s), "board show GFW");
    s.keys("Enter");
    assert!(s.app.cmd.is_none());
    s.assert_shows("My team · Groene Fiets webshop");

    // ↓ chooses the next row: Tab completes that one (>board, which takes a project)
    s.keys(">").typed("bo").keys("Down Down Tab");
    assert_eq!(typed(&s), "board hide", "no space after a command that takes nothing");
    s.keys("Esc");
    // a command without anything to take: Tab, then Enter runs it
    s.keys(">").typed("sid").keys("Tab");
    assert_eq!(typed(&s), "sidebar");
    s.keys("Enter");
    assert!(s.app.side.shown, ">sidebar ran");
    run(&mut s, "sidebar");
    assert!(!s.app.side.shown);

    // a click on a row runs it
    s.keys(">").typed("in");
    s.click_on(">inbox");
    assert!(s.app.cmd.is_none());
    assert_eq!(s.view(), "inbox");
    s.keys("Esc");
    // a click in the box (its border) keeps it open; a click outside closes it and does nothing else
    s.keys(">");
    let before = s.view();
    let top = s.rows().iter().rposition(|r| r.starts_with('┌')).unwrap() as u16;
    s.click(0, top);
    assert!(s.app.cmd.is_some(), "a click on the box's border keeps it open");
    s.click(60, 1);
    assert!(s.app.cmd.is_none(), "a click outside closes it");
    assert_eq!(s.view(), before);
}

/// With nothing typed after `>` the list shows every command: a click on one runs it, and ↓ to one then Enter runs it.
#[test]
fn with_nothing_typed_a_click_or_enter_runs_the_chosen_command() {
    // the >card commands (GA-412) come before >inbox: ↓ brings it in sight, nothing typed
    let mut s = Screen::new(120, 30);
    s.keys(">");
    for _ in 0..hersir_tui::commands::all().count() {
        if list_rows(&s).iter().any(|r| r.starts_with(">inbox")) {
            break;
        }
        s.keys("Down");
    }
    assert_eq!(typed(&s), "");
    s.click_on(">inbox");
    assert!(s.app.cmd.is_none());
    assert_eq!(s.view(), "inbox", "a click on >inbox with nothing typed runs it:\n{}", s.text());

    let mut s = Screen::new(120, 40);
    s.keys(">");
    let sidebar = hersir_tui::commands::all().position(|c| c.words == "sidebar").unwrap();
    for _ in 0..sidebar {
        s.keys("Down");
    }
    assert!(list_rows(&s).iter().any(|r| r.starts_with(">sidebar")), "↓ to >sidebar brings it in sight:\n{}", s.text());
    s.keys("Enter");
    assert!(s.app.side.shown, "↓ to >sidebar and Enter runs it:\n{}", s.text());
}

/// With nothing typed and no command run yet, ↑ chooses the row above (there is no history to bring back): ↓ ↓ ↑ is
/// the second row, which Tab completes.
#[test]
fn with_nothing_typed_and_no_history_up_chooses_the_row_above() {
    let mut s = Screen::new(120, 30);
    s.keys("> Down Down Up Tab");
    assert_eq!(typed(&s), "board ", "↓ ↓ ↑ is the second row (>board)");
}

/// With commands run, ↑ on an empty prompt chooses the row above until the first row; only there does it bring back the
/// newest command, and ↓ then goes forward to the empty prompt again. With text typed ↑ always chooses the row above.
#[test]
fn with_commands_run_up_chooses_the_row_above_until_the_first_row_then_brings_them_back() {
    let mut s = Screen::new(120, 30);
    run(&mut s, "sidebar");
    run(&mut s, "board show GFW");
    s.keys("> Down Down Up");
    assert_eq!(typed(&s), "", "↑ from the third row chooses the row above, the prompt stays empty");
    s.keys("Tab");
    assert_eq!(typed(&s), "board ", "↓ ↓ ↑ is the second row (>board)");
    s.keys("Esc");

    s.keys("> Down Up");
    assert_eq!(typed(&s), "", "↑ from the second row chooses the first");
    s.keys("Up");
    assert_eq!(typed(&s), "board show GFW", "↑ on the first row brings back the newest command");
    s.keys("Up");
    assert_eq!(typed(&s), "sidebar", "and then the one before");
    s.keys("Down Down");
    assert_eq!(typed(&s), "", "↓ goes forward to the empty prompt");
    s.keys("Down Down Up Tab");
    assert_eq!(typed(&s), "board ", "back on the empty prompt ↓ and ↑ choose rows again");
    s.keys("Esc");

    // with text typed ↑ chooses the row above, also with commands run
    s.keys(">").typed("bo").keys("Down Down Up Tab");
    assert_eq!(typed(&s), "board ", ">bo ↓ ↓ ↑ is >board");
    s.keys("Esc");

    // a command brought back runs with Enter
    assert!(s.app.side.shown);
    s.keys("> Up Up");
    assert_eq!(typed(&s), "sidebar");
    s.keys("Enter");
    assert!(s.app.cmd.is_none());
    assert!(!s.app.side.shown, "the >sidebar brought back ran");
}

/// `>` then Enter right away runs the first row, `>board show`: the board gets the focus (and comes back when hidden).
/// `>` then Esc, or Backspace, closes it and changes nothing.
#[test]
fn gt_then_enter_runs_the_first_row_board_show() {
    let mut s = Screen::new(120, 30);
    s.keys(">");
    assert!(list_rows(&s)[0].starts_with(">board show [project]"), "the first row is >board show:\n{}", s.text());
    s.keys("Esc Tab");
    assert_eq!(s.app.focus, 0, "the Chief's pane has the focus");
    let before = s.text();
    s.keys("> Esc");
    assert_eq!(s.text(), before, "> Esc changes nothing");
    s.keys("> Backspace");
    assert_eq!(s.text(), before, "> Backspace changes nothing");
    assert_eq!(s.app.focus, 0);
    s.keys("> Enter");
    assert!(s.app.cmd.is_none());
    assert_eq!(s.app.focus, 1, "> Enter ran >board show: the board has the focus");
    assert_eq!(s.view(), "board");

    // with the board hidden, > Enter brings it back
    run(&mut s, "board hide");
    assert!(s.app.panes[1].hidden);
    s.keys("> Enter");
    assert!(!s.app.panes[1].hidden, "> Enter ran >board show");
    assert_eq!(s.app.focus, 1);
    s.assert_shows("Backlog");

    // under 120 columns, from the Chief's pane, > Enter shows the board's pane
    let mut s = Screen::new(80, 24);
    run(&mut s, "board hide");
    assert_eq!(s.view(), "chief");
    s.assert_shows("Split GA-403's plan into cards");
    s.keys("> Enter");
    assert_eq!(s.view(), "board");
    s.assert_shows("Backlog");

    // a click on the first row with nothing typed runs it too
    let mut s = Screen::new(120, 30);
    s.keys("Tab");
    assert_eq!(s.app.focus, 0);
    s.keys(">");
    s.click_on(">board show [project]");
    assert!(s.app.cmd.is_none());
    assert_eq!(s.app.focus, 1, "a click on >board show ran it");
}

/// The longest command whose words match wins: `>board hide` is the command, not `>board` with `hide`.
#[test]
fn the_longest_command_that_matches_wins() {
    let mut s = Screen::new(160, 30);
    run(&mut s, "board hide");
    assert!(s.app.panes[1].hidden, ">board hide ran");
    run(&mut s, "board show");
    assert!(!s.app.panes[1].hidden);
    // >board KADE: >board with an argument
    run(&mut s, "board KADE");
    s.assert_shows("My team · Kade portal");
    // >board show kade, any case
    run(&mut s, "board show gfw");
    s.assert_shows("My team · Groene Fiets webshop");
}

/// An unknown command says so in the status line; an argument that matches nothing says that.
#[test]
fn an_unknown_command_says_so_in_the_status_line() {
    let mut s = Screen::new(120, 30);
    run(&mut s, "xyzzy");
    assert!(s.app.cmd.is_none());
    s.assert_shows("No command >xyzzy. Type > to see them.");
    assert!(bottom(&s).contains("No command >xyzzy. Type > to see them."), "in the status line: {}", bottom(&s));
    assert_eq!(s.view(), "board");
    // the next key clears it
    s.keys("j");
    s.assert_hides("No command");

    run(&mut s, "card ZZZ-9");
    s.assert_shows("No card ZZZ-9.");
    assert_eq!(s.view(), "board");
}

/// ↑ on an empty prompt brings back the commands run this session, newest first; ↓ goes forward again.
#[test]
fn up_on_an_empty_prompt_brings_back_the_commands_run() {
    let mut s = Screen::new(120, 30);
    run(&mut s, "sidebar");
    run(&mut s, "board show GFW");
    run(&mut s, "sidebar");
    s.keys(">");
    s.keys("Up");
    assert_eq!(typed(&s), "sidebar", "the newest first");
    s.keys("Up");
    assert_eq!(typed(&s), "board show GFW", "a line run again moves to the newest; each is kept once");
    s.keys("Up");
    assert_eq!(typed(&s), "board show GFW", "nothing older");
    s.keys("Down");
    assert_eq!(typed(&s), "sidebar");
    s.keys("Down");
    assert_eq!(typed(&s), "");
    s.keys("Esc");
    // only this session: a new hersir-tui has none
    let mut s = Screen::new(120, 30);
    s.keys("> Up");
    assert_eq!(typed(&s), "");
}

// ---------------------------------------------------------------------------------------------------------------------
// The search

/// `/` on the board: the finder over every open card, by id and title, best match first; `wishlst` finds GFW-5 and Enter
/// opens it. Words after `>` that are no command find the same.
#[test]
fn slash_searches_every_card_and_words_after_gt_find_the_same() {
    let mut s = Screen::new(160, 30);
    s.keys("/");
    assert_eq!(bottom(&s), " /");
    // every open card, then Memory's notes and the docs (GA-415), then the projects and clients (GA-414): 20 + 7 + 4 + 3 + 3
    assert!(list_title(&s).contains(" Search 37 of 37 "), "{}", list_title(&s));
    // in the order of their ids with nothing typed
    assert!(list_rows(&s)[0].starts_with("GFW-1  Mollie webhook: retry failed payment updates · In progress"), "{:?}", list_rows(&s));
    s.typed("wishlst");
    assert!(
        list_rows(&s)[0].starts_with("GFW-5  Wishlist: save a bike for later · To do · Groene Fiets webshop"),
        "{:?}",
        list_rows(&s)
    );
    assert!(list_title(&s).contains(" of 37 "));
    // the preview from 120 columns: its column and assignee
    s.assert_shows("Column    To do");
    s.keys("Enter");
    assert!(s.app.cmd.is_none());
    assert_eq!(s.view(), "card");
    s.assert_shows("GFW-5 · Groene Fiets webshop");
    s.keys("Esc");

    // >wishlist: no command, so the search
    s.keys(">").typed("wishlist");
    assert!(list_title(&s).contains(" Search "), "{}", list_title(&s));
    assert!(list_rows(&s)[0].starts_with("GFW-5  Wishlist"), "{:?}", list_rows(&s));
    s.keys("Enter");
    assert_eq!(s.view(), "card");
    s.assert_shows("GFW-5 · Groene Fiets webshop");

    // the search over a card id, any case; archived cards are not in it
    let mut s = Screen::new(120, 30);
    s.keys("/").typed("kda-3").keys("Enter");
    s.assert_shows("KDA-3 · ");
}

/// In a card `/` is find in the card (not the search over the cards), with `n` for the next.
#[test]
fn in_a_card_slash_finds_in_the_card() {
    let mut s = Screen::new(120, 30);
    s.keys("l l j Enter");
    assert_eq!(s.view(), "card");
    s.keys("/");
    assert!(s.app.cmd.is_none(), "not the command line");
    assert!(s.app.view().typing(), "the card's find takes the text");
    s.typed("retries").keys("Enter");
    assert!(!s.app.view().typing());
    s.keys("n");
    assert_eq!(s.view(), "card");
    assert!(s.app.cmd.is_none());
}

// ---------------------------------------------------------------------------------------------------------------------
// Commands

/// `>card` alone asks which card with the finder; `>card GFW-5` opens GFW-5 (any case), in the board's pane with the
/// focus even from the Chief's.
#[test]
fn card_alone_asks_and_card_with_an_id_opens_it() {
    let mut s = Screen::new(120, 30);
    run(&mut s, "card");
    assert_eq!(typed(&s), "card ", "it asks: the prompt becomes >card ");
    assert!(list_title(&s).contains(" Card 20 of 20 "), "{}", list_title(&s));
    s.typed("wishlst").keys("Enter");
    assert_eq!(s.view(), "card");
    s.assert_shows("GFW-5 · Groene Fiets webshop");
    s.keys("Esc");

    run(&mut s, "card GFW-5");
    assert_eq!(s.view(), "card");
    s.assert_shows("GFW-5 · Groene Fiets webshop");
    s.keys("Esc");
    // the key typed exactly picks it, whatever ranks first
    run(&mut s, "card gfw-1");
    s.assert_shows("GFW-1 · Groene Fiets webshop");
    s.keys("Esc");

    // from the Chief's pane: the card opens in the board's pane, which gets the focus
    s.keys("Tab");
    assert_eq!(s.app.focus, 0);
    run(&mut s, "card KADE-1");
    assert_eq!(s.app.focus, 1);
    assert_eq!(s.view(), "card");
    s.assert_shows("KADE-1 · ");
}

/// `>board show GFW` shows only that project's cards, as `p` does; `>board show` alone keeps the project.
#[test]
fn board_show_with_a_project_shows_only_its_cards() {
    let mut s = Screen::new(1200, 30);
    run(&mut s, "board show GFW");
    s.assert_shows("My team · Groene Fiets webshop");
    for (col, n) in [("Backlog", 1), ("To do", 4), ("In progress", 1), ("Testing", 0), ("Review", 1), ("Deploy", 1), ("Done", 1)] {
        s.assert_shows(&format!("{col} {n}"));
    }
    s.assert_hides("KADE-1");
    run(&mut s, "board show");
    s.assert_shows("My team · Groene Fiets webshop");
    // the same as p and a pick
    let by_command = s.text();
    let mut p = Screen::new(1200, 30);
    p.keys("p").typed("GFW").keys("Enter");
    assert_eq!(p.text(), by_command);
    // All projects again
    run(&mut s, "board show all");
    s.assert_shows("My team · All projects");
    s.assert_shows("To do 5");
}

/// `>board hide`: from 120 columns the Chief's pane takes the board's width (and the focus; Tab passes the hidden pane);
/// under 120 the Chief's pane shows. `>board show` brings the board back with the focus.
#[test]
fn board_hide_gives_the_chief_the_width_and_board_show_brings_it_back() {
    for &(w, h) in &[(160, 30), (120, 30)] {
        let mut s = Screen::new(w, h);
        run(&mut s, "board hide");
        assert!(s.app.panes[1].hidden);
        assert_eq!(s.app.focus, 0);
        assert_eq!(s.app.areas[0].width, w, "the Chief's pane takes the board's width at {w}");
        s.assert_hides("Backlog 3");
        s.assert_shows("Split GA-403's plan into cards");
        assert!(s.rows().iter().all(|r| !r.contains('│')), "no line between panes at {w}:\n{}", s.text());
        s.keys("Tab");
        assert_eq!(s.app.focus, 0, "Tab passes the hidden pane (in the Chief's pane it is its CLI's)");
        s.keys("Ctrl+C");
        run(&mut s, "board show");
        assert!(!s.app.panes[1].hidden);
        assert_eq!(s.app.focus, 1, "the board has the focus");
        assert_eq!(s.view(), "board");
        assert!(s.app.areas[0].width < w);
        s.assert_shows("Backlog 3");
    }
    for &(w, h) in &[(80, 24), (60, 24)] {
        let mut s = Screen::new(w, h);
        assert_eq!(s.view(), "board");
        run(&mut s, "board hide");
        assert_eq!(s.view(), "chief", "under 120 the Chief's pane shows at {w}");
        assert!(s.row(0).contains("Chief") && !s.row(0).contains("Board"), "the top line lists only the Chief: {}", s.row(0));
        s.keys("Tab");
        assert_eq!(s.view(), "chief");
        s.keys("Ctrl+C");
        run(&mut s, "board");
        assert_eq!(s.view(), "board");
        assert!(s.row(0).contains("Board"));
        s.assert_shows("Backlog 3");
    }
    // i, w and a command that opens a card bring it back too
    let mut s = Screen::new(160, 30);
    run(&mut s, "board hide");
    run(&mut s, "inbox");
    assert!(!s.app.panes[1].hidden);
    assert_eq!(s.view(), "inbox");
}

/// `t` and `p` are the fuzzy finder: they narrow as you type, the matched letters bold, `n of m` in the title.
#[test]
fn the_team_and_project_pickers_narrow_with_bold_letters_and_a_count() {
    let mut s = Screen::new(120, 30);
    s.keys("t");
    assert_eq!(typed(&s), "team ");
    assert!(list_title(&s).contains(" Team 2 of 2 "), "{}", list_title(&s));
    // the command that starts with its words first (GA-414: >team columns), then the teams
    assert_eq!(list_rows(&s), [">team columns   The team's columns: their agents, Auto or Manual, next column", "My team", "Mobile"]);
    s.typed("m");
    // the second row is not selected: only its matched letter is bold
    let rows = s.rows();
    let top = rows.iter().rposition(|r| r.starts_with('┌')).unwrap() as u16;
    let y = top + 2;
    let bold: String = (1..s.width() - 1)
        .filter(|&x| s.cell(x, y).modifier.contains(Modifier::BOLD))
        .map(|x| s.cell(x, y).symbol().to_string())
        .collect();
    assert_eq!(bold, "M", "only the matched letter of {:?} is bold", s.row(y));
    s.typed("ob");
    assert!(list_title(&s).contains(" Team 1 of 2 "), "{}", list_title(&s));
    assert_eq!(list_rows(&s), ["Mobile"]);
    s.keys("Enter");
    s.assert_shows("Mobile · All projects");

    let mut s = Screen::new(120, 30);
    s.keys("p");
    assert_eq!(typed(&s), "board show ");
    assert!(list_title(&s).contains(" Project 3 of 3 "), "{}", list_title(&s));
    s.typed("kade");
    assert!(list_title(&s).contains(" Project 1 of 3 "), "{}", list_title(&s));
    assert_eq!(list_rows(&s), ["KADE Kade portal"]);
    s.keys("Enter");
    s.assert_shows("My team · Kade portal");
    // p again selects the project shown
    s.keys("p");
    assert_eq!(s.app.cmd.as_ref().map(|_| ()), Some(()));
    s.keys("Enter");
    s.assert_shows("My team · Kade portal");
}

/// In the search, the letters that matched are bold on a row that isn't selected, and nothing else is.
#[test]
fn the_search_marks_the_matched_letters_bold() {
    let mut s = Screen::new(80, 24);
    s.keys("/").typed("kade");
    let rows = s.rows();
    let top = rows.iter().rposition(|r| r.starts_with('┌')).unwrap() as u16;
    for y in [top + 2, top + 3] {
        let bold: String = (1..s.width() - 1)
            .filter(|&x| s.cell(x, y).modifier.contains(Modifier::BOLD))
            .map(|x| s.cell(x, y).symbol().to_string())
            .collect();
        assert!(bold.eq_ignore_ascii_case("kade"), "the matched letters of {:?} are bold: {bold:?}", s.row(y));
    }
}

/// The card's commands run the card's own code: `>files` on a card shows what `f` does; `>changes` from the board asks
/// which card; `>pr` on a card without one says so.
#[test]
fn the_card_commands_do_what_the_cards_keys_do() {
    for (key, command) in [("c", "changes"), ("s", "screenshots"), ("f", "files")] {
        let mut by_key = Screen::new(120, 30);
        by_key.keys("l l j Enter").keys(key);
        let mut by_command = Screen::new(120, 30);
        by_command.keys("l l j Enter");
        run(&mut by_command, command);
        assert_eq!(by_command.view(), by_key.view(), ">{command} is {key}");
        assert_eq!(by_command.text(), by_key.text(), ">{command} is {key}");
        // and from the board, with the card given
        let mut s = Screen::new(120, 30);
        run(&mut s, &format!("{command} GFW-1"));
        assert_eq!(s.view(), by_key.view(), ">{command} GFW-1");
    }
    let mut s = Screen::new(120, 30);
    run(&mut s, "changes");
    assert_eq!(typed(&s), "changes ", "no card in view: it asks which");
    s.keys("Esc");
    run(&mut s, "pr GFW-5");
    s.assert_shows(hersir_tui::views::card::NO_PULL_REQUEST);
    run(&mut s, "pr GFW-2");
    assert_eq!(s.app.handoff, Some(Handoff::Browser { url: "https://github.com/groene-fiets/webshop/pull/41".into() }));
}

/// `>inbox`, `>runs`, `>keys` and `>quit` do what i, w, ? and q do.
#[test]
fn inbox_runs_keys_and_quit_are_their_keys() {
    let mut s = Screen::new(120, 30);
    run(&mut s, "inbox");
    assert_eq!(s.view(), "inbox");
    run(&mut s, "runs");
    assert_eq!(s.view(), "work");
    run(&mut s, "keys");
    assert!(s.app.help);
    s.keys("Esc");
    run(&mut s, "quit");
    assert!(s.app.quit);
}

// ---------------------------------------------------------------------------------------------------------------------
// The fuzzy finder with 50,000 file names

/// 50,000 made-up paths, in batches as a folder's listing sends them.
fn paths(n: usize) -> Vec<String> {
    let words = ["app", "src", "lib", "views", "http", "models", "tests", "resources", "jobs", "mail", "admin", "orders"];
    let ends = ["rs", "php", "ts", "tsx", "blade.php", "md", "json"];
    (0..n)
        .map(|i| format!("{}/{}_{}/{}_{}.{}", words[i % words.len()], words[(i / 7) % words.len()], i / 100, words[(i / 3) % words.len()], i, ends[i % ends.len()]))
        .collect()
}

/// With 50,000 file names, a key never waits for the matching: each key and its draw return after a bounded slice of
/// matching (the finder still busy after the first letter), the program's ticks finish it, and the best match is first.
#[test]
fn with_50000_file_names_typing_never_waits_for_the_matching() {
    let mut all = paths(50_000);
    all.push("src/main.rs".into());
    let (tx, rx) = std::sync::mpsc::channel();
    for chunk in all.chunks(2000) {
        tx.send(chunk.iter().map(|p| Item::new(p.clone(), p.clone(), p.clone(), "")).collect()).unwrap();
    }
    drop(tx);
    // how long matching all of them once takes in this build, for comparison
    let mut whole = Finder::new(all.iter().map(|p| Item::new(p.clone(), p.clone(), p.clone(), "")).collect());
    let at = Instant::now();
    whole.set_query("s");
    whole.work(None);
    let full = at.elapsed();

    let mut s = Screen::new(120, 40);
    let pick = Pick {
        title: "Files".into(),
        prompt: ">edit ".into(),
        finder: Finder::paths(rx),
        then: Box::new(|it: &Item| Reply::Say(format!("picked {}", it.id))),
        preview: Preview::None,
        at: None,
    };
    let about = s.app.about();
    let cmd = {
        let ctx = Ctx { source: &*s.app.source, data: &s.app.data, theme: &s.app.theme, focused: true };
        CmdLine::pick(pick, &ctx, &about)
    };
    s.app.cmd = Some(cmd);
    settle(&mut s);
    assert!(list_title(&s).contains(" Files 50001 of 50001 "), "{}", list_title(&s));

    let mut longest = Duration::ZERO;
    let mut first = true;
    for c in "srcmain".chars() {
        let at = Instant::now();
        s.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        longest = longest.max(at.elapsed());
        if first && full > cmdlinework() * 4 {
            assert!(s.app.busy(), "the first letter's matching goes on after the key ({full:?} for all of it here)");
        }
        first = false;
        // a few of the program's ticks between keys, as when someone types fast
        for _ in 0..2 {
            let at = Instant::now();
            s.app.tick();
            s.draw();
            longest = longest.max(at.elapsed());
        }
    }
    settle(&mut s);
    assert_eq!(list_rows(&s)[0], "src/main.rs", "the best match first:\n{}", s.text());
    eprintln!("50,000 names: matching all once takes {full:?} here; the longest key or tick with its draw took {longest:?}");
    // a key or a tick does at most a slice of the matching (8 ms) and a draw: far below matching everything, here a
    // debug build on a busy machine too
    assert!(longest < Duration::from_millis(250), "a key or a draw took {longest:?}");
    s.keys("Enter");
    s.assert_shows("picked src/main.rs");
}

fn cmdlinework() -> Duration {
    hersir_tui::cmdline::WORK
}

// ---------------------------------------------------------------------------------------------------------------------
// The sidebar

/// `>sidebar` shows Board, Inbox and Runs with their counts at the left edge (18 columns and a line); Tab reaches it,
/// Enter and a click open a section (the open one in the focus colour); `>sidebar` again hides it.
#[test]
fn the_sidebar_shows_the_sections_with_their_counts_and_opens_them() {
    let mut s = Screen::new(160, 30);
    run(&mut s, "sidebar");
    assert!(s.app.side.shown);
    assert!(!s.app.side.focused, "it shows without taking the focus");
    let needs = s.app.data.needs_count();
    let live = s.app.data.at_work();
    assert!(needs > 0 && live > 0, "the demo has both");
    let side = |s: &Screen, y: u16| s.row(y).chars().take(18).collect::<String>();
    assert_eq!(side(&s, 0).trim_end(), " Board");
    assert_eq!(collapse(&side(&s, 1)), format!("Inbox {needs}"));
    assert_eq!(collapse(&side(&s, 2)), format!("Runs {live}"));
    assert!(side(&s, 1).ends_with(&format!("{needs} ")), "the count on the right: {:?}", side(&s, 1));
    for y in 0..s.height() - 1 {
        assert_eq!(s.cell(18, y).symbol(), "│", "its line, row {y}");
    }
    // from 120 columns: sidebar, Chief, board
    assert_eq!(s.app.areas[0].x, 19);
    assert!(s.app.areas[1].x > s.app.areas[0].x);
    // the board is open: Board in the focus colour (bold), the others not
    assert!(s.cell(1, 0).modifier.contains(Modifier::BOLD));
    assert!(!s.cell(1, 1).modifier.contains(Modifier::BOLD));

    // Tab: from the board (the last pane) to the sidebar, which comes first
    assert_eq!(s.app.focus, 1);
    s.keys("Tab");
    assert!(s.app.side.focused, "Tab reaches the sidebar");
    s.keys("Tab");
    assert!(!s.app.side.focused);
    assert_eq!(s.app.focus, 0);
    // in the Chief's pane, its session open, Shift+Tab is its CLI's (GA-413); Ctrl+] leaves it for the board
    s.keys("BackTab");
    assert_eq!((s.app.focus, s.app.side.focused), (0, false), "Shift+Tab in the Chief's pane is its CLI's");
    s.keys("Ctrl+] Tab");
    assert!(s.app.side.focused, "Tab from the board reaches the sidebar again");
    s.keys("BackTab");
    assert_eq!((s.app.focus, s.app.side.focused), (1, false), "Shift+Tab from the sidebar: the board, the last pane");
    s.keys("Tab");
    assert!(s.app.side.focused);
    // Enter on Inbox opens it in the board's pane, with the focus
    s.keys("j Enter");
    assert!(!s.app.side.focused);
    assert_eq!(s.app.focus, 1);
    assert_eq!(s.view(), "inbox");
    assert!(s.cell(1, 1).modifier.contains(Modifier::BOLD), "Inbox is open: in the focus colour");
    assert!(!s.cell(1, 0).modifier.contains(Modifier::BOLD));
    // a click on Runs opens At work
    s.click(3, 2);
    assert_eq!(s.view(), "work");
    // a click on Board: the board again
    s.click(3, 0);
    assert_eq!(s.view(), "board");
    // >sidebar again hides it; Tab doesn't reach it then
    run(&mut s, "sidebar");
    assert!(!s.app.side.shown);
    assert_eq!(s.app.areas[0].x, 0);
    s.keys("Tab Tab Tab");
    assert!(!s.app.side.focused);
}

/// Under 120 the sidebar is beside the one pane shown; under 80 it floats over the pane and hides after a pick.
#[test]
fn the_sidebar_under_120_is_beside_the_pane_and_under_80_floats() {
    let mut s = Screen::new(100, 24);
    run(&mut s, "sidebar");
    assert!(!s.app.side.floating);
    assert_eq!(s.app.areas[s.app.focus].x, 19, "beside the pane shown");
    s.click(3, s.app.side.area.y + 1);
    assert_eq!(s.view(), "inbox");
    assert!(s.app.side.shown, "it stays from 80 columns");

    let mut s = Screen::new(60, 24);
    let board = s.text();
    run(&mut s, "sidebar");
    assert!(s.app.side.shown);
    assert!(s.app.side.floating, "under 80 it floats");
    assert_eq!(s.app.areas[s.app.focus].x, 0, "over the pane, which keeps its width");
    let a = s.app.side.area;
    assert!(s.row(a.y + 1).starts_with(" Inbox"), "{}", s.text());
    s.click(3, a.y + 2);
    assert_eq!(s.view(), "work");
    assert!(!s.app.side.shown, "it hides after a pick under 80");
    s.keys("Esc");
    assert_eq!(s.text(), board);
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------------------------------------------------------
// >edit

/// `>edit GFW` on a git folder lists its tracked and new files, not its ignored ones; Enter hands the chosen file to the
/// editor in that folder. The argument completes from the projects' keys and names.
#[test]
fn edit_lists_a_git_folders_tracked_and_new_files_and_hands_one_to_the_editor() {
    let f = git_folder();
    let mut s = Screen::with(with_folder(&f.0), no_color(), 120, 30);
    s.keys(">").typed("edit groene").keys("Tab");
    assert_eq!(typed(&s), "edit GFW", "completes from the project's name to its key");
    s.keys("Enter");
    settle(&mut s);
    assert!(list_title(&s).contains(" GFW files 4 of 4 "), "{}\n{}", list_title(&s), s.text());
    // the list's rows, without the preview beside them and the empty rows under them
    let mut listed = list_rows(&s).iter().map(|r| r.split('│').next().unwrap().trim().to_string()).filter(|r| !r.is_empty()).collect::<Vec<_>>();
    listed.sort();
    assert_eq!(listed, [".gitignore", "README.md", "new.txt", "src/main.rs"], "tracked and new, not ignored");
    assert!(bottom(&s).starts_with(" >edit GFW"), "{}", bottom(&s));
    s.typed("main");
    // a file's first lines beside the list from 120 columns
    s.assert_shows("println!(\"Groene Fiets\");");
    s.keys("Enter");
    assert!(s.app.cmd.is_none());
    assert_eq!(s.app.handoff, Some(Handoff::Edit { dir: f.0.clone(), file: "src/main.rs".into() }));
}

/// A folder that isn't a git repository: every file, skipping hidden folders, node_modules, vendor and target.
#[test]
fn edit_on_a_folder_without_git_lists_every_file_but_the_skipped_folders() {
    let f = Folder::new("edit-plain");
    let d = &f.0;
    for dir in ["src/views", ".hidden", "node_modules/pkg", "vendor/laravel", "target/debug", "app/vendor"] {
        std::fs::create_dir_all(d.join(dir)).unwrap();
    }
    for file in ["src/views/home.blade.php", "src/app.ts", ".env.example", ".hidden/secret", "node_modules/pkg/index.js", "vendor/laravel/x.php", "target/debug/bin", "app/vendor/y.php", "composer.json"] {
        std::fs::write(d.join(file), "x\n").unwrap();
    }
    // not inside a git repository (the temp folder normally isn't): else this test says nothing
    let inside = std::process::Command::new("git").arg("-C").arg(d).args(["rev-parse", "--is-inside-work-tree"]).output();
    if inside.is_ok_and(|o| o.status.success()) {
        eprintln!("the temp folder is in a git repository here: skipped");
        return;
    }
    let mut s = Screen::with(with_folder(d), no_color(), 80, 30);
    run(&mut s, "edit GFW");
    settle(&mut s);
    let mut listed = list_rows(&s);
    listed.sort();
    assert_eq!(listed, [".env.example", "composer.json", "src/app.ts", "src/views/home.blade.php"], "{}", s.text());
}

/// A project without a folder says so; without a project `>edit` takes the one in view (the board's, the card's), else
/// asks which.
#[test]
fn edit_without_a_folder_or_a_project() {
    let f = git_folder();
    let mut s = Screen::with(with_folder(&f.0), no_color(), 120, 30);
    run(&mut s, "edit KADE");
    assert!(s.app.cmd.is_none());
    s.assert_shows("KADE has no folder.");
    // the board shows every project: it asks
    run(&mut s, "edit");
    assert_eq!(typed(&s), "edit ");
    assert!(list_title(&s).contains(" Project "), "{}", list_title(&s));
    s.typed("GFW").keys("Enter");
    settle(&mut s);
    assert!(list_title(&s).contains(" GFW files "), "{}", list_title(&s));
    s.keys("Esc");
    // the board shows GFW: that one
    run(&mut s, "board show GFW");
    run(&mut s, "edit");
    settle(&mut s);
    assert!(list_title(&s).contains(" GFW files "), "{}", list_title(&s));
    s.keys("Esc");
    // a card in view: its project (KADE-1's has no folder)
    let mut s = Screen::with(with_folder(&f.0), no_color(), 120, 30);
    run(&mut s, "card KADE-1");
    run(&mut s, "edit");
    s.assert_shows("KADE has no folder.");
    run(&mut s, "card GFW-5");
    run(&mut s, "edit");
    settle(&mut s);
    assert!(list_title(&s).contains(" GFW files "), "{}", list_title(&s));
    // a folder that is gone
    let gone = PathBuf::from(&f.0).join("gone");
    let mut s = Screen::with(with_folder(&gone), no_color(), 120, 30);
    run(&mut s, "edit GFW");
    s.assert_shows("GFW's folder isn't there");
}

// ---------------------------------------------------------------------------------------------------------------------
// ? and design/terminal.md

/// `?` lists the commands after the keys, each written with `>`; design/terminal.md's Commands table has the same, in
/// the same order.
#[test]
fn question_mark_lists_the_commands_and_the_doc_table_matches() {
    let mut s = Screen::new(120, 200);
    let commands = s.app.help_commands();
    assert_eq!(commands.len(), hersir_tui::commands::all().count());
    assert!(commands.iter().all(|(usage, _)| usage.starts_with('>')), "{commands:?}");
    s.keys("?");
    // the text inside the keys' box, its spaces collapsed (wrapped lines read as one)
    let rows = s.rows();
    let top = rows.iter().position(|r| r.contains('┌') && r.contains(" Keys ")).unwrap_or_else(|| panic!("the keys show:\n{}", s.text()));
    let left = rows[top].chars().position(|c| c == '┌').unwrap();
    let right = rows[top].chars().position(|c| c == '┐').unwrap();
    let inner: Vec<String> = rows[top + 1..]
        .iter()
        .take_while(|r| r.chars().nth(left) != Some('└'))
        .map(|r| r.chars().skip(left + 1).take(right - left - 1).collect::<String>())
        .collect();
    let text = collapse(&inner.join(" "));
    // the Commands heading, after the keys and the mouse
    let mouse = text.find(" Mouse ").unwrap_or_else(|| panic!("a Mouse heading: {text}"));
    let heading = mouse + text[mouse..].find(" Commands ").unwrap_or_else(|| panic!("a Commands heading after Mouse: {text}"));
    let listed = &text[heading..];
    for (usage, what) in &commands {
        assert!(listed.contains(&collapse(&format!("{usage} {what}"))), "{usage}  {what} in ?: {listed}");
    }

    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/terminal.md")).unwrap();
    let part = &doc[doc.find("### Commands").unwrap()..doc.find("### Mouse").unwrap()];
    let table: Vec<(String, String)> = part
        .lines()
        .filter(|l| l.starts_with("| `"))
        .map(|l| {
            let cells: Vec<&str> = l.trim_matches('|').split(" | ").map(str::trim).collect();
            (cells[0].trim_matches('`').to_string(), cells[1].to_string())
        })
        .collect();
    let want: Vec<(String, String)> = commands.iter().map(|(u, w)| (u.clone(), w.to_string())).collect();
    assert_eq!(table, want, "design/terminal.md's Commands table is what ? lists");
    // every command in the doc is written with >
    assert!(doc.contains("## Adding a command"));
}

// ---------------------------------------------------------------------------------------------------------------------
// Snapshots

/// Nothing overlaps or is cut off: the list's box spans the screen with its corners, each of its rows ends at its right
/// border, and the prompt is on the bottom line.
fn check_box(s: &Screen, name: &str) {
    let w = s.width() as usize;
    let rows = s.rows();
    let top = rows.iter().rposition(|r| r.starts_with('┌')).unwrap_or_else(|| panic!("{name}: the box:\n{}", s.text()));
    let end = rows.iter().rposition(|r| r.starts_with('└')).unwrap();
    assert_eq!(end, rows.len() - 2, "{name}: the box right above the prompt");
    assert_eq!(rows[top].chars().nth(w - 1), Some('┐'), "{name}: its top right corner");
    assert_eq!(rows[end].chars().nth(w - 1), Some('┘'), "{name}: its bottom right corner");
    for r in &rows[top + 1..end] {
        assert_eq!(r.chars().next(), Some('│'), "{name}: {r}");
        assert_eq!(r.chars().nth(w - 1), Some('│'), "{name}: a row cut off or over the border: {r}");
    }
    let prompt = &rows[rows.len() - 1];
    assert!(prompt.starts_with(" >") || prompt.starts_with(" /"), "{name}: the prompt: {prompt}");
}

#[test]
fn snapshots_of_the_command_line_the_finder_and_the_sidebar_at_each_width() {
    for &(w, h) in SIZES {
        // the command line: every command
        let mut s = Screen::new(w, h);
        s.keys(">");
        snapshot(&format!("cmdline_{w}"), &s.text());
        check_box(&s, &format!("cmdline_{w}"));
        // narrowed
        s.typed("bo");
        snapshot(&format!("cmdline_bo_{w}"), &s.text());
        check_box(&s, &format!("cmdline_bo_{w}"));

        // the finder: >card with the preview from 120 columns
        let mut s = Screen::new(w, h);
        s.keys(">").typed("card wish");
        snapshot(&format!("finder_card_{w}"), &s.text());
        check_box(&s, &format!("finder_card_{w}"));
        if w >= 120 {
            s.assert_shows("Column    To do");
        } else {
            s.assert_hides("Column    To do");
        }
        // the search
        let mut s = Screen::new(w, h);
        s.keys("/");
        snapshot(&format!("finder_search_{w}"), &s.text());
        check_box(&s, &format!("finder_search_{w}"));

        // the sidebar, focused
        let mut s = Screen::new(w, h);
        run(&mut s, "sidebar");
        s.keys("Tab");
        snapshot(&format!("sidebar_{w}"), &s.text());
        let a = s.app.side.area;
        assert_eq!(a.width, 18, "18 columns at {w}");
        for y in a.y..a.y + a.height {
            assert_eq!(s.cell(a.x + a.width, y).symbol(), "│", "its line at {w}, row {y}");
        }
        // the panes beside it (from 80) or under it (under 80) are drawn whole: the status bar on the bottom line
        assert!(s.row(h - 1).contains("? keys") || s.row(h - 1).contains("need you"), "the status bar at {w}: {}", s.row(h - 1));
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// In a real terminal

#[cfg(target_os = "linux")]
fn script() -> Option<&'static str> {
    let out = std::process::Command::new("script").arg("--version").output().ok()?;
    String::from_utf8_lossy(&out.stdout).contains("util-linux").then_some("script")
}

/// hersir-tui on the fake Hersir in a 120×30 pseudo-terminal, GFW linked to a git folder: `>edit GFW`, then `main` and
/// Enter starts your editor on `src/main.rs` in the project's folder, with the terminal given back; after it hersir-tui
/// is back fully drawn.
#[cfg(target_os = "linux")]
#[test]
fn edit_starts_the_editor_in_the_projects_folder_and_hersir_tui_comes_back_drawn() {
    use crate::fake::{self, FakeHersir, KEY};
    use std::io::{Read, Write};
    use std::num::NonZero;
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex};
    let Some(script) = script() else {
        eprintln!("no util-linux script here: the terminal test is skipped");
        return;
    };
    let repo = git_folder();
    let work = Folder::new("edit-pty");
    let log = work.0.join("log");
    let editor = work.0.join("editor.sh");
    std::fs::write(
        &editor,
        format!(
            "{{ echo \"pwd=$(pwd)\"; echo \"args=$*\"; echo \"stty=$(stty -g)\"; }} > \"{log}.tmp\"\nmv \"{log}.tmp\" \"{log}\"\nsleep 0.3\necho \"$0-RAN\"\n",
            log = log.display()
        ),
    )
    .unwrap();

    let fake = FakeHersir::start();
    let keychain = fake::keychain(&fake.dir, Some(KEY));
    let mut projects = demo_json("list_projects");
    for p in projects.as_array_mut().unwrap() {
        if p["key"] == "GFW" {
            p["repoPath"] = serde_json::json!(repo.0);
        }
    }
    fake.answer("list_projects", projects);
    fake.answer("live_runs", serde_json::json!([]));

    let cmd = format!("stty cols 120 rows 30; echo STTY1=$(stty -g); '{}'; echo EXIT=$?; echo STTY2=$(stty -g)", env!("CARGO_BIN_EXE_hersir-tui"));
    let mut child = Command::new(script)
        .args(["-qefc", &cmd, "/dev/null"])
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm-256color")
        .env("HERSIR_DATA_DIR", &fake.dir)
        .env("HERSIR_FAKE_KEYCHAIN", &keychain)
        .env("EDITOR", format!("/bin/sh {}", editor.display()))
        .env_remove("VISUAL")
        .env_remove("HERSIR_TUI_TEST_PANIC")
        .env_remove("TMUX")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let size = |n: u16| NonZero::new(n).unwrap();
    // all it wrote, and the screen that makes: hersir-tui sends only the cells that changed, so the words on the screen
    // needn't be in one piece in what it wrote
    let out = Arc::new(Mutex::new((Vec::<u8>::new(), vt100::Parser::new(size(30), size(120), 0))));
    let mut stdout = child.stdout.take().unwrap();
    let reader = {
        let out = out.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let mut out = out.lock().unwrap();
                out.0.extend_from_slice(&buf[..n]);
                out.1.process(&buf[..n]);
            }
        })
    };
    let mut stdin = child.stdin.take().unwrap();
    let seen = || {
        let out = out.lock().unwrap();
        (String::from_utf8_lossy(&out.0).into_owned(), out.1.screen().contents())
    };
    // until `done` with all it wrote and the screen now; how much it had written then
    let mut answered = 0;
    let mut wait = |what: &str, done: &dyn Fn(&str, &str) -> bool, stdin: &mut std::process::ChildStdin| -> usize {
        let start = Instant::now();
        loop {
            let (all, screen) = seen();
            let asked = all.matches("\x1b[6n").count();
            while answered < asked {
                stdin.write_all(b"\x1b[1;1R").unwrap();
                stdin.flush().unwrap();
                answered += 1;
            }
            if done(&all, &screen) {
                return all.len();
            }
            assert!(start.elapsed() < Duration::from_secs(20), "waited 20 s for {what}; the screen:\n{screen}\nall it wrote: {all:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let press = |stdin: &mut std::process::ChildStdin, k: &[u8]| {
        std::thread::sleep(Duration::from_millis(250));
        stdin.write_all(k).unwrap();
        stdin.flush().unwrap();
    };
    // what hersir-tui draws: on the screen
    wait("the board", &|_, screen| screen.contains("Backlog") && screen.contains("fake-pc"), &mut stdin);
    press(&mut stdin, b">edit GFW");
    wait("the prompt", &|_, screen| screen.contains("edit GFW"), &mut stdin);
    press(&mut stdin, b"\r");
    wait("the files", &|_, screen| screen.contains("GFW files") && screen.contains("4 of 4"), &mut stdin);
    press(&mut stdin, b"main");
    // src/main.rs's preview shows once it is the match
    wait("the match", &|_, screen| screen.contains("println!"), &mut stdin);
    press(&mut stdin, b"\r");
    // what the editor and the shell print: in all it wrote, as hersir-tui takes the screen back right after the editor
    let ran = wait("the editor", &|all, _| all.contains("editor.sh-RAN"), &mut stdin);
    let back = wait("the board again", &|_, screen| screen.contains("Backlog") && screen.contains("Chief"), &mut stdin);
    press(&mut stdin, b"q");
    wait("the exit", &|all, _| ["STTY1=", "EXIT=", "STTY2="].iter().all(|l| all.contains(l)), &mut stdin);
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(20), "script didn't end");
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(stdin);
    reader.join().unwrap();
    let (all, _) = seen();
    let line = |marker: &str| all[all.find(marker).unwrap() + marker.len()..].lines().next().unwrap_or_default().trim().to_string();
    assert_eq!(line("EXIT="), "0", "{all:?}");
    let cooked = line("STTY1=");
    assert_eq!(cooked, line("STTY2="), "the terminal as it was after q");

    let report: std::collections::HashMap<String, String> = std::fs::read_to_string(&log)
        .unwrap_or_else(|e| panic!("the editor wrote nothing ({e}): {all:?}"))
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    assert_eq!(Path::new(&report["pwd"]).canonicalize().unwrap(), repo.0.canonicalize().unwrap(), "the editor in the project's folder");
    assert_eq!(report["args"], "src/main.rs", "the chosen file, relative to the folder");
    assert_eq!(report["stty"], cooked, "the terminal given back as it was while the editor ran");

    // the alternate screen left before it ran, taken again after, cleared, and everything drawn anew
    let i = all[..ran].rfind("editor.sh-RAN").unwrap();
    let before = &all[..i];
    let left = before.rfind("\x1b[?1049l").expect("the alternate screen left before the editor");
    assert!(before.rfind("\x1b[?1049h").is_none_or(|h| h < left), "not taken again before the editor ends");
    let after = &all[i..back];
    let entered = after.find("\x1b[?1049h").expect("the alternate screen taken again after the editor");
    assert!(after[entered..].contains("\x1b[2J"), "the screen cleared after the editor");
    for word in ["Chief", "Backlog", "To do", "My team"] {
        assert!(after[entered..].contains(word), "{word} drawn again after the editor");
    }
    assert!(hersir_tui::client::answers(&fake.socket()), "Hersir keeps running");
}
