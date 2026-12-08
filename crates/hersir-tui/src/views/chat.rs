//! A chat of the Chief's that waits for you, to answer it: its messages (yours and the Chief's, and Hersir's notes) as
//! Markdown in terminal text, newest at the bottom, and an answer box. Enter in the Inbox opens it with the box taking
//! text: Enter sends (`send_chat`), Esc leaves the box. Outside the box, `e` opens `$VISUAL` or `$EDITOR` for a longer
//! answer (hersir-tui suspended meanwhile; what it saves is sent), Enter goes back into the box, `x` dismisses the chat
//! as × in the Inbox does. The Chief's reply comes in live (`chat-events`, `chat-changed`) and shows when it is a message;
//! meanwhile the view says the Chief is answering. Nothing else of the Chat page: no queue, files or Runs on.
use super::{Ctx, Reply, Route, View, ViewInfo};
use crate::approvals::Said;
use crate::inbox;
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::markdown;
use crate::model::{ChatMessage, ChatThread};
use crate::source::Commands;
use crate::text::{self, cut_line, wrap};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

pub const INFO: ViewInfo = ViewInfo { name: "chat", title: "Chat", keys: KEYS, commands: &[], open };

const KEYS: &[KeyHelp] = &[
    help("Enter", "In the box: send the answer; else: type in the box"),
    help("Esc", "Leave the box; else back to the Inbox"),
    help("e", "Write the answer in $VISUAL or $EDITOR; saving sends it"),
    help("x", "Dismiss the chat (the Chief's questions)"),
    help("↑ ↓  j k", "Scroll a line"),
    help("PgUp PgDn", "Scroll a page (also in the box)"),
    help("g G  Home End", "Top, bottom"),
];

const SENT_WROTE: &[&str] = &["chat_messages", "chat_threads"];
const DISMISS_WROTE: &[&str] = &["chat_threads"];

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let id = route.id.clone().unwrap_or_default();
    let mut v = Chat {
        messages: Err(String::new()),
        answering: false,
        typed: String::new(),
        typing: true,
        said: None,
        lines: Vec::new(),
        built_for: 0,
        dirty: true,
        top: usize::MAX,
        bottom: true,
        page: 1,
        id,
    };
    v.load(ctx);
    v.load_live(ctx);
    Box::new(v)
}

pub struct Chat {
    id: String,
    messages: Result<Vec<ChatMessage>, String>,
    /// The Chief is answering in this chat now (`chat_live`).
    answering: bool,
    /// The answer in the box, and whether the box takes text now.
    typed: String,
    typing: bool,
    /// What happened to the last answer sent, or to ×.
    said: Option<Said>,
    lines: Vec<Line<'static>>,
    built_for: u16,
    dirty: bool,
    top: usize,
    /// Scrolled to the newest: it stays there as messages come in.
    bottom: bool,
    page: usize,
}

impl Chat {
    fn load(&mut self, ctx: &Ctx) {
        self.messages = ctx.source.chat_messages(&self.id).map_err(|e| e.0);
        self.dirty = true;
    }

    fn load_live(&mut self, ctx: &Ctx) {
        if let Ok(live) = ctx.source.chat_live() {
            self.answering = live.iter().any(|s| s.thread_id == self.id);
        }
        self.dirty = true;
    }

