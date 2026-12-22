// HT-123 QA: the Chief chat's one trigger under the text box and its panel (RunsOnPanel), as the card gives them.
// The trigger: "Chief · C Opus 5.5", the CLI's letter before the model, the effort only in its title; "Chief ·" never gives
// way, the model's name does; while projects named with @ have a pick of their own it ends with "· 1 change" ("· 2
// changes") in the accent colour. A click opens a panel upward over the chat, kept inside the window, with a row per line in
// this order: the Chief, the Coordinators ("mixed" with the counts in its title when they differ), each Coordinator the
// Projects tab lists ("HT Coordinator", its own line or Default), then under "This request" each project named with @. A
// row: its name, a CLI switch (each CLI's letter; one that can't run that line greyed with its reason, which a click says
// under the row), the model's select (a search beside it when the list is long; a text box for a CLI that lists none) and
// Reasoning when the CLI has efforts. A change saves at once: the Chief's row with the Chief's onPick (setChiefRunsOn), the
// Coordinators' with theirs (setCoordinatorsRunsOn), a Coordinator's with setCoordinatorRunsOn (Default: null), a project's
// for this message only (null: back to the project's default). Esc and a click outside close it and the trigger gets the
// focus back; Tab moves between the controls and stays in the panel.
// There is no DOM in these tests, as in RunsOnPill.test.tsx: the panel is rendered to HTML on the server with its state
// handed in (in the order of its useState calls: the trigger's open, the panel's error, then each row's picked, pickedDefault
// and why, and its model select's query), and its handlers are reached by calling the components as functions with plain
// stand-ins for React's hooks.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { DependencyList, EffectCallback } from "react";
import type { ChatCli, CoordinatorState, ModelOption, Project, RunsOn, RunsOnDefaults } from "../../types";
import { CAN_NOTHING, cantChat } from "../../lib/clis";

// useState: the next of `fake.states` when there is one, else its initial value. Called as a function (`fake.on`): its
// setter writes down what it was given in that call's `sets`, effects are kept in `effects` (not run), refs are plain
// objects kept in `refs`, and useMemo and useCallback simply make their value.
const fake = vi.hoisted(() => ({
  on: false, n: 0, states: [] as unknown[], sets: [] as { i: number; v: unknown }[], refs: [] as { current: unknown }[],
  effects: [] as (() => unknown)[],
}));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = fake.states.length ? fake.states.shift() : typeof init === "function" ? (init as () => unknown)() : init;
    if (!fake.on) return R.useState(v);
    const i = fake.n++;
    const sets = fake.sets;
    return [v, (x: unknown) => { sets.push({ i, v: x }); }];
  }) as typeof R.useState;
  const useEffect = ((e: EffectCallback, d?: DependencyList) => { if (!fake.on) return R.useEffect(e, d); fake.effects.push(e); }) as typeof R.useEffect;
  const useRef = ((init: unknown) => {
    if (!fake.on) return R.useRef(init);
    const r = { current: init };
    fake.refs.push(r);
    return r;
  }) as typeof R.useRef;
  const useMemo = ((make: () => unknown, d: DependencyList) => (fake.on ? make() : R.useMemo(make, d))) as typeof R.useMemo;
  const useCallback = ((f: unknown, d: DependencyList) => (fake.on ? f : R.useCallback(f as () => void, d))) as typeof R.useCallback;
  const hooks = { useState, useEffect, useRef, useMemo, useCallback };
  return { ...R, ...hooks, default: { ...R, ...hooks } };
});

// What the reads answer, what was saved, and which reads were asked again.
const data = vi.hoisted(() => ({
  projects: [] as unknown[],
  defaults: null as unknown,
  coords: null as unknown,
  own: null as unknown,
  saved: [] as [string, unknown][],
  reloads: [] as string[],
}));
/** A promise that useData's stand-in reads at once, with the name of its read. */
const ready = <T,>(value: T, label: string) => Object.assign(Promise.resolve(value), { value, label });
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  out.listProjects = () => ready(data.projects, "projects");
  out.runsOnDefaults = () => ready(data.defaults, "defaults");
  out.setCoordinatorRunsOn = (projectId: string, r: unknown) => { data.saved.push([projectId, r]); return Promise.resolve(); };
  return out;
});
// The Coordinators' own lines are read keyed by their chats (a string): `data.own` as it is.
vi.mock("../../lib/useData", () => ({
  useData: (fetch: () => Promise<unknown> & { value?: unknown; label?: string }, deps: unknown[]) => {
    if (typeof deps?.[0] === "string") return { data: data.own, error: null, reload: () => { data.reloads.push("own"); }, setData: () => {} };
    const p = fetch();
    const label = p && "label" in p ? p.label : "none";
    return { data: p && "value" in p ? p.value : null, error: null, reload: () => { data.reloads.push(label ?? "none"); }, setData: () => {} };
  },
}));
vi.mock("../../lib/coordinators", async (orig) => ({
  ...(await orig<Record<string, unknown>>()),
  useCoordinators: (on: boolean) => (on ? data.coords : []),
}));
const listed = vi.hoisted(() => ({ models: null as unknown }));
vi.mock("../../lib/modelList", () => ({ useModels: (_cli: string, lists: boolean) => (lists ? listed.models : null) }));

const { RunsOnPanel } = await import("./RunsOnPanel");
// Vitest hands a .css file back empty, even with ?raw, so the stylesheet is read from disk. node:fs comes in through a
// computed specifier: the build type-checks tests without Node's types.
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const componentsCss: string = fs.readFileSync(new URL("../../styles/components.css", import.meta.url), "utf8");
const { changesText, kindIn, LONG_MODELS, pickCli, triggerTitle } = await import("../../lib/runsOnPill");
const { namedRows } = await import("../../lib/projectPicks");

