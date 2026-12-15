// HT-48 QA: the Coordinators on screen, as the window draws them (React renders the real components into the small stand-in
// DOM of ChatProjects.test.tsx):
// - the head over a Coordinator's answer in the main chat (ChatMessage.tsx MessageGroup): its project's colour dot and "HT
//   Coordinator"; a click opens its conversation as a side panel tab. The Chief's own answers have none;
// - the Projects tab (ChatProjects.tsx): under HT's block's head, "Coordinator idle", "Coordinator working on: <the request's
//   first line>" or "Coordinator waits for you" (gold, class waits), changing without a reload (the chat's notice and a
//   write's), and Open, which shows its conversation in a side panel tab;
// - its conversation (CoordinatorChat.tsx): the tab "HT Coordinator"; its thread's messages and tool rows; a text box that
//   writes to HT's Coordinator directly (messageCoordinator); Stop while it works, which stops its turn (stopChat on its
//   thread), with the line the Chief's answer has (HT-61): what it does and for how long ("Running Bash · 8 s · 1 min 3 s in all").
// The api, useData (reads again on write() and reload()), useLiveRuns, useChat, the clock and the text box are mocked;
// lib/coordinators.ts, lib/chat.ts and lib/chatSide.ts are the real ones.
import { act } from "react";
import { beforeEach, afterEach, describe, expect, it, vi } from "vitest";
import type { ChatMessage, CoordinatorState, ProjectStatus } from "../../types";

// ---- a stand-in DOM, as much of it as React DOM uses (from ChatCard.test.tsx) ----
const HTML = "http://www.w3.org/1999/xhtml";
type Listener = { f: (e: unknown) => void; capture: boolean };
class FakeNode {
  childNodes: FakeNode[] = [];
  parentNode: FakeNode | null = null;
  attrs = new Map<string, string>();
  listeners = new Map<string, Listener[]>();
  style: Record<string, unknown> = { setProperty(k: string, v: string) { (this as Record<string, unknown>)[k] = v; }, removeProperty() {} };
  nodeValue: string | null = null;
  dataset: Record<string, string> = {};
  declare value?: string;
  declare type?: string;
  declare disabled?: boolean;
  constructor(public nodeType: number, public nodeName: string, public ownerDocument: FakeNode | null, public namespaceURI = HTML) {}
  get tagName() { return this.nodeName; }
  get firstChild(): FakeNode | null { return this.childNodes[0] ?? null; }
  get lastChild(): FakeNode | null { return this.childNodes[this.childNodes.length - 1] ?? null; }
  get nextSibling(): FakeNode | null { const p = this.parentNode; return p ? p.childNodes[p.childNodes.indexOf(this) + 1] ?? null : null; }
  get textContent(): string { return this.nodeType === 3 ? this.nodeValue ?? "" : this.childNodes.map((c) => c.textContent).join(""); }
  set textContent(t: string) {
    for (const c of this.childNodes) c.parentNode = null;
    this.childNodes = [];
    if (t) this.appendChild(doc.createTextNode(t));
  }
  appendChild(c: FakeNode) { return this.insertBefore(c, null); }
  insertBefore(c: FakeNode, ref: FakeNode | null) {
    c.parentNode?.removeChild(c);
    const i = ref ? this.childNodes.indexOf(ref) : -1;
    if (i < 0) this.childNodes.push(c); else this.childNodes.splice(i, 0, c);
    c.parentNode = this;
    return c;
  }
  removeChild(c: FakeNode) { this.childNodes.splice(this.childNodes.indexOf(c), 1); c.parentNode = null; return c; }
  setAttribute(k: string, v: unknown) { this.attrs.set(k, String(v)); }
  setAttributeNS(_ns: string, k: string, v: unknown) { this.attrs.set(k, String(v)); }
  removeAttribute(k: string) { this.attrs.delete(k); }
  removeAttributeNS(_ns: string, k: string) { this.attrs.delete(k); }
  getAttribute(k: string) { return this.attrs.get(k) ?? null; }
  hasAttribute(k: string) { return this.attrs.has(k); }
  addEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    const capture = typeof opt === "boolean" ? opt : !!opt?.capture;
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), { f, capture }]);
  }
  removeEventListener(type: string, f: (e: unknown) => void) { this.listeners.set(type, (this.listeners.get(type) ?? []).filter((l) => l.f !== f)); }
  contains(n: FakeNode | null) { for (let x = n; x; x = x.parentNode) if (x === this) return true; return false; }
  closest() { return null; }
  scrollIntoView() {}
  focus() {}
  blur() {}
  getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0 }; }
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
  getElementById(id: string) { return this.all().find((n) => n.getAttribute("id") === id) ?? null; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
(doc as unknown as { oninput: null }).oninput = null;
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1, addEventListener() {}, removeEventListener() {},
  matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }) };
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, hidden: false });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
vi.stubGlobal("requestAnimationFrame", (f: () => void) => { f(); return 0; });
vi.stubGlobal("CSS", { escape: (s: string) => s });
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

