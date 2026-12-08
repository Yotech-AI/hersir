//! Settings → Runs and limits (GA-415): the window's Agents tab, Runs and Screenshots (`src/pages/SettingsPage.tsx`,
//! `src/lib/settings.ts`, `src/components/ScreenshotSettings.tsx`, `src/lib/screenshotSettings.ts`,
//! `src/components/AskLeadSetting.tsx`), with the window's words and checks. Enter on a value asks for it on the bottom
//! line and saves the whole Settings (`get_settings`, the one value changed, `save_settings`), as Save settings does;
//! Pause all agents and Ask the Chief first switch at once, as in the window.
use super::{Part, Row, ask_text, get_settings, heading, note, said, save_settings, value};
use crate::live::Changed;
use crate::text::{self, wrap};
use crate::theme::Theme;
use crate::views::{Ctx, Reply};
use ratatui::text::Span;
use serde_json::{Value, json};

#[derive(Default)]
pub struct Runs {
    /// Settings as Hersir has them, or why they couldn't load.
    settings: Option<Result<Value, String>>,
    /// Ask the Chief first (`ask_lead_enabled`): on unless switched off.
    ask_lead: Option<bool>,
    /// The warning under Runs at once, when the agents' cards at once add up to more.
    warning: Option<String>,
    said: Option<(bool, String)>,
}

/// A whole number in Settings: its key, its name, its unit after the number, and the window's own check (None: the
/// backend's, with its sentence).
struct Num {
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    check: Option<fn(i64) -> Option<String>>,
}

const RUNS: &[Num] = &[
    Num { key: "maxConcurrentRuns", label: "Runs at once", unit: "", check: None },
    Num { key: "runsMemoryGb", label: "Memory for agent runs", unit: " GB", check: Some(memory) },
    Num { key: "runsMemoryPerRunGb", label: "Memory per run", unit: " GB", check: Some(memory_per_run) },
    Num { key: "runsCpuCores", label: "CPU for agents", unit: " cores", check: Some(cpu) },
];

const AFTER_SPEND: &[Num] = &[
    Num { key: "maxRunMinutes", label: "Minutes per run", unit: "", check: None },
    Num { key: "maxRunToolCalls", label: "Tool calls per run", unit: "", check: None },
    Num { key: "maxChatMinutes", label: "Minutes per chat answer", unit: "", check: None },
    Num { key: "maxChatToolCalls", label: "Tool calls per chat answer", unit: "", check: None },
];

/// Settings → Screenshots (`LIMITS` in src/lib/screenshotSettings.ts): key, name, unit, lowest, highest.
const SHOTS: &[(&str, &str, &str, i64, i64)] = &[
    ("screenshotsPerRun", "Screenshots per run", "", 1, 30),
    ("screenshotMaxMb", "Largest screenshot", " MB", 1, 50),
    ("screenshotsKeepSets", "Keep per card", " sets", 1, 20),
    ("screenshotsKeepDays", "Delete a finished card’s screenshots after", " days", 0, 365),
];

fn memory(gb: i64) -> Option<String> {
    (gb < 2).then(|| "Memory for agent runs is a whole number of GB, 2 or more.".into())
}

fn memory_per_run(gb: i64) -> Option<String> {
    (gb < 2).then(|| "Memory per run is a whole number of GB, 2 or more.".into())
}

fn cpu(cores: i64) -> Option<String> {
    (cores < 1).then(|| "CPU for agents is a whole number of cores, 1 or more.".into())
}

/// The window's `runsMemoryHint`.
fn memory_hint(s: &Value) -> String {
    let gb = s["computerMemoryGb"].as_i64().unwrap_or(0);
    let has = if gb > 0 { format!("This computer has {gb} GB") } else { String::new() };
    if s["runsMemoryEnforced"].as_bool().unwrap_or(false) {
        if has.is_empty() { "All agent runs together.".into() } else { format!("All agent runs together. {has}.") }
    } else if has.is_empty() {
        "Here Hersir only waits for free memory to start a run.".into()
    } else {
        format!("{has}; here Hersir only waits for free memory to start a run.")
    }
}

