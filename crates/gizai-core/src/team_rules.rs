//! HT-113: team rules. One short text per team that every Coordinator of the team, and the Chief, gets with each turn, board
//! check and look at a question, under the heading "Team rules" (`block`, `for_project`, `for_chief`). It is a team setting
//! (`settings`, key `team_rules:<team id>`), so it needs no migration, and it is at most 3,000 characters (`MAX_CHARS`): a
//! longer text is refused with the reason (`too_long`), so it doesn't grow into the Memory HT-89 took out of the prompts.
//!
//! You edit it in Settings → Team; the Chief changes it with its tool set_team_rules. Hersir changes no agent's instructions.
//!
//! At the first start with it (`first_text`), a team whose text is empty gets, once: the section `## Team rules…` of the first
//! of its Coordinators' instructions that has one, word for word without its heading line; else the notes in `Standards/`
//! (or `Chief/Archive/Standards/`), each under its title, within the limit; else nothing. A setting (`FIRST_TEXT`) records that
//! it ran, so a later start changes nothing.
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::{Db, Writer};
use crate::{Error, Result, ids, settings};

/// The longest team rules may be, in characters.
pub const MAX_CHARS: usize = 3_000;

/// The heading the team rules go under in a prompt (`block`).
pub const HEADING: &str = "## Team rules";

/// The settings key a team's rules are kept under is this, then the team's id (`key`).
pub const KEY_PREFIX: &str = "team_rules:";

/// The setting that records that the first text was put in (`first_text`): later starts change nothing.
pub const FIRST_TEXT: &str = "team_rules_first_text";

/// The heading a Coordinator's instructions start their team rules section with, at the start of a line (`section`). What
/// follows it on that line (like ` (Jefsev, 15 Dec 2026)`) is part of the heading.
pub const SECTION: &str = "## Team rules";

/// The folders whose notes are the first text when no Coordinator has a section (`first_text`), live ones first.
pub const STANDARDS: [&str; 2] = ["Standards/", "Chief/Archive/Standards/"];

/// A team's rules, as Settings → Team shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamRules {
    pub team_id: String,
    pub team_name: String,
    pub text: String,
    /// Its length in characters.
    pub chars: usize,
    /// The most it may have (`MAX_CHARS`).
    pub max: usize,
}

fn key(team_id: &str) -> String {
    format!("{KEY_PREFIX}{team_id}")
}

/// A text's length as the limit counts it: in characters.
pub fn chars(text: &str) -> usize {
    text.chars().count()
}

/// A text as it is kept: Windows line ends as `\n`, without blank lines or spaces around it.
pub fn tidy(text: &str) -> String {
    text.replace("\r\n", "\n").trim().to_string()
}

/// `n` with a comma between each group of three digits, like 3,000.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Why `text` can't be the team rules: it is over `MAX_CHARS`. None when it fits.
pub fn too_long(text: &str) -> Option<String> {
    let n = chars(text);
    (n > MAX_CHARS).then(|| format!("Team rules are at most {} characters, and this text has {}: make it shorter.", thousands(MAX_CHARS),
                                    thousands(n)))
}

fn team_name_in(c: &Connection, team_id: &str) -> Result<String> {
    c.query_row("SELECT name FROM teams WHERE id=?1 AND deleted_at IS NULL", [team_id], |r| r.get(0)).optional()?
        .ok_or_else(|| Error::NotFound(format!("team {team_id}")))
}

/// The team rules of `team_id` (empty when it has none), on a connection that is open already.
pub(crate) fn text_in(c: &Connection, team_id: &str) -> Result<String> {
    Ok(settings::get_in::<String>(c, &key(team_id))?.unwrap_or_default())
}

fn rules_in(c: &Connection, team_id: &str) -> Result<TeamRules> {
    let team_name = team_name_in(c, team_id)?;
    let text = text_in(c, team_id)?;
    Ok(TeamRules { team_id: team_id.to_string(), team_name, chars: chars(&text), text, max: MAX_CHARS })
}

/// The team rules of `team_id`.
pub fn get(db: &Db, team_id: &str) -> Result<TeamRules> {
    db.read(|c| rules_in(c, team_id))
}