function fire(target: FakeNode, type: string) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
}

// ---- the backend as it is now ----
const NOW = 1_797_069_600_000;
const COLOR = "#4f8cff";
const api = vi.hoisted(() => ({
  coordinators: [] as CoordinatorState[], status: [] as ProjectStatus[], calls: [] as unknown[][],
  chatChanged: new Set<() => void>(), sendFails: null as string | null,
  // HT-71: the files each messageCoordinator got, and what its pill reads
  files: [] as unknown[], threadLine: null as null | { cli: string; model?: string | null; effort?: string | null },
  // HT-97: the coordinators line of Settings → Defaults (Opus 5.5 · Max when null)
  coordsLine: null as null | { cli: string; model?: string | null; effort?: string | null },
}));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  out.coordinators = async () => api.coordinators.map((c) => ({ ...c }));
  out.statusBar = async () => api.status.map((s) => ({ ...s }));
  out.listTasks = async () => [];
  out.listTeams = async () => [{ id: "team1", name: "Software" }];
  out.getTeam = async () => ({ id: "team1", name: "Software", labels: [], states: [], members: [] });
  out.workBetween = async () => ({ runs: 0, timeMs: 0, inputTokens: 0, outputTokens: 0 });
  out.onChatChanged = (cb: () => void) => { api.chatChanged.add(cb); return Promise.resolve(() => { api.chatChanged.delete(cb); }); };
  out.messageCoordinator = async (projectId: string, text: string, files?: string[]) => {
    api.calls.push(["messageCoordinator", projectId, text]);
    api.files.push(files);
    if (api.sendFails) throw new Error(api.sendFails);
    return "c-ht";
  };
  out.stopChat = async (threadId: string) => { api.calls.push(["stopChat", threadId]); };
  // HT-71: its pill: the thread's line, the coordinators line (Settings → Defaults), the CLIs, the models, and a pick
  const OPUS_MAX = { cli: "claude_code", model: "opus", effort: "max" };
  out.threadRunsOn = async () => api.threadLine ?? OPUS_MAX;
  out.runsOnDefaults = async () => ({ chief: { cli: "claude_code", model: "opus", effort: "high" }, coordinators: api.coordsLine ?? OPUS_MAX, agents: OPUS_MAX });
  out.chatClis = async () => [{ id: "claude_code", name: "Claude Code", kind: "claude_code", problem: null }];
  out.claudeModels = async () => [
    { value: "opus", resolvedModel: "claude-opus-5-5", displayName: "Opus", description: "Opus 5.5 · Best for everyday, complex tasks", supportsEffort: true,
      effortLevels: ["low", "medium", "high", "max"] },
    { value: "sonnet", resolvedModel: "claude-sonnet-5-5", displayName: "Sonnet", description: "Sonnet 5.5 · Efficient for routine tasks", supportsEffort: true,
      effortLevels: ["low", "medium", "high", "max"] },
  ];
  out.setCoordinatorRunsOn = async (projectId: string, r: unknown) => { api.calls.push(["setCoordinatorRunsOn", projectId, r]); };
  return out;
});
const reads = vi.hoisted(() => ({ reloads: new Set<() => void>() }));
vi.mock("../../lib/useData", async (orig) => {
  const R = await import("react");
  return {
    // onWrites stays the real one (the cards made block reads its project with it)
    ...(await orig<Record<string, unknown>>()),
    useData: <T,>(fn: () => Promise<T>, deps?: unknown[]) => {
      const [state, setState] = R.useState<{ data: T | null; error?: unknown }>({ data: null });
      const [n, setN] = R.useState(0);
      const reload = R.useCallback(() => setN((x) => x + 1), []);
      R.useEffect(() => { reads.reloads.add(reload); return () => { reads.reloads.delete(reload); }; }, [reload]);
      R.useEffect(() => {
        let alive = true;
        fn().then((d) => { if (alive) setState({ data: d }); }, (e) => { if (alive) setState({ data: null, error: e }); });
        return () => { alive = false; };
      }, [...(deps ?? []), n]); // eslint-disable-line react-hooks/exhaustive-deps
      return { data: state.data, error: state.error ?? null, reload, setData: () => {} };
    },
  };
});
vi.mock("../../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
vi.mock("../../lib/windowFocus", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useClock: () => NOW }));
// the Coordinator's thread as useChat holds it
const chat = vi.hoisted(() => ({ asked: [] as (string | null)[], messages: [] as unknown[], working: false, draft: "", queue: [] as unknown[],
  set: [] as boolean[], loaded: true, step: null as unknown }));
