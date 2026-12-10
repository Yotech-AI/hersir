//! Projects, clients and their contacts, a team's columns, agents, people and labels (GA-414): new and change, as the
//! window does, each with the window's own command (`src/api.ts`). A new one is asked for with the questions (`form`),
//! one at a time, then a summary; a change opens the same questions on their summary, every field with its value now
//! (as the window's form shows them): choosing one asks it, Enter saves them all as the window's Save does, and nothing
//! changed saves nothing. Long texts (a project's goal, a client's notes, an agent's instructions and allowed commands)
//! are written in your editor.
//!
//! Every write goes through Hersir, which checks its rules: a refusal shows Hersir's sentence (in the questions, which
//! stay open; else in the status line) and changes nothing. What a write changed loads again at once (`Reply::Wrote`), in
//! hersir-tui and in the window. A change that widens what an agent may run (a permission mode that runs anything, new
//! allowed commands) asks first, with what it allows.
use crate::cmdline::{Pick, Preview};
use crate::finder::{Finder, Item};
use crate::form::{Answers, Ask, Form, Question};
use crate::model::{Member, Team};
use crate::source::Commands;
use crate::views::{About, Act, Ctx, Reply, Route, Write};
use gizai_core::model::{Client, ClientInput, Contact, Project};
use serde_json::{Value, json};

/// What the writes change, for `Reply::Wrote` (the window's `rows-changed` tables).
pub const PROJECTS: &[&str] = &["projects"];
pub const CLIENTS: &[&str] = &["clients", "projects"];
pub const CONTACTS: &[&str] = &["contacts", "clients"];
pub const AGENTS: &[&str] = &["actors", "team", "teams"];
pub const COLUMNS: &[&str] = &["workflow_states", "team"];
pub const PEOPLE: &[&str] = &["actors"];
pub const LABELS: &[&str] = &["labels"];

/// The design system's decorative colours (c-blue … c-grey), the window's project and label colours, with their names.
pub const COLOURS: [(&str, &str); 8] = [
    ("#6f97ff", "Blue"),
    ("#3fb8a0", "Teal"),
    ("#e3bd3c", "Yellow"),
    ("#a98bfa", "Purple"),
    ("#f29a4a", "Orange"),
    ("#e77ab3", "Pink"),
    ("#f2706b", "Red"),
    ("#8a8e98", "Grey"),
];

/// A colour's name (`#6f97ff` is Blue), or the colour itself.
pub fn colour_name(c: Option<&str>) -> String {
    match c {
        Some(c) => COLOURS.iter().find(|(v, _)| v.eq_ignore_ascii_case(c)).map(|(_, n)| n.to_string()).unwrap_or_else(|| c.to_string()),
        None => "None".into(),
    }
}

fn colours() -> Vec<Item> {
    COLOURS.iter().map(|(v, n)| Item::new(*v, *n, *n, "")).collect()
}

/// "active" → "Active".
pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn choices(values: &[&str]) -> Vec<Item> {
    values.iter().map(|v| Item::new(*v, *v, cap(v), "")).collect()
}

/// A name without its accents (NFD without its marks), as the window's `suggestKey` reads it: "Café Örebro" → "Cafe
/// Orebro". The setup's keys are made from it too (`onboarding::free_key`).
pub fn bare(name: &str) -> String {
    use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
    let category = icu_properties::CodePointMapData::<GeneralCategory>::new();
    icu_normalizer::DecomposingNormalizerBorrowed::new_nfd()
        .normalize(name)
        .chars()
        .filter(|c| !GeneralCategoryGroup::Mark.contains(category.get(*c)))
        .collect()
}

/// The window's `suggestKey`: "Kade Logistics portal" → "KLP"; one word → its first 4 letters. Keys start with a letter.
/// As the window, the name loses its accents first (NFD without its marks: "Café Örebro shop" → "COS"), then is upper
/// case and split on everything but A–Z and 0–9.
pub fn suggest_key(name: &str) -> String {
    let upper = bare(name).to_uppercase();
    let words: Vec<&str> = upper.split(|c: char| !c.is_ascii_uppercase() && !c.is_ascii_digit()).filter(|w| !w.is_empty()).collect();
    let k: String = match words.as_slice() {
        [] => return String::new(),
        [one] => one.chars().take(4).collect(),
        many => many.iter().filter_map(|w| w.chars().next()).take(6).collect(),
    };
    if k.starts_with(|c: char| c.is_ascii_alphabetic()) { k } else { format!("P{}", k.chars().take(5).collect::<String>()) }
}

/// A task key: 2 to 6 letters or digits.
fn key_ok(k: &str) -> bool {
    (2..=6).contains(&k.chars().count()) && k.chars().all(|c| c.is_ascii_alphanumeric())
}

fn text(key: &'static str, label: &'static str, default: impl Into<String>) -> Question {
    let default = default.into();
    Question::new(key, label, move |_, _| Ask::Text { default: default.clone(), need: None, editor: false })
}

fn needed(key: &'static str, label: &'static str, default: impl Into<String>, need: &'static str) -> Question {
    let default = default.into();
    Question::new(key, label, move |_, _| Ask::Text { default: default.clone(), need: Some(need), editor: false })
}

fn one(key: &'static str, label: &'static str, items: Vec<Item>, default: impl Into<String>) -> Question {
    let default = default.into();
    Question::new(key, label, move |_, _| Ask::One { items: items.clone(), default: Some(default.clone()), preview: Preview::None })
}

fn long(key: &'static str, label: &'static str, default: impl Into<String>) -> Question {
    let default = default.into();
    Question::new(key, label, move |_, _| Ask::Long { default: default.clone() })
}

/// A text answer, None when empty.
fn opt(a: &Answers, key: &str) -> Option<String> {
    Some(a.text(key).trim().to_string()).filter(|s| !s.is_empty())
}

// ---- projects ----

/// The clients to pick for a project: `Internal (no client)` first, then every client by name.
fn client_items(ctx: &Ctx) -> Vec<Item> {
    let mut clients = ctx.source.list_clients().unwrap_or_else(|_| ctx.data.clients.clone());
    clients.sort_by_key(|c| c.name.to_lowercase());
    let mut items = vec![Item::new("", "internal", "Internal (no client)", "")];
    items.extend(clients.into_iter().map(|c| Item::new(c.id, c.name.clone(), c.name, "")));
    items
}

/// `New client: Acme` in the project's questions: the client is made at once (`save_client`), with only its name.
fn new_client(name: &str, ctx: &Ctx) -> Result<String, String> {
    let input = ClientInput { name: name.to_string(), kind: Some("company".into()), country: Some("NL".into()), payment_terms_days: Some(30), status: Some("active".into()), ..ClientInput::default() };
    ctx.source.save_client(None, &input).map_err(|e| e.0)
}

