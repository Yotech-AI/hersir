//! The questions: a part of its own, not of a view. One question at a time on the bottom line (over the status bar, as
//! the command line), each starting with its default so Enter moves on; then a summary of every answer: Enter does it
//! (`Make the card`), choosing an answer goes back to its question, Esc does nothing. `>card add` asks with it; GA-414's
//! `>project add` and `>client add` reuse it.
//!
//! - A form of one question (a card's title, a comment, the note for Continue) has no summary: Enter does it.
//! - A form of no question is a confirmation (`Form::confirm`): Enter does it, Esc doesn't.
//! - A question to pick from (a project, a column, who, labels) is the fuzzy finder, in the command line
//!   (`CmdLine::choose`); one of several (`Ask::Many`) takes or leaves the item Enter is on, and its first row moves on.
//! - A long answer (`Ask::Long`, Markdown) is written in your editor: Enter keeps it (skips it while empty), `e` opens
//!   the editor on it.
//! - Esc anywhere does nothing and closes it; Backspace on an empty answer goes back to the question before.
//! - What it does (`Then`) can be refused: Hersir's sentence shows in the form, which stays open with every answer.
use crate::app::Data;
use crate::cmdline::{CmdLine, Out as LineOut, Preview};
use crate::finder::{Finder, Item};
use crate::source::{Commands, Source};
use crate::text::{self, cut_line};
use crate::theme::Theme;
use crate::views::{About, Ctx, Reply};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear};
use std::collections::BTreeMap;

/// The width of an answer's name in the summary.
const LABEL: usize = 14;

/// What a question asks for, and its default.
pub enum Ask {
    /// One line of text, starting with the default. `need`: the sentence when it is left empty (None: it may be).
    /// `editor`: Tab writes it in your editor (a comment).
    Text { default: String, need: Option<&'static str>, editor: bool },
    /// One of these items (its id is the answer; an empty id answers None), the default chosen first.
    One { items: Vec<Item>, default: Option<String>, preview: Preview },
    /// Any of these: Enter on one takes it or leaves it; Enter on the first row moves on.
    Many { items: Vec<Item>, default: Vec<String> },
    /// Markdown written in your editor: Enter keeps it (skips it while empty), `e` writes it.
    Long { default: String },
    /// One of these items, or a new one made from what you type (`New client: Acme`): the last row once something is
    /// typed; Enter on it makes it at once (`make` gives its id) and picks it (GA-414).
    OneOrNew { items: Vec<Item>, default: Option<String>, new: &'static str, make: Make },
    /// A folder on this computer: Tab completes it, and the note says whether it is a git repository, its branch and
    /// uncommitted changes (`check_repo`, as the window's project form). Empty: none (GA-414).
    Folder { default: String },
}

/// Makes the item typed (a new client): its id, or Hersir's sentence.
pub type Make = fn(&str, &Ctx) -> Result<String, String>;

/// The id of the row that makes a new item.
const NEW: &str = "\u{1}new";

/// An answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    One(Option<String>),
    Many(Vec<String>),
}

/// The answers so far, by their question's key, with how each reads in the summary.
#[derive(Debug, Clone, Default)]
pub struct Answers(BTreeMap<&'static str, (Value, String)>);

impl Answers {
    pub fn text(&self, key: &str) -> String {
        match self.0.get(key) {
            Some((Value::Text(s), _)) => s.clone(),
            _ => String::new(),
        }
    }

    pub fn one(&self, key: &str) -> Option<String> {
        match self.0.get(key) {
            Some((Value::One(id), _)) => id.clone(),
            _ => None,
        }
    }

    pub fn many(&self, key: &str) -> Vec<String> {
        match self.0.get(key) {
            Some((Value::Many(ids), _)) => ids.clone(),
            _ => Vec::new(),
        }
    }

    pub fn set(&mut self, key: &'static str, value: Value, shown: String) {
        self.0.insert(key, (value, shown));
    }

    fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key).map(|(v, _)| v)
    }

    fn shown(&self, key: &str) -> String {
        self.0.get(key).map(|(_, s)| s.clone()).unwrap_or_default()
    }
}

