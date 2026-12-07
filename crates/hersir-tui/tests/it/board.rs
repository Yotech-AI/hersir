//! The board: every column in board order, each card's id, title, priority and who has it with the working and needs-you
//! marks, scrolling sideways, `/`, the team switcher and the project filter, Enter and Esc.
use crate::layout::card_at;
use crate::support::{NOW, Screen, demo_json, edited, no_color};
use hersir_tui::demo::DemoSource;
use ratatui::crossterm::event::{KeyModifiers, MouseEventKind};
use ratatui::style::Modifier;
use serde_json::Value;

const MY_TEAM: &[&str] = &["Backlog", "To do", "In progress", "Testing", "Review", "Deploy", "Done"];

/// The team's columns, in board order, from the demo file (by sortKey).
fn team_states(team: &str) -> Vec<(String, String)> {
    let teams = demo_json("get_team");
    let t = &teams["$answers"][team];
    let mut states: Vec<&Value> = t["states"].as_array().unwrap().iter().collect();
    states.sort_by_key(|s| s["sortKey"].as_str().unwrap().to_string());
    states.iter().map(|s| (s["id"].as_str().unwrap().to_string(), s["name"].as_str().unwrap().to_string())).collect()
}

/// The column names as the header row shows them, left to right.
fn column_names(s: &Screen) -> Vec<String> {
    let area = s.app.areas[1];
    let head = s.row(area.y + 1);
    let names = ["Backlog", "To do", "In progress", "Testing", "Review", "Deploy", "Done"];
    let mut found: Vec<(usize, String)> = names.iter().filter_map(|n| head.find(&format!("{n} ")).map(|x| (x, n.to_string()))).collect();
    found.sort();
    found.into_iter().map(|(_, n)| n).collect()
}

#[test]
fn every_column_shows_in_board_order() {
    // wide enough for all seven
    let s = Screen::new(1200, 30);
    assert_eq!(column_names(&s), MY_TEAM);
    assert_eq!(team_states("01a1b19a-2be3-7530-93d0-5b3d0bcc2dde").iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>(), MY_TEAM);
    s.assert_hides("of 7");
    // the counts: 3 in Backlog, 5 in To do…
    for (name, n) in [("Backlog", 3), ("To do", 5), ("In progress", 3), ("Testing", 1), ("Review", 2), ("Deploy", 1), ("Done", 1)] {
        s.assert_shows(&format!("{name} {n}"));
    }
}

/// The board orders the columns itself (by sortKey), whatever order the answer has them in.
#[test]
fn columns_keep_board_order_when_the_answer_has_them_shuffled() {
    let source = edited(|cmd, _, mut answer| {
        if cmd == "get_team" {
            answer["states"].as_array_mut().unwrap().reverse();
            answer["states"].as_array_mut().unwrap().swap(1, 4);
        }
        Ok(answer)
    });
    let s = Screen::with(source, no_color(), 1200, 30);
    assert_eq!(column_names(&s), MY_TEAM);
}

/// Each card: its id and title on the first line after its mark (● an agent works on it, ◆ it needs you), its priority
/// and who has it on the second, in its own column.
#[test]
fn each_card_shows_its_id_title_priority_assignee_and_marks() {
    let s = Screen::new(1200, 40);
    // the marks, from the demo data: live runs on GFW-1, KADE-6 and KADE-2; a hold on GFW-5, KADE-5 and GFW-6; Review or Deploy on you
    // (Jeffrey) for GFW-2, KADE-3 and GFW-8
    let working = ["GFW-1", "KADE-6", "KADE-2"];
    let needs = ["GFW-5", "KADE-5", "GFW-6", "GFW-2", "KADE-3", "GFW-8"];
    let states = team_states("01a1b19a-2be3-7530-93d0-5b3d0bcc2dde");
    let priority = |p: i64| match p {
        1 => Some("Urgent"),
        2 => Some("High"),
        3 => Some("Medium"),
        4 => Some("Low"),
        _ => None,
    };
    let tasks = demo_json("list_tasks");
    let mut checked = 0;
    for t in tasks.as_array().unwrap() {
        let id = t["identifier"].as_str().unwrap();
        let Some(col) = states.iter().position(|(sid, _)| sid == t["stateId"].as_str().unwrap()) else { continue };
        let title = t["title"].as_str().unwrap();
        let (x, y) = card_at(&s, id).unwrap_or_else(|| panic!("{id} isn't on the board:\n{}", s.text()));
        let row = s.row(y);
        assert!(row[row.char_indices().nth(x as usize).unwrap().0..].starts_with(&format!("{id} {title}")), "{id}'s first line: {row:?}");
        let mark: String = row.chars().skip(x as usize - 2).take(2).collect();
        let want = if working.contains(&id) { "● " } else if needs.contains(&id) { "◆ " } else { "  " };
        assert_eq!(mark, want, "{id}'s mark");
        // under its column's name
        let (cx, _) = s.find(&format!("{} ", states[col].1)).unwrap();
        let next = states.get(col + 1).map(|(_, n)| s.find(&format!("{n} ")).unwrap().0).unwrap_or(s.width());
        assert!(x > cx && x < next, "{id} sits in {}", states[col].1);
        // the second line: on hold, priority, who has it
        let second: String = s.row(y + 1).chars().skip(x as usize - 2).take((next - x) as usize).collect();
        let mut parts = Vec::new();
        if !t["hold"].is_null() {
            parts.push("On hold".to_string());
        }
        if let Some(p) = priority(t["priority"].as_i64().unwrap()) {
            parts.push(p.to_string());
        }
        if let Some(a) = t["assigneeName"].as_str() {
            parts.push(a.to_string());
        }
        if !parts.is_empty() {
            assert!(second.trim_start().starts_with(&parts.join(" · ")), "{id}'s second line {second:?}, want {parts:?}");
        }
        checked += 1;
    }
    assert_eq!(checked, 16, "every card of My team");
    // Mobile's cards aren't on My team's board
    assert!(card_at(&s, "KDA-1").is_none());
}

