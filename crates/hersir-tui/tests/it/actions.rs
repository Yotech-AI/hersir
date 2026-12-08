//! A card's actions (GA-412): a new card with every field (`n`, `>card add`: one question at a time, each with its
//! default, then a summary; Esc makes nothing), the title, description and acceptance criteria, the column and the place in
//! it, the assignee, labels, priority, builds on and testing, a comment, archive and restore (and every card in Done, after
//! a question with how many), Run, Stop and Continue, Clear hold and OK, the actions menu (`a`), and the `>card <action>`
//! commands. Every write is the window's own command with the window's arguments; a refusal shows Hersir's sentence and
//! changes nothing. The questions, the menu and the confirmation are snapshot at 160, 120, 80 and 60 columns.
use crate::inbox::{Recorded, recorded_with};
use crate::runs::open;
use crate::support::{Screen, demo_json, snapshot};
use hersir_tui::views::Route;
use serde_json::{Value, json};

const SIZES: &[(u16, u16)] = &[(160, 30), (120, 30), (80, 24), (60, 24)];

const GFW: &str = "01a1b19a-2be6-769c-9af1-f72fdafe3dae";
const BACKLOG: &str = "01a1b19a-2be3-7530-93d0-5b4037dcc25e";
const TODO: &str = "01a1b19a-2be3-7530-93d0-5b410ae53c17";
const REVIEW: &str = "01a1b19a-2be3-7530-93d0-5b44253d28dd";
const FRONTEND_LABEL: &str = "01a1b19a-2be3-7530-93d0-5b4e9cd9a20c";
const BUG_LABEL: &str = "01a1b19a-2be3-7530-93d0-5b54814626a7";
const FRONTEND: &str = "01a1b19a-2fdb-7054-a275-adacd0076364";
const BACKEND: &str = "01a1b19a-2fdc-720e-b0ee-f42375b36a34";
const QA: &str = "01a1b19a-2fde-77bf-b80e-d5dcbcbc10b7";
const TEAM: &str = "01a1b19a-2be3-7530-93d0-5b3d0bcc2dde";
const GFW_1: &str = "01a1b19a-2beb-73fc-aa11-bdbd64248494";
const GFW_3: &str = "01a1b19a-2bed-77e0-bd65-5d1f4ca1b657";
const GFW_4: &str = "01a1b19a-2bee-725e-bda8-a89f0cda6d78";
const GFW_5: &str = "01a1b19a-30a5-70d2-9b85-a85e16750360";
const GFW_6: &str = "demo-task-gfw-6";
const GFW_7: &str = "demo-task-gfw-7";

/// Every write a card's action may make.
const WRITES: &[&str] = &[
    "create_task", "update_task", "move_task", "set_task_labels", "add_builds_on", "remove_builds_on", "add_comment", "archive_task",
    "archive_tasks", "restore_task", "start_run", "stop_run", "continue_run",
];

fn writes(rec: &Recorded) -> Vec<(String, Value)> {
    rec.calls.lock().unwrap().iter().filter(|(c, _)| WRITES.contains(&c.as_str())).cloned().collect()
}

/// Every write answers as Hersir does when it takes it (an id for those that make one).
fn takes_writes(rec: &Recorded) {
    for w in WRITES {
        rec.answer(w, Value::Null);
    }
    rec.answer("create_task", json!(GFW_3));
    rec.answer("archive_tasks", json!({ "done": [GFW_4], "skipped": [] }));
    rec.answer("start_run", json!("new-run"));
    rec.answer("continue_run", json!("new-run"));
    rec.answer("add_comment", json!("new-comment"));
}

/// hersir-tui on the demo data, every call recorded, Hersir taking every write.
fn screen(w: u16, h: u16) -> (Screen, Recorded) {
    recorded_with(w, h, takes_writes)
}

fn card(s: &mut Screen, id: &str) {
    open(s, Route::item("card", id));
    assert_eq!(s.view(), "card");
}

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

fn bottom(s: &Screen) -> String {
    s.row(s.height() - 1).trim_end().to_string()
}

fn task(id: &str) -> Value {
    demo_json("get_task")["$answers"][id].clone()
}

/// The editor asked for: its text; it closes having saved `saved`.
fn editor(s: &mut Screen, saved: &str) -> String {
    let (pane, text) = s.app.edit.take().unwrap_or_else(|| panic!("the editor is asked for:\n{}", s.text()));
    s.app.edited(pane, Ok(saved.to_string()));
    s.draw();
    text
}

// ---- a new card ----

