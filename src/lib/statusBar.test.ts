// HT-25 QA: the words of the chat's status bar and how it folds (lib/statusBar.ts), from fixtures of statusBar() as the
// states sheet shows them: "shop-web · C · Opus 5.5 · High · 10 min · 3 cards", "2 to review", "idle", "website · asks",
// "1 card on hold", "+5 idle", "4 projects · all idle". The chips on screen: components/chat/StatusBar.test.tsx.
import { describe, expect, it } from "vitest";
import type { ProjectStatus } from "../types";
import { allIdle, cardsText, chipTitle, cliLetter, compactCount, effortLabel, fit, isRunning, modelLabel, modelText, quietText, runningFor,
  STATE_NAME } from "./statusBar";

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

  it("shows every chip in full when they fit", () => {
    expect(fit(many, full, small, FOLD, 2000, false)).toEqual({ shown: [0, 1, 2, 3, 4, 5, 6, 7, 8], compact: false, fold: null });
  });

  it("folds the idle ones into '+5 idle' first, keeping the others in full", () => {
    const f = fit(many, full, small, FOLD, 900, false);
    expect(f).toEqual({ shown: [0, 1, 2, 3], compact: false, fold: { n: 5, idle: true } });
    expect(width(f)).toBeLessThanOrEqual(900);
  });

  it("folds as few idle ones as it must", () => {
    expect(fit(many, full, small, FOLD, 830 + 70 + 70 + FOLD, false)).toEqual({ shown: [0, 1, 2, 3, 4, 5], compact: false, fold: { n: 3, idle: true } });
  });

  it("then goes compact, the idle ones folded again", () => {
    const f = fit(many, full, small, FOLD, 600, false);
    expect(f.compact).toBe(true);
    expect(f.fold?.idle).toBe(true);
    expect(f.shown.slice(0, 4)).toEqual([0, 1, 2, 3]);
    expect(width(f)).toBeLessThanOrEqual(600);
  });

  it("then folds the last of those that do something into '+N more', the one that asks staying first", () => {
    const f = fit(many, full, small, FOLD, 300, false);
    expect(f).toEqual({ shown: [0, 1], compact: true, fold: { n: 7, idle: false } });
    expect(width(f)).toBeLessThanOrEqual(300);
    expect(fit(many, full, small, FOLD, 50, false), "no room at all: the first chip and the rest folded")
      .toEqual({ shown: [0], compact: true, fold: { n: 8, idle: false } });
  });

  it("with the side panel open is compact whatever the room", () => {
    expect(fit(many, full, small, FOLD, 5000, true)).toEqual({ shown: [0, 1, 2, 3, 4, 5, 6, 7, 8], compact: true, fold: null });
    const f = fit(many, full, small, FOLD, 500, true);
    expect([f.compact, f.fold?.idle]).toEqual([true, true]);
    expect(width(f)).toBeLessThanOrEqual(500);
  });

  it("never shows more than fits, for any room from 0 to 1400 px", () => {
    for (let room = 0; room <= 1400; room += 10) {
      for (const side of [false, true]) {
        const f = fit(many, full, small, FOLD, room, side);
        // the last resort shows the first chip whatever the room; the bar cuts it (overflow: hidden)
        if (f.shown.length > 1 || f.fold === null) expect(width(f), `${room} px, side ${side}`).toBeLessThanOrEqual(room);
        const order = [...f.shown, ...(f.fold ? many.slice(f.shown.length).map((_, i) => f.shown.length + i) : [])];
        expect(order, "the bar's order, nothing left out or shown twice").toEqual(many.map((_, i) => i));
      }
    }
  });

  it("with only idle ones left to fold, says idle; with none idle, more", () => {
    const busy = [shopWeb, hersir, chip("shop-api", "review", { waiting: 2 })];
    expect(fit(busy, [300, 250, 150], [100, 90, 100], FOLD, 400, false), "compact, they all fit")
      .toEqual({ shown: [0, 1, 2], compact: true, fold: null });
    expect(fit(busy, [300, 250, 150], [100, 90, 100], FOLD, 250, false)).toEqual({ shown: [0], compact: true, fold: { n: 2, idle: false } });
    expect(fit([], [], [], FOLD, 900, false)).toEqual({ shown: [], compact: false, fold: null });
  });
});