const E = ["low", "medium", "high", "xhigh", "max"];
/** Claude Code's list, as the fixtures have it. */
const MODELS: ModelOption[] = [
  { value: "default", resolvedModel: "claude-opus-5-5", displayName: "Default (recommended)", description: "", supportsEffort: true, effortLevels: E },
  { value: "opus", resolvedModel: "claude-opus-5-5", displayName: "Opus", description: "", supportsEffort: true, effortLevels: E },
  { value: "sonnet", resolvedModel: "claude-sonnet-5-5", displayName: "Sonnet", description: "", supportsEffort: true, effortLevels: E },
  { value: "haiku", resolvedModel: "claude-haiku-4-5-20251001", displayName: "Haiku", description: "", supportsEffort: false, effortLevels: [] },
  { value: "fable", resolvedModel: "claude-fable-5-2", displayName: "Fable", description: "", supportsEffort: true, effortLevels: ["low", "high"] },
];
listed.models = MODELS;
const PLAIN = cantChat({ kind: "other" });
const CLIS: ChatCli[] = [
  { id: "claude_code", name: "Claude Code", kind: "claude_code", can: CAN_NOTHING },
  { id: "cc2", name: "Claude Work", kind: "claude_code", can: CAN_NOTHING },
  { id: "oc", name: "OpenCode", kind: "opencode", can: { ...CAN_NOTHING, chat: true } },
  { id: "codex", name: "Codex", kind: "codex", problem: "not signed in", can: { ...CAN_NOTHING, chat: true } },
  // an Other that reads plain text: not for the Chief or the Coordinators, but a card's run may use it
  { id: "script", name: "my-script", kind: "other", problem: PLAIN, can: CAN_NOTHING },
];
const OPUS_HIGH: RunsOn = { cli: "claude_code", model: "opus", effort: "high" };
const OPUS_MAX: RunsOn = { cli: "claude_code", model: "opus", effort: "max" };
const SONNET_HIGH: RunsOn = { cli: "claude_code", model: "sonnet", effort: "high" };
const SONNET_MEDIUM: RunsOn = { cli: "claude_code", model: "sonnet", effort: "medium" };

const project = (key: string, name: string, over: Record<string, unknown> = {}) =>
  ({ id: `p-${key.toLowerCase()}`, key, name, status: "active", runsOn: null, ...over }) as unknown as Project;
const PROJECTS = [project("HT", "Hersir"), project("KADE", "Kade", { runsOn: SONNET_HIGH }), project("OLD", "Old", { status: "archived" })];
const DEFAULTS: RunsOnDefaults = { chief: OPUS_HIGH, coordinators: OPUS_MAX, agents: OPUS_HIGH };
const coordinator = (key: string, projectId: string, threadId: string | null) =>
  ({ projectId, key, name: key, threadId, state: "idle", working: false, handed: false }) as CoordinatorState;
/** Two Coordinators in this chat: HT's on a line of its own, KADE's on Default. */
function twoCoordinators() {
  data.coords = [coordinator("HT", "p-ht", "t-ht"), coordinator("KADE", "p-kade", null)];
  data.own = new Map<string, RunsOn | null>([["p-ht", SONNET_HIGH], ["p-kade", null]]);
}
data.projects = PROJECTS;
data.defaults = DEFAULTS;
data.coords = [];
data.own = new Map();

type Props = Parameters<typeof RunsOnPanel>[0];
type Named = Props["projects"];
const props = (over: Partial<Props> = {}): Props => ({
  chief: { value: OPUS_HIGH, onPick: () => Promise.resolve() },
  coordinators: { value: OPUS_MAX, counts: [{ line: OPUS_MAX, n: 2 }], onPick: () => Promise.resolve() },
  clis: CLIS,
  projects: { keys: [], picks: {}, onPick: () => {} },
  ...over,
});

/** The trigger as HTML, its state (open, then the panel's) from `states` as far as it goes. */
function html(over: Partial<Props> = {}, states: unknown[] = []): string {
  fake.states = [...states];
  try { return renderToStaticMarkup(<RunsOnPanel {...props(over)} />); } finally { fake.states = []; }
}
/** The trigger with its panel open, and the panel's state (error, then the rows') when given. */
const opened = (over: Partial<Props> = {}, more: unknown[] = []) => html(over, [true, ...more]);
const text = (h: string) => h.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();
/** The panel's rows, by name, in order. */
const rowNames = (h: string) => [...h.matchAll(/<tr class="rop-row[^"]*" data-who="([^"]*)"/g)].map((m) => m[1]);
/** The row named `who`, to its end. */
function row(h: string, who: string): string {
  const at = h.indexOf(`data-who="${who}"`);
  expect(at, who).toBeGreaterThan(-1);
  return h.slice(h.lastIndexOf("<tr", at), h.indexOf("</tr>", at));
}
/** The options of the select named `label`, as [words, selected]. */
function options(h: string, label: string): [string, boolean][] {
  const at = h.indexOf(`aria-label="${label}"`);
  expect(at, label).toBeGreaterThan(-1);
  const body = h.slice(h.lastIndexOf("<select", at), h.indexOf("</select>", at));
  return [...body.matchAll(/<option([^>]*)>([^<]*)<\/option>/g)].map((m) => [text(m[2] ?? ""), (m[1] ?? "").includes('selected=""')]);
}
/** The tag (its attributes) that holds `needle`. */
const tagWith = (h: string, needle: string) => {
  const at = h.indexOf(needle);
  expect(at, needle).toBeGreaterThan(-1);
  return h.slice(h.lastIndexOf("<", at), h.indexOf(">", at) + 1);
};
/** What the select named `label` shows. */
const chosen = (h: string, label: string) => options(h, label).filter(([, on]) => on).map(([t]) => t);
/** A row's CLI switch: each button's title, letter, and whether it is pressed or greyed. */
const switchOf = (r: string) => [...r.matchAll(/<button ([^>]*)>(.*?)<\/button>/g)]
  .filter((m) => !(m[1] ?? "").includes("rop-row-back"))
  .map((m) => ({
    title: (/title="([^"]*)"/.exec(m[1] ?? "")?.[1] ?? "").replace(/&#x27;/g, "'"),
    letter: text(m[2] ?? ""),
    pressed: (m[1] ?? "").includes('aria-pressed="true"'),
    off: / class="off"/.test(m[1] ?? "") && (m[1] ?? "").includes('aria-disabled="true"'),
  }));

