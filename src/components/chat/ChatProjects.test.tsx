// HT-26 QA: the Projects tab of the side panel beside the chat (components/chat/ChatProjects.tsx; Figma frames 02 and 03), its
// body as the window draws it:
// - a block per project in the status bar's order; a block's rows are the same cards as the board's In progress and Testing
//   columns of that project (id, title, the column, the agent's two letters), then its cards in Review with the pull
//   request's number; never Backlog, To do or Done; and they follow the board live: a card that moves, a new card and a run
//   that starts show without a reload (the backend's notice, here write());
// - a working block: "working · 10 min", the CLI's letter and "Opus 5.5 · High", and the newest step's quiet line; a review
//   block: "2 to review"; an idle one: "idle" and "4 cards in Backlog · nothing in progress";
// - the foot: "Today 1 h 42 min · 1.2M tokens" and Usage, which opens the Usage page;
// - a click on a block's head opens it (one at a time): the chosen card's branch, its run's log (newest last, the agent's
//   words between the steps, a time on a step that came live), "WEB-41 · Frontend Agent · run 1 · 84k tokens", Open card
//   (a Card tab beside the chat) and Stop (stopRun on the live run).
// React renders the real ChatProjectsBody (react-dom/client) into the small stand-in DOM of ChatCard.test.tsx; the api,
// useData (reads again on write()), useLiveRuns and the clock are mocked. lib/chatSide.ts and lib/runSteps.ts are the real ones.
import { act } from "react";
import { beforeEach, afterEach, describe, expect, it, vi } from "vitest";
import type { LiveRun, ProjectStatus, Run, Task } from "../../types";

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
const MIN = 60_000;
const NOW = 1_797_069_600_000;
type Ev = { seq: number; event: import("../../types").RunEvent };
const api = vi.hoisted(() => ({
  status: [] as ProjectStatus[], tasks: [] as Task[], live: [] as LiveRun[], runs: {} as Record<string, Run[]>, events: {} as Record<string, Ev[]>,
  work: { runs: 0, timeMs: 0, inputTokens: 0, outputTokens: 0 }, calls: [] as unknown[][],
  onEvent: null as null | ((e: { runId: string; seq: number; event: unknown }) => void), now: 0,
}));
const TEAM = {
  id: "team1", name: "Software", labels: [], states: [],
  members: [
    { actorId: "a-fe", name: "Frontend Agent", kind: "agent", roleKey: "frontend" },
    { actorId: "a-qa", name: "QA Agent", kind: "agent", roleKey: "qa" },
    { actorId: "a-be", name: "Backend Agent", kind: "agent", roleKey: "backend" },
  ],
};
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  out.statusBar = async () => api.status.map((s) => ({ ...s }));
  out.listTasks = async (filter: unknown) => { api.calls.push(["listTasks", filter]); return api.tasks.map((t) => ({ ...t })); };
  out.listTeams = async () => [{ id: "team1", name: "Software" }];
  out.getTeam = async () => TEAM;
  out.listRuns = async (taskId: string) => [...(api.runs[taskId] ?? [])];
  out.runEvents = async (runId: string) => [...(api.events[runId] ?? [])];
  out.onRunEvent = (cb: (e: { runId: string; seq: number; event: unknown }) => void) => { api.onEvent = cb; return Promise.resolve(() => {}); };
  out.stopRun = async (runId: string) => { api.calls.push(["stopRun", runId]); };
  out.workBetween = async (since: number, until: number) => { api.calls.push(["workBetween", since, until]); return { ...api.work }; };
  return out;
});
const reads = vi.hoisted(() => ({ reloads: new Set<() => void>() }));
vi.mock("../../lib/useData", async () => {
  const R = await import("react");
  return {
    useData: <T,>(fn: () => Promise<T>, deps?: unknown[]) => {
      const [state, setState] = R.useState<{ data?: T; error?: unknown }>({});
      const [n, setN] = R.useState(0);
      R.useEffect(() => { const f = () => setN((x) => x + 1); reads.reloads.add(f); return () => { reads.reloads.delete(f); }; }, []);
      R.useEffect(() => {
        let alive = true;
        fn().then((d) => { if (alive) setState({ data: d }); }, (e) => { if (alive) setState({ error: e }); });
        return () => { alive = false; };
      }, [...(deps ?? []), n]); // eslint-disable-line react-hooks/exhaustive-deps
      return { data: state.data, error: state.error ?? null };
    },
  };
});
vi.mock("../../lib/useLiveRuns", () => ({ useLiveRuns: () => api.live }));
vi.mock("../../lib/windowFocus", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useClock: () => api.now }));
const page = vi.hoisted(() => ({ log: [] as unknown[] }));
vi.mock("../../router", async (orig) => ({ ...(await orig<Record<string, unknown>>()), go: (r: unknown) => { page.log.push(r); } }));

