// HT-25 QA: the words of the chat's status bar and how it folds (lib/statusBar.ts), from fixtures of statusBar() as the
// states sheet shows them: "shop-web · C · Opus 5.5 · High · 10 min · 3 cards", "2 to review", "idle", "website · asks",
// "1 card on hold", "+5 idle", "4 projects · all idle". The chips on screen: components/chat/StatusBar.test.tsx.
// HT-36 QA: beside a project that runs or waits, idle ones always fold into "+N idle", also when there is room.
import { describe, expect, it } from "vitest";
import type { ProjectStatus } from "../types";
import { allIdle, busyCount, cardsText, chipTitle, cliLetter, compactCount, effortLabel, fit, isRunning, modelLabel, modelText, quietText, runningFor,
  STATE_NAME, unmeasured } from "./statusBar";

const NOW = 1_765_500_000_000;
const MIN = 60_000;
const chip = (name: string, state: ProjectStatus["state"], more: Partial<ProjectStatus> = {}): ProjectStatus => ({
  project: { id: name, name }, state, activeCards: 0, waiting: 0, ...more,
});
const shopWeb = chip("shop-web", "working", { cliKind: "claude_code", account: "Claude Code", model: "claude-opus-5-5", effort: "high",
  sinceMs: NOW - 10 * MIN, activeCards: 3 });
const hersir = chip("hersir", "working", { cliKind: "claude_code", account: "Claude 2", model: "claude-fable-5-2", effort: "high",
  sinceMs: NOW - 120 * MIN, activeCards: 1 });

describe("the words of a chip", () => {
  it("names a model as people say it", () => {
    expect(modelLabel("claude-opus-5-5")).toBe("Opus 5.5");
    expect(modelLabel("claude-fable-5-2")).toBe("Fable 5.2");
    expect(modelLabel("claude-sonnet-5-5")).toBe("Sonnet 5.5");
    expect(modelLabel("claude-haiku-5-5")).toBe("Haiku 5.5");
    expect(modelLabel("opus")).toBe("Opus");
    expect(modelLabel("claude-opus-4-1-20250805")).toBe("Opus 4.1");
    expect(modelLabel("claude-opus-5-5[1m]")).toBe("Opus 5.5");
    expect(modelLabel("gpt-5-codex"), "one Hersir doesn't know stays as it is").toBe("gpt-5-codex");
    for (const none of ["", "  ", null, undefined]) expect(modelLabel(none)).toBe("");
  });

  it("names an effort in a word", () => {
    expect([effortLabel("high"), effortLabel("xhigh"), effortLabel("max"), effortLabel("LOW"), effortLabel(""), effortLabel(null)])
      .toEqual(["High", "Extra high", "Max", "Low", "", ""]);
  });

  it("puts a letter in the CLI's badge: C for Claude Code", () => {
    expect(cliLetter("claude_code", "Claude 2")).toBe("C");
    expect(cliLetter("codex", "Codex")).toBe("X");
    expect(cliLetter("gemini", "Gemini")).toBe("G");
    expect(cliLetter("other", "aider")).toBe("A");
    expect(cliLetter("other", "")).toBe("?");
    expect(cliLetter(undefined, undefined)).toBe("?");
  });

  it("says how long it runs in minutes, then hours, then days", () => {
    expect(runningFor(NOW - 10 * MIN, NOW)).toBe("10 min");
    expect(runningFor(NOW - 5_000, NOW), "under a minute").toBe("1 min");
    expect(runningFor(NOW + 5_000, NOW), "a clock a little ahead").toBe("1 min");
    expect(runningFor(NOW - 59 * MIN, NOW)).toBe("59 min");
    expect(runningFor(NOW - 120 * MIN, NOW)).toBe("2 h");
    expect(runningFor(NOW - 3 * 24 * 60 * MIN, NOW)).toBe("3 d");
    expect([cardsText(1), cardsText(3)]).toEqual(["1 card", "3 cards"]);
  });

  it("reads 'Opus 5.5 · High', then quietly '10 min · 3 cards', while it runs", () => {
    expect(modelText(shopWeb)).toBe("Opus 5.5 · High");
    expect(quietText(shopWeb, NOW)).toBe("10 min · 3 cards");
    expect([modelText(hersir), quietText(hersir, NOW)]).toEqual(["Fable 5.2 · High", "2 h · 1 card"]);
    expect(modelText({ ...shopWeb, effort: undefined }), "the CLI's own effort").toBe("Opus 5.5");
    expect(modelText({ ...shopWeb, model: undefined })).toBe("High");
    expect(quietText({ ...shopWeb, sinceMs: undefined, activeCards: 1 }, NOW), "still starting").toBe("1 card");
    const testing = chip("docs", "testing", { sinceMs: NOW - 5 * MIN, activeCards: 1 });
    expect(quietText(testing, NOW)).toBe("5 min · 1 card");
    expect([isRunning(shopWeb), isRunning(testing), isRunning(chip("a", "asks")), isRunning(chip("i", "idle"))]).toEqual([true, true, false, false]);
  });

  it("reads '2 to review', 'asks', '1 card on hold' and 'idle' otherwise", () => {
    expect(quietText(chip("shop-api", "review", { waiting: 2 }), NOW)).toBe("2 to review");
    expect(quietText(chip("website", "asks", { waiting: 1 }), NOW)).toBe("asks");
    expect(quietText(chip("billing", "hold", { waiting: 1 }), NOW)).toBe("1 card on hold");
    expect(quietText(chip("billing", "hold", { waiting: 3 }), NOW)).toBe("on hold · 3 waiting");
    expect(quietText(chip("website", "idle"), NOW)).toBe("idle");
  });

  it("with the side panel open shows one number: its cards while it runs, else what waits, none for 0", () => {
    expect(compactCount(shopWeb)).toBe(3);
    expect(compactCount(chip("shop-api", "review", { waiting: 2 }))).toBe(2);
    expect(compactCount(chip("website", "asks", { waiting: 1, activeCards: 4 }))).toBe(1);
    expect(compactCount(chip("blog", "idle"))).toBeNull();
  });

  it("has its whole text in its title, with the key's name for a running state", () => {
    expect(chipTitle(shopWeb, NOW)).toBe("shop-web: working, Claude Code, Opus 5.5 · High, 10 min · 3 cards");
    expect(chipTitle(chip("docs", "testing", { account: "Claude Code", activeCards: 1 }), NOW)).toBe("docs: testing (QA Agent), Claude Code, 1 card");
    expect(chipTitle(chip("shop-api", "review", { waiting: 2 }), NOW)).toBe("shop-api: 2 to review");
    expect(STATE_NAME).toEqual({ asks: "asks you", hold: "on hold", working: "working", testing: "testing (QA Agent)", review: "in review", idle: "idle" });
  });

  it("says '4 projects · all idle' when nothing runs and nothing waits, and nothing with no projects", () => {
    const idle = ["shop-web", "shop-api", "hersir", "website"].map((n) => chip(n, "idle"));
    expect(allIdle(idle)).toBe("4 projects · all idle");
    expect(allIdle(idle.slice(0, 1))).toBe("1 project · all idle");
    expect(allIdle([]), "no projects: Add a project").toBeNull();
    expect(allIdle([...idle, chip("x", "review", { waiting: 1 })])).toBeNull();
  });
});