/// A question: its key (the answer's), its name, and what it asks given the answers before it.
pub struct Question {
    pub key: &'static str,
    pub label: &'static str,
    pub ask: Asks,
    /// Shown only in the summary, with its default: choosing it there asks it (a new project's status, GA-414).
    pub later: bool,
}

/// What a question asks, given the answers before it.
pub type Asks = Box<dyn Fn(&Answers, &Ctx) -> Ask>;

impl Question {
    pub fn new(key: &'static str, label: &'static str, ask: impl Fn(&Answers, &Ctx) -> Ask + 'static) -> Question {
        Question { key, label, ask: Box::new(ask), later: false }
    }

    /// Not asked in turn: the summary shows its default, and choosing it there asks it.
    pub fn later(mut self) -> Question {
        self.later = true;
        self
    }
}

/// What the form does with the answers: what happens next, or Hersir's sentence when it refused.
pub type Then = Box<dyn Fn(&Answers, &Ctx) -> Result<Reply, String>>;

/// What a key or a click did.
pub enum Out {
    Stay,
    /// Esc: nothing is done.
    Close,
    /// Your editor on this text; what it saved comes back (`Form::edited`).
    Edit(String),
    /// Done: what happens next.
    Reply(Reply),
}

/// The question asked now.
enum Asking {
    Text { text: String, need: Option<&'static str>, editor: bool },
    /// A list: one item, or several (`many`: the items without their marks, and those taken).
    List { line: Box<CmdLine>, many: Option<(Vec<Item>, Vec<String>)> },
    Long { text: String },
    /// A folder: what is typed, and what `check_repo` said of it (when asked, and after Tab).
    Folder { text: String, note: Option<String> },
}

/// A list that can make a new item: its items, the new row's words before what you type, how to make it, and what was
/// typed when the rows were made.
struct Offer {
    items: Vec<Item>,
    new: &'static str,
    make: Make,
    typed: String,
}

pub struct Form {
    /// What it makes: "New card".
    title: String,
    questions: Vec<Question>,
    answers: Answers,
    /// The question asked now; None: the summary (or the confirmation).
    at: Option<usize>,
    now: Option<Asking>,
    /// The question was chosen in the summary: after it, the summary again.
    back: bool,
    /// The summary's first row (`Make the card`), or the confirmation's question.
    done: String,
    /// What Enter does there, and Esc, for the bottom line: "Enter makes the card · Esc makes nothing".
    keys: String,
    then: Then,
    /// The summary's chosen row: 0 its first (`done`), then each answer.
    sel: usize,
    top: usize,
    rows_at: Rect,
    /// Why the last Enter did nothing: an answer it needs, or Hersir's sentence.
    error: Option<String>,
    /// It opens on its summary (an edit: every field with its value now).
    starts_at_summary: bool,
    /// Items made on the way (a new client), by their question's key: its list keeps them.
    made: Vec<(&'static str, Item)>,
    /// The list that can make a new item, while it is asked.
    offer: Option<Offer>,
    /// A form of one line of text says its own `keys` under the question (`Form::own_keys`).
    own_keys: bool,
}

impl Form {
    /// A form that asks `questions` and then does `then`; `done` is the summary's first row (`Make the card`), `keys`
    /// says what Enter and Esc do there.
    pub fn new(title: impl Into<String>, questions: Vec<Question>, done: impl Into<String>, keys: impl Into<String>, then: Then) -> Form {
        Form {
            title: title.into(),
            at: (!questions.is_empty()).then_some(0),
            questions,
            answers: Answers::default(),
            now: None,
            back: false,
            done: done.into(),
            keys: keys.into(),
            then,
            sel: 0,
            top: 0,
            rows_at: Rect::default(),
            error: None,
            starts_at_summary: false,
            made: Vec::new(),
            offer: None,
            own_keys: false,
        }
    }

    /// A form of one line of text says its `keys` under the question ("Enter opens it · Esc opens nothing": the Chief's
    /// new session, GA-432) rather than "Enter saves · Esc changes nothing".
    pub fn own_keys(mut self) -> Form {
        self.own_keys = true;
        self
    }

    /// It opens on the summary, every answer its default (an edit: the values now); Enter does it.
    pub fn at_summary(mut self) -> Form {
        self.starts_at_summary = true;
        self
    }

