//! Settings → Data and backups (GA-415).
use super::{Part, Row, note};
use crate::theme::Theme;
use crate::views::{Ctx, Reply};

#[derive(Default)]
pub struct Data {}

impl Part for Data {
    fn key(&self) -> &'static str {
        "backups"
    }
    fn title(&self) -> &'static str {
        "Data and backups"
    }
    fn load(&mut self, _ctx: &Ctx) {}
    fn rows(&self, w: usize, t: &Theme, _ctx: &Ctx) -> Vec<Row> {
        note("Loading…", w, t.faint())
    }
    fn enter(&mut self, _id: &str, _ctx: &Ctx) -> Reply {
        Reply::Done
    }
}
