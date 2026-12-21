// HT-59 QA: the Coordinators' line in the chat's text box, showing coordinatorsRunsOn().line: every Coordinator on one line
// ("C Opus 5.5 · Max"), or "mixed" when they differ, its title then how many run on which. A change saves with
// setCoordinatorsRunsOn (not setChiefRunsOn) and shows at once; the Chief's change doesn't touch the Coordinators. Not in the
// phone app (isWebApp), where coordinators_runs_on isn't even asked, and not without a Coordinator. It follows a change made
// elsewhere because its read reloads on settings, agents and chats (lib/tables.ts READS).
// HT-123: the pills under the box became one trigger, "Chief · C Opus 5.5" (RunsOnPanel, the Composer's `runsOn`), on the
// right of the row with the @ hint (HT-97's place); the Coordinators' line is its panel's second row, "Coordinators", right
// after the Chief's, with its CLI switch, its model and Reasoning.
// As ChatComposerLayout.test.tsx: ChatThread is called as a function with plain stand-ins for React's hooks, and the elements
// it returns are rendered on the server. useData is mocked: a read whose promise carries `value` gives that value at once.
// The panel is drawn open by handing its first useState (open) true.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { DependencyList, EffectCallback, ReactElement } from "react";
import type { ChatCli, Member, RunsOn } from "../../types";
import { CAN_NOTHING } from "../../lib/clis";
import { READS } from "../../lib/tables";

type Coords = { line: RunsOn | null; counts: { line: RunsOn; n: number }[] };
const state = vi.hoisted(() => ({
  web: false,
  coords: null as unknown,
  asked: [] as string[],
  picked: [] as [string, unknown][],
  setData: [] as unknown[],
}));
/** A promise that useData's stand-in reads at once. */
const ready = <T,>(value: T) => Object.assign(Promise.resolve(value), { value });

vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  out.coordinatorsRunsOn = () => { state.asked.push("coordinators_runs_on"); return ready(state.coords); };
  out.setCoordinatorsRunsOn = (r: unknown) => { state.picked.push(["set_coordinators_runs_on", r]); return Promise.resolve(); };
  out.setChiefRunsOn = (r: unknown) => { state.picked.push(["set_chief_runs_on", r]); return Promise.resolve(); };
  return out;
});
vi.mock("../../lib/webApp", async (orig) => ({ ...(await orig<Record<string, unknown>>()), isWebApp: () => state.web }));
vi.mock("../../lib/useData", () => ({
  useData: (fetch: () => Promise<unknown> & { value?: unknown }) => {
    const p = fetch();
    return { data: p && "value" in p ? p.value : null, error: null, reload: () => {}, setData: (v: unknown) => { state.setData.push(v); } };
  },
}));
vi.mock("../../lib/modelList", () => ({ useModels: () => MODELS }));
// `states`: the values the next useState calls start with, in order (the panel's open, first), then their own.
const fake = vi.hoisted(() => ({ on: false, states: [] as unknown[] }));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = fake.states.length ? fake.states.shift() : init;
    return fake.on ? [typeof v === "function" ? (v as () => unknown)() : v, () => {}] : R.useState(v);
  }) as typeof R.useState;
  const useEffect = ((e: EffectCallback, d?: DependencyList) => (fake.on ? undefined : R.useEffect(e, d))) as typeof R.useEffect;
  const useLayoutEffect = ((e: EffectCallback, d?: DependencyList) => (fake.on ? undefined : R.useLayoutEffect(e, d))) as typeof R.useLayoutEffect;
  const useRef = ((init: unknown) => (fake.on ? { current: init } : R.useRef(init))) as typeof R.useRef;
  const useMemo = ((make: () => unknown, d: DependencyList) => (fake.on ? make() : R.useMemo(make, d))) as typeof R.useMemo;
  const useCallback = ((f: unknown, d: DependencyList) => (fake.on ? f : R.useCallback(f as () => void, d))) as typeof R.useCallback;
  const useImperativeHandle = ((ref: unknown, make: () => unknown, d?: DependencyList) => (fake.on ? undefined : R.useImperativeHandle(ref as never, make as never, d))) as typeof R.useImperativeHandle;
  const useSyncExternalStore = ((s: never, snap: () => unknown, server?: () => unknown) => (fake.on ? snap() : R.useSyncExternalStore(s, snap, server))) as typeof R.useSyncExternalStore;
  const hooks = { useState, useEffect, useLayoutEffect, useRef, useMemo, useCallback, useImperativeHandle, useSyncExternalStore };
  return { ...R, ...hooks, default: { ...R, ...hooks } };
});
vi.mock("@tanstack/react-virtual", () => ({
  useVirtualizer: () => ({ getVirtualItems: () => [], getTotalSize: () => 0, measureElement: () => {} }),
}));
vi.mock("./useChat", () => ({
  useChat: () => ({ messages: [], draft: "", tool: null, working: false, queue: [], error: null, setWorking: () => {} }),
}));

