//! The files on a card, on its project and on its project's client (`list_files`), each part under its name. Enter opens
//! the selected file in the app the system opens it with; `e` reads a text file in your editor (`$VISUAL` or `$EDITOR`,
//! else nano; notepad on Windows). Both get a read-only copy under the file's name: Hersir's own file never changes.
use crate::parts::{self, Listed, row};
use super::{About, Ctx, Reply, Route, View, ViewInfo};
use crate::handoff::{self, Handoff};
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::source::{Commands, SourceError};
use crate::text::{self, wrap};
use crate::theme::Theme;
use gizai_core::model::{FileRow, Task};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use std::path::PathBuf;

pub const INFO: ViewInfo = ViewInfo { name: "files", title: "Files", keys: KEYS, commands: &[], open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The file above, below"),
    help("Enter", "Open it in its app"),
    help("e", "Read a text file in your editor (a copy)"),
    help("g G  Home End", "The first, the last"),
    help("Esc", "Back to the card"),
];

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let id = route.id.clone().unwrap_or_default();
    let mut v = Files { task: parts::task(&id, ctx), id, parts: Vec::new(), selected: 0, top: 0, page: 1, listed: Listed::default(), built_for: None, list: Rect::default() };
    v.load(ctx);
    Box::new(v)
}

fn err(e: SourceError) -> String {
    e.0
}

pub struct Files {
    id: String,
    task: Option<Task>,
    /// The card's, its project's and its client's files, each with its heading.
    parts: Vec<Part>,
    selected: usize,
    top: usize,
    page: usize,
    listed: Listed,
    built_for: Option<u16>,
    list: Rect,
}

struct Part {
    heading: String,
    files: Result<Vec<FileRow>, String>,
}

impl Files {
    fn load(&mut self, ctx: &Ctx) {
        let s = ctx.source;
        let mut parts = Vec::new();
        let ident = self.task.as_ref().map(|t| t.identifier.clone()).unwrap_or_else(|| "This card".into());
        parts.push(Part { heading: format!("Card {ident}"), files: s.list_files("task", &self.id).map_err(err) });
        let project = self.task.as_ref().and_then(|t| t.project_id.as_deref()).and_then(|id| ctx.data.project(id));
        if let Some(p) = project {
            parts.push(Part { heading: format!("Project {}", p.name), files: s.list_files("project", &p.id).map_err(err) });
            if let Some(client) = &p.client_id {
                let name = p.client_name.clone().unwrap_or_else(|| "its client".into());
                parts.push(Part { heading: format!("Client {name}"), files: s.list_files("client", client).map_err(err) });
            }
        }
        self.parts = parts;
        self.built_for = None;
        self.selected = self.selected.min(self.all().len().saturating_sub(1));
    }

    fn all(&self) -> Vec<&FileRow> {
        self.parts.iter().flat_map(|p| p.files.as_ref().map(|f| f.iter().collect::<Vec<_>>()).unwrap_or_default()).collect()
    }

    /// Where Hersir keeps the selected file, and its name and type.
    fn here(&self, ctx: &Ctx) -> Result<(PathBuf, FileRow, Option<String>), String> {
        let file = self.all().get(self.selected).map(|f| (*f).clone()).ok_or_else(String::new)?;
        let here = ctx.source.open_file(&file.id).map_err(err)?;
        let mime = here.mime.clone().or_else(|| file.mime.clone());
        Ok((PathBuf::from(here.path), file, mime))
    }

    fn build(&mut self, w: u16, t: &Theme) {
        let w = w as usize;
        let mut l = Listed::default();
        for part in &self.parts {
            l.gap();
            let count = part.files.as_ref().map(|f| format!(" {}", f.len())).unwrap_or_default();
            l.line(text::cut_line(vec![Span::styled(part.heading.clone(), t.strong()), Span::styled(count, t.faint())], w));
            match &part.files {
                Err(e) => {
                    let pad = vec![Span::raw("  ")];
                    for line in wrap(&[Span::styled(format!("Couldn't load them: {e}"), t.danger())], w, &pad, &pad) {
                        l.line(line);
                    }
                }
                Ok(files) if files.is_empty() => l.line(Line::from(Span::styled("  No files.", t.faint()))),
                Ok(files) => {
                    for file in files {
                        let left = vec![Span::raw("  "), Span::styled(file.name.clone(), t.text())];
                        l.item(row(left, vec![Span::styled(text::bytes(file.size_bytes), t.faint())], w));
                    }
                }
            }
        }
        self.listed = l;
        self.built_for = Some(w as u16);
    }

    fn open_selected(&self, ctx: &Ctx) -> Reply {
        match self.here(ctx) {
            Ok((path, file, _)) => Reply::Hand(Handoff::Open { path, name: file.name }),
            Err(why) if why.is_empty() => Reply::Done,
            Err(why) => Reply::Say(why),
        }
    }
}

impl View for Files {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    /// Its card, for the commands that act on the card in view.
    fn about(&self) -> About {
        About { card: Some(self.id.clone()), project: self.task.as_ref().and_then(|t| t.project_id.clone()), team: None, ..About::default() }
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("get_task") {
            self.task = parts::task(&self.id, ctx).or(self.task.take());
        }
        if changed.read("list_files") || changed.read_without_counts("list_projects") {
            self.load(ctx);
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        let n = self.all().len();
        if k.code == KeyCode::Enter {
            return self.open_selected(ctx);
        }
        if is(&k, 'e') {
            return match self.here(ctx) {
                Ok((path, file, mime)) if handoff::is_text(&path, mime.as_deref()) => Reply::Hand(Handoff::Read { path, name: file.name }),
                Ok((_, file, _)) => Reply::Say(format!("{} isn't text: Enter opens it in its app.", file.name)),
                Err(why) if why.is_empty() => Reply::Done,
                Err(why) => Reply::Say(why),
            };
        }
        let last = n.saturating_sub(1);
        self.selected = match movement(&k) {
            Some(Move::Up) => self.selected.saturating_sub(1),
            Some(Move::Down) => (self.selected + 1).min(last),
            Some(Move::PageUp) => self.selected.saturating_sub(self.page),
            Some(Move::PageDown) => (self.selected + self.page).min(last),
            Some(Move::Top) => 0,
            Some(Move::Bottom) => last,
            _ => return Reply::Ignored,
        };
        Reply::Done
    }

    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        let last = self.all().len().saturating_sub(1);
        match m.kind {
            MouseEventKind::ScrollUp => self.selected = self.selected.saturating_sub(1),
            MouseEventKind::ScrollDown => self.selected = (self.selected + 1).min(last),
            MouseEventKind::Down(MouseButton::Left) => match self.listed.item_at(self.list, self.top, m.row) {
                Some(i) if i == self.selected => return self.open_selected(ctx),
                Some(i) => self.selected = i,
                None => return Reply::Ignored,
            },
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 4 || area.height == 0 {
            return;
        }
        let w = area.width.saturating_sub(2);
        if self.built_for != Some(w) {
            self.build(w, ctx.theme);
        }
        let body = Rect { x: area.x, y: area.y + 1, width: area.width, height: area.height.saturating_sub(1) };
        self.page = body.height.max(1) as usize;
        self.list = body;
        self.listed.draw(f, body, self.selected, &mut self.top, ctx);
        let place = parts::place(self.top, body.height as usize, self.listed.lines.len());
        parts::header(f, area, ctx, self.task.as_ref(), "Files", None, &place);
    }
}