vi.mock("./useChat", () => ({
  useChat: (id: string | null) => {
    chat.asked.push(id);
    return { messages: chat.messages, draft: chat.draft, working: chat.working, queue: chat.queue, error: null, tool: null,
      setWorking: (w: boolean) => { chat.set.push(w); }, hasEarlier: false, showEarlier: () => {}, loadingEarlier: false, loaded: chat.loaded,
      step: chat.step };
  },
}));
// the text box: what it was given, and Enter
const box = vi.hoisted(() => ({ enter: null as null | ((md: string) => void), props: null as null | Record<string, unknown> }));
vi.mock("../MarkdownEditor", () => ({
  MarkdownEditor: (p: Record<string, unknown>) => {
    box.enter = (p.onEnter as (md: string) => void) ?? null;
    box.props = p;
    return <div data-editor="" aria-label={String(p.ariaLabel)} />;
  },
}));

const { createRoot } = await import("react-dom/client");
const { MessageGroup } = await import("./ChatMessage");
const { ChatProjectsBody } = await import("./ChatProjects");
const { CoordinatorChatBody, CoordinatorTab } = await import("./CoordinatorChat");
const { groupMessages } = await import("../../lib/chat");
const Side = await import("../../lib/chatSide");
const { readDraft, resetDrafts, saveDraft } = await import("../../lib/drafts");

// ---- HT and its Coordinator ----
const HT_META = { kind: "coordinator", project: "HT", thread: "c-ht" };
const ht = (o: Partial<CoordinatorState> = {}): CoordinatorState =>
  ({ projectId: "p-ht", key: "HT", color: COLOR, name: "HT Coordinator", threadId: "c-ht", state: "idle", working: false, handed: false, ...o });
const msg = (id: string, role: string, o: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id, threadId: "main", role, authorName: "Chief", bodyMd: id, createdAt: NOW, ...o });
const toolRow = (id: string, name: string, o: Partial<ChatMessage> = {}): ChatMessage =>
  msg(id, "tool", { bodyMd: null, toolName: name, tool: { input: { project: "HT" }, result: "{}", isError: false }, ...o });

// ---- rendering and reading ----
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
const settle = async () => { for (let i = 0; i < 8; i++) await act(async () => { await Promise.resolve(); }); };
async function draw(el: React.ReactElement) {
  act(() => { root!.render(el); });
  await settle();
}
/** A write's notice: every read on screen reads again. */
const write = async () => { await act(async () => { for (const f of [...reads.reloads]) f(); }); await settle(); };
/** The chat's notice (a turn started or ended anywhere). */
const chatChanged = async () => { await act(async () => { for (const f of [...api.chatChanged]) f(); }); await settle(); };
const click = async (n: FakeNode | undefined) => { expect(n, "the element to click").toBeTruthy(); act(() => { fire(n!, "click"); }); await settle(); };
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");
const has = (c: string) => (n: FakeNode) => cls(n).includes(c);
const text = (n: FakeNode | undefined): string => !n ? "" : n.nodeType === 3 ? n.nodeValue ?? "" : n.namespaceURI !== HTML ? "" : n.childNodes.map(text).join("");
const all = (c: string) => container.all().filter(has(c));
const one = (c: string) => all(c)[0];
const button = (label: string) => container.all().find((n) => n.nodeName === "BUTTON" && (text(n).trim() === label || n.getAttribute("aria-label") === label));

beforeEach(() => {
  api.coordinators = [ht()];
  api.status = [
    { project: { id: "p-ht", name: "Hersir trimmed" }, state: "idle", activeCards: 0, waiting: 0 },
    { project: { id: "p-web", name: "website" }, state: "idle", activeCards: 0, waiting: 0 },
  ] as ProjectStatus[];
  api.calls = []; api.sendFails = null; api.files = []; api.threadLine = null; api.coordsLine = null;
  resetDrafts();
  Object.assign(chat, { asked: [], messages: [], working: false, draft: "", queue: [], set: [], loaded: true });
  Object.assign(box, { enter: null, props: null });
  Side.showChat("main");
  Side.closeSideTabs(Side.sideNow().tabs.map(Side.tabKey));
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
});
afterEach(async () => {
  await act(async () => { root!.unmount(); });
  root = null;
  container.parentNode?.removeChild(container);
});

// ---- the main chat ----