/// `n` on the board: the project (the board's team's first), the title (needed), the column (the team's first), the
/// assignee, labels, priority, testing (On), the description and the acceptance criteria; then the summary, and Enter
/// makes the card with every field, as the window's createTask, and opens it.
#[test]
fn n_asks_each_question_with_its_default_and_enter_on_the_summary_makes_the_card_with_every_field() {
    let (mut s, rec) = screen(120, 30);
    assert_eq!(s.view(), "board");
    s.keys("n");
    assert!(s.app.form.is_some(), "n opens the questions:\n{}", s.text());
    s.assert_shows("New card 1 of 9 · Project");
    s.assert_shows("GFW  Groene Fiets webshop");
    s.keys("Enter");
    // the title is needed
    s.assert_shows("New card 2 of 9");
    s.keys("Enter");
    s.assert_shows("Give the card a title.");
    s.typed("Wishlist: share a list").keys("Enter");
    // the column: the team's first
    s.assert_shows("New card 3 of 9 · Column");
    s.keys("Enter");
    // nobody on Backlog's agents: Nobody
    s.assert_shows("New card 4 of 9 · Assignee");
    s.keys("Enter");
    // labels: Enter takes one and the list stays; its first row moves on
    s.assert_shows("New card 5 of 9 · Labels");
    s.typed("front");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.assert_shows("✓ frontend");
    s.assert_shows("Done: frontend");
    s.keys("Home Enter");
    s.assert_shows("New card 6 of 9 · Priority");
    s.typed("High");
    settle(&mut s);
    s.keys("Enter");
    s.assert_shows("New card 7 of 9 · Testing");
    s.keys("Enter");
    s.assert_shows("New card 8 of 9");
    s.assert_shows("Enter skips it");
    s.keys("Enter");
    s.assert_shows("New card 9 of 9");
    s.keys("e");
    assert_eq!(editor(&mut s, "- [ ] A list can be shared by link\n- [ ] The link opens it read-only\n"), "");
    s.keys("Enter");
    // the summary
    let summary = s.text();
    for row in [
        "Make the card",
        "Project       GFW  Groene Fiets webshop",
        "Title         Wishlist: share a list",
        "Column        Backlog",
        "Assignee      Nobody",
        "Labels        frontend",
        "Priority      High",
        "Testing       On",
        "Description   None",
        "Acceptance    - [ ] A list can be shared by link (2 lines)",
    ] {
        assert!(summary.contains(row), "{row:?} in the summary:\n{summary}");
    }
    assert!(writes(&rec).is_empty(), "nothing is made before Enter on the summary");
    s.keys("Enter");
    let made = rec.of("create_task");
    assert_eq!(made.len(), 1, "Enter makes one card");
    assert_eq!(
        made[0]["input"],
        json!({
            "projectId": GFW, "title": "Wishlist: share a list", "stateId": BACKLOG, "assigneeId": null, "labelIds": [FRONTEND_LABEL],
            "priority": 2, "testing": true, "descriptionMd": "",
            "acceptanceMd": "- [ ] A list can be shared by link\n- [ ] The link opens it read-only",
        })
    );
    assert!(s.app.form.is_none(), "the questions close");
    assert_eq!(s.view(), "card", "the new card opens");
}

/// The assignee's default is the first active agent on the column picked (what a Run would start), and the testing
/// question takes Off.
#[test]
fn the_assignee_starts_with_the_columns_first_agent_and_testing_can_be_off() {
    let (mut s, rec) = screen(120, 30);
    s.keys("n Enter");
    s.typed("Size chart").keys("Enter");
    s.typed("To do");
    settle(&mut s);
    s.keys("Enter");
    s.assert_shows("New card 4 of 9 · Assignee");
    s.keys("Enter Enter Enter");
    s.typed("off");
    settle(&mut s);
    s.keys("Enter Enter Enter");
    s.assert_shows("Assignee      Frontend Agent");
    s.assert_shows("Testing       Off");
    s.keys("Enter");
    let input = &rec.of("create_task")[0]["input"];
    assert_eq!(input["stateId"], TODO);
    assert_eq!(input["assigneeId"], FRONTEND);
    assert_eq!(input["testing"], false);
    assert_eq!(input["priority"], 0, "no priority by default");
    assert_eq!(input["acceptanceMd"], Value::Null, "no acceptance criteria: null, as the window sends");
}

/// Esc at every question, and on the summary, makes nothing.
#[test]
fn esc_at_any_question_or_on_the_summary_makes_nothing() {
    for at in 0..=9 {
        let (mut s, rec) = screen(120, 30);
        let before = s.text();
        s.keys("n");
        for i in 0..at {
            if i == 1 {
                s.typed("A title");
            }
            s.keys("Enter");
        }
        assert!(s.app.form.is_some(), "still asking at step {at}");
        s.keys("Esc");
        assert!(s.app.form.is_none(), "Esc closes the questions at step {at}");
        assert!(writes(&rec).is_empty(), "Esc at step {at} makes nothing: {:?}", writes(&rec));
        assert_eq!(s.text(), before, "Esc at step {at} leaves the board as it was");
    }
}

/// On the summary, an answer chosen goes back to its question, then to the summary again; an answer that no longer
/// fits (a column of another team after the project changed) takes its question's default.
#[test]
fn an_answer_chosen_on_the_summary_goes_back_to_its_question_and_then_to_the_summary() {
    let (mut s, rec) = screen(120, 30);
    s.keys("n Enter");
    s.typed("Scan in the dark").keys("Enter Enter Enter Enter Enter Enter Enter Enter");
    s.assert_shows("Make the card");
    // Title: ↓ twice, Enter, a new title, Enter: the summary again
    s.keys("Down Down Enter");
    s.assert_shows("New card 2 of 9");
    for _ in 0.."Scan in the dark".len() {
        s.keys("Backspace");
    }
    s.typed("Scan at night").keys("Enter");
    s.assert_shows("Make the card");
    s.assert_shows("Title         Scan at night");
    // Project: KDA, of the Mobile team: the column becomes that team's first
    s.keys("Down Enter");
    s.typed("KDA");
    settle(&mut s);
    s.keys("Enter");
    s.assert_shows("Make the card");
    s.assert_shows("Project       KDA  Kade driver app");
    s.keys("Enter");
    let input = &rec.of("create_task")[0]["input"];
    assert_eq!(input["projectId"], "demo-project-kda");
    assert_eq!(input["title"], "Scan at night");
    assert_eq!(input["stateId"], "demo-state-mobile-0", "the Mobile team's first column, not My team's Backlog");
}

/// Hersir refuses the new card: its sentence shows, the summary stays open with every answer, and nothing was made.
#[test]
fn a_refused_new_card_keeps_the_summary_with_hersirs_sentence() {
    let (mut s, rec) = screen(120, 30);
    rec.refuse("create_task", "The project is archived.");
    s.keys("n Enter");
    s.typed("Anything").keys("Enter Enter Enter Enter Enter Enter Enter Enter Enter");
    assert!(s.app.form.is_some());
    s.assert_shows("The project is archived.");
    s.assert_shows("Title         Anything");
    assert_eq!(s.view(), "board", "no card opens");
    s.keys("Esc");
    assert!(s.app.form.is_none());
}

