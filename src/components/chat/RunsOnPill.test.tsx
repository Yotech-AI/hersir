// HT-65 QA: the pill in the chat text box's bottom row (RunsOnPill) and its popover, as the card gives them. The pill: the
// CLI's letter, then the model and effort in words ("C Opus 5.5 · High") and a caret; its title "What the Chief answers on. A
// change applies from the next message"; "mixed" when `value` is null; `who` before the line (HT-59's "Coordinators"). The
// popover: a rail with one button per coding CLI (its letter, its name in the title; one that can't run the chat disabled,
// its title says why), "Search models…" and the picked CLI's models (the current one ticked, the first four, then Show more),
// and "Reasoning" with the model's name and the efforts it takes (the current one ticked). A pick of a model or an effort
// saves at once (onPick); an effort's pick closes it, and so does Esc; Enter in the search picks the first model found.
// There is no DOM in these tests: the pill is rendered to HTML on the server with its state handed in (in the order of its
// useState calls: open, picked, then the popover's rail, query, folded, error), and its handlers are reached by calling the
// components as functions with plain stand-ins for React's hooks. The model list is Claude Code's (mocked useModels).
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { DependencyList, EffectCallback } from "react";
import type { ChatCli, ModelOption, RunsOn } from "../../types";
import { CAN_NOTHING } from "../../lib/clis";

// useState: the next of `fake.states` when there is one, else its initial value. Called as a function (`fake.on`): its
// setter writes down what it was given in `fake.sets`, effects don't run, refs are plain objects.
const fake = vi.hoisted(() => ({ on: false, n: 0, states: [] as unknown[], sets: [] as { i: number; v: unknown }[] }));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = fake.states.length ? fake.states.shift() : typeof init === "function" ? (init as () => unknown)() : init;
    if (!fake.on) return R.useState(v);
    const i = fake.n++;
    return [v, (x: unknown) => { fake.sets.push({ i, v: x }); }];
  }) as typeof R.useState;
  const useEffect = ((e: EffectCallback, d?: DependencyList) => (fake.on ? undefined : R.useEffect(e, d))) as typeof R.useEffect;
  const useRef = ((init: unknown) => (fake.on ? { current: init } : R.useRef(init))) as typeof R.useRef;
  const hooks = { useState, useEffect, useRef };
  return { ...R, ...hooks, default: { ...R, ...hooks } };
});
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
const listed = vi.hoisted(() => ({ models: null as unknown }));
vi.mock("../../lib/modelList", () => ({ useModels: (_cli: string, claude: boolean) => (claude ? listed.models : null) }));

const { RunsOnPill } = await import("./RunsOnPill");

const E = ["low", "medium", "high", "xhigh", "max"];
/** Claude Code's list (claude_models), as the fixtures have it, with two more so Show more has something to show. */
const MODELS: ModelOption[] = [
  { value: "default", resolvedModel: "claude-opus-5-5", displayName: "Default (recommended)", description: "Use the default model (currently Opus 5.5)", supportsEffort: true, effortLevels: E },
  { value: "opus", resolvedModel: "claude-opus-5-5", displayName: "Opus", description: "Opus 5.5 · Best for everyday, complex tasks", supportsEffort: true, effortLevels: E },
  { value: "sonnet", resolvedModel: "claude-sonnet-5-5", displayName: "Sonnet", description: "Sonnet 5.5 · Efficient for routine tasks", supportsEffort: true, effortLevels: E },
  { value: "haiku", resolvedModel: "claude-haiku-4-5-20251001", displayName: "Haiku", description: "Haiku 4.5 · Fastest for quick answers", supportsEffort: false, effortLevels: [] },
  { value: "fable", resolvedModel: "claude-fable-5-2", displayName: "Fable", description: "Fable 5.2 · Best at long work", supportsEffort: true, effortLevels: ["low", "high"] },
  { value: "opus[1m]", resolvedModel: "claude-opus-5-5[1m]", displayName: "Opus (1M context)", description: "Opus 5.5 with a 1M context window", supportsEffort: true, effortLevels: E },
];
listed.models = MODELS;
const NO_CHAT = "the chat runs on Claude Code only";
const CLIS: ChatCli[] = [
  { id: "claude_code", name: "Claude Code", kind: "claude_code", can: CAN_NOTHING },
  { id: "cc2", name: "Claude Work", kind: "claude_code", can: CAN_NOTHING },
  { id: "codex", name: "Codex", kind: "codex", problem: NO_CHAT, can: CAN_NOTHING },
  { id: "aider", name: "Aider", kind: "other", problem: NO_CHAT, can: CAN_NOTHING },
];
const OPUS_HIGH: RunsOn = { cli: "claude_code", model: "opus", effort: "high" };
const TITLE = "What the Chief answers on. A change applies from the next message";

