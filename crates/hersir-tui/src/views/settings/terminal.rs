//! Settings → Terminal key (GA-415): the key hersir-tui says hello with (contract C1, `docs/remote.md` → The terminal app
//! on this computer). It shows the key's fingerprint, when it was made and when a terminal client last used it
//! (`terminal_client_status`; never the key itself), and Make a new key (`terminal_client_new_key`), after a question: the
//! old key is refused at once and Hersir ends the connections that used it, this one after its answer. hersir-tui then
//! reconnects by itself with the new key, which it reads from the keychain (`hersir.rs`).
use super::data::{act_row, long, read, under};
use super::{Part, Row, ago, confirm, field, note, said, value};
use crate::live::Changed;
use crate::theme::Theme;
use crate::views::{Ctx, Reply};
use ratatui::text::Span;
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Status {
    fingerprint: Option<String>,
    made_at: Option<i64>,
    last_used_at: Option<i64>,
}

#[derive(Default)]
pub struct Terminal {
    status: Option<Result<Status, String>>,
    said: Option<(bool, String)>,
}

/// The question before a new key: it can't be undone.
const ASK: &str = "Make a new terminal key? The old one stops working at once.";

/// What the new key does, under the question.
const NEW_KEY_TEXT: &str = "hersir-tui and any other terminal app on this computer that uses the old key are disconnected, \
and reconnect with the new one from the keychain. The old key is refused from then on.";

impl Part for Terminal {
    fn key(&self) -> &'static str {
        "terminal"
    }
    fn title(&self) -> &'static str {
        "Terminal key"
    }

    fn load(&mut self, ctx: &Ctx) {
        self.status = Some(read(ctx, "terminal_client_status", json!({})));
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.all || changed.any(&["terminal_key"]) {
            self.load(ctx);
        }
    }

    fn rows(&self, w: usize, t: &Theme, ctx: &Ctx) -> Vec<Row> {
        let mut rows = note(
            "hersir-tui uses this key to reach Hersir on this computer. It carries your full rights over this Hersir and stays in \
             the keychain: like a GitHub token, keep it to yourself.",
            w,
            t.faint(),
        );
        rows.extend(said(&self.said, w, t));
        let s = match &self.status {
            None => return rows,
            Some(Err(e)) => {
                rows.extend(note(&format!("The terminal key can't be shown now: {e}"), w, t.danger()));
                return rows;
            }
            Some(Ok(s)) => s,
        };
        match &s.fingerprint {
            Some(f) => rows.push(Row::text(field("Fingerprint", vec![Span::styled(f.clone(), t.code_inline())], w, t))),
            None => rows.extend(long("Fingerprint", "No key yet: Hersir makes one when it starts.", t.faint(), w, t)),
        }
        rows.push(Row::text(field("Made", value(ago(s.made_at, ctx), t), w, t)));
        rows.push(Row::text(field("Last used", value(ago(s.last_used_at, ctx), t), w, t)));
        rows.push(Row::gap());
        rows.push(act_row("new", "", vec![Span::styled("Make a new key", t.text())], w, t));
        rows.extend(under(NEW_KEY_TEXT, t.faint(), w));
        rows
    }

    fn enter(&mut self, id: &str, _ctx: &Ctx) -> Reply {
        if id != "new" {
            return Reply::Done;
        }
        confirm(ASK, "Enter makes a new key · Esc keeps this one", |ctx| {
            ctx.source.call("terminal_client_new_key", json!({})).map_err(|e| e.0)?;
            // Hersir ends this connection after its answer: the status bar says Reconnecting… until hersir-tui is back
            // with the new key, and everything (this fingerprint too) loads again
            Ok(Reply::Wrote(&["terminal_key"]))
        })
    }

    fn hint(&self, id: Option<&str>) -> String {
        match id {
            Some("new") => "Enter make a new key (asks first)".into(),
            _ => String::new(),
        }
    }
}