/// Every team's rules, in the order the teams were made.
pub fn list(db: &Db) -> Result<Vec<TeamRules>> {
    db.read(|c| {
        let ids: Vec<String> = {
            let mut st = c.prepare("SELECT id FROM teams WHERE deleted_at IS NULL ORDER BY created_at, rowid")?;
            st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        ids.iter().map(|id| rules_in(c, id)).collect()
    })
}

/// Saves `text` as the team rules of `team_id`, as `actor`, tidied (`tidy`); empty takes them away. Over `MAX_CHARS` it is
/// refused with the reason (`too_long`) and nothing changes.
pub fn set(db: &Db, actor: &str, team_id: &str, text: &str) -> Result<TeamRules> {
    let text = tidy(text);
    if let Some(why) = too_long(&text) {
        return Err(Error::Invalid(why));
    }
    db.write(Some(actor), |w| {
        set_in(w, team_id, &text)?;
        rules_in(w.conn(), team_id)
    })
}

/// `set` inside a write that is open already, for a text that is tidy and fits.
fn set_in(w: &Writer, team_id: &str, text: &str) -> Result<()> {
    team_name_in(w.conn(), team_id)?;
    settings::set_in(w, &key(team_id), &text)?;
    w.update("teams", team_id, serde_json::json!({"team_rules": chars(text)}))
}

/// The team `project_id` is in: its own, else the first team (as a project without one shows it).
fn project_team_in(c: &Connection, project_id: &str) -> Result<Option<String>> {
    let own: Option<String> = c.query_row("SELECT team_id FROM projects WHERE id=?1", [project_id], |r| r.get(0)).optional()?.flatten();
    match own {
        Some(t) => Ok(Some(t)),
        None => Ok(c.query_row(&format!("SELECT {}", crate::projects::FIRST_TEAM), [], |r| r.get(0)).optional()?.flatten()),
    }
}

/// The team rules of the team `project_id` is in: what its Coordinator gets (`block`). Empty when it has none.
pub fn of_project(db: &Db, project_id: &str) -> Result<String> {
    db.read(|c| match project_team_in(c, project_id)? {
        Some(t) => text_in(c, &t),
        None => Ok(String::new()),
    })
}

/// The team rules `text` under their heading (`HEADING`), as a prompt has them; empty for no rules.
pub fn block(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() { String::new() } else { format!("{HEADING}\n\n{text}") }
}

/// What the Coordinator of `project_id` gets: its team's rules under their heading (`block`); empty when they are empty.
pub fn for_project(db: &Db, project_id: &str) -> Result<String> {
    of_project(db, project_id).map(|t| block(&t))
}

/// What the Chief gets: the rules of every team that has them. One such team: under the heading (`block`); more: each under
/// `## Team rules: <team>`. Empty when no team has any.
pub fn for_chief(db: &Db) -> Result<String> {
    let teams: Vec<TeamRules> = list(db)?.into_iter().filter(|t| !t.text.trim().is_empty()).collect();
    Ok(match teams.as_slice() {
        [] => String::new(),
        [one] => block(&one.text),
        many => many.iter().map(|t| format!("{HEADING}: {}\n\n{}", t.team_name, t.text.trim())).collect::<Vec<_>>().join("\n\n"),
    })
}

/// The section `## Team rules…` of a Coordinator's `instructions`, word for word without its heading line: from the line
/// after the heading to the next heading of level one or two, or the end, without blank lines around it. None when there is
/// no such section, or it is empty.
pub fn section(instructions: &str) -> Option<String> {
    let text = instructions.replace("\r\n", "\n");
    let mut lines = text.split('\n');
    lines.by_ref().find(|l| l.trim_end().starts_with(SECTION))?;
    let body: Vec<&str> = lines.take_while(|l| !(l.starts_with("# ") || l.starts_with("## ") || *l == "#" || *l == "##")).collect();
    let body = body.join("\n");
    let body = body.trim_matches(|c: char| c == '\n' || c == ' ' || c == '\t').trim_end();
    (!body.trim().is_empty()).then(|| body.to_string())
}

/// A note's text without its properties (`---` … `---` at its start) and its first line when that is its title as a heading
/// (`# Title`).
fn note_text(title: &str, body: &str) -> String {
    let body = body.replace("\r\n", "\n");
    let mut rest = body.as_str();
    if rest.trim_start_matches('\u{feff}').starts_with("---\n") {
        let after = &rest.trim_start_matches('\u{feff}')[4..];
        if let Some(end) = after.find("\n---") {
            let tail = &after[end + 4..];
            rest = tail.strip_prefix('\n').unwrap_or(tail);
        }
    }
    let rest = rest.trim_start_matches('\n');
    let rest = match rest.split_once('\n') {
        Some((first, more)) if first.trim_start_matches('#').trim().eq_ignore_ascii_case(title.trim()) && first.starts_with('#') => more,
        None if rest.starts_with('#') && rest.trim_start_matches('#').trim().eq_ignore_ascii_case(title.trim()) => "",
        _ => rest,
    };
    rest.trim().to_string()
}

/// The notes in `STANDARDS` as one text: each under its title (`### <title>`), live notes first, a title once, as many as
/// fit in `MAX_CHARS`. Empty when there are none.
fn standards_text(c: &Connection) -> Result<String> {
    let notes = crate::memory::standards_in(c)?;
    let mut seen: Vec<String> = vec![];
    let mut parts: Vec<String> = vec![];
    let mut size = 0usize;
    for folder in STANDARDS {
        for n in notes.iter().filter(|n| in_folder(&n.path, folder)) {
            let title = crate::memory::title_of(&n.path).to_string();
            if seen.iter().any(|t| t.eq_ignore_ascii_case(&title)) {
                continue;
            }
            seen.push(title.clone());
            let text = note_text(&title, &n.body_md);
            if text.is_empty() {
                continue;
            }
            let part = format!("### {title}\n\n{text}");
            let more = chars(&part) + if parts.is_empty() { 0 } else { 2 };
            if size + more > MAX_CHARS {
                continue;
            }
            size += more;
            parts.push(part);
        }
    }
    Ok(parts.join("\n\n"))
}

/// Whether the note at `path` is right in `folder` (like `Standards/`), case ignored; not in a folder under it.
fn in_folder(path: &str, folder: &str) -> bool {
    path.len() > folder.len() && path.is_char_boundary(folder.len()) && path[..folder.len()].eq_ignore_ascii_case(folder)
        && !path[folder.len()..].contains('/')
}

/// Whether a note at `path` is one `first_text` may read (`STANDARDS`).
pub fn is_standard(path: &str) -> bool {
    STANDARDS.iter().any(|f| in_folder(path, f))
}

/// The instructions of the Coordinators of `team_id`, in the order they were made.
fn coordinators_instructions_in(c: &Connection, team_id: &str) -> Result<Vec<(String, Option<String>)>> {
    let mut st = c.prepare(
        "SELECT a.name, g.instructions_md FROM team_members m JOIN actors a ON a.id = m.actor_id JOIN agent_configs g ON g.actor_id = a.id
          WHERE m.team_id = ?1 AND g.coordinator_of IS NOT NULL AND m.deleted_at IS NULL AND a.deleted_at IS NULL
          ORDER BY g.created_at, a.rowid")?;
    Ok(st.query_map([team_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// What `first_text` put in for one team: its name, and where the text came from (the Coordinator whose section it is, or
/// `Standards`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Filled {
    pub team: String,
    pub from: String,
    pub chars: usize,
}

/// Once, at the first start with team rules, as `actor` (you): each team whose rules are empty gets the section
/// `## Team rules…` of the first of its Coordinators' instructions that has one (`section`), word for word; else the notes
/// in `Standards/` (or `Chief/Archive/Standards/`), each under its title, within the limit; else nothing. A section over the
/// limit is passed over. No agent's instructions change. A setting (`FIRST_TEXT`) records that it ran, so later starts change
/// nothing: then None. Everything happens in one write, so when anything fails nothing changes and the next start tries again.
pub fn first_text(db: &Db, actor: &str) -> Result<Option<Vec<Filled>>> {
    if settings::get::<serde_json::Value>(db, FIRST_TEXT)?.is_some() {
        return Ok(None);
    }
    db.write(Some(actor), |w| {
        if settings::get_in::<serde_json::Value>(w.conn(), FIRST_TEXT)?.is_some() {
            return Ok(None);
        }
        let teams: Vec<(String, String)> = {
            let mut st = w.conn().prepare("SELECT id, name FROM teams WHERE deleted_at IS NULL ORDER BY created_at, rowid")?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut standards: Option<String> = None;
        let mut filled = vec![];
        for (team_id, team_name) in &teams {
            if !text_in(w.conn(), team_id)?.trim().is_empty() {
                continue;
            }
            let from_section = coordinators_instructions_in(w.conn(), team_id)?.into_iter()
                .find_map(|(name, i)| i.as_deref().and_then(section).filter(|s| too_long(s).is_none()).map(|s| (name, s)));
            let (from, text) = match from_section {
                Some(found) => found,
                None => {
                    if standards.is_none() {
                        standards = Some(standards_text(w.conn())?);
                    }
                    let text = standards.clone().unwrap_or_default();
                    if text.is_empty() {
                        continue;
                    }
                    ("Standards".to_string(), text)
                }
            };
            set_in(w, team_id, &text)?;
            filled.push(Filled { team: team_name.clone(), from, chars: chars(&text) });
        }
        settings::set_in(w, FIRST_TEXT, &serde_json::json!({"at": ids::now_ms(), "filled": filled}))?;
        Ok(Some(filled))
    })
}