type Props = { who: string; value: RunsOn | null; clis: ChatCli[]; onPick: (r: RunsOn) => Promise<void>; counts?: { line: RunsOn; n: number }[] };
const props = (over: Partial<Props> = {}): Props => ({ who: "", value: OPUS_HIGH, clis: CLIS, onPick: () => Promise.resolve(), ...over });

/** The pill as HTML, its state (open, picked, rail, query, folded, error) from `states` as far as it goes. */
function html(over: Partial<Props> = {}, states: unknown[] = []): string {
  fake.states = [...states];
  try { return renderToStaticMarkup(<RunsOnPill {...props(over)} />); } finally { fake.states = []; }
}
/** The pill open, with the popover's rail, query and folded state when given. */
const opened = (over: Partial<Props> = {}, pop: unknown[] = []) => html(over, [true, null, ...pop]);
const text = (h: string) => h.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();
/** The part of `h` in the element with class `cls` (to the next element of the popover's three). */
function part(h: string, cls: "rop-rail" | "rop-models" | "rop-effort"): string {
  const start = h.indexOf(`class="${cls}"`);
  expect(start, cls).toBeGreaterThan(-1);
  const next = ["rop-rail", "rop-models", "rop-effort", "rop-error"].map((c) => h.indexOf(`class="${c}"`, start + 1)).filter((i) => i > start);
  return h.slice(start, next.length ? Math.min(...next) : undefined);
}
/** The rows (buttons) of a list as [name, ticked]. */
const rows = (h: string) => [...h.matchAll(/<button type="button" data-nav-item="[^"]*" class="rop-opt[^"]*"(?: aria-pressed="(true|false)")?[^>]*>(.*?)<\/button>/g)]
  .map((m) => [text(m[2] ?? ""), m[1] === "true" && (m[2] ?? "").includes("lucide-check")] as const);

// ---- called as functions, to reach the handlers ----
type El = { type: unknown; props: Record<string, unknown> };
const isEl = (x: unknown): x is El => !!x && typeof x === "object" && "type" in x && "props" in x;
function elements(node: unknown, out: El[] = []): El[] {
  if (Array.isArray(node)) node.forEach((n) => elements(n, out));
  else if (isEl(node)) { out.push(node); Object.values(node.props).forEach((v) => elements(v, out)); }
  return out;
}
/** The open popover's elements, for `over`, with the popover's state from `pop` (rail, query, folded, error); and what the
 *  setters were given. The pill's setters are 0 (open) and 1 (picked); the popover's 2 (rail) to 5 (error). */
function popover(over: Partial<Props> = {}, pop: unknown[] = []) {
  fake.on = true;
  fake.n = 0;
  fake.sets = [];
  fake.states = [true, null, ...pop];
  try {
    const pill = elements(RunsOnPill(props(over)));
    const popEl = pill.find((e) => "onClose" in e.props)!;
    expect(popEl, "the popover, open").toBeDefined();
    return { els: elements((popEl.type as (p: unknown) => unknown)(popEl.props)), sets: fake.sets };
  } finally { fake.on = false; fake.states = []; }
}
const label = (e: El): string => {
  const kids = (x: unknown): string => (typeof x === "string" ? x : Array.isArray(x) ? x.map(kids).join("") : isEl(x) ? kids(x.props.children) : "");
  return kids(e.props.children);
};
const button = (els: El[], name: string) => {
  const b = els.find((e) => e.type === "button" && (label(e) === name || e.props.title === name));
  expect(b, `a button ${name}`).toBeDefined();
  return b!;
};
const settle = () => new Promise((r) => setTimeout(r, 0));

