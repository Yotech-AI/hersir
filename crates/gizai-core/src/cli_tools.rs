//! An agent's CLI tools as saved in its `mcp_extra_json` (under `cli`), its Take screenshots of what it built (under
//! `screenshots`), and Hersir's own browser (the `mcp_browser` setting).
//!
//! HT-20: Hersir keeps no list of MCP servers: the Chief and the agents use your coding CLI's own. The agent form has no
//! Tools section any more: of these switches only the Chief's After the Chief uses a tool from outside Hersir (GA-418,
//! `CliTools::outside_auto`) is set there (Permissions). The rest keep what was saved before, and Codex and Gemini runs
//! still go by them. The agent's MCP switches (`mcp` in the same JSON) stay in the database, unread.
//!
//! The browser (Chrome DevTools MCP) and the screenshots are Hersir's own tools, like its `hersir` server: their setting and
//! code stay. HT-19: no run gets the browser now, so no run gets the Screenshots section either.
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::Db;
use crate::{Error, Result, ids, settings};

const BROWSER_KEY: &str = "mcp_browser";
/// Hersir's own browser's name in a run's MCP config: its tools are `mcp__chrome-devtools__<tool>`.
pub const BROWSER: &str = "chrome-devtools";
/// The Chrome DevTools MCP version a new install starts with: an exact version, never `latest`.
pub const BROWSER_VERSION: &str = "1.10.1";

/// The CLI's own tools the agent has on (Web and Built-in tools, as the agent form had them before HT-20), and the
/// browser's one option, under `cli` in the agent's `mcp_extra_json`. Everything is off until switched on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CliTools {
    /// Web search: Claude Code's `WebSearch`, Codex's `web_search`.
    pub web_search: bool,
    /// Fetching pages: Claude Code's `WebFetch`, Gemini's `web_fetch`.
    pub web_fetch: bool,
    /// Only these domains for fetching (Claude Code: `WebFetch(domain:…)`); none = any page.
    pub fetch_domains: Vec<String>,
    /// The browser accepts self-signed and expired certificates (local `.test` sites): `--acceptInsecureCerts`.
    pub insecure_certs: bool,
    /// The CLI's other tools switched on, by name: allowed in its task runs (a tool the catalog doesn't know among them).
    pub builtin: Vec<String>,
    /// Slash commands and skills (Built-in tools), on Claude Code only. Never in chat.
    pub slash_commands: bool,
    /// GA-271, for an agent with Chat on (the Chief): After the Chief uses it, Allow (true) or Ask for my OK (false) for Web.
    /// With Allow, `WebSearch` and `WebFetch` didn't mark a chat as having used a tool from outside Hersir. Ask until you
    /// choose Allow, also in data saved before it. HT-20: the choice went with the agent form's Tools section: it stays as
    /// saved (A8), and nothing reads it (HT-18 took the choice per source away), so Web marks an answer like any tool from
    /// outside Hersir.
    pub web_trusted: bool,
    /// GA-418, for an agent with Chat on (the Chief): After the Chief uses a tool from outside Hersir, Auto (true) or Ask for
    /// my OK (false). With Auto nothing waits for your OK because of such a tool, in any chat: the chats' marks are still
    /// kept, without a note, and count again once it is back on Ask. Ask until you choose Auto, also in data saved before
    /// it; only the agent form sets it (Permissions, HT-20).
    pub outside_auto: bool,
}

impl CliTools {
    /// Whether anything that reads from the web is on (search, fetch).
    pub fn web_on(&self) -> bool {
        self.web_search || self.web_fetch
    }
}

/// An agent's CLI tools as the app shows them (`T.CliTools`: its `team::Member`, the agent form): its saved switches, and
/// its Take screenshots of what it built (GA-182), saved next to them and shown as it is, its role's default until set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedCliTools {
    #[serde(flatten)]
    pub tools: CliTools,
    /// Take screenshots of what it built: only with the browser on.
    #[serde(default)]
    pub screenshots: bool,
}

impl SavedCliTools {
    /// From an agent's `mcp_extra_json` and its role.
    pub fn parse(raw: Option<&str>, role: &str) -> SavedCliTools {
        SavedCliTools { tools: parse_cli_tools(raw), screenshots: takes_screenshots(parse_screenshots(raw), role) }
    }
}

impl std::ops::Deref for SavedCliTools {
    type Target = CliTools;
    fn deref(&self) -> &CliTools {
        &self.tools
    }
}

/// The agent's switches are these CLI tools (Take screenshots aside, which `CliTools` doesn't have).
impl PartialEq<CliTools> for SavedCliTools {
    fn eq(&self, other: &CliTools) -> bool {
        self.tools == *other
    }
}