/// The window's `runsCpuHint`.
fn cpu_hint(s: &Value) -> String {
    let cores = s["computerCores"].as_i64().unwrap_or(0);
    let has = if cores > 0 { format!("This computer has {cores} cores. ") } else { String::new() };
    let how = match s["runsCpuCap"].as_str().unwrap_or("") {
        "macos" => "Low priority only: macOS has no CPU cap.",
        "no_slice" => "Low priority only: no systemd user session.",
        "no_cpu" => "Low priority only: systemd lacks the cpu controller.",
        _ => "All agents together, at low priority.",
    };
    format!("{has}{how}")
}

/// The window's `controllersNote`: what the agent runs' slice lacks.
fn controllers_note(s: &Value) -> Option<&'static str> {
    let missing: Vec<&str> = s["runsMissingControllers"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let (cpu, io) = (missing.contains(&"cpu"), missing.contains(&"io"));
    match (cpu, io) {
        (true, true) => Some("Agents get no CPU weight, CPU cap or disk priority: your user's systemd doesn't hand Hersir the cpu and io controllers. Run this once to turn them on:"),
        (true, false) => Some("Agents get no CPU weight or CPU cap: your user's systemd doesn't hand Hersir the cpu controller. Run this once to turn it on:"),
        (false, true) => Some("Agents get no disk priority: your user's systemd doesn't hand Hersir the io controller. Run this once to turn it on:"),
        _ => None,
    }
}

const CONTROLLERS_AFTER: &str = "It asks for your password (sudo) and adds one Delegate= line for your user's systemd. It holds once you log out and back in.";
const MEMORY_PER_RUN_HINT: &str = "One run and all it starts. Half of Memory for agent runs until you set it.";

/// The window's `runsAtOnceWarning`, from every team's active agents on a column (`cardAgents`).
fn runs_warning(runs: i64, ctx: &Ctx) -> Option<String> {
    let mut seen = Vec::<String>::new();
    let mut agents = Vec::<(String, i64)>::new();
    for team in &ctx.data.teams {
        let Ok(t) = ctx.source.call("get_team", json!({ "id": team.id })) else { continue };
        let on: Vec<&str> = t["states"].as_array().into_iter().flatten().flat_map(|s| s["agentIds"].as_array().into_iter().flatten()).filter_map(Value::as_str).collect();
        for m in t["members"].as_array().into_iter().flatten() {
            let id = m["actorId"].as_str().unwrap_or("");
            if m["kind"] != "agent" || m["status"] != "active" || !on.contains(&id) || seen.iter().any(|s| s == id) {
                continue;
            }
            seen.push(id.to_string());
            agents.push((m["name"].as_str().unwrap_or("").to_string(), m["maxRuns"].as_i64().unwrap_or(1).max(1)));
        }
    }
    let total: i64 = agents.iter().map(|(_, n)| n).sum();
    if runs < 1 || runs >= total {
        return None;
    }
    let each = agents.iter().map(|(name, n)| format!("{n} for {name}")).collect::<Vec<_>>().join(", ");
    let fix = if total <= 20 {
        format!("Set Runs at once to {total}, or lower an agent's Cards at once on the Team page.")
    } else {
        "Runs at once goes up to 20, so lower some agents' Cards at once on the Team page.".into()
    };
    Some(format!(
        "Your active agents can work on {total} cards at once together ({each}), but Runs at once is {runs}, so some of them can't use all their slots. {fix}"
    ))
}