/// The teams, by name.
fn team_items(ctx: &Ctx) -> Vec<Item> {
    ctx.data.teams.iter().map(|t| Item::new(t.id.clone(), t.name.clone(), t.name.clone(), "")).collect()
}

/// What `check_repo` says of a folder (None for none, or when Hersir can't say).
fn repo(folder: &str, ctx: &Ctx) -> Option<crate::model::RepoCheck> {
    let folder = folder.trim();
    if folder.is_empty() {
        return None;
    }
    ctx.source.check_repo(folder).ok()
}

/// `>project add`: the name; the task key (suggested from the name); the client (`Internal (no client)` first; a name
/// that is no client offers `New client: <name>`, made at once); the folder (the one hersir-tui started in, when it is a
/// git repository; Tab completes); the repository link (the folder's GitHub or Bitbucket remote); the main branch
/// (`main`); the team (with more than one: the board's). The summary adds what it didn't ask: status Active, the first
/// colour, the folder's suggested copies. Enter creates the project (`save_project`) and opens it, then offers to write
/// its goal in your editor.
pub fn project_add(about: &About, ctx: &Ctx) -> Form {
    let here = std::env::current_dir().ok().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let here = if repo(&here, ctx).is_some_and(|r| r.is_git) { here } else { String::new() };
    let mut questions = vec![
        needed("name", "Name", "", "Give the project a name."),
        Question::new("key", "Task key", |a: &Answers, _: &Ctx| Ask::Text { default: suggest_key(&a.text("name")), need: Some("Give it a task key: 2 to 6 letters or digits."), editor: false }),
        Question::new("client", "Client", |_, ctx: &Ctx| Ask::OneOrNew { items: client_items(ctx), default: Some(String::new()), new: "New client: ", make: new_client }),
        Question::new("folder", "Folder", move |_, _| Ask::Folder { default: here.clone() }),
        Question::new("link", "Repository", |a: &Answers, ctx: &Ctx| Ask::Text { default: repo(&a.text("folder"), ctx).and_then(|r| r.remote()).unwrap_or_default(), need: None, editor: false }),
        needed("branch", "Main branch", "main", "Give the main branch."),
    ];
    if ctx.data.teams.len() > 1 {
        let board = about.team.clone().or_else(|| ctx.data.teams.first().map(|t| t.id.clone())).unwrap_or_default();
        questions.push(Question::new("team", "Team", move |_, ctx: &Ctx| Ask::One { items: team_items(ctx), default: Some(board.clone()), preview: Preview::None }));
    }
    questions.push(one("status", "Status", choices(STATUSES), "active").later());
    questions.push(one("color", "Colour", colours(), COLOURS[0].0).later());
    questions.push(Question::new("copy", "Copy", |a: &Answers, ctx: &Ctx| {
        let paths = repo(&a.text("folder"), ctx).map(|r| r.suggest_copy).unwrap_or_default();
        Ask::Many { items: paths.iter().map(|p| Item::new(p.clone(), p.clone(), p.clone(), "")).collect(), default: paths }
    }).later());
    Form::new("New project", questions, "Create the project", "Enter creates the project · Esc makes nothing · ↓ change an answer",
        Box::new(|a: &Answers, ctx: &Ctx| {
            let name = a.text("name");
            if name.trim().is_empty() {
                return Err("Give the project a name.".into());
            }
            let key = a.text("key").trim().to_uppercase();
            if !key_ok(&key) {
                return Err("The task key is 2 to 6 letters or digits.".into());
            }
            let input = json!({
                "name": name.trim(), "key": key, "clientId": a.one("client").filter(|c| !c.is_empty()), "status": a.one("status").unwrap_or_else(|| "active".into()),
                "goalMd": "", "repoPath": a.text("folder"), "repoUrl": a.text("link"), "defaultBranch": a.text("branch"),
                "color": a.one("color").unwrap_or_else(|| COLOURS[0].0.into()), "budgetAmountMinor": null, "budgetHours": null,
                "worktreeCopy": a.many("copy"), "worktreeInstall": true, "teamId": a.one("team"),
            });
            let id = ctx.source.save_project(None, input).map_err(|e| e.0)?;
            let open = Route::item("project", id.clone());
            let goal = Form::confirm("Write its goal now? Agents read it with every card.", "Enter opens your editor · Esc: later",
                Box::new(move |_: &Answers, ctx: &Ctx| Ok(edit_goal(&id, ctx))));
            Ok(Reply::All(vec![Reply::Wrote(PROJECTS), Reply::Open(open), Reply::Form(Box::new(goal))]))
        }))
}

const STATUSES: &[&str] = &["planned", "active", "paused", "done", "archived"];

/// What the window's project form sends for an edit: every field it always sends, as the project has it now; the
/// fields that are kept when left out (null) are left out.
fn project_input(p: &Project) -> Value {
    json!({
        "clientId": p.client_id, "name": p.name, "key": p.key, "status": p.status, "goalMd": p.goal_md.as_deref().unwrap_or_default().trim_end(),
        "repoPath": p.repo_path.clone().unwrap_or_default(), "repoUrl": p.repo_url.clone().unwrap_or_default(),
        "defaultBranch": p.default_branch, "color": p.color.clone().unwrap_or_else(|| COLOURS[0].0.into()),
        "budgetAmountMinor": p.budget_amount_minor, "budgetHours": p.budget_hours,
    })
}

/// The goal in your editor; closing it without a change saves nothing.
pub fn edit_goal(project_id: &str, ctx: &Ctx) -> Reply {
    let p = match ctx.source.get_project(project_id) {
        Ok(p) => p,
        Err(e) => return Reply::Say(e.0),
    };
    let before = p.goal_md.clone().unwrap_or_default();
    Reply::Write(Write {
        text: before.clone(),
        then: Box::new(move |saved: String, ctx: &Ctx| {
            if saved.trim_end() == before.trim_end() {
                return Reply::Done;
            }
            let mut input = project_input(&p);
            input["goalMd"] = json!(saved.trim_end());
            wrote(ctx.source.save_project(Some(&p.id), input).map(|_| ()), PROJECTS)
        }),
    })
}

/// A project's status, from a list (`s` on its page).
pub fn pick_status(project_id: &str, ctx: &Ctx) -> Reply {
    let p = match ctx.source.get_project(project_id) {
        Ok(p) => p,
        Err(e) => return Reply::Say(e.0),
    };
    let q = one("status", "Status", choices(STATUSES), p.status.clone());
    Reply::Form(Box::new(Form::new(format!("{} status", p.key), vec![q], "Save", "Enter saves · Esc changes nothing", Box::new(move |a: &Answers, ctx: &Ctx| {
        let status = a.one("status").unwrap_or_default();
        if status == p.status || status.is_empty() {
            return Ok(Reply::Done);
        }
        let mut input = project_input(&p);
        input["status"] = json!(status);
        ctx.source.save_project(Some(&p.id), input).map(|_| Reply::Wrote(PROJECTS)).map_err(|e| e.0)
    }))))
}

