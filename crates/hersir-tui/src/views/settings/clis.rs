//! Settings → Coding CLIs (GA-415): Claude Code's program (`claudeBin`, saved with Settings; Detect is `detect_claude`)
//! and the window's More CLIs (`src/components/CliSettings.tsx`, `src/lib/clis.ts`): each CLI added next to Claude Code
//! with its kind, what it runs and its problem; Add CLI asks for each field, Enter on one changes its program, `x`
//! removes it (asks first), Find installed CLIs adds those on your PATH (`list_clis`, `find_clis`, `save_clis`, each saved
//! at once, as in the window).
use super::{Part, Row, ask_text, confirm, field, get_settings, heading, note, said, save_settings, value};
use crate::form::{Ask, Form, Question};
use crate::live::Changed;
use crate::cmdline::Preview;
use crate::finder::Item;
use crate::text::{self, wrap};
use crate::theme::Theme;
use crate::views::{Ctx, Reply};
use ratatui::crossterm::event::KeyEvent;
use ratatui::text::Span;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

const CLAUDE_CODE: &str = "claude_code";

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
struct Cli {
    id: String,
    name: String,
    kind: String,
    command: String,
    env: Vec<String>,
    args: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Status {
    #[serde(flatten)]
    cli: Cli,
    path: Option<String>,
    problem: Option<String>,
}

type Said = Rc<RefCell<Option<(bool, String)>>>;

#[derive(Default)]
pub struct Clis {
    claude_bin: Option<Result<Option<String>, String>>,
    list: Option<Result<Vec<Status>, String>>,
    said: Said,
}

/// `name  value` as `field` lays it out, with a long value (a path) wrapped under itself rather than cut.
fn field_lines(name: &str, value: &str, w: usize, t: &Theme) -> Vec<ratatui::text::Line<'static>> {
    let label = super::LABEL.min(w / 2).max(1);
    let first = vec![Span::styled(text::pad(&text::cut(name, label.saturating_sub(1)), label), t.faint())];
    let rest = vec![Span::raw(" ".repeat(label))];
    text::wrap(&[Span::styled(value.to_string(), t.text())], w, &first, &rest)
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "claude_code" => "Claude Code",
        "codex" => "Codex",
        "gemini" => "Gemini",
        _ => "Other",
    }
}

/// The program each kind usually has.
fn program(kind: &str) -> &'static str {
    match kind {
        "claude_code" => "claude",
        "codex" => "codex",
        "gemini" => "gemini",
        _ => "",
    }
}

/// The window's `cliSummary`: what it runs.
fn summary(s: &Status) -> String {
    let prog = s.path.clone().filter(|p| !p.is_empty()).unwrap_or_else(|| if s.cli.command.is_empty() { "found when needed".into() } else { s.cli.command.clone() });
    let env = if s.cli.env.is_empty() { String::new() } else { format!("{} ", s.cli.env.join(" ")) };
    let args = if s.cli.kind == "other" && !s.cli.args.is_empty() { format!(" {}", s.cli.args) } else { String::new() };
    format!("{env}{prog}{args}")
}

/// Saves the CLIs added next to Claude Code, as the window's `saveClis`; says `done` when it worked.
fn store(ctx: &Ctx, clis: &[Cli], done: String, said: &Said) -> Result<Reply, String> {
    ctx.source.call("save_clis", json!({ "clis": clis })).map_err(|e| e.0)?;
    *said.borrow_mut() = Some((true, done));
    Ok(Reply::Wrote(&["settings"]))
}

impl Clis {
    fn added(&self) -> Vec<Cli> {
        match &self.list {
            Some(Ok(l)) => l.iter().filter(|c| c.cli.id != CLAUDE_CODE).map(|c| c.cli.clone()).collect(),
            _ => Vec::new(),
        }
    }