const { createRoot } = await import("react-dom/client");
const { ChatProjectsBody } = await import("./ChatProjects");
const Side = await import("../../lib/chatSide");
const { stepTime } = await import("../../lib/chatProjects");

// ---- the projects, cards and runs ----
const task = (id: string, identifier: string, projectId: string, column: "Backlog" | "To do" | "In progress" | "Testing" | "Review" | "Done", o: Partial<Task> = {}): Task => {
  const cat = { Backlog: "backlog", "To do": "ready", "In progress": "in_progress", Testing: "testing", Review: "review", Done: "done" }[column];
  return { id, identifier, projectId, title: `${identifier} title`, stateId: `s-${cat}`, stateName: column, stateCategory: cat, sortKey: "a", labels: [],
    assigneeName: null, assigneeKind: null, ...o } as unknown as Task;
};
const run = (id: string, taskId: string, o: Partial<Run> = {}): Run =>
  ({ id, taskId, agentId: "a-fe", agentName: "Frontend Agent", status: "running", inputTokens: 0, outputTokens: 0, createdAt: 1, ...o } as unknown as Run);
const WEB = "p-web", API = "p-api", BLOG = "p-blog";
function world() {
  api.now = NOW;
  api.status = [
    { project: { id: WEB, name: "website" }, state: "working", cliKind: "claude_code", account: "Claude 2", model: "claude-opus-5-5", effort: "high",
      sinceMs: NOW - 10 * MIN, activeCards: 2, waiting: 0 },
    { project: { id: API, name: "shop-api" }, state: "review", activeCards: 0, waiting: 2 },
    { project: { id: BLOG, name: "blog" }, state: "idle", activeCards: 0, waiting: 0 },
  ];
  api.tasks = [
    task("t41", "WEB-41", WEB, "In progress", { title: "Dark mode switch", branch: "hersir/web-41-dark-mode-switch", assigneeName: "Frontend Agent", assigneeKind: "agent", sortKey: "a2" }),
    task("t39", "WEB-39", WEB, "In progress", { title: "Cookie banner", assigneeName: "Backend Agent", assigneeKind: "agent", sortKey: "a1" }),
    task("t40", "WEB-40", WEB, "Testing", { title: "Footer links", assigneeName: "Frontend Agent", assigneeKind: "agent" }),
    task("t38", "WEB-38", WEB, "Backlog"),
    task("t37", "WEB-37", WEB, "To do"),
    task("t30", "WEB-30", WEB, "Done"),
    task("a7", "API-7", API, "Review", { title: "Rate limits", prUrl: "https://github.com/acme/api/pull/212", assigneeName: "Backend Agent", assigneeKind: "agent" }),
    task("a8", "API-8", API, "Review", { title: "Orders export", prUrl: "https://github.com/acme/api/pull/213" }),
    ...[1, 2, 3, 4].map((n) => task(`b${n}`, `BLOG-${n}`, BLOG, "Backlog")),
  ];
  api.live = [{ runId: "r41", taskId: "t41", agentId: "a-fe" }, { runId: "r40", taskId: "t40", agentId: "a-qa" }];
  api.runs = { t41: [run("r41", "t41", { inputTokens: 80_000, outputTokens: 4_000 })], t40: [run("r40", "t40", { agentId: "a-qa", agentName: "QA Agent" })] };
  api.events = {
    r41: [
      { seq: 0, event: { kind: "init", session_id: "s", model: "claude-opus-5-5" } },
      { seq: 1, event: { kind: "tool_use", name: "Read", summary: "src/theme/tokens.css" } },
      { seq: 2, event: { kind: "tool_result", is_error: false, preview: ":root {" } },
      { seq: 3, event: { kind: "text", text: "The tokens have a dark set already; the switch goes in the header." } },
      { seq: 4, event: { kind: "tool_use", name: "Edit", summary: "src/components/Header.tsx" } },
    ],
    r40: [],
  };
  api.work = { runs: 6, timeMs: 102 * MIN, inputTokens: 1_150_000, outputTokens: 50_000 };
}