/// `>project edit`: the window's project form, on its summary: every field with its value now. Enter saves what
/// changed (nothing changed: nothing); another team asks first, as the window does, with what the move does.
pub fn project_edit(project_id: &str, ctx: &Ctx) -> Reply {
    let p = match ctx.source.get_project(project_id) {
        Ok(p) => p,
        Err(e) => return Reply::Say(e.0),
    };
    // the client and the team start at the project's own
    let (client, team) = (p.client_id.clone().unwrap_or_default(), p.team_id.clone().unwrap_or_default());
    let mut questions = vec![
        needed("name", "Name", p.name.clone(), "Give the project a name."),
        Question::new("client", "Client", move |_, ctx: &Ctx| Ask::OneOrNew { items: client_items(ctx), default: Some(client.clone()), new: "New client: ", make: new_client }),
    ];
    if ctx.data.teams.len() > 1 {
        questions.push(Question::new("team", "Team", move |_, ctx: &Ctx| Ask::One { items: team_items(ctx), default: Some(team.clone()), preview: Preview::None }));
    }
    questions.extend([
        one("status", "Status", choices(STATUSES), p.status.clone()),
        one("color", "Colour", colours(), p.color.clone().unwrap_or_else(|| COLOURS[0].0.into())),
        Question::new("folder", "Folder", { let d = p.repo_path.clone().unwrap_or_default(); move |_, _| Ask::Folder { default: d.clone() } }),
        text("link", "Repository", p.repo_url.clone().unwrap_or_default()),
        needed("branch", "Main branch", p.default_branch.clone(), "Give the main branch."),
        one("merge", "Merging", vec![Item::new("you", "you", "You merge", ""), Item::new("chief", "chief", "Chief may merge", " · on GitHub, once QA passed and every check succeeded")], if p.lead_may_merge { "chief" } else { "you" }),
        text("setup", "Setup command", p.worktree_setup.clone().unwrap_or_default()),
        text("runs", "Test runs", p.test_runs_at_once.map(|n| n.to_string()).unwrap_or_default()),
        text("euros", "Budget (€)", p.budget_amount_minor.map(|m| format!("{}", m as f64 / 100.0)).unwrap_or_default()),
        text("hours", "Budget hours", p.budget_hours.map(|h| h.to_string()).unwrap_or_default()),
        long("goal", "Goal", p.goal_md.clone().unwrap_or_default()),
    ]);
    let title = format!("Edit {}", p.name);
    Reply::Form(Box::new(Form::new(title, questions, "Save changes", "Enter saves · Esc changes nothing · ↓ change a field", Box::new(move |a: &Answers, ctx: &Ctx| {
        let mut input = project_input(&p);
        let before = input.clone();
        input["name"] = json!(a.text("name").trim());
        input["clientId"] = json!(a.one("client").filter(|c| !c.is_empty()));
        input["status"] = json!(a.one("status").unwrap_or_else(|| p.status.clone()));
        input["color"] = json!(a.one("color"));
        input["repoPath"] = json!(a.text("folder"));
        input["repoUrl"] = json!(a.text("link"));
        input["defaultBranch"] = json!(a.text("branch"));
        input["goalMd"] = json!(a.text("goal").trim_end());
        input["budgetAmountMinor"] = match opt(a, "euros") {
            None => Value::Null,
            Some(s) => json!((s.replace(',', ".").parse::<f64>().map_err(|_| format!("{s} isn't an amount in euros."))? * 100.0).round() as i64),
        };
        input["budgetHours"] = match opt(a, "hours") {
            None => Value::Null,
            Some(s) => json!(s.replace(',', ".").parse::<f64>().map_err(|_| format!("{s} isn't a number of hours."))?),
        };
        // the fields kept when left out: sent only when they changed
        let merge = a.one("merge").as_deref() == Some("chief");
        if merge != p.lead_may_merge {
            input["leadMayMerge"] = json!(merge);
        }
        if opt(a, "setup") != p.worktree_setup.clone().filter(|s| !s.trim().is_empty()) {
            input["worktreeSetup"] = json!(a.text("setup"));
        }
        let runs = match opt(a, "runs") {
            None => None,
            Some(s) => Some(s.parse::<u32>().ok().filter(|n| (1..=20).contains(n)).ok_or("Test runs at once is a number from 1 to 20, or empty for no limit.")?),
        };
        if runs != p.test_runs_at_once {
            input["testRunsAtOnce"] = json!(runs.unwrap_or(0));
        }
        let team = a.one("team").filter(|t| !t.is_empty());
        let moving = team.is_some() && team != p.team_id;
        if moving {
            input["teamId"] = json!(team);
        }
        if input == before {
            return Ok(Reply::Done);
        }
        if moving {
            let to = team.clone().unwrap_or_default();
            let question = match ctx.source.call("project_team_move", json!({ "id": p.id, "teamId": to })) {
                Ok(m) => move_question(&m),
                Err(e) => return Err(e.0),
            };
            let (id, input) = (p.id.clone(), input.clone());
            return Ok(Reply::Form(Box::new(Form::confirm(question, "Enter moves it · Esc changes nothing", Box::new(move |_: &Answers, ctx: &Ctx| {
                ctx.source.save_project(Some(&id), input.clone()).map(|_| Reply::Wrote(&["projects", "tasks"])).map_err(|e| e.0)
            })))));
        }
        ctx.source.save_project(Some(&p.id), input).map(|_| Reply::Wrote(PROJECTS)).map_err(|e| e.0)
    })).at_summary()))
}

/// The window's question before a project moves to another team (`moveQuestion`).
fn move_question(m: &Value) -> String {
    let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (project, from, to) = (s("project"), s("from"), s("to"));
    let ask = format!("Move {project} to {to}?");
    match m.get("cards").and_then(Value::as_i64).unwrap_or(0) {
        0 => format!("{ask} It has no cards yet."),
        1 => format!("{ask} Its 1 card goes to the column of the same kind, and {from}'s agents are taken off it."),
        n => format!("{ask} Its {n} cards go to the columns of the same kind, and {from}'s agents are taken off them."),
    }
}

// ---- clients ----