describe("the head over a Coordinator's answer in the main chat", () => {
  it("HT's colour dot and 'HT Coordinator' over its answer, and its card made under it in the same group", async () => {
    const [g] = groupMessages([msg("a1", "agent", { authorName: "HT Coordinator", bodyMd: "Done: HT-1.", meta: HT_META }),
      toolRow("t1", "mcp__hersir__create_task", { meta: HT_META, tool: { input: { project: "HT", title: "Export" },
        result: JSON.stringify({ task: { identifier: "HT-1", title: "Export" } }), isError: false } })]);
    expect(g.coordinator).toBe("HT");
    await draw(<MessageGroup g={g} />);
    expect(all("coord-head")).toHaveLength(1);
    const head = one("coord-head");
    expect(head.nodeName).toBe("BUTTON");
    expect(text(head)).toBe("HT Coordinator");
    expect(one("coord-dot").style.background).toBe(COLOR);
    expect(cls(one("chat-group"))).toEqual(["chat-group", "agent", "coordinator"]);
    // the head comes first in the answer, before its text
    const bodyEl = one("chat-body");
    expect(bodyEl.childNodes[0]).toBe(head);
    expect(text(bodyEl)).toContain("Done: HT-1.");
  });

  it("a click on the head opens HT's Coordinator's conversation as a side panel tab", async () => {
    const [g] = groupMessages([msg("a1", "agent", { bodyMd: "Done.", meta: HT_META })]);
    await draw(<MessageGroup g={g} />);
    await click(one("coord-head"));
    const side = Side.sideNow();
    expect(side.tabs.some((t) => t.kind === "coordinator" && t.id === "HT")).toBe(true);
    expect([side.current, side.open]).toEqual(["coordinator:HT", true]);
  });

  it("the Chief's own answer has no head", async () => {
    const [g] = groupMessages([msg("a1", "agent", { bodyMd: "Here is the overview." })]);
    await draw(<MessageGroup g={g} />);
    expect(all("coord-head")).toEqual([]);
    expect(cls(one("chat-group"))).toEqual(["chat-group", "agent"]);
  });

  it("without HT's colour (not read yet, or none) the dot keeps its own colour", async () => {
    api.coordinators = [ht({ color: undefined })];
    const [g] = groupMessages([msg("a1", "agent", { bodyMd: "Done.", meta: HT_META })]);
    await draw(<MessageGroup g={g} />);
    expect(one("coord-dot").style.background).toBeUndefined();
    expect(text(one("coord-head"))).toBe("HT Coordinator");
  });
});

// ---- the Projects tab ----

describe("HT's block in the Projects tab", () => {
  const line = () => one("pj-coord");
  const block = (name: string) => container.all().find((n) => n.nodeName === "SECTION" && n.getAttribute("aria-label") === name);

  it("a line under its head: 'Coordinator idle', and Open", async () => {
    await draw(<ChatProjectsBody />);
    const sec = block("Hersir trimmed")!;
    expect(sec.all().filter(has("pj-coord"))).toHaveLength(1);
    const kids = sec.childNodes.filter((n) => n.nodeType === 1);
    expect(cls(kids[0])).toContain("pj-head");
    expect(cls(kids[1])).toContain("pj-coord");
    expect(text(line().all().find(has("what")))).toBe("Coordinator idle");
    expect(cls(line())).toContain("idle");
    const open = line().all().find((n) => n.nodeName === "BUTTON")!;
    expect([text(open), open.getAttribute("aria-label")]).toEqual(["Open", "Open HT Coordinator"]);
    // a project without a Coordinator line (none given for it) has none
    expect(block("website")!.all().filter(has("pj-coord"))).toEqual([]);
  });

  it("changes without a reload: working on the request, waits for you (gold), idle again", async () => {
    await draw(<ChatProjectsBody />);
    expect(text(line().all().find(has("what")))).toBe("Coordinator idle");
    // a turn starts in its thread: the chat's notice
    api.coordinators = [ht({ state: "working", working: true, handed: true, request: "Export to CSV" })];
    await chatChanged();
    expect(text(line().all().find(has("what")))).toBe("Coordinator working on: Export to CSV");
    expect(cls(line())).toContain("working");
    // it asks you something: a write's notice
    api.coordinators = [ht({ state: "waits", working: true, handed: true, request: "Export to CSV" })];
    await write();
    expect(text(line().all().find(has("what")))).toBe("Coordinator waits for you");
    expect(cls(line()), "gold while it waits (terminal.css .pj-coord.waits)").toContain("waits");
    // answered and done
    api.coordinators = [ht()];
    await chatChanged();
    expect(text(line().all().find(has("what")))).toBe("Coordinator idle");
    expect(cls(line())).not.toContain("waits");
  });

  it("Open shows HT's Coordinator's conversation in a side panel tab", async () => {
    await draw(<ChatProjectsBody />);
    await click(line().all().find((n) => n.nodeName === "BUTTON"));
    expect([Side.sideNow().current, Side.sideNow().open]).toEqual(["coordinator:HT", true]);
  });
});

// ---- its conversation beside the chat ----

