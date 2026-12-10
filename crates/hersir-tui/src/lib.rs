//! hersir-tui: Hersir in the terminal. A client of the Hersir running on this computer, started in the background when
//! it doesn't run; `--demo` shows the views with sample data. `design/terminal.md` has the views, the keys and the
//! colours.
//!
//! - `source`: where the data comes from (`Source`), and the window's commands typed (`Commands`); `demo` is the demo's,
//!   `hersir` the real one: the Hersir on this computer, live, reconnecting when it is lost.
//! - `client`: Hersir's client API (contract C1) on its socket: the hello, `call`, `watch`, `attach`. `key`: the terminal
//!   key in the keychain. `start`: finding and starting Hersir. `live`: what its events change.
//! - `app`: the shared data, the panes and their views, the focus, where keys and the mouse go.
//! - `views`: one module per view, listed in `views!` (`views/mod.rs` says how to add one).
//! - `ui`: the layout and the status bar; `term`: taking the terminal and giving it back.
//! - `handoff`: your editor or shell in a card's worktree, a file in its app, the browser; `images`: whether the terminal
//!   draws pictures; `diff`: a changed file's lines; `parts`: what the card's Changes,
//!   Screenshots and Files views share.
//! - `actions`: a card's actions (new, edit, move, fields, comments, archive, Run, Stop, Continue, holds), from its keys,
//!   its menu and its commands; `form`: questions one at a time with a summary (`>card add`), reused by later cards.
//! - `manage`: new and change for projects, clients and contacts, a team's columns, agents, people and labels, with the
//!   window's commands; `setup`: the first-time setup's questions and what Start makes, by the rules in `onboarding`
//!   (the window's, src/lib/onboarding.ts), asking Hersir in turn while the screen draws (`job`); `table`: what the lists and pages of those share (rows to select, columns that fit).
//! - `commands`: the commands typed after `>` (each view lists its own in its `INFO`; those of no view are here);
//!   `cmdline`: the command line, the search and every pick, on the bottom line; `finder`: the fuzzy finder (fzf's
//!   matching); `folder`: a project's files for `>edit`; `sidebar`: Hersir's sections at the left edge.
//! - `emulator`: the terminal inside the Chief's pane (`views/chief.rs`): its screen from the CLI's output, keys as a
//!   terminal sends them, paste, and answers to what the CLI asks its terminal.
//! - `theme`, `keys`, `text`, `markdown`: colours, the key table, text in columns, Markdown.
//! - `config`: the settings file (`config.toml`) and hersir-tui's own state (`state.toml`); `bindings`: your keys
//!   (`[keys]`); `outside`: what the terminal around it is told (the status as OSC 7501, the title, the bell).
pub mod actions;
pub mod app;
pub mod approvals;
pub mod bindings;
pub mod client;
pub mod cmdline;
pub mod commands;
pub mod config;
pub mod demo;
pub mod diff;
pub mod editor;
pub mod emulator;
pub mod finder;
pub mod folder;
pub mod form;
pub mod handoff;
pub mod hersir;
pub mod images;
pub mod inbox;
pub mod job;
pub mod key;
pub mod keys;
pub mod live;
pub mod manage;
pub mod markdown;
pub mod model;
pub mod onboarding;
pub mod outside;
pub mod parts;
pub mod setup;
pub mod sidebar;
pub mod source;
pub mod start;
pub mod table;
pub mod term;
pub mod text;
pub mod theme;
pub mod ui;
pub mod views;