/// The window's client fields, in its form's order: each starts with `c`'s value (a new client's defaults without one).
fn client_questions(c: Option<&Client>) -> Vec<Question> {
    let v = |f: fn(&Client) -> Option<String>| c.and_then(f).unwrap_or_default();
    vec![
        needed("name", "Name", c.map(|c| c.name.clone()).unwrap_or_default(), "Give the client a name."),
        text("legal", "Legal name", v(|c| c.legal_name.clone())),
        one("kind", "Type", vec![Item::new("company", "company", "Company", ""), Item::new("person", "person", "Person", "")], c.map(|c| c.kind.clone()).unwrap_or_else(|| "company".into())),
        one("status", "Status", choices(&["lead", "active", "inactive"]), c.map(|c| c.status.clone()).unwrap_or_else(|| "active".into())),
        text("coc", "KvK-nummer", v(|c| c.coc_number.clone())),
        text("vat", "BTW-nummer", v(|c| c.vat_number.clone())),
        text("iban", "IBAN", v(|c| c.iban.clone())),
        text("terms", "Payment terms", c.map(|c| c.payment_terms_days.map(|d| d.to_string()).unwrap_or_default()).unwrap_or_else(|| "30".into())),
        text("email", "Email", v(|c| c.email.clone())),
        text("phone", "Phone", v(|c| c.phone.clone())),
        text("website", "Website", v(|c| c.website.clone())),
        text("street", "Street", v(|c| c.street.clone())),
        text("postal", "Postal code", v(|c| c.postal_code.clone())),
        text("city", "City", v(|c| c.city.clone())),
        text("country", "Country", c.map(|c| c.country.clone().unwrap_or_default()).unwrap_or_else(|| "NL".into())),
        long("notes", "Notes", v(|c| c.notes_md.clone())),
    ]
}

/// The window's `ClientInput` from the answers (as its form sends them: "" for an empty field).
fn client_input(a: &Answers) -> Result<ClientInput, String> {
    let s = |k: &str| Some(a.text(k).trim().to_string());
    let terms = match opt(a, "terms") {
        None => None,
        Some(t) => Some(t.parse::<i64>().map_err(|_| format!("Payment terms are a number of days, not {t}."))?),
    };
    Ok(ClientInput {
        name: a.text("name").trim().to_string(),
        legal_name: s("legal"),
        kind: a.one("kind"),
        vat_number: s("vat"),
        coc_number: s("coc"),
        iban: s("iban"),
        email: s("email"),
        phone: s("phone"),
        website: s("website"),
        street: s("street"),
        postal_code: s("postal"),
        city: s("city"),
        country: s("country"),
        payment_terms_days: terms,
        status: a.one("status"),
        notes_md: Some(a.text("notes").trim_end().to_string()),
    })
}

/// `>client add`: the name, then each of the window's client fields (Enter skips one), a summary; Enter creates the
/// client and opens it.
pub fn client_add() -> Form {
    Form::new("New client", client_questions(None), "Create the client", "Enter creates the client · Esc makes nothing · ↓ change an answer",
        Box::new(|a: &Answers, ctx: &Ctx| {
            let input = client_input(a)?;
            if input.name.is_empty() {
                return Err("Give the client a name.".into());
            }
            let id = ctx.source.save_client(None, &input).map_err(|e| e.0)?;
            Ok(Reply::All(vec![Reply::Wrote(CLIENTS), Reply::Open(Route::item("client", id))]))
        }))
}

/// `>client edit`: every field of the window's client form with its value now; Enter saves (nothing changed: nothing).
pub fn client_edit(client_id: &str, ctx: &Ctx) -> Reply {
    let c = match ctx.source.get_client(client_id) {
        Ok(c) => c,
        Err(e) => return Reply::Say(e.0),
    };
    let questions = client_questions(Some(&c));
    let title = format!("Edit {}", c.name);
    Reply::Form(Box::new(Form::new(title, questions, "Save changes", "Enter saves · Esc changes nothing · ↓ change a field", Box::new(move |a: &Answers, ctx: &Ctx| {
        let input = client_input(a)?;
        if input.name.is_empty() {
            return Err("Give the client a name.".into());
        }
        let before = {
            let mut b = Answers::default();
            for (k, v) in [("name", c.name.clone()), ("legal", c.legal_name.clone().unwrap_or_default()), ("coc", c.coc_number.clone().unwrap_or_default()),
                ("vat", c.vat_number.clone().unwrap_or_default()), ("iban", c.iban.clone().unwrap_or_default()),
                ("terms", c.payment_terms_days.map(|d| d.to_string()).unwrap_or_default()), ("email", c.email.clone().unwrap_or_default()),
                ("phone", c.phone.clone().unwrap_or_default()), ("website", c.website.clone().unwrap_or_default()), ("street", c.street.clone().unwrap_or_default()),
                ("postal", c.postal_code.clone().unwrap_or_default()), ("city", c.city.clone().unwrap_or_default()), ("country", c.country.clone().unwrap_or_default()),
                ("notes", c.notes_md.clone().unwrap_or_default())]
            {
                b.set(k, crate::form::Value::Text(v), String::new());
            }
            b.set("kind", crate::form::Value::One(Some(c.kind.clone())), String::new());
            b.set("status", crate::form::Value::One(Some(c.status.clone())), String::new());
            client_input(&b)?
        };
        if serde_json::to_value(&input).ok() == serde_json::to_value(&before).ok() {
            return Ok(Reply::Done);
        }
        ctx.source.save_client(Some(&c.id), &input).map(|_| Reply::Wrote(CLIENTS)).map_err(|e| e.0)
    })).at_summary()))
}

/// A client's notes in your editor; closing it without a change saves nothing.
pub fn edit_notes(client_id: &str, ctx: &Ctx) -> Reply {
    let c = match ctx.source.get_client(client_id) {
        Ok(c) => c,
        Err(e) => return Reply::Say(e.0),
    };
    let before = c.notes_md.clone().unwrap_or_default();
    Reply::Write(Write {
        text: before.clone(),
        then: Box::new(move |saved: String, ctx: &Ctx| {
            if saved.trim_end() == before.trim_end() {
                return Reply::Done;
            }
            let mut input = client_as_input(&c);
            input.notes_md = Some(saved.trim_end().to_string());
            wrote(ctx.source.save_client(Some(&c.id), &input).map(|_| ()), CLIENTS)
        }),
    })
}

/// The window's `toInput(client)`.
fn client_as_input(c: &Client) -> ClientInput {
    let s = |v: &Option<String>| Some(v.clone().unwrap_or_default());
    ClientInput {
        name: c.name.clone(),
        legal_name: s(&c.legal_name),
        kind: Some(c.kind.clone()),
        vat_number: s(&c.vat_number),
        coc_number: s(&c.coc_number),
        iban: s(&c.iban),
        email: s(&c.email),
        phone: s(&c.phone),
        website: s(&c.website),
        street: s(&c.street),
        postal_code: s(&c.postal_code),
        city: s(&c.city),
        country: s(&c.country),
        payment_terms_days: c.payment_terms_days,
        status: Some(c.status.clone()),
        notes_md: s(&c.notes_md),
    }
}

