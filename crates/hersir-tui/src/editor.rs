//! A longer text in your own editor: `$VISUAL`, else `$EDITOR`, else `nano` (on Windows `notepad`), on a file of its own
//! in the temporary folder that starts with the text so far. hersir-tui gives the terminal to the editor meanwhile
//! (`term::suspend`) and takes it back after (`term::resume`): the program does that around `edit`.
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// The editor's program and its arguments: `$VISUAL`, else `$EDITOR` (each as a shell splits it: `code --wait`), else
/// `nano`, on Windows `notepad`.
pub fn command(env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    for var in ["VISUAL", "EDITOR"] {
        if let Some(value) = env(var) {
            let words = split(&value);
            if !words.is_empty() {
                return words;
            }
        }
    }
    vec![if cfg!(windows) { "notepad" } else { "nano" }.to_string()]
}

/// A command line in words, as a shell splits it: spaces apart, quotes ('…' or "…") kept together, a backslash before a
/// character on Unix.
pub fn split(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, '\\') if !cfg!(windows) => {
                if let Some(next) = chars.next() {
                    word.push(next);
                    started = true;
                }
            }
            (None, c) if c.is_whitespace() => {
                if started || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => word.push(c),
        }
    }
    if started || !word.is_empty() {
        words.push(word);
    }
    words
}

/// A file of its own for each edit.
fn file() -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("hersir-answer-{}-{n}.md", std::process::id()))
}

/// Opens the editor on `text` and waits for it to close: what it saved, or why it didn't open. The file is removed after.
/// Call it with the terminal given back (`term::suspend`).
pub fn edit(text: &str) -> Result<String, String> {
    let words = command(|k| std::env::var(k).ok().filter(|v| !v.trim().is_empty()));
    let (program, args) = words.split_first().expect("command always names a program");
    let path = file();
    std::fs::write(&path, text).map_err(|e| format!("Couldn't write the answer's file ({}): {e}", path.display()))?;
    let status = Command::new(program).args(args).arg(&path).status();
    let read = std::fs::read_to_string(&path);
    let _ = std::fs::remove_file(&path);
    match status {
        Err(e) => Err(format!("Couldn't open {program}: {e}. Set $VISUAL or $EDITOR to the editor you use.")),
        Ok(s) if !s.success() => Err(format!("{program} ended with an error ({s}): nothing was sent.")),
        Ok(_) => read.map_err(|e| format!("Couldn't read the answer back: {e}")),
    }
}
