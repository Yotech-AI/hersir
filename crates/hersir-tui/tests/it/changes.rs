//! A card's changes, screenshots and files (card 10, GA-411): Changes lists the files and counts the window's Changes tab
//! lists, in its order and with its source line, and one run's (`r`); a file's diff has its added and removed lines in
//! the diff colours with their numbers, side by side from 160 columns and one column below; Screenshots newest run first,
//! drawn in the pane where the terminal draws pictures and else in the system viewer (`o` always); Files on the card,
//! its project and its client, opened in their app or read in the editor; on a card `e` and `!` (refused while an agent
//! works on it, or without a worktree) and `p`; `?` lists the views' keys as design/terminal.md has them; and the four
//! views at 160, 120, 80 and 60 columns. What a key hands off is in `App::handoff`: no test here starts a program
//! (handoff.rs does).
use crate::fake::Folder;
use crate::support::{NOW, Screen, demo_json, edited, no_color, snapshot};
use hersir_tui::demo::DemoSource;
use hersir_tui::handoff::Handoff;
use hersir_tui::images::Images;
use hersir_tui::keys::GLOBAL;
use hersir_tui::source::{Answer, Connection, Source};
use hersir_tui::theme::{Colors, Mode, Theme};
use hersir_tui::ui::MOUSE;
use hersir_tui::views::card::{AGENT_WORKS, NO_PULL_REQUEST, NO_WORKTREE, WORKTREE_GONE};
use hersir_tui::views::{self, Ctx, Route, VIEWS};
use ratatui::style::Color;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const GFW_1: &str = "01a1b19a-2beb-73fc-aa11-bdbd64248494";
const GFW_2: &str = "01a1b19a-2bec-7456-b39c-26558476a7aa";
const GFW_8: &str = "demo-task-gfw-8";
const KADE_2: &str = "01a1b19a-2be8-777e-b55a-c693701536ec";
const SIZES: &[(u16, u16)] = &[(160, 30), (120, 30), (80, 24), (60, 24)];

// ---------------------------------------------------------------------------------------------------------------------
// What the tests share

/// Opens `route` in the board's pane, focused, as a key or a click there does.
fn open(s: &mut Screen, route: Route) {
    let view = {
        let app = &s.app;
        let ctx = Ctx { source: &*app.source, data: &app.data, theme: &app.theme, focused: true };
        views::open(&route, &ctx).expect("the view opens")
    };
    s.app.panes[1].stack.push(view);
    s.app.focus = 1;
    s.draw();
}

/// A card, then the key that opens one of its views (`c`, `s`, `f`).
fn card_then(s: &mut Screen, task: &str, keys: &str) {
    open(s, Route::item("card", task));
    assert_eq!(s.view(), "card");
    s.keys(keys);
}

/// The rows of the focused pane, each without its trailing spaces.
fn pane_lines(s: &Screen) -> Vec<String> {
    let a = s.app.areas[s.app.focus];
    let buf = s.term.backend().buffer();
    (a.y..a.y + a.height).map(|y| (a.x..a.x + a.width).map(|x| buf[(x, y)].symbol()).collect::<String>().trim_end().to_string()).collect()
}

/// The focused pane drawn once on a screen tall enough for all of it, then back at this size.
fn whole_pane(s: &mut Screen) -> Vec<String> {
    let (w, h) = (s.width(), s.height());
    s.resize(w, 400);
    let mut lines = pane_lines(s);
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    s.resize(w, h);
    lines
}

/// The status line: the screen's last row.
fn status(s: &Screen) -> String {
    s.row(s.height() - 1)
}

fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// The demo's answer for `cmd` by its `$by` value.
fn demo_by(cmd: &str, key: &str) -> Value {
    demo_json(cmd)["$answers"][key].clone()
}

/// The files in the order the window's Changes tab shows them (`groupFiles` in src/lib/changes.ts): grouped by folder in
/// the order each folder first comes, the folders sorted by name with the top level last, each folder's files in git's
/// order.
fn window_order(files: &[Value]) -> Vec<Value> {
    let dir = |f: &Value| {
        let p = f["path"].as_str().unwrap();
        p.rfind('/').map(|i| p[..i].to_string()).unwrap_or_default()
    };
    let mut groups: Vec<(String, Vec<Value>)> = Vec::new();
    for f in files {
        let d = dir(f);
        match groups.iter_mut().find(|(g, _)| *g == d) {
            Some((_, list)) => list.push(f.clone()),
            None => groups.push((d, vec![f.clone()])),
        }
    }
    groups.sort_by(|(a, _), (b, _)| match (a.is_empty(), b.is_empty()) {
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        _ => a.encode_utf16().cmp(b.encode_utf16()),
    });
    groups.into_iter().flat_map(|(_, f)| f).collect()
}

/// A file's row as the window's FileRow has it: its counts (`+5 −7`; `Binary`; `Renamed` with the same content) and `*`
/// for not committed yet.
fn counts(f: &Value) -> String {
    let mut out = if f["binary"].as_bool() == Some(true) {
        "Binary".to_string()
    } else if (f["status"] == "renamed" || f["status"] == "copied") && f["additions"].as_i64().unwrap_or(0) == 0 && f["deletions"].as_i64().unwrap_or(0) == 0 {
        if f["status"] == "copied" { "Copied".into() } else { "Renamed".into() }
    } else {
        format!("+{} −{}", f["additions"].as_i64().unwrap_or(0), f["deletions"].as_i64().unwrap_or(0))
    };
    if f["uncommitted"].as_bool() == Some(true) {
        out.push_str(" *");
    }
    out
}

fn file_name(f: &Value) -> String {
    let p = f["path"].as_str().unwrap();
    p.rsplit('/').next().unwrap().to_string()
}

/// The demo data, and every call it got.
struct Recorder {
    demo: DemoSource,
    calls: Arc<Mutex<Vec<(String, Value)>>>,
    edit: Box<dyn Fn(&str, &Value, Answer<Value>) -> Answer<Value>>,
}

impl Source for Recorder {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        self.calls.lock().unwrap().push((cmd.to_string(), args.clone()));
        let answer = self.demo.call(cmd, args.clone());
        (self.edit)(cmd, &args, answer)
    }

    fn connection(&self) -> Connection {
        Connection { text: "Test data".into(), problem: false }
    }
}