// ---- rendering and reading ----
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
const settle = async () => { for (let i = 0; i < 8; i++) await act(async () => { await Promise.resolve(); }); };
async function draw() {
  act(() => { root!.render(<ChatProjectsBody />); });
  await settle();
}
/** The backend's notice that a row changed: every read on screen reads again, with no reload. */
const write = async () => { await act(async () => { for (const f of [...reads.reloads]) f(); }); await settle(); };
const click = async (n: FakeNode | undefined) => { expect(n, "the element to click").toBeTruthy(); act(() => { fire(n!, "click"); }); await settle(); };

const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");
const has = (c: string) => (n: FakeNode) => cls(n).includes(c);
/** Text without the icons' svg titles. */
const text = (n: FakeNode | undefined): string => !n ? "" : n.nodeType === 3 ? n.nodeValue ?? "" : n.namespaceURI !== HTML ? "" : n.childNodes.map(text).join("");
const blocks = () => container.all().filter((n) => n.nodeName === "SECTION");
const block = (name: string) => blocks().find((b) => b.getAttribute("aria-label") === name);
const inBlock = (name: string, c: string) => block(name)?.all().filter(has(c)) ?? [];
const headOf = (name: string) => inBlock(name, "pj-head")[0];
const rows = (name: string) => inBlock(name, "pj-card").map((r) => ({
  id: text(r.all().find(has("id"))), title: text(r.all().find(has("title"))), column: text(r.all().find(has("pj-col"))),
  agent: text(r.all().find(has("pj-agent"))) || null, pr: text(r.all().find(has("pr"))) || null,
}));
const ids = (name: string) => rows(name).map((r) => r.id);
const quiet = (name: string) => inBlock(name, "pj-quiet").map(text);
const buttonIn = (root: FakeNode | undefined, label: string) => (root?.all() ?? []).find((n) => n.nodeName === "BUTTON" && text(n).trim() === label);
/** What the board's In progress and Testing columns hold for a project, in the board's order. */
const boardActive = (projectId: string) => api.tasks.filter((t) => t.projectId === projectId && (t.stateCategory === "in_progress" || t.stateCategory === "testing"))
  .sort((a, b) => (a.stateCategory === b.stateCategory ? 0 : a.stateCategory === "in_progress" ? -1 : 1) || (a.sortKey < b.sortKey ? -1 : a.sortKey > b.sortKey ? 1 : 0))
  .map((t) => t.identifier);

beforeEach(() => {
  world();
  api.calls = []; page.log = [];
  Side.showChat("main");
  Side.openProjectIn(null);
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
});
afterEach(async () => {
  await act(async () => { root!.unmount(); });
  root = null;
  container.parentNode?.removeChild(container);
});