/// A card that needs you because of its hold loses ◆ when the Chief has its question; one in Review on someone else has
/// no ◆.
#[test]
fn needs_you_follows_the_hold_and_the_assignee() {
    let source = edited(|cmd, _, mut answer| {
        if cmd == "list_tasks" {
            for t in answer.as_array_mut().unwrap() {
                match t["identifier"].as_str().unwrap() {
                    "GFW-5" => t["withLead"] = Value::Bool(true),
                    "GFW-2" => t["assigneeId"] = Value::from("someone-else"),
                    _ => {}
                }
            }
        }
        Ok(answer)
    });
    let s = Screen::with(source, no_color(), 1200, 40);
    let mark = |id: &str| {
        let (x, y) = card_at(&s, id).unwrap();
        s.row(y).chars().skip(x as usize - 2).take(1).collect::<String>()
    };
    assert_eq!(mark("GFW-5"), " ");
    assert_eq!(mark("GFW-2"), " ");
    assert_eq!(mark("KADE-3"), "◆");
    s.assert_shows("With the Chief");
    // GFW-2 and GFW-5 no longer: KADE-3, KADE-5 and GFW-6 (on hold, GA-410), GFW-8, and the demo's two chats that wait
    assert!(s.row(s.height() - 1).contains("◆ 6 need you"), "{}", s.row(s.height() - 1));
}

/// When not every column fits, ← → h l and the wheel scroll sideways, and the header says which show.
#[test]
fn the_board_scrolls_sideways() {
    let mut s = Screen::new(80, 24);
    s.assert_shows("← 1–3 of 7 →");
    assert_eq!(column_names(&s), ["Backlog", "To do", "In progress"]);
    s.keys("l l l");
    s.assert_shows("← 2–4 of 7 →");
    assert_eq!(column_names(&s), ["To do", "In progress", "Testing"]);
    s.keys("Right Right Right Right Right");
    s.assert_shows("← 5–7 of 7 →");
    assert_eq!(column_names(&s), ["Review", "Deploy", "Done"]);
    s.keys("l");
    s.assert_shows("← 5–7 of 7 →");
    s.keys("h h h h Left");
    assert_eq!(column_names(&s), ["To do", "In progress", "Testing"]);
    s.keys("h");
    s.assert_shows("← 1–3 of 7 →");

    // Shift+wheel and a sideways wheel scroll the columns, the header's arrows too
    let (x, y) = s.find("To do").unwrap();
    s.mouse(MouseEventKind::ScrollDown, x, y + 3, KeyModifiers::SHIFT);
    s.assert_shows("← 2–4 of 7 →");
    s.mouse(MouseEventKind::ScrollRight, x, y + 3, KeyModifiers::NONE);
    s.assert_shows("← 3–5 of 7 →");
    s.mouse(MouseEventKind::ScrollLeft, x, y + 3, KeyModifiers::NONE);
    s.assert_shows("← 2–4 of 7 →");
    s.mouse(MouseEventKind::ScrollUp, x, y + 3, KeyModifiers::SHIFT);
    s.assert_shows("← 1–3 of 7 →");
    let (ax, ay) = s.find("→").unwrap();
    s.click(ax, ay);
    s.assert_shows("← 2–4 of 7 →");
    let (ax, ay) = s.find("←").unwrap();
    s.click(ax, ay);
    s.assert_shows("← 1–3 of 7 →");

    // at 60, two columns show
    let s = Screen::new(60, 24);
    s.assert_shows("← 1–2 of 7 →");
}

