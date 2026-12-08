//! Projects, clients, the team, agents, people and labels (GA-414): the lists and pages the sidebar opens, with the
//! window's fields; `>project add` (one question at a time, a new client made at once, the folder's remote offered, a
//! summary, Esc makes nothing); `>project edit`, `>client add`, `>client edit` and the `>agent` commands (picking with the
//! finder when nothing is in view); pause and resume; a change that widens what an agent may run asks first; long texts
//! in the editor (unchanged saves nothing); the team's columns; people and labels; a refusal shows Hersir's sentence; the
//! search finds projects and clients; `?` lists the keys from design/terminal.md; snapshots at 160, 120, 80 and 60 columns.
use crate::inbox::{Recorded, recorded_with};
use crate::runs::open;
use crate::support::{Screen, snapshot};
use hersir_tui::views::Route;
use serde_json::{Value, json};

const SIZES: &[(u16, u16)] = &[(160, 30), (120, 30), (80, 24), (60, 24)];

const GFW: &str = "01a1b19a-2be6-769c-9af1-f72fdafe3dae";
const MY_TEAM: &str = "01a1b19a-2be3-7530-93d0-5b3d0bcc2dde";
const GROENE_FIETS: &str = "01a1b19a-2be4-739a-8963-41b143df7280";
const KADE_LOGISTICS: &str = "01a1b19a-2be4-739a-8963-41af5a11f141";
const BACKEND: &str = "01a1b19a-2fdc-720e-b0ee-f42375b36a34";
const FRONTEND: &str = "01a1b19a-2fdb-7054-a275-adacd0076364";

/// Every write these views may make.
const WRITES: &[&str] = &[
    "save_project", "save_client", "save_contact", "remove_contact", "add_user", "save_label", "set_agent_status", "update_agent",
    "add_agent", "set_column", "add_column_agent", "remove_column_agent", "rename_state",
];

fn writes(rec: &Recorded) -> Vec<(String, Value)> {
    rec.calls.lock().unwrap().iter().filter(|(c, _)| WRITES.contains(&c.as_str())).cloned().collect()
}

/// Every write answers as Hersir does when it takes it (an id for those that make one).
fn takes_writes(rec: &Recorded) {
    for w in WRITES {
        rec.answer(w, Value::Null);
    }
    rec.answer("save_project", json!(GFW));
    rec.answer("save_client", json!("new-client"));
    rec.answer("save_contact", json!("new-contact"));
    rec.answer("add_user", json!("new-person"));
    rec.answer("save_label", json!("new-label"));
    rec.answer("add_agent", json!(BACKEND));
}

fn screen(w: u16, h: u16) -> (Screen, Recorded) {
    recorded_with(w, h, takes_writes)
}