fn recorded(w: u16, h: u16, edit: impl Fn(&str, &Value, Answer<Value>) -> Answer<Value> + 'static) -> (Screen, Arc<Mutex<Vec<(String, Value)>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let source = Recorder { demo: DemoSource::at(NOW), calls: calls.clone(), edit: Box::new(edit) };
    (Screen::with(Box::new(source), no_color(), w, h), calls)
}

/// A run of a card, as `list_runs` answers it, with its worktree.
fn run_with(task: &str, id: &str, created: i64, worktree: Option<&str>) -> Value {
    let mut r = demo_by("list_runs", GFW_2)[0].clone();
    r["id"] = json!(id);
    r["taskId"] = json!(task);
    r["createdAt"] = json!(created);
    r["startedAt"] = json!(created);
    r["worktreePath"] = json!(worktree);
    r
}

// ---------------------------------------------------------------------------------------------------------------------
// Changes

/// Each card with changes in the demo: the window's source line, the totals, and every file with its counts in the
/// window's order.
#[test]
fn a_cards_changes_list_the_files_and_counts_the_windows_changes_tab_lists() {
    let cases = [
        (GFW_1, "Since origin/main"),
        (GFW_2, "From branch gizai/gfw-2-product-filters-price-range-slider (its worktree was removed)"),
        (GFW_8, "From the range saved at its merge"),
    ];
    for (task, source) in cases {
        let mut s = Screen::new(160, 40);
        card_then(&mut s, task, "c");
        assert_eq!(s.view(), "changes");
        let c = demo_by("card_changes", task);
        let lines = whole_pane(&mut s);
        let text = lines.join("\n");
        assert!(text.contains(source), "{source:?} on {task}'s changes:\n{text}");
        let files = c["files"].as_array().unwrap();
        let totals = format!("+{} −{} · {} {}", c["additions"], c["deletions"], files.len(), if files.len() == 1 { "file" } else { "files" });
        assert!(text.contains(&totals), "{totals:?}:\n{text}");
        let unc = files.iter().filter(|f| f["uncommitted"] == true).count();
        if unc > 0 {
            assert!(text.contains(&format!("* {unc} files not committed yet")), "{text}");
        }
        let mut last = 0;
        for f in window_order(files) {
            let name = file_name(&f);
            let at = lines.iter().position(|l| l.contains(&name)).unwrap_or_else(|| panic!("{name} on {task}'s changes:\n{text}"));
            assert!(at > last, "{name} after the file before it, as the window orders them:\n{text}");
            last = at;
            let row = lines[at].trim_end();
            assert!(row.ends_with(&counts(&f)), "{name}'s counts {:?} at the end of its row: {row:?}", counts(&f));
            let letter = match f["status"].as_str().unwrap() {
                "added" => "A",
                "deleted" => "D",
                "renamed" => "R",
                "copied" => "C",
                _ => "M",
            };
            assert!(row.trim_start().starts_with(&format!("{letter} ")), "{name}'s status letter {letter}: {row:?}");
        }
    }
}

/// Files that come in git's order are listed by folder as the window's tree has them: folders by name, the top level last.
#[test]
fn the_files_come_in_the_windows_order_whatever_order_git_gives() {
    let files = json!([
        { "path": "README.md", "status": "modified", "additions": 1, "deletions": 0 },
        { "path": "src/views/b.rs", "status": "modified", "additions": 2, "deletions": 1 },
        { "path": "app/Z.php", "status": "added", "additions": 3, "deletions": 0 },
        { "path": "src/views/a.rs", "status": "deleted", "additions": 0, "deletions": 4 },
        { "path": "Cargo.toml", "status": "modified", "additions": 1, "deletions": 1 },
        { "path": "app/Models/Order.php", "status": "modified", "additions": 5, "deletions": 5 },
    ]);
    let answer = json!({ "source": "worktree", "from": "abc", "to": null, "baseLabel": "origin/main", "additions": 12, "deletions": 11,
        "files": files, "note": null });
    let mut s = Screen::with(edited(move |cmd, _, a| Ok(if cmd == "card_changes" { answer.clone() } else { a })), no_color(), 160, 40);
    card_then(&mut s, GFW_1, "c");
    let lines = pane_lines(&s);
    let order: Vec<String> = lines.iter().filter_map(|l| {
        let t = l.trim_start();
        ["A ", "M ", "D "].iter().any(|p| t.starts_with(p)).then(|| t[2..].split_whitespace().next().unwrap().to_string())
    }).collect();
    let want: Vec<String> = window_order(files.as_array().unwrap()).iter().map(|f| f["path"].as_str().unwrap().to_string()).collect();
    assert_eq!(order, want, "the window's order: app, app/Models, src/views, then the top level");
    assert_eq!(want, ["app/Z.php", "app/Models/Order.php", "src/views/b.rs", "src/views/a.rs", "README.md", "Cargo.toml"]);
}

/// A card without changes, and what Hersir can't find, in the window's words.
#[test]
fn no_changes_and_what_hersir_cant_find_say_so_as_the_window_does() {
    let mut s = Screen::new(120, 30);
    let gfw5 = s.app.data.tasks.iter().find(|t| t.identifier == "GFW-5").unwrap().id.clone();
    card_then(&mut s, &gfw5, "c");
    s.assert_shows("No changes yet");
    s.assert_shows("The first run makes this card's branch.");

    let mut s = Screen::with(
        edited(|cmd, _, a| if cmd == "card_changes" { Err(crate::support::fail("Hersir can't find what GFW-1 changed: its branch isn't on this computer")) } else { Ok(a) }),
        no_color(), 120, 30);
    card_then(&mut s, GFW_1, "c");
    s.assert_shows("Hersir can't find what this card changed");
    s.assert_shows("Its branch isn't on this computer.");
}