const E = ["low", "medium", "high", "xhigh", "max"];
const MODELS = [
  { value: "default", resolvedModel: "claude-opus-5-5", displayName: "Default (recommended)", description: "", supportsEffort: true, effortLevels: E },
  { value: "opus", resolvedModel: "claude-opus-5-5", displayName: "Opus", description: "", supportsEffort: true, effortLevels: E },
  { value: "sonnet", resolvedModel: "claude-sonnet-5-5", displayName: "Sonnet", description: "", supportsEffort: true, effortLevels: E },
  { value: "fable", resolvedModel: "claude-fable-5-2", displayName: "Fable", description: "", supportsEffort: true, effortLevels: ["low", "medium", "high"] },
];

const { ChatThread } = await import("./ChatThread");

const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "chief", status: "active", isLead: false,
  allowedTools: [], chatEnabled: true, adapter: "claude_code", model: "opus", effort: "high" } as unknown as Member;
const CLIS: ChatCli[] = [
  { id: "claude_code", name: "Claude Code", kind: "claude_code", can: CAN_NOTHING },
  { id: "cc2", name: "Claude 2", kind: "claude_code", can: CAN_NOTHING },
  { id: "codex", name: "Codex", kind: "codex", problem: "the chat runs on Claude Code only", can: CAN_NOTHING },
  { id: "aider", name: "Aider", kind: "other", problem: "the chat runs on Claude Code only", can: CAN_NOTHING },
];
const OPUS_MAX: RunsOn = { cli: "claude_code", model: "opus", effort: "max" };
const SONNET_HIGH: RunsOn = { cli: "claude_code", model: "sonnet", effort: "high" };

type El = { type: unknown; props: Record<string, unknown> };
const isEl = (x: unknown): x is El => !!x && typeof x === "object" && "type" in x && "props" in x;
function elements(node: unknown, out: El[] = []): El[] {
  if (Array.isArray(node)) node.forEach((n) => elements(n, out));
  else if (isEl(node)) { out.push(node); Object.values(node.props).forEach((v) => elements(v, out)); }
  return out;
}
const text = (h: string) => h.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();

type Line = { value: RunsOn | null; counts?: { line: RunsOn; n: number }[]; onPick: (r: RunsOn) => Promise<void> };
/** What the Composer hands the trigger: no project named. */
const NONE_NAMED = { keys: [] as string[], picks: {}, onPick: () => {} };