    /// A question to confirm (`Archive the 4 cards in Done?`): Enter does `then`, Esc doesn't.
    pub fn confirm(question: impl Into<String>, keys: impl Into<String>, then: Then) -> Form {
        Form::new("", Vec::new(), question, keys, then)
    }

    /// Asks the first question (the program calls it when the form opens).
    pub fn begin(&mut self, ctx: &Ctx) {
        if self.starts_at_summary && !self.questions.is_empty() {
            self.summary(ctx);
            return;
        }
        if let Some(i) = self.at {
            self.ask(i, ctx);
        }
    }

    /// Whether its list still matches.
    pub fn busy(&self) -> bool {
        matches!(&self.now, Some(Asking::List { line, .. }) if line.busy())
    }

    pub fn work(&mut self, budget: Option<std::time::Duration>) -> bool {
        match &mut self.now {
            Some(Asking::List { line, .. }) => line.work(budget),
            _ => false,
        }
    }

    /// Asks question `i`: its answer so far, else its default.
    fn ask(&mut self, i: usize, ctx: &Ctx) {
        self.at = Some(i);
        self.error = None;
        self.offer = None;
        let q = &self.questions[i];
        let ask = (q.ask)(&self.answers, ctx);
        let had = self.answers.get(q.key).cloned();
        let (key, label) = (q.key, q.label);
        // the list's title: which question of how many, and its name
        let title = match self.step(i) {
            s if s.is_empty() => label.to_string(),
            s => format!("{s} · {label}"),
        };
        self.now = Some(match ask {
            Ask::Text { default, need, editor } => {
                let text = match had {
                    Some(Value::Text(s)) => s,
                    _ => default,
                };
                Asking::Text { text, need, editor }
            }
            Ask::Long { default } => Asking::Long { text: match had { Some(Value::Text(s)) => s, _ => default } },
            Ask::Folder { default } => {
                let text = match had {
                    Some(Value::Text(s)) => s,
                    _ => default,
                };
                let note = folder_note(&text, ctx);
                Asking::Folder { text, note }
            }
            Ask::One { items, default, preview } => {
                let at = match had {
                    Some(Value::One(id)) => Some(id.unwrap_or_default()),
                    _ => default.or(Some(String::new())),
                };
                let line = CmdLine::choose(title, format!("{label} "), Finder::new(items), preview, at, ctx, &About::default());
                Asking::List { line: Box::new(line), many: None }
            }
            Ask::OneOrNew { mut items, default, new, make } => {
                items.extend(self.made.iter().filter(|(k, _)| *k == key).map(|(_, it)| it.clone()));
                let at = match had {
                    Some(Value::One(id)) => Some(id.unwrap_or_default()),
                    _ => default.or(Some(String::new())),
                };
                let line = CmdLine::choose(title, format!("{label} "), Finder::new(items.clone()), Preview::None, at, ctx, &About::default());
                self.offer = Some(Offer { items, new, make, typed: String::new() });
                Asking::List { line: Box::new(line), many: None }
            }
            Ask::Many { items, default } => {
                let taken = match had {
                    Some(Value::Many(ids)) => ids,
                    _ => default,
                };
                let line = many_line(&title, label, &items, &taken, Some(String::new()), ctx);
                Asking::List { line: Box::new(line), many: Some((items, taken)) }
            }
        });
    }

    /// The questions asked in turn (not those shown only in the summary), by their place.
    fn asked(&self) -> Vec<usize> {
        (0..self.questions.len()).filter(|&j| !self.questions[j].later).collect()
    }

    /// Which question of how many: `New card 2 of 9` (the form's title alone with one question, or for one asked from
    /// the summary only).
    fn step(&self, i: usize) -> String {
        let asked = self.asked();
        match asked.iter().position(|&j| j == i) {
            Some(p) if asked.len() > 1 => format!("{} {} of {}", self.title, p + 1, asked.len()),
            _ => self.title.clone(),
        }
    }

    /// The answer is in: the next question, or the summary (also after a question chosen there); a form of one
    /// question does what it does.
    fn next(&mut self, ctx: &Ctx) -> Out {
        let Some(i) = self.at else { return Out::Stay };
        if self.questions.len() == 1 {
            return self.finish(ctx);
        }
        if !self.back && let Some(j) = self.asked().into_iter().find(|&j| j > i) {
            self.ask(j, ctx);
            return Out::Stay;
        }
        self.summary(ctx);
        Out::Stay
    }

