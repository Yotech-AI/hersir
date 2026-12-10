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
//! - A form with a `Guide` (the first-time setup, GA-444) looks things up while it asks: it says more over a question,
//!   asks some only when there is something to ask, shows a text under its answers, and makes them in steps while the
//!   screen draws. There Esc goes back a question, and closes it on the first one and on the summary.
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

    /// Whether this question has an answer (also an empty one).
    pub fn has(&self, key: &str) -> bool {
        self.0.contains_key(key)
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
    /// The questions whose answers are about this one's: another answer here forgets theirs (the repositories ticked in
    /// a folder, when the folder changes).
    pub forgets: &'static [&'static str],
}

/// What a question asks, given the answers before it.
pub type Asks = Box<dyn Fn(&Answers, &Ctx) -> Ask>;

impl Question {
    pub fn new(key: &'static str, label: &'static str, ask: impl Fn(&Answers, &Ctx) -> Ask + 'static) -> Question {
        Question { key, label, ask: Box::new(ask), later: false, forgets: &[] }
    }

    /// Another answer to this question forgets the answers to these.
    pub fn forgets(mut self, keys: &'static [&'static str]) -> Question {
        self.forgets = keys;
        self
    }

    /// Not asked in turn: the summary shows its default, and choosing it there asks it.
    pub fn later(mut self) -> Question {
        self.later = true;
        self
    }
}

/// What the form does with the answers: what happens next, or Hersir's sentence when it refused.
pub type Then = Box<dyn Fn(&Answers, &Ctx) -> Result<Reply, String>>;

/// What stands behind a form that looks things up while it asks and makes its answers in steps (the first-time setup,
/// `setup`). A form without one goes by its answers alone.
pub trait Guide {
    /// Goes on with what it looks up or makes, between two draws. Once what the summary's first row started is done:
    /// what happens next, or why it couldn't be (the form stays open and says it).
    fn go_on(&mut self, ctx: &Ctx) -> Option<Result<Reply, String>>;
    /// It looks something up or makes something: the program comes back soon.
    fn busy(&self) -> bool;
    /// It knows which questions it asks: until then no question says which of how many it is.
    fn knows(&self) -> bool;
    /// Whether there is anything to ask with this question, given the answers so far. One that isn't asked shows nowhere.
    fn asks(&self, key: &str, answers: &Answers) -> bool;
    /// What the box over a line of text says, a paragraph each, for what is typed.
    fn notes(&self, key: &str, typed: &str) -> Vec<String>;
    /// Tab completed a folder: what is there now.
    fn completed(&mut self, key: &str, typed: &str);
    /// Enter on a line of text. `waited`: it said `Enter::Wait` before, and is asked again.
    fn enter(&mut self, key: &str, typed: &str, waited: bool) -> Enter;
    /// How the answer to a question of several reads, when its names alone don't say it.
    fn taken(&self, key: &str, ids: &[String], answers: &Answers) -> Option<String>;
    /// What the summary says besides the answers.
    fn summary(&self, answers: &Answers) -> Summary;
    /// Enter on the summary's first row: `go_on` makes it from now on.
    fn make(&mut self, answers: &Answers);
    /// What it makes now ("Adding hersir-web, 3 of 12"); None: nothing. Meanwhile no key changes anything.
    fn making(&self) -> Option<String>;
    /// Esc closed it: what that says.
    fn closed(&self) -> Reply;
}

/// What Enter on a line of text does (`Guide::enter`).
pub enum Enter {
    /// It is the answer.
    Go,
    /// Not yet: something is still being looked up. The form goes on by itself, unless a key comes first.
    Wait,
    /// It stays: what the box says now is to be read first.
    Stay,
}

/// A guided form's summary, besides its answers.
pub struct Summary {
    /// Its first row: what Enter does.
    pub done: String,
    /// A text under the answers, with what it is: it scrolls with PgDn and PgUp.
    pub text: Option<(String, String)>,
}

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
    guide: Option<Box<dyn Guide>>,
    /// Enter waits for what the guide looks up: the form goes on once that is there.
    waiting: bool,
    /// The questions whose answers a changed one forgot, to ask before the summary shows again.
    again: Vec<&'static str>,
    /// How far the summary's text is scrolled, the most it can be, and a page of it.
    text_top: usize,
    text_last: usize,
    text_page: usize,
}

