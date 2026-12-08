//! Settings → MCP servers (GA-415): the window's `src/components/McpSettings.tsx` and `McpTools.tsx`, with its words
//! (`src/lib/mcp.ts`): each server, how it runs, its sign-in, who has it on, its tools with their risk, and the Chief's
//! choice for it (GA-271): After the Chief uses it, Allow or Ask for my OK (the Chief's `tools.mcp`, saved with
//! `save_agent_mcp` as its agent form does). Enter on a server lists its tools (`list_mcp_tools`); Enter on its Chief line
//! switches Allow (asking first, with the window's warning); Sign out (`mcp_sign_out`); `x` removes it after asking
//! (`remove_mcp_server`). Adding, importing, editing and signing in (Hersir waits up to 10 minutes for the browser) stay
//! the window's.
use super::{Part, Row, WINDOW, confirm, heading, note, said};
use crate::live::Changed;
use crate::text::{self, wrap};
use crate::theme::Theme;
use crate::views::{Ctx, Reply};
use ratatui::crossterm::event::KeyEvent;
use ratatui::text::Span;
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Server {
    id: String,
    name: String,
    transport: String,
    command: String,
    args: Vec<String>,
    url: String,
    source: String,
    sign_in: String,
    problem: Option<String>,
    missing: Vec<String>,
    listed: Option<Listed>,
    used_by: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Listed {
    server_version: String,
    listed_at: i64,
    tools: Vec<Tool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Tool {
    name: String,
    title: Option<String>,
    risk: String,
    summary: String,
    left_out: Option<String>,
}

type Said = Rc<RefCell<Option<(bool, String)>>>;

#[derive(Default)]
pub struct Mcp {
    list: Option<Result<Vec<Server>, String>>,
    /// The Chief (`chat_agent`): its id, its MCP switches (`tools.mcp`) and whether Auto is on (`cliTools.outsideAuto`).
    chief: Option<Value>,
    /// The servers whose tools show.
    open: Vec<String>,
    said: Said,
}

fn transport(t: &str) -> &str {
    match t {
        "stdio" => "Command",
        "http" => "Address (HTTP)",
        "sse" => "Address (SSE)",
        other => other,
    }
}

fn sign_in(s: &str) -> Option<&'static str> {
    match s {
        "signed_in" => Some("Signed in"),
        "needs_sign_in" => Some("Needs sign-in"),
        "claude_code" => Some("Claude Code signs in"),
        _ => None,
    }
}

fn risk_label(r: &str) -> &str {
    match r {
        "low" => "Low risk",
        "medium" => "Medium risk",
        "high" => "High risk",
        "unknown" => "Not listed yet",
        other => other,
    }
}

/// The window's `toolsSummary`.
fn tools_summary(tools: &[Tool]) -> String {
    if tools.is_empty() {
        return "This server lists no tools.".into();
    }
    let n = |r: &str| tools.iter().filter(|t| t.risk == r).count();
    let (low, med, high) = (n("low"), n("medium"), n("high"));
    let risk = if high > 0 { "high" } else if med > 0 { "medium" } else { "low" };
    let mut parts = Vec::new();
    if low > 0 {
        parts.push(format!("{low} only read"));
    }
    if med > 0 {
        parts.push(format!("{med} change things"));
    }
    if high > 0 {
        parts.push(format!("{high} may delete or overwrite"));
    }
    let s = if tools.len() == 1 { "" } else { "s" };
    format!("{} tool{s}: {}. {}.", tools.len(), parts.join(", "), risk_label(risk))
}

const CLAUDE_CODE_NO_LIST: &str = "Claude Code signs in to this server, so Hersir can't list its tools. An agent that has it on gets all of them.";

fn read<T: serde::de::DeserializeOwned>(v: Result<Value, String>) -> Result<T, String> {
    v.and_then(|v| serde_json::from_value(v).map_err(|e| format!("Hersir's answer didn't fit: {e}")))
}

impl Mcp {
    fn servers(&self) -> &[Server] {
        match &self.list {
            Some(Ok(l)) => l,
            _ => &[],
        }
    }

    /// The Chief's choice for this server: Allow (`trusted`).
    fn trusted(&self, server: &str) -> bool {
        self.chief.as_ref().and_then(|c| c.pointer("/tools/mcp")).and_then(Value::as_array).into_iter().flatten().any(|s| s["serverId"] == server && s["trusted"] == true)
    }

    fn auto(&self) -> bool {
        self.chief.as_ref().and_then(|c| c.pointer("/cliTools/outsideAuto")).and_then(Value::as_bool).unwrap_or(false)
    }

    /// Saves the Chief's switches with this server on Allow or Ask for my OK, as its agent form's `trustServer` and
    /// `cleanSwitches` do.
    fn set_trust(chief: Value, server: String, trusted: bool) -> impl Fn(&Ctx) -> Result<Reply, String> {
        move |ctx| {
            let id = chief["actorId"].as_str().unwrap_or("").to_string();
            let mut list: Vec<Value> = chief.pointer("/tools/mcp").and_then(Value::as_array).cloned().unwrap_or_default();
            match list.iter_mut().find(|s| s["serverId"] == server.as_str()) {
                Some(s) => s["trusted"] = json!(trusted),
                None => list.push(json!({ "serverId": server, "on": false, "toolsOff": [], "trusted": trusted })),
            }
            let kept: Vec<Value> = list
                .into_iter()
                .filter(|s| s["on"] == true || s["toolsOff"].as_array().is_some_and(|a| !a.is_empty()) || s["trusted"] == true)
                .collect();
            ctx.source.call("save_agent_mcp", json!({ "agentId": id, "tools": { "mcp": kept } })).map_err(|e| e.0)?;
            Ok(Reply::Wrote(&["settings", "actors"]))
        }
    }

    fn ask_remove(&self, id: &str) -> Reply {
        let Some(s) = self.servers().iter().find(|s| s.id == id).cloned() else { return Reply::Done };
        let said = self.said.clone();
        let out = if s.sign_in == "signed_in" { "Hersir signs out of it, " } else { "" };
        let who = if s.used_by.is_empty() { String::new() } else { format!(", and {} no longer get it", s.used_by.join(", ")) };
        confirm(format!("Remove {}? {out}its values leave your keychain{who}.", s.name), "Enter removes it · Esc keeps it", move |ctx| {
            ctx.source.call("remove_mcp_server", json!({ "id": s.id })).map_err(|e| e.0)?;
            *said.borrow_mut() = Some((true, format!("Removed {}.", s.name)));
            Ok(Reply::Wrote(&["settings"]))
        })
    }
}

impl Part for Mcp {
    fn key(&self) -> &'static str {
        "mcp"
    }

    fn title(&self) -> &'static str {
        "MCP servers"
    }

    fn load(&mut self, ctx: &Ctx) {
        self.list = Some(read(ctx.source.call("list_mcp_servers", json!({})).map_err(|e| e.0)));
        self.chief = ctx.source.call("chat_agent", json!({})).ok().filter(|v| !v.is_null());
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.any(&["settings", "actors", "team"]) {
            self.load(ctx);
        }
    }

    fn rows(&self, w: usize, t: &Theme, ctx: &Ctx) -> Vec<Row> {
        let mut rows = vec![heading("MCP servers", w, t)];
        rows.extend(note("Outside services your agents can use, switched on per agent in its form → Tools.", w, t.faint()));
        rows.extend(said(&self.said.borrow(), w, t));
        let list = match &self.list {
            None => {
                rows.extend(note("Loading the MCP servers…", w, t.faint()));
                return rows;
            }
            Some(Err(e)) => {
                rows.extend(note(e, w, t.danger()));
                return rows;
            }
            Some(Ok(l)) => l,
        };
        if self.chief.is_some() {
            let (word, why) = if self.auto() {
                ("Auto", "Nothing waits for your OK: what the Chief does runs at once in every chat, also after it used the web, the browser or an MCP server. What they return could steer the Chief.")
            } else {
                ("Ask for my OK", "What the Chief does after such a tool waits for your OK, unless you set its source to Allow below.")
            };
            rows.extend(note(&format!("After the Chief uses a tool from outside Hersir: {word}."), w, t.text()));
            rows.extend(note(why, w, t.faint()));
        }
        if list.is_empty() {
            rows.push(Row::gap());
            rows.extend(note("No MCP servers yet.", w, t.faint()));
        }
        let pad = vec![Span::raw("  ")];
        let line = |s: String, style| wrap(&[Span::styled(s, style)], w, &pad, &pad).into_iter().map(Row::text).collect::<Vec<_>>();
        for s in list {
            rows.push(Row::gap());
            let mut head = vec![Span::styled(s.name.clone(), t.strong()), Span::styled(format!(" · {}", transport(&s.transport)), t.faint())];
            if let Some(si) = sign_in(&s.sign_in) {
                head.push(Span::styled(format!(" · {si}"), if s.sign_in == "needs_sign_in" { t.warning() } else { t.faint() }));
            }
            rows.push(Row::act(s.id.clone(), text::cut_line(head, w)));
            let place = if s.transport == "stdio" { std::iter::once(s.command.clone()).chain(s.args.iter().cloned()).collect::<Vec<_>>().join(" ") } else { s.url.clone() };
            rows.extend(line(place, t.dim()));
            if !s.source.is_empty() {
                rows.extend(line(format!("Imported from {}", s.source), t.faint()));
            }
            if !s.used_by.is_empty() {
                rows.extend(line(format!("On for {}", s.used_by.join(", ")), t.faint()));
            }
            if s.sign_in == "signed_in" {
                rows.extend(line(format!("Its tools act as you in {}.", s.name), t.faint()));
            }
            if s.sign_in == "claude_code" {
                rows.extend(line(CLAUDE_CODE_NO_LIST.into(), t.faint()));
            }
            if !s.missing.is_empty() {
                rows.extend(line(format!("No value saved for {}. {WINDOW}", s.missing.join(", ")), t.warning()));
            }
            if let Some(p) = s.problem.as_ref().filter(|p| !p.is_empty()) {
                rows.extend(line(p.clone(), t.warning()));
            }
            if s.sign_in == "needs_sign_in" {
                rows.extend(line(format!("Sign in: {WINDOW}"), t.faint()));
            }
            if self.chief.is_some() {
                let choice = if self.auto() { "Auto is on" } else if self.trusted(&s.id) { "Allow" } else { "Ask for my OK" };
                let l = vec![Span::raw("  "), Span::styled("After the Chief uses it: ", t.faint()), Span::styled(choice, t.text())];
                rows.push(Row::act(format!("trust:{}", s.id), text::cut_line(l, w)));
            }
            if s.transport != "stdio" && s.sign_in == "signed_in" {
                rows.push(Row::act(format!("signout:{}", s.id), text::cut_line(vec![Span::raw("  "), Span::styled("Sign out", t.text())], w)));
            }
            if let Some(listed) = &s.listed {
                let version = if listed.server_version.is_empty() { String::new() } else { format!(", version {}", listed.server_version) };
                rows.extend(line(format!("{} Listed {}{version}.", tools_summary(&listed.tools), text::ago(listed.listed_at, ctx.data.now)), t.text()));
                if self.open.contains(&s.id) {
                    let deep = vec![Span::raw("    ")];
                    for tool in &listed.tools {
                        let mut l = vec![Span::raw("    "), Span::styled(tool.name.clone(), t.text())];
                        if let Some(title) = tool.title.as_ref().filter(|x| !x.is_empty()) {
                            l.push(Span::styled(format!(" · {title}"), t.faint()));
                        }
                        l.push(Span::styled(format!(" · {}", risk_label(&tool.risk)), if tool.risk == "high" { t.danger() } else { t.faint() }));
                        rows.push(Row::text(text::cut_line(l, w)));
                        if let Some(why) = tool.left_out.as_ref().filter(|x| !x.is_empty()) {
                            rows.extend(wrap(&[Span::styled(why.clone(), t.warning())], w, &deep, &deep).into_iter().map(Row::text));
                        }
                        if !tool.summary.is_empty() {
                            rows.extend(wrap(&[Span::styled(tool.summary.clone(), t.faint())], w, &deep, &deep).into_iter().map(Row::text));
                        }
                    }
                }
            }
        }
        rows.push(Row::gap());
        rows.extend(note(&format!("Adding, importing, editing and signing in to a server: {WINDOW}"), w, t.faint()));
        rows
    }

    fn enter(&mut self, id: &str, ctx: &Ctx) -> Reply {
        *self.said.borrow_mut() = None;
        if let Some(server) = id.strip_prefix("trust:") {
            let Some(chief) = self.chief.clone() else { return Reply::Done };
            if self.auto() {
                return Reply::Say("Auto is on: change it in the Chief's form → Tools in the window.".into());
            }
            let name = self.servers().iter().find(|s| s.id == server).map(|s| s.name.clone()).unwrap_or_default();
            if self.trusted(server) {
                return match Self::set_trust(chief, server.to_string(), false)(ctx) {
                    Ok(r) => r,
                    Err(why) => Reply::Say(why),
                };
            }
            let q = format!("Allow {name}? What it returns can then steer the Chief without your OK.");
            return confirm(q, "Enter allows it · Esc keeps Ask for my OK", Self::set_trust(chief, server.to_string(), true));
        }
        if let Some(server) = id.strip_prefix("signout:") {
            let name = self.servers().iter().find(|s| s.id == server).map(|s| s.name.clone()).unwrap_or_default();
            return match ctx.source.call("mcp_sign_out", json!({ "id": server })) {
                Ok(_) => {
                    *self.said.borrow_mut() = Some((true, format!("Signed out of {name}.")));
                    Reply::Wrote(&["settings"])
                }
                Err(e) => Reply::Say(e.0),
            };
        }
        // a server: list its tools, or show or hide them once listed
        let Some(s) = self.servers().iter().find(|s| s.id == id).cloned() else { return Reply::Done };
        if s.sign_in == "claude_code" {
            return Reply::Say(CLAUDE_CODE_NO_LIST.into());
        }
        if s.listed.is_some() && !self.open.contains(&s.id) {
            self.open.push(s.id);
            return Reply::Done;
        }
        if s.listed.is_some() {
            self.open.retain(|o| *o != s.id);
            return Reply::Done;
        }
        match ctx.source.call("list_mcp_tools", json!({ "id": s.id })) {
            Ok(v) => {
                let n = v.pointer("/listed/tools").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
                if v["problem"].as_str().is_none_or(str::is_empty) {
                    *self.said.borrow_mut() = Some((true, format!("{} lists {n} tool{}.", s.name, if n == 1 { "" } else { "s" })));
                }
                self.open.push(s.id);
                Reply::Wrote(&["settings"])
            }
            Err(e) => Reply::Say(e.0),
        }
    }

    fn key_on(&mut self, id: Option<&str>, k: KeyEvent, ctx: &Ctx) -> Reply {
        match id {
            Some(id) if crate::keys::is(&k, 'x') => {
                let server = id.strip_prefix("trust:").or_else(|| id.strip_prefix("signout:")).unwrap_or(id).to_string();
                self.ask_remove(&server)
            }
            // `L` lists a server's tools again, as the window's List tools
            Some(id) if crate::keys::is(&k, 'L') && !id.contains(':') => {
                if let Some(s) = self.servers().iter().find(|s| s.id == id) {
                    let mut again = s.clone();
                    again.listed = None;
                    if let Some(Ok(l)) = &mut self.list
                        && let Some(x) = l.iter_mut().find(|x| x.id == id)
                    {
                        *x = again;
                    }
                }
                self.open.retain(|o| o != id);
                self.enter(id, ctx)
            }
            _ => Reply::Ignored,
        }
    }

    fn hint(&self, id: Option<&str>) -> String {
        match id {
            Some(id) if id.starts_with("trust:") => "Enter switch Allow or Ask for my OK · x remove the server".into(),
            Some(id) if id.starts_with("signout:") => "Enter sign out · x remove the server".into(),
            Some(id) => match self.servers().iter().find(|s| s.id == id) {
                Some(s) if s.listed.is_some() => "Enter show or hide its tools · L list them again · x remove (asks first)".into(),
                _ => "Enter list its tools · x remove (asks first)".into(),
            },
            None => String::new(),
        }
    }
}
