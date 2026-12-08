//! A card: every field of the card's point 5 (title, column, assignee, labels, priority, builds on and needed by, a hold
//! and its reason, the description and acceptance criteria as Markdown, the comments newest last, its runs, its files,
//! its pull request), scrolling, finding, and Esc back to the board.
use crate::layout::card_at;
use crate::support::{Screen, demo_json, edited, no_color};
use hersir_tui::source::Source;
use hersir_tui::theme::{Colors, Mode, Theme};
use ratatui::crossterm::event::{KeyModifiers, MouseEventKind};
use ratatui::style::{Color, Modifier};
use serde_json::Value;

/// Opens a card by clicking it twice on a board wide enough for every column, then sets the size.
fn open(source: Option<Box<dyn Source>>, theme: Theme, id: &str, w: u16, h: u16) -> Screen {
    let mut s = match source {
        Some(src) => Screen::with(src, theme, 1200, 40),
        None => Screen::with(Box::new(hersir_tui::demo::DemoSource::at(crate::support::NOW)), theme, 1200, 40),
    };
    let (x, y) = card_at(&s, id).unwrap_or_else(|| panic!("{id} on the board"));
    s.click(x, y);
    s.click(x, y);
    assert_eq!(s.view(), "card", "{id} opened");
    s.resize(w, h);
    s
}

fn task(identifier: &str) -> Value {
    let all = demo_json("get_task");
    all["$answers"].as_object().unwrap().values().find(|t| t["identifier"] == identifier).unwrap().clone()
}

/// The index of the first line holding `needle`.
fn at(lines: &[String], needle: &str) -> usize {
    lines.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("{needle:?} isn't in the card:\n{}", lines.join("\n")))
}

/// The words of `text`, without Markdown's marks, for checking that wrapping lost nothing.
fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(|w| w.trim_matches(|c: char| "*_`#>[]().,;:".contains(c)).to_string()).filter(|w| !w.is_empty()).collect()
}

#[test]
fn gfw_1_shows_every_field() {
    for w in [120, 80, 60] {
        let mut s = open(None, no_color(), "GFW-1", w, 30);
        s.assert_shows("● GFW-1 · Groene Fiets webshop");
        let lines = s.whole_card();
        let all = lines.join("\n");
        assert!(lines[0].contains("Mollie webhook: retry failed payment updates"), "the title first at {w}: {:?}", lines[0]);
        let order = [
            "Column        In progress",
            "● Backend Agent works on it",
            "Assignee      Backend Agent",
            "Priority      Urgent",
            "Labels        backend · bug",
            "Builds on     GFW-4 BTW 9% for the books category · merged",
            "Needed by     GFW-7 Stock sync",
            "Hold          None",
            "Pull request  None yet",
            "Description",
            "Context",
            "What to build",
            "1. Keep each webhook call in",
            "2. Retry a failed one after 1, 5 and 30 minutes.",
            "• The retry runs in the queue worker",
            "Schedule::job(new RetryPaymentEvents)->everyMinute();",
            "│ Mollie's docs: a webhook must answer within 15",
            "(https://docs.mollie.com/reference/webhooks)",
            "Acceptance criteria 2 of 4",
            "☑ A failed webhook call is kept with its payload",
            "☑ It is retried after 1, 5 and 30 minutes",
            "☐ After three failures the order shows on Needs",
            "☐ The retries show in the order's history",
            "Comments 2",
            "Backend Agent · 2h ago",
            "Jeffrey · 30m ago",
            "Go on with the list.",
            "Runs 2",
            "Files 2",
            "mollie-webhook-sample.json  1.3 KB",
            "order-history.png  178 KB",
        ];
        let mut last = 0;
        for needle in order {
            let i = at(&lines, needle);
            assert!(i >= last, "{needle:?} comes after the one before it at {w}:\n{all}");
            last = i;
        }
        let needed = at(&lines, "Needed by");
        assert!(lines[needed..].iter().take(2).any(|l| l.contains("· To do")), "Needed by names the column at {w}:\n{all}");
        // the runs: agent, outcome, minutes, tokens (side by side from 76 columns, else on two lines)
        for (outcome, minutes, tokens) in [("Failed", "47 min", "2.4M in · 31k out"), ("Running", "14 min", "410k in · 5k out")] {
            let i = lines.iter().position(|l| l.contains("Backend Agent") && l.contains(outcome)).unwrap_or_else(|| panic!("{outcome} at {w}:\n{all}"));
            let both = format!("{} {}", lines[i], lines.get(i + 1).cloned().unwrap_or_default());
            assert!(both.contains(minutes) && both.contains(tokens), "run {outcome} at {w}: {both:?}");
        }
        // nothing of the description or the acceptance criteria is lost to wrapping
        let t = task("GFW-1");
        let shown = words(&all);
        for md in [t["descriptionMd"].as_str().unwrap(), t["acceptanceMd"].as_str().unwrap()] {
            for word in words(md) {
                let word = word.trim_end_matches(['.', ',', ';', ':']);
                // the list marks, a code block's language and a link's [text](address) join are Markdown, not text
                if word.is_empty() || word == "-" || word == "x" || word == "php" || word.contains("](") {
                    continue;
                }
                assert!(shown.iter().any(|s| s.contains(word)), "{word:?} of the Markdown is missing at {w}:\n{all}");
            }
        }
    }
}

