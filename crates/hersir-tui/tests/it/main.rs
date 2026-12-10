//! hersir-tui's tests (one test program; `support` has what they share, `fake` a fake Hersir that speaks its client API). Snapshots of the screens are in
//! `tests/it/snapshots/`: `HERSIR_TUI_SNAPSHOTS=update cargo test -p hersir-tui` writes them again after a change on
//! purpose; read the diff before committing it.
mod actions;
mod board;
mod card;
mod changes;
mod chief;
mod client;
mod colours;
mod commands;
mod config_file;
mod fake;
mod ga434_names;
mod handoff;
mod inbox;
mod keys;
mod layout;
mod live;
mod manage;
mod onboarding;
mod outside;
mod program;
mod runs;
mod sections;
mod setup;
mod started;
mod support;
mod tabs;
mod views;
