//! Settings → Remote (GA-415).
use super::{Part, Row, note};
use crate::theme::Theme;
use crate::views::{Ctx, Reply};

#[derive(Default)]
pub struct Remote {}

impl Part for Remote {
    fn key(&self) -> &'static str {
        "remote"
    }
    fn title(&self) -> &'static str {
        "Remote"
    }
    fn load(&mut self, _ctx: &Ctx) {}
    fn rows(&self, w: usize, t: &Theme, _ctx: &Ctx) -> Vec<Row> {
        note("Loading…", w, t.faint())
    }
    fn enter(&mut self, _id: &str, _ctx: &Ctx) -> Reply {
        Reply::Done
    }
}