describe("HT's Coordinator's conversation beside the chat", () => {
  const thread = (): ChatMessage[] => [
    msg("u1", "user", { threadId: "c-ht", authorName: "Chief", bodyMd: "From the Chief:\n\nExport to CSV" }),
    toolRow("t1", "mcp__hersir__get_project", { threadId: "c-ht" }),
    toolRow("t2", "mcp__hersir__list_tasks", { threadId: "c-ht", tool: { input: { project: "HT" }, result: JSON.stringify({ count: 2, tasks: [] }), isError: false } }),
    msg("a1", "agent", { threadId: "c-ht", authorName: "HT Coordinator", bodyMd: "Done: HT-1." }),
  ];

  it("its tab is named 'HT Coordinator', with a close button", async () => {
    await draw(<CoordinatorTab projectKey="HT" on keys={["projects:projects", "coordinator:HT"]} close={() => {}} />);
    const tab = container.all().find((n) => n.getAttribute("role") === "tab")!;
    expect(tab.getAttribute("data-tab")).toBe("coordinator:HT");
    expect(text(tab.all().find(has("name")))).toBe("HT Coordinator");
    expect(button("Close HT Coordinator")).toBeTruthy();
  });

  it("shows its own thread's messages and tool rows", async () => {
    chat.messages = thread();
    await draw(<CoordinatorChatBody projectKey="HT" />);
    expect(chat.asked.at(-1), "its own thread, from coordinators()").toBe("c-ht");
    expect(one("coord-chat").getAttribute("aria-label")).toBe("HT Coordinator's conversation");
    const all_ = text(one("coord-scroll"));
    expect(all_).toContain("From the Chief:");
    expect(all_).toContain("Export to CSV");
    expect(all_).toContain("Done: HT-1.");
    expect(all("tool-card"), "its two tool rows").toHaveLength(2);
    expect(all("tc-verb").map(text)).toEqual(["Opened project", expect.any(String)]);
    // no head inside its own conversation: these are its thread's own messages, not the main chat's copies
    expect(all("coord-head")).toEqual([]);
  });

  it("a message written there goes to HT's Coordinator directly, and the box shows it at work", async () => {
    chat.messages = thread();
    await draw(<CoordinatorChatBody projectKey="HT" />);
    expect(box.props!.ariaLabel).toBe("Message HT Coordinator");
    expect(box.props!.placeholder).toBe("Write to HT Coordinator");
    expect(button("Send")).toBeTruthy();
    expect(button("Stop")).toBeUndefined();
    await act(async () => { box.enter!("Add a filter too"); });
    await settle();
    expect(api.calls).toEqual([["messageCoordinator", "p-ht", "Add a filter too"]]);
    expect(chat.set).toEqual([true]);
    // an empty message sends nothing
    await act(async () => { box.enter!("   "); });
    await settle();
    expect(api.calls).toHaveLength(1);
  });

  it("a refused message says why, under the box", async () => {
    api.sendFails = "HT is archived: its Coordinator takes no more work";
    await draw(<CoordinatorChatBody projectKey="HT" />);
    await act(async () => { box.enter!("Anything"); });
    await settle();
    expect(text(container.all().find((n) => n.getAttribute("role") === "alert"))).toBe("HT is archived: its Coordinator takes no more work");
    expect(chat.set).toEqual([]);
  });

  // HT-61: the line under its answer says what it does and for how long, as the Chief's does
  it("while it works: what it does and for how long, and Stop stops its turn on its thread", async () => {
    chat.messages = thread();
    chat.working = true;
    chat.step = { startedAt: NOW - 63_000, step: "tool", stepSince: NOW - 8_000, stepTool: "Bash" };
    await draw(<CoordinatorChatBody projectKey="HT" />);
    const line = one("chat-working");
    expect(line.getAttribute("role")).toBe("status");
    expect(text(line)).toBe("Running Bash · 8 s · 1 min 3 s in all");
    expect(text(one("chat-working-total"))).toBe(" · 1 min 3 s in all");
    expect(text(one("coord-scroll"))).not.toContain("is working…");
    // HT-63: a message sent now goes into its answer under way
    expect(box.props!.placeholder).toBe("Message HT Coordinator. It reads it at its next step");
    expect(button("Stop")).toBeTruthy();
    const stop = button("Stop")!;
    expect(stop.getAttribute("title")).toBe("Stop HT Coordinator's answer");
    await click(stop);
    expect(api.calls).toEqual([["stopChat", "c-ht"]]);
    expect(text(button("Stopping…"))).toBe("Stopping…");
  });

  it("before its first message: says there are none yet, and the box writes to it", async () => {
    api.coordinators = [ht({ threadId: null })];
    await draw(<CoordinatorChatBody projectKey="HT" />);
    expect(chat.asked.at(-1)).toBeNull();
    expect(text(one("coord-empty"))).toBe("No messages with HT Coordinator yet.");
    expect(box.props!.disabled).toBe(false);
    await act(async () => { box.enter!("Hello"); });
    await settle();
    expect(api.calls).toEqual([["messageCoordinator", "p-ht", "Hello"]]);
  });

  it("a project with no Coordinator that takes work (archived): says so, and the box is off", async () => {
    api.coordinators = [];
    await draw(<CoordinatorChatBody projectKey="HT" />);
    expect(text(one("coord-empty"))).toBe("HT has no Coordinator that takes work now.");
    expect(box.props!.disabled).toBe(true);
  });
});

