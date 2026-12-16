//! HT-100: Other's own part (`kinds::Row`): any program, with your own arguments (`{prompt}`, `{model}`), its output read as
//! plain text (`cli::Text`), for card runs only. Hersir knows nothing of what it can do, how you sign in or its models.
use crate::cli::{CliSpec, Kind, TaskRun};
use crate::kinds::{Models, Row};
use crate::process::Exec;
use crate::wire::Abilities;

pub const ROW: Row = Row {
    kind: Kind::Other,
    key: "other",
    can: Abilities {
        chat: false, asks: false, always_allow: false, text_as_written: false, says: false, context: false, limits: false, cost: false,
        models: false,
    },
    task,
    chat: None,
    // Hersir knows of none: its key goes in its lines in Settings → Coding CLIs
    keeps: &[],
    login_hint: None,
    login_check: None,
    models: Models::None,
    hersir_tool: |_| None,
    version: None,
};

/// A card's run: its own arguments (`other_args`), the prompt on stdin when no argument takes it.
pub fn task(cli: &CliSpec, run: &TaskRun) -> Exec {
    let (args, on_stdin) = other_args(&cli.args, &run.prompt, run.model.as_deref());
    Exec { bin: cli.bin.clone(), args, env: cli.env.clone(), stdin: if on_stdin { run.prompt.clone() } else { String::new() }, kind: Some(cli.kind),
           ..Exec::default() }
}

/// Splits arguments the way a shell would for plain words and '…' or "…" quotes (no variables, no globs).
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => { if let Some(n) = chars.next() { cur.push(n); } }
            (Some(_), c) => cur.push(c),
            (None, '\'' | '"') => { quote = Some(c); started = true; }
            (None, '\\') => { if let Some(n) = chars.next() { cur.push(n); started = true; } }
            (None, c) if c.is_whitespace() => {
                if started || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                started = false;
            }
            (None, c) => cur.push(c),
        }
    }
    if started || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// An Other CLI's arguments, and whether the prompt goes in on stdin (when no argument takes `{prompt}`).
pub fn other_args(template: &str, prompt: &str, model: Option<&str>) -> (Vec<String>, bool) {
    let mut out: Vec<String> = vec![];
    let mut on_stdin = true;
    for t in split_args(template) {
        if t.contains("{model}") {
            match model {
                Some(m) => out.push(t.replace("{model}", m)),
                // No model: leave out this argument, and the option before it when that takes it as its value
                // (`-m {model}`). An option that holds it itself (`--model={model}`) goes alone.
                None => if !t.starts_with('-') && out.last().is_some_and(|p| p.starts_with('-') && !p.contains('=')) { out.pop(); },
            }
            continue;
        }
        if t.contains("{prompt}") {
            on_stdin = false;
        }
        out.push(t.replace("{prompt}", prompt));
    }
    (out, on_stdin)
}