    /// Add CLI: its name, kind, program (the kind's own to start with), environment and, for Other, its arguments.
    fn add_form(&self) -> Reply {
        let added = self.added();
        let said = self.said.clone();
        let kinds = ["codex", "gemini", "claude_code", "other"].iter().map(|k| Item::new(*k, *k, kind_label(k), "")).collect::<Vec<_>>();
        let questions = vec![
            Question::new("name", "Name", |_, _| Ask::Text { default: String::new(), need: Some("Give the CLI a name."), editor: false }),
            Question::new("kind", "Kind", move |_, _| Ask::One { items: kinds.clone(), default: Some("codex".into()), preview: Preview::None }),
            Question::new("command", "Program", |a, _| Ask::Text {
                default: program(&a.one("kind").unwrap_or_default()).to_string(),
                need: Some("Type the program: a name on your PATH or its path."),
                editor: false,
            }),
            Question::new("env", "Environment", |_, _| Ask::Text { default: String::new(), need: None, editor: false }),
            Question::new("args", "Arguments", |_, _| Ask::Text { default: String::new(), need: None, editor: false }),
        ];
        Reply::Form(Box::new(Form::new(
            "Add a CLI",
            questions,
            "Add CLI",
            "Enter adds it · Esc adds nothing",
            Box::new(move |a, ctx| {
                let kind = a.one("kind").unwrap_or_else(|| "codex".into());
                let cli = Cli {
                    id: String::new(),
                    name: a.text("name").trim().to_string(),
                    command: a.text("command").trim().to_string(),
                    env: a.text("env").split_whitespace().map(str::to_string).collect(),
                    args: if kind == "other" { a.text("args").trim().to_string() } else { String::new() },
                    kind,
                };
                let done = format!("Saved {}.", cli.name);
                let mut next = added.clone();
                next.push(cli);
                store(ctx, &next, done, &said)
            }),
        )))
    }

    fn ask_remove(&self, id: &str) -> Reply {
        let added = self.added();
        let Some(c) = added.iter().find(|c| c.id == id).cloned() else { return Reply::Done };
        let said = self.said.clone();
        confirm(format!("Remove {}?", c.name), "Enter removes it · Esc keeps it", move |ctx| {
            let rest: Vec<Cli> = added.iter().filter(|o| o.id != c.id).cloned().collect();
            store(ctx, &rest, format!("Removed {}.", c.name), &said)
        })
    }
}