fn view(s: &mut Screen, route: Route) {
    let name = route.view;
    open(s, route);
    assert_eq!(s.view(), name);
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

fn run(s: &mut Screen, line: &str) {
    s.keys(">").typed(line);
    settle(s);
    s.keys("Enter");
    settle(s);
}

/// The editor asked for: its text; it closes having saved `saved`.
fn editor(s: &mut Screen, saved: &str) -> String {
    let (pane, text) = s.app.edit.take().unwrap_or_else(|| panic!("the editor is asked for:\n{}", s.text()));
    s.app.edited(pane, Ok(saved.to_string()));
    s.draw();
    text
}

/// Nothing past the screen's right edge and no row of a view drawn over the pane's border: each row's text fits, and
/// the board's pane keeps its left border (`│`) where the Chief's pane ends.
fn fits(s: &Screen, name: &str) {
    let w = s.width() as usize;
    let rows = s.rows();
    for r in &rows {
        assert!(r.chars().count() <= w, "{name}: {r}");
    }
    // from 120 columns the Chief's pane is beside the view: its border is in the same column on every row but the
    // status bar, so no row of the view ran over it
    if w >= 120 {
        let border = rows[0].chars().position(|c| c == '│').unwrap_or_else(|| panic!("{name}: the panes' border:\n{}", s.text()));
        for r in &rows[..rows.len() - 1] {
            assert_eq!(r.chars().nth(border), Some('│'), "{name}: a row over the panes' border: {r}");
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Snapshots

#[test]
fn snapshots_of_the_lists_and_pages_at_each_width() {
    let routes: &[(&str, Route)] = &[
        ("projects", Route::to("projects")),
        ("project_gfw", Route::item("project", GFW)),
        ("clients", Route::to("clients")),
        ("client_kade", Route::item("client", KADE_LOGISTICS)),
        ("teams", Route::to("teams")),
        ("agents", Route::to("agents")),
        ("agent_backend", Route::item("agent", BACKEND)),
        ("people", Route::to("people")),
        ("labels", Route::to("labels")),
    ];
    for &(w, h) in SIZES {
        for (name, route) in routes {
            let (mut s, _) = screen(w, h);
            view(&mut s, route.clone());
            let text = s.text();
            snapshot(&format!("manage_{name}_{w}"), &text);
            fits(&s, name);
        }
    }
}


/// The summary's row for `label`, as shown: the label, then its value, one per line, trimmed.
fn summary_has(s: &Screen, row: &str) {
    assert!(s.text().lines().any(|l| l.contains(row)), "{row:?} on the summary:\n{}", s.text());
}

// ---------------------------------------------------------------------------------------------------------------------
// The sidebar and the search

/// The sidebar lists Projects, Clients, Team, Agents, People and Labels after the board's sections (and before GA-415's
/// Memory, Docs, Usage and Settings), and a click on each opens its view in the board's pane.
#[test]
fn the_sidebar_lists_the_six_sections_and_each_opens_its_view() {
    let names: Vec<&str> = hersir_tui::sidebar::SECTIONS.iter().map(|s| s.name).collect();
    assert_eq!(names, ["Board", "Inbox", "Runs", "Projects", "Clients", "Team", "Agents", "People", "Labels", "Memory", "Docs", "Usage", "Settings"]);
    for (i, (section, view)) in
        [("Projects", "projects"), ("Clients", "clients"), ("Team", "teams"), ("Agents", "agents"), ("People", "people"), ("Labels", "labels")].iter().enumerate()
    {
        let (mut s, _) = screen(160, 30);
        run(&mut s, "sidebar");
        s.assert_shows(section);
        s.click_on(&format!(" {section} "));
        assert_eq!(s.view(), *view, "a click on {section} (row {}) opens {view}:\n{}", i + 3, s.text());
    }
}

/// At 160, 120, 80 and 60 columns the sidebar shows all 13 sections, each on its own row with nothing cut off, and each
/// opens its view by the keys (Tab to the sidebar, g, j, Enter) and by a click (GA-414 with GA-415's sections, QA round 3).
#[test]
fn at_each_width_every_sidebar_section_shows_and_opens_by_keys_and_by_a_click() {
    use hersir_tui::sidebar::SECTIONS;
    assert_eq!(SECTIONS.len(), 13);
    for &(w, h) in SIZES {
        for (i, section) in SECTIONS.iter().enumerate() {
            // the keys
            let mut s = Screen::new(w, h);
            run(&mut s, "sidebar");
            let a = s.app.side.area;
            assert!(a.height as usize >= SECTIONS.len(), "{w}: room for every section:\n{}", s.text());
            let row: String = s.row(a.y + i as u16).chars().skip(a.x as usize).take(a.width as usize).collect();
            assert_eq!(row.split_whitespace().next(), Some(section.name), "{w}: row {i} of the sidebar:\n{}", s.text());
            let mut tabs = 0;
            while !s.app.side.focused && tabs < 5 {
                s.keys("Tab");
                tabs += 1;
            }
            assert!(s.app.side.focused, "{w}: Tab reaches the sidebar:\n{}", s.text());
            s.keys("g");
            for _ in 0..i {
                s.keys("j");
            }
            s.keys("Enter");
            assert_eq!(s.view(), section.route, "{w}: Enter on {} opens {}:\n{}", section.name, section.route, s.text());
            if w < 80 {
                assert!(!s.app.side.shown, "{w}: under 80 the sidebar hides after a pick");
            }

            // a click
            let mut s = Screen::new(w, h);
            run(&mut s, "sidebar");
            let a = s.app.side.area;
            s.click(a.x + 3, a.y + i as u16);
            assert_eq!(s.view(), section.route, "{w}: a click on {} opens {}:\n{}", section.name, section.route, s.text());
        }
    }
}

/// `/` finds projects (by key and name) and clients (by name) after the cards; Enter opens the project's or client's page.
#[test]
fn the_search_finds_projects_and_clients_after_the_cards() {
    let (mut s, _) = screen(120, 30);
    s.keys("/").typed("groene");
    settle(&mut s);
    let text = s.text();
    let card = text.find("GFW-").unwrap_or(usize::MAX);
    let project = text.find("GFW  Groene Fiets webshop · Project").unwrap_or_else(|| panic!("the project is found:\n{text}"));
    let client = text.find("De Groene Fiets · Client").unwrap_or_else(|| panic!("the client is found:\n{text}"));
    assert!(card < project && project < client, "cards, then projects, then clients:\n{text}");

    // a project's key
    let (mut s, _) = screen(120, 30);
    s.keys("/").typed("kda");
    settle(&mut s);
    s.assert_shows("KDA  Kade driver app · Project");
    // Enter on it opens its page (cards come first: KADE-4 "Driver app: …" matches too, so a click picks the project)
    let (mut s, _) = screen(120, 30);
    s.keys("/").typed("kade driver app");
    settle(&mut s);
    s.click_on("KDA  Kade driver app · Project");
    assert_eq!(s.view(), "project", "{}", s.text());
    s.assert_shows("Kade driver app KDA");

    // a client, from words after > that are no command
    let (mut s, _) = screen(120, 30);
    s.keys(">").typed("atelier mees");
    settle(&mut s);
    s.assert_shows("Atelier Mees · Client");
    s.click_on("Atelier Mees · Client");
    assert_eq!(s.view(), "client", "{}", s.text());
    s.assert_shows("Atelier Mees");
}

// ---------------------------------------------------------------------------------------------------------------------
// Projects

/// A repository answer for any folder: git, on main, its GitHub remote, `.env` to copy.
fn git_folder(r: &Recorded) {
    r.answer("check_repo", json!({ "isGit": true, "branch": "main", "dirty": false, "github": "https://github.com/acme/shop", "bitbucket": null, "suggestCopy": [".env"] }));
}

/// `>project add`: the name; the key from the name (as the window's suggestKey); the client, where a name that is no
/// client makes that client at once; the folder hersir-tui started in (a git repository) with check_repo's note; its
/// remote as the link; main; the team (two teams: the board's first); the summary with the defaults it didn't ask;
/// Enter creates the project with the window's fields, opens it and offers to write its goal.
#[test]
fn gt_project_add_asks_each_question_makes_a_new_client_at_once_and_creates_the_project_on_the_summary() {
    let (mut s, rec) = recorded_with(120, 30, |r| {
        takes_writes(r);
        git_folder(r);
    });
    run(&mut s, "project add");
    assert!(s.app.form.is_some(), "{}", s.text());
    s.assert_shows("New project 1 of 7");
    // the name is needed
    s.keys("Enter");
    s.assert_shows("Give the project a name.");
    s.typed("Kade Logistics portal").keys("Enter");
    s.assert_shows("New project 2 of 7");
    s.assert_shows("Task key KLP");
    s.keys("Enter");
    // the client: Internal first, then every client
    s.assert_shows("New project 3 of 7 · Client 4 of 4");
    s.assert_shows("Internal (no client)");
    s.typed("Acme");
    settle(&mut s);
    s.assert_shows("New client: Acme");
    assert!(writes(&rec).is_empty(), "nothing is made before Enter");
    s.keys("Enter");
    settle(&mut s);
    // made at once, with its name
    let made = rec.of("save_client");
    assert_eq!(made.len(), 1, "the client is made at once:\n{}", s.text());
    assert_eq!(made[0]["id"], Value::Null);
    assert_eq!(made[0]["input"]["name"], "Acme");
    // the folder: where hersir-tui started (cargo test starts in the crate's folder), a git repository
    s.assert_shows("New project 4 of 7");
    let here = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    s.assert_shows(&format!("Folder {here}"));
    s.assert_shows("Git repository · on branch main");
    s.keys("Enter");
    s.assert_shows("New project 5 of 7");
    s.assert_shows("Repository https://github.com/acme/shop");
    s.keys("Enter");
    s.assert_shows("Main branch main");
    s.keys("Enter");
    // two teams: the board's first
    s.assert_shows("New project 7 of 7 · Team 2 of 2");
    s.keys("Enter");
    // the summary, with what it didn't ask
    for row in [
        "Create the project",
        "Name          Kade Logistics portal",
        "Task key      KLP",
        "Client        Acme",
        "Main branch   main",
        "Team          My team",
        "Status        Active",
        "Colour        Blue",
        "Copy          .env",
    ] {
        summary_has(&s, row);
    }
    assert_eq!(rec.of("save_project").len(), 0, "nothing before Enter on the summary");
    s.keys("Enter");
    let saved = rec.of("save_project");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0]["id"], Value::Null);
    assert_eq!(
        saved[0]["input"],
        json!({
            "name": "Kade Logistics portal", "key": "KLP", "clientId": "new-client", "status": "active", "goalMd": "",
            "repoPath": here, "repoUrl": "https://github.com/acme/shop", "defaultBranch": "main", "color": "#6f97ff",
            "budgetAmountMinor": null, "budgetHours": null, "worktreeCopy": [".env"], "worktreeInstall": true, "teamId": MY_TEAM,
        })
    );
    // its page opens, and the goal is offered
    assert_eq!(s.view(), "project");
    s.assert_shows("Write its goal now? Agents read it with every card.");
    s.keys("Enter");
    assert_eq!(editor(&mut s, "Ship the portal."), "");
    let goal = rec.of("save_project");
    assert_eq!(goal.len(), 2, "the goal is saved");
    assert_eq!(goal[1]["input"]["goalMd"], "Ship the portal.");
}

/// Esc on the summary (or at any question) creates no project; a client made on the way stays.
#[test]
fn esc_on_gt_project_add_creates_nothing_and_a_client_made_on_the_way_stays() {
    let (mut s, rec) = recorded_with(120, 30, |r| {
        takes_writes(r);
        git_folder(r);
    });
    run(&mut s, "project add");
    s.typed("Shop").keys("Enter Enter");
    s.typed("Acme");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.keys("Enter Enter Enter Enter");
    s.assert_shows("Create the project");
    s.keys("Esc");
    assert!(s.app.form.is_none());
    assert_eq!(rec.of("save_project").len(), 0, "Esc creates nothing");
    assert_eq!(rec.of("save_client").len(), 1, "the client made on the way stays");
    // Esc at the first question
    let (mut s, rec) = screen(120, 30);
    run(&mut s, "project add");
    s.typed("Shop").keys("Esc");
    assert!(s.app.form.is_none());
    assert!(writes(&rec).is_empty());
}

/// Not a git repository: the folder is empty to begin with; a typed folder gets check_repo's note.
#[test]
fn gt_project_add_offers_no_folder_when_hersir_tui_started_outside_a_git_repository() {
    let (mut s, _) = recorded_with(120, 30, |r| {
        takes_writes(r);
        r.answer("check_repo", json!({ "isGit": false, "branch": null, "dirty": false, "github": null, "bitbucket": null, "suggestCopy": [] }));
    });
    run(&mut s, "project add");
    s.typed("Shop").keys("Enter Enter Enter");
    s.assert_shows("New project 4 of 7");
    assert!(s.text().lines().any(|l| l.trim_end() == " Folder"), "no folder offered:\n{}", s.text());
}

/// The window's suggestKey (`src/lib/projectKey.ts`): accents are dropped first, so "Café Örebro shop" is COS and
/// "Ölmühle" is OLMU, as the window suggests.
#[test]
fn the_suggested_key_is_the_windows_also_for_accented_names() {
    use hersir_tui::manage::suggest_key;
    assert_eq!(suggest_key("Kade Logistics portal"), "KLP");
    assert_eq!(suggest_key("Kade"), "KADE");
    assert_eq!(suggest_key("Groene Fiets webshop"), "GFW");
    assert_eq!(suggest_key("2026 plan"), "P2P");
    assert_eq!(suggest_key("a b c d e f g h"), "ABCDEF");
    assert_eq!(suggest_key(""), "");
    // the window: name.normalize("NFD").replace(/\p{M}/gu, "") before the split
    assert_eq!(suggest_key("Café Örebro shop"), "COS");
    assert_eq!(suggest_key("Ölmühle"), "OLMU");
}

/// Harder names give the key the window's `suggestKey` (src/lib/projectKey.ts) gives: each expected key below is what
/// it returned under node 24. ß becomes SS on upper case, a letter without a canonical decomposition (Ł, Æ, Ø, Ǆ, ﬁ's
/// upper case aside) splits the word, a combining accent typed apart goes, and only ASCII digits count.
#[test]
fn the_suggested_key_matches_the_windows_on_harder_names() {
    use hersir_tui::manage::suggest_key;
    let window = [
        ("Straße Bau", "SB"),
        ("straße", "STRA"),
        ("Łódź portal", "OP"),
        ("İstanbul", "ISTA"),
        ("ﬁle shop", "FS"),
        ("Æon", "ON"),
        ("Ñandú app", "NA"),
        ("Crème brûlée café", "CBC"),
        ("über", "UBER"),
        ("Ångström", "ANGS"),
        ("naïve 2026", "N2"),
        ("２０２６ plan", "PLAN"),
        ("東京 app", "APP"),
        ("Ǆemal", "EMAL"),
        ("e\u{301}clair", "ECLA"),
        ("  _x_y_ ", "XY"),
        ("Ø", ""),
    ];
    for (name, key) in window {
        assert_eq!(suggest_key(name), key, "the window suggests {key:?} for {name:?}");
    }
}

/// `>project edit` on a project in view opens the window's form on its summary; Enter with nothing changed saves
/// nothing; a changed name saves the project with every other field as it was.
#[test]
fn gt_project_edit_opens_on_the_summary_and_saves_only_a_change() {
    let (mut s, rec) = screen(120, 40);
    view(&mut s, Route::item("project", GFW));
    run(&mut s, "project edit");
    assert!(s.app.form.is_some(), "{}", s.text());
    s.assert_shows("Save changes");
    summary_has(&s, "Name          Groene Fiets webshop");
    s.keys("Enter");
    assert!(s.app.form.is_none());
    assert!(writes(&rec).is_empty(), "nothing changed saves nothing: {:?}", writes(&rec));

    // e on the page: a new name
    s.keys("e");
    s.keys("Down Enter");
    for _ in 0.."Groene Fiets webshop".chars().count() {
        s.keys("Backspace");
    }
    s.typed("Groene Fiets shop").keys("Enter");
    summary_has(&s, "Groene Fiets shop");
    s.keys("Enter");
    let saved = rec.of("save_project");
    assert_eq!(saved.len(), 1, "{}", s.text());
    assert_eq!(saved[0]["id"], GFW);
    assert_eq!(saved[0]["input"]["name"], "Groene Fiets shop");
    assert_eq!(saved[0]["input"]["key"], "GFW");
    assert_eq!(saved[0]["input"]["clientId"], GROENE_FIETS);
}

/// `>project edit` with nothing in view picks the project with the finder first.
#[test]
fn gt_project_edit_with_nothing_in_view_picks_with_the_finder() {
    let (mut s, rec) = screen(120, 30);
    s.keys(">").typed("project edit");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    assert!(s.app.cmd.is_some(), "it asks which:\n{}", s.text());
    s.typed("kade portal");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    assert!(s.app.form.is_some(), "{}", s.text());
    s.assert_shows("Edit Kade portal");
    s.keys("Esc");
    assert!(writes(&rec).is_empty());
}

/// The goal in the editor (`d` on the page): unchanged saves nothing, a change saves it.
#[test]
fn d_writes_the_goal_in_the_editor_and_unchanged_saves_nothing() {
    let (mut s, rec) = screen(120, 30);
    view(&mut s, Route::item("project", GFW));
    s.keys("d");
    let before = editor(&mut s, "");
    assert_eq!(before, "");
    assert!(writes(&rec).is_empty(), "unchanged saves nothing");
    s.keys("d");
    editor(&mut s, "Sell more bikes.\n");
    let saved = rec.of("save_project");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0]["input"]["goalMd"], "Sell more bikes.");
}