#[test]
fn gfw_5_shows_its_hold_and_reason() {
    let reason = task("GFW-5")["holdReason"].as_str().unwrap().to_string();
    for w in [120, 60] {
        let mut s = open(None, no_color(), "GFW-5", w, 30);
        s.assert_shows("◆ GFW-5 · Groene Fiets webshop");
        let lines = s.whole_card();
        let all = lines.join("\n");
        let hold = at(&lines, "Hold          ◆ Needs your decision");
        // the reason under it, wrapped under the values, every word of it
        let under: Vec<&str> = lines[hold + 1..].iter().take_while(|l| l.starts_with("               ") || l.starts_with(" ".repeat(14).as_str())).map(|l| l.trim()).collect();
        assert_eq!(under.join(" "), reason, "the hold's reason at {w}:\n{all}");
        for needle in ["Column        To do", "Assignee      Frontend Agent", "Priority      Medium", "Labels        frontend", "Builds on     None", "Needed by     None"] {
            at(&lines, needle);
        }
    }
}

#[test]
fn gfw_2_shows_its_pull_request_branch_and_you() {
    let mut s = open(None, no_color(), "GFW-2", 120, 40);
    let lines = s.whole_card();
    let pr = at(&lines, "Pull request  #41 · Open");
    assert!(lines[pr + 1].contains("https://github.com/groene-fiets/webshop/pull/41"));
    at(&lines, "Assignee      Jeffrey (you)");
    at(&lines, "Branch        gizai/gfw-2-product-filters-price-range-slider");
    s.assert_shows("◆ GFW-2");
    // GFW-8: a merged pull request
    let mut s = open(None, no_color(), "GFW-8", 120, 40);
    let lines = s.whole_card();
    at(&lines, "Pull request  #39 · Merged");
}

/// The Markdown in terminal text: headings and **bold** bold, *italic* italic, a link underlined, the selected line…
#[test]
fn markdown_styles() {
    let s = open(None, no_color(), "GFW-1", 120, 60);
    let style_at = |needle: &str, offset: u16| {
        let (x, y) = s.find(needle).unwrap_or_else(|| panic!("{needle:?}:\n{}", s.text()));
        s.cell(x + offset, y).modifier
    };
    assert!(style_at("Context", 0).contains(Modifier::BOLD), "a heading is bold");
    assert!(style_at("What to build", 0).contains(Modifier::BOLD), "a heading is bold");
    assert!(style_at("our webhook", 4).contains(Modifier::BOLD), "**webhook** is bold");
    assert!(style_at("stays open", 6).contains(Modifier::ITALIC), "*open* is italic");
    assert!(style_at("Mollie's webhook guide", 0).contains(Modifier::UNDERLINED), "a link is underlined");
    assert!(style_at("Description", 0).contains(Modifier::BOLD), "a section is bold");
    // without colour, `code` keeps its backticks
    s.assert_shows("`payment_events`");

    // with colour: a code block on `side`, `code` on `raised`, ☑ in `success`
    let s = open(None, Theme::new(Mode::Dark, Colors::TrueColor), "GFW-1", 120, 60);
    let (x, y) = s.find("Schedule::job").unwrap();
    assert_eq!(s.cell(x, y).bg, Color::Rgb(0x14, 0x15, 0x19), "a code block on side");
    let (x, y) = s.find("payment_events").unwrap();
    assert_eq!(s.cell(x, y).bg, Color::Rgb(0x1f, 0x21, 0x25), "code on raised");
    s.assert_hides("`payment_events`");
    let (x, y) = s.find("☑").unwrap();
    assert_eq!(s.cell(x, y).fg, Color::Rgb(0x4c, 0xc3, 0x8a), "☑ in success");
    let (x, y) = s.find("● Backend Agent works on it").unwrap();
    assert_eq!(s.cell(x, y).fg, Color::Rgb(0x2f, 0xd3, 0xc6), "working in teal");
}

/// The comments come newest last, whatever order the Source answers them in.
#[test]
fn comments_come_newest_last() {
    let reversed = edited(|cmd, _, mut answer| {
        if cmd == "list_comments" {
            answer.as_array_mut().unwrap().reverse();
        }
        Ok(answer)
    });
    let mut s = open(Some(reversed), no_color(), "GFW-2", 120, 40);
    let lines = s.whole_card();
    let all = lines.join("\n");
    at(&lines, "Comments 6");
    // a comment starts with its author and when (2h ago, yesterday…)
    let authors: Vec<&String> = lines.iter().filter(|l| ["Frontend Agent · ", "Jeffrey · ", "QA Agent · "].iter().any(|a| l.starts_with(&format!("   {a}")))).collect();
    assert_eq!(authors.len(), 6, "{all}");
    // the demo's comments on GFW-2, oldest first: Frontend Agent, Jeffrey, Frontend Agent, QA Agent, Frontend Agent, QA Agent
    let comments = demo_json("list_comments")["$answers"]["01a1b19a-2bec-7456-b39c-26558476a7aa"].clone();
    let mut by_time: Vec<(i64, String)> = comments.as_array().unwrap().iter()
        .map(|c| (c["createdAt"].as_i64().unwrap(), c["authorName"].as_str().unwrap().to_string())).collect();
    by_time.sort();
    for (line, (_, author)) in authors.iter().zip(&by_time) {
        assert!(line.trim_start().starts_with(&format!("{author} · ")), "{line:?} should be {author}'s: {authors:?}");
    }
    assert!(authors[1].contains("Jeffrey") && authors[5].contains("QA Agent"), "{authors:?}");
}