describe("the blocks", () => {
  it("one per project, in the status bar's order", async () => {
    await draw();
    expect(blocks().map((b) => b.getAttribute("aria-label"))).toEqual(["website", "shop-api", "blog"]);
    expect(api.calls.find((c) => c[0] === "listTasks")?.[1], "every project's cards").toEqual({});
  });

  // HT-41 (Figma frame 02): the CLI's badge, the model and the chevron sit at the head row's right; the column is a chip
  // with no status icon, classed by its kind; the newest step is in its strip (pj-newest)
  it("a working project: its dot, name and 'working · 10 min', then the CLI's letter and 'Opus 5.5 · High' in its head row, its rows, the newest step", async () => {
    await draw();
    const head = headOf("website")!;
    expect(text(head)).toBe("websiteworking · 10 minCOpus 5.5 · High");
    expect(block("website")!.all().find(has("sb-dot"))).toBeTruthy();
    expect(inBlock("website", "pj-runs-on"), "no line of its own under the head any more").toEqual([]);
    const kids = head.childNodes.filter((n) => n.nodeType === 1).map((n) => cls(n).join(" "));
    const at = (c: string) => kids.findIndex((k) => k.split(" ").includes(c));
    expect([at("pj-name"), at("pj-state"), at("grow"), at("sb-cli"), at("pj-model")]).toEqual([1, 2, 3, 4, 5]);
    expect(text(head.childNodes.filter((n) => n.nodeType === 1)[4])).toBe("C");
    expect(text(head.childNodes.filter((n) => n.nodeType === 1)[5])).toBe("Opus 5.5 · High");
    expect(kids.at(-1), "the chevron last").toContain("lucide-chevron");
    expect(inBlock("website", "pj-col").map((n) => cls(n).filter((c) => c !== "pj-col"))).toEqual([["in_progress"], ["in_progress"], ["testing"]]);
    expect(inBlock("website", "pj-col").flatMap((n) => n.all()).filter((n) => n.nodeName.toLowerCase() === "svg"), "no status icon in the chip").toEqual([]);
    expect(inBlock("website", "pj-newest").map(text)).toEqual(["Frontend Agent · WEB-41 · Edit: src/components/Header.tsx"]);
    expect(rows("website")).toEqual([
      { id: "WEB-39", title: "Cookie banner", column: "In progress", agent: "BE", pr: null },
      { id: "WEB-41", title: "Dark mode switch", column: "In progress", agent: "FE", pr: null },
      { id: "WEB-40", title: "Footer links", column: "Testing", agent: "QA", pr: null },
    ]);
    expect(quiet("website"), "one quiet line: the newest step of its runs").toEqual(["Frontend Agent · WEB-41 · Edit: src/components/Header.tsx"]);
  });

  it("a project with work to review: '2 to review', rows with the pull request's number and the chip Review, no agent", async () => {
    await draw();
    expect(text(headOf("shop-api"))).toBe("shop-api2 to review");
    expect(rows("shop-api")).toEqual([
      { id: "API-7", title: "Rate limits", column: "Review", agent: null, pr: "#212" },
      { id: "API-8", title: "Orders export", column: "Review", agent: null, pr: "#213" },
    ]);
    expect(inBlock("shop-api", "pj-runs-on")).toEqual([]);
    expect([inBlock("shop-api", "sb-cli"), inBlock("shop-api", "pj-model")], "no CLI or model while nothing runs").toEqual([[], []]);
    expect(inBlock("shop-api", "pj-col").map((n) => cls(n).filter((c) => c !== "pj-col"))).toEqual([["review"], ["review"]]);
  });

  it("an idle project: 'idle' and '4 cards in Backlog · nothing in progress', no rows", async () => {
    await draw();
    expect(text(headOf("blog"))).toBe("blogidle");
    expect(rows("blog")).toEqual([]);
    expect(quiet("blog")).toEqual(["4 cards in Backlog · nothing in progress"]);
  });

  it("the foot: 'Today 1 h 42 min · 1.2M tokens' for today on this computer, and Usage opens the Usage page", async () => {
    await draw();
    const foot = container.all().find(has("chat-projects-foot"))!;
    expect(text(foot)).toBe("Today 1 h 42 min · 1.2M tokensUsage");
    // HT-41: Usage with a › (chevron-right) after it
    expect(foot.all().find((n) => n.nodeName === "A")!.all().some((n) => cls(n).includes("lucide-chevron-right"))).toBe(true);
    const asked = api.calls.find((c) => c[0] === "workBetween")!;
    const midnight = new Date(NOW); midnight.setHours(0, 0, 0, 0);
    expect([asked[1], (asked[2] as number) > NOW, (asked[2] as number) - (asked[1] as number) <= 25 * 60 * MIN]).toEqual([midnight.getTime(), true, true]);
    await click(foot.all().find((n) => n.nodeName === "A"));
    expect(page.log).toEqual([{ page: "usage" }]);
  });

  it("no projects: says so", async () => {
    api.status = [];
    await draw();
    expect(blocks()).toEqual([]);
    expect(text(container.all().find(has("chat-projects-empty")))).toContain("No projects yet.");
  });
});