// ---- called as functions, to reach the handlers ----
type El = { type: unknown; props: Record<string, unknown> };
const isEl = (x: unknown): x is El => !!x && typeof x === "object" && "type" in x && "props" in x;
function elements(node: unknown, out: El[] = []): El[] {
  if (Array.isArray(node)) node.forEach((n) => elements(n, out));
  else if (isEl(node)) { out.push(node); Object.values(node.props).forEach((v) => elements(v, out)); }
  return out;
}
/** `component` called as a function with `props`, its useState starting from `states`: its elements, and what its setters
 *  were given, its refs and its effects. */
function call(component: unknown, p: object, states: unknown[] = []) {
  fake.on = true;
  fake.n = 0;
  fake.sets = [];
  fake.refs = [];
  fake.effects = [];
  fake.states = [...states];
  const { sets, refs, effects } = fake;
  try { return { els: elements((component as (x: unknown) => unknown)(p)), sets, refs, effects }; } finally { fake.on = false; fake.states = []; }
}
/** The trigger called open, and its panel called: both, with their elements, setters, refs and effects. */
function panel(over: Partial<Props> = {}) {
  const top = call(RunsOnPanel, props(over), [true]);
  const el = top.els.find((e) => "onClose" in e.props);
  expect(el, "the panel, open").toBeDefined();
  return { top, panel: call(el!.type, el!.props) };
}
/** A row's element in the panel, by its name. */
const rowEl = (els: El[], name: string) => {
  const r = els.find((e) => typeof e.type === "function" && e.props.name === name && "report" in e.props);
  expect(r, `the row ${name}`).toBeDefined();
  return r!;
};
const label = (e: El): string => {
  const kids = (x: unknown): string => (typeof x === "string" ? x : Array.isArray(x) ? x.map(kids).join("") : isEl(x) ? kids(x.props.children) : "");
  return kids(e.props.children);
};
/** A button by its aria-label, or its words. */
const button = (els: El[], name: string) => {
  const b = els.find((e) => e.type === "button" && (e.props["aria-label"] === name || label(e) === name));
  expect(b, `a button ${name}`).toBeDefined();
  return b!;
};
const settle = () => new Promise((r) => setTimeout(r, 0));

describe("the trigger (HT-123)", () => {
  it("reads Chief · C Opus 5.5, the effort only in its title, with a caret, and nothing open", () => {
    const h = html();
    expect(text(h)).toBe("Chief · C Opus 5.5");
    expect(h).toContain('<span class="runs-on-trigger-who">Chief ·</span><span class="sb-cli" aria-hidden="true">C</span><span class="runs-on-trigger-text">Opus 5.5</span>');
    expect(h).toContain("lucide-chevron-down");
    expect(h).toContain('<div class="runs-on-trigger" data-who="chief">');
    expect(h).toContain('title="What the Chief answers on: Claude Code · Opus 5.5 · High. A change applies from the next message"');
    expect(h).toContain('aria-label="Chief: Claude Code, Opus 5.5 · High"');
    expect(h).toContain('aria-haspopup="dialog" aria-expanded="false"');
    expect(h).not.toContain("runs-on-panel");
    expect(h).not.toContain("runs-on-trigger-changes");
  });

  it("names the Chief's CLI by its own letter and name: another Claude Code account, OpenCode", () => {
    expect(html({ chief: { value: { cli: "cc2", model: "sonnet", effort: null }, onPick: () => Promise.resolve() } }))
      .toContain('aria-label="Chief: Claude Work, Sonnet 5.5"');
    const oc = html({ chief: { value: { cli: "oc", model: "big-pickle", effort: null }, onPick: () => Promise.resolve() } });
    expect(text(oc)).toBe("Chief · O big-pickle");
    // no model: the CLI's own default
    expect(text(html({ chief: { value: { cli: "claude_code", model: null, effort: null }, onPick: () => Promise.resolve() } }))).toBe("Chief · C Opus 5.5");
  });

  it("ends with · 1 change in the accent colour while a project named with @ has a pick of its own, · 2 changes for two", () => {
    const one = html({ projects: { keys: ["HT", "KADE"], picks: { HT: SONNET_HIGH, KADE: SONNET_HIGH }, onPick: () => {} } });
    // KADE's pick is its own default: no change
    expect(text(one)).toBe("Chief · C Opus 5.5 · 1 change");
    expect(one).toContain('<div class="runs-on-trigger changed" data-who="chief">');
    expect(one).toMatch(/<span class="runs-on-trigger-changes">· ?1 change<\/span>/);
    expect(one).toContain("A change applies from the next message. 1 project of this request runs on a pick of its own");
    expect(one).toContain('aria-label="Chief: Claude Code, Opus 5.5 · High, 1 change"');
    const two = html({ projects: { keys: ["HT", "KADE"], picks: { HT: SONNET_HIGH, KADE: OPUS_MAX }, onPick: () => {} } });
    expect(text(two)).toBe("Chief · C Opus 5.5 · 2 changes");
    expect(two).toContain("2 projects of this request run on a pick of their own");
    // named, without a pick: no change
    expect(html({ projects: { keys: ["HT"], picks: {}, onPick: () => {} } })).not.toContain("runs-on-trigger-changes");
  });

  it("a click opens the panel and closes it again", () => {
    const { els, sets } = call(RunsOnPanel, props());
    const btn = els.find((e) => e.type === "button" && e.props["aria-haspopup"] === "dialog")!;
    (btn.props.onClick as () => void)();
    const toggle = sets.find((s) => s.i === 0)!.v as (o: boolean) => boolean;
    expect(toggle(false)).toBe(true);
    expect(toggle(true)).toBe(false);
  });
});