/// Take screenshots of what it built (GA-182), for an agent that never set it: on for the frontend, design and qa roles
/// (also agents made before it existed), off for the rest.
pub fn screenshots_default(role: &str) -> bool {
    matches!(role, "frontend" | "design" | "qa")
}

/// Whether an agent in `role` takes screenshots of what it built: its own switch as saved (`agent_screenshots`), else
/// its role's default. Its runs take them only with the browser on, too.
pub fn takes_screenshots(saved: Option<bool>, role: &str) -> bool {
    saved.unwrap_or_else(|| screenshots_default(role))
}

/// The agent's Take screenshots of what it built as saved in its `mcp_extra_json`, under `screenshots` next to `cli`;
/// None until it is set (or when it can't be read).
pub fn parse_screenshots(raw: Option<&str>) -> Option<bool> {
    raw.and_then(|j| serde_json::from_str::<Value>(j).ok()).and_then(|v| v.get("screenshots").and_then(Value::as_bool))
}

/// The agent's `mcp_extra_json` as saved; NotFound for an agent that isn't there.
fn extra(db: &Db, agent_id: &str) -> Result<Option<String>> {
    db.read(|c| extra_in(c, agent_id))
}

/// `extra` on a connection that is open already.
fn extra_in(c: &rusqlite::Connection, agent_id: &str) -> Result<Option<String>> {
    let raw: Option<Option<String>> = c.query_row("SELECT mcp_extra_json FROM agent_configs WHERE actor_id=?1", [agent_id], |r| r.get(0)).optional()?;
    raw.ok_or_else(|| Error::NotFound(format!("agent {agent_id}")))
}

/// HT-21: the agent's CLI tools as saved with its Take screenshots of what it built (`SavedCliTools`), read here since an
/// agent's settings (`team::Member`) no longer have them. `role` is its role, for the screenshots' default.
pub fn agent_saved(db: &Db, agent_id: &str, role: &str) -> Result<SavedCliTools> {
    db.read(|c| agent_saved_in(c, agent_id, role))
}

/// `agent_saved` on a connection that is open already.
pub(crate) fn agent_saved_in(c: &rusqlite::Connection, agent_id: &str, role: &str) -> Result<SavedCliTools> {
    Ok(SavedCliTools::parse(extra_in(c, agent_id)?.as_deref(), role))
}

/// `agent_cli_tools` on a connection that is open already.
pub(crate) fn agent_cli_tools_in(c: &rusqlite::Connection, agent_id: &str) -> Result<CliTools> {
    Ok(parse_cli_tools(extra_in(c, agent_id)?.as_deref()))
}

/// The agent's Take screenshots of what it built as saved (`parse_screenshots`).
pub fn agent_screenshots(db: &Db, agent_id: &str) -> Result<Option<bool>> {
    Ok(parse_screenshots(extra(db, agent_id)?.as_deref()))
}

/// Saves the agent's Take screenshots of what it built, keeping its other switches.
pub fn set_agent_screenshots(db: &Db, actor: &str, agent_id: &str, on: bool) -> Result<()> {
    write_extra(db, actor, agent_id, "screenshots", Value::Bool(on), serde_json::json!({"screenshots": on}))
}

/// The CLI tools in `mcp_extra_json` (its `cli`); anything unreadable is "nothing on".
pub fn parse_cli_tools(raw: Option<&str>) -> CliTools {
    raw.and_then(|j| serde_json::from_str::<Value>(j).ok()).and_then(|v| v.get("cli").cloned())
        .and_then(|c| serde_json::from_value(c).ok()).unwrap_or_default()
}

/// The agent's CLI tools.
pub fn agent_cli_tools(db: &Db, agent_id: &str) -> Result<CliTools> {
    Ok(parse_cli_tools(extra(db, agent_id)?.as_deref()))
}

/// Writes one key of the agent's `mcp_extra_json` (`cli` or `screenshots`), keeping the others, with `change` for the
/// audit log.
fn write_extra(db: &Db, actor: &str, agent_id: &str, key: &str, value: Value, change: Value) -> Result<()> {
    db.write(Some(actor), |w| {
        let raw: Option<Option<String>> = w.conn().query_row("SELECT mcp_extra_json FROM agent_configs WHERE actor_id=?1", [agent_id], |r| r.get(0)).optional()?;
        let Some(raw) = raw else { return Err(Error::NotFound(format!("agent {agent_id}"))) };
        let mut all = raw.and_then(|j| serde_json::from_str::<Value>(&j).ok()).filter(Value::is_object).unwrap_or_else(|| serde_json::json!({}));
        all[key] = value;
        w.conn().execute("UPDATE agent_configs SET mcp_extra_json=?2, updated_at=?3, version=version+1 WHERE actor_id=?1",
                         rusqlite::params![agent_id, all.to_string(), ids::now_ms()])?;
        w.update("agent_configs", agent_id, change)
    })
}

