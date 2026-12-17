// HT-59 QA: the Coordinators' pill in the chat's text box. Beside the Chief's pill (left of it; HT-97: both under the box, on
// the right of the row with the @ hint, none in the box's row with + and Send), a second RunsOnPill with who "Coordinators",
// showing coordinatorsRunsOn().line:
// "Coordinators · C Opus 5.5 · Max", or "Coordinators · mixed" when they differ, its title then how many run on which. A pick
// saves with setCoordinatorsRunsOn (not setChiefRunsOn) and shows at once; the Chief's pick doesn't touch the Coordinators.
// Not in the phone app (isWebApp), where coordinators_runs_on isn't even asked, and not without a Coordinator. It follows a
// change made elsewhere because its read reloads on settings, agents and chats (lib/tables.ts READS).
// As ChatComposerLayout.test.tsx: ChatThread is called as a function with plain stand-ins for React's hooks, and the elements
// it returns are rendered on the server. useData is mocked: a read whose promise carries `value` gives that value at once.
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
const fake = vi.hoisted(() => ({ on: false }));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => (fake.on ? [typeof init === "function" ? (init as () => unknown)() : init, () => {}] : R.useState(init))) as typeof R.useState;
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

/** The chat's composer element for `coords` (what coordinators_runs_on answers), in the app or in the phone app. */
function composerFor(coords: Coords | null, web = false): El {
  state.coords = coords;
  state.web = web;
  state.asked = [];
  fake.on = true;
  try {
    const els = elements(ChatThread({ threadId: "c1", agent: lead } as never));
    return els.find((e) => typeof e.type === "function" && "picker" in e.props)!;
  } finally { fake.on = false; }
}
/** A pill element with the CLIs filled in, rendered. */
const render = (pill: El) => renderToStaticMarkup({ ...(pill as object), props: { ...pill.props, clis: CLIS } } as ReactElement);
/** The composer rendered, both pills with the CLIs filled in. */
function page(c: El): string {
  const withClis = (p: unknown) => (isEl(p) ? ({ ...(p as object), props: { ...p.props, clis: CLIS } }) : p);
  const Composer = c.type as (p: Record<string, unknown>) => ReactElement;
  return renderToStaticMarkup(<Composer {...c.props} picker={withClis(c.props.picker)} coordinators={withClis(c.props.coordinators)} />);
}

