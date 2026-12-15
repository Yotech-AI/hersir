//! HT-90: Memory is the Chief's. A note goes in `Chief/` only, at most 10,000 characters in all, and on an install from
//! before HT-90 Hersir moves every other note once to `Chief/Archive/<its path>` when it starts (`memory::chief_only`).
//! The examples that make many notes make them as such an install had them, in the shared folders and the agents'
//! folders (`old_note`), then move them as Hersir does (`archive`). Included with `#[path = "common/old_notes.rs"] mod
//! old_notes;` (a folder of examples/ without a main.rs is no example of its own).
use gizai_core::db::Db;
use gizai_core::memory::{self, Who};

/// Note `path` outside `Chief/` (like `Decisions/Use SQLite`), as `who` wrote it on an install from before HT-90: written in
/// `Chief/` and given its old path in the database, as those folders can't be written any more. Returns its id; `archive`
/// then moves it to `Chief/Archive/<path>`.
pub fn old_note(db: &Db, who: &Who, path: &str, body: &str) -> String {
    let tmp = format!("{}/{}", memory::LEAD, path.replace('/', " - "));
    let id = memory::write(db, who, &tmp, body, None, None).unwrap().id;
    db.write(None, |w| {
        w.conn().execute("UPDATE docs SET path = ?2, title = ?3 WHERE id = ?1", rusqlite::params![id, path, memory::title_of(path)])?;
        Ok(())
    }).unwrap();
    id
}

/// Moves every note outside `Chief/` to `Chief/Archive/<its path>` as `actor` (you), as Hersir does once when it starts
/// (`memory::chief_only`), without its backup. Hersir's own start then leaves them as they are.
pub fn archive(db: &Db, actor: &str) {
    memory::chief_only(db, actor, || Ok(())).unwrap();
}