describe("the pill (HT-65)", () => {
  it("shows the CLI's letter, then the model and effort in words and a caret: C Opus 5.5 · High", () => {
    const h = html();
    expect(text(h)).toBe("C Opus 5.5 · High");
    expect(h).toContain('<span class="sb-cli" aria-hidden="true">C</span><span class="runs-on-pill-text">Opus 5.5 · High</span>');
    expect(h).toContain("lucide-chevron-down");
    expect(h).toContain(`title="${TITLE}"`);
    expect(h).toContain('aria-haspopup="dialog" aria-expanded="false"');
    expect(h).not.toContain("runs-on-pop");
  });

  it("names a model by what it stands for today: the full id, the CLI's own default, and Extra high", () => {
    expect(text(html({ value: { cli: "claude_code", model: "claude-sonnet-5-5", effort: "medium" } }))).toBe("C Sonnet 5.5 · Medium");
    expect(text(html({ value: { cli: "claude_code", model: "opus", effort: "xhigh" } }))).toBe("C Opus 5.5 · Extra high");
    // no model: Claude Code's default, which is Opus 5.5 today; no effort: only the model
    expect(text(html({ value: { cli: "claude_code", model: null, effort: null } }))).toBe("C Opus 5.5");
    expect(text(html({ value: { cli: "cc2", model: "haiku", effort: null } }))).toBe("C Haiku 4.5");
    expect(html({ value: { cli: "cc2", model: "haiku", effort: null } })).toContain('aria-label="Claude Work, Haiku 4.5"');
  });

  it("says mixed, without a letter, when the ones it sets differ; who goes before the line (HT-59's Coordinators)", () => {
    const mixed = html({ value: null, who: "Coordinators" });
    expect(text(mixed)).toBe("Coordinators · mixed");
    expect(mixed).not.toContain('class="sb-cli"');
    expect(mixed).toContain('title="What Coordinators answer on. A change applies from the next message"');
    // HT-59: "Coordinators · C Opus 5.5 · Max": who first, then the CLI's letter and the line
    expect(text(html({ who: "Coordinators" }))).toBe("Coordinators · C Opus 5.5 · High");
    expect(html({ who: "Coordinators" })).toContain('<span class="runs-on-pill-who">Coordinators ·</span><span class="sb-cli" aria-hidden="true">C</span><span class="runs-on-pill-text">Opus 5.5 · High</span>');
  });

  it("keeps a pick shown until the chat reads the new line back", () => {
    expect(text(html({}, [false, { cli: "claude_code", model: "sonnet", effort: "medium" }]))).toBe("C Sonnet 5.5 · Medium");
  });

  it("a click opens and closes the popover", () => {
    fake.on = true; fake.n = 0; fake.sets = []; fake.states = [];
    try {
      const btn = elements(RunsOnPill(props())).find((e) => e.type === "button" && e.props.title === TITLE)!;
      (btn.props.onClick as () => void)();
    } finally { fake.on = false; }
    const toggle = fake.sets.find((s) => s.i === 0)!.v as (o: boolean) => boolean;
    expect(toggle(false)).toBe(true);
    expect(toggle(true)).toBe(false);
  });
});