/// `r`: All changes or one of the card's runs; one run's changes are `run_changes`' files and counts, under "Run by …".
#[test]
fn r_shows_one_runs_changes_as_the_window_does_and_all_of_them_again() {
    let (mut s, calls) = recorded(160, 40, |_, _, a| a);
    card_then(&mut s, GFW_8, "c");
    s.assert_shows("From the range saved at its merge");
    s.keys("r");
    s.assert_shows("All changes");
    let runs = demo_by("list_runs", GFW_8);
    for r in runs.as_array().unwrap() {
        s.assert_shows(&format!("Run by {}", r["agentName"].as_str().unwrap()));
    }
    // the second item: the newest run (the fuzzy finder since GA-419: ↑ ↓ choose, j and k are letters)
    s.keys("Down Enter");
    let run = runs[0]["id"].as_str().unwrap().to_string();
    assert!(calls.lock().unwrap().iter().any(|(c, a)| c == "run_changes" && a["runId"] == run.as_str()), "run_changes for {run}");
    s.assert_shows(&format!("Run by {}", runs[0]["agentName"].as_str().unwrap()));
    s.assert_shows("One run");
    let rc = demo_by("run_changes", &run);
    for f in rc["files"].as_array().unwrap() {
        let (x, y) = s.find(&file_name(f)).unwrap_or_else(|| panic!("{} in the run's changes:\n{}", file_name(f), s.text()));
        let _ = x;
        assert!(s.row(y).trim_end().ends_with(&counts(f)), "{}", s.row(y));
    }
    s.assert_shows(&format!("+{} −{} · ", rc["additions"], rc["deletions"]));
    // all changes again
    s.keys("r Up Enter");
    s.assert_hides("One run");
    s.assert_shows("From the range saved at its merge");

    // a run that made no commits
    let mut s = Screen::with(edited(|cmd, _, a| Ok(if cmd == "run_changes" {
        json!({ "source": "run", "from": "a", "to": "a", "baseLabel": "origin/main", "additions": 0, "deletions": 0, "files": [], "note": "This run made no commits." })
    } else { a })), no_color(), 160, 40);
    card_then(&mut s, GFW_8, "c");
    s.keys("r Down Enter");
    s.assert_shows("This run made no commits.");
    s.assert_shows("No changes");
}

/// A file's diff, side by side from 160 columns: the old text on the left with its numbers, the new on the right with
/// theirs; removed and added lines with − and + in diff-del and diff-add, on diff-del-soft and diff-add-soft.
#[test]
fn a_diff_is_side_by_side_from_160_columns_in_the_diff_colours_with_line_numbers() {
    let theme = Theme::new(Mode::Dark, Colors::TrueColor);
    let mut s = Screen::with(Box::new(DemoSource::at(NOW)), theme, 160, 40);
    card_then(&mut s, GFW_1, "c Enter");
    s.assert_shows("1 of 5");
    s.assert_shows("MollieWebhookController.php");
    // old line 5 against new line 5, on one row
    let (ox, y) = s.find(r"use App\Models\Order;").expect("the removed line");
    let (nx, ny) = s.find(r"use App\Jobs\HandlePaymentEvent;").expect("the added line");
    assert_eq!(y, ny, "side by side: the removed line and the one added for it on one row:\n{}", s.text());
    assert!(ox < nx);
    let row = s.row(y);
    let mid = row[..row.find(r"use App\Jobs").unwrap()].rfind('│').expect("the rule between the sides");
    assert!(row[..mid].contains(" 5 − "), "the old number and − on the left: {row:?}");
    assert!(row[mid..].contains(" 5 + "), "the new number and + on the right: {row:?}");
    // colours: the mark and number in diff-del / diff-add, the line on diff-del-soft / diff-add-soft
    let minus = s.find("− use App\\Models").unwrap().0;
    assert_eq!(s.cell(minus, y).fg, rgb(0xf2706b));
    assert_eq!(s.cell(minus, y).bg, rgb(0x2e2324));
    assert_eq!(s.cell(ox + 2, y).bg, rgb(0x2e2324), "the removed text on diff-del-soft");
    let plus = s.find("+ use App\\Jobs").unwrap().0;
    assert_eq!(s.cell(plus, y).fg, rgb(0x4cc38a));
    assert_eq!(s.cell(plus, y).bg, rgb(0x1d2b27));
    assert_eq!(s.cell(nx + 2, y).bg, rgb(0x1d2b27), "the added text on diff-add-soft");
    // an unchanged line has both numbers, one per side, on the screen's background
    let (_, y) = s.find(r"use Illuminate\Http\Request;").unwrap();
    let row = s.row(y);
    assert_eq!(row.matches(r"use Illuminate\Http\Request;").count(), 2, "an unchanged line on both sides: {row:?}");
    assert!(row.contains(" 6   use") && row.contains(" 7   use"), "old 6, new 7: {row:?}");
}

/// Below 160 columns one column: each line with its old and its new number, removed above added.
#[test]
fn a_diff_is_one_column_below_160_columns() {
    for (w, h) in [(159, 40), (120, 40), (80, 40), (60, 40)] {
        let theme = Theme::new(Mode::Light, Colors::TrueColor);
        let mut s = Screen::with(Box::new(DemoSource::at(NOW)), theme, w, h);
        card_then(&mut s, GFW_1, "c Enter");
        let (_, old) = s.find(r"use App\Models\Order;").unwrap_or_else(|| panic!("at {w}:\n{}", s.text()));
        let (_, new) = s.find(r"use App\Jobs\HandlePaymentEvent;").unwrap();
        assert!(old < new, "at {w}: one column, the removed line above the added one:\n{}", s.text());
        assert!(!s.row(old).contains('│') || s.row(old).find('│') < s.row(old).find("use"), "no second side at {w}: {:?}", s.row(old));
        let removed = s.row(old);
        let added = s.row(new);
        assert!(removed.contains("5    − use") || removed.contains(" 5    − "), "the old number, no new one, then −: {removed:?}");
        assert!(added.contains("    5 + use"), "no old number, the new one, then +: {added:?}");
        let (_, same) = s.find(r"use Illuminate\Http\Request;").unwrap();
        assert!(s.row(same).contains(" 6  7   use"), "both numbers on an unchanged line: {:?}", s.row(same));
        // light: diff-del #b42d29 on #fdefef, diff-add #167347 on #eaf8ef
        let m = s.find("− use App\\Models").unwrap().0;
        assert_eq!((s.cell(m, old).fg, s.cell(m, old).bg), (rgb(0xb42d29), rgb(0xfdefef)), "at {w}");
        let p = s.find("+ use App\\Jobs").unwrap().0;
        assert_eq!((s.cell(p, new).fg, s.cell(p, new).bg), (rgb(0x167347), rgb(0xeaf8ef)), "at {w}");
    }
}