/** The chat's composer element for `coords` (what coordinators_runs_on answers), in the app or in the phone app. */
function composerFor(coords: Coords | null, web = false): El {
  state.coords = coords;
  state.web = web;
  state.asked = [];
  fake.on = true;
  try {
    const els = elements(ChatThread({ threadId: "c1", agent: lead } as never));
    return els.find((e) => typeof e.type === "function" && "runsOn" in e.props)!;
  } finally { fake.on = false; }
}
/** The trigger the composer draws under its box (RunsOnPanel), with no project named. */
const panelOf = (c: El) => (c.props.runsOn as (p: typeof NONE_NAMED) => El)(NONE_NAMED);
/** The Coordinators' line the trigger gets, or null. */
const coordsOf = (c: El) => panelOf(c).props.coordinators as Line | null;
/** The trigger with its panel open, the CLIs filled in, rendered. */
function opened(c: El): string {
  const p = panelOf(c);
  fake.states = [true];
  try { return renderToStaticMarkup({ ...(p as object), props: { ...p.props, clis: CLIS } } as ReactElement); } finally { fake.states = []; }
}
/** The composer rendered, its trigger closed. */
function page(c: El): string {
  const Composer = c.type as (p: Record<string, unknown>) => ReactElement;
  return renderToStaticMarkup(<Composer {...c.props} />);
}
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
/** What the select named `label` shows. */
const chosen = (h: string, label: string) => options(h, label).filter(([, on]) => on).map(([t]) => t);
/** The CLI switch's buttons in `h` that are pressed, by their titles. */
const pressed = (h: string) => [...h.matchAll(/<button [^>]*aria-pressed="true"[^>]*>/g)].map((m) => /title="([^"]*)"/.exec(m[0])?.[1] ?? "");

