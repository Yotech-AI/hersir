//! Settings → Claude Desktop (GA-415): the window's `src/components/ClaudeDesktopSettings.tsx` with its words
//! (`src/lib/claudeDesktop.ts`): whether Claude Desktop is connected, Connect (or Connect again: a new key, the old one
//! ends), which adds the entry to Claude Desktop's settings when that is switched on, or shows it to paste; Disconnect
//! asks first (`claude_desktop_status`, `claude_desktop_connect`, `claude_desktop_disconnect`).
use super::{Part, Row, ago, confirm, field, heading, note};
use crate::live::Changed;
use crate::text;
use crate::theme::Theme;
use crate::views::{Ctx, Reply};
use ratatui::text::Span;
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

const CD_TEXT: &str = "Your board in Claude Desktop, with the Chief's tools, while Hersir is open.";
const CD_ADD: &str = "Add it to Claude Desktop's settings";
const CD_NO_CONFIG: &str = "Claude Desktop's settings weren't found: you'll paste the entry yourself.";
const CD_NO_SHIM: &str = "Hersir can't find its hersir-mcp program next to Hersir: reinstall Hersir.";
const CD_REOPEN: &str = "Quit and reopen Claude Desktop, then ask Claude: \"What's on my Hersir board?\"";
const CD_PASTE: &str = "In Claude Desktop: Settings → Developer → Edit Config. Paste this into the file (add the \"hersir\" server next to any servers already there), save it, then quit and reopen Claude Desktop.";
const CD_KEY: &str = "This entry holds a key with the Chief's powers over your board: any program running as you could use it. Hersir shows it only now; Connect again makes a new one and ends this one.";
const CD_NO_ENTRY: &str = "Claude Desktop's settings don't have the Hersir entry.";
const CD_ASK: &str = "Disconnect Claude Desktop? It can no longer use your board until you connect it again.";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Status {
    connected: bool,
    connected_at: Option<i64>,
    config_path: Option<String>,
    config_has_hersir: bool,
    shim_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Connection {
    entry: String,
    wrote_config: bool,
    config_path: Option<String>,
    backup_path: Option<String>,
    config_error: Option<String>,
}

#[derive(Default)]
pub struct Desktop {
    status: Option<Result<Status, String>>,
    /// Add it to Claude Desktop's settings, as you set it; None: untouched, so on when the settings file was found.
    ticked: Option<bool>,
    /// What Connect answered, while its connection is still the one; shared with the question's answer.
    result: Shared,
}

/// What Connect answered and when, shared between the part and its question.
type Shared = Rc<RefCell<Option<(Connection, Option<i64>)>>>;

fn read<T: serde::de::DeserializeOwned>(v: Result<Value, String>) -> Result<T, String> {
    v.and_then(|v| serde_json::from_value(v).map_err(|e| format!("Hersir's answer didn't fit: {e}")))
}

impl Desktop {
    fn add(&self, s: &Status) -> bool {
        s.config_path.is_some() && self.ticked.unwrap_or(true)
    }
}

impl Part for Desktop {
    fn key(&self) -> &'static str {
        "desktop"
    }

    fn title(&self) -> &'static str {
        "Claude Desktop"
    }

    fn load(&mut self, ctx: &Ctx) {
        let status: Result<Status, String> = read(ctx.source.call("claude_desktop_status", json!({})).map_err(|e| e.0));
        // Connect's answer only stays while the connection it made is still the one
        if let Ok(s) = &status {
            let keep = self.result.borrow().as_ref().is_some_and(|(_, at)| s.connected && s.connected_at == *at);
            if !keep {
                *self.result.borrow_mut() = None;
            }
        }
        self.status = Some(status);
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.any(&["settings", "tokens"]) {
            self.load(ctx);
        }
    }

    fn rows(&self, w: usize, t: &Theme, ctx: &Ctx) -> Vec<Row> {
        let mut rows = vec![heading("Claude Desktop", w, t)];
        rows.extend(note(CD_TEXT, w, t.faint()));
        rows.push(Row::gap());
        let s = match &self.status {
            None => {
                rows.extend(note("Checking Claude Desktop…", w, t.faint()));
                return rows;
            }
            Some(Err(e)) => {
                rows.extend(note(e, w, t.danger()));
                return rows;
            }
            Some(Ok(s)) => s,
        };
        let now = if s.connected {
            match s.connected_at {
                Some(at) => format!("Connected {}", ago(Some(at), ctx)),
                None => "Connected".into(),
            }
        } else {
            "Not connected".into()
        };
        rows.push(Row::text(field("Claude Desktop", vec![Span::styled(now, if s.connected { t.success() } else { t.text() })], w, t)));
        if s.connected && s.config_path.is_some() && !s.config_has_hersir {
            rows.extend(note(CD_NO_ENTRY, w, t.warning()));
        }
        let add = self.add(s);
        let first = vec![Span::styled(if add { "On   " } else { "Off  " }, t.text())];
        let rest = vec![Span::raw("     ")];
        for (i, line) in text::wrap(&[Span::styled(CD_ADD, t.text())], w, &first, &rest).into_iter().enumerate() {
            rows.push(if i == 0 { Row::act("add", line) } else { Row::text(line) });
        }
        if s.config_path.is_none() {
            rows.extend(note(CD_NO_CONFIG, w, t.faint()));
        }
        rows.push(Row::act("connect", text::cut_line(vec![Span::styled(if s.connected { "Connect again" } else { "Connect" }, t.text())], w)));
        if s.connected {
            rows.push(Row::act("disconnect", text::cut_line(vec![Span::styled("Disconnect", t.text())], w)));
        }
        if s.shim_path.is_none() {
            rows.extend(note(CD_NO_SHIM, w, t.warning()));
        }
        if let Some((c, _)) = self.result.borrow().as_ref() {
            rows.push(Row::gap());
            if c.wrote_config {
                let at = c.config_path.clone().or_else(|| s.config_path.clone());
                let added = match at {
                    Some(p) => format!("Added to Claude Desktop's settings ({p})."),
                    None => "Added to Claude Desktop's settings.".into(),
                };
                rows.extend(note(&added, w, t.success()));
                if let Some(b) = &c.backup_path {
                    rows.extend(note(&format!("The old file is saved as {b}."), w, t.text()));
                }
                rows.extend(note(CD_REOPEN, w, t.text()));
            } else {
                if let Some(e) = &c.config_error {
                    rows.extend(note(e, w, t.warning()));
                }
                rows.extend(note(CD_PASTE, w, t.text()));
                rows.extend(text::pre(&c.entry, w, 2, t.code()).into_iter().map(Row::text));
                rows.extend(note(CD_KEY, w, t.faint()));
            }
        }
        rows
    }

    fn enter(&mut self, id: &str, ctx: &Ctx) -> Reply {
        let Some(Ok(s)) = self.status.clone() else { return Reply::Done };
        match id {
            "add" => {
                if s.config_path.is_none() {
                    return Reply::Say(CD_NO_CONFIG.into());
                }
                self.ticked = Some(!self.add(&s));
                Reply::Done
            }
            "connect" => {
                if s.shim_path.is_none() {
                    return Reply::Say(CD_NO_SHIM.into());
                }
                let answer = ctx.source.call("claude_desktop_connect", json!({ "addToConfig": self.add(&s) })).map_err(|e| e.0);
                match answer {
                    Ok(v) => {
                        let at = v.pointer("/status/connectedAt").and_then(Value::as_i64);
                        if let Ok(st) = read::<Status>(Ok(v["status"].clone())) {
                            self.status = Some(Ok(st));
                        }
                        match read::<Connection>(Ok(v)) {
                            Ok(c) => *self.result.borrow_mut() = Some((c, at)),
                            Err(e) => return Reply::Say(e),
                        }
                        Reply::Wrote(&["settings"])
                    }
                    Err(e) => {
                        self.load(ctx);
                        Reply::Say(e)
                    }
                }
            }
            "disconnect" => {
                let result = self.result.clone();
                confirm(CD_ASK, "Enter disconnects · Esc cancels", move |ctx| {
                    ctx.source.call("claude_desktop_disconnect", json!({})).map_err(|e| e.0)?;
                    *result.borrow_mut() = None;
                    Ok(Reply::Wrote(&["settings"]))
                })
            }
            _ => Reply::Done,
        }
    }

    fn hint(&self, id: Option<&str>) -> String {
        match id {
            Some("add") => "Enter switch".into(),
            Some("disconnect") => "Enter disconnect (asks first)".into(),
            Some(_) => "Enter connect".into(),
            None => String::new(),
        }
    }
}