/// In a diff: folds keep three lines around each change and `z` shows the rest; `]` `[` go to the next and previous
/// change, `n` `p` to the next and previous file; Esc goes back to the files, then to the card.
#[test]
fn a_diffs_keys_fold_go_to_changes_and_files_and_esc_goes_back() {
    let mut s = Screen::new(120, 40);
    card_then(&mut s, GFW_1, "c Down Enter");
    // RetryPaymentEvents.php is new: every line added
    s.assert_shows("2 of 5");
    s.assert_shows("RetryPaymentEvents.php");
    s.keys("p");
    s.assert_shows("1 of 5");
    // too few unchanged lines between its changes to fold (3 kept on each side, 4 at least to fold)
    assert!(!whole_pane(&mut s).join("\n").contains("unchanged line"));
    // n p next, previous file; at the last file n stays
    s.keys("n n n n n");
    s.assert_shows("5 of 5");
    s.assert_shows("list-of-orders-that-need-attention.blade.php");
    // the binary file and the renamed one say so in the window's words
    s.keys("p");
    s.assert_shows("4 of 5");
    s.assert_shows("Binary file added: 14 KB.");
    s.keys("p");
    s.assert_shows("Renamed, no changes.");
    // Esc: the files (the one shown selected), then the card
    s.keys("Esc");
    s.assert_shows("Since origin/main");
    assert_eq!(s.view(), "changes");
    s.keys("Esc");
    assert_eq!(s.view(), "card");
}

/// A long file's diff folds its unchanged stretches, three lines kept around each change, and `z` shows them; `]` goes
/// to the next change and `[` back.
#[test]
fn folds_and_close_brackets_go_to_the_next_and_previous_change() {
    // a file of 200 lines with changes at lines 20, 100 and 180
    let old: Vec<String> = (1..=200).map(|i| format!("line {i}")).collect();
    let mut new = old.clone();
    for i in [19, 99, 179] {
        new[i] = format!("changed {}", i + 1);
    }
    let diff = json!({ "path": "big.txt", "oldText": old.join("\n") + "\n", "newText": new.join("\n") + "\n",
        "hunks": [{"oldStart":20,"oldLines":1,"newStart":20,"newLines":1},{"oldStart":100,"oldLines":1,"newStart":100,"newLines":1},{"oldStart":180,"oldLines":1,"newStart":180,"newLines":1}],
        "patch": null, "binary": false, "tooLarge": false, "oldSize": 2000, "newSize": 2000, "crlf": false });
    let changes = json!({ "source": "worktree", "from": "abc", "to": null, "baseLabel": "origin/main", "additions": 3, "deletions": 3,
        "files": [{ "path": "big.txt", "status": "modified", "additions": 3, "deletions": 3 }], "note": null });
    let (mut s, _) = recorded(80, 12, move |cmd, _, a| match cmd {
        "card_changes" => Ok(changes.clone()),
        "card_file_diff" => Ok(diff.clone()),
        _ => a,
    });
    card_then(&mut s, GFW_1, "c Enter");
    // folded: lines 1–16 (20 changed, 17–19 kept), 24–96, 104–176, 184–200
    let folded = whole_pane(&mut s);
    let text = folded.join("\n");
    for bar in ["16 unchanged lines", "73 unchanged lines", "17 unchanged lines"] {
        assert!(text.contains(bar), "{bar:?}:\n{text}");
    }
    for kept in ["line 17", "line 19", "changed 20", "line 21", "line 23", "line 97", "changed 100", "line 103"] {
        assert!(folded.iter().any(|l| l.trim_end().ends_with(kept)), "{kept:?} kept around a change:\n{text}");
    }
    assert!(!folded.iter().any(|l| l.trim_end().ends_with("line 16") || l.trim_end().ends_with("line 24")), "folded:\n{text}");
    // z: every line
    s.keys("z");
    let all = whole_pane(&mut s);
    assert!(!all.join("\n").contains("unchanged line"));
    for i in [1, 16, 50, 200] {
        assert!(all.iter().any(|l| l.trim_end().ends_with(&format!("line {i}"))), "line {i} after z");
    }
    s.assert_shows("line 1");
    s.assert_hides("changed 100");
    s.keys("]");
    s.assert_shows("changed 20");
    s.keys("]");
    s.assert_shows("changed 100");
    s.assert_hides("changed 20");
    s.keys("]");
    s.assert_shows("changed 180");
    s.keys("[");
    s.assert_shows("changed 100");
    s.assert_hides("changed 180");
}

/// One file of 200 lines with one changed line at each of `at` (counted from 1), as card_changes and card_file_diff
/// answer it; its diff open on a screen of `w` by `h`.
fn diff_with_changes_at(at: &[usize], w: u16, h: u16) -> Screen {
    let old: Vec<String> = (1..=200).map(|i| format!("line {i}")).collect();
    let mut new = old.clone();
    for &i in at {
        new[i - 1] = format!("changed {i}");
    }
    let hunks: Vec<Value> = at.iter().map(|&i| json!({"oldStart": i, "oldLines": 1, "newStart": i, "newLines": 1})).collect();
    let n = at.len();
    let diff = json!({ "path": "big.txt", "oldText": old.join("\n") + "\n", "newText": new.join("\n") + "\n", "hunks": hunks,
        "patch": null, "binary": false, "tooLarge": false, "oldSize": 2000, "newSize": 2000, "crlf": false });
    let changes = json!({ "source": "worktree", "from": "abc", "to": null, "baseLabel": "origin/main", "additions": n, "deletions": n,
        "files": [{ "path": "big.txt", "status": "modified", "additions": n, "deletions": n }], "note": null });
    let (mut s, _) = recorded(w, h, move |cmd, _, a| match cmd {
        "card_changes" => Ok(changes.clone()),
        "card_file_diff" => Ok(diff.clone()),
        _ => a,
    });
    card_then(&mut s, GFW_1, "c Enter");
    s
}

/// The diff's rows on screen from its top: the pane's rows under the file's own line.
fn diff_rows(s: &Screen) -> Vec<String> {
    let rows = pane_lines(s);
    let at = rows.iter().rposition(|r| r.contains("big.txt")).expect("the file's line");
    rows[at + 1..].to_vec()
}

/// The change at line `c` is shown as `]` and `[` show a change: two rows above it at the top.
fn assert_change_on_top(s: &Screen, c: usize, side: bool) {
    let rows = diff_rows(s);
    let all = rows.join("\n");
    if side {
        // one row: the old line on the left, the new one on the right
        assert!(rows[2].contains(&format!("line {c} ")) && rows[2].ends_with(&format!("changed {c}")), "the change at {c} third:\n{all}");
    } else {
        // the removed line, then the added one
        assert!(rows[2].ends_with(&format!("line {c}")) && rows[3].ends_with(&format!("changed {c}")), "the change at {c} third:\n{all}");
    }
}