/// `>card add` asks the same questions; the project it starts with is the one the board shows.
#[test]
fn gt_card_add_asks_the_same_questions_starting_with_the_boards_project() {
    let (mut s, rec) = screen(120, 30);
    // the board shows KADE only
    s.keys("p");
    s.typed("KADE");
    settle(&mut s);
    s.keys("Enter");
    s.keys(">");
    s.typed("card add");
    settle(&mut s);
    s.keys("Enter");
    assert!(s.app.form.is_some(), ">card add opens the questions:\n{}", s.text());
    s.assert_shows("New card 1 of 9 · Project");
    s.keys("Enter");
    s.typed("CSV export of parcels").keys("Enter Enter Enter Enter Enter Enter Enter Enter Enter");
    assert_eq!(rec.of("create_task")[0]["input"]["projectId"], "01a1b19a-2be5-77c9-94a7-49c1eb4154a3", "KADE, the board's");
}

// ---- edit ----

/// `r`: the title in a one-line box; Enter saves a changed title, an unchanged one saves nothing.
#[test]
fn r_edits_the_title_in_a_box_and_an_unchanged_title_saves_nothing() {
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_5);
    s.keys("r");
    assert!(s.app.form.is_some());
    assert!(bottom(&s).contains("Wishlist: save a bike for later"), "the title to edit: {:?}", bottom(&s));
    s.keys("Enter");
    assert!(s.app.form.is_none());
    assert!(rec.of("update_task").is_empty(), "an unchanged title saves nothing");
    s.keys("r");
    s.keys("Backspace Backspace Backspace Backspace Backspace");
    s.typed("soon").keys("Enter");
    assert_eq!(rec.of("update_task"), vec![json!({ "id": GFW_5, "patch": { "title": "Wishlist: save a bike for soon" } })]);
    // Esc changes nothing
    s.keys("r");
    s.typed(" and more").keys("Esc");
    assert_eq!(rec.of("update_task").len(), 1);
}

/// `d` and `A`: the description and the acceptance criteria in your editor; closing it unchanged saves nothing, a
/// change saves that field only.
#[test]
fn d_and_a_edit_the_description_and_criteria_in_the_editor_and_unchanged_saves_nothing() {
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_5);
    let description = task(GFW_5)["descriptionMd"].as_str().unwrap().to_string();
    s.keys("d");
    let text = editor(&mut s, &format!("{description}\n"));
    assert_eq!(text, description, "the editor starts with the description");
    assert!(rec.of("update_task").is_empty(), "closing the editor unchanged saves nothing");
    s.keys("d");
    editor(&mut s, "## Context\n\nShorter.\n");
    assert_eq!(rec.of("update_task"), vec![json!({ "id": GFW_5, "patch": { "descriptionMd": "## Context\n\nShorter." } })]);
    s.keys("A");
    assert_eq!(editor(&mut s, ""), "", "GFW-5 has no acceptance criteria yet");
    assert_eq!(rec.of("update_task").len(), 1, "an empty text left empty saves nothing");
    s.keys("A");
    editor(&mut s, "- [ ] Saved bikes show on the wishlist\n");
    assert_eq!(rec.of("update_task")[1], json!({ "id": GFW_5, "patch": { "acceptanceMd": "- [ ] Saved bikes show on the wishlist" } }));
    // the editor didn't open: nothing changes, and why shows
    s.keys("d");
    let (pane, _) = s.app.edit.take().unwrap();
    s.app.edited(pane, Err("nano ended with an error (exit status: 1): nothing changed.".into()));
    s.draw();
    assert_eq!(rec.of("update_task").len(), 2);
    assert_eq!(s.app.notice.as_deref(), Some("nano ended with an error (exit status: 1): nothing changed."));
}

// ---- move ----

/// `m`: the team's columns, the card's selected; the one picked gets the card at its bottom (a sort key after its last
/// card), as the window's Properties.
#[test]
fn m_moves_the_card_to_the_bottom_of_the_column_picked() {
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_5);
    s.keys("m");
    settle(&mut s);
    for c in ["Backlog", "To do", "In progress", "Testing", "Review", "Deploy", "Done"] {
        s.assert_shows(c);
    }
    s.typed("Review");
    settle(&mut s);
    s.keys("Enter");
    let moved = rec.of("move_task");
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0]["id"], GFW_5);
    assert_eq!(moved[0]["stateId"], REVIEW);
    // Review has GFW-2 (a0) and KADE-3 (a1): after both
    assert!(moved[0]["sortKey"].as_str().unwrap() > "a1", "{moved:?}");
    // its own column changes nothing
    s.keys("m");
    s.typed("To do");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(rec.of("move_task").len(), 1, "the column it is in moves nothing");
}

/// `K` `J`: a place up or down in its column (To do: GFW-3 a1, GFW-5 a2, GFW-6 a3, GFW-7 a4, KADE-8 a5): a sort key
/// between the cards around its new place; at the top or the bottom it says so and moves nothing.
#[test]
fn k_and_j_move_the_card_up_and_down_in_its_column() {
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_5);
    s.keys("K");
    let up = rec.of("move_task");
    assert_eq!(up.len(), 1);
    assert_eq!(up[0]["stateId"], TODO);
    assert!(up[0]["sortKey"].as_str().unwrap() < "a1", "above GFW-3: {up:?}");
    s.keys("J");
    let down = rec.of("move_task");
    let key = down[1]["sortKey"].as_str().unwrap();
    assert!(key > "a3" && key < "a4", "between GFW-6 and GFW-7: {down:?}");
    // GFW-3 is at the top
    card(&mut s, GFW_3);
    s.keys("K");
    assert_eq!(rec.of("move_task").len(), 2);
    assert_eq!(s.app.notice.as_deref(), Some("GFW-3 is at the top of To do already."));
}

/// On the board, `m`, `K` and `J` act on the selected card.
#[test]
fn on_the_board_m_k_and_j_act_on_the_selected_card() {
    let (mut s, rec) = screen(120, 30);
    // Backlog's second card, KADE-5 (KADE-4 a1, KADE-5 a1, GFW-9 a2)
    s.keys("j");
    s.keys("J");
    let moved = rec.of("move_task");
    assert_eq!(moved.len(), 1, "{}", s.text());
    assert_eq!(moved[0]["id"], "demo-task-kade-5");
    assert_eq!(moved[0]["stateId"], BACKLOG);
    assert!(moved[0]["sortKey"].as_str().unwrap() > "a2", "below GFW-9: {moved:?}");
    s.keys("m");
    assert!(s.app.cmd.is_some(), "m lists the columns");
    s.keys("Esc");
    assert_eq!(rec.of("move_task").len(), 1);
}