/// Hersir refuses: its sentence shows, the questions stay open, nothing changed.
#[test]
fn a_refused_project_shows_hersirs_sentence_and_keeps_the_summary() {
    let (mut s, rec) = recorded_with(120, 30, |r| {
        takes_writes(r);
        git_folder(r);
        r.refuse("save_project", "The task key GFW is in use by Groene Fiets webshop.");
    });
    run(&mut s, "project add");
    s.typed("Groene").keys("Enter");
    for _ in 0..4 {
        s.keys("Backspace");
    }
    s.typed("GFW").keys("Enter Enter Enter Enter Enter Enter");
    s.assert_shows("Create the project");
    s.keys("Enter");
    assert!(s.app.form.is_some());
    s.assert_shows("The task key GFW is in use by Groene Fiets webshop.");
    assert_eq!(s.view(), "board", "no page opens");
    assert_eq!(rec.of("save_project").len(), 1);
}

/// `s` on a project's page sets its status from a list.
#[test]
fn s_on_a_project_sets_its_status() {
    let (mut s, rec) = screen(120, 30);
    view(&mut s, Route::item("project", GFW));
    s.keys("s").typed("paused");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    let saved = rec.of("save_project");
    assert_eq!(saved.len(), 1, "{}", s.text());
    assert_eq!(saved[0]["input"]["status"], "paused");
}