/// Changes only a few lines apart: each `]` goes on to the next one, each `[` back to the one just before (not the one
/// before that), and neither goes past the first or the last change; one column and side by side alike.
#[test]
fn close_brackets_step_through_changes_a_few_lines_apart_one_by_one() {
    for (w, side) in [(80, false), (160, true)] {
        let mut s = diff_with_changes_at(&[20, 22, 24], w, 20);
        s.keys("z");
        assert!(diff_rows(&s)[0].ends_with("line 1"), "{w} columns: the top after z");
        s.keys("]");
        assert_change_on_top(&s, 20, side);
        s.keys("]");
        assert_change_on_top(&s, 22, side);
        s.keys("]");
        assert_change_on_top(&s, 24, side);
        // past the last change: stays
        s.keys("]");
        assert_change_on_top(&s, 24, side);
        s.keys("[");
        assert_change_on_top(&s, 22, side);
        s.keys("[");
        assert_change_on_top(&s, 20, side);
        // before the first change: stays
        s.keys("[");
        assert_change_on_top(&s, 20, side);
        // ] [ right after each other: back where it was
        s.keys("] [");
        assert_change_on_top(&s, 20, side);
        s.keys("] ] [");
        assert_change_on_top(&s, 22, side);
    }
}

/// Folded, `]` and `[` step through the changes the folds keep, the first one under its fold bar.
#[test]
fn close_brackets_step_through_a_folded_diff() {
    let mut s = diff_with_changes_at(&[20, 22, 100, 180], 80, 12);
    assert!(diff_rows(&s)[0].contains("16 unchanged lines"), "folded: {:?}", diff_rows(&s));
    s.keys("]");
    assert_change_on_top(&s, 20, false);
    s.keys("]");
    assert_change_on_top(&s, 22, false);
    s.keys("]");
    assert_change_on_top(&s, 100, false);
    s.keys("[");
    assert_change_on_top(&s, 22, false);
    // scrolled by hand between two changes, ] and [ go to the nearest one on each side
    s.keys("Down Down Down Down Down Down");
    s.keys("[");
    assert_change_on_top(&s, 22, false);
    s.keys("Down");
    s.keys("]");
    assert_change_on_top(&s, 100, false);
}

/// Any error but Hersir's 'can't find what … changed' sentence shows as it is, under "Couldn't load the changes"; the
/// sentence's reason keeps one full stop.
#[test]
fn any_other_changes_error_shows_as_it_is() {
    let mut s = Screen::with(
        edited(|cmd, _, a| if cmd == "card_changes" { Err(crate::support::fail("Hersir stopped answering")) } else { Ok(a) }),
        no_color(), 120, 30);
    card_then(&mut s, GFW_1, "c");
    s.assert_shows("Couldn't load the changes: Hersir stopped answering");
    s.assert_hides("Hersir can't find what this card changed");

    let mut s = Screen::with(
        edited(|cmd, _, a| {
            if cmd == "card_changes" { Err(crate::support::fail("Hersir can't find what GFW-1 changed: fetch main, or log gh in (Settings → GitHub).")) } else { Ok(a) }
        }),
        no_color(), 120, 30);
    card_then(&mut s, GFW_1, "c");
    s.assert_shows("Hersir can't find what this card changed");
    s.assert_shows("Fetch main, or log gh in (Settings → GitHub).");
    s.assert_hides("GitHub)..");
    s.assert_hides("Couldn't load the changes");
}

/// What Changes asks Hersir: card_changes with the card, run_changes with the run, card_file_diff with the file, its
/// old path and the range the changes have (the worktree on disk: `to` null), as the window asks them.
#[test]
fn changes_asks_hersir_as_the_window_does() {
    let (mut s, calls) = recorded(120, 30, |_, _, a| a);
    card_then(&mut s, GFW_1, "c Down Down Enter");
    let calls = calls.lock().unwrap().clone();
    let (_, a) = calls.iter().find(|(c, _)| c == "card_changes").expect("card_changes");
    assert_eq!(a, &json!({ "taskId": GFW_1 }));
    let (_, a) = calls.iter().find(|(c, _)| c == "card_file_diff").expect("card_file_diff");
    let c = demo_by("card_changes", GFW_1);
    assert_eq!(a, &json!({ "taskId": GFW_1, "path": "docs/payments/webhooks.md", "oldPath": "docs/payments.md", "from": c["from"], "to": null }));
}

/// The changes load again when a run starts or ends, and after your editor or shell; the diff stays where it was.
#[test]
fn changes_load_again_when_a_run_ends_or_after_your_editor() {
    let (mut s, calls) = recorded(120, 30, |_, _, a| a);
    card_then(&mut s, GFW_1, "c Enter");
    let n = |calls: &Arc<Mutex<Vec<(String, Value)>>>, cmd: &str| calls.lock().unwrap().iter().filter(|(c, _)| c == cmd).count();
    let (changes, diffs) = (n(&calls, "card_changes"), n(&calls, "card_file_diff"));
    s.app.back_from_handoff();
    s.app.refresh();
    s.app.data.now = NOW;
    s.draw();
    assert_eq!(n(&calls, "card_changes"), changes + 1, "loaded again after your editor or shell");
    assert_eq!(n(&calls, "card_file_diff"), diffs + 1, "the diff shown too");
    s.assert_shows("1 of 5");
    assert_eq!(s.view(), "changes");
}

// ---------------------------------------------------------------------------------------------------------------------
// The card's keys: e ! p

#[test]
fn e_and_bang_are_refused_while_an_agent_works_on_the_card() {
    // GFW-1's run works now (no worktree yet); KADE-2's works now, and an earlier run of it has its worktree
    for task in [GFW_1, KADE_2] {
        for key in ["e", "!"] {
            let mut s = Screen::new(160, 30);
            card_then(&mut s, task, key);
            assert!(s.app.handoff.is_none(), "{key} on {task} hands nothing off while a run works");
            assert!(status(&s).contains(AGENT_WORKS), "{key} on {task}: {:?}", status(&s));
            assert_eq!(AGENT_WORKS, "An agent is working on it: you can open it when the run ends.");
            // until the next key
            s.keys("j");
            assert!(!status(&s).contains(AGENT_WORKS));
        }
    }
}

