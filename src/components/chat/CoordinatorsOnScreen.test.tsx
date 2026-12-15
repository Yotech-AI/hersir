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
  out.messageCoordinator = async (projectId: string, text: string) => {
    api.calls.push(["messageCoordinator", projectId, text]);
    if (api.sendFails) throw new Error(api.sendFails);
    return "c-ht";
  };
  out.stopChat = async (threadId: string) => { api.calls.push(["stopChat", threadId]); };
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
  api.calls = []; api.sendFails = null;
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