/// It scrolls: ↑ ↓ j k a line, PgUp PgDn Space a page, g G Home End top and bottom, the wheel three lines; the header
/// says where.
#[test]
fn a_card_scrolls() {
    let mut s = open(None, no_color(), "GFW-1", 80, 20);
    let place = |s: &Screen| -> String {
        let head = s.row(1);
        head.split_whitespace().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ")
    };
    let top = |s: &Screen| -> usize { place(s).split('–').next().unwrap().parse().unwrap() };
    assert_eq!(top(&s), 1, "{}", s.text());
    let total: usize = place(&s).rsplit(' ').next().unwrap().parse().unwrap();
    s.keys("j");
    assert_eq!(top(&s), 2);
    s.keys("Down Down");
    assert_eq!(top(&s), 4);
    s.keys("k Up");
    assert_eq!(top(&s), 2);
    // 20 rows: the status bar, the panes' names and the card's header leave 17 for its lines, a page
    let page = 17;
    s.keys("PgDn");
    assert_eq!(top(&s), 2 + page);
    s.keys("PgUp");
    assert_eq!(top(&s), 2);
    s.keys("Space");
    assert_eq!(top(&s), 2 + page);
    s.keys("G");
    assert_eq!(place(&s), format!("{}–{total} of {total}", total - page + 1));
    s.assert_shows("order-history.png");
    s.keys("g");
    assert_eq!(top(&s), 1);
    s.keys("End");
    s.assert_shows("order-history.png");
    s.keys("Home");
    assert_eq!(top(&s), 1);
    // the wheel: three lines
    let (x, y) = s.find("Column").unwrap();
    s.mouse(MouseEventKind::ScrollDown, x, y, KeyModifiers::NONE);
    assert_eq!(top(&s), 4);
    s.mouse(MouseEventKind::ScrollUp, x, y, KeyModifiers::NONE);
    assert_eq!(top(&s), 1);
    // h and l don't move it, and don't leave
    s.keys("h l Left Right");
    assert_eq!(top(&s), 1);
    assert_eq!(s.view(), "card");
}

/// `/` finds a word in the card, Enter goes to it, n to the next; Esc stops finding, then goes back.
#[test]
fn find_in_a_card() {
    let mut s = open(None, no_color(), "GFW-1", 80, 20);
    s.keys("/").typed("retries");
    assert!(s.app.view().typing());
    s.assert_shows(" /retries");
    s.keys("Enter");
    s.assert_shows("n next · Esc done");
    let found = |s: &Screen| -> String {
        (0..s.height()).find(|&y| s.cell(2, y).modifier.contains(Modifier::REVERSED)).map(|y| s.row(y).trim().to_string()).unwrap_or_default()
    };
    let first = found(&s);
    assert!(first.contains("retries"), "{first:?}\n{}", s.text());
    s.keys("n");
    let second = found(&s);
    assert!(second.contains("retries") && second != first, "{second:?}");
    // q is a letter while it takes text
    s.keys("/").typed("q");
    assert!(!s.app.quit);
    s.keys("Esc");
    s.assert_hides("n next");
    assert_eq!(s.view(), "card");
    s.keys("/").typed("zebra").keys("Enter");
    s.assert_shows("Not in this card · Esc done");
    s.keys("Esc");
    s.assert_hides("Not in this card");
    assert_eq!(s.view(), "card");
    s.keys("Esc");
    assert_eq!(s.view(), "board");
}

/// A card whose commands fail says what couldn't load, field by field, and doesn't panic.
#[test]
fn a_card_that_cannot_load_says_so() {
    let broken = edited(|cmd, _, answer| match cmd {
        "list_comments" | "list_runs" | "list_files" | "get_builds_on" => Err(crate::support::fail("the socket closed")),
        _ => Ok(answer),
    });
    let mut s = open(Some(broken), no_color(), "GFW-1", 80, 30);
    let lines = s.whole_card();
    assert_eq!(lines.iter().filter(|l| l.contains("Couldn't load them: the socket closed")).count(), 3, "{}", lines.join("\n"));
    at(&lines, "Builds on     Couldn't load it: the socket closed");
    let broken = edited(|cmd, _, answer| if cmd == "get_task" { Err(crate::support::fail("no such card")) } else { Ok(answer) });
    let s = open(Some(broken), no_color(), "GFW-1", 80, 30);
    s.assert_shows("Couldn't load the card: no such card");
}