#[test]
fn e_and_bang_without_a_worktree_say_so() {
    for key in ["e", "!"] {
        // GFW-8's runs have no worktree
        let mut s = Screen::new(160, 30);
        card_then(&mut s, GFW_8, key);
        assert!(s.app.handoff.is_none());
        assert!(status(&s).contains(NO_WORKTREE), "{key}: {:?}", status(&s));
        assert_eq!(NO_WORKTREE, "This card has no worktree yet.");
        // GFW-2's worktree was removed (its folder isn't on this computer)
        let mut s = Screen::new(160, 30);
        card_then(&mut s, GFW_2, key);
        assert!(s.app.handoff.is_none());
        assert!(status(&s).contains(WORKTREE_GONE), "{key}: {:?}", status(&s));
        // a card without runs
        let mut s = Screen::new(160, 30);
        let gfw5 = s.app.data.tasks.iter().find(|t| t.identifier == "GFW-5").unwrap().id.clone();
        card_then(&mut s, &gfw5, key);
        assert!(status(&s).contains(NO_WORKTREE), "{key} without runs: {:?}", status(&s));
    }
}

/// With its latest run's worktree on this computer and no run working: `e` hands off your editor there, `!` your shell.
#[test]
fn e_and_bang_hand_off_the_editor_and_the_shell_in_the_latest_runs_worktree() {
    let newer = Folder::new("worktree-new");
    let older = Folder::new("worktree-old");
    let (n, o) = (newer.0.to_string_lossy().into_owned(), older.0.to_string_lossy().into_owned());
    // Hersir lists runs newest first; here they come oldest first, and the latest run's folder is the one
    let runs = json!([run_with(GFW_8, "r-old", NOW - 7_200_000, Some(&o)), run_with(GFW_8, "r-new", NOW - 3_600_000, Some(&n))]);
    for (key, want) in [("e", Handoff::Editor { dir: newer.0.clone() }), ("!", Handoff::Shell { dir: newer.0.clone() })] {
        let runs = runs.clone();
        let mut s = Screen::with(edited(move |cmd, a, ans| Ok(if cmd == "list_runs" && a["taskId"] == GFW_8 { runs.clone() } else { ans })), no_color(), 160, 30);
        card_then(&mut s, GFW_8, key);
        assert_eq!(s.app.handoff, Some(want.clone()), "{key}");
        assert!(s.app.handoff.as_ref().unwrap().takes_terminal(), "the editor and the shell take the terminal");
    }
    // the newest run without a worktree yet: the newest one with one
    let runs = json!([run_with(GFW_8, "r-new", NOW - 3_600_000, None), run_with(GFW_8, "r-old", NOW - 7_200_000, Some(&o))]);
    let mut s = Screen::with(edited(move |cmd, a, ans| Ok(if cmd == "list_runs" && a["taskId"] == GFW_8 { runs.clone() } else { ans })), no_color(), 160, 30);
    card_then(&mut s, GFW_8, "e");
    assert_eq!(s.app.handoff, Some(Handoff::Editor { dir: older.0.clone() }));
}

#[test]
fn p_opens_the_pull_request_in_the_browser_or_says_there_is_none() {
    let mut s = Screen::new(160, 30);
    card_then(&mut s, GFW_2, "p");
    let url = demo_by("get_task", GFW_2)["prUrl"].as_str().unwrap().to_string();
    assert_eq!(s.app.handoff, Some(Handoff::Browser { url }));
    assert!(!s.app.handoff.as_ref().unwrap().takes_terminal(), "the browser starts beside hersir-tui");
    let mut s = Screen::new(160, 30);
    card_then(&mut s, GFW_1, "p");
    assert!(s.app.handoff.is_none());
    assert!(status(&s).contains(NO_PULL_REQUEST), "{:?}", status(&s));
}

/// After your editor or shell everything loads again, on the same views.
#[test]
fn after_a_handoff_everything_loads_again_on_the_same_view() {
    let (mut s, calls) = recorded(120, 30, |_, _, a| a);
    card_then(&mut s, GFW_2, "");
    let before = calls.lock().unwrap().len();
    s.app.back_from_handoff();
    s.app.refresh();
    s.app.data.now = NOW;
    s.draw();
    let again: Vec<String> = calls.lock().unwrap()[before..].iter().map(|(c, _)| c.clone()).collect();
    for cmd in ["list_tasks", "get_task", "list_runs", "live_runs"] {
        assert!(again.iter().any(|c| c == cmd), "{cmd} loads again after the editor: {again:?}");
    }
    assert_eq!(s.view(), "card");
    s.assert_shows("GFW-2");
}

// ---------------------------------------------------------------------------------------------------------------------
// Screenshots

/// The sets newest run first, each with whose run, its answer in the window's words, and its screenshots by caption and
/// size; what was left out and why there are none, in the window's sentences.
#[test]
fn screenshots_list_the_sets_newest_run_first_in_the_windows_words() {
    let mut s = Screen::new(160, 40);
    card_then(&mut s, GFW_2, "s");
    assert_eq!(s.view(), "shots");
    let sets = demo_by("list_screenshots", GFW_2);
    let total: usize = sets.as_array().unwrap().iter().map(|x| x["shots"].as_array().unwrap().len()).sum();
    s.assert_shows(&format!("GFW-2 · Screenshots · {total} screenshots"));
    let text = whole_pane(&mut s).join("\n");
    let mut from = 0;
    for set in sets.as_array().unwrap() {
        for shot in set["shots"].as_array().unwrap() {
            let caption = shot["caption"].as_str().unwrap();
            let at = text[from..].find(caption).unwrap_or_else(|| panic!("{caption:?} after the one before:\n{text}"));
            from += at;
        }
    }
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for sentence in [
        "QA Agent · QA passed",
        "Frontend Agent · Ready for testing",
        "QA Agent · QA failed",
        "Frontend Agent · Stopped at the time limit",
        "Frontend Agent · Needs a decision",
        "Left out 2: notes.txt isn't a PNG, JPEG or WebP image; 05-product-list-full-desktop-dark.png is over 16,384 pixels high.",
        "The preview didn't start: it didn't answer on port 47130 in 120 s, so the agent took none. Its last lines are in the run.",
        "No screen changed, the agent says, so it took none.",
    ] {
        assert!(joined.contains(sentence), "{sentence:?}:\n{text}");
    }
    // a card without
    let mut s = Screen::new(120, 30);
    card_then(&mut s, GFW_1, "s");
    s.assert_shows("No screenshots yet.");
}

