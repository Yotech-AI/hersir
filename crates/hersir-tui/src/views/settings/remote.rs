//! Settings → Remote (GA-415): Use from other devices, as the window's (`src/components/RemoteSettings.tsx`,
//! `PairDialog.tsx`, `src/lib/remote.ts`): the switch and Keep awake (`remote_set`), the devices paired with this
//! computer with when each was last seen, Remove (`x`, after the window's question: `remote_remove_device`), and Add a
//! device: `remote_pair_start`, then its QR code drawn in half blocks and the code to type, how long they work, and when a
//! device joins the window's question to add it (`remote_pair_answer`, "full" as the window answers), or Cancel
//! (`remote_pair_cancel`).
//!
//! The window hears a device join through `remote-changed`, which doesn't reach the terminal: while a pairing is shown
//! this part ticks, and asks `remote_status` (which carries the pairing) at most every 2 seconds. Nothing is asked
//! while no pairing is shown.
use super::data::{act_row, long, read, under, when};
use super::{Part, Row, confirm, note, said};
use crate::live::Changed;
use crate::theme::{Colors, Theme, nearest_256};
use crate::views::{Ctx, Reply};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use serde::Deserialize;
use serde_json::json;
use std::cell::Cell;
use std::time::{Duration, Instant};

/// How often an open pairing asks whether a device joined.
const ASK_EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Device {
    id: String,
    name: String,
    kind: String,
    scope: String,
    connected: bool,
    last_seen_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Problem {
    kind: String,
    message: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Joined {
    name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Pairing {
    pairing_id: String,
    qr: String,
    code: String,
    expires_at: i64,
    joined: Option<Joined>,
    problem: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Status {
    on: bool,
    keep_awake: bool,
    devices: Vec<Device>,
    problem: Option<Problem>,
    pairing: Option<Pairing>,
}

/// This computer, as the window's texts name it without a workspace's name.
const HOST: &str = "this computer";

#[derive(Default)]
pub struct Remote {
    status: Option<Result<Status, String>>,
    /// Add a device: the pairing shown, or why it couldn't start.
    pairing: Option<Result<Pairing, String>>,
    /// When the open pairing last asked whether a device joined.
    asked: Cell<Option<Instant>>,
    said: Option<(bool, String)>,
}

fn device_line(d: &Device, now: i64) -> String {
    let kind = if d.kind == "web" { "phone" } else { "desktop" };
    let seen = if d.connected {
        "connected now".to_string()
    } else {
        d.last_seen_at.map(|at| when(at, now)).unwrap_or_else(|| "not connected yet".into())
    };
    let scope = if d.scope == "board" { "Board and chat only" } else { "Everything" };
    format!(" · {kind} · {seen} · {scope}")
}

impl Remote {
    fn status(&self) -> Option<&Status> {
        self.status.as_ref().and_then(|s| s.as_ref().ok())
    }

    fn take(&mut self, r: Result<Status, String>) -> Reply {
        match r {
            Ok(s) => {
                self.said = None;
                self.status = Some(Ok(s));
                Reply::Done
            }
            Err(e) => {
                self.said = Some((false, e.clone()));
                Reply::Say(e)
            }
        }
    }

    fn start_pairing(&mut self, ctx: &Ctx) {
        self.pairing = Some(read(ctx, "remote_pair_start", json!({})));
        self.asked.set(Some(Instant::now()));
    }

    fn end_pairing(&mut self, ctx: &Ctx) {
        if let Some(Ok(p)) = &self.pairing {
            let _ = ctx.source.call("remote_pair_cancel", json!({ "pairingId": p.pairing_id }));
        }
        self.pairing = None;
    }

    fn pairing_rows(&self, rows: &mut Vec<Row>, w: usize, t: &Theme, ctx: &Ctx) {
        let now = ctx.data.now;
        let p = match &self.pairing {
            None => return,
            Some(Err(e)) => {
                rows.push(Row::gap());
                rows.extend(note(e, w, t.danger()));
                rows.push(Row::act("pair-close", Line::from(Span::styled("Close", t.text()))));
                return;
            }
            Some(Ok(p)) => p,
        };
        rows.push(Row::gap());
        if p.problem.is_none()
            && let Some(j) = &p.joined
        {
            rows.push(super::heading(&format!("Add {} to {HOST}?", j.name), w, t));
            rows.extend(note(
                &format!(
                    "This device can do what you can do on {HOST}, apart from what only {HOST} itself does: the terminal, the editor, \
                     folders, accounts, backups and updates."
                ),
                w,
                t.text(),
            ));
            rows.push(Row::act("pair-add", Line::from(Span::styled("Add", t.strong()))));
            rows.push(Row::act("pair-close", Line::from(Span::styled("Cancel", t.text()))));
            return;
        }
        rows.push(super::heading(&format!("Add a device to {HOST}"), w, t));
        rows.extend(note(
            "Open Hersir on your other computer and choose Add a computer, or scan this with your phone's camera. It works for 5 minutes.",
            w,
            t.faint(),
        ));
        let ended = p.problem.clone().or_else(|| (p.expires_at <= now).then(|| "This code has expired.".to_string()));
        if let Some(why) = ended {
            rows.extend(note(&why, w, t.warning()));
            rows.push(Row::act("pair-again", Line::from(Span::styled("Show a new code", t.text()))));
            rows.push(Row::act("pair-close", Line::from(Span::styled("Close", t.text()))));
            return;
        }
        match qr::modules(&p.qr) {
            Some(mods) if mods.len() + 4 <= w => rows.extend(qr_rows(&mods, t)),
            Some(_) => rows.extend(note("Widen the terminal to show the QR code; the code below works too.", w, t.faint())),
            None => {}
        }
        rows.push(Row::text(Line::from(Span::styled("Or type this code", t.faint()))));
        rows.push(Row::text(Line::from(Span::styled(p.code.clone(), t.strong()))));
        let left = (p.expires_at - now).max(0);
        let mins = (left as f64 / 60_000.0).ceil() as i64;
        let works = if mins <= 1 { "Works for less than a minute more.".to_string() } else { format!("Works for {mins} more minutes.") };
        rows.push(Row::text(Line::from(Span::styled(works, t.faint()))));
        rows.push(Row::act("pair-close", Line::from(Span::styled("Cancel", t.text()))));
    }
}

/// The QR code in half blocks, light on dark as a camera needs it (black and white in every theme; without colour the
/// terminal's own text on its background), with a quiet zone of two modules.
fn qr_rows(mods: &[Vec<bool>], t: &Theme) -> Vec<Row> {
    let (light, dark) = ((255u8, 255u8, 255u8), (0u8, 0u8, 0u8));
    let color = |(r, g, b): (u8, u8, u8)| match t.colors {
        Colors::TrueColor => Some(Color::Rgb(r, g, b)),
        Colors::Ansi256 => Some(Color::Indexed(nearest_256(r, g, b))),
        Colors::Off => None,
    };
    let style = match (color(light), color(dark)) {
        (Some(fg), Some(bg)) => Style::new().fg(fg).bg(bg),
        _ => Style::new(),
    };
    let n = mods.len() as i64;
    let quiet = 2;
    // a module is light outside the code (the quiet zone) and where the code is light
    let lit = |x: i64, y: i64| x < 0 || y < 0 || x >= n || y >= n || !mods[y as usize][x as usize];
    let mut rows = Vec::new();
    let mut y = -quiet;
    while y < n + quiet {
        let mut s = String::new();
        for x in -quiet..n + quiet {
            s.push(match (lit(x, y), lit(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        rows.push(Row::text(Line::from(Span::styled(s, style))));
        y += 2;
    }
    rows
}

impl Part for Remote {
    fn key(&self) -> &'static str {
        "remote"
    }
    fn title(&self) -> &'static str {
        "Remote"
    }

    fn load(&mut self, ctx: &Ctx) {
        self.status = Some(read(ctx, "remote_status", json!({})));
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.all || changed.any(&["remote"]) {
            self.load(ctx);
        }
    }

    fn ticking(&self) -> bool {
        matches!(&self.pairing, Some(Ok(p)) if p.joined.is_none() && p.problem.is_none())
    }

    fn tick(&mut self, ctx: &Ctx) {
        // between asks the minutes left still count down: the program draws after each tick
        if self.asked.get().is_some_and(|at| at.elapsed() < ASK_EVERY) {
            return;
        }
        self.asked.set(Some(Instant::now()));
        let Ok(s) = read::<Status>(ctx, "remote_status", json!({})) else { return };
        if let (Some(Ok(shown)), Some(p)) = (&self.pairing, &s.pairing)
            && shown.pairing_id.eq_ignore_ascii_case(&p.pairing_id)
        {
            self.pairing = Some(Ok(p.clone()));
        }
        self.status = Some(Ok(s));
    }

    fn rows(&self, w: usize, t: &Theme, ctx: &Ctx) -> Vec<Row> {
        let now = ctx.data.now;
        let mut rows = note(&format!("Work on {HOST}'s projects from your other computers and your phone."), w, t.faint());
        rows.extend(said(&self.said, w, t));
        let s = match &self.status {
            None => return rows,
            Some(Err(e)) => {
                rows.extend(note(&format!("It can't be shown now: {e}"), w, t.danger()));
                return rows;
            }
            Some(Ok(s)) => s,
        };
        let blocked = !s.on && s.problem.as_ref().is_some_and(|p| p.kind == "signed_out" || p.kind == "plan");
        rows.push(act_row("on", "Use from other devices", vec![Span::styled(if s.on { "On" } else { "Off" }, t.text())], w, t));
        match &s.problem {
            Some(p) if blocked => rows.extend(under(&p.message, t.faint(), w)),
            Some(p) if p.kind != "signed_out" && p.kind != "plan" => rows.extend(under(&p.message, t.warning(), w)),
            _ => rows.extend(under("Through Hersir Cloud, end to end encrypted. This computer must stay on.", t.faint(), w)),
        }
        rows.push(act_row("awake", "Keep awake", vec![Span::styled(if s.keep_awake { "On" } else { "Off" }, t.text())], w, t));
        rows.extend(under("On by default without a battery. Hersir can't wake a computer that sleeps.", t.faint(), w));
        rows.push(Row::gap());
        if s.devices.is_empty() {
            rows.extend(long(
                "Your devices",
                &format!("No devices yet. Add your MacBook or your phone: each one joins with a code {HOST} shows."),
                t.faint(),
                w,
                t,
            ));
        } else {
            rows.push(Row::text(super::field("Your devices", Vec::new(), w, t)));
            for d in &s.devices {
                let line = vec![Span::styled(d.name.clone(), t.text()), Span::styled(device_line(d, now), t.dim())];
                rows.push(Row::act(format!("device:{}", d.id), crate::text::cut_line(line, w)));
            }
        }
        if self.pairing.is_none() {
            rows.push(act_row("pair", "", vec![Span::styled("Add a device", t.text())], w, t));
        }
        self.pairing_rows(&mut rows, w, t, ctx);
        rows
    }

    fn enter(&mut self, id: &str, ctx: &Ctx) -> Reply {
        let Some(s) = self.status().cloned() else { return Reply::Done };
        match id {
            "on" => {
                let got = read(ctx, "remote_set", json!({ "s": { "on": !s.on } }));
                self.take(got)
            }
            "awake" if !s.on => Reply::Say("Turn on Use from other devices first.".into()),
            "awake" => {
                let got = read(ctx, "remote_set", json!({ "s": { "keepAwake": !s.keep_awake } }));
                self.take(got)
            }
            "pair" if !s.on => Reply::Say("Turn on Use from other devices first.".into()),
            "pair" | "pair-again" => {
                self.end_pairing(ctx);
                self.start_pairing(ctx);
                Reply::Done
            }
            "pair-close" => {
                self.end_pairing(ctx);
                Reply::Done
            }
            "pair-add" => {
                let Some(Ok(p)) = &self.pairing else { return Reply::Done };
                let got = read(ctx, "remote_pair_answer", json!({ "pairingId": p.pairing_id, "add": true, "scope": "full" }));
                if got.is_ok() {
                    self.pairing = None;
                }
                self.take(got)
            }
            id if id.starts_with("device:") => self.remove(id, ctx),
            _ => Reply::Done,
        }
    }

    fn key_on(&mut self, id: Option<&str>, k: ratatui::crossterm::event::KeyEvent, ctx: &Ctx) -> Reply {
        match id {
            Some(id) if id.starts_with("device:") && crate::keys::is(&k, 'x') => self.remove(id, ctx),
            _ => Reply::Ignored,
        }
    }

    fn hint(&self, id: Option<&str>) -> String {
        match id {
            Some("on" | "awake") => "Enter switch".into(),
            Some("pair") => "Enter show a code to pair a device".into(),
            Some("pair-again") => "Enter show a new code".into(),
            Some("pair-add") => "Enter add the device".into(),
            Some("pair-close") => "Enter end the pairing".into(),
            Some(id) if id.starts_with("device:") => "x remove this device (asks first)".into(),
            _ => String::new(),
        }
    }
}

impl Remote {
    /// Remove…: the window's question, then `remote_remove_device`.
    fn remove(&mut self, id: &str, _ctx: &Ctx) -> Reply {
        let Some(d) = id.strip_prefix("device:").and_then(|d| self.status().and_then(|s| s.devices.iter().find(|x| x.id == d)).cloned()) else {
            return Reply::Done;
        };
        let question = format!(
            "Remove {}? It is disconnected and signed out of Hersir Cloud at once, and can no longer use {HOST}.",
            d.name
        );
        confirm(question, "Enter removes it · Esc keeps it", move |ctx| {
            ctx.source.call("remote_remove_device", json!({ "id": d.id })).map_err(|e| e.0)?;
            Ok(Reply::Wrote(&["remote"]))
        })
    }
}

/// A QR code for Add a device's pairing link, as the window draws it (`src/lib/qr.ts`, ported line for line): byte mode,
/// error correction level M, versions 1 to 15, the mask with the lowest penalty. Its modules, true for dark, row by row.
mod qr {
    const ECC_PER_BLOCK: [i32; 16] = [-1, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24];
    const BLOCKS: [i32; 16] = [-1, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10];
    const MAX_VERSION: usize = 15;
    const FORMAT_M: u32 = 0;

    fn raw_modules(ver: usize) -> usize {
        let v = ver as i64;
        let mut n = (16 * v + 128) * v + 64;
        if v >= 2 {
            let align = v / 7 + 2;
            n -= (25 * align - 10) * align - 55;
            if v >= 7 {
                n -= 36;
            }
        }
        n as usize
    }

    fn data_codewords(ver: usize) -> usize {
        raw_modules(ver) / 8 - (ECC_PER_BLOCK[ver] * BLOCKS[ver]) as usize
    }

    fn gf_mul(x: u32, y: u32) -> u32 {
        let mut z: u32 = 0;
        for i in (0..8).rev() {
            z = (z << 1) ^ ((z >> 7) * 0x11d);
            z ^= ((y >> i) & 1) * x;
        }
        z & 0xff
    }

    fn rs_divisor(degree: usize) -> Vec<u32> {
        let mut r = vec![0u32; degree];
        r[degree - 1] = 1;
        let mut root = 1u32;
        for _ in 0..degree {
            for j in 0..r.len() {
                r[j] = gf_mul(r[j], root);
                if j + 1 < r.len() {
                    r[j] ^= r[j + 1];
                }
            }
            root = gf_mul(root, 0x02);
        }
        r
    }

    fn rs_remainder(data: &[u32], divisor: &[u32]) -> Vec<u32> {
        let mut r = vec![0u32; divisor.len()];
        for &b in data {
            let factor = b ^ r.remove(0);
            r.push(0);
            for (i, &coef) in divisor.iter().enumerate() {
                r[i] ^= gf_mul(coef, factor);
            }
        }
        r
    }

    fn bit(x: u32, i: u32) -> bool {
        (x >> i) & 1 != 0
    }

    pub fn modules(text: &str) -> Option<Vec<Vec<bool>>> {
        let bytes = text.as_bytes();
        let ver = (1..=MAX_VERSION).find(|&v| {
            let count_bits = if v < 10 { 8 } else { 16 };
            4 + count_bits + bytes.len() * 8 <= data_codewords(v) * 8
        })?;

        let mut bits: Vec<u32> = Vec::new();
        let put = |bits: &mut Vec<u32>, val: u32, len: usize| {
            for i in (0..len).rev() {
                bits.push((val >> i) & 1);
            }
        };
        put(&mut bits, 0x4, 4);
        put(&mut bits, bytes.len() as u32, if ver < 10 { 8 } else { 16 });
        for &b in bytes {
            put(&mut bits, b as u32, 8);
        }
        let cap = data_codewords(ver) * 8;
        let term = 4.min(cap - bits.len());
        put(&mut bits, 0, term);
        let fill = (8 - bits.len() % 8) % 8;
        put(&mut bits, 0, fill);
        let mut pad = 0xecu32;
        while bits.len() < cap {
            put(&mut bits, pad, 8);
            pad ^= 0xec ^ 0x11;
        }
        let data: Vec<u32> = bits.chunks(8).map(|c| c.iter().fold(0, |a, b| (a << 1) | b)).collect();

        let num_blocks = BLOCKS[ver] as usize;
        let ecc_len = ECC_PER_BLOCK[ver] as usize;
        let raw = raw_modules(ver) / 8;
        let short = num_blocks - raw % num_blocks;
        let short_len = raw / num_blocks;
        let div = rs_divisor(ecc_len);
        let mut blocks: Vec<Vec<u32>> = Vec::new();
        let mut k = 0;
        for i in 0..num_blocks {
            let len = short_len - ecc_len + if i < short { 0 } else { 1 };
            let mut dat = data[k..k + len].to_vec();
            k += len;
            let ecc = rs_remainder(&dat, &div);
            if i < short {
                dat.push(0);
            }
            dat.extend(ecc);
            blocks.push(dat);
        }
        let mut words = Vec::new();
        for i in 0..blocks[0].len() {
            for (j, b) in blocks.iter().enumerate() {
                if i != short_len - ecc_len || j >= short {
                    words.push(b[i]);
                }
            }
        }

        let size = ver * 4 + 17;
        let mut mods = vec![vec![false; size]; size];
        let mut fixed = vec![vec![false; size]; size];
        fn set(mods: &mut [Vec<bool>], fixed: &mut [Vec<bool>], x: usize, y: usize, dark: bool) {
            mods[y][x] = dark;
            fixed[y][x] = true;
        }
        for i in 0..size {
            set(&mut mods, &mut fixed, 6, i, i % 2 == 0);
            set(&mut mods, &mut fixed, i, 6, i % 2 == 0);
        }
        let finder = |mods: &mut [Vec<bool>], fixed: &mut [Vec<bool>], x: i64, y: i64| {
            for dy in -4i64..=4 {
                for dx in -4i64..=4 {
                    let d = dx.abs().max(dy.abs());
                    let (xx, yy) = (x + dx, y + dy);
                    if xx >= 0 && (xx as usize) < size && yy >= 0 && (yy as usize) < size {
                        set(mods, fixed, xx as usize, yy as usize, d != 2 && d != 4);
                    }
                }
            }
        };
        let s = size as i64;
        finder(&mut mods, &mut fixed, 3, 3);
        finder(&mut mods, &mut fixed, s - 4, 3);
        finder(&mut mods, &mut fixed, 3, s - 4);
        if ver > 1 {
            let n = ver / 7 + 2;
            let step = ((ver * 8 + n * 3 + 5) / (n * 4 - 4)) * 2;
            let mut pos = vec![6usize];
            let mut p = size - 7;
            while pos.len() < n {
                pos.insert(1, p);
                p -= step;
            }
            for i in 0..n {
                for j in 0..n {
                    if (i == 0 && j == 0) || (i == 0 && j == n - 1) || (i == n - 1 && j == 0) {
                        continue;
                    }
                    for dy in -2i64..=2 {
                        for dx in -2i64..=2 {
                            let (x, y) = ((pos[i] as i64 + dx) as usize, (pos[j] as i64 + dy) as usize);
                            set(&mut mods, &mut fixed, x, y, dx.abs().max(dy.abs()) != 1);
                        }
                    }
                }
            }
        }
        let format = |mods: &mut [Vec<bool>], fixed: &mut [Vec<bool>], mask: u32| {
            let d = (FORMAT_M << 3) | mask;
            let mut rem = d;
            for _ in 0..10 {
                rem = (rem << 1) ^ ((rem >> 9) * 0x537);
            }
            let b = ((d << 10) | rem) ^ 0x5412;
            for i in 0..=5 {
                set(mods, fixed, 8, i, bit(b, i as u32));
            }
            set(mods, fixed, 8, 7, bit(b, 6));
            set(mods, fixed, 8, 8, bit(b, 7));
            set(mods, fixed, 7, 8, bit(b, 8));
            for i in 9..15 {
                set(mods, fixed, 14 - i, 8, bit(b, i as u32));
            }
            for i in 0..8 {
                set(mods, fixed, size - 1 - i, 8, bit(b, i as u32));
            }
            for i in 8..15 {
                set(mods, fixed, 8, size - 15 + i, bit(b, i as u32));
            }
            set(mods, fixed, 8, size - 8, true);
        };
        format(&mut mods, &mut fixed, 0);
        if ver >= 7 {
            let mut rem = ver as u32;
            for _ in 0..12 {
                rem = (rem << 1) ^ ((rem >> 11) * 0x1f25);
            }
            let b = ((ver as u32) << 12) | rem;
            for i in 0..18 {
                let (a, c) = (size - 11 + i % 3, i / 3);
                set(&mut mods, &mut fixed, a, c, bit(b, i as u32));
                set(&mut mods, &mut fixed, c, a, bit(b, i as u32));
            }
        }

        let mut i = 0usize;
        let mut right = size as i64 - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            for vert in 0..size {
                for j in 0..2 {
                    let x = (right - j) as usize;
                    let up = ((right + 1) & 2) == 0;
                    let y = if up { size - 1 - vert } else { vert };
                    if !fixed[y][x] && i < words.len() * 8 {
                        mods[y][x] = bit(words[i >> 3], 7 - (i & 7) as u32);
                        i += 1;
                    }
                }
            }
            right -= 2;
        }

        // the window's mask formulas as they are written there (src/lib/qr.ts)
        #[allow(clippy::manual_is_multiple_of)]
        let masked = |m: u32, x: usize, y: usize| match m {
            0 => (x + y) % 2 == 0,
            1 => y % 2 == 0,
            2 => x % 3 == 0,
            3 => (x + y) % 3 == 0,
            4 => (x / 3 + y / 2) % 2 == 0,
            5 => (x * y) % 2 + (x * y) % 3 == 0,
            6 => ((x * y) % 2 + (x * y) % 3) % 2 == 0,
            _ => ((x + y) % 2 + (x * y) % 3) % 2 == 0,
        };
        let apply = |mods: &mut [Vec<bool>], fixed: &[Vec<bool>], m: u32| {
            for y in 0..size {
                for x in 0..size {
                    if !fixed[y][x] && masked(m, x, y) {
                        mods[y][x] = !mods[y][x];
                    }
                }
            }
        };
        let penalty = |mods: &[Vec<bool>]| -> i64 {
            let mut p = 0i64;
            let mut dark = 0i64;
            for a in 0..size {
                let (mut run_h, mut run_v) = (1, 1);
                for b in 1..size {
                    if mods[a][b] == mods[a][b - 1] {
                        run_h += 1;
                        if run_h == 5 {
                            p += 3;
                        } else if run_h > 5 {
                            p += 1;
                        }
                    } else {
                        run_h = 1;
                    }
                    if mods[b][a] == mods[b - 1][a] {
                        run_v += 1;
                        if run_v == 5 {
                            p += 3;
                        } else if run_v > 5 {
                            p += 1;
                        }
                    } else {
                        run_v = 1;
                    }
                }
            }
            for y in 0..size {
                for x in 0..size {
                    if mods[y][x] {
                        dark += 1;
                    }
                    if x < size - 1 && y < size - 1 && mods[y][x] == mods[y][x + 1] && mods[y][x] == mods[y + 1][x] && mods[y][x] == mods[y + 1][x + 1] {
                        p += 3;
                    }
                }
            }
            let total = (size * size) as i64;
            let share = ((dark * 20 - total * 10).abs() + total - 1) / total;
            p + (share - 1) * 10
        };
        let (mut best, mut best_score) = (0u32, i64::MAX);
        for m in 0..8 {
            apply(&mut mods, &fixed, m);
            format(&mut mods, &mut fixed, m);
            let s = penalty(&mods);
            if s < best_score {
                best = m;
                best_score = s;
            }
            apply(&mut mods, &fixed, m);
        }
        apply(&mut mods, &fixed, best);
        format(&mut mods, &mut fixed, best);
        Some(mods)
    }
}