describe("the trigger's styles: 'Chief ·' never gives way, the model's name does (HT-123)", () => {
  const css = componentsCss;
  /** The declarations of the first block whose selector is exactly `selector`. */
  const rule = (selector: string): Map<string, string> => {
    const start = css.indexOf(`\n${selector} {`);
    expect(start, selector).toBeGreaterThan(-1);
    const body = css.slice(css.indexOf("{", start) + 1, css.indexOf("}", start)).replace(/\/\*[\s\S]*?\*\//g, "");
    return new Map([...body.matchAll(/([\w-]+)\s*:\s*([^;]+);/g)].map((m) => [m[1] ?? "", (m[2] ?? "").trim()]));
  };

  it("keeps 'Chief ·' whole and cuts the model's name with an ellipsis; the changes in the accent colour", () => {
    expect(rule(".runs-on-trigger-who").get("flex")).toBe("none");
    expect(rule(".runs-on-trigger-who").get("white-space")).toBe("nowrap");
    const words = rule(".runs-on-trigger-text");
    expect(words.get("flex")).toBe("0 1 auto");
    expect(words.get("overflow")).toBe("hidden");
    expect(words.get("text-overflow")).toBe("ellipsis");
    expect(words.get("white-space")).toBe("nowrap");
    expect(rule(".runs-on-trigger-changes").get("color")).toBe("var(--accent)");
    expect(rule(".runs-on-trigger-changes").get("flex")).toBe("none");
    const btn = rule(".composer-pills .btn.runs-on-trigger-btn");
    expect(btn.get("min-width")).toBe("0");
    expect(btn.get("height")).toBe("28px");
  });

  it("opens the panel from the box's bottom row, on its right edge, no wider than it and no taller than the window leaves", () => {
    const pop = rule(".pop.runs-on-panel");
    expect(pop.get("max-height")).toMatch(/100vh/);
    expect(pop.get("overflow")).toBe("auto");
    const inRow = rule(".composer-actions .pop.runs-on-panel");
    expect(inRow.get("right")).toBe("0");
    expect(inRow.get("width")).toBe("min(660px, 100%)");
  });
});

describe("the panel (HT-123)", () => {
  it("opens upward over the chat as a dialog, with Runs on, Model and Reasoning, and the trigger says it is open", () => {
    const h = opened();
    expect(h).toContain('aria-expanded="true"');
    expect(h).toContain('<div class="pop up right runs-on-panel" role="dialog" aria-label="What the Chief, the Coordinators and this request run on">');
    expect(h).toContain('<th scope="col">Runs on</th><th scope="col">Model</th><th scope="col">Reasoning</th>');
  });

  it("has a row for the Chief, the Coordinators, each Coordinator in this chat, then under This request each project named with @", () => {
    twoCoordinators();
    try {
      const h = opened({ projects: { keys: ["HT", "KADE", "GONE", "OLD"], picks: {}, onPick: () => {} } });
      // a project that isn't there, or is archived, has no row
      expect(rowNames(h)).toEqual(["Chief", "Coordinators", "HT Coordinator", "KADE Coordinator", "Hersir", "Kade"]);
      const group = h.indexOf(">This request</th>");
      expect(group).toBeGreaterThan(h.indexOf('data-who="KADE Coordinator"'));
      expect(group).toBeLessThan(h.indexOf('data-who="Hersir"'));
      expect(row(h, "HT Coordinator")).toContain('title="What HT Coordinator answers on. A change applies from its next turn"');
      expect(row(h, "Hersir")).toContain('title="What Hersir&#x27;s agents run on. A pick holds only for the cards this request makes in Hersir"');
    } finally { data.coords = []; data.own = new Map(); }
  });

  it("has no Coordinator rows when none is in this chat, nothing under This request without a project named, and only the Chief's row in the phone app", () => {
    const h = opened();
    expect(rowNames(h)).toEqual(["Chief", "Coordinators"]);
    expect(h).not.toContain("This request");
    twoCoordinators();
    try {
      expect(rowNames(opened({ web: true, coordinators: null }))).toEqual(["Chief"]);
    } finally { data.coords = []; data.own = new Map(); }
  });

  it("gives each row its CLI switch, its model and Reasoning, all at once: the Chief's line picked", () => {
    const r = row(opened(), "Chief");
    expect(r).toContain('<span class="rop-row-who">Chief</span>');
    expect(r).toContain('role="group" aria-label="Chief: CLI"');
    expect(switchOf(r).map((b) => b.letter)).toEqual(["C", "C", "O", "X", "M"]);
    expect(switchOf(r).filter((b) => b.pressed).map((b) => b.title)).toEqual(["Claude Code"]);
    expect(options(r, "Chief: model").map(([t]) => t)).toEqual(["Default (recommended)", "Opus 5.5", "Sonnet 5.5", "Haiku 4.5", "Fable 5.2"]);
    expect(chosen(r, "Chief: model")).toEqual(["Opus 5.5"]);
    expect(options(r, "Chief: reasoning").map(([t]) => t)).toEqual(["Claude Code's default", "Low", "Medium", "High", "Extra high", "Max"]);
    expect(chosen(r, "Chief: reasoning")).toEqual(["High"]);
    // a model that takes no effort has no Reasoning; one with fewer, only those
    const haiku = row(opened({ chief: { value: { cli: "claude_code", model: "haiku", effort: null }, onPick: () => Promise.resolve() } }), "Chief");
    expect(haiku).not.toContain('aria-label="Chief: reasoning"');
    const fable = row(opened({ chief: { value: { cli: "claude_code", model: "fable", effort: null }, onPick: () => Promise.resolve() } }), "Chief");
    expect(options(fable, "Chief: reasoning")).toEqual([["Claude Code's default", true], ["Low", false], ["High", false]]);
  });

  it("puts a search beside a long list of models, and none beside a short one", () => {
    expect(LONG_MODELS).toBe(8);
    expect(opened()).not.toContain("Search models…");
    const many = [...MODELS, ...[1, 2, 3, 4].map((n) => ({ ...MODELS[2]!, value: `sonnet-${n}`, resolvedModel: `claude-sonnet-5-${n}`, displayName: `Sonnet ${n}` }))];
    listed.models = many;
    try {
      const r = row(opened(), "Chief");
      const search = tagWith(r, 'aria-label="Chief: search models"');
      expect(search).toMatch(/^<input /);
      expect(search).toContain('placeholder="Search models…"');
      // and the search narrows the list (the model select's query, after the row's three)
      const narrowed = row(opened({}, [null, null, false, null, "fable"]), "Chief");
      expect(options(narrowed, "Chief: model").map(([t]) => t)).toEqual(["Opus 5.5", "Fable 5.2"]);
    } finally { listed.models = MODELS; }
  });

  it("the Coordinators' row says mixed when they differ, with how many run on which in its name's title", () => {
    const counts = [{ line: OPUS_MAX, n: 28 }, { line: SONNET_HIGH, n: 2 }];
    const r = row(opened({ coordinators: { value: null, counts, onPick: () => Promise.resolve() } }), "Coordinators");
    expect(r).toContain('<span class="rop-row-who">Coordinators</span><span class="rop-row-mixed">mixed</span>');
    expect(r).toContain('title="28 on Opus 5.5 · Max, 2 on Sonnet 5.5 · High"');
    expect(switchOf(r).some((b) => b.pressed)).toBe(false);
    expect(chosen(r, "Coordinators: model")).toEqual(["mixed"]);
    expect(chosen(r, "Coordinators: reasoning")).toEqual(["mixed"]);
    // on one line: its own title, the line picked
    const one = row(opened(), "Coordinators");
    expect(one).toContain('title="What every Coordinator answers on. A change applies from its next turn"');
    expect(chosen(one, "Coordinators: reasoning")).toEqual(["Max"]);
  });

  it("a Coordinator's row has Default first in its switch: pressed while it runs on the Coordinators' line", () => {
    twoCoordinators();
    try {
      const h = opened();
      const ht = switchOf(row(h, "HT Coordinator"));
      expect(ht[0]!.letter).toBe("Default");
      expect(ht[0]!.title).toMatch(/^Default: the Coordinators' line, /);
      expect(ht.filter((b) => b.pressed).map((b) => b.title)).toEqual(["Claude Code"]);
      expect(chosen(row(h, "HT Coordinator"), "HT Coordinator: model")).toEqual(["Sonnet 5.5"]);
      const kade = switchOf(row(h, "KADE Coordinator"));
      expect(kade.filter((b) => b.pressed).map((b) => b.letter)).toEqual(["Default"]);
      expect(chosen(row(h, "KADE Coordinator"), "KADE Coordinator: reasoning")).toEqual(["Max"]);
    } finally { data.coords = []; data.own = new Map(); }
  });

  it("a project's row under This request: its pick in the accent colour with Back to the project's default; none without a pick", () => {
    const h = opened({ projects: { keys: ["HT", "KADE"], picks: { HT: SONNET_MEDIUM }, onPick: () => {} } });
    const ht = row(h, "Hersir");
    expect(ht).toMatch(/^<tr class="rop-row changed" data-who="Hersir">/);
    expect(text(ht)).toContain("Back to the project's default");
    expect(ht).toContain('title="Its own line of Settings → Defaults → Per project, else the agents&#x27; line"');
    expect(chosen(ht, "Hersir: model")).toEqual(["Sonnet 5.5"]);
    expect(chosen(ht, "Hersir: reasoning")).toEqual(["Medium"]);
    const kade = row(h, "Kade");
    expect(kade).toMatch(/^<tr class="rop-row" data-who="Kade">/);
    expect(kade).not.toContain("rop-row-back");
    expect(chosen(kade, "Kade: model")).toEqual(["Sonnet 5.5"]);
  });

  it("greys a CLI that can't run that line, its title saying why; a card's run may still use an Other that reads plain text", () => {
    const h = opened({ projects: { keys: ["HT"], picks: {}, onPick: () => {} } });
    const chief = switchOf(row(h, "Chief"));
    expect(chief.filter((b) => b.off).map((b) => b.title)).toEqual(["Codex: not signed in", `my-script: ${PLAIN}`]);
    expect(chief.filter((b) => !b.off).map((b) => b.title)).toEqual(["Claude Code", "Claude Work", "OpenCode"]);
    // greyed, not disabled: Tab still reaches it, and a click says why
    expect(row(h, "Chief")).not.toContain('disabled=""');
    const coords = switchOf(row(h, "Coordinators"));
    expect(coords.filter((b) => b.off).map((b) => b.title)).toEqual(["Codex: not signed in", `my-script: ${PLAIN}`]);
    const ht = switchOf(row(h, "Hersir"));
    expect(ht.filter((b) => b.off).map((b) => b.title)).toEqual(["Codex: not signed in"]);
  });

  it("a click on a greyed CLI says why under its row and saves nothing", async () => {
    const onPick = vi.fn((_: RunsOn) => Promise.resolve());
    const { panel: p } = panel({ chief: { value: OPUS_HIGH, onPick } });
    const r = call(rowEl(p.els, "Chief").type, rowEl(p.els, "Chief").props);
    (button(r.els, "Codex: not signed in").props.onClick as () => void)();
    await settle();
    expect(onPick).not.toHaveBeenCalled();
    // the row's why (its third useState)
    expect(r.sets).toEqual([{ i: 2, v: "Codex: not signed in" }]);
    // drawn: a line under the row, which says it
    const h = opened({}, [null, null, false, "Codex: not signed in"]);
    expect(h).toContain('<tr class="rop-row with-why" data-who="Chief">');
    expect(h).toMatch(/<tr class="rop-row-why"><td><\/td><td [^>]*role="status"[^>]*>Codex: not signed in<\/td><\/tr>/);
  });

  it("gives a CLI that lists no models a text box for the model, its own default when empty, and no Reasoning without efforts", () => {
    const r = row(opened({ chief: { value: { cli: "oc", model: "big-pickle", effort: null }, onPick: () => Promise.resolve() } }), "Chief");
    const box = tagWith(r, 'aria-label="Chief: model"');
    expect(box).toMatch(/^<input /);
    for (const a of ['type="text"', 'value="big-pickle"', 'placeholder="OpenCode&#x27;s default"', 'title="OpenCode lists no models: type one, or leave it empty for its default"']) {
      expect(box).toContain(a);
    }
    expect(r).not.toContain("<select");
    expect(switchOf(r).filter((b) => b.pressed).map((b) => b.title)).toEqual(["OpenCode"]);
  });
});

describe("a change on a row saves at once (HT-123)", () => {
  /** The row `name` of the open panel, called: its elements and setters. */
  const rowCalled = (over: Partial<Props>, name: string) => {
    const { panel: p } = panel(over);
    const el = rowEl(p.els, name);
    return call(el.type, el.props);
  };
  const modelSelect = (els: El[]) => els.find((e) => typeof e.type === "function" && "mixed" in e.props)!;
  const reasoning = (els: El[], name: string) => els.find((e) => e.type === "select" && e.props["aria-label"] === `${name}: reasoning`)!;

  it("the Chief's row saves with the Chief's onPick: a model, an effort, another CLI; the trigger's line shows it at once", async () => {
    const onPick = vi.fn((_: RunsOn) => Promise.resolve());
    const over = { chief: { value: OPUS_HIGH, onPick } };
    let r = rowCalled(over, "Chief");
    (modelSelect(r.els).props.onPick as (m: string | null) => void)("sonnet");
    expect(onPick).toHaveBeenLastCalledWith({ cli: "claude_code", model: "sonnet", effort: "high" });
    // the row shows the change before the line is read back (its first useState)
    expect(r.sets).toContainEqual({ i: 0, v: { cli: "claude_code", model: "sonnet", effort: "high" } });
    // a model that takes no effort drops it; the CLI's own default is no model
    (modelSelect(r.els).props.onPick as (m: string | null) => void)("haiku");
    expect(onPick).toHaveBeenLastCalledWith({ cli: "claude_code", model: "haiku", effort: null });
    (modelSelect(r.els).props.onPick as (m: string | null) => void)(null);
    expect(onPick).toHaveBeenLastCalledWith({ cli: "claude_code", model: null, effort: "high" });
    r = rowCalled(over, "Chief");
    (reasoning(r.els, "Chief").props.onChange as (e: unknown) => void)({ target: { value: "max" } });
    expect(onPick).toHaveBeenLastCalledWith({ cli: "claude_code", model: "opus", effort: "max" });
    (reasoning(r.els, "Chief").props.onChange as (e: unknown) => void)({ target: { value: "" } });
    expect(onPick).toHaveBeenLastCalledWith({ cli: "claude_code", model: "opus", effort: null });
    // another Claude Code account keeps the model and effort; OpenCode starts on its own default
    r = rowCalled(over, "Chief");
    (button(r.els, "Claude Work").props.onClick as () => void)();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "cc2", model: "opus", effort: "high" });
    (button(r.els, "OpenCode").props.onClick as () => void)();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "oc", model: null, effort: null });
    // the CLI it is on already: nothing to save
    const n = onPick.mock.calls.length;
    (button(r.els, "Claude Code").props.onClick as () => void)();
    expect(onPick.mock.calls.length).toBe(n);
    await settle();
  });

  it("a model typed for a CLI that lists none saves on Enter or on leaving the box; empty is its own default", async () => {
    const onPick = vi.fn((_: RunsOn) => Promise.resolve());
    const r = rowCalled({ chief: { value: { cli: "oc", model: "big-pickle", effort: null }, onPick } }, "Chief");
    const typed = r.els.find((e) => typeof e.type === "function" && "onSave" in e.props)!;
    const enter = call(typed.type, typed.props, ["glm-5"]).els.find((e) => e.type === "input")!;
    const preventDefault = vi.fn();
    (enter.props.onKeyDown as (e: unknown) => void)({ key: "Enter", preventDefault });
    expect(preventDefault).toHaveBeenCalled();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "oc", model: "glm-5", effort: null });
    const empty = call(typed.type, typed.props, [""]).els.find((e) => e.type === "input")!;
    (empty.props.onBlur as () => void)();
    expect(onPick).toHaveBeenLastCalledWith({ cli: "oc", model: null, effort: null });
    // the same model again: nothing to save
    const n = onPick.mock.calls.length;
    const same = call(typed.type, typed.props, ["big-pickle"]).els.find((e) => e.type === "input")!;
    (same.props.onBlur as () => void)();
    expect(onPick.mock.calls.length).toBe(n);
    await settle();
  });

  it("the Coordinators' row saves with theirs (setCoordinatorsRunsOn), then reads every Coordinator's line again", async () => {
    const onPick = vi.fn((_: RunsOn) => Promise.resolve());
    data.reloads = [];
    const counts = [{ line: OPUS_MAX, n: 28 }, { line: SONNET_HIGH, n: 2 }];
    const r = rowCalled({ coordinators: { value: null, counts, onPick } }, "Coordinators");
    (modelSelect(r.els).props.onPick as (m: string | null) => void)("sonnet");
    await settle();
    // mixed: no effort to keep
    expect(onPick).toHaveBeenLastCalledWith({ cli: "claude_code", model: "sonnet", effort: null });
    expect(data.reloads).toEqual(["defaults", "own"]);
  });

  it("a Coordinator's row saves its own line with setCoordinatorRunsOn; Default saves null, back on the Coordinators' line", async () => {
    twoCoordinators();
    try {
      data.saved = [];
      data.reloads = [];
      const { panel: p } = panel();
      const ht = p.els.find((e) => typeof e.type === "function" && (e.props.c as CoordinatorState | undefined)?.key === "HT")!;
      const line = call(ht.type, ht.props).els[0]!;
      expect(line.props.name).toBe("HT Coordinator");
      expect(line.props.value).toEqual(SONNET_HIGH);
      const byDefault = line.props.byDefault as { line: RunsOn; on: boolean; pick: () => Promise<void> };
      expect(byDefault.line).toEqual(OPUS_MAX);
      expect(byDefault.on).toBe(false);
      await (line.props.onPick as (r: RunsOn) => Promise<void>)(OPUS_HIGH);
      await byDefault.pick();
      expect(data.saved).toEqual([["p-ht", OPUS_HIGH], ["p-ht", null]]);
      expect(data.reloads).toEqual(["own", "own"]);
      // its switch's Default calls that pick, and the row shows the Coordinators' line at once
      const r = call(line.type, line.props);
      (button(r.els, "Default").props.onClick as () => void)();
      await settle();
      expect(data.saved[data.saved.length - 1]).toEqual(["p-ht", null]);
      expect(r.sets).toContainEqual({ i: 0, v: OPUS_MAX });
      expect(r.sets).toContainEqual({ i: 1, v: true });
      // KADE's runs on Default: its Default is pressed already, and a click there saves nothing
      const kade = p.els.find((e) => typeof e.type === "function" && (e.props.c as CoordinatorState | undefined)?.key === "KADE")!;
      const kadeLine = call(kade.type, kade.props).els[0]!;
      expect((kadeLine.props.byDefault as { on: boolean }).on).toBe(true);
      const n = data.saved.length;
      (button(call(kadeLine.type, kadeLine.props).els, "Default").props.onClick as () => void)();
      expect(data.saved.length).toBe(n);
    } finally { data.coords = []; data.own = new Map(); }
  });

  it("a project's row picks for this message only; its default again is no pick, and Back to the project's default clears it", () => {
    const picked: [string, RunsOn | null][] = [];
    const projects: Named = { keys: ["HT"], picks: { HT: SONNET_HIGH }, onPick: (key, line) => { picked.push([key, line]); } };
    const { panel: p } = panel({ projects });
    const ht = rowEl(p.els, "Hersir");
    void (ht.props.onPick as (r: RunsOn) => Promise<void>)(SONNET_MEDIUM);
    void (ht.props.onPick as (r: RunsOn) => Promise<void>)(OPUS_HIGH);
    const r = call(ht.type, ht.props);
    (button(r.els, "Back to the project's default").props.onClick as () => void)();
    expect(picked).toEqual([["HT", SONNET_MEDIUM], ["HT", null], ["HT", null]]);
    // a project's row offers the CLIs a card's run may use
    expect((ht.props.clis as ChatCli[]).find((c) => c.id === "script")!.problem).toBeNull();
  });

  it("a refused change shows under the panel, and the row goes back to the line it had", async () => {
    const onPick = vi.fn((_: RunsOn) => Promise.reject("Coordinators: the chat runs on Claude Code only, not Codex"));
    const { panel: p } = panel({ coordinators: { value: OPUS_MAX, counts: [{ line: OPUS_MAX, n: 2 }], onPick } });
    const r = call(rowEl(p.els, "Coordinators").type, rowEl(p.els, "Coordinators").props);
    (modelSelect(r.els).props.onPick as (m: string | null) => void)("sonnet");
    await settle();
    expect(r.sets).toContainEqual({ i: 0, v: null });
    // the panel's error (its first useState)
    expect(p.sets).toContainEqual({ i: 0, v: "Coordinators: the chat runs on Claude Code only, not Codex" });
    expect(opened({}, ["x"])).toContain('<div class="rop-error" role="alert">x</div>');
  });
});