    /// The question before (Backspace on an empty answer); the first stays.
    fn previous(&mut self, ctx: &Ctx) {
        match self.at {
            Some(_) if self.back => self.summary(ctx),
            Some(i) => {
                if let Some(j) = self.asked().into_iter().rev().find(|&j| j < i) {
                    self.ask(j, ctx);
                }
            }
            _ => {}
        }
    }

    /// The summary: every answer, asked again so an answer that no longer fits (a column of another team after the
    /// project changed) takes the question's default.
    fn summary(&mut self, ctx: &Ctx) {
        self.at = None;
        self.now = None;
        self.back = false;
        self.sel = 0;
        self.top = 0;
        for i in 0..self.questions.len() {
            let q = &self.questions[i];
            let ask = (q.ask)(&self.answers, ctx);
            let had = self.answers.get(q.key).cloned();
            let (value, shown) = match ask {
                Ask::Text { default, .. } | Ask::Folder { default } => {
                    let s = match had {
                        Some(Value::Text(s)) => s,
                        _ => default,
                    };
                    (Value::Text(s.clone()), s)
                }
                Ask::Long { default } => {
                    let s = match had {
                        Some(Value::Text(s)) => s,
                        _ => default,
                    };
                    (Value::Text(s.clone()), long_shown(&s))
                }
                Ask::One { items, default, .. } | Ask::OneOrNew { items, default, .. } => {
                    let mut items = items;
                    items.extend(self.made.iter().filter(|(k, _)| *k == q.key).map(|(_, it)| it.clone()));
                    let id = match had {
                        Some(Value::One(id)) if items.iter().any(|it| it.id == id.clone().unwrap_or_default()) => id,
                        _ => default.filter(|d| !d.is_empty()),
                    };
                    let shown = items.iter().find(|it| it.id == id.clone().unwrap_or_default()).map(|it| it.text.clone()).unwrap_or_else(|| "None".into());
                    (Value::One(id), shown)
                }
                Ask::Many { items, default } => {
                    let ids: Vec<String> = match had {
                        Some(Value::Many(ids)) => ids,
                        _ => default,
                    };
                    let ids: Vec<String> = ids.into_iter().filter(|id| items.iter().any(|it| &it.id == id)).collect();
                    (Value::Many(ids.clone()), many_shown(&items, &ids))
                }
            };
            self.answers.set(q.key, value, shown);
        }
    }

    /// Enter on the summary, the confirmation or a form's only question: what it does, or why not (it stays open).
    fn finish(&mut self, ctx: &Ctx) -> Out {
        match (self.then)(&self.answers, ctx) {
            Ok(reply) => Out::Reply(reply),
            Err(why) => {
                self.error = Some(why);
                Out::Stay
            }
        }
    }

    /// Saves the answer to the question asked now.
    fn answer(&mut self, value: Value, shown: String) {
        if let Some(i) = self.at {
            self.answers.set(self.questions[i].key, value, shown);
        }
    }