/// What the keys do in a guided form's lists.
const KEYS_ONE: &str = "Enter takes it · Esc goes back";
const KEYS_MANY: &str = "Enter ticks · Done goes on · Esc goes back";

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
            guide: None,
            waiting: false,
            again: Vec::new(),
            text_top: 0,
            text_last: 0,
            text_page: 1,
        }
    }

    /// A form that looks things up while it asks, and makes its answers in steps (`Guide`).
    pub fn guided(mut self, guide: impl Guide + 'static) -> Form {
        self.guide = Some(Box::new(guide));
        self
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

    /// Whether its list still matches, or its guide looks something up or makes something.
    pub fn busy(&self) -> bool {
        matches!(&self.now, Some(Asking::List { line, .. }) if line.busy()) || self.guide.as_ref().is_some_and(|g| g.busy())
    }

    /// Goes on with what its guide looks up or makes, between two draws; what came of it, when that changes the form.
    pub fn go_on(&mut self, ctx: &Ctx) -> Option<Out> {
        match self.guide.as_mut()?.go_on(ctx) {
            Some(Ok(reply)) => return Some(Out::Reply(reply)),
            Some(Err(why)) => {
                self.error = Some(why);
                self.text_top = 0;
            }
            None => {}
        }
        self.waiting.then(|| self.entered(true, ctx))
    }

    /// Closes it, as Esc on its first question: nothing is made. A guided form says so, and stays while it makes
    /// something.
    pub fn close(&self) -> Out {
        match &self.guide {
            Some(g) if g.making().is_some() => Out::Stay,
            Some(g) => Out::Reply(g.closed()),
            None => Out::Close,
        }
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
        self.waiting = false;
        let guided = self.guide.is_some();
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
                let note = if guided { None } else { folder_note(&text, ctx) };
                Asking::Folder { text, note }
            }
            Ask::One { items, default, preview } => {
                let at = match had {
                    Some(Value::One(id)) => Some(id.unwrap_or_default()),
                    _ => default.or(Some(String::new())),
                };
                let mut line = CmdLine::choose(title, format!("{label} "), Finder::new(items), preview, at, ctx, &About::default());
                if guided {
                    line = line.keys(KEYS_ONE);
                }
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
                let line = self.many(&title, key, label, &items, &taken, Some(String::new()), ctx);
                Asking::List { line: Box::new(line), many: Some((items, taken)) }
            }
        });
    }

    /// A question of several as a list, with what is taken now.
    #[allow(clippy::too_many_arguments)]
    fn many(&self, title: &str, key: &str, label: &str, items: &[Item], taken: &[String], at: Option<String>, ctx: &Ctx) -> CmdLine {
        let Some(g) = &self.guide else { return many_line(title, label, items, taken, None, at, ctx) };
        many_line(title, label, items, taken, g.taken(key, taken, &self.answers), at, ctx).keys(KEYS_MANY)
    }

    /// The questions there are now, by their place: all of them, but a guided form's that has nothing to ask.
    fn rows(&self) -> Vec<usize> {
        (0..self.questions.len()).filter(|&j| self.guide.as_ref().is_none_or(|g| g.asks(self.questions[j].key, &self.answers))).collect()
    }

    /// The questions asked in turn (not those shown only in the summary), by their place.
    fn asked(&self) -> Vec<usize> {
        self.rows().into_iter().filter(|&j| !self.questions[j].later).collect()
    }

    /// Which question of how many: `New card 2 of 9` (the form's title alone with one question, or for one asked from
    /// the summary only).
    fn step(&self, i: usize) -> String {
        let asked = self.asked();
        match asked.iter().position(|&j| j == i) {
            Some(p) if asked.len() > 1 && self.guide.as_ref().is_none_or(|g| g.knows()) => format!("{} {} of {}", self.title, p + 1, asked.len()),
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
        // a changed answer forgot another: that question first, then the summary
        if let Some(j) = self.asked().into_iter().find(|&j| self.again.contains(&self.questions[j].key)) {
            let key = self.questions[j].key;
            self.again.retain(|k| *k != key);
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
        self.waiting = false;
        self.again.clear();
        self.text_top = 0;
        for i in 0..self.questions.len() {
            let q = &self.questions[i];
            if self.guide.as_ref().is_some_and(|g| !g.asks(q.key, &self.answers)) {
                self.answers.0.remove(q.key);
                continue;
            }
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
                    let said = self.guide.as_ref().and_then(|g| g.taken(q.key, &ids, &self.answers));
                    (Value::Many(ids.clone()), said.unwrap_or_else(|| many_shown(&items, &ids)))
                }
            };
            self.answers.set(q.key, value, shown);
        }
    }

    /// Enter on the summary, the confirmation or a form's only question: what it does, or why not (it stays open).
    fn finish(&mut self, ctx: &Ctx) -> Out {
        if let Some(g) = &mut self.guide {
            self.error = None;
            g.make(&self.answers);
            return Out::Stay;
        }
        match (self.then)(&self.answers, ctx) {
            Ok(reply) => Out::Reply(reply),
            Err(why) => {
                self.error = Some(why);
                Out::Stay
            }
        }
    }

    /// Saves the answer to the question asked now; another one than before forgets the answers about it.
    fn answer(&mut self, value: Value, shown: String) {
        if let Some(i) = self.at {
            let q = &self.questions[i];
            if self.answers.get(q.key).is_some_and(|had| *had != value) {
                for key in q.forgets {
                    self.answers.0.remove(key);
                    // also one that had nothing to ask before (a folder without repositories)
                    if self.back {
                        self.again.push(key);
                    }
                }
            }
            self.answers.set(q.key, value, shown);
        }
    }

    /// Enter on a line of text (`waited`: again, as the guide had to look something up first): the answer it needs, then
    /// what comes next.
    fn entered(&mut self, waited: bool, ctx: &Ctx) -> Out {
        let Some(i) = self.at else { return Out::Stay };
        let (typed, need) = match &self.now {
            Some(Asking::Text { text, need, .. }) => (text.trim().to_string(), *need),
            Some(Asking::Folder { text, .. }) => (crate::folder::expand(text.trim()), None),
            _ => return Out::Stay,
        };
        self.waiting = false;
        if typed.is_empty() && let Some(need) = need {
            self.error = Some(need.to_string());
            return Out::Stay;
        }
        if let Some(g) = &mut self.guide {
            self.error = None;
            match g.enter(self.questions[i].key, &typed, waited) {
                Enter::Go => {}
                Enter::Wait => {
                    self.waiting = true;
                    return Out::Stay;
                }
                Enter::Stay => return Out::Stay,
            }
        }
        self.answer(Value::Text(typed.clone()), typed);
        self.next(ctx)
    }

    pub fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Out {
        if k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return Out::Stay;
        }
        // while it makes something no key changes it
        if self.guide.as_ref().is_some_and(|g| g.making().is_some()) {
            return Out::Stay;
        }
        if k.code == KeyCode::Esc {
            // a guided form goes back a question; on the first, and on the summary, Esc closes it
            if self.guide.is_some() && let Some(i) = self.at && (self.back || self.asked().first() != Some(&i)) {
                self.previous(ctx);
                return Out::Stay;
            }
            return self.close();
        }
        // a key while Enter waits: it no longer does
        self.waiting = false;
        let Some(now) = &mut self.now else { return self.summary_key(k, ctx) };
        match now {
            Asking::Text { text, editor, .. } => match k.code {
                KeyCode::Enter => self.entered(false, ctx),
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
                KeyCode::Enter => self.entered(false, ctx),
                KeyCode::Tab => {
                    *text = crate::folder::complete(text);
                    match &mut self.guide {
                        Some(g) => g.completed(self.at.map(|i| self.questions[i].key).unwrap_or(""), &crate::folder::expand(text.trim())),
                        None => *note = folder_note(text, ctx),
                    }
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
        if item.fixed {
            return Out::Stay;
        }
        let key = self.at.map(|i| self.questions[i].key).unwrap_or("");
        let label = self.at.map(|i| self.questions[i].label).unwrap_or("");
        let title = self.at.map(|i| format!("{} · {label}", self.step(i))).unwrap_or_default();
        if item.id == NEW
            && let Some(offer) = &self.offer
        {
            let name = offer.typed.trim().to_string();
            return match (offer.make)(&name, ctx) {
                Ok(id) => {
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
        let Some(Asking::List { line, many }) = &mut self.now else { return Out::Stay };
        let top = line.top();
        match many {
            None => {
                let id = (!item.id.is_empty()).then(|| item.id.clone());
                self.answer(Value::One(id), item.text.clone());
                self.next(ctx)
            }
            Some((items, taken)) => {
                if item.id.is_empty() {
                    let (ids, shown) = (taken.clone(), many_shown(items, taken));
                    let shown = self.guide.as_ref().and_then(|g| g.taken(key, &ids, &self.answers)).unwrap_or(shown);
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
                let line = self.many(&title, key, label, &items, &taken, Some(item.id.clone()), ctx).scrolled(top);
                self.now = Some(Asking::List { line: Box::new(line), many: Some((items, taken)) });
                Out::Stay
            }
        }
    }

    /// A key on the summary (or the confirmation): ↑ ↓ choose a row, Enter does it (the first row) or goes back to the
    /// answer's question.
    fn summary_key(&mut self, k: KeyEvent, ctx: &Ctx) -> Out {
        let last = self.rows().len();
        match k.code {
            KeyCode::Enter => self.choose_row(self.sel, ctx),
            KeyCode::PageUp => {
                self.text_top = self.text_top.saturating_sub(self.text_page);
                Out::Stay
            }
            KeyCode::PageDown => {
                self.text_top = (self.text_top + self.text_page).min(self.text_last);
                Out::Stay
            }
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
        let Some(&i) = self.rows().get(row - 1) else { return Out::Stay };
        self.back = true;
        self.ask(i, ctx);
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
        if self.guide.as_ref().is_some_and(|g| g.making().is_some()) {
            return Out::Stay;
        }
        // the wheel scrolls the summary's text
        if self.now.is_none() {
            match m.kind {
                MouseEventKind::ScrollUp => self.text_top = self.text_top.saturating_sub(1),
                MouseEventKind::ScrollDown => self.text_top = (self.text_top + 1).min(self.text_last),
                _ => {}
            }
        }
        if let Some(Asking::List { line, .. }) = &mut self.now {
            let out = line.mouse(m, ctx);
            return self.list_out(out, ctx);
        }
        if self.now.is_none() && matches!(m.kind, MouseEventKind::Down(MouseButton::Left)) {
            let at = Position { x: m.column, y: m.row };
            if self.rows_at.contains(at) {
                let row = self.top + (m.row - self.rows_at.y) as usize;
                if row <= self.rows().len() {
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
        if let (Some(g), Some(i)) = (&self.guide, self.at)
            && let Some(Asking::Text { text, .. } | Asking::Folder { text, .. }) = &self.now
        {
            let folder = matches!(self.now, Some(Asking::Folder { .. }));
            let typed = if folder { crate::folder::expand(text.trim()) } else { text.trim().to_string() };
            let first = !self.back && self.asked().first() == Some(&i);
            let esc = if first { "Esc closes the setup" } else { "Esc goes back" };
            let keys = if folder { format!("Tab completes · Enter goes on · {esc}") } else { format!("Enter goes on · {esc}") };
            notes_box(f, area, &step, self.error.as_deref(), &g.notes(self.questions[i].key, &typed), &keys, t);
            prompt(f, line, label, text, true, t);
            return;
        }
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
            None if self.guide.is_some() => self.draw_guided(f, area, t),
            None => self.draw_summary(f, area, t),
        }
    }

    /// A guided form's summary: its answers, then why it couldn't be made, and its text (the first message to the
    /// Chief), as much as fits: PgDn shows the rest. The bottom line says what the keys do, or what it makes now.
    fn draw_guided(&mut self, f: &mut Frame, area: Rect, t: &Theme) {
        let Some(g) = &self.guide else { return };
        let Summary { done, text: below } = g.summary(&self.answers);
        let making = g.making();
        let shown_rows = self.rows();
        let y = area.y + area.height - 1;
        let line = Rect { y, height: 1, ..area };
        f.buffer_mut().set_style(line, t.base());
        f.buffer_mut().set_string(line.x, line.y, " ".repeat(line.width as usize), t.base());
        let hint = match (self.sel, shown_rows.get(self.sel.wrapping_sub(1))) {
            (1.., Some(&i)) => format!("Enter changes this: {} · Esc closes the setup · ↑ ↓ choose", self.questions[i].label),
            _ => self.keys.clone(),
        };
        let says = match &making {
            Some(now) => Span::styled(now.clone(), t.text()),
            None => Span::styled(fit(&hint, line.width as usize - 1), t.faint()),
        };
        f.buffer_mut().set_line(line.x, line.y, &cut_line(vec![Span::raw(" "), says], line.width as usize), line.width);

        // under the answers: why it couldn't be made, then the text
        let w = area.width.saturating_sub(4) as usize;
        let mut under: Vec<Line<'static>> = Vec::new();
        let para = |s: &str, style| text::wrap(&[Span::styled(s.to_string(), style)], w, &[], &[]);
        if let Some(why) = &self.error {
            under.extend(para(why, t.danger()));
        }
        if let Some((title, below)) = &below {
            if !under.is_empty() {
                under.push(Line::default());
            }
            under.extend(para(title, t.faint()));
            for l in below.lines() {
                under.extend(para(l, t.text()));
            }
        }
        let rows = shown_rows.len() + 1;
        let room = area.height.saturating_sub(1);
        // a line between the answers and what is under them, which stays there when that scrolls
        let gap = usize::from(!under.is_empty());
        let h = ((rows + gap + under.len() + 2) as u16).min(room);
        if h < 3 {
            self.rows_at = Rect::default();
            return;
        }
        let rect = Rect { x: area.x, y: y - h, width: area.width, height: h };
        f.render_widget(Clear, rect);
        // the answers keep their rows; on a low screen they scroll, so the text keeps up to 4 lines, and no more than it has
        let inside = h as usize - 2;
        let rows_h = rows.min(inside.saturating_sub(gap + under.len().min(4)).max(3)).min(inside);
        let under_h = (inside - rows_h).saturating_sub(gap);
        self.text_page = under_h.saturating_sub(1).max(1);
        self.text_last = under.len().saturating_sub(under_h);
        self.text_top = self.text_top.min(self.text_last);
        let mut block = Block::default().borders(Borders::ALL).border_style(t.rule()).style(t.float())
            .title(Line::from(Span::styled(format!(" {} ", self.title), t.strong())));
        if self.text_last > 0 {
            let more = self.text_last - self.text_top;
            let says = match more {
                0 => " PgUp: back up ".to_string(),
                1 => " PgDn: 1 more line ".to_string(),
                n => format!(" PgDn: {n} more lines "),
            };
            block = block.title_bottom(Line::from(Span::styled(says, t.dim())));
        }
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        self.rows_at = Rect { height: rows_h as u16, ..inner };
        if self.sel < self.top {
            self.top = self.sel;
        } else if self.sel >= self.top + rows_h {
            self.top = self.sel + 1 - rows_h;
        }
        let names = shown_rows.iter().map(|&i| text::width(self.questions[i].label)).max().unwrap_or(0) + 2;
        for (i, row) in (self.top..rows).take(rows_h).enumerate() {
            let answer = row.checked_sub(1).map(|r| {
                let q = &self.questions[shown_rows[r]];
                (q.label, self.answers.shown(q.key))
            });
            let shown = summary_row(&done, answer, names, row == self.sel, inner.width as usize, t);
            f.buffer_mut().set_line(inner.x, inner.y + i as u16, &shown, inner.width);
        }
        for (i, l) in under.into_iter().skip(self.text_top).take(under_h).enumerate() {
            f.buffer_mut().set_line(inner.x + 1, inner.y + (rows_h + gap + i) as u16, &l, inner.width.saturating_sub(1));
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
        for (i, row) in (self.top..rows).take(shown).enumerate() {
            let answer = row.checked_sub(1).map(|r| (self.questions[r].label, self.answers.shown(self.questions[r].key)));
            let line = summary_row(&self.done, answer, LABEL, row == self.sel, inner.width as usize, t);
            f.buffer_mut().set_line(inner.x, inner.y + i as u16, &line, inner.width);
        }
    }
}

/// A row of the summary: its first (`done`), or an answer with its name in a column of `names`.
fn summary_row(done: &str, answer: Option<(&str, String)>, names: usize, sel: bool, w: usize, t: &Theme) -> Line<'static> {
    let pick = |s: ratatui::style::Style| if sel { s.patch(t.selected(true)) } else { s };
    let mut spans = match answer {
        None => vec![Span::styled(format!(" {done}"), pick(t.strong()))],
        Some((label, value)) => {
            let value = if value.trim().is_empty() { "None".to_string() } else { value };
            let style = if value == "None" { t.faint() } else { t.text() };
            vec![Span::styled(format!(" {}", text::pad(label, names)), pick(t.faint())), Span::styled(value, pick(style))]
        }
    };
    let used = text::spans_width(&spans);
    if sel && used < w {
        spans.push(Span::styled(" ".repeat(w - used), t.selected(true)));
    }
    cut_line(spans, w)
}

/// The list of a question of several: its first row moves on (`Done: frontend · backend`), then each item, a `✓` before
/// those taken. `said`: what `Done` says of them instead of their names.
fn many_line(title: &str, label: &str, items: &[Item], taken: &[String], said: Option<String>, at: Option<String>, ctx: &Ctx) -> CmdLine {
    // only `Done` is matched: a name typed picks its item, not this row (which also comes after every match)
    let done = match said {
        Some(said) => format!(": {said}"),
        None if taken.is_empty() => ": none".to_string(),
        None => format!(": {}", many_shown(items, taken)),
    };
    let mut rows = vec![Item::new("", "", "Done", done)];
    rows.extend(items.iter().map(|it| {
        let mark = if taken.contains(&it.id) { "✓ " } else { "  " };
        Item { text: format!("{mark}{}", it.text), ..it.clone() }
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

/// `note_box` for a guided form: its notes, each wrapped (as many lines as the screen has), why Enter did nothing, then what
/// the keys do.
fn notes_box(f: &mut Frame, area: Rect, step: &str, error: Option<&str>, notes: &[String], keys: &str, t: &Theme) {
    if area.height < 4 || area.width < 8 {
        return;
    }
    let w = area.width as usize - 4;
    let mut lines: Vec<Line<'static>> = Vec::new();
    for (says, style) in notes.iter().map(|n| (n.as_str(), t.text())).chain(error.map(|e| (e, t.danger()))) {
        lines.extend(text::wrap(&[Span::styled(says.to_string(), style)], w, &[], &[]));
    }
    // the keys always show: the notes lose their last lines first
    lines.truncate(area.height as usize - 4);
    if !lines.is_empty() && (lines.len() as u16) < area.height - 4 {
        lines.push(Line::default());
    }
    lines.push(Line::from(Span::styled(fit(keys, w), t.faint())));
    let h = lines.len() as u16 + 2;
    let rect = Rect { x: area.x, y: area.y + area.height - 1 - h, width: area.width, height: h };
    f.render_widget(Clear, rect);
    let block = Block::default().borders(Borders::ALL).border_style(t.rule()).style(t.float()).title(Line::from(Span::styled(format!(" {step} "), t.strong())));
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    for (i, l) in lines.iter().enumerate() {
        f.buffer_mut().set_line(inner.x + 1, inner.y + i as u16, l, inner.width.saturating_sub(1));
    }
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