/// ↑ ↓ j k, PgUp PgDn, g G, Home End move in a column; a column scrolls to keep the selected card in view.
#[test]
fn moving_in_a_column_and_scrolling_it() {
    // short: To do's 5 two-line cards don't fit
    let mut s = Screen::new(80, 12);
    s.keys("l");
    let selected = |s: &Screen| -> String {
        let a = s.app.areas[1];
        let rows = s.rows();
        for y in a.y..a.y + a.height {
            for x in a.x..a.x + a.width {
                if s.cell(x, y).modifier.contains(Modifier::REVERSED) && s.cell(x, y).symbol() != " " {
                    let row = &rows[y as usize];
                    let id: String = row.chars().skip(x as usize).collect::<String>();
                    return id.split_whitespace().find(|w| w.contains('-')).unwrap_or("").to_string();
                }
            }
        }
        String::new()
    };
    assert_eq!(selected(&s), "GFW-3");
    s.keys("j");
    assert_eq!(selected(&s), "GFW-5");
    s.keys("Down Down");
    assert_eq!(selected(&s), "GFW-7");
    s.assert_shows("↑ ");
    s.keys("k Up");
    assert_eq!(selected(&s), "GFW-5");
    s.keys("G");
    assert_eq!(selected(&s), "KADE-8");
    s.assert_shows("↑ ");
    s.assert_hides("↓ ");
    s.keys("g");
    assert_eq!(selected(&s), "GFW-3");
    s.assert_shows("↓ ");
    s.keys("End");
    assert_eq!(selected(&s), "KADE-8");
    s.keys("Home");
    assert_eq!(selected(&s), "GFW-3");
    s.keys("PgDn");
    assert_ne!(selected(&s), "GFW-3");
    s.keys("PgDn PgDn PgDn");
    assert_eq!(selected(&s), "KADE-8");
    s.keys("PgUp PgUp PgUp PgUp");
    assert_eq!(selected(&s), "GFW-3");
    // the wheel scrolls the column under the pointer without moving the selection
    let (x, y) = s.find("GFW-3").unwrap();
    s.mouse(MouseEventKind::ScrollDown, x, y, KeyModifiers::NONE);
    s.assert_shows("↑ 1 more");
    s.mouse(MouseEventKind::ScrollUp, x, y, KeyModifiers::NONE);
    s.assert_hides("↑ 1 more");
    // each column keeps its own selected card
    s.keys("j h l");
    assert_eq!(selected(&s), "GFW-5");
}

/// `/` narrows the board to the cards whose title (or id) holds the words, as you type; Enter keeps it, Esc clears it.
/// While it takes text, q and ? are letters.
#[test]
fn search_narrows_the_board() {
    let mut s = Screen::new(1200, 30);
    s.keys("/").typed("mollie");
    s.assert_shows("· /mollie");
    for (name, n) in [("Backlog", 0), ("To do", 0), ("In progress", 1), ("Deploy", 1), ("Review", 0)] {
        s.assert_shows(&format!("{name} {n}"));
    }
    assert!(card_at(&s, "GFW-1").is_some() && card_at(&s, "GFW-8").is_some());
    assert!(card_at(&s, "GFW-3").is_none());
    // the cursor is in the header while typing
    assert!(s.app.view().typing());
    s.keys("Enter");
    assert!(!s.app.view().typing());
    s.assert_shows("· /mollie");
    s.assert_shows("To do 0");
    // Esc on the board clears it
    s.keys("Esc");
    s.assert_hides("/mollie");
    s.assert_shows("To do 5");

    // by id, any case; Backspace; Esc while typing clears
    s.keys("/").typed("kade-2");
    assert!(card_at(&s, "KADE-2").is_some());
    s.assert_shows("Testing 1");
    s.assert_shows("Backlog 0");
    s.keys("Backspace");
    s.assert_shows("· /kade-");
    s.keys("Esc");
    s.assert_shows("Backlog 3");
    assert!(!s.app.view().typing());

    // q and ? are letters while it takes text
    s.keys("/").typed("q?");
    assert!(!s.app.quit);
    assert!(!s.app.help);
    s.assert_shows("· /q?");
    s.assert_shows("No cards");
    s.keys("Esc");
}

