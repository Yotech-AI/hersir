//! Settings → Notifications (GA-415): a desktop notification per kind, in the window's order and words (`NOTIFY` in
//! `src/pages/SettingsPage.tsx`); Enter switches one and saves at once, as the window does.
use super::{Part, Row, get_settings, heading, note, save_settings};
use crate::text::wrap;
use ratatui::text::Span;
use crate::live::Changed;
use crate::theme::Theme;
use crate::views::{Ctx, Reply};
use serde_json::{Value, json};

/// Each switch: its key in `notifications`, and what it says.
const NOTIFY: &[(&str, &str)] = &[
    ("hold", "A card goes on hold"),
    ("waiting", "A card waits for your review or deploy"),
    ("leadAsks", "The Chief asks you something (a Question or Approval chat)"),
    ("leadAnswered", "The Chief answers in a chat while the Hersir window is hidden or in the background"),
];

#[derive(Default)]
pub struct Notifications {
    settings: Option<Result<Value, String>>,
}

impl Part for Notifications {
    fn key(&self) -> &'static str {
        "notifications"
    }

    fn title(&self) -> &'static str {
        "Notifications"
    }

    fn load(&mut self, ctx: &Ctx) {
        self.settings = Some(get_settings(ctx.source));
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.any(&["settings"]) {
            self.load(ctx);
        }
    }

    fn rows(&self, w: usize, t: &Theme, _ctx: &Ctx) -> Vec<Row> {
        let s = match &self.settings {
            None => return note("Loading…", w, t.faint()),
            Some(Err(e)) => return note(&format!("Couldn't load the settings: {e}"), w, t.danger()),
            Some(Ok(s)) => s,
        };
        let mut rows = vec![heading("Notify me when", w, t)];
        rows.extend(note("A desktop notification when something needs you, also while Hersir is hidden.", w, t.faint()));
        for (key, what) in NOTIFY {
            let on = s["notifications"][*key].as_bool().unwrap_or(true);
            // the switch first, then what it is about, wrapped under itself
            let first = vec![Span::styled(if on { "On   " } else { "Off  " }, t.text())];
            let rest = vec![Span::raw("     ")];
            for (i, line) in wrap(&[Span::styled(what.to_string(), t.text())], w, &first, &rest).into_iter().enumerate() {
                rows.push(if i == 0 { Row::act(*key, line) } else { Row::text(line) });
            }
        }
        rows
    }

    fn enter(&mut self, id: &str, ctx: &Ctx) -> Reply {
        let result = get_settings(ctx.source).and_then(|mut s| {
            let on = s["notifications"][id].as_bool().unwrap_or(true);
            s["notifications"][id] = json!(!on);
            save_settings(ctx.source, &s)
        });
        match result {
            Ok(()) => Reply::Wrote(&["settings"]),
            Err(why) => Reply::Say(why),
        }
    }

    fn hint(&self, id: Option<&str>) -> String {
        if id.is_some() { "Enter switch".into() } else { String::new() }
    }
}