// ---- HT-71 QA: the Chief chat's text box and view in a Coordinator's conversation ----
// The side panel's tab and a project's Coordinator tab (HT-80) both mount CoordinatorChatBody, so what is checked here holds
// for both; the CSS of each is checked at the end.
describe("HT-71: HT's Coordinator's conversation has the Chief chat's text box and view", () => {
  const inside = (n: FakeNode | undefined, c: string) => n?.all().filter(has(c)) ?? [];
  const labelled = (n: FakeNode | undefined, label: string) => n?.all().find((x) => x.getAttribute("aria-label") === label);

  it("its box is the Chief chat's: + for files or a link and Send in its bottom row; under it the @ hint on the left and its pill on the right (HT-97)", async () => {
    chat.messages = [msg("m1", "user", { threadId: "c-ht", authorName: "You", bodyMd: "Export to CSV" }),
      msg("m2", "agent", { threadId: "c-ht", authorName: "HT Coordinator", bodyMd: "Done: HT-1." })];
    await draw(<CoordinatorChatBody projectKey="HT" />);
    const composer = one("coord-composer");
    const boxEl = inside(composer, "composer-box")[0];
    // the Chief's box (HT-53's class, which HT-58 hides the scroll bar of)
    expect(cls(boxEl!)).toContain("composer-tall");
    expect(box.props!.className).toBe("composer-editor");
    expect(box.props!.placeholder).toBe("Write to HT Coordinator");
    const row = inside(boxEl, "composer-actions")[0]!;
    const order = row.all();
    const plus = labelled(row, "Add files or link an item")!;
    const send = labelled(row, "Send")!;
    expect(plus && send).toBeTruthy();
    expect(order.indexOf(plus)).toBeLessThan(order.indexOf(send));
    // in the box only + and Send: no pill
    expect(inside(boxEl, "runs-on-pill")).toEqual([]);
    expect(row.all().filter((n) => n.nodeName === "BUTTON")).toEqual([plus, send]);
    // under the box: the @ hint, then the pills with its own
    const foot = inside(composer, "composer-foot")[0]!;
    const under = foot.all();
    const hint = inside(foot, "composer-hint")[0]!;
    const pills = inside(foot, "composer-pills")[0]!;
    const pill = inside(pills, "runs-on-pill")[0]!;
    expect(hint && pills && pill).toBeTruthy();
    expect(under.indexOf(hint)).toBeLessThan(under.indexOf(pills));
    expect(inside(composer, "runs-on-pill")).toEqual([pill]);
    // its pill is its own: what HT's Coordinator answers on
    expect(pill.getAttribute("data-who")).toBe("HT Coordinator");
    expect(inside(pill, "runs-on-pill-btn")[0]!.getAttribute("title")).toBe("What HT Coordinator answers on. A change applies from the next message");
    expect(text(inside(pill, "runs-on-pill-text")[0])).toBe("Opus 5.5 · Max");
    // the @ hint under the box, once
    expect(inside(composer, "composer-hint").map(text)).toEqual(["@ links a task, project, client or agent"]);
    // what stays the Chief chat's own: the Coordinators' pill and Waiting for you
    expect(container.all().filter((n) => n.getAttribute("data-who") === "Coordinators")).toEqual([]);
    expect(all("waiting-pill")).toEqual([]);
  });

  it("its pill reads Extra high for xhigh and Fable 5.2 for Fable, also in its first choice, Default (HT-97)", async () => {
    api.threadLine = { cli: "claude_code", model: "claude-opus-5-5", effort: "xhigh" };
    await draw(<CoordinatorChatBody projectKey="HT" />);
    expect(text(one("runs-on-pill-text"))).toBe("Opus 5.5 · Extra high");
    expect(one("runs-on-pill-btn").getAttribute("aria-label")).toBe("Claude Code, Opus 5.5 · Extra high");
    // every Coordinator on Opus 5.5 at xhigh, and this one on Fable 5.2
    api.threadLine = { cli: "claude_code", model: "claude-fable-5-2", effort: "high" };
    api.coordsLine = { cli: "claude_code", model: "claude-opus-5-5", effort: "xhigh" };
    await draw(<div />);
    await draw(<CoordinatorChatBody projectKey="HT" />);
    expect(text(one("runs-on-pill-text"))).toBe("Fable 5.2 · High");
    await click(one("runs-on-pill-btn"));
    expect(inside(one("rop-default"), "rop-name").map(text)).toEqual(["Default · Opus 5.5 · Extra high"]);
    // its popover opens from the row under the box
    expect(inside(one("composer-foot"), "runs-on-pop")).toHaveLength(1);
    expect(inside(one("composer-box"), "runs-on-pop")).toEqual([]);
  });

  it("+ opens Add files and Link an item", async () => {
    await draw(<CoordinatorChatBody projectKey="HT" />);
    await click(labelled(one("coord-composer"), "Add files or link an item"));
    const items = container.all().filter((n) => n.getAttribute("role") === "menuitem").map((n) => text(n).trim());
    expect(items).toEqual(["Add files", "Link an item"]);
  });

  it("its pill shows that Coordinator's line; a pick sets only its line, and Default · Opus 5.5 · Max puts it back on Default", async () => {
    api.threadLine = { cli: "claude_code", model: "sonnet", effort: "high" };
    await draw(<CoordinatorChatBody projectKey="HT" />);
    const pillBtn = () => one("runs-on-pill-btn");
    expect(text(one("runs-on-pill-text"))).toBe("Sonnet 5.5 · High");
    await click(pillBtn());
    // the first choice, above the CLIs, the models and Reasoning: Default, the coordinators line; not ticked now
    const pop = one("runs-on-pop");
    const first = pop.all().find((n) => n.nodeName === "BUTTON")!;
    expect(inside(first, "rop-name").map(text)).toEqual(["Default · Opus 5.5 · Max"]);
    expect(first.getAttribute("aria-pressed")).toBe("false");
    // a pick in Reasoning: Max, for this Coordinator only
    const max = inside(pop, "rop-effort")[0]!.all().find((n) => n.nodeName === "BUTTON" && text(n).trim() === "Max");
    await click(max);
    expect(api.calls).toEqual([["setCoordinatorRunsOn", "p-ht", { cli: "claude_code", model: "sonnet", effort: "max" }]]);
    expect(text(one("runs-on-pill-text"))).toBe("Sonnet 5.5 · Max");
    // Default: null, back on the coordinators line
    if (!all("runs-on-pop").length) await click(pillBtn());
    await click(inside(one("rop-default"), "rop-opt")[0]);
    expect(api.calls.at(-1)).toEqual(["setCoordinatorRunsOn", "p-ht", null]);
    expect(api.calls.filter(([k]) => k === "setCoordinatorsRunsOn" || k === "setChiefRunsOn")).toEqual([]);
    expect(text(one("runs-on-pill-text"))).toBe("Opus 5.5 · Max");
  });

  it("on Default, Default is ticked", async () => {
    await draw(<CoordinatorChatBody projectKey="HT" />);
    await click(one("runs-on-pill-btn"));
    expect(inside(one("rop-default"), "rop-opt")[0]!.getAttribute("aria-pressed")).toBe("true");
  });

  it("a message with a file goes to the Coordinator with the file, and its draft goes", async () => {
    saveDraft("c-ht", { text: "", files: ["/home/you/columns.csv"], pasted: [] });
    await draw(<CoordinatorChatBody projectKey="HT" />);
    expect(text(one("coord-composer"))).toContain("columns.csv");
    await act(async () => { box.enter!("See the file"); });
    await settle();
    expect(api.calls).toEqual([["messageCoordinator", "p-ht", "See the file"]]);
    expect(api.files).toEqual([["/home/you/columns.csv"]]);
    expect(readDraft("c-ht")).toBeNull();
    expect(text(one("coord-composer"))).not.toContain("columns.csv");
  });

  it("a file with no text goes with Send; a send that fails keeps the text and the file", async () => {
    saveDraft("c-ht", { text: "", files: ["/home/you/totals.csv"], pasted: [] });
    await draw(<CoordinatorChatBody projectKey="HT" />);
    await click(labelled(one("coord-composer"), "Send"));
    expect(api.calls).toEqual([["messageCoordinator", "p-ht", ""]]);
    expect(api.files).toEqual([["/home/you/totals.csv"]]);
    // another tab and back, with a draft
    await draw(<div />);
    expect(readDraft("c-ht")).toBeNull();
    api.sendFails = "HT is archived: its Coordinator takes no more work";
    saveDraft("c-ht", { text: "Try again", files: ["/home/you/totals.csv"], pasted: [] });
    await draw(<CoordinatorChatBody projectKey="HT" />);
    await act(async () => { box.enter!("Try again"); });
    await settle();
    expect(api.files.at(-1)).toEqual(["/home/you/totals.csv"]);
    expect(text(container.all().find((n) => n.getAttribute("role") === "alert"))).toBe("HT is archived: its Coordinator takes no more work");
    expect(readDraft("c-ht")).toMatchObject({ text: "Try again", files: ["/home/you/totals.csv"] });
    expect(text(one("coord-composer"))).toContain("totals.csv");
  });

  it("keeps its own draft, text and files, by its thread: apart from the Chief chat's and the other Coordinators'", async () => {
    api.coordinators = [ht(), ht({ projectId: "p-dso", key: "DSO", name: "DSO Coordinator", threadId: "c-dso" })];
    saveDraft("main", { text: "for the Chief", files: [], pasted: [] });
    saveDraft("c-dso", { text: "for DSO", files: ["/home/you/dso.txt"], pasted: [] });
    saveDraft("c-ht", { text: "half a thought for HT", files: ["/home/you/ht.txt"], pasted: [] });
    await draw(<CoordinatorChatBody key="HT" projectKey="HT" />);
    expect(box.props!.value).toBe("half a thought for HT");
    expect(text(one("coord-composer"))).toContain("ht.txt");
    expect(text(one("coord-composer"))).not.toContain("dso.txt");
    // typed more, then DSO's tab: HT's box keeps what it holds
    await act(async () => { (box.props!.onChange as (v: string) => void)("half a thought for HT, and more"); });
    await draw(<CoordinatorChatBody key="DSO" projectKey="DSO" />);
    expect(box.props!.value).toBe("for DSO");
    expect(text(one("coord-composer"))).toContain("dso.txt");
    expect(readDraft("c-ht")).toMatchObject({ text: "half a thought for HT, and more", files: ["/home/you/ht.txt"] });
    expect(readDraft("main")).toMatchObject({ text: "for the Chief", files: [] });
    // back on HT's (the side panel's tab or its project's Coordinator tab: the same thread), it is as it was
    await draw(<CoordinatorChatBody key="HT" projectKey="HT" />);
    expect(box.props!.value).toBe("half a thought for HT, and more");
    expect(text(one("coord-composer"))).toContain("ht.txt");
  });

  it("before its first message, its draft is the project's own", async () => {
    api.coordinators = [ht({ threadId: null })];
    saveDraft("coordinator:HT", { text: "a first word", files: [], pasted: [] });
    await draw(<CoordinatorChatBody projectKey="HT" />);
    expect(box.props!.value).toBe("a first word");
  });

  it("a day line starts each day, as in the Chief chat", async () => {
    const DAY = 86_400_000;
    chat.messages = [msg("y1", "user", { threadId: "c-ht", authorName: "You", createdAt: NOW - 2 * DAY }),
      msg("t1", "user", { threadId: "c-ht", authorName: "You", createdAt: NOW })];
    await draw(<CoordinatorChatBody projectKey="HT" />);
    expect(all("chat-day")).toHaveLength(2);
  });

  it("while it answers, a queued message has Edit and Remove; once it waits, Send now and Remove", async () => {
    const q = { id: "q1", threadId: "c-ht", bodyMd: "Also the totals", createdAt: NOW, held: false, files: [] };
    chat.queue = [q];
    chat.working = true;
    await draw(<CoordinatorChatBody projectKey="HT" />);
    const queue = container.all().find((n) => n.getAttribute("aria-label") === "Queued messages");
    expect(text(queue)).toContain("Queued: goes when this answer is done");
    expect(labelled(queue, "Edit")).toBeTruthy();
    expect(labelled(queue, "Remove")).toBeTruthy();
    chat.working = false;
    chat.queue = [{ ...q, held: true }];
    await draw(<CoordinatorChatBody key="after" projectKey="HT" />);
    expect(button("Send now")).toBeTruthy();
  });
});