// ---------------------------------------------------------------------------------------------------------------------
// Clients

/// `>client add`: the name, then each field starting at its default (Enter skips it), the summary, Enter saves.
#[test]
fn gt_client_add_asks_the_name_then_each_field_and_saves_on_the_summary() {
    let (mut s, rec) = screen(120, 30);
    run(&mut s, "client add");
    assert!(s.app.form.is_some(), "{}", s.text());
    s.typed("Fietsplein").keys("Enter");
    // 15 fields after the name, Enter skips each
    for _ in 0..15 {
        s.keys("Enter");
        settle(&mut s);
    }
    summary_has(&s, "Fietsplein");
    assert!(writes(&rec).is_empty());
    s.keys("Enter");
    let saved = rec.of("save_client");
    assert_eq!(saved.len(), 1, "{}", s.text());
    let input = &saved[0]["input"];
    assert_eq!(input["name"], "Fietsplein");
    assert_eq!(input["kind"], "company");
    assert_eq!(input["status"], "active");
    assert_eq!(input["country"], "NL");
    assert_eq!(input["paymentTermsDays"], 30);
    assert_eq!(s.view(), "client", "the new client opens");
}

/// `>client edit` with nothing in view picks a client with the finder; the form opens on its summary and unchanged
/// saves nothing.
#[test]
fn gt_client_edit_picks_with_the_finder_and_unchanged_saves_nothing() {
    let (mut s, rec) = screen(120, 30);
    s.keys(">").typed("client edit");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.typed("kade");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    assert!(s.app.form.is_some(), "{}", s.text());
    summary_has(&s, "Kade Logistics B.V.");
    s.keys("Enter");
    assert!(writes(&rec).is_empty(), "{:?}", writes(&rec));
}

/// A client's page: `c` adds a contact; Enter on a contact changes it.
#[test]
fn c_on_a_client_adds_a_contact() {
    let (mut s, rec) = screen(120, 40);
    view(&mut s, Route::item("client", KADE_LOGISTICS));
    s.keys("c");
    assert!(s.app.form.is_some(), "{}", s.text());
    s.typed("Daan Bakker");
    for _ in 0..6 {
        s.keys("Enter");
        settle(&mut s);
    }
    let saved = rec.of("save_contact");
    assert_eq!(saved.len(), 1, "{}", s.text());
    assert_eq!(saved[0]["contact"]["name"], "Daan Bakker");
    assert_eq!(saved[0]["contact"]["clientId"], KADE_LOGISTICS);
}

// ---------------------------------------------------------------------------------------------------------------------
// Agents

/// `p` on the Agents list pauses the selected agent; `>agent resume` resumes the one named, `>agent pause` with nothing
/// in view asks which.
#[test]
fn pause_and_resume_set_the_agents_status() {
    let (mut s, rec) = screen(120, 30);
    view(&mut s, Route::to("agents"));
    // a list opens with its first row selected: Backend Agent
    s.keys("p");
    let set = rec.of("set_agent_status");
    assert_eq!(set.len(), 1, "{}", s.text());
    assert_eq!(set[0], json!({ "actorId": BACKEND, "status": "paused" }));

    // a paused agent resumes
    let (mut s, rec) = recorded_with(120, 30, |r| {
        takes_writes(r);
        let mut m = crate::support::demo_json("get_agent")["$answers"][FRONTEND].clone();
        m["status"] = json!("paused");
        r.answer("get_agent", m);
    });
    view(&mut s, Route::item("agent", FRONTEND));
    s.keys("p");
    assert_eq!(rec.of("set_agent_status"), [json!({ "actorId": FRONTEND, "status": "active" })]);
    s.keys("p");
    assert_eq!(rec.of("set_agent_status").len(), 2);

    // >agent pause with nothing in view asks which
    let (mut s, rec) = screen(120, 30);
    s.keys(">").typed("agent pause");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.typed("frontend");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    assert_eq!(rec.of("set_agent_status"), [json!({ "actorId": FRONTEND, "status": "paused" })], "{}", s.text());
}