    pub fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Out {
        if k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return Out::Stay;
        }
        if k.code == KeyCode::Esc {
            return Out::Close;
        }
        let Some(now) = &mut self.now else { return self.summary_key(k, ctx) };
        match now {
            Asking::Text { text, need, editor } => match k.code {
                KeyCode::Enter => {
                    let typed = text.trim().to_string();
                    if typed.is_empty() && let Some(need) = need {
                        self.error = Some(need.to_string());
                        return Out::Stay;
                    }
                    self.answer(Value::Text(typed.clone()), typed);
                    self.next(ctx)
                }
                KeyCode::Tab if *editor => Out::Edit(text.clone()),
                KeyCode::Backspace if text.is_empty() => {
                    self.previous(ctx);
                    Out::Stay
                }
                KeyCode::Backspace => {
                    text.pop();
                    Out::Stay
                }
                KeyCode::Char(c) => {
                    text.push(c);
                    self.error = None;
                    Out::Stay
                }
                _ => Out::Stay,
            },
            Asking::Long { text } => match k.code {
                KeyCode::Enter => {
                    let s = text.clone();
                    self.answer(Value::Text(s.clone()), long_shown(&s));
                    self.next(ctx)
                }
                KeyCode::Char('e') => Out::Edit(text.clone()),
                KeyCode::Backspace => {
                    self.previous(ctx);
                    Out::Stay
                }
                _ => Out::Stay,
            },
            Asking::Folder { text, note } => match k.code {
                KeyCode::Enter => {
                    let typed = crate::folder::expand(text.trim());
                    self.answer(Value::Text(typed.clone()), typed);
                    self.next(ctx)
                }
                KeyCode::Tab => {
                    *text = crate::folder::complete(text);
                    *note = folder_note(text, ctx);
                    Out::Stay
                }
                KeyCode::Backspace if text.is_empty() => {
                    self.previous(ctx);
                    Out::Stay
                }
                KeyCode::Backspace => {
                    text.pop();
                    *note = None;
                    Out::Stay
                }
                KeyCode::Char(c) => {
                    text.push(c);
                    *note = None;
                    self.error = None;
                    Out::Stay
                }
                _ => Out::Stay,
            },
            Asking::List { line, .. } => {
                let empty = line.text.is_empty();
                if k.code == KeyCode::Backspace && empty {
                    self.previous(ctx);
                    return Out::Stay;
                }
                let out = line.key(k, ctx, &About::default(), &[]);
                // a list that can make a new item: its rows again when what is typed changed
                if let Some(offer) = &mut self.offer
                    && offer.typed != line.text
                {
                    offer.typed = line.text.clone();
                    line.refill(offer_finder(offer));
                }
                self.list_out(out, ctx)
            }
        }
    }

    /// What the list said: an item chosen is the answer (or, of several, taken or left); the new row makes its item
    /// first (a refusal shows in the list's title, and the question stays).
    fn list_out(&mut self, out: LineOut, ctx: &Ctx) -> Out {
        let LineOut::Chosen(item) = out else { return Out::Stay };
        let label = self.at.map(|i| self.questions[i].label).unwrap_or("");
        let title = self.at.map(|i| format!("{} · {label}", self.step(i))).unwrap_or_default();
        if item.id == NEW
            && let Some(offer) = &self.offer
        {
            let name = offer.typed.trim().to_string();
            return match (offer.make)(&name, ctx) {
                Ok(id) => {
                    let key = self.at.map(|i| self.questions[i].key).unwrap_or("");
                    self.made.push((key, Item::new(id.clone(), name.clone(), name.clone(), "")));
                    self.answer(Value::One(Some(id)), name);
                    self.next(ctx)
                }
                Err(why) => {
                    if let Some(Asking::List { line, .. }) = &mut self.now {
                        line.retitle(format!("{title} · {why}"));
                    }
                    self.error = Some(why);
                    Out::Stay
                }
            };
        }
        let Some(Asking::List { many, .. }) = &mut self.now else { return Out::Stay };
        match many {
            None => {
                let id = (!item.id.is_empty()).then(|| item.id.clone());
                self.answer(Value::One(id), item.text.clone());
                self.next(ctx)
            }
            Some((items, taken)) => {
                if item.id.is_empty() {
                    let (ids, shown) = (taken.clone(), many_shown(items, taken));
                    self.answer(Value::Many(ids), shown);
                    return self.next(ctx);
                }
                match taken.iter().position(|id| *id == item.id) {
                    Some(at) => {
                        taken.remove(at);
                    }
                    None => taken.push(item.id.clone()),
                }
                let (items, taken) = (items.clone(), taken.clone());
                let line = many_line(&title, label, &items, &taken, Some(item.id.clone()), ctx);
                self.now = Some(Asking::List { line: Box::new(line), many: Some((items, taken)) });
                Out::Stay
            }
        }
    }

    /// A key on the summary (or the confirmation): ↑ ↓ choose a row, Enter does it (the first row) or goes back to the
    /// answer's question.
    fn summary_key(&mut self, k: KeyEvent, ctx: &Ctx) -> Out {
        let last = self.questions.len();
        match k.code {
            KeyCode::Enter => self.choose_row(self.sel, ctx),
            KeyCode::Up | KeyCode::Char('k') => {
                self.sel = self.sel.saturating_sub(1);
                Out::Stay
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.sel = (self.sel + 1).min(last);
                Out::Stay
            }
            KeyCode::Home | KeyCode::Char('g') => {
                self.sel = 0;
                Out::Stay
            }
            KeyCode::End | KeyCode::Char('G') => {
                self.sel = last;
                Out::Stay
            }
            _ => Out::Stay,
        }
    }