// ---- fields ----

/// `@`: Nobody, the people, then the team's agents (a paused one marked); the one picked is the assignee; Nobody clears
/// it ("", as the window's TaskPatch).
#[test]
fn at_sets_the_assignee_and_nobody_clears_it() {
    let (mut s, rec) = recorded_with(120, 30, |r| {
        takes_writes(r);
        let mut team = demo_json("get_team")["$answers"][TEAM].clone();
        for m in team["members"].as_array_mut().unwrap() {
            if m["actorId"] == QA {
                m["status"] = json!("paused");
            }
        }
        r.answer("get_team", team);
    });
    card(&mut s, GFW_5);
    s.keys("@");
    settle(&mut s);
    s.assert_shows("Nobody");
    s.assert_shows("You · person");
    s.assert_shows("Backend Agent · agent");
    s.assert_shows("QA Agent · agent · paused");
    s.typed("Backend");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(rec.of("update_task"), vec![json!({ "id": GFW_5, "patch": { "assigneeId": BACKEND } })]);
    s.keys("@");
    s.typed("Nobody");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(rec.of("update_task")[1], json!({ "id": GFW_5, "patch": { "assigneeId": "" } }));
}

/// `#`: the team's labels, `✓` before the card's; Enter takes or leaves one (every label of the card, as the window's
/// setTaskLabels) and the list stays; its first row closes it.
#[test]
fn hash_takes_or_leaves_labels_and_the_list_stays() {
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_5);
    s.keys("#");
    settle(&mut s);
    s.assert_shows("Done: frontend");
    s.assert_shows("✓ frontend");
    s.typed("bug");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(rec.of("set_task_labels"), vec![json!({ "id": GFW_5, "labelIds": [FRONTEND_LABEL, BUG_LABEL] })]);
    assert!(s.app.cmd.is_some(), "the list stays:\n{}", s.text());
    s.assert_shows("✓ bug");
    // typing the name of a label the card has narrows to that label, and Enter leaves it (the first row, `Done: frontend ·
    // bug`, holds the name too but is not what was asked for)
    s.typed("frontend");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(
        rec.of("set_task_labels").get(1),
        Some(&json!({ "id": GFW_5, "labelIds": [BUG_LABEL] })),
        "typing frontend and Enter leaves frontend; it closed the list instead:\n{}",
        s.text()
    );
    s.keys("Home Enter");
    assert!(s.app.cmd.is_none(), "the first row closes it");
    assert_eq!(rec.of("set_task_labels").len(), 2);
}

/// `P` the priority, `t` testing: the window's updateTask with that field only.
#[test]
fn p_sets_the_priority_and_t_testing() {
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_5);
    s.keys("P");
    settle(&mut s);
    for p in ["Urgent", "High", "Medium", "Low", "No priority"] {
        s.assert_shows(p);
    }
    s.typed("Urgent");
    settle(&mut s);
    s.keys("Enter");
    s.keys("t");
    s.typed("off");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(
        rec.of("update_task"),
        vec![json!({ "id": GFW_5, "patch": { "priority": 1 } }), json!({ "id": GFW_5, "patch": { "testing": false } })]
    );
}

/// `b`: every open card but itself; Enter takes one (add_builds_on) or, when it builds on it already, leaves it
/// (remove_builds_on).
#[test]
fn b_adds_and_removes_builds_on() {
    let (mut s, rec) = recorded_with(120, 30, |r| {
        takes_writes(r);
        r.answer("get_builds_on", json!({ "buildsOn": [{ "id": GFW_3, "identifier": "GFW-3", "title": "Postcode and house number lookup on checkout", "projectId": GFW, "column": "To do", "category": "ready", "merged": false, "hold": null, "archived": false }], "neededBy": [] }));
    });
    card(&mut s, GFW_5);
    s.keys("b");
    settle(&mut s);
    s.assert_shows("Done: GFW-3");
    s.typed("GFW-7");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(rec.of("add_builds_on"), vec![json!({ "id": GFW_5, "on": GFW_7 })]);
    // typing a card it builds on narrows to that card, and Enter leaves it (not the first row, `Done: GFW-3`)
    s.typed("GFW-3");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(
        rec.of("remove_builds_on"),
        vec![json!({ "id": GFW_5, "on": GFW_3 })],
        "typing GFW-3 and Enter leaves GFW-3; it closed the list instead:\n{}",
        s.text()
    );
    // the card itself isn't offered
    s.keys("Home");
    s.typed("GFW-5");
    settle(&mut s);
    s.assert_hides("GFW-5  Wishlist");
}

/// The rows of the list open in the command line, top to bottom: from the row under its title (`title`) to its box's
/// bottom, without the box.
fn list_rows(s: &Screen, title: &str) -> Vec<String> {
    let rows = s.rows();
    let top = rows.iter().rposition(|r| r.contains(title)).unwrap_or_else(|| panic!("{title:?} shows:\n{}", s.text()));
    rows[top + 1..]
        .iter()
        .map(|r| r.trim())
        .take_while(|r| !r.starts_with('└'))
        .map(|r| r.trim_matches('│').trim().to_string())
        .filter(|r| !r.is_empty())
        .collect()
}

/// Where the row holding `needle` is among `rows`.
fn at(rows: &[String], needle: &str) -> usize {
    rows.iter().position(|r| r.contains(needle)).unwrap_or_else(|| panic!("{needle:?} in {rows:#?}"))
}