/// An agent's recent runs: ↓ selects one, Enter opens it in the run view.
#[test]
fn an_agents_recent_run_opens_in_the_run_view() {
    let (mut s, _) = screen(160, 200);
    view(&mut s, Route::item("agent", BACKEND));
    s.assert_shows("Recent runs");
    s.keys("Down Enter");
    assert_eq!(s.view(), "run", "{}", s.text());
    s.keys("Esc");
    assert_eq!(s.view(), "agent");
}

/// A permission mode that runs anything asks first, with what it allows; Esc saves nothing, Enter saves it.
#[test]
fn a_change_that_widens_what_an_agent_may_run_asks_first() {
    let (mut s, rec) = screen(120, 40);
    view(&mut s, Route::item("agent", BACKEND));
    s.keys("e");
    assert!(s.app.form.is_some(), "{}", s.text());
    // Permissions is the 7th setting
    s.keys("Down Down Down Down Down Down Down Enter");
    s.typed("bypass");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    summary_has(&s, "bypassPermissions");
    s.keys("Enter");
    s.assert_shows("Let Backend Agent run anything without asking (bypassPermissions)?");
    assert!(rec.of("update_agent").is_empty(), "it asks first");
    s.keys("Esc");
    assert!(rec.of("update_agent").is_empty(), "Esc saves nothing");

    // again, and Enter
    s.keys("e Down Down Down Down Down Down Down Enter");
    s.typed("bypass");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    s.keys("Enter Enter");
    let saved = rec.of("update_agent");
    assert_eq!(saved.len(), 1, "{}", s.text());
    assert_eq!(saved[0]["actorId"], BACKEND);
    assert_eq!(saved[0]["input"]["permissionMode"], "bypassPermissions");
    assert_eq!(saved[0]["input"]["name"], "Backend Agent");
}

/// A new allowed command asks first too; an unchanged agent edit saves nothing; a narrower change saves without asking.
#[test]
fn new_allowed_commands_ask_first_and_an_unchanged_edit_saves_nothing() {
    let (mut s, rec) = screen(120, 40);
    view(&mut s, Route::item("agent", BACKEND));
    s.keys("e Enter");
    assert!(rec.of("update_agent").is_empty(), "unchanged saves nothing");
    assert!(s.app.form.is_none());

    // Commands (the 8th) in the editor: one more
    s.keys("e Down Down Down Down Down Down Down Down Enter");
    s.assert_shows("Commands");
    let opened_by_enter = s.app.edit.is_some();
    if !opened_by_enter {
        s.keys("e");
    }
    let (pane, text) = s.app.edit.take().unwrap_or_else(|| panic!("the commands open in the editor:\n{}", s.text()));
    assert!(text.contains("Bash(cargo:*)"));
    s.app.edited(pane, Ok(format!("{text}\nBash(rm:*)\n")));
    s.draw();
    let after_editor = s.text();
    assert!(s.app.form.is_some(), "the questions stay open after the editor:\n{after_editor}");
    assert!(rec.of("update_agent").is_empty(), "nothing saved by the editor alone:\n{after_editor}");
    if !s.shows("Save changes") {
        s.keys("Enter");
    }
    summary_has(&s, "Save changes");
    s.keys("Enter");
    s.assert_shows("Let Backend Agent run Bash(rm:*)?");
    assert!(rec.of("update_agent").is_empty());
    s.keys("Enter");
    let saved = rec.of("update_agent");
    assert_eq!(saved.len(), 1);
    assert!(saved[0]["input"]["allowedTools"].as_array().unwrap().contains(&json!("Bash(rm:*)")));
}

/// The instructions in the editor (`d` on an agent's page): unchanged saves nothing, a change saves them.
#[test]
fn d_writes_an_agents_instructions_in_the_editor_and_unchanged_saves_nothing() {
    let (mut s, rec) = screen(120, 30);
    view(&mut s, Route::item("agent", BACKEND));
    s.keys("d");
    let (pane, text) = s.app.edit.take().expect("the editor");
    assert!(!text.is_empty());
    s.app.edited(pane, Ok(text.clone()));
    s.draw();
    assert!(rec.of("update_agent").is_empty(), "unchanged saves nothing");
    s.keys("d");
    let (pane, text) = s.app.edit.take().expect("the editor");
    s.app.edited(pane, Ok(format!("{text}\nAlways run cargo fmt.\n")));
    s.draw();
    let saved = rec.of("update_agent");
    assert_eq!(saved.len(), 1);
    assert!(saved[0]["input"]["instructionsMd"].as_str().unwrap().ends_with("Always run cargo fmt."));
}

/// `>agent add`: the team, the role, the name and Runs on; the summary; Enter adds it with the role's instructions and
/// allowed commands, and opens it.
#[test]
fn gt_agent_add_makes_an_agent_from_a_role() {
    let (mut s, rec) = screen(120, 30);
    run(&mut s, "agent add");
    assert!(s.app.form.is_some(), "{}", s.text());
    // the team, the role, the name, Runs on
    for _ in 0..4 {
        s.keys("Enter");
        settle(&mut s);
    }
    s.assert_shows("Add the agent");
    assert!(rec.of("add_agent").is_empty());
    s.keys("Enter");
    let added = rec.of("add_agent");
    assert_eq!(added.len(), 1, "{}", s.text());
    assert_eq!(added[0]["teamId"], MY_TEAM);
    assert_eq!(added[0]["input"]["roleKey"], "frontend");
    assert_eq!(added[0]["input"]["name"], "Frontend Agent");
    assert!(!added[0]["input"]["allowedTools"].as_array().unwrap().is_empty(), "the role's commands");
    assert_eq!(s.view(), "agent");
}

// ---------------------------------------------------------------------------------------------------------------------
// The team's columns, people and labels

/// On the Team view: `m` switches Auto and Manual, Enter lists the agents and takes one on or off.
#[test]
fn the_team_view_sets_a_columns_mode_and_its_agents() {
    let (mut s, rec) = screen(120, 30);
    run(&mut s, "team columns");
    assert_eq!(s.view(), "teams", "{}", s.text());
    s.assert_shows("To do");
    // To do: the second column
    s.keys("Down Down m");
    let set = rec.of("set_column");
    assert_eq!(set.len(), 1, "{}", s.text());
    assert_eq!(set[0]["input"]["auto"], false, "{set:?}");
    // its agents: QA Agent on
    s.keys("Enter");
    s.typed("QA");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    assert_eq!(rec.of("add_column_agent").len(), 1, "{}", s.text());
}