/// The window's `limitsProblem` for the screenshot values and preview ports, on Settings as they would be saved.
fn limits_problem(s: &Value) -> Option<String> {
    for (key, name, unit, low, high) in SHOTS {
        if let Some(v) = s[*key].as_i64()
            && !(*low..=*high).contains(&v)
        {
            return Some(format!("{name} must be from {low} to {high}{unit}."));
        }
    }
    for key in ["previewPortFrom", "previewPortTo"] {
        if let Some(v) = s[key].as_i64()
            && !(1024..=65535).contains(&v)
        {
            return Some("Preview ports must be from 1024 to 65535.".into());
        }
    }
    let (from, to) = (s["previewPortFrom"].as_i64()?, s["previewPortTo"].as_i64()?);
    if from > to {
        return Some(format!("Preview ports must go from the lower port to the higher one, not from {from} to {to}."));
    }
    let runs = s["maxConcurrentRuns"].as_i64().filter(|r| (1..=20).contains(r))?;
    let room = (to - from + 1) / 10;
    (room < runs).then(|| {
        let what = if room == 1 { "run" } else { "runs" };
        format!("Preview ports must hold at least ten ports for each run at once: {from} to {to} has room for {room} {what}, and Runs at once (Settings → Runs) is {runs}.")
    })
}

/// Saves Settings with `change` made to them, after the window's checks; the reply that loads them again.
fn save_with(ctx: &Ctx, change: impl FnOnce(&mut Value)) -> Result<Reply, String> {
    let mut s = get_settings(ctx.source)?;
    change(&mut s);
    for (key, check) in [("runsMemoryGb", memory as fn(i64) -> Option<String>), ("runsMemoryPerRunGb", memory_per_run), ("runsCpuCores", cpu)] {
        if let Some(why) = s[key].as_i64().and_then(check) {
            return Err(why);
        }
    }
    if let Some(why) = limits_problem(&s) {
        return Err(why);
    }
    save_settings(ctx.source, &s)?;
    Ok(Reply::Wrote(&["settings"]))
}

/// What was typed as a whole number, or the sentence.
fn number(typed: &str, label: &str) -> Result<i64, String> {
    typed.trim().parse::<i64>().map_err(|_| format!("{label} is a whole number."))
}

