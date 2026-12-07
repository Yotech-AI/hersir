//! hersir-tui's tests (one test program; `support` has what they share). Snapshots of the screens are in
//! `tests/it/snapshots/`: `HERSIR_TUI_SNAPSHOTS=update cargo test -p hersir-tui` writes them again after a change on
//! purpose; read the diff before committing it.
mod board;
mod card;
mod colours;
mod keys;
mod layout;
mod program;
mod support;
mod views;