/// A contact at a client: a new one (`contact` None; the first is the primary one) or a change, as the window's
/// contact form; Enter saves.
pub fn contact_form(client_id: &str, contact: Option<Contact>, first: bool) -> Form {
    let c = contact.clone().unwrap_or(Contact { client_id: client_id.to_string(), is_primary: first, ..Contact::default() });
    let questions = vec![
        needed("name", "Name", c.name.clone(), "Give the contact a name."),
        text("role", "Role", c.role.clone().unwrap_or_default()),
        text("email", "Email", c.email.clone().unwrap_or_default()),
        text("phone", "Phone", c.phone.clone().unwrap_or_default()),
        one("primary", "Primary", vec![Item::new("yes", "yes", "Yes", " · the main contact for this client"), Item::new("no", "no", "No", "")], if c.is_primary { "yes" } else { "no" }),
    ];
    let editing = contact.is_some();
    let (title, done) = if editing { (format!("Edit {}", c.name), "Save changes") } else { ("Add contact".to_string(), "Add the contact") };
    let keys = if editing { "Enter saves · Esc changes nothing · ↓ change a field" } else { "Enter adds the contact · Esc adds nothing · ↓ change an answer" };
    let form = Form::new(title, questions, done, keys, Box::new(move |a: &Answers, ctx: &Ctx| {
        let s = |k: &str| opt(a, k);
        let new = Contact { name: a.text("name").trim().to_string(), role: s("role"), email: s("email"), phone: s("phone"), is_primary: a.one("primary").as_deref() == Some("yes"), ..c.clone() };
        if new.name.is_empty() {
            return Err("Give the contact a name.".into());
        }
        let same = |x: &Contact| (x.name.clone(), x.role.clone().filter(|s| !s.is_empty()), x.email.clone().filter(|s| !s.is_empty()), x.phone.clone().filter(|s| !s.is_empty()), x.is_primary);
        if editing && same(&new) == same(&c) {
            return Ok(Reply::Done);
        }
        ctx.source.save_contact(&new).map(|_| Reply::Wrote(CONTACTS)).map_err(|e| e.0)
    }));
    if editing { form.at_summary() } else { form }
}

/// Removes a contact after you say yes (the window's Remove contact); `next` becomes the primary one when it was.
pub fn remove_contact(contact: &Contact, next: Option<String>) -> Reply {
    let mut question = format!("Remove {} from this client?", contact.name);
    if contact.is_primary && let Some(n) = next {
        question.push_str(&format!(" {n} becomes the primary contact."));
    }
    let id = contact.id.clone();
    Reply::Form(Box::new(Form::confirm(question, "Enter removes the contact · Esc keeps it", Box::new(move |_: &Answers, ctx: &Ctx| {
        ctx.source.remove_contact(&id).map(|_| Reply::Wrote(CONTACTS)).map_err(|e| e.0)
    }))))
}

// ---- agents ----

/// The roles the window's agent form offers.
pub const ROLES: &[&str] = &["lead", "frontend", "backend", "design", "qa", "devops"];

/// A role's name as the window shows it: lead is Chief, qa QA, devops DevOps.
pub fn role_label(role: &str) -> String {
    match role {
        "lead" => "Chief".into(),
        "qa" => "QA".into(),
        "devops" => "DevOps".into(),
        r => cap(r),
    }
}

/// The permission modes of a kind of CLI, with what each does (the window's `PERMISSIONS`).
fn modes(kind: &str) -> &'static [(&'static str, &'static str)] {
    match kind {
        "codex" => &[
            ("workspace-write", "Edits files and runs commands in Codex's sandbox: it writes only the worktree and the repository's git folder, and may use the network. Recommended."),
            ("read-only", "Reads and plans only; changes nothing."),
            ("danger-full-access", "No sandbox: runs anything without asking. Only for a sandboxed machine."),
        ],
        "gemini" => &[
            ("auto_edit", "Edits files freely; runs only the commands allowed below. Recommended."),
            ("yolo", "Runs anything without asking. Only for a sandboxed machine."),
            ("plan", "Reads and plans only; changes nothing."),
            ("default", "Asks for every action; a background agent can't answer, so most actions are refused."),
        ],
        "other" => &[],
        _ => &[
            ("acceptEdits", "Edits files freely; runs only the commands allowed below. Recommended."),
            ("dontAsk", "Never asks; anything not allowed below is refused."),
            ("auto", "Claude decides what is safe to run on its own."),
            ("plan", "Plans only; changes nothing."),
            ("manual", "Asks for every action; a background agent can't answer, so most actions are refused."),
            ("bypassPermissions", "Runs anything without asking. Only for a sandboxed machine."),
        ],
    }
}

/// What a permission mode lets an agent on a kind of CLI do (the window's texts).
pub fn mode_what(kind: &str, mode: &str) -> Option<&'static str> {
    modes(kind).iter().find(|(k, _)| *k == mode).map(|(_, what)| *what)
}

/// The modes that run anything without asking (the window's `RISKY`).
const RISKY: &[&str] = &["bypassPermissions", "danger-full-access", "yolo"];

/// Effort levels per kind of CLI, lowest first.
fn efforts(kind: &str) -> &'static [&'static str] {
    match kind {
        "claude_code" => &["low", "medium", "high", "xhigh", "max"],
        "codex" => &["minimal", "low", "medium", "high", "xhigh"],
        _ => &[],
    }
}

/// The kind of the CLI `id` (claude_code when it isn't listed).
pub fn kind_of(id: &str, clis: &[crate::model::Cli]) -> String {
    clis.iter().find(|c| c.id == id).map(|c| c.kind.clone()).unwrap_or_else(|| "claude_code".into())
}

/// "$12.50" → 12_500_000 micros; empty: no budget.
fn budget_micros(s: &str) -> Result<Option<i64>, String> {
    let s = s.trim().trim_start_matches('$').replace(',', ".");
    if s.is_empty() {
        return Ok(None);
    }
    s.parse::<f64>().ok().filter(|v| *v >= 0.0).map(|v| Some((v * 1_000_000.0).round() as i64)).ok_or_else(|| format!("{s} isn't an amount in dollars."))
}

pub fn dollars(micros: Option<i64>) -> String {
    match micros {
        Some(m) if m % 1_000_000 == 0 => format!("{}", m / 1_000_000),
        Some(m) => format!("{:.2}", m as f64 / 1_000_000.0),
        None => String::new(),
    }
}

/// The allowed commands, one per line.
fn tools(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// What the window's agent form sends for an edit, from the agent as it is (`inputFrom(draftFrom(agent))`), with what
/// it leaves as it is left out.
fn agent_input(m: &Member) -> Value {
    json!({
        "name": m.name, "roleKey": m.role_key, "model": m.model.clone().filter(|s| !s.trim().is_empty()),
        "instructionsMd": m.instructions_md.as_deref().map(str::trim_end).filter(|s| !s.trim().is_empty()),
        "permissionMode": m.permission_mode.clone().unwrap_or_else(|| "acceptEdits".into()), "allowedTools": m.allowed_tools,
        "budgetUsdMicros": m.budget_usd_micros, "adapter": m.adapter.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "claude_code".into()),
        "effort": m.effort.clone().filter(|s| !s.is_empty()), "maxRuns": m.max_runs,
    })
}