/// A domain for `WebFetch(domain:…)`: a host name like docs.rs or *.example.com, without a scheme, path or port.
pub fn clean_domain(raw: &str) -> Option<String> {
    let d = raw.trim().trim_end_matches('/').to_lowercase();
    let d = d.strip_prefix("https://").or_else(|| d.strip_prefix("http://")).unwrap_or(&d).to_string();
    let host = d.strip_prefix("*.").unwrap_or(&d);
    let ok = !host.is_empty() && host.len() <= 253 && host.contains('.') && !host.starts_with('.') && !host.ends_with('.')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    ok.then_some(d)
}

/// A built-in tool's name as a CLI reports it: letters, digits, `_` and `-`. MCP tools (`mcp__…`) aren't one.
pub fn valid_tool_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && !n.starts_with("mcp__") && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// GA-318: the name of a CLI's own tool, which a run gives the CLI as it is: a plain tool name (`valid_tool_name`) that
/// starts with a letter, as every CLI's own tools do. One that starts with `-` could reach the CLI as one of its options.
pub fn valid_builtin_name(n: &str) -> bool {
    crate::team::starts_with_letter(n) && valid_tool_name(n)
}

/// Saves the agent's CLI tools (since HT-20 the agent form sends them back as saved, with the Chief's Auto switch; never
/// the Chief's tools). Domains and names are cleaned; one that can't be used is refused with why.
pub fn set_cli_tools(db: &Db, actor: &str, agent_id: &str, tools: CliTools) -> Result<CliTools> {
    let mut clean = CliTools { web_search: tools.web_search, web_fetch: tools.web_fetch, insecure_certs: tools.insecure_certs,
                               slash_commands: tools.slash_commands, web_trusted: tools.web_trusted, outside_auto: tools.outside_auto,
                               ..Default::default() };
    for raw in tools.fetch_domains.iter().filter(|d| !d.trim().is_empty()) {
        let d = clean_domain(raw).ok_or_else(|| Error::Invalid(format!("\"{}\" isn't a domain: write it like docs.rs or *.example.com", raw.trim())))?;
        if !clean.fetch_domains.contains(&d) {
            clean.fetch_domains.push(d);
        }
    }
    for raw in tools.builtin.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
        if !crate::team::starts_with_letter(raw) {
            return Err(Error::Invalid(format!("\"{raw}\" isn't the name of one of the CLI's own tools: a tool's name starts with a letter")));
        }
        if !valid_builtin_name(raw) {
            return Err(Error::Invalid(format!("\"{raw}\" isn't the name of one of the CLI's own tools")));
        }
        if !clean.builtin.iter().any(|t| t == raw) {
            clean.builtin.push(raw.to_string());
        }
    }
    clean.builtin.sort();
    extra(db, agent_id)?;
    let change = serde_json::json!({"web_search": clean.web_search, "web_fetch": clean.web_fetch, "fetch_domains": clean.fetch_domains,
                                    "insecure_certs": clean.insecure_certs, "builtin_tools_on": clean.builtin,
                                    "slash_commands": clean.slash_commands, "web_trusted": clean.web_trusted, "outside_auto": clean.outside_auto});
    write_extra(db, actor, agent_id, "cli", serde_json::to_value(&clean)?, change)?;
    Ok(clean)
}

/// Hersir's own browser: Chrome DevTools MCP, always hidden (`--headless`) with a throwaway profile (`--isolated`). Only
/// its version and the browser program can change (`mcp_browser`, kept since before HT-20).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BrowserEntry {
    /// An exact version of the `chrome-devtools-mcp` package, like 1.10.1.
    pub version: String,
    /// The browser program (`--executablePath`); empty = Google Chrome, else Chromium, as Hersir finds them.
    pub program: String,
}

impl Default for BrowserEntry {
    fn default() -> Self {
        BrowserEntry { version: BROWSER_VERSION.into(), program: String::new() }
    }
}

/// Hersir's own browser as it is set (`mcp_browser`).
pub fn browser(db: &Db) -> Result<BrowserEntry> {
    Ok(settings::get::<BrowserEntry>(db, BROWSER_KEY)?.unwrap_or_default())
}

/// An exact version like 1.10.1 (or 1.11.0-beta.2): never `latest`, a range or a tag.
pub fn exact_version(v: &str) -> bool {
    let (core, pre) = v.split_once('-').unwrap_or((v, ""));
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.len() <= 6 && p.chars().all(|c| c.is_ascii_digit()))
        && (v.split_once('-').is_none() || (!pre.is_empty() && pre.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')))
}