/// `>person add`: the name and the email; `>label add`: the name, then the summary with its colour.
#[test]
fn gt_person_add_and_gt_label_add() {
    let (mut s, rec) = screen(120, 30);
    run(&mut s, "person add");
    s.typed("Sanne Visser").keys("Enter");
    s.typed("sanne@example.com").keys("Enter");
    settle(&mut s);
    if s.app.form.is_some() {
        s.keys("Enter");
    }
    assert_eq!(rec.of("add_user"), [json!({ "name": "Sanne Visser", "email": "sanne@example.com" })], "{}", s.text());

    run(&mut s, "label add");
    s.typed("urgent").keys("Enter");
    settle(&mut s);
    if s.app.form.is_some() {
        s.keys("Enter");
    }
    let saved = rec.of("save_label");
    assert_eq!(saved.len(), 1, "{}", s.text());
    assert_eq!(saved[0]["name"], "urgent");
    assert!(saved[0]["color"].is_string());
}

/// A refused label (a name in use) shows Hersir's sentence and changes nothing.
#[test]
fn a_refused_label_shows_hersirs_sentence() {
    let (mut s, _) = recorded_with(120, 30, |r| {
        takes_writes(r);
        r.refuse("save_label", "There is a label frontend already.");
    });
    run(&mut s, "label add");
    s.typed("frontend").keys("Enter");
    settle(&mut s);
    if s.app.form.is_some() && !s.shows("There is a label") {
        s.keys("Enter");
    }
    s.assert_shows("There is a label frontend already.");
}

// ---------------------------------------------------------------------------------------------------------------------
// The keys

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