/// What an agent's change allows it that it couldn't before: a mode that runs anything, new allowed commands. None: it
/// widens nothing.
fn widens(name: &str, before: &Value, after: &Value) -> Option<String> {
    let mode = |v: &Value| v["permissionMode"].as_str().unwrap_or("").to_string();
    let list = |v: &Value| v["allowedTools"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default();
    let (old, new) = (list(before), list(after));
    let added: Vec<String> = new.into_iter().filter(|t| !old.contains(t)).collect();
    let risky = RISKY.contains(&mode(after).as_str()) && mode(after) != mode(before);
    let mut parts = Vec::new();
    if risky {
        parts.push(format!("run anything without asking ({})", mode(after)));
    }
    match added.len() {
        0 => {}
        1 => parts.push(format!("run {}", added[0])),
        2 => parts.push(format!("run {} and {}", added[0], added[1])),
        n => parts.push(format!("run {}, {} and {} more", added[0], added[1], n - 2)),
    }
    (!parts.is_empty()).then(|| format!("Let {name} {}?", parts.join(", and ")))
}

/// `>agent edit`: the window's agent form, on its summary: name, model, effort, cards at once, monthly budget, Runs on,
/// permission mode, allowed commands and instructions (both in your editor), each with its value now. Enter saves
/// (nothing changed: nothing); what widens what the agent may run asks first.
pub fn agent_edit(agent_id: &str, ctx: &Ctx) -> Reply {
    let m = match ctx.source.get_agent(agent_id) {
        Ok(m) => m,
        Err(e) => return Reply::Say(e.0),
    };
    let clis = ctx.source.list_clis().unwrap_or_default();
    let cli = m.adapter.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "claude_code".into());
    let kind = kind_of(&cli, &clis);
    let mut cli_items: Vec<Item> = clis.iter().map(|c| Item::new(c.id.clone(), c.name.clone(), c.name.clone(), "")).collect();
    if !cli_items.iter().any(|it| it.id == cli) {
        cli_items.push(Item::new(cli.clone(), cli.clone(), if cli == "claude_code" { "Claude Code".to_string() } else { format!("{cli} (missing)") }, ""));
    }
    let mode = m.permission_mode.clone().unwrap_or_else(|| "acceptEdits".into());
    let mut mode_items: Vec<Item> = modes(&kind).iter().map(|(k, what)| Item::new(*k, *k, *k, format!(" · {what}"))).collect();
    if !mode_items.iter().any(|it| it.id == mode) {
        mode_items.push(Item::new(mode.clone(), mode.clone(), format!("{mode} (not offered)"), ""));
    }
    let mut effort_items = vec![Item::new("", "default", "Default", " · the CLI's own")];
    effort_items.extend(efforts(&kind).iter().map(|e| Item::new(*e, *e, cap(e), "")));
    let questions = vec![
        needed("name", "Name", m.name.clone(), "Give the agent a name."),
        text("model", "Model", m.model.clone().unwrap_or_default()),
        one("effort", "Effort", effort_items, m.effort.clone().unwrap_or_default()),
        text("runs", "Cards at once", m.max_runs.to_string()),
        text("budget", "Budget ($)", dollars(m.budget_usd_micros)),
        one("cli", "Runs on", cli_items, cli),
        one("mode", "Permissions", mode_items, mode),
        long("tools", "Commands", m.allowed_tools.join("\n")),
        long("instructions", "Instructions", m.instructions_md.clone().unwrap_or_default()),
    ];
    let title = format!("{} settings", m.name);
    Reply::Form(Box::new(Form::new(title, questions, "Save changes", "Enter saves · Esc changes nothing · ↓ change a setting", Box::new(move |a: &Answers, ctx: &Ctx| {
        let before = agent_input(&m);
        let mut input = before.clone();
        input["name"] = json!(a.text("name").trim());
        input["model"] = json!(opt(a, "model"));
        input["effort"] = json!(a.one("effort").filter(|e| !e.is_empty()));
        let runs = a.text("runs").trim().parse::<i64>().ok().filter(|n| (1..=10).contains(n)).ok_or("Cards at once is a number from 1 to 10.")?;
        input["maxRuns"] = json!(runs);
        input["budgetUsdMicros"] = json!(budget_micros(&a.text("budget"))?);
        input["adapter"] = json!(a.one("cli").unwrap_or_else(|| "claude_code".into()));
        input["permissionMode"] = json!(a.one("mode"));
        input["allowedTools"] = json!(tools(&a.text("tools")));
        input["instructionsMd"] = json!(Some(a.text("instructions").trim_end().to_string()).filter(|s| !s.trim().is_empty()));
        if input == before {
            return Ok(Reply::Done);
        }
        let id = m.actor_id.clone();
        let save = {
            let (id, input) = (id.clone(), input.clone());
            move |ctx: &Ctx| ctx.source.update_agent(&id, input.clone()).map(|_| Reply::Wrote(AGENTS)).map_err(|e| e.0)
        };
        match widens(&m.name, &before, &input) {
            Some(question) => Ok(Reply::Form(Box::new(Form::confirm(question, "Enter saves · Esc changes nothing", Box::new(move |_: &Answers, ctx: &Ctx| save(ctx)))))),
            None => save(ctx),
        }
    })).at_summary()))
}

/// An agent's instructions in your editor (`I` on its page); closing it without a change saves nothing.
pub fn edit_instructions(agent_id: &str, ctx: &Ctx) -> Reply {
    let m = match ctx.source.get_agent(agent_id) {
        Ok(m) => m,
        Err(e) => return Reply::Say(e.0),
    };
    let before = m.instructions_md.clone().unwrap_or_default();
    Reply::Write(Write {
        text: before.clone(),
        then: Box::new(move |saved: String, ctx: &Ctx| {
            if saved.trim_end() == before.trim_end() {
                return Reply::Done;
            }
            let mut input = agent_input(&m);
            input["instructionsMd"] = json!(Some(saved.trim_end().to_string()).filter(|s| !s.trim().is_empty()));
            wrote(ctx.source.update_agent(&m.actor_id, input), AGENTS)
        }),
    })
}

/// Pause or Resume (`set_agent_status`).
pub fn pause(agent_id: &str, paused: bool, ctx: &Ctx) -> Reply {
    let m = match ctx.source.get_agent(agent_id) {
        Ok(m) => m,
        Err(e) => return Reply::Say(e.0),
    };
    if paused && m.status == "paused" {
        return Reply::Say(format!("{} is paused already.", m.name));
    }
    if !paused && m.status == "active" {
        return Reply::Say(format!("{} isn't paused.", m.name));
    }
    wrote(ctx.source.set_agent_status(&m.actor_id, if paused { "paused" } else { "active" }), AGENTS)
}

