//! Labels (GA-414): every label with its colour and its number of cards, as the window's Labels settings list them.
//! `n` adds one (`>label add`: its colour the first of the palette no label has yet), `e` changes the selected one's
//! name or colour (a name in use is refused).
use super::{Ctx, Reply, Route, View, ViewInfo};
use crate::commands::Command;
use crate::keys::{KeyHelp, help, is};
use crate::live::Changed;
use crate::manage::{self, colour_name};
use crate::source::Commands;
use crate::table::{self, Col, Out, Rows, col, grows, number};
use gizai_core::labels::LabelInfo;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::layout::Rect;

pub const INFO: ViewInfo = ViewInfo { name: "labels", title: "Labels", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The label above, below"),
    help("Enter  e", "Rename or recolour the selected label"),
    help("n", "New label (>label add)"),
    help("Esc", "Back"),
];

const COMMANDS: &[Command] = &[Command { words: "label add", arg: None, what: "A new label: its name, and its colour", run: |_, ctx| Reply::Form(Box::new(manage::label_add(ctx))) }];

const COLS: &[Col] = &[grows("Label"), col("Colour", 5), number("Cards", 6)];

fn open(_route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = Labels { labels: Ok(Vec::new()), rows: Rows::default() };
    v.load(ctx);
    Box::new(v)
}

pub struct Labels {
    labels: Result<Vec<LabelInfo>, String>,
    rows: Rows,
}

impl Labels {
    fn load(&mut self, ctx: &Ctx) {
        self.labels = ctx.source.list_labels().map(|mut l| {
            l.sort_by_key(|x| x.name.to_lowercase());
            l
        }).map_err(|e| e.0);
        if let Ok(l) = &self.labels {
            self.rows.set_order(l.iter().map(|x| x.id.clone()).collect());
        }
    }

    fn edit(&self, id: &str) -> Reply {
        match self.labels.as_ref().ok().and_then(|l| l.iter().find(|x| x.id == id)) {
            Some(l) => manage::label_edit(&l.id, &l.name, l.color.as_deref()),
            None => Reply::Done,
        }
    }
}

impl View for Labels {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("list_labels") {
            self.load(ctx);
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if is(&k, 'n') {
            return Reply::Form(Box::new(manage::label_add(ctx)));
        }
        if is(&k, 'e') {
            return match self.rows.selected.clone() {
                Some(id) => self.edit(&id),
                None => Reply::Say("No label selected.".into()),
            };
        }
        match self.rows.key(&k) {
            Out::Open(id) => self.edit(&id),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match self.rows.mouse(&m) {
            Out::Open(id) => self.edit(&id),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let (labels, empty) = match &self.labels {
            Ok(l) => (l.as_slice(), "No labels yet: n adds one.".to_string()),
            Err(e) => (&[][..], format!("Couldn't load the labels: {e}")),
        };
        let head = table::header("Labels", &labels.len().to_string(), ctx.focused, t);
        let items = labels.iter().map(|l| {
            let colour = (format!("● {}", colour_name(l.color.as_deref())), t.swatch(l.color.as_deref()));
            (l.id.clone(), vec![(l.name.clone(), t.text()), colour, (l.cards.to_string(), if l.cards > 0 { t.text() } else { t.faint() })])
        }).collect();
        table::draw_list(f, area, &mut self.rows, head, COLS, items, &empty, ctx.focused, t);
    }
}