/// In the labels (`#`): typing `done` or `do`, which no label is called, leaves the Done row alone and Enter on it closes
/// the list with no write; typing `d` ranks the labels with a d (backend, frontend) before the Done row, and Enter takes
/// or leaves the first of them, the list staying.
#[test]
fn hash_the_done_row_matches_only_its_word_and_comes_last_once_something_is_typed() {
    for typed in ["done", "do", "Done"] {
        let (mut s, rec) = screen(120, 30);
        card(&mut s, GFW_5);
        s.keys("#");
        s.typed(typed);
        settle(&mut s);
        let rows = list_rows(&s, "Labels · GFW-5");
        assert_eq!(rows.len(), 1, "typing {typed:?} leaves only the Done row: {rows:#?}");
        assert!(rows[0].starts_with("Done: frontend"), "{rows:#?}");
        s.keys("Enter");
        assert!(s.app.cmd.is_none(), "Enter on the Done row closes the list ({typed:?}):\n{}", s.text());
        assert!(rec.of("set_task_labels").is_empty(), "nothing is written ({typed:?})");
    }
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_5);
    s.keys("#");
    s.typed("d");
    settle(&mut s);
    let rows = list_rows(&s, "Labels · GFW-5");
    assert_eq!(rows.len(), 3, "backend, frontend and the Done row match d: {rows:#?}");
    assert_eq!(at(&rows, "Done: frontend"), 2, "the Done row comes after every label: {rows:#?}");
    s.keys("Enter");
    let sent = rec.of("set_task_labels");
    assert_eq!(sent.len(), 1, "Enter takes or leaves the first label, not the Done row:\n{}", s.text());
    assert!(s.app.cmd.is_some(), "the list stays:\n{}", s.text());
}

/// In the builds on (`b`): with nothing typed the Done row is first and Home, Enter closes the list with no write; once
/// something is typed it comes after every card that matches (cards' titles match `done` fuzzily), and Esc closes the
/// list with no write.
#[test]
fn b_the_done_row_is_first_with_nothing_typed_and_last_once_something_is() {
    let (mut s, rec) = recorded_with(120, 30, |r| {
        takes_writes(r);
        r.answer("get_builds_on", json!({ "buildsOn": [{ "id": GFW_3, "identifier": "GFW-3", "title": "Postcode and house number lookup on checkout", "projectId": GFW, "column": "To do", "category": "ready", "merged": false, "hold": null, "archived": false }], "neededBy": [] }));
    });
    card(&mut s, GFW_5);
    s.keys("b");
    settle(&mut s);
    let rows = list_rows(&s, "Builds on · GFW-5");
    assert!(rows[0].starts_with("Done: GFW-3"), "the Done row first while nothing is typed: {rows:#?}");
    s.keys("Home Enter");
    assert!(s.app.cmd.is_none(), "Enter on the Done row closes the list:\n{}", s.text());
    s.keys("b");
    s.typed("done");
    settle(&mut s);
    let rows = list_rows(&s, "Builds on · GFW-5");
    assert!(rows.len() > 1, "cards match done too: {rows:#?}");
    assert_eq!(at(&rows, "Done: GFW-3"), rows.len() - 1, "the Done row comes after every card: {rows:#?}");
    s.keys("Esc");
    assert!(s.app.cmd.is_none(), "Esc closes the list:\n{}", s.text());
    assert!(rec.of("add_builds_on").is_empty() && rec.of("remove_builds_on").is_empty(), "nothing is written");
}

/// `>card add`'s Labels question: typing a label taken already and Enter leaves it (its tick goes, the question stays);
/// typing `done` leaves only the Done row and Enter moves on; with nothing typed Enter on the Done row moves on too, and the
/// card is made with the labels the list showed.
#[test]
fn in_the_new_cards_labels_a_typed_name_takes_or_leaves_it_and_the_done_row_moves_on() {
    let (mut s, rec) = screen(120, 30);
    s.keys("n Enter");
    s.typed("Wishlist: share a list").keys("Enter Enter Enter");
    s.assert_shows("New card 5 of 9 · Labels");
    s.typed("frontend");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.assert_shows("✓ frontend");
    s.assert_shows("Done: frontend");
    // typed again: Enter leaves it, and the question stays
    s.typed("frontend");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.assert_shows("New card 5 of 9 · Labels");
    s.assert_hides("✓ frontend");
    s.assert_shows("Done: none");
    // bug taken, then `done` typed: only the Done row, and Enter moves on
    s.typed("bug");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.assert_shows("Done: bug");
    s.typed("done");
    settle(&mut s);
    let rows = list_rows(&s, "New card 5 of 9 · Labels");
    assert_eq!(rows.len(), 1, "typing done leaves only the Done row: {rows:#?}");
    s.keys("Enter");
    s.assert_shows("New card 6 of 9 · Priority");
    // back to Labels from the summary: Enter on the Done row with nothing typed moves on
    s.keys("Enter Enter Enter Enter");
    s.assert_shows("Make the card");
    s.assert_shows("Labels        bug");
    s.keys("Down Down Down Down Down Enter");
    settle(&mut s);
    s.assert_shows("New card 5 of 9 · Labels");
    s.assert_shows("✓ bug");
    s.keys("Home Enter");
    s.assert_shows("Make the card");
    s.keys("Home Enter");
    assert_eq!(rec.of("create_task")[0]["input"]["labelIds"], json!([BUG_LABEL]));
}

// ---- comments ----

/// `C`: a comment in the box (Enter adds it), or in your editor (Tab; saving there adds it); empty adds nothing.
#[test]
fn c_adds_a_comment_in_the_box_or_in_the_editor() {
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_5);
    s.keys("C Enter");
    s.assert_shows("Write the comment first, or Tab for your editor.");
    assert!(rec.of("add_comment").is_empty());
    s.typed("Looks good to me").keys("Enter");
    assert_eq!(rec.of("add_comment"), vec![json!({ "taskId": GFW_5, "bodyMd": "Looks good to me" })]);
    assert!(s.app.form.is_none());
    s.keys("C Tab");
    editor(&mut s, "A longer one.\n\nWith a second paragraph.\n");
    assert_eq!(rec.of("add_comment")[1], json!({ "taskId": GFW_5, "bodyMd": "A longer one.\n\nWith a second paragraph." }));
    // Esc adds nothing
    s.keys("C");
    s.typed("never mind").keys("Esc");
    assert_eq!(rec.of("add_comment").len(), 2);
}