describe("the Coordinators' pill in the chat's text box (HT-59)", () => {
  it("reads Coordinators · C Opus 5.5 · Max with every Coordinator on one line, left of the Chief's pill, both under the box right of the @ hint (HT-97)", () => {
    const c = composerFor({ line: OPUS_MAX, counts: [{ line: OPUS_MAX, n: 30 }] });
    expect(state.asked).toEqual(["coordinators_runs_on"]);
    const pill = c.props.coordinators as El;
    expect(isEl(pill)).toBe(true);
    expect(pill.props.who).toBe("Coordinators");
    expect(pill.props.value).toEqual(OPUS_MAX);
    expect(text(render(pill))).toBe("Coordinators · C Opus 5.5 · Max");
    // the Chief's pill keeps its own line and no who
    expect((c.props.picker as El).props.who).toBe("");

    const h = page(c);
    const coords = h.indexOf('<div class="runs-on-pill" data-who="Coordinators">');
    const chief = h.indexOf('<div class="runs-on-pill" data-who="chief">');
    const send = h.indexOf('aria-label="Send"');
    const foot = h.indexOf('<div class="composer-foot">');
    const hint = h.indexOf('<div class="composer-hint">');
    const pills = h.indexOf('<div class="composer-pills">');
    expect(send).toBeLessThan(foot);
    expect(hint).toBeGreaterThan(foot);
    expect(pills).toBeGreaterThan(hint);
    expect(coords).toBeGreaterThan(pills);
    expect(chief).toBeGreaterThan(coords);
    expect(h.match(/class="runs-on-pill"/g)).toHaveLength(2);
    // under the box, not in the box's row with + and Send
    const row = h.slice(h.indexOf('<div class="composer-input composer-actions">'), foot);
    expect(row).not.toContain("runs-on");
  });

  it("reads Extra high for xhigh, as every Coordinator runs on Opus 5.5 at xhigh since HT-97", () => {
    const xhigh: RunsOn = { cli: "claude_code", model: "claude-opus-5-5", effort: "xhigh" };
    const c = composerFor({ line: xhigh, counts: [{ line: xhigh, n: 30 }] });
    expect(text(render(c.props.coordinators as El))).toBe("Coordinators · C Opus 5.5 · Extra high");
    // the alias reads the same
    const alias: RunsOn = { cli: "claude_code", model: "opus", effort: "xhigh" };
    expect(text(render(composerFor({ line: alias, counts: [{ line: alias, n: 30 }] }).props.coordinators as El))).toBe("Coordinators · C Opus 5.5 · Extra high");
    // and in the title when they differ
    const mixed = render(composerFor({ line: null, counts: [{ line: xhigh, n: 28 }, { line: SONNET_HIGH, n: 2 }] }).props.coordinators as El);
    expect(mixed).toContain('title="28 on Opus 5.5 · Extra high, 2 on Sonnet 5.5 · High"');
    expect(mixed).not.toMatch(/xhigh/i);
  });

  it("reads Fable 5.2 for a line on Fable, by its full id or Claude Code's alias", () => {
    for (const model of ["claude-fable-5-2", "fable"]) {
      const fable: RunsOn = { cli: "claude_code", model, effort: "high" };
      const c = composerFor({ line: fable, counts: [{ line: fable, n: 30 }] });
      expect(text(render(c.props.coordinators as El))).toBe("Coordinators · C Fable 5.2 · High");
    }
    const fable: RunsOn = { cli: "claude_code", model: "claude-fable-5-2", effort: "high" };
    const mixed = render(composerFor({ line: null, counts: [{ line: OPUS_MAX, n: 28 }, { line: fable, n: 2 }] }).props.coordinators as El);
    expect(mixed).toContain('title="28 on Opus 5.5 · Max, 2 on Fable 5.2 · High"');
  });

  it("reads Coordinators · mixed when they differ, its title how many run on which", () => {
    const c = composerFor({ line: null, counts: [{ line: OPUS_MAX, n: 28 }, { line: SONNET_HIGH, n: 2 }] });
    const h = render(c.props.coordinators as El);
    expect(text(h)).toBe("Coordinators · mixed");
    expect(h).toContain('title="28 on Opus 5.5 · Max, 2 on Sonnet 5.5 · High"');
  });

  it("a pick saves with setCoordinatorsRunsOn and shows at once for all of them; the Chief's line stays", async () => {
    const c = composerFor({ line: null, counts: [{ line: OPUS_MAX, n: 28 }, { line: SONNET_HIGH, n: 2 }] });
    state.picked = [];
    state.setData = [];
    const pick: RunsOn = { cli: "cc2", model: "sonnet", effort: "high" };
    await ((c.props.coordinators as El).props.onPick as (r: RunsOn) => Promise<void>)(pick);
    expect(state.picked).toEqual([["set_coordinators_runs_on", pick]]);
    expect(state.setData).toEqual([{ line: pick, counts: [{ line: pick, n: 30 }] }]);
    // and the Chief's pick doesn't touch the Coordinators
    state.picked = [];
    await ((c.props.picker as El).props.onPick as (r: RunsOn) => Promise<void>)(OPUS_MAX);
    expect(state.picked).toEqual([["set_chief_runs_on", OPUS_MAX]]);
  });

  it("isn't in the phone app, which doesn't ask for it, nor without a Coordinator", () => {
    const web = composerFor({ line: OPUS_MAX, counts: [{ line: OPUS_MAX, n: 30 }] }, true);
    expect(web.props.coordinators).toBeNull();
    expect(state.asked).toEqual([]);
    expect(isEl(web.props.picker)).toBe(true);
    expect(page(web).match(/class="runs-on-pill"/g)).toHaveLength(1);
    // no Coordinators: the coordinators line and no counts
    expect(composerFor({ line: OPUS_MAX, counts: [] }).props.coordinators).toBeNull();
    // not read yet
    expect(composerFor(null).props.coordinators).toBeNull();
  });

  it("follows a change made elsewhere: its read reloads when a setting, an agent or a chat changes", () => {
    // Settings → Defaults (settings), a Coordinator's own form (actors), a conversation's own Runs on (chat_threads)
    expect(READS.coordinators_runs_on).toEqual(["chat_threads", "actors", "settings"]);
  });
});
