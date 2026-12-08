//! Memory, Docs, Usage and Settings (GA-415): the sidebar's lines and `>memory`, `>doc`, `>usage` and `>settings` open
//! them; the search (`/`, and words after `>` that are no command) finds notes and docs after the cards. Memory: browse,
//! read with its links, search, recently changed, new, edit and move in the editor, on or off. Docs: list, read, a
//! decision, edit (with the window's conflict question), new, rename, another project. Usage: the window's totals per
//! period, per day, agent and project, and the Subscription tab. Settings: each section with the window's values, a
//! change saved as the window saves it, Back up now, restore after its question, an update and its restart, pairing a
//! device with its QR code and removing one, the terminal key and Make a new key after its question, and the sections
//! that need the window. On the fake Hersir: after a restore's or an update's restart and after a new key hersir-tui is
//! back by itself (with the new key; the old one is refused). `?` lists the keys design/terminal.md names, and every
//! view is snapshot at 160, 120, 80 and 60 columns.
use crate::fake::{self, FakeHersir, KEY, NOT_THE_KEY};
use crate::inbox::{Recorded, recorded_with};
use crate::live::{SECOND, pump_until, screen as live_screen};
use crate::support::{NOW, Screen, demo_json, snapshot};
use hersir_tui::app::Data;
use hersir_tui::demo::DemoSource;
use hersir_tui::theme::{Colors, Mode, Theme};
use hersir_tui::views::Ctx;
use ratatui::style::Modifier;
use serde_json::{Value, json};

const SIZES: &[(u16, u16)] = &[(160, 30), (120, 30), (80, 24), (60, 24)];
const GFW: &str = "01a1b19a-2be6-769c-9af1-f72fdafe3dae";
const KADE: &str = "01a1b19a-2be5-77c9-94a7-49c1eb4154a3";

/// `>` and a command line, then Enter.
fn run(s: &mut Screen, line: &str) {
    s.keys(">").typed(line).keys("Enter");
}

fn bottom(s: &Screen) -> String {
    s.row(s.height() - 1).trim_end().to_string()
}