// ---- archive and restore ----

/// `x` on a card in Done archives it; on a card elsewhere Hersir's refusal shows; `X` on the board asks first with how
/// many and archives every card in Done only after Enter.
#[test]
fn x_archives_a_done_card_and_big_x_asks_first_with_the_count() {
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_4);
    s.keys("x");
    assert_eq!(rec.of("archive_task"), vec![json!({ "id": GFW_4 })]);
    s.keys("Esc");
    assert_eq!(s.view(), "board");
    s.keys("X");
    assert!(s.app.form.is_some(), "X asks first:\n{}", s.text());
    s.assert_shows("Archive the card in Done?");
    s.keys("Esc");
    assert!(rec.of("archive_tasks").is_empty(), "Esc archives nothing");
    s.keys("X Enter");
    assert_eq!(rec.of("archive_tasks"), vec![json!({ "ids": [GFW_4] })]);
}

/// With more than one card in Done the question says how many; cards Hersir skipped show with why.
#[test]
fn archive_done_says_how_many_and_what_hersir_skipped() {
    let (mut s, rec) = recorded_with(120, 30, |r| {
        takes_writes(r);
        let mut tasks = demo_json("list_tasks");
        for t in tasks.as_array_mut().unwrap() {
            if t["identifier"] == "GFW-2" || t["identifier"] == "KADE-3" {
                t["stateId"] = json!("01a1b19a-2be3-7530-93d0-5b46b5458d6e");
                t["stateName"] = json!("Done");
                t["stateCategory"] = json!("done");
            }
        }
        r.answer("list_tasks", tasks);
        r.answer("archive_tasks", json!({ "done": [GFW_4], "skipped": [{ "identifier": "GFW-2", "reason": "an agent works on it" }, { "identifier": "KADE-3", "reason": "it has a hold" }] }));
    });
    s.keys("X");
    s.assert_shows("Archive the 3 cards in Done?");
    s.keys("Enter");
    assert_eq!(rec.of("archive_tasks")[0]["ids"].as_array().unwrap().len(), 3);
    assert_eq!(s.app.notice.as_deref(), Some("Archived 1 of 3. Not archived: GFW-2: an agent works on it; KADE-3: it has a hold"));
}

/// `>card restore` away from an archived card lists the archived cards; Enter restores the one chosen. On an archived
/// card, `x` restores it and the card says it is archived.
#[test]
fn restore_lists_the_archived_cards_and_x_on_an_archived_card_restores_it() {
    let mut archived = task(GFW_4);
    archived["archivedAt"] = json!(crate::support::NOW - 2 * 86_400_000);
    archived["archivedBy"] = json!("Jeffrey");
    let one = archived.clone();
    let (mut s, rec) = recorded_with(120, 30, move |r| {
        takes_writes(r);
        r.answer("list_archived_tasks", json!([one]));
    });
    s.keys(">");
    s.typed("card restore");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.assert_shows("Archived cards");
    s.assert_shows("GFW-4  BTW 9% for the books category");
    s.keys("Enter");
    assert_eq!(rec.of("restore_task"), vec![json!({ "id": GFW_4 })]);

    let (mut s, rec) = recorded_with(120, 30, move |r| {
        takes_writes(r);
        r.answer("get_task", archived);
    });
    card(&mut s, GFW_4);
    let lines = s.whole_card().join("\n");
    assert!(lines.contains("Archived      2d ago by Jeffrey · x restores it"), "{lines}");
    s.keys("x");
    assert_eq!(rec.of("restore_task"), vec![json!({ "id": GFW_4 })]);
    assert!(rec.of("archive_task").is_empty());
}

// ---- runs ----

/// `R`: the team's active agents, the suggested one first (a paused one isn't offered); Enter starts the one picked.
/// On hold, or with an agent at work, it says why and starts nothing.
#[test]
fn r_runs_the_agent_picked_the_suggested_one_first_and_paused_ones_arent_offered() {
    let (mut s, rec) = recorded_with(120, 30, |r| {
        takes_writes(r);
        r.answer("suggest_agent", json!(BACKEND));
        let mut team = demo_json("get_team")["$answers"][TEAM].clone();
        for m in team["members"].as_array_mut().unwrap() {
            if m["actorId"] == QA {
                m["status"] = json!("paused");
            }
        }
        r.answer("get_team", team);
    });
    card(&mut s, GFW_3);
    s.keys("R");
    settle(&mut s);
    assert!(s.app.cmd.is_some(), "R lists the agents:\n{}", s.text());
    s.assert_shows("Backend Agent · suggested: on the column");
    s.assert_shows("Frontend Agent");
    s.assert_hides("QA Agent");
    let rows = s.rows();
    let at = |name: &str| rows.iter().position(|r| r.contains(name)).unwrap();
    assert!(at("Backend Agent") < at("Frontend Agent"), "the suggested one first:\n{}", s.text());
    s.keys("Enter");
    assert_eq!(rec.of("start_run"), vec![json!({ "taskId": GFW_3, "agentId": BACKEND })]);
    // on hold
    card(&mut s, GFW_5);
    s.keys("R");
    assert_eq!(s.app.notice.as_deref(), Some("GFW-5 is on hold: clear the hold to run an agent."));
    // an agent works on it
    card(&mut s, GFW_1);
    s.keys("R");
    assert_eq!(s.app.notice.as_deref(), Some("An agent works on GFW-1 now: S stops it."));
    assert_eq!(rec.of("start_run").len(), 1);
}

/// `S` stops the card's live run; without one it says so.
#[test]
fn s_stops_the_live_run() {
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_1);
    s.keys("S");
    assert_eq!(rec.of("stop_run"), vec![json!({ "runId": "demo-run-gfw-1-2" })]);
    card(&mut s, GFW_3);
    s.keys("S");
    assert_eq!(s.app.notice.as_deref(), Some("No agent works on GFW-3 now."));
    assert_eq!(rec.of("stop_run").len(), 1);
}