describe("what fits", () => {
  // the sheet's "Many projects: idle ones fold": four that do something, then five idle
  const many = [chip("website", "asks", { waiting: 1 }), shopWeb, hersir, chip("shop-api", "review", { waiting: 2 }),
    ...["blog", "docs", "shop-admin", "mail", "infra"].map((n) => chip(n, "idle"))];
  const full = [130, 300, 250, 150, 70, 70, 100, 70, 70];
  const small = [90, 100, 90, 100, 60, 60, 90, 60, 60];
  const FOLD = 70;
  const width = (f: ReturnType<typeof fit>) => f.shown.reduce((a, i) => a + (f.compact ? small : full)[i], 0) + (f.fold ? FOLD : 0);

  // HT-36: idle ones never get a chip of their own beside one that runs or waits, also when there is room for them
  it("with room for every chip shows the busy ones in full and still folds the idle ones into '+5 idle'", () => {
    expect(fit(many, full, small, FOLD, 2000, false)).toEqual({ shown: [0, 1, 2, 3], compact: false, fold: { n: 5, idle: true } });
    expect(fit(many, full, small, FOLD, 100_000, false), "whatever the room").toEqual({ shown: [0, 1, 2, 3], compact: false, fold: { n: 5, idle: true } });
  });

  it("folds the idle ones into '+5 idle', keeping the others in full while they fit beside it", () => {
    const f = fit(many, full, small, FOLD, 900, false);
    expect(f).toEqual({ shown: [0, 1, 2, 3], compact: false, fold: { n: 5, idle: true } });
    expect(width(f)).toBeLessThanOrEqual(900);
  });

  it("one working, one in review and three idle, at a 1600 px wide window: the two chips and '+3 idle'", () => {
    const list = [shopWeb, chip("shop-api", "review", { waiting: 2 }), ...["blog", "docs", "mail"].map((n) => chip(n, "idle"))];
    expect(fit(list, [300, 150, 70, 70, 70], [100, 100, 60, 60, 60], FOLD, 1220, false))
      .toEqual({ shown: [0, 1], compact: false, fold: { n: 3, idle: true } });
  });

  it("one idle beside one busy: the bar ends with '+1 idle', also in no room at all", () => {
    const list = [shopWeb, chip("blog", "idle")];
    expect(fit(list, [300, 70], [100, 60], FOLD, 2000, false)).toEqual({ shown: [0], compact: false, fold: { n: 1, idle: true } });
    expect(fit(list, [300, 70], [100, 60], FOLD, 200, false)).toEqual({ shown: [0], compact: true, fold: { n: 1, idle: true } });
    expect(fit(list, [300, 70], [100, 60], FOLD, 0, false)).toEqual({ shown: [0], compact: true, fold: { n: 1, idle: true } });
    expect(fit(list, [300, 70], [100, 60], FOLD, 2000, true)).toEqual({ shown: [0], compact: true, fold: { n: 1, idle: true } });
  });

  it("goes compact as soon as the busy ones in full don't fit beside '+5 idle'", () => {
    // the busy ones take 830 px in full, the fold chip 70
    expect(fit(many, full, small, FOLD, 899, false)).toEqual({ shown: [0, 1, 2, 3], compact: true, fold: { n: 5, idle: true } });
    const f = fit(many, full, small, FOLD, 600, false);
    expect(f).toEqual({ shown: [0, 1, 2, 3], compact: true, fold: { n: 5, idle: true } });
    expect(width(f)).toBeLessThanOrEqual(600);
  });

  it("then folds the last of those that do something into '+N more', which counts the idle ones too, the one that asks staying first", () => {
    // compact, the busy ones take 380 px and the fold chip 70
    expect(fit(many, full, small, FOLD, 450, false)).toEqual({ shown: [0, 1, 2, 3], compact: true, fold: { n: 5, idle: true } });
    expect(fit(many, full, small, FOLD, 449, false), "shop-api and the five idle ones").toEqual({ shown: [0, 1, 2], compact: true, fold: { n: 6, idle: false } });
    const f = fit(many, full, small, FOLD, 300, false);
    expect(f).toEqual({ shown: [0, 1], compact: true, fold: { n: 7, idle: false } });
    expect(width(f)).toBeLessThanOrEqual(300);
    expect(fit(many, full, small, FOLD, 50, false), "no room at all: the first chip and the rest folded")
      .toEqual({ shown: [0], compact: true, fold: { n: 8, idle: false } });
  });

  it("with the side panel open is compact whatever the room, the idle ones in '+5 idle'", () => {
    expect(fit(many, full, small, FOLD, 5000, true)).toEqual({ shown: [0, 1, 2, 3], compact: true, fold: { n: 5, idle: true } });
    const f = fit(many, full, small, FOLD, 500, true);
    expect(f).toEqual({ shown: [0, 1, 2, 3], compact: true, fold: { n: 5, idle: true } });
    expect(width(f)).toBeLessThanOrEqual(500);
    expect(fit(many, full, small, FOLD, 300, true)).toEqual({ shown: [0, 1], compact: true, fold: { n: 7, idle: false } });
  });

  it("never shows more than fits, nor an idle chip, for any room from 0 to 1400 px", () => {
    for (let room = 0; room <= 1400; room += 10) {
      for (const side of [false, true]) {
        const f = fit(many, full, small, FOLD, room, side);
        // the last resort shows the first chip whatever the room; the bar cuts it (overflow: hidden)
        if (f.shown.length > 1 || f.fold === null) expect(width(f), `${room} px, side ${side}`).toBeLessThanOrEqual(room);
        const order = [...f.shown, ...(f.fold ? many.slice(f.shown.length).map((_, i) => f.shown.length + i) : [])];
        expect(order, "the bar's order, nothing left out or shown twice").toEqual(many.map((_, i) => i));
        expect(f.shown.filter((i) => many[i].state === "idle"), `${room} px, side ${side}: no idle chip`).toEqual([]);
        expect(f.fold, "the idle ones are always folded").not.toBeNull();
        if (side) expect(f.compact).toBe(true);
      }
    }
  });

  it("for lists of 1 to 6 busy and 0 to 5 idle ones: no idle chip, the fold says idle only for idle ones, and as much shows as fits", () => {
    const states: ProjectStatus["state"][] = ["asks", "hold", "working", "testing", "review", "review"];
    for (let busy = 1; busy <= 6; busy++) {
      for (let idle = 0; idle <= 5; idle++) {
        const list = [...states.slice(0, busy).map((s, i) => chip(`b${i}`, s, { waiting: 1 })), ...Array.from({ length: idle }, (_, i) => chip(`i${i}`, "idle"))];
        const fullW = list.map((_, i) => 120 + 37 * ((i * 5) % 7));
        const smallW = list.map((_, i) => 50 + 11 * ((i * 3) % 5));
        const sum = (ws: number[], n: number) => ws.slice(0, n).reduce((a, b) => a + b, 0);
        for (let room = 0; room <= 1500; room += 25) {
          for (const side of [false, true]) {
            const at = `${busy} busy, ${idle} idle, ${room} px, side ${side}`;
            const f = fit(list, fullW, smallW, FOLD, room, side);
            const k = f.shown.length;
            expect(f.shown, at).toEqual(list.map((_, i) => i).slice(0, k));
            expect(k, `${at}: never an idle chip`).toBeLessThanOrEqual(busy);
            expect(k, `${at}: at least the first`).toBeGreaterThanOrEqual(1);
            if (side) expect(f.compact, at).toBe(true);
            if (k === list.length) { expect(f.fold, at).toBeNull(); continue; }
            expect(f.fold, at).toEqual({ n: list.length - k, idle: k === busy });
            const ws = f.compact ? smallW : fullW;
            if (k > 1) expect(sum(ws, k) + FOLD, `${at}: fits`).toBeLessThanOrEqual(room);
            if (!f.compact) expect(k, `${at}: in full only with every busy one`).toBe(busy);
            // as much as fits: in full when that fits, else one more compact chip wouldn't
            if (f.compact && !side && k === busy) expect(sum(fullW, busy) + (idle ? FOLD : 0), at).toBeGreaterThan(room);
            if (k < busy) expect(sum(smallW, k + 1) + (k + 1 === busy && idle === 0 ? 0 : FOLD), `${at}: one more doesn't fit`).toBeGreaterThan(room);
          }
        }
      }
    }
  });

  it("with only idle ones left to fold, says idle; with none idle, more", () => {
    const busy = [shopWeb, hersir, chip("shop-api", "review", { waiting: 2 })];
    expect(fit(busy, [300, 250, 150], [100, 90, 100], FOLD, 2000, false), "in full, no fold chip").toEqual({ shown: [0, 1, 2], compact: false, fold: null });
    expect(fit(busy, [300, 250, 150], [100, 90, 100], FOLD, 400, false), "compact, they all fit")
      .toEqual({ shown: [0, 1, 2], compact: true, fold: null });
    expect(fit(busy, [300, 250, 150], [100, 90, 100], FOLD, 250, false)).toEqual({ shown: [0], compact: true, fold: { n: 2, idle: false } });
    expect(fit([], [], [], FOLD, 900, false)).toEqual({ shown: [], compact: false, fold: null });
  });
});