describe("HT-71: one scroll bar in a Coordinator's conversation, and its box's text isn't capped below the Chief's", () => {
  type Rule = { file: string; parts: string[]; decls: Map<string, string> };
  const rules = async (): Promise<Rule[]> => {
    // node:fs, without Node's types in the app's tsconfig (as ChatComposerLayout.test.tsx reads it)
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const dir = new URL("../../styles/", import.meta.url);
    return (fs.readdirSync(dir) as string[]).filter((f) => f.endsWith(".css")).flatMap((file) => {
      const css = (fs.readFileSync(new URL(file, dir), "utf8") as string).replace(/\/\*[\s\S]*?\*\//g, "");
      return [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
        file, parts: (m[1] ?? "").split(",").map((p: string) => p.trim()),
        decls: new Map([...(m[2] ?? "").matchAll(/([\w-]+)\s*:\s*([^;]+);?/g)].map((d) => [d[1] ?? "", (d[2] ?? "").trim()])),
      }));
    });
  };
  const scrolls = (d: Map<string, string>) => ["auto", "scroll", "overlay"].some((v) => [d.get("overflow"), d.get("overflow-y")].includes(v));

  it("only .coord-scroll scrolls: the conversation, its box's wrapper and the project's Coordinator tab don't", async () => {
    const all_ = await rules();
    const coord = all_.filter((r) => r.parts.some((p) => /coord-chat|coord-composer|coord-scroll|project-coord/.test(p) && !/\.cm-|composer-editor|runs-on/.test(p)));
    const scrolling = coord.filter((r) => scrolls(r.decls)).flatMap((r) => r.parts.filter((p) => /coord-|project-coord/.test(p)));
    expect(scrolling).toEqual([".coord-scroll"]);
    // the project's Coordinator tab: its content holds the conversation without a scroll bar of its own
    const tab = all_.find((r) => r.parts.includes(".content.project-coord"));
    expect(tab?.decls.get("overflow")).toBe("hidden");
  });

  it("no cap on a Coordinator's text below the editor's own 200px (the 160px one hid the last lines and the cursor)", async () => {
    const all_ = await rules();
    const caps = all_.filter((r) => r.parts.some((p) => /coord-composer|project-coord/.test(p) && /composer-editor|\.cm-/.test(p)) && r.decls.has("max-height"));
    expect(caps.map((r) => `${r.parts.join(", ")} { max-height: ${r.decls.get("max-height")} }`)).toEqual([]);
    expect(all_.find((r) => r.parts.includes(".composer-editor .cm-editor"))?.decls.get("max-height")).toBe("200px");
  });
});