/// Each new view's keys table in design/terminal.md matches the view's own keys, and `?` lists every one of them.
#[test]
fn question_mark_lists_each_new_views_keys_from_design_terminal_md() {
    let views: &[(&str, Route)] = &[
        ("Projects", Route::to("projects")),
        ("Project", Route::item("project", GFW)),
        ("Clients", Route::to("clients")),
        ("Client", Route::item("client", KADE_LOGISTICS)),
        ("Team", Route::to("teams")),
        ("Agents", Route::to("agents")),
        ("Agent", Route::item("agent", BACKEND)),
        ("People", Route::to("people")),
        ("Labels", Route::to("labels")),
    ];
    let mut wrong = Vec::new();
    for (title, route) in views {
        let table = documented(title);
        assert!(!table.is_empty(), "### {title} has keys");
        let (mut s, _) = screen(160, 80);
        view(&mut s, route.clone());
        s.keys("?");
        let shown = keys_box(&s);
        // the view's own part of ?, after the keys every view shares
        let own = &shown[shown.find(&format!("{} ", hersir_tui::views::VIEWS.iter().find(|v| v.name == route.view).unwrap().title)).unwrap_or(0)..];
        let info = hersir_tui::views::VIEWS.iter().find(|v| v.name == route.view).unwrap();
        // every key the table names is in ? (the tables write `↑` `↓` `k` `j`, the views ↑ ↓  j k, as elsewhere)
        for (keys, _) in &table {
            for k in keys.split(' ') {
                if !own.split(' ').any(|w| w == k) {
                    wrong.push(format!("{k} (### {title} in design/terminal.md) isn't in ? on {}", info.name));
                }
            }
        }
        // and ? lists each of the view's own keys with what it does
        for h in info.keys {
            let line = format!("{} {}", h.keys.split_whitespace().collect::<Vec<_>>().join(" "), h.what.split_whitespace().collect::<Vec<_>>().join(" "));
            if !shown.contains(&line) {
                wrong.push(format!("? on {} doesn't list {line}", info.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The keys `?` lists on a project's page do what it says: PgDn a page down, G the end (its Time tracking), PgUp a
/// page up and g the top (its Goal), at 60 columns where the page doesn't fit.
#[test]
fn pgup_pgdn_g_and_g_move_a_projects_page() {
    let (mut s, _) = screen(60, 24);
    view(&mut s, Route::item("project", GFW));
    let top = s.text();
    s.assert_shows("No goal written yet");
    s.assert_hides("Time tracking");
    s.keys("PgDn");
    assert_ne!(s.text(), top, "PgDn moves the page:\n{}", s.text());
    s.assert_hides("No goal written yet");
    s.keys("G");
    s.assert_shows("Time tracking");
    s.assert_hides("No goal written yet");
    let end = s.text();
    s.keys("PgUp");
    assert_ne!(s.text(), end, "PgUp moves the page:\n{}", s.text());
    s.keys("g");
    s.assert_shows("No goal written yet");
    s.assert_hides("Time tracking");
}

/// The Commands table in design/terminal.md lists each new command.
#[test]
fn the_commands_table_lists_the_new_commands() {
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/terminal.md")).unwrap();
    for c in [
        ">project [project]", ">project add", ">project edit [project]", ">client [client]", ">client add", ">client edit [client]",
        ">agent [agent]", ">agent add", ">agent edit [agent]", ">agent pause [agent]", ">agent resume [agent]", ">team columns",
        ">person add", ">label add",
    ] {
        assert!(doc.contains(&format!("| `{c}` |")), "{c} in the Commands table");
        let words = c.trim_start_matches('>').split(" [").next().unwrap();
        assert!(hersir_tui::commands::named(words).is_some(), "{words} is a command");
    }
}

/// `t`, the board's team switcher (card 2), stays: it lists the teams with the board's selected, so `t` then Enter keeps
/// the board on its team, and `t`, `Mobile`, Enter switches it. (`>team columns` is a command of its own.)
#[test]
fn t_stays_the_boards_team_switcher() {
    let (mut s, _) = screen(120, 30);
    s.keys("t");
    settle(&mut s);
    let rows = s.text();
    s.keys("Enter");
    settle(&mut s);
    assert_eq!(s.view(), "board", "t then Enter keeps the board, the team shown selected; the list was:\n{rows}");
    s.assert_shows("My team · All projects");
    s.keys("t");
    s.typed("mobile");
    settle(&mut s);
    s.keys("Enter");
    settle(&mut s);
    assert_eq!(s.view(), "board");
    s.assert_shows("Mobile · All projects");
}

/// At 60 columns a page's text isn't cut off mid-word: the goal's hint ("No goal written yet. Agents read it with every
/// card: d writes it.") wraps, or ends in `…`, as every other line of the page does.
#[test]
fn at_60_columns_the_goals_hint_is_not_cut_off() {
    let (mut s, _) = screen(60, 24);
    view(&mut s, Route::item("project", GFW));
    let row = s.rows().into_iter().find(|r| r.contains("No goal written yet")).unwrap_or_else(|| panic!("the hint:\n{}", s.text()));
    let row = row.trim_end();
    assert!(row.ends_with("d writes it.") || row.ends_with('…') || s.shows("d writes it."), "cut off at 60 columns: {row:?}\n{}", s.text());
}

// ---------------------------------------------------------------------------------------------------------------------
// Made in the window, shown in hersir-tui (on the fake Hersir, as live.rs: its `rows-changed` notice, then the program's
// loop)

/// The row of the list that starts with `first` (after the pane's border), its words.
fn list_row(s: &Screen, first: &str) -> Vec<String> {
    let row = s.rows().into_iter().find(|r| r.split('│').next_back().unwrap_or("").trim_start().starts_with(first));
    row.unwrap_or_else(|| panic!("a row for {first}:\n{}", s.text())).split('│').next_back().unwrap().split_whitespace().map(String::from).collect()
}

/// A project, a client and a label the window makes or changes show in hersir-tui's lists within a second of Hersir's
/// notice.
#[test]
fn a_project_client_or_label_made_in_the_window_shows_within_a_second() {
    use crate::fake::FakeHersir;
    use crate::live::{SECOND, pump_until, screen as live};
    use crate::support::demo_json;
    use std::time::Instant;
    let fake = FakeHersir::start();
    let (mut s, rx) = live(&fake, 160, 30);
    open(&mut s, Route::to("projects"));
    s.assert_shows("Groene Fiets webshop");

    // a project renamed in the window
    let mut projects = demo_json("list_projects");
    projects.as_array_mut().unwrap().iter_mut().find(|p| p["key"] == "GFW").unwrap()["name"] = json!("Groene Fiets shop two");
    fake.answer("list_projects", projects);
    let t = Instant::now();
    fake.emit("rows-changed", json!({"table": "projects"}));
    pump_until(&mut s, &rx, SECOND, "the renamed project", |s| s.shows("Groene Fiets shop two"));
    assert!(t.elapsed() < SECOND);

    // a client made in the window
    open(&mut s, Route::to("clients"));
    let mut clients = demo_json("list_clients");
    let mut new = clients[0].clone();
    new["id"] = json!("client-from-the-window");
    new["name"] = json!("Zuidas Bakkerij");
    clients.as_array_mut().unwrap().push(new);
    fake.answer("list_clients", clients);
    let t = Instant::now();
    fake.emit("rows-changed", json!({"table": "clients"}));
    pump_until(&mut s, &rx, SECOND, "the new client", |s| s.shows("Zuidas Bakkerij"));
    assert!(t.elapsed() < SECOND);

    // a label made in the window
    open(&mut s, Route::to("labels"));
    let mut labels = demo_json("list_labels");
    labels.as_array_mut().unwrap().push(json!({"id": "label-from-the-window", "name": "accessibility", "color": "#6f97ff", "cards": 0}));
    fake.answer("list_labels", labels);
    let t = Instant::now();
    fake.emit("rows-changed", json!({"table": "labels"}));
    pump_until(&mut s, &rx, SECOND, "the new label", |s| s.shows("accessibility"));
    assert!(t.elapsed() < SECOND);
}

/// The Projects list's Open column is the window's open cards per project: a card the window makes or closes changes
/// it within a second (the window's Projects page reads `list_projects` with its counts: `tasks` and `runs` in
/// src/lib/tables.ts READS).
#[test]
fn a_card_written_in_the_window_changes_the_projects_open_cards_within_a_second() {
    use crate::fake::FakeHersir;
    use crate::live::{SECOND, pump, screen as live};
    use crate::support::demo_json;
    let fake = FakeHersir::start();
    let (mut s, rx) = live(&fake, 160, 30);
    open(&mut s, Route::to("projects"));
    assert_eq!(list_row(&s, "GFW").last().map(String::as_str), Some("4"), "{}", s.text());
    let mut projects = demo_json("list_projects");
    projects.as_array_mut().unwrap().iter_mut().find(|p| p["key"] == "GFW").unwrap()["openTasks"] = json!(5);
    fake.answer("list_projects", projects);
    fake.emit("rows-changed", json!({"table": "tasks"}));
    pump(&mut s, &rx, SECOND, |s| list_row(s, "GFW").last().map(String::as_str) == Some("5"));
    assert_eq!(list_row(&s, "GFW").last().map(String::as_str), Some("5"), "GFW's open cards a second after a card's write:\n{}", s.text());
}

/// The Clients list's Projects and Open columns are the window's: a project the window makes for a client, or a card
/// it writes, changes them within a second (the window's Clients page reads `list_clients` with `tasks` and `projects`).
#[test]
fn a_project_or_card_made_in_the_window_changes_the_clients_counts_within_a_second() {
    use crate::fake::FakeHersir;
    use crate::live::{SECOND, pump, screen as live};
    use crate::support::demo_json;
    let fake = FakeHersir::start();
    let (mut s, rx) = live(&fake, 160, 30);
    open(&mut s, Route::to("clients"));
    let counts = |s: &Screen| {
        let row = list_row(s, "De Groene Fiets");
        (row[row.len() - 3].clone(), row[row.len() - 2].clone())
    };
    assert_eq!(counts(&s), ("1".to_string(), "4".to_string()), "{}", s.text());
    let mut clients = demo_json("list_clients");
    let groene = clients.as_array_mut().unwrap().iter_mut().find(|c| c["id"] == GROENE_FIETS).unwrap();
    groene["projects"] = json!(2);
    groene["openTasks"] = json!(5);
    fake.answer("list_clients", clients);
    // the window makes a project for De Groene Fiets: Hersir writes the project
    fake.emit("rows-changed", json!({"table": "projects"}));
    pump(&mut s, &rx, SECOND, |s| counts(s).0 == "2");
    assert_eq!(counts(&s).0, "2", "De Groene Fiets' projects a second after a project's write:\n{}", s.text());
    // and a card
    fake.emit("rows-changed", json!({"table": "tasks"}));
    pump(&mut s, &rx, SECOND, |s| counts(s).1 == "5");
    assert_eq!(counts(&s).1, "5", "De Groene Fiets' open cards a second after a card's write:\n{}", s.text());
}

/// A client's page lists its projects with the window's counts: a card the window writes changes the `N open` on its
/// project line within a second (the window's client page reads `list_projects` with `tasks`), and Enter on that line
/// opens the project's page.
#[test]
fn a_card_written_in_the_window_changes_a_clients_project_line_and_enter_opens_the_project() {
    use crate::fake::FakeHersir;
    use crate::live::{SECOND, pump_until, screen as live};
    use crate::support::demo_json;
    let fake = FakeHersir::start();
    let (mut s, rx) = live(&fake, 160, 30);
    open(&mut s, Route::item("client", GROENE_FIETS));
    assert_eq!(s.view(), "client");
    s.assert_shows("Groene Fiets webshop · Active · 4 open");
    let mut projects = demo_json("list_projects");
    projects.as_array_mut().unwrap().iter_mut().find(|p| p["key"] == "GFW").unwrap()["openTasks"] = json!(6);
    fake.answer("list_projects", projects);
    fake.emit("rows-changed", json!({"table": "tasks"}));
    pump_until(&mut s, &rx, SECOND, "GFW's open cards on De Groene Fiets' page", |s| s.shows("Groene Fiets webshop · Active · 6 open"));
    // a run's write too (the window's list_projects reads runs for this month's cost)
    let mut projects = demo_json("list_projects");
    projects.as_array_mut().unwrap().iter_mut().find(|p| p["key"] == "GFW").unwrap()["openTasks"] = json!(7);
    fake.answer("list_projects", projects);
    fake.emit("rows-changed", json!({"table": "runs"}));
    pump_until(&mut s, &rx, SECOND, "the project line after a run's write", |s| s.shows("Groene Fiets webshop · Active · 7 open"));
    // Enter on the project line opens it: ↓ selects the first row in sight, its first contact; De Groene Fiets has two
    // contacts, so the third ↓ is on the project
    s.keys("Down").keys("Down").keys("Down");
    s.keys("Enter");
    assert_eq!(s.view(), "project", "{}", s.text());
    s.assert_shows("Groene Fiets webshop");
}

/// What a write loads again with the Projects or the Clients list open: the list's own read with its counts, once; the
/// shared projects and clients (the board's, the sidebar's, the pickers') only when a project or client itself changed,
/// as the window's `COUNTS` and `counts: false`.
#[test]
fn the_projects_and_clients_lists_load_their_counts_once_and_the_shared_data_leaves_them_out() {
    use crate::fake::FakeHersir;
    use crate::live::{pump, screen as live};
    use std::time::Duration;
    let fake = FakeHersir::start();
    let (mut s, rx) = live(&fake, 160, 30);
    let wait = |s: &mut Screen| {
        pump(s, &rx, Duration::from_millis(300), |_| false);
    };
    let called = |before: usize| -> Vec<String> {
        let mut c: Vec<String> = fake.called_since(before).into_iter().filter(|c| !c.starts_with("terminal_")).collect();
        c.sort();
        c
    };

    open(&mut s, Route::to("projects"));
    // a card's write: the Projects list's counts, not the shared projects
    let before = fake.calls().len();
    fake.emit("rows-changed", json!({"table": "tasks"}));
    wait(&mut s);
    assert_eq!(called(before), ["list_chat_threads", "list_projects", "list_tasks"]);
    // a run's write: the Projects list's cost and counts, and the cards (a run's start sets its card's branch)
    let before = fake.calls().len();
    fake.emit("rows-changed", json!({"table": "runs"}));
    wait(&mut s);
    assert_eq!(called(before).iter().filter(|c| *c == "list_projects").count(), 1, "{:?}", called(before));
    assert!(!called(before).contains(&"list_clients".to_string()), "{:?}", called(before));
    // a project's write: the shared projects and the Projects list's own
    let before = fake.calls().len();
    fake.emit("rows-changed", json!({"table": "projects"}));
    wait(&mut s);
    assert_eq!(called(before).iter().filter(|c| *c == "list_projects").count(), 2, "{:?}", called(before));
    s.keys("Esc");

    open(&mut s, Route::to("clients"));
    // a card's write: the Clients list's counts, not the shared clients or projects
    let before = fake.calls().len();
    fake.emit("rows-changed", json!({"table": "tasks"}));
    wait(&mut s);
    assert_eq!(called(before), ["list_chat_threads", "list_clients", "list_tasks"]);
    // a project's write: the Clients list's counts and the shared projects, not the shared clients
    let before = fake.calls().len();
    fake.emit("rows-changed", json!({"table": "projects"}));
    wait(&mut s);
    let c = called(before);
    assert_eq!(c.iter().filter(|c| *c == "list_clients").count(), 1, "{c:?}");
    assert_eq!(c.iter().filter(|c| *c == "list_projects").count(), 1, "{c:?}");
    // a contact's write: the Clients list and the shared clients
    let before = fake.calls().len();
    fake.emit("rows-changed", json!({"table": "contacts"}));
    wait(&mut s);
    assert_eq!(called(before), ["list_clients", "list_clients"]);
}

/// A reload that fails keeps the rows the list had; a list that never loaded says so, with Hersir's sentence.
#[test]
fn a_failed_reload_keeps_the_rows_and_a_list_that_never_loaded_says_why() {
    use crate::fake::FakeHersir;
    use crate::live::{pump, screen as live};
    use std::time::Duration;
    let fake = FakeHersir::start();
    let (mut s, rx) = live(&fake, 160, 30);
    open(&mut s, Route::to("projects"));
    s.assert_shows("Groene Fiets webshop");
    open(&mut s, Route::to("clients"));
    s.assert_shows("De Groene Fiets");
    fake.refuse("list_projects", "The database is busy.", "failed");
    fake.refuse("list_clients", "The database is busy.", "failed");
    fake.emit("rows-changed", json!({"table": "tasks"}));
    pump(&mut s, &rx, Duration::from_millis(300), |_| false);
    s.assert_shows("De Groene Fiets");
    s.assert_hides("Couldn't load the clients");
    s.keys("Esc");
    assert_eq!(s.view(), "projects");
    s.assert_shows("Groene Fiets webshop");
    s.assert_hides("Couldn't load the projects");

    open(&mut s, Route::to("projects"));
    s.assert_shows("Couldn't load the projects: The database is busy.");
    open(&mut s, Route::to("clients"));
    s.assert_shows("Couldn't load the clients: The database is busy.");
}
