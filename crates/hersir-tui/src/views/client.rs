//! A client's page (GA-414), as the window's client page: its name, kind and status; its details (every field of the
//! window's, `—` for an empty one); its notes; its contacts (the primary one marked); its projects.
//!
//! Enter on a contact changes it (the window's contact form, on its summary), on a project opens its page. `c` adds a
//! contact, `x` removes the selected one (after you say yes), `e` changes the client, `d` writes its notes in your
//! editor.
use super::{About, Ctx, Reply, Route, View, ViewInfo};
use crate::keys::{KeyHelp, help, is};
use crate::live::Changed;
use crate::manage::{self, cap};
use crate::source::Commands;
use crate::table::{self, Out, Rows, Shown, field, heading};
use crate::text::cut_line;
use gizai_core::model::{Client, Contact, Project};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

pub const INFO: ViewInfo = ViewInfo { name: "client", title: "Client", keys: KEYS, commands: &[], open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The contact or project above, below"),
    help("Enter", "Change the selected contact, or open the project"),
    help("c", "Add a contact"),
    help("x", "Remove the selected contact (asks first)"),
    help("e", "Change the client (>client edit)"),
    help("d", "Write its notes in your editor"),
    help("Esc", "Back"),
];

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = ClientPage { id: route.id.clone().unwrap_or_default(), client: Err(String::new()), contacts: Ok(Vec::new()), projects: Vec::new(), rows: Rows::page() };
    v.load(ctx);
    Box::new(v)
}

pub struct ClientPage {
    id: String,
    client: Result<Client, String>,
    contacts: Result<Vec<Contact>, String>,
    /// Its projects with their counts, as the window's client page lists them (`list_projects`); what can't be loaded
    /// keeps what it had.
    projects: Vec<Project>,
    rows: Rows,
}

impl ClientPage {
    fn load(&mut self, ctx: &Ctx) {
        self.client = ctx.source.get_client(&self.id).map_err(|e| e.0);
        self.contacts = ctx.source.list_contacts(&self.id).map_err(|e| e.0);
        if let Ok(ps) = ctx.source.list_projects() {
            let mut ps: Vec<Project> = ps.into_iter().filter(|p| p.client_id.as_deref() == Some(self.id.as_str())).collect();
            ps.sort_by_key(|p| p.key.clone());
            self.projects = ps;
        }
        self.rows.set_order(self.ids());
    }

    fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.contacts.as_ref().map(|cs| cs.iter().map(|c| format!("contact:{}", c.id)).collect()).unwrap_or_default();
        ids.extend(self.projects.iter().map(|p| format!("project:{}", p.id)));
        ids
    }

    fn contact(&self, id: &str) -> Option<&Contact> {
        self.contacts.as_ref().ok()?.iter().find(|c| c.id == id)
    }

    fn lines(&self, w: usize, ctx: &Ctx) -> Vec<Shown> {
        let t = ctx.theme;
        let mut lines: Vec<Shown> = Vec::new();
        let c = match &self.client {
            Ok(c) => c,
            Err(e) => {
                lines.push((Line::from(Span::styled(format!(" Couldn't load the client: {e}"), t.danger())), None));
                return lines;
            }
        };
        heading(&mut lines, "Details", t);
        let address = [c.street.clone().unwrap_or_default(), [c.postal_code.clone().unwrap_or_default(), c.city.clone().unwrap_or_default()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ")]
            .into_iter().filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join(", ");
        for (name, value) in [
            ("Legal name", c.legal_name.clone()),
            ("KvK-nummer", c.coc_number.clone()),
            ("BTW-nummer", c.vat_number.clone()),
            ("IBAN", c.iban.clone()),
            ("Email", c.email.clone()),
            ("Phone", c.phone.clone()),
            ("Website", c.website.clone()),
            ("Address", Some(address)),
            ("Country", c.country.clone()),
            ("Payment terms", c.payment_terms_days.map(|d| format!("{d} days"))),
        ] {
            lines.push((field(name, value, w, t), None));
        }

        heading(&mut lines, "Notes", t);
        match c.notes_md.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            Some(notes) => lines.extend(crate::markdown::render(notes, w.saturating_sub(4), 3, t).into_iter().map(|l| (l, None))),
            None => lines.push((Line::from(Span::styled("   No notes: d writes them.", t.faint())), None)),
        }

        match &self.contacts {
            Err(e) => {
                heading(&mut lines, "Contacts", t);
                lines.push((Line::from(Span::styled(format!("   Couldn't load its contacts: {e}"), t.danger())), None));
            }
            Ok(cs) => {
                heading(&mut lines, &format!("Contacts  {}", cs.len()), t);
                if cs.is_empty() {
                    lines.push((Line::from(Span::styled("   No contacts: c adds one.", t.faint())), None));
                }
                for k in cs {
                    let mut spans = vec![Span::raw("   "), Span::styled(k.name.clone(), t.text())];
                    let rest: Vec<String> = [k.role.clone(), k.email.clone(), k.phone.clone()].into_iter().flatten().filter(|s| !s.trim().is_empty()).collect();
                    if !rest.is_empty() {
                        spans.push(Span::styled(format!(" · {}", rest.join(" · ")), t.faint()));
                    }
                    if k.is_primary {
                        spans.push(Span::styled(" · Primary", t.dim()));
                    }
                    lines.push((cut_line(spans, w), Some(format!("contact:{}", k.id))));
                }
            }
        }

        let ps = &self.projects;
        heading(&mut lines, &format!("Projects  {}", ps.len()), t);
        if ps.is_empty() {
            lines.push((Line::from(Span::styled("   No projects: >project add makes one.", t.faint())), None));
        }
        for p in ps {
            let spans = vec![
                Span::raw("   "),
                Span::styled("● ", t.swatch(p.color.as_deref())),
                Span::styled(p.key.clone(), t.dim()),
                Span::raw("  "),
                Span::styled(p.name.clone(), t.text()),
                Span::styled(format!(" · {} · {} open", cap(&p.status), p.open_tasks), t.faint()),
            ];
            lines.push((cut_line(spans, w), Some(format!("project:{}", p.id))));
        }
        lines
    }

    fn open_row(&self, id: &str, _ctx: &Ctx) -> Reply {
        if let Some(p) = id.strip_prefix("project:") {
            return Reply::Open(Route::item("project", p));
        }
        if let Some(k) = id.strip_prefix("contact:")
            && let Some(c) = self.contact(k)
        {
            return Reply::Form(Box::new(manage::contact_form(&self.id, Some(c.clone()), false)));
        }
        Reply::Done
    }
}

impl View for ClientPage {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("get_client") || changed.read("list_contacts") || changed.read("list_projects") {
            self.load(ctx);
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if is(&k, 'e') {
            return manage::client_edit(&self.id, ctx);
        }
        if is(&k, 'd') {
            return manage::edit_notes(&self.id, ctx);
        }
        if is(&k, 'c') {
            let first = self.contacts.as_ref().map(|c| c.is_empty()).unwrap_or(false);
            return Reply::Form(Box::new(manage::contact_form(&self.id, None, first)));
        }
        if is(&k, 'x') {
            let Some(c) = self.rows.selected.as_deref().and_then(|s| s.strip_prefix("contact:")).and_then(|id| self.contact(id)) else {
                return Reply::Say("Select a contact to remove.".into());
            };
            let next = self.contacts.as_ref().ok().and_then(|cs| cs.iter().find(|k| k.id != c.id)).map(|k| k.name.clone());
            return manage::remove_contact(c, next);
        }
        match self.rows.key(&k) {
            Out::Open(id) => self.open_row(&id, ctx),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        match self.rows.mouse(&m) {
            Out::Open(id) => self.open_row(&id, ctx),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 4 || area.height == 0 {
            return;
        }
        let t = ctx.theme;
        let w = area.width as usize;
        let head = match &self.client {
            Ok(c) => table::header(&c.name, &format!("{} · {}", cap(&c.kind), cap(&c.status)), ctx.focused, t),
            Err(_) => table::header("Client", "", ctx.focused, t),
        };
        let body = Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area };
        let lines = self.lines(w, ctx);
        self.rows.draw(f, body, lines, ctx.focused, t);
        table::head_line(f, Rect { height: 1, ..area }, head, &self.rows.more(), t);
    }

    fn about(&self) -> About {
        let project = self.rows.selected.as_deref().and_then(|s| s.strip_prefix("project:")).map(str::to_string);
        About { client: Some(self.id.clone()), project, ..About::default() }
    }
}