    fn choose_row(&mut self, row: usize, ctx: &Ctx) -> Out {
        if row == 0 {
            return self.finish(ctx);
        }
        self.back = true;
        self.ask(row - 1, ctx);
        Out::Stay
    }

    /// What your editor saved for the question asked now (or why it didn't open). A text written there (a comment) is
    /// the answer; a long one shows and waits for Enter.
    pub fn edited(&mut self, saved: Result<String, String>, ctx: &Ctx) -> Out {
        let s = match saved {
            Ok(s) => s.trim_end().to_string(),
            Err(why) => {
                self.error = Some(why);
                return Out::Stay;
            }
        };
        match &mut self.now {
            Some(Asking::Long { text }) => {
                *text = s;
                Out::Stay
            }
            Some(Asking::Text { text, .. }) => {
                *text = s.clone();
                if s.trim().is_empty() {
                    return Out::Stay;
                }
                self.answer(Value::Text(s.clone()), s);
                self.next(ctx)
            }
            _ => Out::Stay,
        }
    }

    /// A click on a summary's row does it (as Enter); in a list, a click on a row chooses it. A click elsewhere does
    /// nothing: only Esc closes the form.
    pub fn mouse(&mut self, m: &MouseEvent, ctx: &Ctx) -> Out {
        if let Some(Asking::List { line, .. }) = &mut self.now {
            let out = line.mouse(m, ctx);
            return self.list_out(out, ctx);
        }
        if self.now.is_none() && matches!(m.kind, MouseEventKind::Down(MouseButton::Left)) {
            let at = Position { x: m.column, y: m.row };
            if self.rows_at.contains(at) {
                let row = self.top + (m.row - self.rows_at.y) as usize;
                if row <= self.questions.len() {
                    self.sel = row;
                    return self.choose_row(row, ctx);
                }
            }
        }
        Out::Stay
    }

    /// Draws the question on `area`'s bottom line, with its list or what its keys do above it; or the summary.
    pub fn draw(&mut self, f: &mut Frame, area: Rect, data: &Data, source: &dyn Source, t: &Theme) {
        if area.height < 2 || area.width < 8 {
            return;
        }
        let y = area.y + area.height - 1;
        let line = Rect { y, height: 1, ..area };
        let step = self.at.map(|i| self.step(i)).unwrap_or_else(|| self.title.clone());
        let label = self.at.map(|i| self.questions[i].label).unwrap_or("");
        match &mut self.now {
            Some(Asking::List { line: list, .. }) => list.draw(f, area, data, source, t),
            Some(Asking::Text { text, editor, .. }) => {
                let keys = if *editor { "Enter adds it · Tab: your editor · Esc adds nothing" } else { "Enter next · Esc makes nothing" };
                let keys = match (self.questions.len() == 1 && !*editor, self.own_keys) {
                    (true, true) => self.keys.as_str(),
                    (true, false) => "Enter saves · Esc changes nothing",
                    _ => keys,
                };
                note_box(f, area, &step, self.error.as_deref(), keys, t);
                prompt(f, line, label, text, true, t);
            }
            Some(Asking::Long { text }) => {
                let keys = if text.trim().is_empty() { "Enter skips it · e: your editor · Esc makes nothing" } else { "Enter keeps it · e: your editor · Esc makes nothing" };
                note_box(f, area, &step, self.error.as_deref(), keys, t);
                let shown = if text.trim().is_empty() { "None yet".to_string() } else { long_shown(text) };
                prompt(f, line, label, &shown, false, t);
            }
            Some(Asking::Folder { text, note }) => {
                // what check_repo said, then the keys (the last ones go first when it doesn't fit)
                let keys = match note {
                    Some(n) => format!("{n} · Tab completes · Enter next · Esc makes nothing"),
                    None => "Tab completes a folder · Enter next (empty: none) · Esc makes nothing".to_string(),
                };
                note_box(f, area, &step, self.error.as_deref(), &keys, t);
                prompt(f, line, label, text, true, t);
            }
            None if self.questions.is_empty() => {
                // a confirmation: what Enter and Esc do above, its question on the bottom line
                note_box(f, area, "", self.error.as_deref(), &self.keys, t);
                f.buffer_mut().set_style(line, t.base());
                f.buffer_mut().set_string(line.x, line.y, " ".repeat(line.width as usize), t.base());
                let spans = vec![Span::raw(" "), Span::styled(self.done.clone(), t.strong())];
                f.buffer_mut().set_line(line.x, line.y, &cut_line(spans, line.width as usize), line.width);
            }
            None => self.draw_summary(f, area, t),
        }
    }

