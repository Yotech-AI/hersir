//! HT-88: a repository's AGENTS.md, the rules for every coding agent there (docs/research/agents-md-and-memory.md, 5.1). Codex
//! reads it itself, Claude Code through CLAUDE.md's `@AGENTS.md`, Gemini when its settings name it (`cli::gemini_settings`). A
//! card run's "How this run works" names it with its size (`prompt::rules_section`, `run_line`), and a Coordinator gets its
//! code copy's in its message (`coordinator_part`).
//!
//! Its limit counts the project's own text only: a block Laravel Boost generates (`<laravel-boost-guidelines>` …
//! `</laravel-boost-guidelines>`) doesn't count (`own_chars`). Nothing refuses a file over it: the Coordinator plans a card
//! that makes it shorter.

use std::path::Path;

/// The file's name, at the root of a repository (a card's worktree, a Coordinator's copy of the code).
pub const FILE: &str = "AGENTS.md";

/// At most this many characters of a project's own text (`own_chars`).
pub const LIMIT: usize = 10_000;

/// The tags around the block Laravel Boost generates (`php artisan boost:update` rewrites it).
const BOOST_OPEN: &str = "<laravel-boost-guidelines>";
const BOOST_CLOSE: &str = "</laravel-boost-guidelines>";

/// The characters (Unicode scalar values) of `text` outside its `<laravel-boost-guidelines>` … `</laravel-boost-guidelines>`
/// blocks, tags included. An opening tag without its closing one isn't a block: it and what follows count. A Windows line
/// end (CRLF) counts as one, so a checkout on Windows has the same size as one on Linux or macOS.
pub fn own_chars(text: &str) -> usize {
    let count = |s: &str| s.chars().count() - s.matches("\r\n").count();
    let mut own = 0;
    let mut rest = text;
    while let Some(start) = rest.find(BOOST_OPEN) {
        let after = &rest[start + BOOST_OPEN.len()..];
        let Some(end) = after.find(BOOST_CLOSE) else { break };
        own += count(&rest[..start]);
        rest = &after[end + BOOST_CLOSE.len()..];
    }
    own + count(rest)
}

/// A folder's AGENTS.md as it is now: its text, and how many characters of it are the project's own (`own_chars`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentsMd {
    pub text: String,
    pub own: usize,
}

impl AgentsMd {
    pub fn from_text(text: String) -> AgentsMd {
        let own = own_chars(&text);
        AgentsMd { text, own }
    }

    /// Over its limit: more than `LIMIT` characters of its own.
    pub fn over(&self) -> bool {
        self.own > LIMIT
    }
}

/// The `AGENTS.md` at the root of `dir`. None when there is none, it can't be read (a folder of that name, no rights, not
/// UTF-8), or it has nothing but white space.
pub fn read(dir: &Path) -> Option<AgentsMd> {
    let text = std::fs::read_to_string(dir.join(FILE)).ok()?;
    (!text.trim().is_empty()).then(|| AgentsMd::from_text(text))
}

/// `n` with a comma between each group of three digits, like 7,412 and 10,000.
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The line in a card run's "How this run works" (`prompt::rules_section`) when its worktree has an AGENTS.md with `own`
/// characters of its own text, on every CLI.
pub fn run_line(own: usize) -> String {
    format!("This repository's AGENTS.md has its rules for every coding agent ({} of 10,000 characters of its own text). Read it first \
if your CLI didn't load it. What the next agent here needs to know (a command, a convention, a gotcha) goes in it, in this pull request, \
in its section and within its limit; never a secret.", thousands(own))
}

/// The heading over the file in a Coordinator's message (`coordinator_part`).
pub fn heading(own: usize) -> String {
    format!("## AGENTS.md ({} of 10,000 characters)", thousands(own))
}

/// The line after the file in a Coordinator's message when it is over its limit.
pub const OVER_LIMIT: &str = "(AGENTS.md is over its limit of 10,000 characters: plan a card that makes it shorter.)";

/// A Coordinator's AGENTS.md as its message gives it: the heading, the file, and when it is over its limit, `OVER_LIMIT`.
pub fn coordinator_part(md: &AgentsMd) -> String {
    let mut part = format!("{}\n\n{}", heading(md.own), md.text.trim());
    if md.over() {
        part.push_str("\n\n");
        part.push_str(OVER_LIMIT);
    }
    part
}

/// The fingerprint of what a Coordinator's session was told of its AGENTS.md (`coordinator_part`): its SHA-256, in hex. A
/// changed file has another one.
pub fn fingerprint(md: &AgentsMd) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(md.text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}