describe("the popover (HT-65)", () => {
  it("opens upward over the chat, as a dialog, with the rail, the models and Reasoning", () => {
    const h = opened();
    expect(h).toContain('aria-expanded="true"');
    expect(h).toMatch(/<div class="pop up right runs-on-pop" role="dialog" aria-label="Model and effort">/);
    const order = ["rop-rail", "rop-models", "rop-effort"].map((c) => h.indexOf(`class="${c}"`));
    expect(order.every((i) => i > -1)).toBe(true);
    expect([...order].sort((a, b) => a - b)).toEqual(order);
  });

  it("has one button per coding CLI on the rail, with its letter and its name in the title; Codex and an Other CLI disabled with why", () => {
    const rail = part(opened(), "rop-rail");
    const buttons = [...rail.matchAll(/<button ([^>]*)>(.*?)<\/button>/g)].map((m) => ({ attrs: m[1] ?? "", letter: text(m[2] ?? "") }));
    expect(buttons.map((b) => b.letter)).toEqual(["C", "C", "X", "A"]);
    expect(buttons.map((b) => /title="([^"]*)"/.exec(b.attrs)?.[1])).toEqual(["Claude Code", "Claude Work", `Codex: ${NO_CHAT}`, `Aider: ${NO_CHAT}`]);
    // HT-106: greyed (class off, aria-disabled), not disabled: a click says why in place of its models
    expect(buttons.map((b) => b.attrs.includes('aria-disabled="true"'))).toEqual([false, false, true, true]);
    expect(buttons.map((b) => / off"/.test(b.attrs))).toEqual([false, false, true, true]);
    expect(buttons.some((b) => b.attrs.includes('disabled=""'))).toBe(false);
    // the line's own CLI is the one picked on the rail
    expect(buttons.map((b) => b.attrs.includes('aria-pressed="true"'))).toEqual([true, false, false, false]);
  });

  it("lists the models with Search models…, the current one ticked: the first four, then Show more", () => {
    const models = part(opened(), "rop-models");
    expect(models).toContain('placeholder="Search models…"');
    expect(rows(models)).toEqual([["Default (recommended)", false], ["Opus 5.5", true], ["Sonnet 5.5", false], ["Haiku 4.5", false], ["Show more", false]]);
  });

  it("Show more shows them all; a current model further down shows them all at once", () => {
    const all = [["Default (recommended)", false], ["Opus 5.5", false], ["Sonnet 5.5", false], ["Haiku 4.5", false], ["Fable 5.2", false], ["Opus 5.5", false]];
    expect(rows(part(opened({}, ["claude_code", "", false]), "rop-models")).map((r) => r[0])).toEqual(all.map((r) => r[0]));
    const far = rows(part(opened({ value: { cli: "claude_code", model: "fable", effort: "high" } }), "rop-models"));
    expect(far).toEqual(all.map(([n], i) => [n, i === 4]));
    const { els, sets } = popover();
    (button(els, "Show more").props.onClick as () => void)();
    expect(sets).toEqual([{ i: 4, v: false }]);
  });

  it("filters the models as you type: 'son' gives Sonnet 5.5, a word that matches none says so", () => {
    expect(rows(part(opened({}, ["claude_code", "son"]), "rop-models"))).toEqual([["Sonnet 5.5", false]]);
    expect(rows(part(opened({}, ["claude_code", "4.5"]), "rop-models"))).toEqual([["Haiku 4.5", false]]);
    expect(text(part(opened({}, ["claude_code", "gpt"]), "rop-models"))).toContain("No model matches.");
  });

  it("shows Reasoning with the model's name, and the efforts it takes, the current one ticked", () => {
    const effort = part(opened(), "rop-effort");
    expect(effort).toContain('<span class="rop-title">Reasoning</span><span class="rop-model">Opus 5.5</span>');
    expect(rows(effort)).toEqual([["Claude Code's default", false], ["Low", false], ["Medium", false], ["High", true], ["Extra high", false], ["Max", false]]);
    // a model with fewer: only those; one with none says so
    expect(rows(part(opened({ value: { cli: "claude_code", model: "fable", effort: null } }), "rop-effort")))
      .toEqual([["Claude Code's default", true], ["Low", false], ["High", false]]);
    expect(text(part(opened({ value: { cli: "claude_code", model: "haiku", effort: null } }), "rop-effort"))).toContain("This model takes no effort level.");
  });

  it("ticks nothing on another account until one is picked there; its models are listed", () => {
    const h = opened({}, ["cc2"]);
    expect(rows(part(h, "rop-models")).some(([, on]) => on)).toBe(false);
    expect(rows(part(h, "rop-effort")).some(([, on]) => on)).toBe(false);
    expect(part(h, "rop-rail")).toMatch(/aria-pressed="true" [^>]*title="Claude Work"|title="Claude Work"[^>]*aria-pressed="true"/);
  });

  it("a model's pick saves at once and keeps the effort when the model takes it; Sonnet 5.5 then Medium", async () => {
    const onPick = vi.fn((_: RunsOn) => Promise.resolve());
    let p = popover({ onPick });
    (button(p.els, "Sonnet 5.5").props.onClick as () => void)();
    await settle();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "claude_code", model: "sonnet", effort: "high" });
    // the pill shows the pick at once, and stays open after a model's pick
    expect(p.sets).toContainEqual({ i: 1, v: { cli: "claude_code", model: "sonnet", effort: "high" } });
    expect(p.sets.some((s) => s.i === 0)).toBe(false);
    // then Medium, on Sonnet: saved, and the popover closes
    p = popover({ onPick, value: { cli: "claude_code", model: "sonnet", effort: "high" } });
    (button(p.els, "Medium").props.onClick as () => void)();
    await settle();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "claude_code", model: "sonnet", effort: "medium" });
    expect(p.sets).toContainEqual({ i: 0, v: false });
    // a model that takes no effort drops it; the CLI's own default is no model
    p = popover({ onPick });
    (button(p.els, "Haiku 4.5").props.onClick as () => void)();
    (button(p.els, "Default (recommended)").props.onClick as () => void)();
    (button(p.els, "Claude Code's default").props.onClick as () => void)();
    await settle();
    expect(onPick.mock.calls.slice(-3).map((c) => c[0])).toEqual([
      { cli: "claude_code", model: "haiku", effort: null },
      { cli: "claude_code", model: null, effort: "high" },
      { cli: "claude_code", model: "opus", effort: null },
    ]);
  });

  it("a pick on another account's rail saves that account with the model", async () => {
    const onPick = vi.fn((_: RunsOn) => Promise.resolve());
    const p = popover({ onPick }, ["cc2"]);
    (button(p.els, "Sonnet 5.5").props.onClick as () => void)();
    await settle();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "cc2", model: "sonnet", effort: "high" });
    // a click on the rail picks the CLI and starts its list afresh
    const q = popover({ onPick });
    (button(q.els, "Claude Work").props.onClick as () => void)();
    // HT-106: and the model's text box takes that CLI's saved model (none here)
    expect(q.sets).toEqual([{ i: 2, v: "cc2" }, { i: 3, v: "" }, { i: 4, v: null }, { i: 6, v: "" }]);
  });

  it("shows a refusal under it, and the pill goes back to the line it had", async () => {
    const onPick = vi.fn((_: RunsOn) => Promise.reject("The Chief: the chat runs on Claude Code only, not Codex"));
    const p = popover({ onPick });
    (button(p.els, "Sonnet 5.5").props.onClick as () => void)();
    await settle();
    expect(p.sets).toContainEqual({ i: 1, v: null });
    expect(p.sets).toContainEqual({ i: 5, v: "The Chief: the chat runs on Claude Code only, not Codex" });
    expect(text(opened({}, ["claude_code", "", null, "The Chief: the chat runs on Claude Code only, not Codex"])))
      .toContain("The Chief: the chat runs on Claude Code only, not Codex");
    expect(opened({}, ["claude_code", "", null, "x"])).toContain('<div class="rop-error" role="alert">x</div>');
  });

  it("Esc closes it; Enter in the search picks the first model found", async () => {
    const onPick = vi.fn((_: RunsOn) => Promise.resolve());
    let p = popover({ onPick });
    const dialog = p.els.find((e) => e.props.role === "dialog")!;
    const ev = { key: "Escape", target: null, preventDefault: vi.fn(), stopPropagation: vi.fn() };
    (dialog.props.onKeyDown as (e: unknown) => void)(ev);
    expect(p.sets).toContainEqual({ i: 0, v: false });
    expect(ev.preventDefault).toHaveBeenCalled();
    expect(ev.stopPropagation).toHaveBeenCalled();
    // Enter in the search box (its ref, as a plain object here, holds nothing: the target is the same)
    p = popover({ onPick }, ["claude_code", "son"]);
    const enter = p.els.find((e) => e.props.role === "dialog")!;
    (enter.props.onKeyDown as (e: unknown) => void)({ key: "Enter", target: null, preventDefault: vi.fn(), stopPropagation: vi.fn() });
    await settle();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "claude_code", model: "sonnet", effort: "high" });
  });
});

