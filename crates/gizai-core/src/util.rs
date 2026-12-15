use crate::Result;
use rusqlite::Connection;

pub fn org_id(c: &Connection) -> Result<String> {
    Ok(c.query_row("SELECT id FROM orgs WHERE deleted_at IS NULL ORDER BY created_at LIMIT 1", [], |r| r.get(0))?)
}

/// Trim; empty becomes None.
pub fn clean(s: &Option<String>) -> Option<String> {
    s.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// `base`, or `base-2`, `base-3`… whichever no actor uses yet.
pub fn unique_handle(c: &Connection, base: &str) -> Result<String> {
    let mut handle = base.to_string();
    let mut n = 2;
    while c.query_row("SELECT count(*) FROM actors WHERE handle=?1", [&handle], |r| r.get::<_, i64>(0))? > 0 {
        handle = format!("{base}-{n}");
        n += 1;
    }
    Ok(handle)
}

/// 120345 → "120,345".
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// "GA-1", "GA-1 and GA-2", "GA-1, GA-2 and GA-3" (HT-111: a batch's cards in a sentence).
pub fn and_list(items: &[String]) -> String {
    match items.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}