    fn draw_summary(&mut self, f: &mut Frame, area: Rect, t: &Theme) {
        let y = area.y + area.height - 1;
        let line = Rect { y, height: 1, ..area };
        f.buffer_mut().set_style(line, t.base());
        f.buffer_mut().set_string(line.x, line.y, " ".repeat(line.width as usize), t.base());
        let hint = if self.sel == 0 {
            self.keys.clone()
        } else {
            format!("Enter changes {} · Esc makes nothing · ↑ ↓ choose", self.questions[self.sel - 1].label.to_lowercase())
        };
        let spans = match &self.error {
            Some(e) => vec![Span::raw(" "), Span::styled(e.clone(), t.danger())],
            None => vec![Span::raw(" "), Span::styled(fit(&hint, line.width as usize - 1), t.faint())],
        };
        f.buffer_mut().set_line(line.x, line.y, &cut_line(spans, line.width as usize), line.width);

        let rows = self.questions.len() + 1;
        let room = area.height.saturating_sub(1);
        let h = (rows as u16 + 2).min(room);
        if h < 3 {
            self.rows_at = Rect::default();
            return;
        }
        let rect = Rect { x: area.x, y: y - h, width: area.width, height: h };
        f.render_widget(Clear, rect);
        let block = Block::default().borders(Borders::ALL).border_style(t.rule()).style(t.float())
            .title(Line::from(Span::styled(format!(" {} ", self.title), t.strong())));
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        self.rows_at = inner;
        let shown = inner.height as usize;
        if self.sel < self.top {
            self.top = self.sel;
        } else if self.sel >= self.top + shown {
            self.top = self.sel + 1 - shown;
        }
        let w = inner.width as usize;
        for (i, row) in (self.top..rows).take(shown).enumerate() {
            let sel = row == self.sel;
            let pick = |s: ratatui::style::Style| if sel { s.patch(t.selected(true)) } else { s };
            let mut spans = if row == 0 {
                vec![Span::styled(format!(" {}", self.done), pick(t.strong()))]
            } else {
                let q = &self.questions[row - 1];
                let value = self.answers.shown(q.key);
                let value = if value.trim().is_empty() { "None".to_string() } else { value };
                let style = if value == "None" { t.faint() } else { t.text() };
                vec![Span::styled(format!(" {}", text::pad(q.label, LABEL)), pick(t.faint())), Span::styled(value, pick(style))]
            };
            let used = text::spans_width(&spans);
            if sel && used < w {
                spans.push(Span::styled(" ".repeat(w - used), t.selected(true)));
            }
            f.buffer_mut().set_line(inner.x, inner.y + i as u16, &cut_line(spans, w), inner.width);
        }
    }
}

/// The list of a question of several: its first row moves on (`Done: frontend · backend`), then each item, a `✓` before
/// those taken.
fn many_line(title: &str, label: &str, items: &[Item], taken: &[String], at: Option<String>, ctx: &Ctx) -> CmdLine {
    // only `Done` is matched: a name typed picks its item, not this row (which also comes after every match)
    let done = if taken.is_empty() { ": none".to_string() } else { format!(": {}", many_shown(items, taken)) };
    let mut rows = vec![Item::new("", "", "Done", done)];
    rows.extend(items.iter().map(|it| {
        let mark = if taken.contains(&it.id) { "✓ " } else { "  " };
        Item::new(it.id.clone(), it.key.clone(), format!("{mark}{}", it.text), it.extra.clone())
    }));
    CmdLine::choose(title.to_string(), format!("{label} "), Finder::new(rows).first_last_when_typed(), Preview::None, at, ctx, &About::default())
}

/// The items taken, by name: `frontend · backend`, or `None`.
fn many_shown(items: &[Item], taken: &[String]) -> String {
    let names: Vec<&str> = taken.iter().filter_map(|id| items.iter().find(|it| &it.id == id)).map(|it| it.text.as_str()).collect();
    if names.is_empty() { "None".into() } else { names.join(" · ") }
}

/// A long answer in the summary: its first line, and how many lines it has.
fn long_shown(s: &str) -> String {
    let lines: Vec<&str> = s.lines().filter(|l| !l.trim().is_empty()).collect();
    match lines.len() {
        0 => "None".into(),
        1 => lines[0].trim().to_string(),
        n => format!("{} ({n} lines)", lines[0].trim()),
    }
}

/// A box above the bottom line: what is being made and which question (`New card 2 of 9`), and what the keys do (or why
/// Enter did nothing).
fn note_box(f: &mut Frame, area: Rect, step: &str, error: Option<&str>, keys: &str, t: &Theme) {
    if area.height < 4 {
        return;
    }
    let y = area.y + area.height - 1;
    let rect = Rect { x: area.x, y: y - 3, width: area.width, height: 3 };
    f.render_widget(Clear, rect);
    let mut block = Block::default().borders(Borders::ALL).border_style(t.rule()).style(t.float());
    if !step.is_empty() {
        block = block.title(Line::from(Span::styled(format!(" {step} "), t.strong())));
    }
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    let spans = match error {
        Some(e) => vec![Span::raw(" "), Span::styled(e.to_string(), t.danger())],
        None => vec![Span::raw(" "), Span::styled(fit(keys, (inner.width as usize).saturating_sub(1)), t.faint())],
    };
    f.buffer_mut().set_line(inner.x, inner.y, &cut_line(spans, inner.width as usize), inner.width);
}

/// What the keys do, `·` between them, as many as fit in `w` from the first (the last ones are the least needed).
fn fit(keys: &str, w: usize) -> String {
    let mut parts: Vec<&str> = keys.split(" · ").collect();
    while parts.len() > 1 && text::width(&parts.join(" · ")) > w {
        parts.pop();
    }
    parts.join(" · ")
}

/// The bottom line: the question's name and its answer (its end when longer than the line), with the cursor when it
/// takes text.
fn prompt(f: &mut Frame, line: Rect, label: &str, value: &str, cursor: bool, t: &Theme) {
    f.buffer_mut().set_style(line, t.base());
    f.buffer_mut().set_string(line.x, line.y, " ".repeat(line.width as usize), t.base());
    let head = format!(" {label} ");
    let room = (line.width as usize).saturating_sub(text::width(&head) + 1);
    let mut shown = value.to_string();
    if cursor {
        while text::width(&shown) > room && !shown.is_empty() {
            shown.remove(0);
        }
    } else {
        shown = text::cut(&shown, room);
    }
    let style = if cursor { t.text() } else if value == "None yet" { t.faint() } else { t.text() };
    let spans = vec![Span::styled(head, t.dim()), Span::styled(shown, style)];
    let x = line.x + text::spans_width(&spans) as u16;
    f.buffer_mut().set_line(line.x, line.y, &cut_line(spans, line.width as usize), line.width);
    if cursor && x < line.x + line.width {
        f.set_cursor_position((x, line.y));
    }
}

/// What the window's project form says under a folder (`check_repo`): None for an empty one, or when Hersir can't say.
fn folder_note(path: &str, ctx: &Ctx) -> Option<String> {
    let path = crate::folder::expand(path.trim());
    if path.is_empty() {
        return None;
    }
    if !std::path::Path::new(&path).is_dir() {
        return Some("There is no such folder".into());
    }
    ctx.source.check_repo(&path).ok().map(|r| r.note())
}

/// The rows of a list that can make a new item: its items, and once something is typed that is no item's name, the new
/// row (`New client: Acme`), after every match.
fn offer_finder(offer: &Offer) -> Finder {
    let typed = offer.typed.trim();
    if typed.is_empty() || offer.items.iter().any(|it| it.text.eq_ignore_ascii_case(typed)) {
        return Finder::new(offer.items.clone());
    }
    let mut rows = vec![Item::new(NEW, "", format!("{}{typed}", offer.new), "")];
    rows.extend(offer.items.iter().cloned());
    Finder::new(rows).first_last_when_typed()
}