/// `>agent add`: a new agent from a role: the team (with more than one: the board's), the role, its name, the CLI it
/// runs on; the summary adds the permission mode (the CLI's recommended one), cards at once (1) and the budget (none).
/// Enter adds it with its role's instructions and allowed commands (`role_template`, `role_tools`), as the window's
/// form starts a new agent, and opens it.
pub fn agent_add(about: &About, ctx: &Ctx) -> Form {
    let mut questions = Vec::new();
    if ctx.data.teams.len() > 1 {
        let board = about.team.clone().or_else(|| ctx.data.teams.first().map(|t| t.id.clone())).unwrap_or_default();
        questions.push(Question::new("team", "Team", move |_, ctx: &Ctx| Ask::One { items: team_items(ctx), default: Some(board.clone()), preview: Preview::None }));
    }
    let roles: Vec<Item> = ROLES.iter().map(|r| Item::new(*r, *r, role_label(r), "")).collect();
    questions.push(one("role", "Role", roles, "frontend"));
    questions.push(Question::new("name", "Name", |a: &Answers, _: &Ctx| {
        let role = a.one("role").unwrap_or_default();
        let default = if role == "lead" { "Chief".to_string() } else { format!("{} Agent", role_label(&role)) };
        Ask::Text { default, need: Some("Give the agent a name."), editor: false }
    }));
    let clis = ctx.source.list_clis().unwrap_or_default();
    let mut cli_items: Vec<Item> = clis.iter().map(|c| Item::new(c.id.clone(), c.name.clone(), c.name.clone(), "")).collect();
    if cli_items.is_empty() {
        cli_items.push(Item::new("claude_code", "claude_code", "Claude Code", ""));
    }
    questions.push(one("cli", "Runs on", cli_items, "claude_code"));
    questions.push(Question::new("mode", "Permissions", move |a: &Answers, _: &Ctx| {
        let kind = kind_of(&a.one("cli").unwrap_or_default(), &clis);
        let items: Vec<Item> = modes(&kind).iter().map(|(k, what)| Item::new(*k, *k, *k, format!(" · {what}"))).collect();
        Ask::One { default: items.first().map(|it| it.id.clone()), items, preview: Preview::None }
    }).later());
    questions.push(text("runs", "Cards at once", "1").later());
    questions.push(text("budget", "Budget ($)", "").later());
    Form::new("New agent", questions, "Add the agent", "Enter adds the agent · Esc adds nothing · ↓ change an answer",
        Box::new(|a: &Answers, ctx: &Ctx| {
            let name = a.text("name").trim().to_string();
            if name.is_empty() {
                return Err("Give the agent a name.".into());
            }
            let role = a.one("role").unwrap_or_else(|| "frontend".into());
            let team = match a.one("team").or_else(|| ctx.data.teams.first().map(|t| t.id.clone())) {
                Some(t) => t,
                None => ctx.source.get_team(None).map(|t| t.id).map_err(|e| e.0)?,
            };
            let runs = a.text("runs").trim().parse::<i64>().ok().filter(|n| (1..=10).contains(n)).ok_or("Cards at once is a number from 1 to 10.")?;
            let instructions = ctx.source.role_template(&role).unwrap_or_default();
            let allowed = ctx.source.role_tools(&role).unwrap_or_default();
            let mode = a.one("mode").unwrap_or_else(|| "acceptEdits".into());
            let input = json!({
                "name": name, "roleKey": role, "model": null, "instructionsMd": Some(instructions).filter(|s| !s.trim().is_empty()),
                "permissionMode": mode, "allowedTools": allowed, "budgetUsdMicros": budget_micros(&a.text("budget"))?,
                "adapter": a.one("cli").unwrap_or_else(|| "claude_code".into()), "chatEnabled": false, "effort": null, "maxRuns": runs,
                "boardCheckMinutes": 0, "folders": [], "useMemory": true, "sharesMemoryWith": "",
            });
            let add = move |ctx: &Ctx| -> Result<Reply, String> {
                let id = ctx.source.add_agent(&team, input.clone()).map_err(|e| e.0)?;
                Ok(Reply::All(vec![Reply::Wrote(AGENTS), Reply::Open(Route::item("agent", id))]))
            };
            if RISKY.contains(&mode.as_str()) {
                let q = format!("Let {name} run anything without asking ({mode})?");
                return Ok(Reply::Form(Box::new(Form::confirm(q, "Enter adds the agent · Esc adds nothing", Box::new(move |_: &Answers, ctx: &Ctx| add(ctx))))));
            }
            add(ctx)
        }))
}

// ---- a team's columns ----

/// The categories whose columns take no agents and are never Auto (the window's `takesAgents`).
pub fn takes_agents(category: &str) -> bool {
    !matches!(category, "backlog" | "review" | "done" | "cancelled")
}

/// The command the column lists send to the Team view (`Reply::Act`), which does the write with the source.
fn to_teams(command: &'static str, arg: String) -> Reply {
    Reply::Act(Act { view: "teams", card: None, command, arg: Some(arg) })
}

/// A column's agents, the team's agents each with ✓ when it is on the column: Enter takes or leaves the one it is on
/// (`add_column_agent`, `remove_column_agent`) and the list stays; the first row, Done, closes it.
pub fn column_agents(team: &Team, state_id: &str, at: Option<String>) -> Reply {
    let Some(s) = team.states.iter().find(|s| s.id == state_id) else { return Reply::Done };
    if !takes_agents(&s.category) {
        return Reply::Say(format!("{} takes no agents.", s.name));
    }
    let agents: Vec<&Member> = team.members.iter().filter(|m| m.kind == "agent" && m.status != "archived").collect();
    if agents.is_empty() {
        return Reply::Say(format!("{} has no agents yet: >agent add adds one.", team.name));
    }
    let names: Vec<String> = s.agent_ids.iter().filter_map(|id| team.member(id)).map(|m| m.name.clone()).collect();
    let now = if names.is_empty() { " · none on it".to_string() } else { format!(" · {}", names.join(", ")) };
    let mut rows = vec![Item::new("", "done", "Done", now)];
    rows.extend(agents.iter().map(|m| {
        let mark = if s.agent_ids.contains(&m.actor_id) { "✓ " } else { "  " };
        Item::new(m.actor_id.clone(), m.name.clone(), format!("{mark}{}", m.name), format!(" · {}{}", role_label(&m.role_key), if m.status == "paused" { " · paused" } else { "" }))
    }));
    let (team_id, state) = (team.id.clone(), s.id.clone());
    Reply::Pick(Box::new(Pick {
        title: format!("Agents on {}", s.name),
        prompt: ">team columns ".into(),
        finder: Finder::new(rows).first_last_when_typed(),
        then: Box::new(move |it: &Item| if it.id.is_empty() { Reply::Done } else { to_teams("column-agent", format!("{team_id}/{state}/{}", it.id)) }),
        preview: Preview::None,
        at,
    }))
}