// HT-59 QA: the same pill for the Coordinators, beside the Chief's: "Coordinators · C Opus 5.5 · Max"; "Coordinators · mixed"
// when they differ, its title then how many run on which ("28 on Opus 5.5 · Max, 2 on Sonnet 5.5 · High", from `counts`,
// with each line's CLI when they run on more than one); the same popover, Codex and an Other CLI on its rail but not to pick.
describe("the Coordinators' pill (HT-59)", () => {
  const OPUS_MAX: RunsOn = { cli: "claude_code", model: "opus", effort: "max" };
  const SONNET_HIGH: RunsOn = { cli: "claude_code", model: "sonnet", effort: "high" };
  const COORDS = { who: "Coordinators" };

  it("reads Coordinators · C Opus 5.5 · Max with every Coordinator on one line, and says whose it is", () => {
    const h = html({ ...COORDS, value: OPUS_MAX, counts: [{ line: OPUS_MAX, n: 30 }] });
    expect(text(h)).toBe("Coordinators · C Opus 5.5 · Max");
    expect(h).toContain('<div class="runs-on-pill" data-who="Coordinators">');
    expect(h).toContain('aria-label="Coordinators: Claude Code, Opus 5.5 · Max"');
    // one line: the title says what it sets, not counts
    expect(h).toContain('title="What Coordinators answer on. A change applies from the next message"');
    // the Chief's pill has no who and stays as HT-65 made it
    expect(text(html({ value: OPUS_MAX }))).toBe("C Opus 5.5 · Max");
    expect(html({ value: OPUS_MAX })).toContain('data-who="chief"');
  });

  it("reads Coordinators · mixed when they differ, its title how many run on which, the line most run on first", () => {
    const h = html({ ...COORDS, value: null, counts: [{ line: OPUS_MAX, n: 28 }, { line: SONNET_HIGH, n: 2 }] });
    expect(text(h)).toBe("Coordinators · mixed");
    expect(h).toContain('title="28 on Opus 5.5 · Max, 2 on Sonnet 5.5 · High"');
    expect(h).toContain('aria-label="Coordinators: mixed"');
    expect(h).not.toContain('class="sb-cli"');
  });

  it("names each line's account in the title when they run on more than one", () => {
    const work: RunsOn = { cli: "cc2", model: "sonnet", effort: "high" };
    const h = html({ ...COORDS, value: null, counts: [{ line: OPUS_MAX, n: 3 }, { line: work, n: 1 }] });
    expect(h).toContain('title="3 on Claude Code · Opus 5.5 · Max, 1 on Claude Work · Sonnet 5.5 · High"');
    // a line with the CLI's own model and effort
    const own: RunsOn = { cli: "claude_code", model: null, effort: null };
    expect(html({ ...COORDS, value: null, counts: [{ line: own, n: 2 }, { line: SONNET_HIGH, n: 2 }] }))
      .toContain('title="2 on Opus 5.5, 2 on Sonnet 5.5 · High"');
  });

  it("opens the same popover: Codex and an Other CLI on the rail but disabled, with the chat runs on Claude Code only", () => {
    const h = opened({ ...COORDS, value: OPUS_MAX });
    expect(h).toMatch(/<div class="pop up right runs-on-pop" role="dialog" aria-label="Model and effort">/);
    const rail = part(h, "rop-rail");
    const buttons = [...rail.matchAll(/<button ([^>]*)>(.*?)<\/button>/g)].map((m) => m[1] ?? "");
    expect(buttons.map((b) => /title="([^"]*)"/.exec(b)?.[1])).toEqual(["Claude Code", "Claude Work", `Codex: ${NO_CHAT}`, `Aider: ${NO_CHAT}`]);
    expect(buttons.map((b) => b.includes('aria-disabled="true"'))).toEqual([false, false, true, true]);
    // Max ticked under Reasoning
    expect(rows(part(h, "rop-effort")).filter(([, on]) => on).map(([n]) => n)).toEqual(["Max"]);
    // mixed: the popover opens on Claude Code, nothing ticked
    const m = opened({ ...COORDS, value: null, counts: [{ line: OPUS_MAX, n: 28 }, { line: SONNET_HIGH, n: 2 }] });
    expect(rows(part(m, "rop-models")).some(([, on]) => on)).toBe(false);
  });

  it("a pick of Claude 2, Sonnet 5.5 and High saves that line at once (onPick); a refusal shows under it", async () => {
    const onPick = vi.fn((_: RunsOn) => Promise.resolve());
    let p = popover({ ...COORDS, value: OPUS_MAX, onPick }, ["cc2"]);
    (button(p.els, "Sonnet 5.5").props.onClick as () => void)();
    await settle();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "cc2", model: "sonnet", effort: "max" });
    p = popover({ ...COORDS, value: { cli: "cc2", model: "sonnet", effort: "max" }, onPick });
    (button(p.els, "High").props.onClick as () => void)();
    await settle();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "cc2", model: "sonnet", effort: "high" });
    expect(p.sets).toContainEqual({ i: 0, v: false });
    // refused: the words under it, and the pill goes back to the line it had
    const no = vi.fn((_: RunsOn) => Promise.reject("Coordinators: the chat runs on Claude Code only, not Codex"));
    p = popover({ ...COORDS, value: OPUS_MAX, onPick: no });
    (button(p.els, "Sonnet 5.5").props.onClick as () => void)();
    await settle();
    expect(p.sets).toContainEqual({ i: 1, v: null });
    expect(p.sets).toContainEqual({ i: 5, v: "Coordinators: the chat runs on Claude Code only, not Codex" });
  });
});

