//! hersir-tui: Hersir in the terminal. A client of the Hersir running on this computer (card 3 connects it; until then
//! `--demo` shows the views with sample data). `design/terminal.md` has the views, the keys and the colours.
//!
//! - `source`: where the data comes from (`Source`), and the window's commands typed (`Commands`); `demo` is the demo's.
//! - `app`: the shared data, the panes and their views, the focus, where keys and the mouse go.
//! - `views`: one module per view, listed in `views!` (`views/mod.rs` says how to add one).
//! - `ui`: the layout and the status bar; `term`: taking the terminal and giving it back.
//! - `theme`, `keys`, `text`, `markdown`, `picker`: colours, the key table, text in columns, Markdown, a pick list.
pub mod app;
pub mod demo;
pub mod keys;
pub mod markdown;
pub mod model;
pub mod picker;
pub mod source;
pub mod term;
pub mod text;
pub mod theme;
pub mod ui;
pub mod views;