/// `name  value`, the name in `text-3` in a column of 28 (its longest name, "Tool calls per chat answer"), cut to `w`.
fn field(name: &str, value: Vec<Span<'static>>, w: usize, t: &Theme) -> ratatui::text::Line<'static> {
    let label = 28.min(w / 2).max(1);
    let mut spans = vec![Span::styled(text::pad(&text::cut(name, label.saturating_sub(1)), label), t.faint())];
    spans.extend(value);
    text::cut_line(spans, w)
}

fn on_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

impl Runs {
    fn shown(&self) -> Option<&Value> {
        self.settings.as_ref().and_then(|s| s.as_ref().ok())
    }

    fn num_row(&self, n: &Num, s: &Value, w: usize, t: &Theme) -> Row {
        let v = match s[n.key].as_i64() {
            Some(v) => format!("{v}{}", n.unit),
            None => "Not set".into(),
        };
        Row::act(n.key, field(n.label, value(v, t), w, t))
    }

    fn hint_rows(text: &str, w: usize, t: &Theme) -> Vec<Row> {
        let pad = vec![Span::raw("  ")];
        wrap(&[Span::styled(text.to_string(), t.faint())], w, &pad, &pad).into_iter().map(Row::text).collect()
    }
}

impl Part for Runs {
    fn key(&self) -> &'static str {
        "runs"
    }

    fn title(&self) -> &'static str {
        "Runs and limits"
    }

    fn load(&mut self, ctx: &Ctx) {
        let s = get_settings(ctx.source);
        self.warning = s.as_ref().ok().and_then(|s| s["maxConcurrentRuns"].as_i64()).and_then(|r| runs_warning(r, ctx));
        self.settings = Some(s);
        // as the window: one that can't be read counts as on
        self.ask_lead = Some(ctx.source.call("ask_lead_enabled", json!({})).ok().and_then(|v| v.as_bool()).unwrap_or(true));
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.any(&["settings", "team", "teams", "actors", "workflow_states"]) {
            self.load(ctx);
        }
    }

    fn rows(&self, w: usize, t: &Theme, _ctx: &Ctx) -> Vec<Row> {
        let mut rows = Vec::new();
        let s = match &self.settings {
            None => return note("Loading…", w, t.faint()),
            Some(Err(e)) => return note(&format!("Couldn't load the settings: {e}"), w, t.danger()),
            Some(Ok(s)) => s,
        };
        rows.extend(said(&self.said, w, t));
        rows.push(heading("Runs", w, t));
        rows.extend(note("A run stops at the first of these limits; its agent knows them in advance.", w, t.faint()));
        for n in RUNS {
            rows.push(self.num_row(n, s, w, t));
            match n.key {
                "maxConcurrentRuns" => {
                    rows.extend(Self::hint_rows("All agents together, 1 to 20; each agent also has its own cards at once", w, t));
                    if let Some(warn) = &self.warning {
                        let pad = vec![Span::raw("  ")];
                        rows.extend(wrap(&[Span::styled(warn.clone(), t.warning())], w, &pad, &pad).into_iter().map(Row::text));
                    }
                }
                "runsMemoryGb" => rows.extend(Self::hint_rows(&memory_hint(s), w, t)),
                "runsMemoryPerRunGb" => rows.extend(Self::hint_rows(MEMORY_PER_RUN_HINT, w, t)),
                "runsCpuCores" => rows.extend(Self::hint_rows(&cpu_hint(s), w, t)),
                _ => {}
            }
        }
        if let (Some(head), Some(fix)) = (controllers_note(s), s["runsControllersFix"].as_str()) {
            rows.push(Row::gap());
            rows.extend(note(head, w, t.text()));
            rows.extend(text::pre(fix, w, 2, t.code()).into_iter().map(Row::text));
            rows.extend(note(CONTROLLERS_AFTER, w, t.faint()));
            rows.push(Row::gap());
        }
        let spend = match s["maxRunUsd"].as_f64() {
            Some(usd) => format!("${usd}"),
            None => "No limit".into(),
        };
        rows.push(Row::act("maxRunUsd", field("Spend per run ($)", value(spend, t), w, t)));
        rows.extend(Self::hint_rows("Claude Code stops a run that reaches this amount; other CLIs don't report cost", w, t));
        for n in AFTER_SPEND {
            rows.push(self.num_row(n, s, w, t));
        }
        let paused = s["agentsPaused"].as_bool().unwrap_or(false);
        rows.push(Row::act("agentsPaused", field("Pause all agents", value(on_off(paused), t), w, t)));
        rows.extend(Self::hint_rows(
            if paused { "Paused: no automatic starts from Auto columns. Run still works by hand." } else { "The agents on Auto columns take their cards by themselves." },
            w,
            t,
        ));
        let ask = self.ask_lead.unwrap_or(true);
        rows.push(Row::act("askLead", field("Ask the Chief first", value(on_off(ask), t), w, t)));
        rows.extend(Self::hint_rows(
            if ask { "Agents ask the Chief first. Money, scope, security and deleting come to you." } else { "Off: an agent that needs a decision puts its card in your Inbox at once." },
            w,
            t,
        ));
        rows.push(Row::gap());
        rows.push(heading("Screenshots", w, t));
        for (key, name, unit, low, high) in SHOTS {
            let label = if *key == "screenshotsKeepDays" { "Delete after" } else { name };
            let v = match s[*key].as_i64() {
                Some(0) if *key == "screenshotsKeepDays" => "Never: 0 keeps them".into(),
                Some(v) => format!("{v}{unit}"),
                None => "Not set".into(),
            };
            rows.push(Row::act(*key, field(label, value(v, t), w, t)));
            let hint = match *key {
                "screenshotsPerRun" => "1 to 30; 12 by default. The first ones by file name are kept.".to_string(),
                "screenshotsKeepSets" => "1 to 20; 3 by default. A newer run’s set removes the oldest beyond these.".to_string(),
                "screenshotsKeepDays" => "A finished card’s screenshots, counted from Done or Cancelled: 0 to 365; 30 by default. 0 keeps them.".to_string(),
                _ => format!("{low} to {high}; 10 by default."),
            };
            rows.extend(Self::hint_rows(&hint, w, t));
        }
        let ports = match (s["previewPortFrom"].as_i64(), s["previewPortTo"].as_i64()) {
            (Some(a), Some(b)) => format!("{a} to {b}"),
            _ => "Not set".into(),
        };
        rows.push(Row::act("previewPorts", field("Preview ports", value(ports, t), w, t)));
        rows.extend(Self::hint_rows("Ten ports for each run at once: its preview and the nine after it.", w, t));
        rows
    }

    fn enter(&mut self, id: &str, ctx: &Ctx) -> Reply {
        let Some(s) = self.shown().cloned() else { return Reply::Done };
        self.said = None;
        match id {
            "agentsPaused" => {
                let next = !s["agentsPaused"].as_bool().unwrap_or(false);
                match save_with(ctx, |s| s["agentsPaused"] = json!(next)) {
                    Ok(reply) => reply,
                    Err(why) => Reply::Say(why),
                }
            }
            "askLead" => {
                let next = !self.ask_lead.unwrap_or(true);
                match ctx.source.call("set_ask_lead_enabled", json!({ "on": next })) {
                    Ok(_) => {
                        self.ask_lead = Some(next);
                        Reply::Wrote(&["settings"])
                    }
                    Err(e) => Reply::Say(e.0),
                }
            }
            "maxRunUsd" => {
                let now = s["maxRunUsd"].as_f64().map(|v| v.to_string()).unwrap_or_default();
                ask_text("Spend per run ($)", "Spend per run ($)", now, |typed, ctx| {
                    let usd = if typed.is_empty() {
                        None
                    } else {
                        match typed.replace(',', ".").parse::<f64>() {
                            Ok(v) if v > 0.0 => Some(v),
                            _ => return Err("The spending limit must be a positive amount, or empty for no limit.".into()),
                        }
                    };
                    save_with(ctx, |s| s["maxRunUsd"] = json!(usd))
                })
            }
            "previewPorts" => {
                let now = match (s["previewPortFrom"].as_i64(), s["previewPortTo"].as_i64()) {
                    (Some(a), Some(b)) => format!("{a} to {b}"),
                    _ => String::new(),
                };
                ask_text("Preview ports", "Preview ports", now, |typed, ctx| {
                    let nums: Vec<i64> = typed.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect();
                    let [from, to] = nums[..] else { return Err("Type the first and the last port: 47100 to 47999.".into()) };
                    save_with(ctx, |s| {
                        s["previewPortFrom"] = json!(from);
                        s["previewPortTo"] = json!(to);
                    })
                })
            }
            key => {
                let Some(label) = RUNS.iter().chain(AFTER_SPEND).find(|n| n.key == key).map(|n| n.label).or_else(|| SHOTS.iter().find(|x| x.0 == key).map(|x| x.1)) else {
                    return Reply::Done;
                };
                let check = RUNS.iter().find(|n| n.key == key).and_then(|n| n.check);
                let now = s[key].as_i64().map(|v| v.to_string()).unwrap_or_default();
                let key = key.to_string();
                ask_text(label, label, now, move |typed, ctx| {
                    let n = match (number(typed, label), check) {
                        (Ok(n), Some(check)) => match check(n) {
                            Some(why) => return Err(why),
                            None => n,
                        },
                        (Ok(n), None) => n,
                        (Err(why), Some(check)) => return Err(check(0).unwrap_or(why)),
                        (Err(why), None) => return Err(why),
                    };
                    save_with(ctx, |s| s[key.as_str()] = json!(n))
                })
            }
        }
    }

    fn hint(&self, id: Option<&str>) -> String {
        match id {
            Some("agentsPaused" | "askLead") => "Enter switch".into(),
            Some(_) => "Enter change".into(),
            None => String::new(),
        }
    }
}