describe("the Coordinators' row in the panel of the chat's one trigger (HT-59, HT-123)", () => {
  it("reads C Opus 5.5 · Max with every Coordinator on one line, right after the Chief's row; the trigger sits under the box right of the @ hint (HT-97)", () => {
    const c = composerFor({ line: OPUS_MAX, counts: [{ line: OPUS_MAX, n: 30 }] });
    expect(state.asked).toEqual(["coordinators_runs_on"]);
    const coords = coordsOf(c)!;
    expect(coords.value).toEqual(OPUS_MAX);
    expect(coords.counts).toEqual([{ line: OPUS_MAX, n: 30 }]);
    // the Chief's line is its own
    expect((panelOf(c).props.chief as Line).value).toEqual({ cli: "claude_code", model: "opus", effort: "high" });

    const h = opened(c);
    expect(rowNames(h)).toEqual(["Chief", "Coordinators"]);
    const r = row(h, "Coordinators");
    expect(r).toContain('<span class="rop-row-who">Coordinators</span>');
    expect(r).not.toContain("rop-row-mixed");
    expect(r).toContain('title="What every Coordinator answers on. A change applies from its next turn"');
    expect(pressed(r)).toEqual(["Claude Code"]);
    expect(chosen(r, "Coordinators: model")).toEqual(["Opus 5.5"]);
    expect(chosen(r, "Coordinators: reasoning")).toEqual(["Max"]);

    const p = page(c);
    const send = p.indexOf('aria-label="Send"');
    const foot = p.indexOf('<div class="composer-foot">');
    const hint = p.indexOf('<div class="composer-hint">');
    const pills = p.indexOf('<div class="composer-pills">');
    const trigger = p.indexOf('<div class="runs-on-trigger" data-who="chief">');
    expect(send).toBeLessThan(foot);
    expect(hint).toBeGreaterThan(foot);
    expect(pills).toBeGreaterThan(hint);
    expect(trigger).toBeGreaterThan(pills);
    expect(p.match(/class="runs-on-trigger"/g)).toHaveLength(1);
    // one trigger, no pills: not the Coordinators' nor the Chief's
    expect(p).not.toContain("runs-on-pill");
    // under the box, not in the box's row with + and Send
    const boxRow = p.slice(p.indexOf('<div class="composer-input composer-actions">'), foot);
    expect(boxRow).not.toContain("runs-on");
  });

  it("reads Extra high for xhigh, as every Coordinator runs on Opus 5.5 at xhigh since HT-97", () => {
    const alias: RunsOn = { cli: "claude_code", model: "opus", effort: "xhigh" };
    const r = row(opened(composerFor({ line: alias, counts: [{ line: alias, n: 30 }] })), "Coordinators");
    expect(chosen(r, "Coordinators: model")).toEqual(["Opus 5.5"]);
    expect(chosen(r, "Coordinators: reasoning")).toEqual(["Extra high"]);
    // and in the title when they differ, by the full id too
    const xhigh: RunsOn = { cli: "claude_code", model: "claude-opus-5-5", effort: "xhigh" };
    const mixed = row(opened(composerFor({ line: null, counts: [{ line: xhigh, n: 28 }, { line: SONNET_HIGH, n: 2 }] })), "Coordinators");
    expect(mixed).toContain('title="28 on Opus 5.5 · Extra high, 2 on Sonnet 5.5 · High"');
    expect(text(mixed)).not.toMatch(/xhigh/i);
  });

  it("reads Fable 5.2 for a line on Fable, by its full id or Claude Code's alias", () => {
    for (const model of ["claude-fable-5-2", "fable"]) {
      const fable: RunsOn = { cli: "claude_code", model, effort: "high" };
      const r = row(opened(composerFor({ line: fable, counts: [{ line: fable, n: 30 }] })), "Coordinators");
      expect(chosen(r, "Coordinators: model")).toEqual(["Fable 5.2"]);
      expect(chosen(r, "Coordinators: reasoning")).toEqual(["High"]);
    }
    const fable: RunsOn = { cli: "claude_code", model: "claude-fable-5-2", effort: "high" };
    const mixed = row(opened(composerFor({ line: null, counts: [{ line: OPUS_MAX, n: 28 }, { line: fable, n: 2 }] })), "Coordinators");
    expect(mixed).toContain('title="28 on Opus 5.5 · Max, 2 on Fable 5.2 · High"');
  });

  it("says mixed when they differ, its name's title how many run on which; no CLI pressed and its selects say mixed", () => {
    const c = composerFor({ line: null, counts: [{ line: OPUS_MAX, n: 28 }, { line: SONNET_HIGH, n: 2 }] });
    expect(coordsOf(c)!.value).toBeNull();
    const r = row(opened(c), "Coordinators");
    expect(r).toContain('<span class="rop-row-who">Coordinators</span><span class="rop-row-mixed">mixed</span>');
    expect(r).toContain('title="28 on Opus 5.5 · Max, 2 on Sonnet 5.5 · High"');
    expect(pressed(r)).toEqual([]);
    expect(chosen(r, "Coordinators: model")).toEqual(["mixed"]);
    expect(chosen(r, "Coordinators: reasoning")).toEqual(["mixed"]);
  });

  it("a change saves with setCoordinatorsRunsOn and shows at once for all of them; the Chief's row saves with setChiefRunsOn", async () => {
    const c = composerFor({ line: null, counts: [{ line: OPUS_MAX, n: 28 }, { line: SONNET_HIGH, n: 2 }] });
    state.picked = [];
    state.setData = [];
    const pick: RunsOn = { cli: "cc2", model: "sonnet", effort: "high" };
    await coordsOf(c)!.onPick(pick);
    expect(state.picked).toEqual([["set_coordinators_runs_on", pick]]);
    expect(state.setData).toEqual([{ line: pick, counts: [{ line: pick, n: 30 }] }]);
    // and the Chief's change doesn't touch the Coordinators
    state.picked = [];
    await (panelOf(c).props.chief as Line).onPick(OPUS_MAX);
    expect(state.picked).toEqual([["set_chief_runs_on", OPUS_MAX]]);
  });

  it("isn't in the phone app, which doesn't ask for it, nor without a Coordinator", () => {
    const web = composerFor({ line: OPUS_MAX, counts: [{ line: OPUS_MAX, n: 30 }] }, true);
    expect(coordsOf(web)).toBeNull();
    expect(panelOf(web).props.web).toBe(true);
    expect(state.asked).toEqual([]);
    expect(rowNames(opened(web))).toEqual(["Chief"]);
    expect(page(web).match(/class="runs-on-trigger"/g)).toHaveLength(1);
    // no Coordinators: the coordinators line and no counts
    expect(coordsOf(composerFor({ line: OPUS_MAX, counts: [] }))).toBeNull();
    // not read yet
    expect(coordsOf(composerFor(null))).toBeNull();
  });

  it("follows a change made elsewhere: its read reloads when a setting, an agent or a chat changes", () => {
    // Settings → Defaults (settings), a Coordinator's own form (actors), a conversation's own Runs on (chat_threads)
    expect(READS.coordinators_runs_on).toEqual(["chat_threads", "actors", "settings"]);
  });
});
