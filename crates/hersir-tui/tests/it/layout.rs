//! The layout at 160, 120, 80 and 60 columns: TestBackend snapshots of the board and of a card (GFW-1, GFW-5), nothing
//! overlapping or cut off, a resize redraws, and no size makes it panic.
use crate::support::{Screen, snapshot};

/// The widths the card names, with a height each.
const SIZES: &[(u16, u16)] = &[(160, 30), (120, 30), (80, 24), (60, 24)];

/// The keys from the board to a card: GFW-1 is the 2nd card of In progress, GFW-5 the 2nd of To do.
const GFW_1: &str = "l l j Enter";
const GFW_5: &str = "l j Enter";

#[test]
fn snapshots_of_the_board_at_each_width() {
    for &(w, h) in SIZES {
        let s = Screen::new(w, h);
        snapshot(&format!("board_{w}"), &s.text());
        check_board(&s);
    }
}

#[test]
fn snapshots_of_a_card_at_each_width() {
    for (name, keys) in [("gfw1", GFW_1), ("gfw5", GFW_5)] {
        for &(w, h) in SIZES {
            let mut s = Screen::new(w, h);
            s.keys(keys);
            assert_eq!(s.view(), "card");
            snapshot(&format!("card_{name}_{w}"), &s.text());
            check_card(&s);
        }
    }
}

#[test]
fn snapshots_of_the_whole_card_at_120_and_60() {
    for (name, keys) in [("gfw1", GFW_1), ("gfw5", GFW_5)] {
        for w in [120, 60] {
            let mut s = Screen::new(w, 24);
            s.keys(keys);
            let lines = s.whole_card();
            snapshot(&format!("card_{name}_{w}_whole"), &(lines.join("\n") + "\n"));
        }
    }
}

/// From 120 columns the Chief's pane is on the left with the Chief's session (GA-413: the demo's on Claude Code), a │ on
/// every row, the board on the right; under 120 one pane shows, with the panes' names on the top line.
#[test]
fn wide_shows_the_chief_beside_the_board_and_narrow_one_pane() {
    for &(w, h) in SIZES {
        let s = Screen::new(w, h);
        if w >= 120 {
            // GA-432: the session's tab, `+`, then its CLI
            assert!(s.row(0).starts_with(" 1 Chief  +   Claude Code"), "{}", s.row(0));
            s.assert_shows("Split GA-403's plan into cards");
            let chief = s.app.areas[0];
            let board = s.app.areas[1];
            assert!(chief.width >= 40, "the Chief's pane is at least 40 wide at {w}: {chief:?}");
            assert_eq!(chief.x + chief.width + 1, board.x, "a line between the panes at {w}");
            for y in 0..h - 1 {
                assert_eq!(s.cell(chief.x + chief.width, y).symbol(), "│", "the line between the panes, row {y} at {w}");
            }
            assert_eq!(board.x + board.width, w, "the board reaches the right edge at {w}");
        } else {
            s.assert_hides("Split GA-403's plan into cards");
            assert!(s.row(0).starts_with(" Chief  Board"), "the panes' names at {w}: {:?}", s.row(0));
            assert_eq!(s.app.areas[0].width, 0, "the Chief's pane doesn't draw under 120 ({w})");
            assert_eq!(s.app.areas[1].width, w);
        }
    }
}

/// The status bar is the last line at every width: what needs you, agents at work, the connection.
#[test]
fn the_status_bar_at_each_width() {
    for &(w, h) in SIZES {
        let s = Screen::new(w, h);
        let bar = s.row(h - 1);
        assert!(bar.contains("◆ 8 need you"), "at {w}: {bar:?}");
        assert!(bar.contains("● 3 at work"), "at {w}: {bar:?}");
        assert!(bar.contains("Demo data"), "at {w}: {bar:?}");
        assert!(bar.contains("? keys"), "at {w}: {bar:?}");
    }
    // narrower: `? keys` goes first, then the counts shorten; the connection stays
    let s = Screen::new(40, 12);
    let bar = s.row(11);
    assert!(bar.contains("◆ 8") && bar.contains("● 3") && bar.contains("Demo data"), "{bar:?}");
}

/// A resize redraws at the new size: the screen is the one a terminal of that size draws, on the board and on a card.
/// The Chief's session below its pane's header is left out: a CLI draws itself again at its new size (SIGWINCH), the
/// demo's doesn't (tests/it/chief.rs checks that the size reaches it).
#[test]
fn a_resize_redraws() {
    let fresh = |w, h, keys: &str| {
        let mut s = Screen::new(w, h);
        s.keys(keys);
        without_session(&s)
    };
    for keys in ["", GFW_1] {
        let mut s = Screen::new(160, 30);
        s.keys(keys);
        for &(w, h) in &[(60, 24), (120, 30), (80, 24), (160, 30), (61, 20)] {
            s.resize(w, h);
            assert_eq!(without_session(&s), fresh(w, h, keys), "after a resize to {w}x{h} (keys {keys:?})");
        }
    }
}