// HT-36: before the bar has measured itself (the first draw, a new list), it shows the busy chips and "+N idle", so no idle
// chip flashes up beside a busy one.
describe("before it measures", () => {
  const many = [chip("website", "asks", { waiting: 1 }), shopWeb, chip("shop-api", "review", { waiting: 2 }), chip("blog", "idle"), chip("docs", "idle")];

  it("counts the busy ones at the start of the list", () => {
    expect(busyCount(many)).toBe(3);
    expect(busyCount([shopWeb, hersir])).toBe(2);
    expect(busyCount([chip("blog", "idle")])).toBe(0);
    expect(busyCount([])).toBe(0);
  });

  it("shows every busy chip and the idle ones in '+N idle'", () => {
    expect(unmeasured(many, false)).toEqual({ shown: [0, 1, 2], compact: false, fold: { n: 2, idle: true } });
    expect(unmeasured(many, true), "the side panel open").toEqual({ shown: [0, 1, 2], compact: true, fold: { n: 2, idle: true } });
    expect(unmeasured([shopWeb, hersir], false), "none idle: no fold chip").toEqual({ shown: [0, 1], compact: false, fold: null });
    expect(unmeasured([shopWeb, chip("blog", "idle")], false)).toEqual({ shown: [0], compact: false, fold: { n: 1, idle: true } });
  });
});
