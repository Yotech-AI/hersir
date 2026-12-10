//! The fuzzy finder: one for every list you pick from (the commands' arguments, the search over the cards, the board's
//! team switcher and project filter, a project's files for `>edit`, and the later cards' pickers). The command line
//! (`cmdline`) shows it; this is what it matches and how a row looks.
//!
//! Matching is fzf's, from the `nucleo-matcher` crate (as the Helix editor uses it): the letters in order, with gaps;
//! matches at the start and at word starts rank higher; smart case (a capital in what you type makes it match case);
//! fzf's `'exact`, `^start`, `end$` and `!not` work too. Best match first, then (file paths) the shorter, then the list's
//! order.
//!
//! It never holds up drawing or keys: a new query only restarts the matching, and `work` matches for at most a given
//! time, from where it stopped (the program calls it between draws until it is done). When the query grows by letters
//! at its end, only what matched before is matched again, as fzf does. Items can keep coming (`fed`: a big
//! repository's files) while it matches.
use crate::text;
use crate::theme::Theme;
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// A row to pick: its id (what picking it gives), the word that names it (Tab completes it, and typed exactly it picks
/// it: a card's id, a project's key), the text that is matched and shown, and what is shown after it without being
/// matched (`text-3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub key: String,
    pub text: String,
    pub extra: String,
    /// Listed but not to pick (a repository that is a project already): all of it in `text-3`, and Enter does nothing.
    pub fixed: bool,
}

impl Item {
    pub fn new(id: impl Into<String>, key: impl Into<String>, text: impl Into<String>, extra: impl Into<String>) -> Item {
        Item { id: id.into(), key: key.into(), text: text.into(), extra: extra.into(), fixed: false }
    }

    /// Listed, but not to pick.
    pub fn fixed(mut self) -> Item {
        self.fixed = true;
        self
    }
}

/// How many items `work` matches between two looks at the clock.
const CHUNK: usize = 512;

pub struct Finder {
    items: Vec<Item>,
    /// More items to come (a folder's files, found on a thread of their own): taken in by `work`.
    feed: Option<Receiver<Vec<Item>>>,
    query: String,
    pattern: Pattern,
    matcher: Matcher,
    /// What matches the query so far: score and the item's index; sorted best first once `sorted`.
    hits: Vec<(u32, u32)>,
    sorted: bool,
    /// The items to match for this query: a narrower query only matches what the shorter one did (`from_hits`), then every
    /// item from `tail` on (what came after that matching).
    scan: Option<Vec<u32>>,
    scan_at: usize,
    tail: usize,
    /// Whether `hits` holds every match of `query` among the items there are.
    done: bool,
    /// Among equal matches the shorter text first (file paths, as fzf); else the list's order (cards by id).
    shorter_first: bool,
    /// A question's answers (`y`, `n`): a key typed chooses its answer, nothing narrows the list.
    answers: bool,
    /// The first item (a list's `Done` row) comes after every other match once something is typed.
    first_last_when_typed: bool,
    /// The items from this index on (the search's projects and clients, after its cards, notes and docs) come after the
    /// ones before it once something is typed.
    later_from: usize,
    buf: Vec<char>,
}

impl Finder {
    /// A finder over these items, in this order (the order they show in with nothing typed).
    pub fn new(items: Vec<Item>) -> Finder {
        Finder::make(items, None, Config::DEFAULT)
    }

    /// A finder over file paths: `/` counts as a word start. Items come in through `feed` as they are found.
    pub fn paths(feed: Receiver<Vec<Item>>) -> Finder {
        let mut f = Finder::make(Vec::new(), Some(feed), Config::DEFAULT.match_paths());
        f.shorter_first = true;
        f
    }

    /// A question's answers, each with a one-letter key (`y`, `n`): typing a key chooses its answer, Enter does the
    /// chosen one.
    pub fn answers(items: Vec<Item>) -> Finder {
        let mut f = Finder::make(items, None, Config::DEFAULT);
        f.answers = true;
        f
    }

    /// Whether these are a question's answers: then what is typed chooses one and never narrows the list.
    pub fn is_answers(&self) -> bool {
        self.answers
    }