    fn thread<'a>(&self, ctx: &'a Ctx) -> Option<&'a ChatThread> {
        ctx.data.chats.iter().find(|c| c.id == self.id)
    }

    fn send(&mut self, text: &str, ctx: &Ctx) -> Reply {
        let text = text.trim_end();
        if text.trim().is_empty() {
            self.said = Some(Said::failed("Nothing was sent: the answer is empty."));
            return Reply::Done;
        }
        match ctx.source.send_chat(&self.id, text) {
            Ok(_) => {
                self.typed.clear();
                self.typing = false;
                self.bottom = true;
                // whether the Chief answers now is Hersir's to say (chat_live, and chat-changed when it starts)
                self.load_live(ctx);
                self.said = Some(Said::ok("Sent. The Chief's reply shows here when it is done."));
                Reply::Wrote(SENT_WROTE)
            }
            Err(e) => {
                self.said = Some(Said::failed(format!("Couldn't send it: {e}")));
                Reply::Done
            }
        }
    }

    fn build(&self, w: usize, ctx: &Ctx) -> Vec<Line<'static>> {
        let t = ctx.theme;
        let messages = match &self.messages {
            Err(e) if e.is_empty() => return Vec::new(),
            Err(e) => return wrap(&[Span::styled(format!("Couldn't load the chat: {e}"), t.danger())], w, &[], &[]),
            Ok(m) => m,
        };
        let mut out: Vec<Line<'static>> = Vec::new();
        for m in messages {
            let body = m.body_md.as_deref().unwrap_or("").trim();
            if body.is_empty() || !matches!(m.role.as_str(), "user" | "agent" | "system") {
                continue;
            }
            if !out.is_empty() {
                out.push(Line::default());
            }
            if m.role == "system" {
                // Hersir's notes: what you decided on a call, a switch, a limit
                out.extend(wrap(&[Span::styled(body.to_string(), t.faint())], w, &[], &[]));
                continue;
            }
            let who = m.author_name.clone().filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| if m.role == "user" { "You".into() } else { "Chief".into() });
            out.push(cut_line(vec![Span::styled(who, t.strong()), Span::styled(format!(" · {}", text::ago(m.created_at, ctx.data.now)), t.faint())], w));
            out.extend(markdown::render(body, w, 2, t));
        }
        if out.is_empty() {
            out.push(Line::from(Span::styled("No messages yet.", t.faint())));
        }
        out
    }
}

impl View for Chat {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn typing(&self) -> bool {
        self.typing
    }