/// The text of the focused pane, its rows joined.
fn pane(s: &Screen) -> String {
    let a = s.app.areas[s.app.focus];
    (a.y..a.y + a.height)
        .map(|y| s.row(y).chars().skip(a.x as usize).take(a.width as usize).collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A Settings section's text, without the sections' list on its left (from 70 columns), its spaces collapsed.
fn body(s: &Screen) -> String {
    collapse(&pane(s).lines().map(|l| l.split_once('│').map(|(_, r)| r).unwrap_or(l)).collect::<Vec<_>>().join(" "))
}

/// Clicks a row of a section whose text is exactly `text` (an action's row, not a heading that starts with it), twice: it
/// does it.
fn act_row(s: &mut Screen, text: &str) {
    let rows = s.rows();
    let (x, y) = rows
        .iter()
        .enumerate()
        .find_map(|(y, r)| (r.rsplit('│').next().unwrap().trim() == text).then(|| (r.chars().count() - r.rsplit('│').next().unwrap().trim_start().chars().count(), y)))
        .unwrap_or_else(|| panic!("a row {text:?}:\n{}", s.text()));
    s.click(x as u16, y as u16);
    s.click(x as u16, y as u16);
    at_now(s);
}

/// The editor asked for: its text; it closes having saved `saved`.
fn editor(s: &mut Screen, saved: &str) -> String {
    let (pane, text) = s.app.edit.take().unwrap_or_else(|| panic!("the editor is asked for:\n{}", s.text()));
    s.app.edited(pane, Ok(saved.to_string()));
    at_now(s);
    text
}

/// Backspace `n` times: empties a question's text that starts with a value.
fn clear(s: &mut Screen, n: usize) {
    for _ in 0..n {
        s.keys("Backspace");
    }
}

/// A row of a Settings section: a click chooses it, a second one does it (as Enter).
fn act(s: &mut Screen, text: &str) {
    s.click_on(text);
    s.click_on(text);
    at_now(s);
}

/// The demo's "now" again after a write (loading everything again takes the clock's), drawn.
fn at_now(s: &mut Screen) {
    s.app.data.now = NOW;
    s.draw();
}

/// The demo, every call recorded; Hersir takes every write of these views and answers as it does.
fn screen(w: u16, h: u16) -> (Screen, Recorded) {
    recorded_with(w, h, |rec| {
        for w in [
            "memory_move", "set_memory_enabled", "save_doc", "rename_doc", "save_settings", "back_up_now", "start_restore",
            "restart_to_restore", "restart_gizai", "remote_pair_cancel", "remote_remove_device", "terminal_client_new_key",
            "save_backup_settings",
        ] {
            rec.answer(w, Value::Null);
        }
        let mut moved = demo_json("memory_notes")[0].clone();
        moved["path"] = json!("Dependencies/Warehouse CSV");
        rec.answer("memory_move", moved);
        rec.answer("memory_create", json!({"id": "demo-note-csv", "path": "Lessons/Warehouse CSV", "version": 1, "created": true}));
        rec.answer("create_doc", json!("demo-doc-gfw-launch"));
        rec.answer("back_up_now", demo_json("backup_status"));
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// The sidebar, the commands and the search

/// The sidebar lists Memory, Docs, Usage and Settings after GA-414's Projects, Clients, Team, Agents, People and Labels;
/// Enter or a click opens each in the board's pane, in the focus colour there, and Esc goes back to the board.
#[test]
fn the_sidebar_lists_memory_docs_usage_and_settings_and_each_opens_over_the_board() {
    let mut s = Screen::new(120, 30);
    run(&mut s, "sidebar");
    let names: Vec<String> = (0..14).map(|y| s.row(y).chars().take(17).collect::<String>().split_whitespace().next().unwrap_or("").to_string()).collect();
    assert_eq!(
        names,
        ["Board", "Inbox", "Runs", "Projects", "Clients", "Team", "Agents", "People", "Labels", "Memory", "Docs", "Usage", "Settings", ""],
        "\n{}",
        s.text()
    );
    for (i, (name, view, header)) in [("Memory", "memory", "Memory 7"), ("Docs", "docs", "Docs · GFW Groene Fiets webshop"), ("Usage", "usage", "Usage · This month"), ("Settings", "settings", "Settings")]
        .into_iter()
        .enumerate()
    {
        let y = 9 + i as u16;
        // with the keys: Tab to the sidebar, the section, Enter
        s.keys("Tab");
        while !s.app.side.focused {
            s.keys("Tab");
        }
        s.keys("g");
        for _ in 0..9 + i {
            s.keys("j");
        }
        s.keys("Enter");
        assert_eq!(s.view(), view, "{name} opens:\n{}", s.text());
        assert!(!s.app.side.focused);
        assert!(pane(&s).contains(header), "{header}:\n{}", s.text());
        assert!(s.cell(1, y).modifier.contains(Modifier::BOLD), "{name} is open: in the focus colour");
        assert!(!s.cell(1, 0).modifier.contains(Modifier::BOLD), "Board isn't");
        // the board stays under it: Esc goes back to it
        assert_eq!(s.app.panes[s.app.focus].stack.len(), 2, "over the board");
        s.keys("Esc");
        assert_eq!(s.view(), "board", "Esc after {name}");
        // a click opens it too
        s.click(3, y);
        assert_eq!(s.view(), view, "a click on {name}");
        s.keys("Esc");
        assert_eq!(s.view(), "board");
    }
    // one open already comes to the top: Memory, then Usage over it, then Memory again closes Usage
    s.click(3, 9);
    s.click(3, 11);
    assert_eq!(s.view(), "usage");
    s.click(3, 9);
    assert_eq!(s.view(), "memory");
    assert_eq!(s.app.panes[s.app.focus].stack.len(), 2, "Memory over the board, once");
}

/// `>memory`, `>memory [note]`, `>memory add`, `>doc`, `>doc [title]`, `>doc add`, `>usage`, `>settings` and `>settings
/// [section]` open their views (or their place).
#[test]
fn the_commands_open_their_views() {
    let mut s = Screen::new(120, 30);
    run(&mut s, "memory");
    assert_eq!(s.view(), "memory");
    assert!(pane(&s).contains("Memory 7"), "the notes:\n{}", s.text());
    s.keys("Esc");
    assert_eq!(s.view(), "board");

    // a note by its path and title, with the finder
    s.keys(">").typed("memory warehouse");
    s.assert_shows("Lessons/Warehouse CSV");
    s.keys("Enter");
    assert_eq!(s.view(), "memory");
    s.assert_shows("Memory · Lessons/Warehouse CSV");
    s.assert_shows("What we learned");
    s.keys("Esc Esc");
    assert_eq!(s.view(), "board");

    run(&mut s, "memory add");
    assert_eq!(s.view(), "memory");
    assert!(s.app.form.is_some(), "the new note's path is asked:\n{}", s.text());
    assert!(bottom(&s).contains("Chief/"), "a path in the Chief's folder to start with: {}", bottom(&s));
    s.keys("Esc Esc");

    run(&mut s, "doc");
    assert_eq!(s.view(), "docs");
    s.assert_shows("Docs · GFW Groene Fiets webshop");
    s.assert_shows("Payments with Mollie");
    s.keys("Esc");
    s.keys(">").typed("doc launch");
    s.keys("Enter");
    assert_eq!(s.view(), "docs");
    assert!(pane(&s).contains("Launch checklist") && pane(&s).contains("version"), "the doc:\n{}", s.text());
    s.keys("Esc");

    run(&mut s, "doc add");
    assert_eq!(s.view(), "docs");
    assert!(s.app.form.is_some(), "the new doc's title is asked:\n{}", s.text());
    s.keys("Esc Esc");

    run(&mut s, "usage");
    assert_eq!(s.view(), "usage");
    s.assert_shows("Usage · This month");
    s.keys("Esc");

    run(&mut s, "settings");
    assert_eq!(s.view(), "settings");
    s.assert_shows("Settings · Runs and limits");
    s.keys("Esc");
    for (section, title) in [("remote", "Remote"), ("backups", "Data and backups"), ("terminal", "Terminal key"), ("updates", "Updates")] {
        run(&mut s, &format!("settings {section}"));
        assert_eq!(s.view(), "settings");
        s.assert_shows(&format!("Settings · {title}"));
        s.keys("Esc Esc");
        assert_eq!(s.view(), "board", "{section}: Esc back to the sections, then back");
    }
}

/// The search lists every open card, then Memory's notes, then the projects' docs, then GA-414's projects and clients; it finds a note or a doc by its words,
/// and Enter opens it in Memory or Docs. Words after `>` that are no command search the same.
#[test]
fn the_search_finds_notes_and_docs_after_the_cards_and_opens_them() {
    let source = DemoSource::at(NOW);
    let mut data = Data::load(&source);
    data.now = NOW;
    let theme = Theme::new(Mode::Dark, Colors::Off);
    let ctx = Ctx { source: &source, data: &data, theme: &theme, focused: true };
    let found = hersir_tui::commands::found(&ctx);
    let cards = hersir_tui::commands::cards(&data).len();
    let kinds: Vec<&str> = found
        .iter()
        .map(|i| match i.id.split(':').next() {
            Some(kind @ ("note" | "doc" | "project" | "client")) if i.id.contains(':') => kind,
            _ => "card",
        })
        .collect();
    let notes = demo_json("memory_notes").as_array().unwrap().len();
    assert_eq!(kinds.iter().filter(|k| **k == "card").count(), cards);
    assert_eq!(kinds.iter().filter(|k| **k == "note").count(), notes);
    assert_eq!(kinds.iter().filter(|k| **k == "doc").count(), 4, "GFW's two docs and KADE's two");
    let first_other = kinds.iter().position(|k| *k != "card").unwrap();
    assert!(kinds[..first_other].iter().all(|k| *k == "card") && first_other == cards, "the cards first: {kinds:?}");
    let first_doc = kinds.iter().position(|k| *k == "doc").unwrap();
    let first_project = kinds.iter().position(|k| *k == "project").unwrap();
    assert!(kinds[first_other..first_doc].iter().all(|k| *k == "note") && kinds[first_doc..first_project].iter().all(|k| *k == "doc"), "then the notes, then the docs: {kinds:?}");
    let projects = kinds.iter().filter(|k| **k == "project").count();
    assert_eq!(projects, data.projects.len());
    assert!(kinds[first_project..first_project + projects].iter().all(|k| *k == "project") && kinds[first_project + projects..].iter().all(|k| *k == "client"), "then the projects, then the clients (GA-414): {kinds:?}");

    let mut s = Screen::new(160, 30);
    s.keys("/");
    let total = found.len();
    s.assert_shows(&format!(" Search {total} of {total} "));
    s.typed("lessons warehouse");
    s.assert_shows("Lessons/Warehouse CSV · Memory");
    s.keys("Enter");
    assert_eq!(s.view(), "memory");
    s.assert_shows("Memory · Lessons/Warehouse CSV");
    // Esc goes to Memory's notes, then out of Memory (design/terminal.md, GA-415 QA 3)
    s.keys("Esc");
    assert_eq!(s.view(), "memory");
    assert!(pane(&s).contains("Memory 7"), "{}", s.text());
    s.keys("Esc");
    assert_eq!(s.view(), "board");

    s.keys("/").typed("launch checklist");
    s.assert_shows("Launch checklist  GFW");
    s.keys("Enter");
    assert_eq!(s.view(), "docs");
    assert!(pane(&s).contains("Launch checklist"), "{}", s.text());
    s.keys("Esc");

    // >words that are no command: the same search
    s.keys(">").typed("payments with mollie");
    s.assert_shows("Payments with Mollie  GFW");
    s.keys("Enter");
    assert_eq!(s.view(), "docs");
    assert!(pane(&s).contains("Payments with Mollie"), "{}", s.text());
}

// ---------------------------------------------------------------------------------------------------------------------
// Memory

/// The notes a group per folder with its count, a note with its properties, Markdown and links; Enter selects a link and
/// follows it, Esc goes back from the link, the note, then out of Memory.
#[test]
fn memory_shows_the_notes_by_folder_and_a_note_with_its_links_which_enter_follows() {
    let mut s = Screen::new(120, 40);
    run(&mut s, "memory");
    let text = pane(&s);
    for folder in ["Agents/Backend Agent 1", "Chief 1", "Dependencies 1", "Lessons 1", "Standards 1"] {
        assert!(text.contains(folder), "{folder}:\n{text}");
    }
    assert!(text.find("Lessons 1").unwrap() < text.find("Warehouse CSV").unwrap());
    s.assert_shows("Enter read · / search · r recently changed · n new note");

    run(&mut s, "memory mollie");
    let text = pane(&s);
    assert!(text.contains("Memory · Dependencies/Mollie webhooks"), "{text}");
    assert!(text.contains("version 2"), "who and which version: {text}");
    assert!(text.contains("type          dependency"), "its properties: {text}");
    assert!(text.contains("Links 2"), "{text}");
    assert!(text.contains("Linked from 1"), "the notes that link to it: {text}");
    assert!(s.find("Refund flow").is_some() && text.contains("No note yet"), "a link to no note yet: {text}");
    // Enter selects the first link in sight, j the next, k back, Enter follows it
    s.keys("Enter");
    s.assert_shows("Enter follow the link");
    s.keys("j k Enter");
    assert!(pane(&s).contains("Memory · Lessons/Warehouse CSV"), "followed:\n{}", s.text());
    // back on the note it came from, its link chosen; Esc leaves the link
    s.keys("Esc");
    assert!(pane(&s).contains("Memory · Dependencies/Mollie webhooks"), "back on the note:\n{}", s.text());
    s.keys("Esc");
    assert!(pane(&s).contains("Memory · Dependencies/Mollie webhooks"), "still the note:\n{}", s.text());
    // a link to no note yet makes that note: its path asked first
    s.keys("Enter j Enter");
    assert!(s.app.form.is_some(), "a new note for Refund flow:\n{}", s.text());
    assert!(bottom(&s).contains("Refund flow"), "{}", bottom(&s));
    s.keys("Esc");
}

/// `/` in Memory: `memory_search` as you type, each note with the line that matched; `r`: Recently changed, who wrote each
/// note last in a run on which card.
#[test]
fn memory_searches_and_lists_what_changed_recently() {
    let (mut s, rec) = screen(120, 40);
    run(&mut s, "memory");
    s.keys("/").typed("retries");
    let searched = rec.of("memory_search");
    assert!(!searched.is_empty(), "memory_search as you type");
    assert_eq!(searched.last().unwrap(), &json!({"query": "retries", "limit": 40}));
    let hits = demo_json("memory_search");
    let first = hits[0]["note"]["path"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    assert!(pane(&s).contains(&first), "{first} found:\n{}", s.text());
    s.keys("Enter");
    assert!(!s.app.view().typing(), "Enter keeps the results");
    assert!(pane(&s).contains(&first));
    s.keys("Esc");

    s.keys("r");
    assert!(!rec.of("memory_recent").is_empty());
    let text = pane(&s);
    assert!(text.contains("Memory · Recently changed"), "{text}");
    assert!(text.contains("Backend Agent in a run on GFW-3"), "who wrote it, in a run on which card: {text}");
    assert!(text.contains("2h ago · v4"), "when and its version: {text}");
}

/// New (`n`): its path, refused in the window's words where it must be; then the editor with the window's template, and
/// saving makes the note (`memory_create`) and shows it. Edit (`e`): `save_doc` from the version read, nothing when
/// nothing changed, Hersir's sentence when it refuses. Move (`m`): `memory_move`. `M`: Memory off for every agent.
#[test]
fn memory_new_edit_and_move_go_through_the_editor_and_hersir() {
    let (mut s, rec) = screen(120, 30);
    run(&mut s, "memory");
    s.keys("n");
    assert!(s.app.form.is_some());
    // a path that exists, a title the window refuses, a path without a folder
    clear(&mut s, 40);
    s.typed("Lessons/Warehouse CSV").keys("Enter");
    s.assert_shows("Lessons/Warehouse CSV exists already.");
    clear(&mut s, 21);
    s.typed("Lessons/Why: this").keys("Enter");
    s.assert_shows("A title can't have : in it.");
    clear(&mut s, 17);
    s.typed("Refunds").keys("Enter");
    s.assert_shows("A note's path is its folder and title, like Lessons/Warehouse CSV.");
    assert!(rec.of("memory_create").is_empty(), "nothing made yet");
    clear(&mut s, 7);
    s.typed("Lessons/Refunds").keys("Enter");
    let template = editor(&mut s, "---\ntype: note\n---\n# Refunds\n\nRefund within 14 days.\n");
    assert!(template.starts_with("---\ntype: note\ntags: []\nupdated: "), "the window's template: {template}");
    assert!(template.contains("# Refunds"), "{template}");
    assert_eq!(rec.of("memory_create"), [json!({"path": "Lessons/Refunds", "bodyMd": "---\ntype: note\n---\n# Refunds\n\nRefund within 14 days.\n"})]);
    // it shows the note Hersir made (the recorder answers with Warehouse CSV's id)
    assert!(pane(&s).contains("Memory · Lessons/Warehouse CSV"), "the note made shows:\n{}", s.text());

    // e: the note's text in the editor; unchanged saves nothing, changed saves a new version from the one read
    let note = demo_json("memory_notes").as_array().unwrap().iter().find(|n| n["id"] == "demo-note-csv").unwrap().clone();
    s.keys("e");
    let text = editor(&mut s, note["bodyMd"].as_str().unwrap());
    assert_eq!(text, note["bodyMd"].as_str().unwrap());
    assert!(rec.of("save_doc").is_empty(), "nothing changed: nothing saved");
    s.keys("e");
    editor(&mut s, "# Warehouse CSV\n\nRead it every 15 minutes.\n");
    assert_eq!(
        rec.of("save_doc"),
        [json!({"id": "demo-note-csv", "bodyMd": "# Warehouse CSV\n\nRead it every 15 minutes.\n", "baseVersion": note["currentVersion"]})]
    );
    // someone saved meanwhile: Hersir's sentence
    rec.refuse("save_doc", "Lessons/Warehouse CSV changed since it was read (it is at version 5 now, not 4): read it again.");
    s.keys("e");
    editor(&mut s, "mine\n");
    assert!(s.text().contains("changed since it was read"), "Hersir's sentence:\n{}", s.text());

    // m: a new path
    s.keys("m");
    assert!(bottom(&s).contains("Lessons/Warehouse CSV"), "the path now to start with: {}", bottom(&s));
    clear(&mut s, "Lessons/Warehouse CSV".len());
    s.typed("Dependencies/Warehouse CSV").keys("Enter");
    assert_eq!(rec.of("memory_move"), [json!({"id": "demo-note-csv", "to": "Dependencies/Warehouse CSV"})]);

    // M: off for every agent, said at once, and the notes' header says so (Hersir answers off from then on)
    rec.answer("memory_enabled", json!(false));
    s.keys("M");
    assert_eq!(rec.of("set_memory_enabled"), [json!({"on": false})]);
    assert!(collapse(&pane(&s)).contains("Memory is off for every agent"), "{}", s.text());
    s.keys("Esc");
    let header = s.row(0);
    assert!(header.contains("Memory") && header.contains("Memory off"), "the header says Memory is off: {header}\n{}", s.text());
}

// ---------------------------------------------------------------------------------------------------------------------
// Docs

/// The project's docs and its decisions (the latest first); Enter reads one, Esc goes back to the list on it; a decision
/// with its status, date, file and parts; `p` another project's.
#[test]
fn docs_lists_and_reads_a_projects_docs_and_its_decisions() {
    let (mut s, rec) = screen(120, 40);
    run(&mut s, "doc");
    let text = pane(&s);
    assert!(text.contains("Docs 2") && text.contains("Decisions 3"), "{text}");
    assert!(text.contains("Payments with Mollie") && text.contains("v4 · 2h ago"), "title, version and when: {text}");
    let d3 = text.find("0003 Retry failed Mollie webhooks three times").expect("decision 0003");
    let d2 = text.find("0002 Wishlists live in the browser").expect("decision 0002");
    assert!(d3 < d2, "the latest first: {text}");
    assert_eq!(rec.of("list_docs").last().unwrap(), &json!({"projectId": GFW}));
    // the first doc
    s.keys("Enter");
    let text = pane(&s);
    assert!(text.contains("version 4"), "{text}");
    assert!(text.contains("Webhooks"), "its Markdown: {text}");
    s.keys("Esc");
    s.keys("j Enter");
    assert!(pane(&s).contains("Launch checklist"), "{}", s.text());
    s.keys("Esc");
    assert!(pane(&s).contains("Decisions 3"), "back on the list");
    // the first decision: its parts
    s.keys("j Enter");
    let text = pane(&s);
    assert!(text.contains("0003 · Retry failed Mollie webhooks three times"), "{text}");
    assert!(text.contains("accepted · Decided 2026-11-03 · docs/decisions/0003-retry-mollie-webhooks.md"), "{text}");
    for part in ["Context", "Decision", "Consequences", "Related files"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("<p>") && !text.contains("</"), "Hersir's HTML turned back into text: {text}");
    s.keys("Esc Esc");
    assert_eq!(s.view(), "board");

    // p: another project
    run(&mut s, "doc");
    s.keys("p").typed("kade portal").keys("Enter");
    assert_eq!(s.view(), "docs");
    assert!(pane(&s).contains("Requirements"), "KADE's docs:\n{}", s.text());
    assert_eq!(rec.of("list_docs").last().unwrap(), &json!({"projectId": KADE}));
}

/// `e`: the doc in the editor, saved as a new version from the one read; when someone saved meanwhile the window's question,
/// and Enter saves yours from the current version. `n` (and `>doc add`): its title, `create_doc`, then the editor. `r`:
/// `rename_doc`.
#[test]
fn docs_edit_new_and_rename_go_through_the_editor_and_hersir() {
    let (mut s, rec) = screen(120, 30);
    run(&mut s, "doc");
    s.keys("e");
    let doc = demo_json("get_doc")["$answers"]["demo-doc-gfw-payments"].clone();
    let text = editor(&mut s, &format!("{}\nOne more line.\n", doc["bodyMd"].as_str().unwrap()));
    assert_eq!(text, doc["bodyMd"].as_str().unwrap());
    let saved = rec.of("save_doc");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0]["id"], "demo-doc-gfw-payments");
    assert_eq!(saved[0]["baseVersion"], 4);

    // a conflict: the window's question; Enter saves yours from the version now
    // (Hersir's sentence for a doc's conflict: gizai-core's docs::save)
    rec.refuse("save_doc", "doc changed since you opened it");
    s.keys("e");
    editor(&mut s, "mine\n");
    assert!(s.app.form.is_some(), "the window's conflict question:\n{}", s.text());
    // a full stop after Hersir's sentence (GA-415 QA 2)
    assert!(bottom(&s).contains("doc changed since you opened it. Save yours as a new version?"), "{}", bottom(&s));
    s.assert_shows("Enter saves yours as a new version · Esc discards yours");
    rec.answer("save_doc", Value::Null);
    s.keys("Enter");
    let saved = rec.of("save_doc");
    assert_eq!(saved.len(), 3, "{saved:?}");
    assert_eq!(saved[2], json!({"id": "demo-doc-gfw-payments", "bodyMd": "mine\n", "baseVersion": 4}), "from the current version (get_doc)");
    // Esc discards yours
    rec.refuse("save_doc", "doc changed since you opened it");
    s.keys("e");
    editor(&mut s, "mine again\n");
    assert!(s.app.form.is_some(), "{}", s.text());
    s.keys("Esc");
    assert_eq!(rec.of("save_doc").len(), 4, "Esc saves nothing more");
    // a sentence that already ends with a full stop gets no second one
    rec.refuse("save_doc", "doc changed since you opened it.");
    s.keys("e");
    editor(&mut s, "mine once more\n");
    assert!(bottom(&s).contains("doc changed since you opened it. Save yours as a new version?"), "{}", bottom(&s));
    assert!(!bottom(&s).contains(".."), "{}", bottom(&s));
    s.keys("Esc");
    rec.answer("save_doc", Value::Null);

    // n: a title, then the doc and the editor
    assert_eq!(s.view(), "docs");
    s.keys("n").typed("Refunds").keys("Enter");
    assert_eq!(rec.of("create_doc"), [json!({"projectId": GFW, "title": "Refunds"})]);
    assert!(s.app.edit.is_some(), "the editor opens on the new doc:\n{}", s.text());
    editor(&mut s, "# Refunds\n");
    assert_eq!(rec.of("save_doc").last().unwrap()["id"], "demo-doc-gfw-launch");

    // r: rename
    s.keys("r");
    clear(&mut s, "Launch checklist".len());
    s.typed("Go-live checklist").keys("Enter");
    assert_eq!(rec.of("rename_doc"), [json!({"id": "demo-doc-gfw-launch", "title": "Go-live checklist"})]);
}

// ---------------------------------------------------------------------------------------------------------------------
// Usage

/// What the window's Usage page shows for each period (src/lib/usage.ts's formatting, worked out from the demo's
/// `usage_summary` with node): API cost, input, output, runs and chat turns, then each agent's and project's cost.
const WINDOW_USAGE: &[(&str, &str, &str, &str, &str, &[&str])] = &[
    ("This month", "$8.95", "6.71M", "157K", "23 runs · 7 chat turns", &["Frontend Agent $3.76 + unknown", "Backend Agent $2.95", "QA Agent $1.34", "Chief $0.90", "GFW Groene Fiets webshop $4.48 + unknown", "KADE Kade portal $2.86", "KDA Kade driver app $0.72"]),
    ("Today", "$0.48", "360K", "8.4K", "1 run", &["Frontend Agent $0.20", "Backend Agent $0.16", "GFW Groene Fiets webshop $0.24"]),
    ("7 days", "$8.69", "6.52M", "152K", "22 runs · 7 chat turns", &["Frontend Agent $3.65 + unknown", "KADE Kade portal $2.78"]),
    ("30 days", "$37.37", "28M", "654K", "93 runs · 28 chat turns", &["Frontend Agent $15.69 + unknown", "Backend Agent $12.33 + unknown", "GFW Groene Fiets webshop $18.68 + unknown"]),
];

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Usage shows the window's totals for each period (`p` the next, `P` the one before), a bar per day, per agent and per
/// project; `s` the Subscription tab with each CLI's limits and the agents on it; `u` the usage again.
#[test]
fn usage_shows_the_windows_totals_per_period_day_agent_and_project_and_the_subscription_limits() {
    let (mut s, rec) = screen(120, 200);
    run(&mut s, "usage");
    for (i, (period, cost, input, output, runs, rows)) in WINDOW_USAGE.iter().enumerate() {
        if i > 0 {
            s.keys("p");
        }
        let text = pane(&s);
        let flat = collapse(&text);
        assert!(text.contains(&format!("Usage · {period}")), "{period}: {text}");
        assert!(flat.contains(&format!("API cost {cost}")), "{period}: API cost {cost}: {text}");
        assert!(flat.contains(&format!("Input tokens {input}")), "{period}: {input}: {text}");
        assert!(flat.contains(&format!("Output tokens {output}")), "{period}: {output}: {text}");
        assert!(flat.contains(&format!("Runs {runs}")), "{period}: {runs}: {text}");
        for r in *rows {
            assert!(flat.contains(r), "{period}: {r}: {text}");
        }
        assert!(text.contains("Per agent") && text.contains("Per project"), "{text}");
    }
    let periods: Vec<Value> = rec.of("usage_summary").iter().map(|a| a["period"].clone()).collect();
    assert_eq!(&periods[..4], [json!("month"), json!("today"), json!("7d"), json!("30d")], "the window's periods, This month first");
    // P: the one before
    s.keys("P");
    assert!(pane(&s).contains("Usage · 7 days"), "{}", s.text());
    s.keys("p p");
    // a bar per day, in eighths, with its cost and tokens
    let text = pane(&s);
    assert!(text.contains("API cost per day · $8.95 + unknown in 6 days"), "{text}");
    assert!(text.contains("6 Nov  ███████████████████████████████████████  $2.64 · 2.03M tokens"), "{text}");
    assert!(text.contains("Chat (no project)"), "the projects end with the chat: {text}");

    // the Subscription tab
    s.keys("s");
    assert!(!rec.of("subscription_limits").is_empty());
    let text = pane(&s);
    assert!(text.contains("Usage · Subscription"), "{text}");
    assert!(text.contains("Claude Code  ~/.claude") && text.contains("Codex  ~/.codex"), "{text}");
    assert!(text.contains("42%") && text.contains("Resets in 2h 10m · as of 12m ago · a window of 5 hours"), "{text}");
    assert!(text.contains("Not reported yet"), "{text}");
    assert!(text.contains("Agents on it: Frontend Agent, Backend Agent, Chief") && text.contains("QA Agent (paused)"), "{text}");
    s.keys("u");
    assert!(pane(&s).contains("Usage · This month"), "u: the usage again:\n{}", s.text());
    s.keys("s s");
    assert!(pane(&s).contains("Usage · This month"), "s again: the usage");
}

// ---------------------------------------------------------------------------------------------------------------------
// Settings

/// Runs and limits shows the window's values; a changed value is saved as the window's Save settings saves it (the whole
/// object from `get_settings` with that field changed); one the window refuses is refused in its words, saving nothing;
/// a refusal by Hersir shows its sentence.
#[test]
fn settings_runs_shows_the_windows_values_and_saves_a_change_as_the_window_does() {
    let (mut s, rec) = screen(120, 45);
    run(&mut s, "settings runs");
    let settings = demo_json("get_settings");
    let text = body(&s);
    assert!(text.contains(&format!("Runs at once {}", settings["maxConcurrentRuns"])), "{text}");
    assert!(text.contains(&format!("Minutes per run {}", settings["maxRunMinutes"])), "{text}");
    assert!(text.contains(&format!("Tool calls per run {}", settings["maxRunToolCalls"])), "{text}");
    act(&mut s, "Runs at once");
    assert!(s.app.form.is_some(), "a question on the bottom line:\n{}", s.text());
    assert!(bottom(&s).contains("Runs at once 3"), "starting with the value now: {}", bottom(&s));
    clear(&mut s, 1);
    s.typed("4").keys("Enter");
    assert!(s.app.form.is_none(), "saved:\n{}", s.text());
    let saved = rec.of("save_settings");
    assert_eq!(saved.len(), 1);
    let mut want = settings.clone();
    want["maxConcurrentRuns"] = json!(4);
    assert_eq!(saved[0], json!({"settings": want}), "the window's whole settings, the one field changed");
    // a value Hersir refuses (as the window's Save settings gets it): its sentence, and the question stays
    rec.refuse("save_settings", "allow between 1 and 20 runs at once");
    act(&mut s, "Runs at once");
    clear(&mut s, 1);
    s.typed("50").keys("Enter");
    s.assert_shows("allow between 1 and 20 runs at once");
    assert!(s.app.form.is_some(), "the question stays to try again");
    s.keys("Esc");
    // a value hersir-tui checks as the window does: spend per run
    act(&mut s, "Spend per run");
    clear(&mut s, 1);
    s.typed("-2").keys("Enter");
    s.assert_shows("The spending limit must be a positive amount, or empty for no limit.");
    s.keys("Esc");
}

/// Data and backups: Back up now makes a backup (`back_up_now`); Enter on a backup asks first in the window's words, Esc
/// restores nothing, Enter starts the restore from the backups folder; a restore that is ready restarts Hersir with
/// Restart now.
#[test]
fn settings_backups_backs_up_now_and_restore_asks_first() {
    let (mut s, rec) = screen(120, 45);
    run(&mut s, "settings backups");
    let text = pane(&s);
    assert!(text.contains("Back up now") && text.contains("yesterday  By hand"), "{text}");
    act(&mut s, "Back up now");
    assert_eq!(rec.of("back_up_now"), [json!({})]);
    // restore: asks first
    act(&mut s, "yesterday  By hand");
    s.assert_shows("Restore the backup of yesterday? Hersir restarts to finish.");
    assert!(rec.of("start_restore").is_empty(), "nothing before the answer");
    s.keys("Esc");
    assert!(rec.of("start_restore").is_empty(), "Esc keeps today's data");
    act(&mut s, "yesterday  By hand");
    s.keys("Enter");
    let backup = demo_json("list_backups")[1]["name"].clone();
    assert_eq!(rec.of("start_restore"), [json!({"folder": "/home/you/Dropbox", "name": backup})], "from the backups folder, as the window");

    // ready: Restart now restarts Hersir (with agents at work it asks once more, as the window's RestartButton)
    // (the demo's files have their own times: the backup made a day before the tests' now)
    let mut made = demo_json("list_backups")[1].clone();
    made["madeAt"] = json!(NOW - 26 * 3_600_000);
    rec.answer("restore_status", json!({"state": "ready", "folder": "/home/you/Dropbox", "snapshot": made, "error": null, "result": null, "savedToday": null, "step": null}));
    s.app.live(hersir_tui::live::Live::Event { name: "restore-changed".into(), payload: json!({}) });
    s.app.refresh();
    at_now(&mut s);
    assert!(body(&s).contains("Restore ready: yesterday"), "{}", s.text());
    s.assert_shows("Restart now");
    act(&mut s, "Restart now");
    if s.app.form.is_some() {
        s.assert_shows("agents are at work: restarting stops them. Restart anyway?");
        s.keys("Enter");
    }
    assert_eq!(rec.of("restart_to_restore"), [json!({})]);
}

/// Updates: Update to <version> starts it (`start_update`), then Restart Hersir restarts (`restart_gizai`); hersir-tui
/// reconnects by itself (see the live test below). Check now and New releases on or off are the window's commands.
#[test]
fn settings_updates_installs_an_update_and_restarts_hersir() {
    let (mut s, rec) = screen(120, 45);
    let mut status = demo_json("update_status");
    status["available"] = json!({"version": "0.16.0", "tag": "v0.16.0", "url": "https://github.com/Yotech-AI/hersir/releases/tag/v0.16.0", "name": "Hersir 0.16.0", "notes": null, "publishedAt": null});
    rec.answer("update_status", status.clone());
    rec.answer("start_update", status.clone());
    rec.answer("check_for_updates", status.clone());
    run(&mut s, "settings updates");
    s.assert_shows("Update to 0.16.0");
    act(&mut s, "Update to 0.16.0");
    assert_eq!(rec.of("start_update"), [json!({"version": "0.16.0"})]);
    act(&mut s, "Check now");
    assert_eq!(rec.of("check_for_updates"), [json!({})]);
    // installed: Restart Hersir
    let mut installed = status.clone();
    installed["available"] = Value::Null;
    installed["installed"] = json!("0.16.0");
    rec.answer("update_status", installed);
    s.app.live(hersir_tui::live::Live::Event { name: "update-changed".into(), payload: json!({}) });
    s.app.refresh();
    at_now(&mut s);
    assert!(body(&s).contains("Update Version 0.16.0 is installed. Restart Hersir to use it."), "{}", s.text());
    act_row(&mut s, "Restart Hersir");
    if s.app.form.is_some() {
        s.keys("Enter");
    }
    assert_eq!(rec.of("restart_gizai"), [json!({})]);
}

/// Remote: the paired devices; `x` removes one after the window's question; Add a device shows the pairing's QR code in
/// half blocks, the code to type and how long it works, asks Hersir every 2 seconds whether a device joined, then the
/// window's question to add it (`remote_pair_answer`).
#[test]
fn settings_remote_pairs_a_device_with_its_qr_code_and_removes_one() {
    let (mut s, rec) = screen(120, 60);
    run(&mut s, "settings remote");
    s.assert_shows("MacBook · desktop · connected now · Everything");
    s.assert_shows("iPhone (Safari) · phone · 2h ago · Everything");
    // x on a device: asks first
    s.click_on("iPhone (Safari)");
    s.keys("x");
    s.assert_shows("Remove iPhone (Safari)?");
    s.keys("Esc");
    assert!(rec.of("remote_remove_device").is_empty());
    s.keys("x Enter");
    assert_eq!(rec.of("remote_remove_device"), [json!({"id": "d-iphone"})]);

    // Add a device
    let pairing = json!({"pairingId": "p-1", "qr": "https://hersir.app/pair#p-1.ABCD-EFGH", "code": "ABCD-EFGH", "expiresAt": NOW + 5 * 60_000, "joined": null, "problem": null});
    rec.answer("remote_pair_start", pairing.clone());
    act(&mut s, "Add a device");
    assert_eq!(rec.of("remote_pair_start"), [json!({})]);
    let text = pane(&s);
    assert!(text.contains("Add a device to this computer"), "{text}");
    assert!(text.contains("Or type this code") && text.contains("ABCD-EFGH"), "{text}");
    assert!(text.contains("Works for 5 more minutes."), "{text}");
    let qr_rows = s.rows().iter().filter(|r| r.contains('▀') || r.contains('▄')).count();
    assert!(qr_rows >= 12, "the QR code in half blocks ({qr_rows} rows):\n{}", s.text());
    assert!(s.app.ticking(), "it asks again while the pairing waits");
    // a device joined: the window's question
    let mut status = demo_json("remote_status");
    let mut joined = pairing.clone();
    joined["joined"] = json!({"name": "Pixel 9"});
    status["pairing"] = joined;
    rec.answer("remote_status", status);
    s.app.tick();
    at_now(&mut s);
    assert!(!s.shows("Add Pixel 9"), "not before 2 seconds");
    std::thread::sleep(std::time::Duration::from_millis(2100));
    s.app.tick();
    at_now(&mut s);
    s.assert_shows("Add Pixel 9 to this computer?");
    assert!(!s.app.ticking(), "no more asking once it joined");
    rec.answer("remote_pair_answer", demo_json("remote_status"));
    act_row(&mut s, "Add");
    assert_eq!(rec.of("remote_pair_answer"), [json!({"pairingId": "p-1", "add": true, "scope": "full"})]);
}

/// While a pairing waits, Settings is due a second after its last tick (`View::due`, as the Chief's pane after GA-413's
/// merge), however often `tick` comes (after every key too) it asks `remote_status` at most every 2 seconds, and the
/// minutes left count down with the clock the program sets before each tick.
#[test]
fn settings_remote_pairing_ticks_each_second_asks_at_most_every_2_seconds_and_counts_down() {
    use std::time::{Duration, Instant};
    let (mut s, rec) = screen(120, 60);
    assert!(s.app.due().is_none(), "the board is due nothing");
    run(&mut s, "settings remote");
    assert!(s.app.due().is_none(), "Remote with no pairing is due nothing");
    let pairing = json!({"pairingId": "p-2", "qr": "https://hersir.app/pair#p-2.WXYZ-1234", "code": "WXYZ-1234", "expiresAt": NOW + 5 * 60_000, "joined": null, "problem": null});
    rec.answer("remote_pair_start", pairing.clone());
    let mut status = demo_json("remote_status");
    status["pairing"] = pairing;
    rec.answer("remote_status", status);
    act(&mut s, "Add a device");
    s.assert_shows("Works for 5 more minutes.");

    // due within a second, and right after a tick a second from then
    let due = s.app.due().expect("due while the pairing waits");
    assert!(due <= Instant::now() + Duration::from_secs(1), "due within a second");
    std::thread::sleep(Duration::from_millis(1050));
    s.app.tick();
    let due = s.app.due().expect("still due");
    let left = due.saturating_duration_since(Instant::now());
    assert!(left > Duration::from_millis(800) && left <= Duration::from_secs(1), "a second after the tick: {left:?}");

    // ticks after every key: Hersir is asked at most once in this burst
    let asked = rec.of("remote_status").len();
    s.app.tick();
    s.app.tick();
    s.keys("j k j k");
    s.app.tick();
    assert!(rec.of("remote_status").len() <= asked + 1, "at most every 2 seconds: {} after {asked}", rec.of("remote_status").len());

    // the clock the program sets before a tick counts the minutes down
    s.app.data.now = NOW + 61_000;
    s.app.tick();
    s.draw();
    s.assert_shows("Works for 4 more minutes.");
    s.app.data.now = NOW + 4 * 60_000 + 1_000;
    s.app.tick();
    s.draw();
    s.assert_shows("Works for less than a minute more.");
    s.app.data.now = NOW + 5 * 60_000;
    s.app.tick();
    s.draw();
    s.assert_shows("This code has expired.");
    s.assert_shows("Show a new code");

    // leaving Settings: nothing is due
    s.keys("Esc Esc");
    assert_ne!(s.view(), "settings", "{}", s.text());
    assert!(s.app.due().is_none(), "nothing is due once Settings is gone");
}

/// Esc from a note or a doc the search or the command opened on: Memory's notes (Docs' project list), then back where
/// it was (design/terminal.md, GA-415 QA 3).
#[test]
fn esc_from_a_note_or_doc_opened_by_the_search_or_the_command_goes_to_its_list_then_back() {
    let mut s = Screen::new(120, 30);
    run(&mut s, "memory mollie");
    assert_eq!(s.view(), "memory");
    assert!(pane(&s).contains("Memory · Dependencies/Mollie webhooks"), "{}", s.text());
    s.keys("Esc");
    assert_eq!(s.view(), "memory");
    assert!(pane(&s).contains("Memory 7") && !pane(&s).contains("Memory · Dependencies"), "Memory's notes:\n{}", s.text());
    s.keys("Esc");
    assert_eq!(s.view(), "board");

    for open in ["/", ">"] {
        s.keys(open).typed("launch checklist");
        s.assert_shows("Launch checklist  GFW");
        s.keys("Enter");
        assert_eq!(s.view(), "docs");
        assert!(!pane(&s).contains("Docs 2"), "the doc, not the list:\n{}", s.text());
        s.keys("Esc");
        assert_eq!(s.view(), "docs");
        assert!(pane(&s).contains("Docs 2") && pane(&s).contains("Payments with Mollie"), "the project's list:\n{}", s.text());
        s.keys("Esc");
        assert_eq!(s.view(), "board", "{open}");
    }

    run(&mut s, "doc launch");
    assert_eq!(s.view(), "docs");
    assert!(!pane(&s).contains("Docs 2"), "the doc:\n{}", s.text());
    s.keys("Esc");
    assert!(pane(&s).contains("Docs 2"), "the project's list:\n{}", s.text());
    s.keys("Esc");
    assert_eq!(s.view(), "board");
}

/// Terminal key: its fingerprint, when it was made and last used; Make a new key asks first in the window's words, Esc
/// makes none, Enter calls `terminal_client_new_key`.
#[test]
fn settings_terminal_key_shows_its_fingerprint_and_times_and_a_new_key_asks_first() {
    let (mut s, rec) = screen(120, 45);
    run(&mut s, "settings terminal");
    let text = body(&s);
    assert!(text.contains("Fingerprint 3f9a2c71d04be586"), "{text}");
    assert!(text.contains("Made 21d ago") && text.contains("Last used 2m ago"), "{text}");
    act(&mut s, "Make a new key");
    s.assert_shows("Make a new terminal key? The old one stops working at once.");
    s.keys("Esc");
    assert!(rec.of("terminal_client_new_key").is_empty(), "Esc keeps this key");
    act(&mut s, "Make a new key");
    s.keys("Enter");
    assert_eq!(rec.of("terminal_client_new_key"), [json!({})]);
}

/// Appearance and GitHub and Bitbucket need the window, and say so; so do the steps a section leaves to it.
#[test]
fn settings_sections_that_need_the_window_say_so() {
    let mut s = Screen::new(120, 45);
    for (section, title) in [("appearance", "Appearance"), ("github", "GitHub and Bitbucket")] {
        run(&mut s, &format!("settings {section}"));
        s.assert_shows(&format!("Settings · {title}"));
        s.assert_shows("Open it in the window: hersir --window.");
        s.keys("Esc Esc");
    }
    run(&mut s, "settings nothing");
    assert!(s.text().contains("No section"), "an unknown section:\n{}", s.text());
}

/// Every section of Settings draws with the window's values from the demo, and reads only the window's commands.
#[test]
fn every_settings_section_shows_its_values() {
    let mut s = Screen::new(160, 60);
    for (section, shows) in [
        ("clis", "/home/you/.local/bin/claude"),
        ("mcp", "https://mcp.figma.com/mcp"),
        ("notifications", "A card goes on hold"),
        ("worktrees", "GFW-4 BTW 9% for the books category"),
        ("desktop", "Not connected"),
        ("cloud", "you@example.com"),
    ] {
        run(&mut s, &format!("settings {section}"));
        assert!(body(&s).contains(shows), "{section}: {shows}:\n{}", s.text());
        s.keys("Esc Esc");
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The keys and the snapshots

/// The text inside the keys' box, its spaces collapsed.
fn help_text(s: &Screen) -> String {
    let rows = s.rows();
    let top = rows.iter().position(|r| r.contains('┌') && r.contains(" Keys ")).unwrap_or_else(|| panic!("the keys show:\n{}", s.text()));
    let left = rows[top].chars().position(|c| c == '┌').unwrap();
    let right = rows[top].chars().position(|c| c == '┐').unwrap();
    let inner: Vec<String> = rows[top + 1..]
        .iter()
        .take_while(|r| r.chars().nth(left) != Some('└'))
        .map(|r| r.chars().skip(left + 1).take(right - left - 1).collect::<String>())
        .collect();
    collapse(&inner.join(" "))
}

/// `?` in Memory, Docs, Usage and Settings lists every key their tables in design/terminal.md name, and each key's line.
#[test]
fn question_mark_lists_the_keys_design_terminal_md_names_for_memory_docs_usage_and_settings() {
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/terminal.md")).unwrap();
    let keys_part = &doc[doc.find("## Keys").unwrap()..doc.find("## Colours").unwrap()];
    let table = |title: &str| -> Vec<String> {
        let start = keys_part.find(&format!("### {title}\n")).unwrap_or_else(|| panic!("### {title} in design/terminal.md's Keys"));
        let rest = &keys_part[start..];
        let end = rest[4..].find("\n### ").map(|e| e + 4).unwrap_or(rest.len());
        rest[..end]
            .lines()
            .filter(|l| l.starts_with("| `"))
            .flat_map(|l| l.split('|').nth(1).unwrap().split('`').skip(1).step_by(2).map(str::to_string).collect::<Vec<_>>())
            .collect()
    };
    for (title, command, view) in [("Memory", "memory", "memory"), ("Docs", "doc", "docs"), ("Usage", "usage", "usage"), ("Settings", "settings", "settings")] {
        let documented = table(title);
        assert!(!documented.is_empty(), "### {title} has keys");
        let mut s = Screen::new(120, 200);
        run(&mut s, command);
        assert_eq!(s.view(), view);
        s.keys("?");
        let text = help_text(&s);
        let at = text.find(&format!(" {title} ")).unwrap_or_else(|| panic!("a {title} heading in ?: {text}"));
        for k in &documented {
            assert!(text[at..].contains(k.as_str()), "{k:?} ({title} in design/terminal.md) isn't in ? in {view}: {text}");
        }
        let info = hersir_tui::views::VIEWS.iter().find(|v| v.name == view).unwrap();
        for k in info.keys {
            let line = format!("{} {}", collapse(k.keys), collapse(k.what));
            assert!(text[at..].contains(&line), "{line:?} in ? in {view}: {text}");
        }
    }
}

/// Nothing overlaps or is cut off: the pane's header starts with its title, its bottom line (the keys' hint) isn't cut,
/// and no line of the pane runs into the next pane's column.
fn check(s: &Screen, name: &str, title: &str) {
    let a = s.app.areas[s.app.focus];
    let header: String = s.row(a.y).chars().skip(a.x as usize).take(a.width as usize).collect();
    assert!(header.trim_start().starts_with(title), "{name}: the header starts with {title}: {header:?}\n{}", s.text());
    let last: String = s.row(a.y + a.height - 1).chars().skip(a.x as usize).take(a.width as usize).collect();
    assert!(!last.trim_end().ends_with('…'), "{name}: the bottom line is cut: {last:?}\n{}", s.text());
    let right = (a.x + a.width) as usize;
    if right < s.width() as usize {
        for y in a.y..a.y + a.height {
            let c = s.row(y).chars().nth(right).unwrap();
            assert!(c == '│' || c == ' ', "{name}: row {y} runs over the pane's border ({c:?})\n{}", s.text());
        }
    }
}

#[test]
fn snapshots_of_memory_docs_usage_and_settings_at_each_width() {
    for &(w, h) in SIZES {
        // Memory: the notes, a note with its links, Recently changed
        let mut s = Screen::new(w, h);
        run(&mut s, "memory");
        snapshot(&format!("memory_{w}"), &s.text());
        check(&s, &format!("memory_{w}"), "Memory");
        run(&mut s, "memory mollie");
        snapshot(&format!("memory_note_{w}"), &s.text());
        check(&s, &format!("memory_note_{w}"), "Memory");
        s.keys("G");
        snapshot(&format!("memory_note_links_{w}"), &s.text());
        s.keys("r");
        snapshot(&format!("memory_recent_{w}"), &s.text());
        check(&s, &format!("memory_recent_{w}"), "Memory");

        // Docs: the list, a doc, a decision
        let mut s = Screen::new(w, h);
        run(&mut s, "doc");
        snapshot(&format!("docs_{w}"), &s.text());
        check(&s, &format!("docs_{w}"), "Docs");
        s.keys("Enter");
        snapshot(&format!("docs_doc_{w}"), &s.text());
        check(&s, &format!("docs_doc_{w}"), "Docs");
        s.keys("Esc j j Enter");
        snapshot(&format!("docs_decision_{w}"), &s.text());
        check(&s, &format!("docs_decision_{w}"), "Docs");

        // Usage and its Subscription tab
        let mut s = Screen::new(w, h);
        run(&mut s, "usage");
        snapshot(&format!("usage_{w}"), &s.text());
        check(&s, &format!("usage_{w}"), "Usage");
        s.keys("s");
        snapshot(&format!("usage_subscription_{w}"), &s.text());
        check(&s, &format!("usage_subscription_{w}"), "Usage");

        // Settings: the sections, Runs and limits, Data and backups, Remote pairing, Terminal key
        let mut s = Screen::new(w, h);
        run(&mut s, "settings");
        snapshot(&format!("settings_{w}"), &s.text());
        check(&s, &format!("settings_{w}"), "Settings");
        for section in ["runs", "backups", "terminal"] {
            run(&mut s, &format!("settings {section}"));
            snapshot(&format!("settings_{section}_{w}"), &s.text());
            check(&s, &format!("settings_{section}_{w}"), "Settings");
            s.keys("Esc Esc");
        }
        let (mut s, rec) = screen(w, h + 30);
        rec.answer("remote_pair_start", json!({"pairingId": "p-1", "qr": "https://hersir.app/pair#p-1.ABCD-EFGH", "code": "ABCD-EFGH", "expiresAt": NOW + 5 * 60_000, "joined": null, "problem": null}));
        run(&mut s, "settings remote");
        act(&mut s, "Add a device");
        snapshot(&format!("settings_remote_pairing_{w}"), &s.text());
        check(&s, &format!("settings_remote_pairing_{w}"), "Settings");
        // the confirmation
        let (mut s, _) = screen(w, h);
        run(&mut s, "settings terminal");
        act(&mut s, "Make a new key");
        snapshot(&format!("settings_new_key_ask_{w}"), &s.text());
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// On the fake Hersir: the restarts and the new key

/// Make a new key on the fake Hersir: after the question `terminal_client_new_key` goes to Hersir, which replaces the key
/// (the keychain has the new one) and ends the connection; hersir-tui says Reconnecting…, comes back with the new key
/// by itself, and the old key is refused.
#[test]
fn after_a_new_terminal_key_hersir_tui_reconnects_with_it_and_the_old_one_is_refused() {
    let fake = FakeHersir::start();
    let (mut s, rx) = live_screen(&fake, 120, 30);
    fake.answer("terminal_client_new_key", json!({"fingerprint": "0123456789abcdef", "madeAt": NOW, "lastUsedAt": NOW}));
    run(&mut s, "settings terminal");
    s.assert_shows("3f9a2c71d04be586");
    act(&mut s, "Make a new key");
    s.keys("Enter");
    assert!(fake.calls().iter().any(|(c, _)| c == "terminal_client_new_key"), "the call went to Hersir");
    // Hersir replaces the key and ends the connections that used the old one
    let hellos = fake.hellos().len();
    fake.set_key("the new terminal key");
    fake::keychain(&fake.dir, Some("the new terminal key"));
    fake.answer("terminal_client_status", json!({"fingerprint": "0123456789abcdef", "madeAt": NOW, "lastUsedAt": NOW}));
    fake.drop_all();
    pump_until(&mut s, &rx, 5 * SECOND, "back with the new key", |s| s.row(29).contains("Hersir on fake-pc") && s.shows("0123456789abcdef"));
    let new = &fake.hellos()[hellos..];
    assert!(new.iter().all(|h| h["token"] == "the new terminal key"), "every hello since with the new key: {new:?}");
    assert_eq!(s.view(), "settings", "on the same place");
    // the old key is refused from now on
    match hersir_tui::client::Client::connect(&fake.socket(), KEY, |_| {}) {
        Err(hersir_tui::client::HelloError::Refused(why)) => assert_eq!(why, NOT_THE_KEY),
        Err(other) => panic!("the old key: {other}"),
        Ok(_) => panic!("the old key is refused"),
    }
}

/// A restore's and an update's restart on the fake Hersir: Restart now and Restart Hersir go to Hersir, it restarts (every
/// connection ends), "Reconnecting…", and hersir-tui is back by itself on the same section.
#[test]
fn after_a_restore_or_an_update_hersir_restarts_and_hersir_tui_reconnects() {
    let fake = FakeHersir::start();
    let (mut s, rx) = live_screen(&fake, 120, 45);
    let ready = json!({"state": "ready", "folder": "/home/you/Dropbox", "snapshot": demo_json("list_backups")[1], "error": null, "result": null, "savedToday": null, "step": null});
    fake.answer("restore_status", ready);
    fake.answer("restart_to_restore", Value::Null);
    run(&mut s, "settings backups");
    act(&mut s, "Restart now");
    if s.app.form.is_some() {
        s.keys("Enter");
    }
    assert!(fake.calls().iter().any(|(c, _)| c == "restart_to_restore"), "the restart went to Hersir");
    fake.answer("restore_status", demo_json("restore_status"));
    fake.drop_all();
    pump_until(&mut s, &rx, 5 * SECOND, "back after the restore, loaded again", |s| s.row(44).contains("Hersir on fake-pc") && !s.shows("Restart now"));
    assert_eq!(s.view(), "settings");
    s.assert_shows("Settings · Data and backups");
    assert!(!s.shows("Restart now"), "the restore is done: it loaded again\n{}", s.text());

    // an update: installed, Restart Hersir
    let mut status = demo_json("update_status");
    status["installed"] = json!("0.16.0");
    fake.answer("update_status", status);
    fake.answer("restart_gizai", Value::Null);
    run(&mut s, "settings updates");
    act_row(&mut s, "Restart Hersir");
    if s.app.form.is_some() {
        s.keys("Enter");
    }
    assert!(fake.calls().iter().any(|(c, _)| c == "restart_gizai"));
    fake.answer("update_status", demo_json("update_status"));
    fake.drop_all();
    pump_until(&mut s, &rx, 5 * SECOND, "back after the update", |s| s.row(44).contains("Hersir on fake-pc") && body(s).contains("This is the latest version"));
    assert_eq!(s.view(), "settings");
}