    /// The answer whose key is typed (`y` or `Y`), when these are a question's answers.
    pub fn answer(&self, typed: char) -> Option<&Item> {
        let mut key = [0; 4];
        let typed: &str = typed.encode_utf8(&mut key);
        self.items.iter().find(|it| self.answers && it.key.eq_ignore_ascii_case(typed))
    }

    fn make(items: Vec<Item>, feed: Option<Receiver<Vec<Item>>>, config: Config) -> Finder {
        let mut f = Finder {
            items,
            feed,
            query: String::new(),
            pattern: Pattern::parse("", CaseMatching::Smart, Normalization::Smart),
            matcher: Matcher::new(config),
            hits: Vec::new(),
            sorted: true,
            scan: None,
            scan_at: 0,
            tail: 0,
            done: false,
            shorter_first: false,
            answers: false,
            first_last_when_typed: false,
            later_from: usize::MAX,
            buf: Vec::new(),
        };
        f.restart(false);
        f
    }

    /// The first item (a list's `Done` row, which moves on) shows first while nothing is typed, and once something is,
    /// after every other match: a typed name picks its item, not that row.
    pub fn first_last_when_typed(mut self) -> Finder {
        self.first_last_when_typed = true;
        self
    }

    /// Once something is typed, the items from index `at` on come after every match before it.
    pub fn later_from(mut self, at: usize) -> Finder {
        self.later_from = at;
        self
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Matches `query` from now on (`work` does the matching).
    pub fn set_query(&mut self, query: &str) {
        if query == self.query {
            return;
        }
        // fzf's narrowing: letters added at the end match a subset of what matched (not with ! or |, which widen)
        let narrower = self.done && !self.query.is_empty() && query.starts_with(&self.query) && !query.contains(['!', '|', '\\'])
            && !self.query.ends_with(' ');
        self.query = query.to_string();
        self.pattern.reparse(query, CaseMatching::Smart, Normalization::Smart);
        self.restart(narrower);
    }

    fn restart(&mut self, narrower: bool) {
        if narrower {
            let mut before: Vec<u32> = self.hits.iter().map(|&(_, i)| i).collect();
            before.sort_unstable();
            self.scan = Some(before);
        } else {
            self.scan = None;
        }
        self.tail = if narrower { self.items.len() } else { 0 };
        self.scan_at = 0;
        self.hits.clear();
        self.sorted = true;
        self.done = false;
        if self.pattern.atoms.is_empty() {
            // nothing typed: every item, in its order
            self.hits = (0..self.items.len() as u32).map(|i| (0, i)).collect();
            self.scan = None;
            self.tail = self.items.len();
            self.done = true;
        }
    }

    /// Matches for at most `budget` (all of it with None), taking in the items that came meanwhile. Whether there is
    /// more to do: more to match, or more items to come.
    pub fn work(&mut self, budget: Option<Duration>) -> bool {
        let start = Instant::now();
        let over = |start: Instant| budget.is_some_and(|b| start.elapsed() >= b);
        loop {
            self.take_fed();
            if !self.done {
                self.match_some();
            }
            if self.done || over(start) {
                break;
            }
        }
        if !self.sorted {
            self.sort();
        }
        self.busy()
    }

    /// There is more to match, or more items to come.
    pub fn busy(&self) -> bool {
        !self.done || self.feed.is_some()
    }

    /// Items still come in (a folder being listed).
    pub fn filling(&self) -> bool {
        self.feed.is_some()
    }

    fn take_fed(&mut self) {
        let Some(feed) = &self.feed else { return };
        loop {
            match feed.try_recv() {
                Ok(more) => {
                    let from = self.items.len();
                    self.items.extend(more);
                    if self.pattern.atoms.is_empty() {
                        self.hits.extend((from as u32..self.items.len() as u32).map(|i| (0, i)));
                        self.tail = self.items.len();
                    } else {
                        self.done = false;
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.feed = None;
                    return;
                }
            }
        }
    }

    /// Matches the next chunk: of the narrower scan first, then of the items from `tail`.
    fn match_some(&mut self) {
        let Finder { items, pattern, matcher, hits, scan, scan_at, tail, buf, .. } = self;
        let mut n = 0;
        if let Some(list) = scan {
            while *scan_at < list.len() && n < CHUNK {
                let i = list[*scan_at];
                if let Some(score) = pattern.score(Utf32Str::new(&items[i as usize].text, buf), matcher) {
                    hits.push((score, i));
                }
                *scan_at += 1;
                n += 1;
            }
            if *scan_at < list.len() {
                self.sorted = false;
                return;
            }
        }
        while *tail < items.len() && n < CHUNK {
            let i = *tail;
            if let Some(score) = pattern.score(Utf32Str::new(&items[i].text, buf), matcher) {
                hits.push((score, i as u32));
            }
            *tail += 1;
            n += 1;
        }
        self.sorted = false;
        if *tail >= items.len() {
            self.done = true;
        }
    }

    /// Best first; among equals (paths) the shorter text, then the list's order. Nothing typed: the list's order. With
    /// `first_last_when_typed` the first item comes after every other match.
    fn sort(&mut self) {
        if !self.pattern.atoms.is_empty() {
            let (items, shorter, first_last) = (&self.items, self.shorter_first, self.first_last_when_typed);
            let len = |i: u32| if shorter { items[i as usize].text.len() } else { 0 };
            let last = |i: u32| first_last && i == 0;
            let later = |i: u32| i as usize >= self.later_from;
            self.hits.sort_unstable_by(|a, b| {
                last(a.1).cmp(&last(b.1)).then(later(a.1).cmp(&later(b.1))).then(b.0.cmp(&a.0)).then_with(|| len(a.1).cmp(&len(b.1))).then(a.1.cmp(&b.1))
            });
        }
        self.sorted = true;
    }

    /// How many match (so far), and of how many.
    pub fn count(&self) -> (usize, usize) {
        (self.hits.len(), self.items.len())
    }

    /// The widest item, in columns.
    pub fn widest(&self) -> usize {
        self.items.iter().map(|it| text::width(&it.text) + text::width(&it.extra)).max().unwrap_or(0)
    }

    /// The item at this place in the matches (best first).
    pub fn hit(&self, row: usize) -> Option<&Item> {
        self.hits.get(row).map(|&(_, i)| &self.items[i as usize])
    }

    /// Where the item with this id is among the matches.
    pub fn row_of(&self, id: &str) -> Option<usize> {
        self.hits.iter().position(|&(_, i)| self.items[i as usize].id == id)
    }

    /// The item whose key (or text) is `typed`, in any case: `>card gfw-5` picks GFW-5 whatever ranks first.
    pub fn exactly(&self, typed: &str) -> Option<&Item> {
        let typed = typed.trim();
        if typed.is_empty() {
            return None;
        }
        self.items.iter().find(|it| it.key.eq_ignore_ascii_case(typed)).or_else(|| self.items.iter().find(|it| it.text.eq_ignore_ascii_case(typed)))
    }

    /// A match's row at width `w`: the text with the letters that matched in bold, then its extra in `text-3`; the
    /// selected one on the `selected` fill.
    pub fn line(&mut self, row: usize, w: usize, selected: bool, t: &Theme) -> Line<'static> {
        let Some(&(_, i)) = self.hits.get(row) else { return Line::default() };
        let item = &self.items[i as usize];
        let mut marks: Vec<u32> = Vec::new();
        if !self.pattern.atoms.is_empty() {
            let _ = self.pattern.indices(Utf32Str::new(&item.text, &mut self.buf), &mut self.matcher, &mut marks);
            marks.sort_unstable();
            marks.dedup();
        }
        let plain = if item.fixed { t.faint() } else { t.text() };
        let base = if selected { plain.patch(t.selected(true)) } else { plain };
        let bold = base.add_modifier(Modifier::BOLD);
        let mut spans = vec![Span::styled(" ", base)];
        let mut run = String::new();
        let mut run_bold = false;
        for (ci, c) in item.text.chars().enumerate() {
            let b = marks.binary_search(&(ci as u32)).is_ok();
            if b != run_bold && !run.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut run), if run_bold { bold } else { base }));
            }
            run_bold = b;
            run.push(c);
        }
        if !run.is_empty() {
            spans.push(Span::styled(run, if run_bold { bold } else { base }));
        }
        if !item.extra.is_empty() {
            spans.push(Span::styled(item.extra.clone(), if selected { t.faint().patch(t.selected(true)) } else { t.faint() }));
        }
        let mut line = text::cut_line(spans, w);
        let used = text::spans_width(&line.spans);
        if selected && used < w {
            line.spans.push(Span::styled(" ".repeat(w - used), t.selected(true)));
        }
        line
    }
}
