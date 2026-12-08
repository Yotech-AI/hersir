//! Settings → MCP servers (GA-415).
use super::{Part, Row, note};
use crate::theme::Theme;
use crate::views::{Ctx, Reply};

#[derive(Default)]
pub struct Mcp {}

impl Part for Mcp {
    fn key(&self) -> &'static str {
        "mcp"
    }
    fn title(&self) -> &'static str {
        "MCP servers"
    }
    fn load(&mut self, _ctx: &Ctx) {}
    fn rows(&self, w: usize, t: &Theme, _ctx: &Ctx) -> Vec<Row> {
        note("Loading…", w, t.faint())
    }
    fn enter(&mut self, _id: &str, _ctx: &Ctx) -> Reply {
        Reply::Done
    }
}