describe("the keyboard and the mouse (HT-123)", () => {
  it("opens with the focus on the Chief's CLI", () => {
    const { panel: p } = panel();
    const pressedBtn = { focus: vi.fn() };
    const asked: string[] = [];
    p.refs[0]!.current = {
      querySelector: (sel: string) => { asked.push(sel); return pressedBtn; },
      querySelectorAll: () => [],
    };
    (p.effects[0] as () => void)();
    expect(asked).toEqual([".rop-row-clis [aria-pressed=true]"]);
    expect(pressedBtn.focus).toHaveBeenCalled();
  });

  it("Esc closes it and gives the trigger the focus", () => {
    const { top, panel: p } = panel();
    const focus = vi.fn();
    top.refs[1]!.current = { focus };
    const dialog = p.els.find((e) => e.props.role === "dialog")!;
    const ev = { key: "Escape", preventDefault: vi.fn(), stopPropagation: vi.fn() };
    (dialog.props.onKeyDown as (e: unknown) => void)(ev);
    expect(top.sets).toContainEqual({ i: 0, v: false });
    expect(focus).toHaveBeenCalled();
    expect(ev.preventDefault).toHaveBeenCalled();
    expect(ev.stopPropagation).toHaveBeenCalled();
  });

  it("a click outside closes it; one inside doesn't", () => {
    const { top } = panel();
    const listeners = new Map<string, (e: unknown) => void>();
    vi.stubGlobal("window", {
      addEventListener: (t: string, f: (e: unknown) => void) => { listeners.set(t, f); },
      removeEventListener: (t: string) => { listeners.delete(t); },
    });
    try {
      const inside = {};
      top.refs[0]!.current = { contains: (n: unknown) => n === inside };
      const undo = (top.effects[0] as () => (() => void) | void)();
      listeners.get("mousedown")!({ target: inside });
      expect(top.sets).toEqual([]);
      listeners.get("mousedown")!({ target: {} });
      expect(top.sets).toEqual([{ i: 0, v: false }]);
      if (typeof undo === "function") undo();
      expect(listeners.has("mousedown")).toBe(false);
    } finally { vi.unstubAllGlobals(); }
  });

  it("Tab reaches every switch, select and box and stays in the panel: from the last to the first, Shift+Tab back", () => {
    const { panel: p } = panel();
    const [first, middle, last] = [{ focus: vi.fn() }, { focus: vi.fn() }, { focus: vi.fn() }];
    const asked: string[] = [];
    p.refs[0]!.current = { querySelectorAll: (sel: string) => { asked.push(sel); return [first, middle, last]; } };
    const dialog = p.els.find((e) => e.props.role === "dialog")!;
    const key = (shiftKey: boolean, active: unknown) => {
      vi.stubGlobal("document", { activeElement: active });
      const preventDefault = vi.fn();
      try { (dialog.props.onKeyDown as (e: unknown) => void)({ key: "Tab", shiftKey, preventDefault }); } finally { vi.unstubAllGlobals(); }
      return preventDefault.mock.calls.length > 0;
    };
    expect(key(false, last)).toBe(true);
    expect(first.focus).toHaveBeenCalled();
    expect(key(true, first)).toBe(true);
    expect(last.focus).toHaveBeenCalled();
    // in between, Tab goes on by itself
    expect(key(false, middle)).toBe(false);
    expect(middle.focus).not.toHaveBeenCalled();
    // every button, select and text box that isn't disabled
    expect(asked[0]).toBe("button:not(:disabled), select:not(:disabled), input:not(:disabled)");
    // and none is taken out of the order
    expect(opened()).not.toContain("tabindex");
  });
});