describe("the same cards as the board's In progress and Testing columns, live", () => {
  it("each block's active rows are its project's In progress and Testing cards, never Backlog, To do or Done", async () => {
    await draw();
    for (const [name, id] of [["website", WEB], ["shop-api", API], ["blog", BLOG]]) {
      const active = rows(name).filter((r) => r.column !== "Review").map((r) => r.id);
      expect(active, name).toEqual(boardActive(id));
    }
    expect(ids("website")).not.toContain("WEB-38");
    expect(ids("website")).not.toContain("WEB-37");
    expect(ids("website")).not.toContain("WEB-30");
  });

  it("follows the board without a reload: a card moved on, one moved in, one to Review, a run that starts", async () => {
    await draw();
    expect(ids("website")).toEqual(["WEB-39", "WEB-41", "WEB-40"]);
    // WEB-40 passes QA (to Review), WEB-37 starts (In progress), WEB-39 is done; a Backend run starts on WEB-37
    api.tasks = api.tasks.map((t) => t.id === "t40" ? task("t40", "WEB-40", WEB, "Review", { title: "Footer links", prUrl: "https://github.com/acme/web/pull/88" })
      : t.id === "t37" ? task("t37", "WEB-37", WEB, "In progress", { title: "Search", sortKey: "a3" })
      : t.id === "t39" ? task("t39", "WEB-39", WEB, "Done") : t);
    api.live = [{ runId: "r41", taskId: "t41", agentId: "a-fe" }, { runId: "r37", taskId: "t37", agentId: "a-be" }];
    await write();
    expect(rows("website")).toEqual([
      { id: "WEB-41", title: "Dark mode switch", column: "In progress", agent: "FE", pr: null },
      { id: "WEB-37", title: "Search", column: "In progress", agent: "BE", pr: null },
      { id: "WEB-40", title: "Footer links", column: "Review", agent: null, pr: "#88" },
    ]);
    expect(rows("website").filter((r) => r.column !== "Review").map((r) => r.id)).toEqual(boardActive(WEB));
    // the idle project gets a card in progress: its rows show, its idle line goes
    api.tasks = api.tasks.map((t) => t.id === "b1" ? task("b1", "BLOG-1", BLOG, "In progress", { title: "New post" }) : t);
    await write();
    expect(ids("blog")).toEqual(["BLOG-1"]);
    expect(quiet("blog")).toEqual([]);
  });

  // HT-26 QA round 2: the hand-over's check (2), a drag from In progress to Testing, and the team's own columns.
  it("a card dragged from In progress to Testing moves to the Testing rows without a reload", async () => {
    await draw();
    expect(ids("website")).toEqual(["WEB-39", "WEB-41", "WEB-40"]);
    api.tasks = api.tasks.map((t) => t.id === "t39" ? task("t39", "WEB-39", WEB, "Testing", { title: "Cookie banner", sortKey: "b" }) : t);
    await write();
    expect(rows("website").map((r) => [r.id, r.column])).toEqual([["WEB-41", "In progress"], ["WEB-40", "Testing"], ["WEB-39", "Testing"]]);
    expect(ids("website")).toEqual(boardActive(WEB));
    // dropped on top of the Testing column instead
    api.tasks = api.tasks.map((t) => t.id === "t39" ? { ...t, sortKey: "0" } : t);
    await write();
    expect(ids("website")).toEqual(["WEB-41", "WEB-39", "WEB-40"]);
  });

  it("with the team's columns loaded, rows follow the board's columns, also two of the same kind", async () => {
    const team = TEAM as { states: unknown[] };
    team.states = [
      { id: "s-testing", name: "Testing", category: "testing", sortKey: "e" },
      { id: "s-in_progress", name: "In progress", category: "in_progress", sortKey: "d" },
      { id: "s-design", name: "Design", category: "in_progress", sortKey: "c" },
      { id: "s-review", name: "Review", category: "review", sortKey: "f" },
    ];
    try {
      api.tasks = [...api.tasks, task("t45", "WEB-45", WEB, "In progress", { stateId: "s-design", stateName: "Design", title: "Logo", sortKey: "z" })];
      await draw();
      expect(rows("website").map((r) => [r.id, r.column])).toEqual([
        ["WEB-45", "Design"], ["WEB-39", "In progress"], ["WEB-41", "In progress"], ["WEB-40", "Testing"],
      ]);
    } finally {
      team.states = [];
    }
  });

  it("a row that runs is marked live", async () => {
    await draw();
    const live = inBlock("website", "pj-card").filter(has("live")).map((r) => text(r.all().find(has("id"))));
    expect(live).toEqual(["WEB-41", "WEB-40"]);
  });
});