// HT-106 QA: every CLI that can run the chat is a choice; one that isn't is greyed with its own reason (`problem`, which
// lib/chatClis.ts fills from `chatReason`): its title says why, and picked on the rail it says why in place of its models,
// with nothing to pick. A CLI that lists no models gets a text box for the model; Enter or Use saves it, and with no
// effort to pick after it the popover closes.
describe("HT-106: the pills show every CLI and what it can do", () => {
  const CAN_CHAT = { ...CAN_NOTHING, chat: true, asks: true, alwaysAllow: true, textAsWritten: true, context: true };
  const PLAIN = "reads plain text only: the chat needs a CLI that streams its answer and takes Hersir's tools";
  const ALL: ChatCli[] = [
    { id: "claude_code", name: "Claude Code", kind: "claude_code", can: CAN_NOTHING },
    { id: "codex", name: "Codex", kind: "codex", can: { ...CAN_CHAT, models: true, limits: true, says: true } },
    { id: "oc", name: "OpenCode", kind: "opencode", problem: "not signed in", can: CAN_CHAT },
    { id: "grok", name: "Grok Build", kind: "grok", can: CAN_CHAT },
    { id: "muse", name: "Muse Code", kind: "muse", can: CAN_CHAT },
    { id: "agy", name: "Antigravity", kind: "antigravity", can: CAN_CHAT },
    { id: "mine", name: "my-agent", kind: "acp", can: CAN_CHAT },
    { id: "script", name: "my-script", kind: "other", problem: PLAIN, can: CAN_NOTHING },
  ];
  const railOf = (h: string) => [...part(h, "rop-rail").matchAll(/<button ([^>]*)>(.*?)<\/button>/g)]
    .map((m) => ({ title: /title="([^"]*)"/.exec(m[1] ?? "")?.[1]?.replace(/&#x27;/g, "'"), letter: text(m[2] ?? ""), off: (m[1] ?? "").includes('aria-disabled="true"') }));

  it("has every kind on the rail with its own letter; only the ones that aren't a choice are greyed, each with its reason", () => {
    const rail = railOf(opened({ clis: ALL }));
    expect(rail.map((b) => b.letter)).toEqual(["C", "X", "O", "G", "M", "A", "M", "M"]);
    expect(rail.filter((b) => b.off).map((b) => b.title)).toEqual(["OpenCode: not signed in", `my-script: ${PLAIN}`]);
    expect(rail.filter((b) => !b.off).map((b) => b.title)).toEqual(["Claude Code", "Codex", "Grok Build", "Muse Code", "Antigravity", "my-agent"]);
  });

  it("a greyed CLI picked on the rail says why in place of its models, with no search, no model and no effort to pick", () => {
    const h = opened({ clis: ALL }, ["oc"]);
    const why = (x: string) => /<div class="rop-note rop-why">([^<]*)<\/div>/.exec(part(x, "rop-models"))?.[1]?.replace(/&#x27;/g, "'");
    expect(why(h)).toBe("OpenCode: not signed in");
    expect(text(part(h, "rop-models"))).toMatch(/^class="rop-models"> OpenCode: not signed in <div$/);
    expect(part(h, "rop-models")).not.toContain("<input");
    expect(rows(part(h, "rop-models"))).toEqual([]);
    expect(rows(part(h, "rop-effort"))).toEqual([]);
    expect(text(part(h, "rop-effort"))).not.toContain("takes no effort level");
    expect(why(opened({ clis: ALL }, ["script"]))).toBe(`my-script: ${PLAIN}`);
    // a click on it moves the rail there, and saves nothing
    const onPick = vi.fn((_: RunsOn) => Promise.resolve());
    const p = popover({ clis: ALL, onPick });
    (button(p.els, "OpenCode: not signed in").props.onClick as () => void)();
    expect(p.sets).toContainEqual({ i: 2, v: "oc" });
    expect(onPick).not.toHaveBeenCalled();
  });

  it("a CLI that lists no models gets a text box for the model; its default when empty; Use saves it and closes", async () => {
    const h = opened({ clis: ALL }, ["grok"]);
    const models = part(h, "rop-models");
    expect(models).toContain('aria-label="Model"');
    expect(models).toContain('placeholder="Grok Build&#x27;s default"');
    expect(models).not.toContain("Search models…");
    expect(rows(models)).toEqual([["Use Grok Build's default", false]]);
    expect(text(models)).toContain("Grok Build lists no models: type one, or leave it empty for its default.");
    // with grok-code-2 typed: Use grok-code-2 saves it with no effort, and closes (no effort to pick after it)
    const onPick = vi.fn((_: RunsOn) => Promise.resolve());
    const p = popover({ clis: ALL, onPick }, ["grok", "", null, null, "grok-code-2"]);
    (button(p.els, "Use grok-code-2").props.onClick as () => void)();
    await settle();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "grok", model: "grok-code-2", effort: null });
    expect(p.sets).toContainEqual({ i: 0, v: false });
    // Enter in the text box does the same
    const q = popover({ clis: ALL, onPick }, ["mine", "", null, null, "  their-model "]);
    (q.els.find((e) => e.props.role === "dialog")!.props.onKeyDown as (e: unknown) => void)({ key: "Enter", target: null, preventDefault: vi.fn(), stopPropagation: vi.fn() });
    await settle();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "mine", model: "their-model", effort: null });
  });

  it("the line's own typed model is in its text box and ticked", () => {
    const h = opened({ clis: ALL, value: { cli: "muse", model: "muse-large", effort: null } });
    expect(part(h, "rop-models")).toContain('value="muse-large"');
    expect(rows(part(h, "rop-models"))).toEqual([["Use muse-large", true]]);
    expect(text(html({ clis: ALL, value: { cli: "muse", model: "muse-large", effort: null } }))).toMatch(/^M /);
  });
});
