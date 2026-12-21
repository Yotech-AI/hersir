// HT-14 QA: Ask the Chief for a card. No New task form any more: the Chief makes cards (its create_task tool), and "Ask the
// Chief for a card" on a project's tasks (TasksSearchKeep.test.tsx) and on its page opens the chat with `@<project key> `
// typed in its text box, the cursor after it; without a project the chat opens with nothing typed. The text waits in
// lib/askChief until the chat's text box (ChatThread's Composer) takes it when it is drawn; once taken, the next chat
// opens empty again. ProjectPage and the Composer are called as functions with plain stand-ins for React's hooks (as in
// components/chat/ChatComposerLayout.test.tsx); their effects are kept and run by the test. The api, the router, the
// drawers and the data hooks are fakes.
import { afterEach, describe, expect, it, vi } from "vitest";
import type { DependencyList, EffectCallback } from "react";
import type { Member, Project } from "../types";

const fake = vi.hoisted(() => ({ on: false, effects: [] as (() => unknown)[], went: [] as unknown[], PROJECT: Symbol("project") }));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    if (!fake.on) return R.useState(init);
    return [typeof init === "function" ? (init as () => unknown)() : init, () => {}];
  }) as typeof R.useState;
  const useEffect = ((effect: EffectCallback, deps?: DependencyList) => (fake.on ? void fake.effects.push(effect) : R.useEffect(effect, deps))) as typeof R.useEffect;
  const useLayoutEffect = ((effect: EffectCallback, deps?: DependencyList) => (fake.on ? undefined : R.useLayoutEffect(effect, deps))) as typeof R.useLayoutEffect;
  const useRef = ((init: unknown) => (fake.on ? { current: init } : R.useRef(init))) as typeof R.useRef;
  const useMemo = ((make: () => unknown, deps: DependencyList) => (fake.on ? make() : R.useMemo(make, deps))) as typeof R.useMemo;
  const useCallback = ((f: unknown, deps: DependencyList) => (fake.on ? f : R.useCallback(f as () => void, deps))) as typeof R.useCallback;
  const useImperativeHandle = ((ref: unknown, make: () => unknown, deps?: DependencyList) => (fake.on ? undefined : R.useImperativeHandle(ref as never, make as never, deps))) as typeof R.useImperativeHandle;
  const useSyncExternalStore = ((subscribe: never, snapshot: () => unknown, server?: () => unknown) => (fake.on ? snapshot() : R.useSyncExternalStore(subscribe, snapshot, server))) as typeof R.useSyncExternalStore;
  const hooks = { useState, useEffect, useLayoutEffect, useRef, useMemo, useCallback, useImperativeHandle, useSyncExternalStore };
  return { ...R, ...hooks, default: { ...R, ...hooks } };
});
// the api: every call waits for ever, but the project page's project, which the data hook hands over at once
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return { ...out, getProject: () => fake.PROJECT, listDocs: () => [], listTeams: () => [] };
});
vi.mock("./useData", () => ({
  useData: (load: () => unknown) => {
    const got = load();
    return { data: got === fake.PROJECT ? project : got instanceof Promise ? null : got, error: null, reload: () => {}, setData: () => {} };
  },
}));
vi.mock("./drawers", () => ({ useDrawer: () => () => {} }));
vi.mock("../router", async (orig) => ({ ...(await orig<typeof import("../router")>()), go: (r: unknown) => { fake.went.push(r); } }));
vi.mock("@tanstack/react-virtual", () => ({
  useVirtualizer: () => ({ getVirtualItems: () => [], getTotalSize: () => 0, measureElement: () => {} }),
}));
vi.mock("../components/chat/useChat", () => ({
  useChat: () => ({ messages: [], draft: "", tool: null, working: false, queue: [], error: null, setWorking: () => {} }),
}));

const project: Project = {
  id: "p-kade", number: "P-1", key: "KADE", name: "Kade portal", status: "active", defaultBranch: "main", openTasks: 3, doneTasks: 1, updatedAt: 0,
  aiCostUsdMicros: 0, aiUnknownCostRuns: 0, worktreeCopy: [], worktreeInstall: false, goalMd: "Ship the portal.",
  screenshots: { on: true, sizes: [], bothThemes: false, fullPage: false }, previewCommand: null, previewStartSecs: 120,
};

const { ASK_CHIEF_FOR_CARD, askChiefForCard, askChiefText, clearTyped, peekTyped } = await import("./askChief");
const { ProjectPage } = await import("../pages/ProjectPage");
const { ChatThread } = await import("../components/chat/ChatThread");

// A tree of elements: what a component returned, with the elements in its props (children, the text box) too.
type El = { type: unknown; props: Record<string, unknown> };
const isEl = (x: unknown): x is El => !!x && typeof x === "object" && "type" in x && "props" in x;
function elements(node: unknown, out: El[] = []): El[] {
  if (Array.isArray(node)) node.forEach((n) => elements(n, out));
  else if (isEl(node)) { out.push(node); Object.values(node.props).forEach((v) => elements(v, out)); }
  return out;
}
/** `component` called as a function with the stand-ins; its effects are kept in fake.effects, not run. */
function call<P>(component: (p: P) => unknown, props: P): El[] {
  fake.on = true;
  try { return elements(component(props)); } finally { fake.on = false; }
}
const runEffects = () => { for (const f of fake.effects.splice(0)) f(); };
const text = (e: El): string => [e.props.children].flat(Infinity).filter((c) => typeof c === "string").join("");