impl Part for Clis {
    fn key(&self) -> &'static str {
        "clis"
    }

    fn title(&self) -> &'static str {
        "Coding CLIs"
    }

    fn load(&mut self, ctx: &Ctx) {
        self.claude_bin = Some(get_settings(ctx.source).map(|s| s["claudeBin"].as_str().map(str::to_string)));
        self.list = Some(
            ctx.source
                .call("list_clis", json!({}))
                .map_err(|e| e.0)
                .and_then(|v| serde_json::from_value(v).map_err(|e| format!("Hersir's answer didn't fit: {e}"))),
        );
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.any(&["settings"]) {
            self.load(ctx);
        }
    }

    fn rows(&self, w: usize, t: &Theme, _ctx: &Ctx) -> Vec<Row> {
        let mut rows = vec![heading("Coding CLIs", w, t)];
        rows.extend(note("Agents run one of these in their worktree; each picks its own under Runs on.", w, t.faint()));
        rows.extend(said(&self.said.borrow(), w, t));
        match &self.claude_bin {
            None => {}
            Some(Err(e)) => rows.extend(note(&format!("Couldn't load the settings: {e}"), w, t.danger())),
            Some(Ok(bin)) => {
                let shown = bin.clone().filter(|b| !b.is_empty()).unwrap_or_else(|| "Not set".into());
                for (i, line) in field_lines("Claude Code", &shown, w, t).into_iter().enumerate() {
                    rows.push(if i == 0 { Row::act("claudeBin", line) } else { Row::text(line) });
                }
                rows.push(Row::act("detect", field("", value("Detect", t), w, t)));
                rows.extend(note("Its program. Detect looks in your shell and the usual install folders.", w, t.faint()));
            }
        }
        rows.push(Row::gap());
        rows.push(heading("More CLIs", w, t));
        let list = match &self.list {
            None => {
                rows.extend(note("Looking for your CLIs…", w, t.faint()));
                return rows;
            }
            Some(Err(e)) => {
                rows.extend(note(e, w, t.danger()));
                return rows;
            }
            Some(Ok(l)) => l,
        };
        let added: Vec<&Status> = list.iter().filter(|c| c.cli.id != CLAUDE_CODE).collect();
        if added.is_empty() {
            rows.extend(note("Only Claude Code so far.", w, t.faint()));
        }
        let pad = vec![Span::raw("  ")];
        for c in added {
            let line = vec![Span::styled(c.cli.name.clone(), t.strong()), Span::styled(format!(" · {}", kind_label(&c.cli.kind)), t.faint())];
            rows.push(Row::act(c.cli.id.clone(), text::cut_line(line, w)));
            rows.extend(wrap(&[Span::styled(summary(c), t.dim())], w, &pad, &pad).into_iter().map(Row::text));
            if let Some(p) = c.problem.as_ref().filter(|p| !p.is_empty()) {
                rows.extend(wrap(&[Span::styled(p.clone(), t.warning())], w, &pad, &pad).into_iter().map(Row::text));
            }
        }
        rows.push(Row::act("add", text::cut_line(vec![Span::styled("Add CLI", t.text())], w)));
        rows.push(Row::act("find", text::cut_line(vec![Span::styled("Find installed CLIs", t.text())], w)));
        rows.extend(note("Saved as soon as you add, change or remove one.", w, t.faint()));
        rows
    }

    fn enter(&mut self, id: &str, ctx: &Ctx) -> Reply {
        *self.said.borrow_mut() = None;
        match id {
            "claudeBin" => {
                let now = self.claude_bin.clone().and_then(Result::ok).flatten().unwrap_or_default();
                ask_text("Claude Code", "Program", now, |typed, ctx| {
                    let mut s = get_settings(ctx.source)?;
                    s["claudeBin"] = if typed.is_empty() { json!(null) } else { json!(typed) };
                    save_settings(ctx.source, &s)?;
                    Ok(Reply::Wrote(&["settings"]))
                })
            }
            "detect" => match ctx.source.call("detect_claude", json!({})) {
                Ok(v) => match v.as_str() {
                    Some(p) => {
                        let saved = get_settings(ctx.source).and_then(|mut s| {
                            s["claudeBin"] = json!(p);
                            save_settings(ctx.source, &s)
                        });
                        match saved {
                            Ok(()) => {
                                *self.said.borrow_mut() = Some((true, format!("Found Claude Code at {p}")));
                                Reply::Wrote(&["settings"])
                            }
                            Err(why) => Reply::Say(why),
                        }
                    }
                    None => {
                        *self.said.borrow_mut() = Some((false, "Claude Code was not found. Install it, or type the path to the claude program.".into()));
                        Reply::Done
                    }
                },
                Err(e) => Reply::Say(e.0),
            },
            "add" => self.add_form(),
            "find" => {
                let found: Result<Vec<Cli>, String> = ctx
                    .source
                    .call("find_clis", json!({}))
                    .map_err(|e| e.0)
                    .and_then(|v| serde_json::from_value(v).map_err(|e| format!("Hersir's answer didn't fit: {e}")));
                match found {
                    Err(why) => Reply::Say(why),
                    Ok(found) if found.is_empty() => {
                        *self.said.borrow_mut() = Some((true, "No other coding CLIs found on your PATH. Add one by hand.".into()));
                        Reply::Done
                    }
                    Ok(found) => {
                        let names = found.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(", ");
                        let mut next = self.added();
                        next.extend(found);
                        match store(ctx, &next, format!("Added {names}."), &self.said) {
                            Ok(r) => r,
                            Err(why) => Reply::Say(why),
                        }
                    }
                }
            }
            cli => {
                let added = self.added();
                let Some(c) = added.iter().find(|c| c.id == cli).cloned() else { return Reply::Done };
                let said = self.said.clone();
                ask_text(&format!("{}'s program", c.name), "Program", c.command.clone(), move |typed, ctx| {
                    if typed.is_empty() {
                        return Err("Type the program: a name on your PATH or its path.".into());
                    }
                    let next: Vec<Cli> = added.iter().map(|o| if o.id == c.id { Cli { command: typed.to_string(), ..o.clone() } } else { o.clone() }).collect();
                    store(ctx, &next, format!("Saved {}.", c.name), &said)
                })
            }
        }
    }

    fn key_on(&mut self, id: Option<&str>, k: KeyEvent, _ctx: &Ctx) -> Reply {
        match id {
            Some(id) if crate::keys::is(&k, 'x') && !["claudeBin", "detect", "add", "find"].contains(&id) => self.ask_remove(id),
            _ => Reply::Ignored,
        }
    }

    fn hint(&self, id: Option<&str>) -> String {
        match id {
            Some("claudeBin") => "Enter change the program".into(),
            Some("detect") => "Enter look for Claude Code".into(),
            Some("add") => "Enter add a CLI: its name, kind and program".into(),
            Some("find") => "Enter find the CLIs on your PATH".into(),
            Some(_) => "Enter change its program · x remove (asks first)".into(),
            None => String::new(),
        }
    }
}