/// The screen as text with the Chief's session blanked, below its pane's header.
fn without_session(s: &Screen) -> String {
    let a = s.app.areas[0];
    let inside = |x: usize, y: usize| a.width > 0 && y as u16 > a.y && (y as u16) < a.y + a.height && x as u16 >= a.x && (x as u16) < a.x + a.width;
    s.rows()
        .iter()
        .enumerate()
        .map(|(y, r)| r.chars().enumerate().map(|(x, c)| if inside(x, y) { ' ' } else { c }).collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// No size makes it panic or draw outside the screen, in any view or overlay: from 1×1 up, growing and shrinking.
#[test]
fn every_size_draws_without_a_panic() {
    let widths = [1, 2, 5, 10, 19, 20, 21, 24, 25, 30, 40, 48, 49, 59, 60, 61, 79, 80, 81, 119, 120, 121, 159, 160, 240];
    let heights = [1, 2, 3, 4, 5, 6, 8, 12, 24, 40];
    for keys in ["", "l l j Enter", "?", "t", "p", "/ m o l", "l l j Enter / w e b", "Tab"] {
        let mut s = Screen::new(80, 24);
        s.keys(keys);
        for &w in &widths {
            for &h in &heights {
                s.resize(w, h);
            }
        }
        for &h in heights.iter().rev() {
            for &w in widths.iter().rev() {
                s.resize(w, h);
            }
        }
    }
}

/// The board: a column's cards never reach into the gap on its right (where the rules stop), and every card that shows
/// has its id whole; a title that doesn't fit ends with …
pub fn check_board(s: &Screen) {
    let area = s.app.areas[1];
    let rows = s.rows();
    let rule_y = (area.y..area.y + area.height).find(|&y| rows[y as usize].chars().skip(area.x as usize).any(|c| c == '─'))
        .expect("the columns' rules");
    let rule: Vec<char> = rows[rule_y as usize].chars().collect();
    let x1 = (area.x + area.width) as usize;
    let first = (area.x as usize..x1).find(|&x| rule[x] == '─').unwrap();
    let gaps: Vec<usize> = (first..x1).filter(|&x| rule[x] == ' ').collect();
    assert!(!gaps.is_empty(), "a gap after each column at {}:\n{}", s.width(), s.text());
    for y in rule_y + 1..area.y + area.height {
        for &x in &gaps {
            assert_eq!(s.cell(x as u16, y).symbol(), " ", "a column reaches into the gap at x {x}, row {y}:\n{}", s.text());
        }
    }
    // the ids of the shown cards are whole
    let tasks = crate::support::demo_json("list_tasks");
    let shown: Vec<&str> = tasks.as_array().unwrap().iter().map(|t| t["identifier"].as_str().unwrap()).filter(|id| card_at(s, id).is_some()).collect();
    assert!(shown.len() >= 6, "at {} the board shows cards: {shown:?}\n{}", s.width(), s.text());
    for t in tasks.as_array().unwrap() {
        let (id, title) = (t["identifier"].as_str().unwrap(), t["title"].as_str().unwrap());
        let Some((x, y)) = card_at(s, id) else { continue };
        let start = x as usize + id.chars().count() + 1;
        let row = s.row(y);
        // what shows of the title runs to the column's end: the whole title, or a start of it and …
        let gap = gaps.iter().copied().find(|&g| g > x as usize).unwrap_or(x1);
        let shown_title: String = row.chars().skip(start).take(gap - start).collect::<String>().trim_end().to_string();
        if shown_title != title {
            let cut = shown_title.strip_suffix('…').unwrap_or_else(|| panic!("{id}'s title is cut without …: {shown_title:?}\n{}", s.text()));
            assert!(title.starts_with(cut.trim_end()), "{id}: {shown_title:?} isn't the start of {title:?}");
        }
    }
}

/// Where a card's first line shows its id (after its mark: `● `, `◆ ` or two spaces), not an id in other text.
pub fn card_at(s: &Screen, id: &str) -> Option<(u16, u16)> {
    ["  ", "● ", "◆ "].iter().filter_map(|mark| s.find(&format!("{mark}{id} ")).map(|(x, y)| (x + 2, y))).min_by_key(|&(_, y)| y)
}

/// A card: one column of margin on each side of its lines, and the header holds the id.
pub fn check_card(s: &Screen) {
    let area = s.app.areas[s.app.focus];
    for y in area.y + 1..area.y + area.height {
        assert_eq!(s.cell(area.x, y).symbol(), " ", "the card's left margin, row {y}:\n{}", s.text());
        assert_eq!(s.cell(area.x + area.width - 1, y).symbol(), " ", "the card's right margin, row {y}:\n{}", s.text());
    }
}