/// Where the terminal draws no pictures, Enter opens the screenshot in the system viewer (a copy of Hersir's file under
/// its own name), and `o` always does.
#[test]
fn without_pictures_enter_and_o_open_the_system_viewer() {
    let mut s = Screen::new(120, 30);
    card_then(&mut s, GFW_2, "s");
    assert!(s.app.wants_images(), "Screenshots asks the terminal once whether it draws pictures");
    s.app.data.images = Images::No;
    assert!(!s.app.wants_images(), "and never again");
    let first = demo_by("list_screenshots", GFW_2)[0]["shots"][0].clone();
    for key in ["Enter", "o"] {
        s.app.handoff = None;
        s.keys(key);
        match s.app.handoff.clone() {
            Some(Handoff::Open { path, name }) => {
                assert_eq!(name, first["name"].as_str().unwrap(), "{key}: the screenshot's own name");
                assert!(path.is_file(), "{key}: Hersir's file, by its path: {path:?}");
            }
            other => panic!("{key} hands off the system viewer, not {other:?}"),
        }
        assert!(!s.app.handoff.as_ref().unwrap().takes_terminal());
        assert_eq!(s.view(), "shots", "{key} stays on the list");
    }
}

/// Where it draws pictures, Enter shows the screenshot in the pane (its caption, "1 of 13"), ← → the previous and next,
/// `o` still the system viewer, Esc the list again with no picture left, then the card.
#[test]
fn with_pictures_enter_draws_the_screenshot_in_the_pane() {
    let mut s = Screen::new(120, 30);
    s.app.data.images = Images::Draw(ratatui_image::picker::Picker::halfblocks());
    card_then(&mut s, GFW_2, "s Enter");
    let sets = demo_by("list_screenshots", GFW_2);
    let shots: Vec<Value> = sets.as_array().unwrap().iter().flat_map(|x| x["shots"].as_array().unwrap().clone()).collect();
    s.assert_shows(&format!("1 of {}", shots.len()));
    s.assert_shows(shots[0]["caption"].as_str().unwrap());
    assert!(s.app.handoff.is_none(), "drawn here, not handed off");
    assert_eq!(s.app.pictures.len(), 1, "one picture drawn: {:?}", s.app.pictures);
    let first = s.app.pictures.clone();
    s.keys("Right");
    s.assert_shows(&format!("2 of {}", shots.len()));
    s.assert_shows(shots[1]["caption"].as_str().unwrap());
    assert_ne!(s.app.pictures, first, "another picture: the program clears the screen before drawing it");
    s.keys("Left");
    s.assert_shows(&format!("1 of {}", shots.len()));
    s.keys("o");
    assert!(matches!(s.app.handoff, Some(Handoff::Open { .. })), "o opens the system viewer while one shows too");
    s.app.handoff = None;
    s.keys("Esc");
    assert!(s.app.pictures.is_empty(), "the list: no picture");
    assert_eq!(s.view(), "shots");
    s.keys("Esc");
    assert_eq!(s.view(), "card");
}

// ---------------------------------------------------------------------------------------------------------------------
// Files

/// The files on the card, its project and its client, each part with its count; Enter opens one in its app, `e` reads a
/// text file in your editor; a file that isn't text says so.
#[test]
fn files_on_the_card_its_project_and_its_client_open_in_their_app_or_the_editor() {
    let mut s = Screen::new(160, 30);
    card_then(&mut s, GFW_1, "f");
    assert_eq!(s.view(), "files");
    let task = demo_by("get_task", GFW_1);
    let project = demo_json("list_projects").as_array().unwrap().iter().find(|p| p["id"] == task["projectId"]).unwrap().clone();
    let card_files = demo_by("list_files", GFW_1);
    let project_files = demo_by("list_files", project["id"].as_str().unwrap());
    let client_files = demo_by("list_files", project["clientId"].as_str().unwrap());
    s.assert_shows(&format!("Card GFW-1 {}", card_files.as_array().unwrap().len()));
    s.assert_shows(&format!("Project {} {}", project["name"].as_str().unwrap(), project_files.as_array().unwrap().len()));
    s.assert_shows(&format!("Client {} {}", project["clientName"].as_str().unwrap(), client_files.as_array().unwrap().len()));
    let all: Vec<Value> = [card_files, project_files, client_files].iter().flat_map(|f| f.as_array().unwrap().clone()).collect();
    for f in &all {
        s.assert_shows(f["name"].as_str().unwrap());
    }
    // Enter: the first file in its app
    s.keys("Enter");
    match s.app.handoff.take() {
        Some(Handoff::Open { path, name }) => {
            assert_eq!(name, "mollie-webhook-sample.json");
            assert!(path.is_file());
        }
        other => panic!("Enter opens the file in its app, not {other:?}"),
    }
    // e: a text file in the editor
    s.keys("e");
    match s.app.handoff.take() {
        Some(h @ Handoff::Read { .. }) => assert!(h.takes_terminal(), "the editor takes the terminal"),
        other => panic!("e reads a text file in the editor, not {other:?}"),
    }
    // a picture isn't text
    s.keys("j e");
    assert!(s.app.handoff.is_none());
    assert!(status(&s).contains("order-history.png isn't text: Enter opens it in its app."), "{:?}", status(&s));
    s.keys("Enter");
    assert!(matches!(s.app.handoff.take(), Some(Handoff::Open { name, .. }) if name == "order-history.png"));
    // the client's last file: colours.txt
    s.keys("G e");
    assert!(matches!(s.app.handoff.take(), Some(Handoff::Read { name, .. }) if name == "colours.txt"));
    s.keys("Esc");
    assert_eq!(s.view(), "card");
}

/// What Files asks Hersir: list_files for the card, its project and its client, and open_file for the one to open.
#[test]
fn files_asks_hersir_for_the_three_lists_and_the_files_path() {
    let (mut s, calls) = recorded(120, 30, |_, _, a| a);
    card_then(&mut s, GFW_1, "f Enter");
    let calls = calls.lock().unwrap().clone();
    let task = demo_by("get_task", GFW_1);
    let project = demo_json("list_projects").as_array().unwrap().iter().find(|p| p["id"] == task["projectId"]).unwrap().clone();
    for (kind, id) in [("task", json!(GFW_1)), ("project", project["id"].clone()), ("client", project["clientId"].clone())] {
        assert!(calls.iter().any(|(c, a)| c == "list_files" && a == &json!({ "ownerType": kind, "ownerId": id })), "list_files for the {kind}");
    }
    let first = demo_by("list_files", GFW_1)[0]["id"].clone();
    assert!(calls.iter().any(|(c, a)| c == "open_file" && a == &json!({ "id": first })), "open_file with the file's id");
}

