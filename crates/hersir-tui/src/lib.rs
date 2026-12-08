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
//! - `theme`, `keys`, `text`, `markdown`, `picker`: colours, the key table, text in columns, Markdown, a pick list.
pub mod app;
pub mod approvals;
pub mod client;
pub mod demo;
pub mod diff;
pub mod editor;
pub mod handoff;
pub mod hersir;
pub mod images;
pub mod inbox;
pub mod key;
pub mod keys;
pub mod live;
pub mod markdown;
pub mod model;
pub mod parts;
pub mod picker;
pub mod source;
pub mod start;
pub mod term;
pub mod text;
pub mod theme;
pub mod ui;
pub mod views;