    /// Its messages again after a message in it (or a write to chat messages), and whether the Chief answers after
    /// `chat-changed`; it stays at the newest while it was there.
    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.chat(&self.id) {
            self.load(ctx);
        }
        if changed.all || changed.chat_live {
            self.load_live(ctx);
        }
        self.dirty = true;
    }

    fn edited(&mut self, text: Result<String, String>, ctx: &Ctx) -> Reply {
        match text {
            Ok(text) => {
                // what the editor saved is the whole answer; the box had its start
                self.typed.clear();
                self.send(&text, ctx)
            }
            Err(why) => {
                self.said = Some(Said::failed(why));
                Reply::Done
            }
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        let plain = !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        // the page keys scroll also while the box takes text
        match k.code {
            KeyCode::PageUp => {
                self.top = self.top.saturating_sub(self.page);
                self.bottom = false;
                return Reply::Done;
            }
            KeyCode::PageDown => {
                self.top = self.top.saturating_add(self.page);
                return Reply::Done;
            }
            _ => {}
        }
        if self.typing {
            match k.code {
                KeyCode::Enter => {
                    let text = self.typed.clone();
                    return self.send(&text, ctx);
                }
                KeyCode::Esc => self.typing = false,
                KeyCode::Backspace => {
                    self.typed.pop();
                }
                KeyCode::Char(c) if plain => self.typed.push(c),
                _ => {}
            }
            return Reply::Done;
        }
        match k.code {
            KeyCode::Enter => {
                self.typing = true;
                self.said = None;
                return Reply::Done;
            }
            KeyCode::Esc => return Reply::Back,
            _ => {}
        }
        if is(&k, 'e') {
            self.said = None;
            return Reply::Edit(self.typed.clone());
        }
        if is(&k, 'x') {
            let Some(chat) = self.thread(ctx) else { return Reply::Done };
            if !(chat.from_chief() && chat.waiting) {
                self.said = Some(Said::failed(if inbox::has_pending(chat) {
                    "This chat stays in the Inbox until you approve or discard each of its calls."
                } else {
                    "This chat doesn't wait for you."
                }));
                return Reply::Done;
            }
            self.said = Some(match ctx.source.dismiss_chat(&self.id) {
                Ok(()) => Said::ok("Dismissed: this chat no longer waits for you."),
                Err(e) => Said::failed(format!("Couldn't dismiss the chat: {e}")),
            });
            return Reply::Wrote(DISMISS_WROTE);
        }
        match movement(&k) {
            Some(Move::Up) => {
                self.top = self.top.saturating_sub(1);
                self.bottom = false;
            }
            Some(Move::Down) => self.top = self.top.saturating_add(1),
            Some(Move::Top) => {
                self.top = 0;
                self.bottom = false;
            }
            Some(Move::Bottom) => self.bottom = true,
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match m.kind {
            MouseEventKind::ScrollUp => {
                self.top = self.top.saturating_sub(3);
                self.bottom = false;
            }
            MouseEventKind::ScrollDown => self.top = self.top.saturating_add(3),
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 4 || area.height == 0 {
            return;
        }
        let t = ctx.theme;
        let w = area.width - 2;
        if self.dirty || self.built_for != w {
            self.lines = self.build(w as usize, ctx);
            self.built_for = w;
            self.dirty = false;
        }
        let thread = self.thread(ctx);

        // under the messages: whether the Chief answers, what happened, a rule, the box, its keys
        let mut foot: Vec<Line<'static>> = Vec::new();
        if self.answering {
            foot.push(Line::from(vec![Span::raw(" "), Span::styled("● The Chief is answering…", t.live())]));
        }
        if let Some(said) = &self.said {
            foot.extend(said.line(area.width as usize - 1, t));
        }
        let box_h = 3u16.min(area.height.saturating_sub(2));
        let foot_h = (foot.len() as u16).min(area.height.saturating_sub(1 + box_h) / 2);
        let body_h = area.height.saturating_sub(1 + foot_h + box_h) as usize;
        self.page = body_h.max(1);
        let n = self.lines.len();
        let last_top = n.saturating_sub(body_h);
        if self.bottom || self.top >= last_top {
            self.top = last_top;
            self.bottom = true;
        }

        // the header: the label, the title, where it is scrolled to
        let mut head = vec![Span::raw(" ")];
        // ◆ and the label in gold while the chat waits for you; after, the label only
        if let Some(chat) = thread
            && let Some(label) = inbox::chat_label(chat)
        {
            if chat.waits() {
                head.push(Span::styled(format!("◆ {label}  "), t.needs()));
            } else {
                head.push(Span::styled(format!("{label}  "), t.dim()));
            }
        }
        let title = thread.map(|c| c.title.clone()).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Chat".into());
        head.push(Span::styled(title, if ctx.focused { t.focus() } else { t.strong() }));
        let place = if n > body_h && body_h > 0 { format!(" {}–{} of {} ", self.top + 1, (self.top + body_h).min(n), n) } else { String::new() };
        let pw = text::width(&place) as u16;
        let hw = area.width.saturating_sub(pw);
        f.buffer_mut().set_line(area.x, area.y, &cut_line(head, hw as usize), hw);
        if pw > 0 && pw < area.width {
            f.buffer_mut().set_string(area.x + hw, area.y, &place, t.faint());
        }

        for (i, line) in self.lines.iter().skip(self.top).take(body_h).enumerate() {
            f.buffer_mut().set_line(area.x + 1, area.y + 1 + i as u16, line, w);
        }
        let mut y = area.y + 1 + body_h as u16;
        for l in foot.iter().take(foot_h as usize) {
            f.buffer_mut().set_line(area.x, y, l, area.width);
            y += 1;
        }
        if box_h < 3 {
            return;
        }
        // the box: a rule, the answer (its end when it is longer than the line), its keys
        f.buffer_mut().set_string(area.x, y, "─".repeat(area.width as usize), t.rule());
        let room = (area.width as usize).saturating_sub(4);
        let shown = tail(&self.typed, room);
        let mut spans = vec![Span::styled(" › ", if self.typing { t.focus() } else { t.faint() })];
        if self.typed.is_empty() && !self.typing {
            spans.push(Span::styled("Your answer", t.faint()));
        } else {
            spans.push(Span::styled(shown.clone(), t.text()));
        }
        f.buffer_mut().set_line(area.x, y + 1, &cut_line(spans, area.width as usize), area.width);
        if self.typing {
            let x = area.x + 3 + text::width(&shown) as u16;
            if x < area.x + area.width {
                f.set_cursor_position((x, y + 1));
            }
        }
        let dismiss = thread.is_some_and(|c| c.from_chief() && c.waiting);
        let keys = if self.typing {
            "Enter send · Esc leave the box".to_string()
        } else {
            format!("Enter type · e write in $EDITOR{} · Esc back", if dismiss { " · x dismiss" } else { "" })
        };
        f.buffer_mut().set_line(area.x, y + 2, &cut_line(vec![Span::styled(format!(" {keys}"), t.faint())], area.width as usize), area.width);
    }
}

/// The end of `s` that fits in `max` columns: what was typed last stays in sight.
fn tail(s: &str, max: usize) -> String {
    if text::width(s) <= max {
        return s.to_string();
    }
    let mut out: Vec<char> = Vec::new();
    let mut used = 0;
    for ch in s.chars().rev() {
        let w = text::width(&ch.to_string());
        if used + w + 1 > max {
            break;
        }
        used += w;
        out.push(ch);
    }
    out.reverse();
    format!("…{}", out.into_iter().collect::<String>())
}