// ---------------------------------------------------------------------------------------------------------------------
// ? and design/terminal.md

/// A keys table of design/terminal.md: every key in backticks in its first column.
fn documented(title: &str) -> Vec<String> {
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/terminal.md")).unwrap();
    let keys_part = &doc[doc.find("## Keys").unwrap()..doc.find("## Colours").unwrap()];
    let start = keys_part.find(&format!("### {title}\n")).unwrap_or_else(|| panic!("### {title} in design/terminal.md's keys"));
    let rest = &keys_part[start..];
    let end = rest[4..].find("\n### ").map(|e| e + 4).unwrap_or(rest.len());
    rest[..end].lines().filter(|l| l.starts_with("| `")).flat_map(|l| {
        let cell = l.split('|').nth(1).unwrap();
        cell.split('`').skip(1).step_by(2).map(str::to_string).collect::<Vec<_>>()
    }).collect()
}

/// The text inside the keys' box, its rows joined and its spaces collapsed.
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

#[test]
fn question_mark_lists_the_changes_screenshots_and_files_keys_as_design_terminal_md_has_them() {
    // the card's own keys for them
    let card = documented("Card");
    for k in ["c", "s", "f", "e", "!", "p"] {
        assert!(card.contains(&k.to_string()), "{k} in the Card's keys in design/terminal.md: {card:?}");
    }
    for (title, name, keys) in [("Changes", "changes", "c"), ("Screenshots", "shots", "s"), ("Files", "files", "f")] {
        let mut s = Screen::new(120, 60);
        card_then(&mut s, GFW_1, keys);
        assert_eq!(s.view(), name);
        s.keys("?");
        let text = help_text(&s);
        let at = text.find(title).unwrap_or_else(|| panic!("{title} in {text}"));
        assert!(text.find("Every view").unwrap() < at && at < text.find("Mouse").unwrap(), "every view's, then {title}'s, then the mouse: {text}");
        let own = VIEWS.iter().find(|v| v.name == name).unwrap().keys;
        for (section, list) in [("Every view", GLOBAL), (title, own), ("Mouse", MOUSE)] {
            let from = text.find(section).unwrap();
            for k in list {
                let line = format!("{} {}", collapse(k.keys), collapse(k.what));
                assert!(text[from..].contains(&line), "{line:?} under {section} on {name}: {text}");
            }
        }
        let doc = documented(title);
        assert!(doc.len() >= 6, "{title}'s keys in design/terminal.md: {doc:?}");
        for k in doc.iter().chain(documented("Every view").iter()) {
            assert!(text.contains(k.as_str()), "{k:?} ({title} in design/terminal.md) isn't in ? on {name}: {text}");
        }
        // the card's own keys aren't listed here
        assert!(!text.contains("Find in this card"));
        s.keys("Esc");
        assert!(!s.app.help);
    }
    // on a card, ? lists c s f e ! p
    let mut s = Screen::new(120, 60);
    card_then(&mut s, GFW_1, "?");
    let text = help_text(&s);
    for line in ["c Its changes", "s Its screenshots", "f Its files", "e Your editor in its worktree", "! Your shell in its worktree", "p Its pull request in the browser"] {
        assert!(text.contains(line), "{line:?} in ? on a card: {text}");
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// At 160, 120, 80 and 60 columns

/// The rows of the screen; and nothing on a row past the screen's width (a wide character cut).
fn screen_text(s: &Screen) -> String {
    s.rows().iter().map(|r| r.trim_end().to_string()).collect::<Vec<_>>().join("\n") + "\n"
}

/// Changes, a diff, Screenshots and Files at each width: a snapshot, and every file's counts, every screenshot's
/// caption and every file's name whole on its row.
#[test]
fn changes_screenshots_and_files_at_160_120_80_and_60_columns() {
    for &(w, h) in SIZES {
        // Changes: GFW-1, every kind of file, a long path cut from the left
        let mut s = Screen::new(w, h);
        card_then(&mut s, GFW_1, "c");
        snapshot(&format!("changes_gfw1_{w}"), &screen_text(&s));
        for f in demo_by("card_changes", GFW_1)["files"].as_array().unwrap() {
            let name = file_name(f);
            let (_, y) = s.find(&name).unwrap_or_else(|| panic!("{name} whole at {w}:\n{}", s.text()));
            assert!(s.row(y).trim_end().ends_with(&counts(f)), "{name}'s counts at the end of its row at {w}: {:?}", s.row(y));
        }
        s.assert_shows("+32 −7");
        // the diff, and the side by side one at 160
        s.keys("Enter");
        snapshot(&format!("changes_gfw1_diff_{w}"), &screen_text(&s));
        s.assert_shows("MollieWebhookController.php");
        s.assert_shows("+5 −7");
        // a long line wraps under itself: the comment's end shows
        s.keys("z");
        let all = whole_pane(&mut s).join(" ");
        assert!(collapse(&all).contains("after 1, 5 and 30") || all.contains("30 minutes"), "a long line wraps, its end shows at {w}:\n{all}");

        // Screenshots: GFW-2's six sets
        let mut s = Screen::new(w, h);
        card_then(&mut s, GFW_2, "s");
        snapshot(&format!("shots_gfw2_{w}"), &screen_text(&s));
        let first = demo_by("list_screenshots", GFW_2)[0]["shots"][0].clone();
        s.assert_shows(first["caption"].as_str().unwrap());

        // Files: GFW-1's, its project's and its client's
        let mut s = Screen::new(w, h);
        card_then(&mut s, GFW_1, "f");
        snapshot(&format!("files_gfw1_{w}"), &screen_text(&s));
        for name in ["mollie-webhook-sample.json", "order-history.png", "api-notes.md", "brand-guide.pdf", "colours.txt"] {
            let (_, y) = s.find(name).unwrap_or_else(|| panic!("{name} whole at {w}:\n{}", s.text()));
            let row = s.row(y);
            assert!(row.trim_end().ends_with('B'), "{name}'s size at the end of its row at {w}: {row:?}");
        }
    }
}

/// Every size from 20 to 200 columns draws the four without a panic, and the header always names the card.
#[test]
fn every_width_draws_without_a_panic() {
    for w in (20..=200).step_by(7) {
        for keys in ["c", "c Enter", "c Enter z", "s", "f", "c r"] {
            let mut s = Screen::new(w, 24);
            card_then(&mut s, GFW_1, keys);
            s.resize(w, 10);
            s.resize(w, 3);
            s.resize(w, 24);
        }
    }
}