/// A run that stopped part-way after doing some work, for Continue.
fn stopped_run() -> Value {
    // GFW-2's run that stopped at the time limit, on GFW-3
    let mut run = demo_json("list_runs")["$answers"]["01a1b19a-2bec-7456-b39c-26558476a7aa"][4].clone();
    assert_eq!(run["status"], "timed_out");
    run["id"] = json!("run-stopped");
    run["taskId"] = json!(GFW_3);
    json!([run])
}

/// `U` asks for a note (Enter with none continues without one) and continues the stopped run with it; `>card continue
/// <note>` takes the note after its words. Without a stopped run it says so.
#[test]
fn u_continues_a_stopped_run_with_a_note() {
    let (mut s, rec) = recorded_with(120, 30, |r| {
        takes_writes(r);
        r.answer("list_runs", stopped_run());
    });
    card(&mut s, GFW_3);
    s.keys("U");
    assert!(s.app.form.is_some(), "U asks for a note:\n{}", s.text());
    s.typed("Use the CSV writer").keys("Enter");
    assert_eq!(rec.of("continue_run"), vec![json!({ "runId": "run-stopped", "note": "Use the CSV writer" })]);
    s.keys("U Enter");
    assert_eq!(rec.of("continue_run")[1], json!({ "runId": "run-stopped", "note": null }), "no note: null, as the window sends");
    s.keys(">");
    s.typed("card continue mind the BOM");
    s.keys("Enter");
    assert_eq!(rec.of("continue_run")[2], json!({ "runId": "run-stopped", "note": "mind the BOM" }));

    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_3);
    s.keys("U");
    assert_eq!(s.app.notice.as_deref(), Some("No stopped run to continue: R runs an agent."));
    assert!(rec.of("continue_run").is_empty());
}

/// In a run's log, `S` stops that run and `a` opens its card's actions.
#[test]
fn in_a_runs_log_s_stops_that_run_and_a_lists_the_cards_actions() {
    let (mut s, rec) = screen(120, 30);
    crate::runs::open_run(&mut s, GFW_1, "demo-run-gfw-1-2");
    s.keys("S");
    assert_eq!(rec.of("stop_run"), vec![json!({ "runId": "demo-run-gfw-1-2" })]);
    // an ended run isn't stopped
    crate::runs::open_run(&mut s, GFW_1, "demo-run-gfw-1-1");
    s.keys("S");
    assert_eq!(s.app.notice.as_deref(), Some("This run isn't working now."));
    assert_eq!(rec.of("stop_run").len(), 1);
    s.keys("a");
    settle(&mut s);
    s.assert_shows("GFW-1 actions");
}

// ---- holds ----

/// `H` clears a hold and `o` takes off the hold that waits for your OK (the window's updateTask with hold ""); `o` on
/// another hold says so.
#[test]
fn h_clears_a_hold_and_o_oks_a_card_that_waits_for_your_ok() {
    let (mut s, rec) = screen(120, 30);
    card(&mut s, GFW_5);
    s.keys("o");
    assert_eq!(s.app.notice.as_deref(), Some("GFW-5 doesn't wait for your OK: H clears its hold."));
    s.keys("H");
    card(&mut s, GFW_6);
    s.keys("o");
    assert_eq!(
        rec.of("update_task"),
        vec![json!({ "id": GFW_5, "patch": { "hold": "" } }), json!({ "id": GFW_6, "patch": { "hold": "" } })]
    );
    card(&mut s, GFW_3);
    s.keys("H");
    assert_eq!(s.app.notice.as_deref(), Some("GFW-3 isn't on hold."));
    assert_eq!(rec.of("update_task").len(), 2);
}

// ---- the actions menu and the commands ----

/// `a`: this card's actions now, each with its key: Clear hold on a card on hold, Stop only while an agent works on it,
/// Archive only in Done; Enter does the one chosen.
#[test]
fn a_lists_this_cards_actions_with_their_keys_and_enter_does_one() {
    let (mut s, rec) = screen(120, 40);
    card(&mut s, GFW_5);
    s.keys("a");
    settle(&mut s);
    s.assert_shows("GFW-5 actions");
    for row in ["r   Rename: edit the title", "m   Move to another column", "@   Assignee", "R   Run: start an agent on it", "H   Clear hold"] {
        s.assert_shows(row);
    }
    s.assert_hides("Stop the agent");
    s.assert_hides("Archive (a card in Done)");
    s.assert_hides("OK: take off");
    s.typed("clear hold");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(rec.of("update_task"), vec![json!({ "id": GFW_5, "patch": { "hold": "" } })]);
    card(&mut s, GFW_1);
    s.keys("a");
    settle(&mut s);
    s.assert_shows("S   Stop the agent that works on it");
    s.assert_hides("R   Run");
    s.keys("Esc");
    card(&mut s, GFW_4);
    s.keys("a");
    settle(&mut s);
    s.assert_shows("x   Archive (a card in Done)");
}

/// `>card edit` on a card is its actions menu; away from a card it asks which with the finder first.
#[test]
fn gt_card_edit_on_a_card_or_asks_which() {
    let (mut s, _) = screen(120, 40);
    s.keys(">");
    s.typed("card edit ");
    settle(&mut s);
    s.typed("GFW-7");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.assert_shows("GFW-7 actions");
    s.keys("Esc");
    card(&mut s, GFW_5);
    s.keys(">");
    s.typed("card edit");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.assert_shows("GFW-5 actions");
}

/// A `>card <action>` acts on the card in view; on the board it asks which card first, with the finder.
#[test]
fn a_card_command_acts_on_the_card_in_view_else_asks_which_first() {
    let (mut s, rec) = screen(120, 30);
    s.keys(">");
    s.typed("card clear-hold");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    assert!(s.app.cmd.is_some(), "it asks which card:\n{}", s.text());
    s.typed("GFW-5");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(rec.of("update_task"), vec![json!({ "id": GFW_5, "patch": { "hold": "" } })]);
    card(&mut s, GFW_5);
    s.keys(">");
    s.typed("card priority");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.typed("Low");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(rec.of("update_task")[1], json!({ "id": GFW_5, "patch": { "priority": 4 } }));
}