afterEach(() => { clearTyped(); fake.went = []; fake.effects = []; });

describe("lib/askChief", () => {
  it("says 'Ask the Chief for a card', word for word", () => {
    expect(ASK_CHIEF_FOR_CARD).toBe("Ask the Chief for a card");
  });

  it("types `@<project key> ` for a project, nothing without one", () => {
    expect(askChiefText("KADE")).toBe("@KADE ");
    expect(askChiefText("HT")).toBe("@HT ");
    for (const none of [undefined, null, ""]) expect(askChiefText(none)).toBe("");
  });

  it("opens the chat (#/chat) with the project's text waiting for the text box, until it is taken", () => {
    askChiefForCard("KADE");
    expect(fake.went).toEqual([{ page: "chat" }]);
    expect(peekTyped()).toBe("@KADE ");
    expect(peekTyped()).toBe("@KADE ");
    clearTyped();
    expect(peekTyped()).toBeNull();
  });

  it("without a project opens the chat with nothing typed, and drops what an earlier ask left waiting", () => {
    askChiefForCard("KADE");
    askChiefForCard(null);
    expect(fake.went).toEqual([{ page: "chat" }, { page: "chat" }]);
    expect(peekTyped()).toBeNull();
    askChiefForCard("HT");
    askChiefForCard("KADE");
    expect(peekTyped()).toBe("@KADE ");
  });
});

// HT-80: a project's page opens on its Coordinator's conversation; Ask the Chief for a card is on its Overview,
// #/project/<id>/overview.
describe("a project's page", () => {
  const ask = () => call(ProjectPage, { id: "p-kade", view: "overview" }).filter((e) => e.type === "button" && text(e) === ASK_CHIEF_FOR_CARD);

  it("has one quiet line, Ask the Chief for a card, before Open tasks, and no New task", () => {
    const all = call(ProjectPage, { id: "p-kade", view: "overview" });
    expect(ask()).toHaveLength(1);
    expect(ask()[0]!.props.className).toBe("link");
    const actions = all.find((e) => e.props.className === "actions")!;
    const kids = [actions.props.children].flat().filter(isEl);
    expect(kids[0]!.props.children).toBe(ASK_CHIEF_FOR_CARD);
    expect(text(kids[1]!)).toContain("Open tasks");
    expect(all.filter((e) => /New task/.test(text(e)))).toEqual([]);
  });

  it("opens the chat with '@KADE ' typed", () => {
    (ask()[0]!.props.onClick as () => void)();
    expect(fake.went).toEqual([{ page: "chat" }]);
    expect(peekTyped()).toBe("@KADE ");
  });
});

describe("the chat's text box", () => {
  const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: true,
    allowedTools: [], chatEnabled: true } as Member;
  // HT-123: the Chief chat's Composer is the one with the trigger under its box (`runsOn`)
  const composerEl = call(ChatThread, { threadId: "c1", agent: lead }).find((e) => typeof e.type === "function" && "runsOn" in e.props)!;
  fake.effects = [];
  const Composer = composerEl.type as (p: Record<string, unknown>) => unknown;
  /** The Composer drawn with `over`: its text box (the Markdown editor named Message the Chief). */
  const box = (over: Record<string, unknown> = {}) => {
    const all = call(Composer, { ...composerEl.props, ...over });
    const found = all.filter((e) => e.props.ariaLabel === "Message the Chief");
    expect(found).toHaveLength(1);
    return found[0]!.props as { value: string; autoFocus?: boolean };
  };

  it("starts with '@KADE ' after Ask the Chief for a card on KADE, the cursor in it (autoFocus puts it at the end)", () => {
    askChiefForCard("KADE");
    const b = box();
    expect(b.value).toBe("@KADE ");
    expect(b.autoFocus).toBe(true);
  });

  it("takes the text once: after it is drawn the next chat opens empty, with no focus asked", () => {
    askChiefForCard("KADE");
    expect(box().value).toBe("@KADE ");
    runEffects();
    expect(peekTyped()).toBeNull();
    const again = box();
    expect(again.value).toBe("");
    expect(again.autoFocus).toBe(false);
  });

  it("starts empty when nothing was asked, or the ask named no project", () => {
    expect(box().value).toBe("");
    askChiefForCard(undefined);
    const b = box();
    expect(b.value).toBe("");
    expect(b.autoFocus).toBe(false);
  });

  it("keeps the text but asks no focus while it is off (disabled)", () => {
    askChiefForCard("KADE");
    const b = box({ disabled: true });
    expect(b.value).toBe("@KADE ");
    expect(b.autoFocus).toBe(false);
  });
});