/// `t` switches the team (with more than one): the board shows that team's columns and cards.
#[test]
fn the_team_switcher_narrows_the_board() {
    let mut s = Screen::new(120, 30);
    s.keys("t");
    s.assert_shows(" Team ");
    s.assert_shows("My team");
    s.assert_shows("Mobile");
    s.keys("j Enter");
    s.assert_shows("Mobile · All projects");
    s.assert_hides(" Team ");
    s.assert_shows("of 6");
    assert!(card_at(&s, "KDA-1").is_some(), "{}", s.text());
    assert!(card_at(&s, "GFW-3").is_none());
    s.keys("l l l l l");
    s.assert_hides("Deploy");

    // Esc closes it without a change; a click picks
    s.keys("t Esc");
    s.assert_shows("Mobile · All projects");
    s.keys("t");
    s.click_on("My team");
    s.assert_shows("My team · All projects");
    s.assert_shows("of 7");

    // with one team, t does nothing
    let one = edited(|cmd, _, mut answer| {
        if cmd == "list_teams" {
            answer.as_array_mut().unwrap().truncate(1);
        }
        Ok(answer)
    });
    let mut s = Screen::with(one, no_color(), 120, 30);
    let before = s.text();
    s.keys("t");
    assert_eq!(s.text(), before);
}

/// `p` shows one project's cards; Esc clears the search, then the project.
#[test]
fn the_project_filter_narrows_the_board() {
    let mut s = Screen::new(1200, 30);
    s.keys("p");
    s.assert_shows(" Project ");
    s.assert_shows("All projects");
    let projects = demo_json("list_projects");
    let gfw = projects.as_array().unwrap().iter().find(|p| p["key"] == "GFW").unwrap();
    let name = gfw["name"].as_str().unwrap();
    s.assert_shows(&format!("GFW {name}"));
    s.click_on(&format!("GFW {name}"));
    s.assert_shows(&format!("My team · {name}"));
    for (col, n) in [("Backlog", 1), ("To do", 4), ("In progress", 1), ("Testing", 0), ("Review", 1), ("Deploy", 1), ("Done", 1)] {
        s.assert_shows(&format!("{col} {n}"));
    }
    assert!(card_at(&s, "KADE-1").is_none());
    // a search on top of it, then Esc twice: the search goes first, then the project
    s.keys("/").typed("checkout").keys("Enter");
    s.assert_shows("To do 2");
    s.keys("Esc");
    s.assert_shows(&format!("My team · {name}"));
    s.assert_shows("To do 4");
    s.keys("Esc");
    s.assert_shows("My team · All projects");
    s.assert_shows("To do 5");
    // the picker by keys
    s.keys("p j Enter");
    s.assert_hides("My team · All projects");
    s.keys("p g Enter");
    s.assert_shows("My team · All projects");
}

/// Enter on a card opens it; Esc goes back to the board on the same card. A click selects, a click on the selected
/// card opens it.
#[test]
fn enter_opens_the_card_and_esc_comes_back_to_it() {
    let mut s = Screen::new(80, 24);
    s.keys("l j");
    let board = s.text();
    s.keys("Enter");
    assert_eq!(s.view(), "card");
    s.assert_shows("GFW-5 · Groene Fiets webshop");
    s.keys("j j");
    s.keys("Esc");
    assert_eq!(s.view(), "board");
    assert_eq!(s.text(), board, "back on the board as it was, on the same card");
    s.keys("Enter");
    s.assert_shows("GFW-5 · Groene Fiets webshop");
    s.keys("Esc");

    // the mouse: a click selects KADE-1, a second click opens it
    s.click_on("KADE-1");
    assert_eq!(s.view(), "board");
    s.click_on("KADE-1");
    assert_eq!(s.view(), "card");
    s.assert_shows("KADE-1 · ");
    s.keys("Esc");
    // a click on a column's name selects that column
    s.click_on("Backlog");
    s.keys("Enter");
    s.assert_shows("KADE-4 · ");
}

/// A Source that can't answer: the board says so instead of panicking.
#[test]
fn a_board_that_cannot_load_says_so() {
    let source = edited(|cmd, _, answer| if cmd == "get_team" { Err(crate::support::fail("Hersir isn't running")) } else { Ok(answer) });
    let mut s = Screen::with(source, no_color(), 80, 24);
    s.assert_shows("Couldn't load the board: Hersir isn't running");
    s.keys("j l Enter t p / x Esc Esc");
    assert_eq!(s.view(), "board");

    let source = edited(|cmd, _, answer| if cmd == "live_runs" { Err(crate::support::fail("No live runs")) } else { Ok(answer) });
    let s = Screen::with(source, no_color(), 80, 24);
    s.assert_shows("No live runs");
    s.assert_shows("Backlog 3");

    // DemoSource is a Source like any other: the views take it boxed as dyn Source
    let _: Box<dyn hersir_tui::source::Source> = Box::new(DemoSource::at(NOW));
}