/// `column-agent`: takes the agent off the column when it is on it, else puts it on; then the list again, on that agent.
pub fn toggle_agent(arg: &str, ctx: &Ctx) -> Reply {
    let mut parts = arg.splitn(3, '/');
    let (Some(team_id), Some(state_id), Some(agent_id)) = (parts.next(), parts.next(), parts.next()) else { return Reply::Done };
    let team = match ctx.source.get_team(Some(team_id)) {
        Ok(t) => t,
        Err(e) => return Reply::Say(e.0),
    };
    let on = team.states.iter().find(|s| s.id == state_id).is_some_and(|s| s.agent_ids.iter().any(|a| a == agent_id));
    let done = if on { ctx.source.remove_column_agent(state_id, agent_id) } else { ctx.source.add_column_agent(state_id, agent_id) };
    if let Err(e) = done {
        return Reply::Say(e.0);
    }
    match ctx.source.get_team(Some(team_id)) {
        Ok(team) => Reply::All(vec![Reply::Wrote(COLUMNS), column_agents(&team, state_id, Some(agent_id.to_string()))]),
        Err(_) => Reply::Wrote(COLUMNS),
    }
}

/// Auto or Manual for a column (`set_column`): Auto needs a next column, as Hersir says when it refuses.
pub fn set_auto(state_id: &str, auto: bool, ctx: &Ctx) -> Reply {
    wrote(ctx.source.set_column(state_id, json!({ "auto": auto })), COLUMNS)
}

/// A column's next column, from a list (the first row: none). Review's is where merged cards go.
pub fn pick_next(team: &Team, state_id: &str) -> Reply {
    let Some(s) = team.states.iter().find(|s| s.id == state_id) else { return Reply::Done };
    if !takes_agents(&s.category) && s.category != "review" {
        return Reply::Say(format!("{} has no next column.", s.name));
    }
    let review = s.category == "review";
    let mut items = vec![Item::new("", "none", if review { "Not set" } else { "None" }, "")];
    items.extend(team.columns().into_iter().filter(|x| x.id != s.id).map(|x| Item::new(x.id.clone(), x.name.clone(), x.name.clone(), "")));
    let state = s.id.clone();
    Reply::Pick(Box::new(Pick {
        title: if review { format!("Merged cards from {} go to", s.name) } else { format!("After {}, cards go to", s.name) },
        prompt: ">team columns ".into(),
        finder: Finder::new(items),
        then: Box::new(move |it: &Item| to_teams("column-next", format!("{state}/{}", it.id))),
        preview: Preview::None,
        at: Some(s.next_state_id.clone().unwrap_or_default()),
    }))
}

/// `column-next`: the column's next column ("" clears it).
pub fn set_next(arg: &str, ctx: &Ctx) -> Reply {
    let Some((state_id, next)) = arg.split_once('/') else { return Reply::Done };
    wrote(ctx.source.set_column(state_id, json!({ "nextStateId": next })), COLUMNS)
}

/// Renames a column (`rename_state`): one line, Enter saves (unchanged: nothing).
pub fn rename_column(team: &Team, state_id: &str) -> Reply {
    let Some(s) = team.states.iter().find(|s| s.id == state_id) else { return Reply::Done };
    let (id, old) = (s.id.clone(), s.name.clone());
    let q = needed("name", "Name", old.clone(), "Give the column a name.");
    Reply::Form(Box::new(Form::new(format!("Rename {old}"), vec![q], "Save", "Enter saves · Esc changes nothing", Box::new(move |a: &Answers, ctx: &Ctx| {
        let new = a.text("name").trim().to_string();
        if new == old {
            return Ok(Reply::Done);
        }
        ctx.source.rename_state(&id, &new).map(|_| Reply::Wrote(COLUMNS)).map_err(|e| e.0)
    }))))
}

// ---- people and labels ----

/// `>person add`: the name (it becomes their @handle) and the email; Enter adds them (`add_user`).
pub fn person_add() -> Form {
    let questions = vec![needed("name", "Name", "", "Give the person a name."), text("email", "Email", "")];
    Form::new("Add person", questions, "Add the person", "Enter adds the person · Esc adds nothing · ↓ change an answer", Box::new(|a: &Answers, ctx: &Ctx| {
        let name = a.text("name").trim().to_string();
        if name.is_empty() {
            return Err("Give the person a name.".into());
        }
        ctx.source.add_user(&name, opt(a, "email").as_deref()).map(|_| Reply::Wrote(PEOPLE)).map_err(|e| e.0)
    }))
}

/// `>label add`: the name, and its colour (the first of the palette no label has yet, as the window); Enter adds it.
pub fn label_add(ctx: &Ctx) -> Form {
    let used: Vec<String> = ctx.source.list_labels().unwrap_or_default().into_iter().filter_map(|l| l.color.map(|c| c.to_lowercase())).collect();
    let next = COLOURS.iter().find(|(c, _)| !used.contains(&c.to_string())).map(|(c, _)| *c).unwrap_or(COLOURS[used.len() % COLOURS.len()].0);
    let questions = vec![needed("name", "Name", "", "Give the label a name."), one("color", "Colour", colours(), next).later()];
    Form::new("New label", questions, "Add the label", "Enter adds the label · Esc adds nothing · ↓ change an answer", Box::new(|a: &Answers, ctx: &Ctx| {
        let name = a.text("name").trim().to_string();
        if name.is_empty() {
            return Err("Give the label a name.".into());
        }
        ctx.source.save_label(None, &name, a.one("color").as_deref()).map(|_| Reply::Wrote(LABELS)).map_err(|e| e.0)
    }))
}

/// A label's name or colour (`save_label`; a name in use is refused).
pub fn label_edit(id: &str, name: &str, color: Option<&str>) -> Reply {
    let (id, old_name, old_color) = (id.to_string(), name.to_string(), color.map(str::to_string));
    let questions = vec![
        needed("name", "Name", old_name.clone(), "Give the label a name."),
        one("color", "Colour", colours(), old_color.clone().unwrap_or_default()),
    ];
    Reply::Form(Box::new(Form::new(format!("Edit {old_name}"), questions, "Save changes", "Enter saves · Esc changes nothing · ↓ change a field", Box::new(move |a: &Answers, ctx: &Ctx| {
        let name = a.text("name").trim().to_string();
        let color = a.one("color").filter(|c| !c.is_empty());
        if name == old_name && color == old_color {
            return Ok(Reply::Done);
        }
        ctx.source.save_label(Some(&id), &name, color.as_deref()).map(|_| Reply::Wrote(LABELS)).map_err(|e| e.0)
    })).at_summary()))
}

/// A write's answer: what it changed loads again, or Hersir's sentence.
fn wrote(answer: crate::source::Answer<()>, tables: &'static [&'static str]) -> Reply {
    match answer {
        Ok(()) => Reply::Wrote(tables),
        Err(e) => Reply::Say(e.0),
    }
}