/// `>card ` lists every card command.
#[test]
fn gt_card_lists_every_card_command() {
    let (mut s, _) = screen(160, 60);
    s.keys(">");
    s.typed("card ");
    settle(&mut s);
    // the list shows 20 rows at most: the rest come in sight as ↓ goes down
    let mut seen = s.text();
    for _ in 0..3 {
        s.keys("PgDn");
        seen.push_str(&s.text());
    }
    for c in [
        "add", "edit", "title", "description", "criteria", "move", "up", "down", "assign", "label", "priority", "builds-on", "testing",
        "comment", "run", "stop", "continue", "archive", "archive-done", "restore", "clear-hold", "ok",
    ] {
        assert!(seen.contains(&format!(">card {c} ")), ">card {c} listed:\n{seen}");
    }
}

// ---- refusals ----

/// Hersir refuses a change: its sentence shows in the status line and nothing changes.
#[test]
fn a_refusal_shows_hersirs_sentence_and_changes_nothing() {
    let (mut s, rec) = screen(120, 30);
    rec.refuse("update_task", "Only a person can change the priority of a card an agent works on.");
    rec.refuse("move_task", "That column belongs to another team.");
    card(&mut s, GFW_5);
    let before = s.text();
    s.keys("P");
    s.typed("Urgent");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(s.app.notice.as_deref(), Some("Only a person can change the priority of a card an agent works on."));
    s.assert_shows("Only a person can change the priority");
    s.keys("K");
    assert_eq!(s.app.notice.as_deref(), Some("That column belongs to another team."));
    s.app.notice = None;
    s.draw();
    assert_eq!(s.text(), before, "nothing changed on the card");
}

/// The demo answers a card's writes with its own sentence.
#[test]
fn the_demo_says_it_doesnt_change_cards() {
    let mut s = Screen::new(120, 30);
    card(&mut s, GFW_5);
    s.keys("P");
    s.typed("Urgent");
    settle(&mut s);
    s.keys("Enter");
    assert_eq!(s.app.notice.as_deref(), Some(hersir_tui::demo::DEMO_CARDS));
}

// ---- the layout ----

/// The questions, the summary, the actions menu and the confirmation at 160, 120, 80 and 60 columns: nothing overlaps
/// or is cut off.
#[test]
fn snapshots_of_the_questions_the_summary_the_menu_and_the_confirmation_at_each_width() {
    for &(w, h) in SIZES {
        let (mut s, _) = screen(w, h);
        s.keys("n Enter");
        s.typed("Wishlist: share a list");
        snapshot(&format!("form_title_{w}"), &s.text());
        s.keys("Enter");
        settle(&mut s);
        snapshot(&format!("form_column_{w}"), &s.text());
        s.keys("Enter Enter Enter Enter Enter Enter Enter");
        snapshot(&format!("form_summary_{w}"), &s.text());
        s.keys("Esc");

        let (mut s, _) = screen(w, h);
        card(&mut s, GFW_5);
        s.keys("a");
        settle(&mut s);
        snapshot(&format!("actions_gfw5_{w}"), &s.text());
        s.keys("Esc");
        s.keys("Esc");
        s.keys("X");
        snapshot(&format!("archive_done_{w}"), &s.text());
    }
}

// ---- the keys ----

/// The keys in `?` (the Keys box), as one line of words.
fn keys_box(s: &Screen) -> String {
    let rows = s.rows();
    let top = rows.iter().position(|r| r.contains('┌') && r.contains(" Keys ")).unwrap_or_else(|| panic!("the keys show:\n{}", s.text()));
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

/// The rows of a view's table in design/terminal.md's Keys: each key (its cells' `…`, joined by a space) with what the
/// table says it does.
fn documented(title: &str) -> Vec<(String, String)> {
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/terminal.md")).unwrap();
    let keys_part = &doc[doc.find("## Keys").unwrap()..doc.find("## Colours").unwrap()];
    let start = keys_part.find(&format!("### {title}\n")).unwrap_or_else(|| panic!("### {title}"));
    let rest = &keys_part[start..];
    let end = rest[4..].find("\n### ").map(|e| e + 4).unwrap_or(rest.len());
    rest[..end].lines().filter(|l| l.starts_with("| `")).map(|l| {
        let cells: Vec<&str> = l.split('|').collect();
        let keys: Vec<&str> = cells[1].split('`').skip(1).step_by(2).collect();
        (keys.join(" "), cells[2].trim().to_string())
    }).collect()
}

/// `?` on the board, a card and a run's log lists every key of GA-412 that design/terminal.md's tables name there, and
/// each view's own list (what `?` shows) has a row for each, with what it does.
#[test]
fn question_mark_lists_the_card_actions_keys_from_design_terminal_md() {
    let ga412: &[(&str, &[&str])] = &[
        ("Board", &["a", "m", "K J", "n", "X"]),
        ("Card", &["a", "r", "d", "A", "m", "K J", "@", "#", "P", "b", "t", "C", "R", "S", "U", "H", "o", "x"]),
        ("Run", &["S", "U", "a"]),
    ];
    for (title, keys) in ga412 {
        let table = documented(title);
        let (mut s, _) = screen(160, 80);
        match *title {
            "Card" => card(&mut s, GFW_5),
            "Run" => crate::runs::open_run(&mut s, GFW_1, "demo-run-gfw-1-2"),
            _ => {}
        }
        s.keys("?");
        let shown = keys_box(&s);
        let view = hersir_tui::views::VIEWS.iter().find(|v| v.name == s.view()).unwrap();
        for k in *keys {
            assert!(table.iter().any(|(t, _)| t == k), "{k} in ### {title} of design/terminal.md: {table:?}");
            let own = view.keys.iter().find(|h| h.keys.split_whitespace().collect::<Vec<_>>().join(" ") == *k)
                .unwrap_or_else(|| panic!("{k} in the {} view's keys", view.name));
            let what = own.what.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(shown.contains(&format!("{k} {what}")), "? on the {} lists {k} {what}: {shown}", view.name);
        }
    }
}