describe("a project opened", () => {
  it("a click on its head opens it: the branch, the run's log (newest last, the agent's words between), the foot, Open card and Stop", async () => {
    await draw();
    expect(inBlock("website", "pj-log")).toEqual([]);
    await click(headOf("website"));
    expect(headOf("website")!.getAttribute("aria-expanded")).toBe("true");
    expect(Side.projectOpenNow()).toBe(WEB);
    // the card at work first: WEB-41 (WEB-39 has no run)
    const log = inBlock("website", "pj-log")[0]!;
    expect(text(log.all().find(has("pj-branch")))).toBe("hersir/web-41-dark-mode-switch");
    const steps = log.all().find(has("pj-steps"))!;
    expect(steps.getAttribute("role")).toBe("log");
    expect(steps.childNodes.map((n) => [cls(n)[0], text(n)])).toEqual([
      ["step", "Read: src/theme/tokens.css"],
      ["words", "The tokens have a dark set already; the switch goes in the header."],
      ["step", "Edit: src/components/Header.tsx"],
    ]);
    expect(text(log.all().find(has("pj-log-foot"))?.all().find(has("what")))).toBe("WEB-41 · Frontend Agent · run 1 · 84k tokens");
    // the newest step's line gives way to the log while it is open
    expect(inBlock("website", "pj-newest")).toEqual([]);
    // Open card: a Card tab beside the chat
    await click(buttonIn(log, "Open card"));
    expect(Side.sideNow().tabs.map(Side.tabKey)).toContain("card:WEB-41");
    // Stop: stops the live run
    await click(buttonIn(log, "Stop"));
    expect(api.calls.filter((c) => c[0] === "stopRun")).toEqual([["stopRun", "r41"]]);
  });

  it("a click on a row chooses its card; a card with no run says so; a card that hasn't ended shows no Stop when not live", async () => {
    await draw();
    await click(headOf("website"));
    await click(inBlock("website", "pj-card").find((r) => text(r).startsWith("WEB-39")));
    let log = inBlock("website", "pj-log")[0]!;
    expect(text(log.all().find(has("pj-steps")))).toBe("No runs on WEB-39 yet.");
    expect(buttonIn(log, "Stop")).toBeUndefined();
    expect(inBlock("website", "pj-card").find(has("on")) && text(inBlock("website", "pj-card").find(has("on"))!.all().find(has("id")))).toBe("WEB-39");
    // QA's run on WEB-40 has no step yet
    await click(inBlock("website", "pj-card").find((r) => text(r).startsWith("WEB-40")));
    log = inBlock("website", "pj-log")[0]!;
    expect(text(log.all().find(has("pj-steps")))).toBe("Starting…");
    expect(text(log.all().find(has("pj-log-foot"))?.all().find(has("what")))).toBe("WEB-40 · QA Agent · run 1");
    expect(buttonIn(log, "Stop")).toBeTruthy();
  });

  it("one project open at a time; a click on the open head closes it", async () => {
    await draw();
    await click(headOf("website"));
    await click(headOf("shop-api"));
    expect([headOf("website")!.getAttribute("aria-expanded"), headOf("shop-api")!.getAttribute("aria-expanded")]).toEqual(["false", "true"]);
    expect(inBlock("website", "pj-log")).toEqual([]);
    await click(headOf("shop-api"));
    expect(headOf("shop-api")!.getAttribute("aria-expanded")).toBe("false");
    expect(Side.projectOpenNow()).toBeNull();
  });

  it("a chip's click in the status bar (openProjectsTab with its project) opens that block", async () => {
    Side.openProjectsTab(API);
    await draw();
    expect(headOf("shop-api")!.getAttribute("aria-expanded")).toBe("true");
    expect(headOf("website")!.getAttribute("aria-expanded")).toBe("false");
  });

  // last: the step it adds stays in lib/runSteps.ts for the rest of this file
  it("a step that comes while it shows is added last, with its time", async () => {
    await draw();
    await click(headOf("website"));
    expect(api.onEvent, "runSteps listens to the run events").toBeTruthy();
    const at = Date.now();
    await act(async () => { api.onEvent!({ runId: "r41", seq: 5, event: { kind: "tool_use", name: "Bash", summary: "npm test" } }); });
    await settle();
    const steps = inBlock("website", "pj-steps")[0]!;
    const last = steps.childNodes[steps.childNodes.length - 1];
    expect(text(last.all().find(has("what")))).toBe("Bash: npm test");
    expect([stepTime(at), stepTime(at + 1000)]).toContain(text(last.all().find(has("at"))));
    expect(cls(steps)).not.toContain("no-times");
    // the closed block's quiet line follows it too
    await click(headOf("website"));
    expect(quiet("website")).toEqual(["Frontend Agent · WEB-41 · Bash: npm test"]);
    // an event seen before (same seq) isn't added twice
    await act(async () => { api.onEvent!({ runId: "r41", seq: 5, event: { kind: "tool_use", name: "Bash", summary: "npm test" } }); });
    await click(headOf("website"));
    const again = inBlock("website", "pj-steps")[0]!;
    expect(again.childNodes.filter((n) => text(n).includes("Bash: npm test")).length).toBe(1);
  });
});