describe("the panel's words and picks (lib/runsOnPill.ts, lib/projectPicks.ts, HT-123)", () => {
  it("kindIn: a CLI's kind from Settings → Coding CLIs, Claude Code for the built-in one, else Other", () => {
    expect(kindIn("cc2", CLIS)).toBe("claude_code");
    expect(kindIn("oc", CLIS)).toBe("opencode");
    expect(kindIn("claude_code", [])).toBe("claude_code");
    expect(kindIn("", [])).toBe("claude_code");
    expect(kindIn(null, [])).toBe("claude_code");
    expect(kindIn("gone", CLIS)).toBe("other");
  });

  it("changesText: 1 change, 2 changes", () => {
    expect(changesText(1)).toBe("1 change");
    expect(changesText(2)).toBe("2 changes");
  });

  it("triggerTitle: what the Chief answers on, its CLI and effort, when a change applies, and the projects with a pick", () => {
    const base = "What the Chief answers on: Claude Code · Opus 5.5 · High. A change applies from the next message";
    expect(triggerTitle("Claude Code", OPUS_HIGH, MODELS)).toBe(base);
    expect(triggerTitle("Claude Code", OPUS_HIGH, MODELS, 1)).toBe(`${base}. 1 project of this request runs on a pick of its own`);
    expect(triggerTitle("Claude Code", OPUS_HIGH, MODELS, 3)).toBe(`${base}. 3 projects of this request run on a pick of their own`);
  });

  it("pickCli: the model kept on a CLI of the same kind, else that CLI's own default; the effort kept when that CLI takes it", () => {
    expect(pickCli(OPUS_HIGH, "cc2", CLIS)).toEqual({ cli: "cc2", model: "opus", effort: "high" });
    expect(pickCli(OPUS_HIGH, "oc", CLIS)).toEqual({ cli: "oc", model: null, effort: null });
    expect(pickCli(OPUS_MAX, "codex", CLIS)).toEqual({ cli: "codex", model: null, effort: "max" });
    expect(pickCli({ cli: "oc", model: "big-pickle", effort: null }, "claude_code", CLIS)).toEqual({ cli: "claude_code", model: null, effort: null });
    expect(pickCli(null, "cc2", CLIS)).toEqual({ cli: "cc2", model: null, effort: null });
  });

  it("namedRows: the projects named that are there and not archived, in the order named, each with its line and whether a pick differs", () => {
    const rows = namedRows(["KADE", "HT", "GONE", "OLD"], PROJECTS, { HT: SONNET_HIGH, KADE: SONNET_HIGH }, OPUS_HIGH);
    expect(rows).toEqual([
      { key: "KADE", project: PROJECTS[1], base: SONNET_HIGH, pick: SONNET_HIGH, changed: false },
      { key: "HT", project: PROJECTS[0], base: OPUS_HIGH, pick: SONNET_HIGH, changed: true },
    ]);
    // without the agents' line: Claude Code on its own default; a project's key in any case
    expect(namedRows(["HT"], [project("ht", "Hersir")], {}, undefined)).toEqual([
      { key: "HT", project: project("ht", "Hersir"), base: { cli: "claude_code", model: null, effort: null }, pick: undefined, changed: false },
    ]);
  });
});
