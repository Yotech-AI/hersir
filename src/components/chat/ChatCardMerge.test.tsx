// HT-26 QA: the Card tab beside the chat (components/chat/ChatCard.tsx; Figma frame 22), what HT-26 adds to it:
// - the field "Ran on": the CLI's letter and name, the model and the effort of the card's last run ("C · Claude 2 · Opus 5.5
//   · High"; Claude Code for a run without a CLI of its own; a part left out when unknown), and "Time", all its runs ("38 min
//   · 212k tokens"); neither on a card without runs;
// - for a card in Review the foot has Comment, Send back, Move to and Merge, the primary button:
//   - Merge calls mergeCard with the card's id and spins ("Merging…") until it answered; a refusal (failing checks) shows
//     its reason in the foot (role="alert") and the card stays; while an agent runs on the card Merge is off;
//   - Send back makes the foot the comment box with "Send back": your comment is posted, then the card moves to the bottom
//     of In progress (moveTask, as dragging it there does); when the move fails the box stays and says the comment is posted;
// - a card not in Review has neither Send back nor Merge.
// HT-114 QA (changed on purpose): on a board of Backlog, Research, Design, To do, In progress, Testing, Review, Send back
// goes to the column of the card's last building run (lib/sendBack), here the Frontend Agent's in In progress, never the
// first work column (Research): your comment, then the card assigned to that agent (updateTask), then the move. Its title
// and the box's placeholder name the column and the agent; the builder paused: the same column and no one assigned; no
// building run: no box, nothing posted, and "This card has no builder's run yet; move it with Move to." in the foot.
// HT-23 QA: a card made from a request on another model has its own pick (resolveRunsOn from "card"): Ran on ends with
// "this card only" and says the pick's effort, and before its first run the card shows Runs on with its pick. A line from
// the agent, the project or the default changes nothing of the above.
// React renders the real ChatCardBody into the stand-in DOM of ChatCard.test.tsx; the api and useData (reads again on
// write()) are mocked, MarkdownEditor is a stand-in that keeps its props, so a test can type and post.
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Comment, LiveRun, Run, Task, Team } from "../../types";

// ---- a stand-in DOM, as much of it as React DOM uses (from ../BoardBulk.test.tsx) ----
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
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** A click at `target`, through the listeners on the way as a browser calls them (capture down, then bubble up). */
function fire(target: FakeNode, type: string) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
}

// ---- the api ----
const MIN = 60_000;
const api = vi.hoisted(() => ({
  task: null as Task | null, comments: [] as Comment[], runs: [] as Run[], tasks: [] as Task[], live: [] as LiveRun[], calls: [] as unknown[][],
  /** HT-114: the card's change log (taskActivity), its moves from column to column */
  activity: [] as unknown[],
  merge: null as null | (() => Promise<Record<string, unknown>>), move: null as null | (() => Promise<void>),
  /** HT-23: what resolveRunsOn answers for the card; null: it never answers (the cases before HT-23) */
  line: null as null | Record<string, unknown>,
}));
const editor = vi.hoisted(() => ({ props: null as null | { onSave: (md: string) => void; onChange: (md: string) => void; placeholder?: string } }));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  out.itemId = async (_kind: string, identifier: string) => (identifier === api.task?.identifier ? api.task.id : null);
  out.getTask = async () => ({ ...api.task });
  out.listComments = async () => [...api.comments];
  out.listRuns = async () => [...api.runs];
  out.getProject = async () => ({ id: "p1", name: "Docs", teamId: "team1" });
  out.getTeam = async () => team;
  out.onRunsChanged = async () => () => {};
  out.cardChanges = async () => null;
  out.suggestAgent = async () => "a-dev";
  out.resolveRunsOn = () => (api.line ? Promise.resolve({ ...api.line }) : new Promise(() => {}));
  out.listClis = async () => [
    { id: "claude_code", name: "Claude Code", kind: "claude_code" }, { id: "claude-2", name: "Claude 2", kind: "claude_code" }, { id: "codex", name: "Codex", kind: "codex" },
  ];
  out.mergeCard = (id: string) => { api.calls.push(["mergeCard", id]); return api.merge ? api.merge() : Promise.resolve({ ok: true, done: "merged" }); };
  out.addComment = async (...a: unknown[]) => { api.calls.push(["addComment", ...a]); return "c-new"; };
  out.listTasks = async (filter: unknown) => { api.calls.push(["listTasks", filter]); return [...api.tasks]; };
  out.moveTask = (...a: unknown[]) => { api.calls.push(["moveTask", ...a]); return api.move ? api.move() : Promise.resolve(); };
  out.taskActivity = async () => [...api.activity];
  out.updateTask = async (...a: unknown[]) => { api.calls.push(["updateTask", ...a]); };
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
vi.mock("../../router", async (orig) => ({ ...(await orig<Record<string, unknown>>()), go: () => {} }));
vi.mock("../MarkdownView", async () => {
  const R = await import("react");
  return { MarkdownView: ({ md }: { md: string }) => R.createElement("div", { className: "md" }, md) };
});
vi.mock("../MarkdownEditor", async () => {
  const R = await import("react");
  return { MarkdownEditor: (p: { onSave: (md: string) => void; onChange: (md: string) => void; placeholder?: string }) => {
    editor.props = p;
    return R.createElement("div", { className: "md-editor" }, p.placeholder ?? "");
  } };
});
vi.mock("../PullPanel", () => ({ PullPanel: () => null }));

const { createRoot } = await import("react-dom/client");
const { ChatCardBody } = await import("./ChatCard");
const { keyBetween } = await import("../../lib/sortKey");

// ---- the card ----
const team = {
  id: "team1", name: "Team", labels: [],
  // HT-114: My team's board, where Research is the first work column
  states: [
    { id: "s-backlog", name: "Backlog", category: "backlog", sortKey: "a0" },
    { id: "s-research", name: "Research", category: "in_progress", sortKey: "a0V" },
    { id: "s-design", name: "Design", category: "in_progress", sortKey: "a0k" },
    { id: "s-todo", name: "To do", category: "ready", sortKey: "a1" },
    { id: "s-prog", name: "In progress", category: "in_progress", sortKey: "a2" },
    { id: "s-test", name: "Testing", category: "testing", sortKey: "a3" },
    { id: "s-review", name: "Review", category: "review", sortKey: "a4" },
    { id: "s-deploy", name: "Deploy", category: "deploy", sortKey: "a5" },
  ],
  members: [
    { actorId: "a-dev", name: "Frontend Agent", kind: "agent", status: "active", roleKey: "frontend", handle: "frontend", isLead: false, allowedTools: [], chatEnabled: false, effort: "high" },
    { actorId: "a-qa", name: "QA Agent", kind: "agent", status: "active", roleKey: "qa", handle: "qa", isLead: false, allowedTools: [], chatEnabled: false, effort: "xhigh" },
  ],
} as unknown as Team;
const card = (o: Partial<Task> = {}): Task => ({
  id: "t45", identifier: "DU-45", projectId: "p1", projectName: "Docs", title: "Docx import", descriptionMd: "", acceptanceMd: "",
  stateId: "s-review", stateName: "Review", stateCategory: "review", priority: 0, labels: [], sortKey: "a", bounceCount: 0, failCount: 0,
  hold: null, holdReason: null, holdAt: null, holdKind: null, withLead: false, ...o,
} as Task);
const T0 = 1_797_000_000_000;
const run = (o: Partial<Run> = {}): Run => ({
  id: "r1", taskId: "t45", agentId: "a-dev", agentName: "Frontend Agent", status: "succeeded", outcome: "done", createdAt: T0, startedAt: T0, endedAt: T0 + 30 * MIN,
  inputTokens: 190_000, outputTokens: 10_000, adapter: "claude-2", model: "claude-opus-5-5", sessionId: "s1", worktreePath: "/w/DU-45", costUsdMicros: 0, ...o,
} as unknown as Run);
/** Newest first, as list_runs gives them: QA's 8 minutes, then the Frontend Agent's 30. */
const RUNS = [run({ id: "r2", agentId: "a-qa", agentName: "QA Agent", outcome: "qa_pass", startedAt: T0 + HOUR(), endedAt: T0 + HOUR() + 8 * MIN, inputTokens: 11_000, outputTokens: 1_000 }), run()];
/** HT-114: its moves: To do → In progress as the Frontend Agent's run starts, In progress → Testing as it ends, Testing →
 *  Review as QA passes it. */
const moved = (at: number, from: string, to: string) => ({ at, table: "tasks", op: "update", diff: { column: [from, to] } });
const ACTIVITY = [moved(T0, "To do", "In progress"), moved(T0 + 30 * MIN, "In progress", "Testing"), moved(T0 + HOUR() + 8 * MIN, "Testing", "Review")];
function HOUR() { return 60 * MIN; }

// ---- rendering ----
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
const settle = async () => { for (let i = 0; i < 8; i++) await act(async () => { await Promise.resolve(); }); };
async function draw(t: Task, runs: Run[] = RUNS) {
  api.task = t; api.runs = runs;
  act(() => { root!.render(null); });
  act(() => { root!.render(<ChatCardBody identifier={t.identifier} />); });
  await settle();
}
const write = async () => { await act(async () => { for (const f of [...reads.reloads]) f(); }); await settle(); };
const click = async (n: FakeNode | undefined) => { expect(n, "the element to click").toBeTruthy(); act(() => { fire(n!, "click"); }); await settle(); };

beforeEach(() => {
  api.calls = []; api.live = []; api.comments = []; api.merge = null; api.move = null; editor.props = null; api.line = null; api.activity = ACTIVITY;
  api.tasks = [card({ id: "t1", identifier: "DU-1", stateId: "s-prog", sortKey: "a5" }), card({ id: "t2", identifier: "DU-2", stateId: "s-prog", sortKey: "a7" }),
    card({ id: "t3", identifier: "DU-3", stateId: "s-test", sortKey: "z" })];
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
});
afterEach(async () => {
  await act(async () => { root!.unmount(); });
  root = null;
  container.parentNode?.removeChild(container);
});

const HTML_NS = "http://www.w3.org/1999/xhtml";
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");
const text = (n: FakeNode | undefined): string => !n ? "" : n.nodeType === 3 ? n.nodeValue ?? "" : n.namespaceURI !== HTML_NS ? "" : n.childNodes.map(text).join("");
/** The fields: their names and values. */
const field = (name: string) => {
  const dt = container.all().find((n) => n.nodeName === "DT" && text(n) === name);
  return dt ? text(dt.nextSibling ?? undefined) : null;
};
const buttons = (root: FakeNode | undefined) => (root?.all() ?? []).filter((n) => n.nodeName === "BUTTON");
const foot = () => container.all().find((n) => cls(n).includes("chat-card-foot"));
const footButtons = () => buttons(foot()).map((b) => text(b).trim());
const buttonIn = (root: FakeNode | undefined, label: string) => buttons(root).find((b) => text(b).trim() === label);
const disabled = (b: FakeNode | undefined) => !!b && (b.disabled === true || b.hasAttribute("disabled"));
const alert = () => (foot()?.all() ?? []).find((n) => n.getAttribute("role") === "alert");

describe("Ran on and Time", () => {
  it("Ran on: the CLI's letter and name, the model and the effort of the last run; Time: all its runs", async () => {
    await draw(card(), [run({ id: "r2", startedAt: T0 + HOUR(), endedAt: T0 + HOUR() + 8 * MIN, inputTokens: 11_000, outputTokens: 1_000 }), run()]);
    expect(field("Ran on")).toBe("CClaude 2 · Opus 5.5 · High");
    const dd = container.all().find((n) => n.nodeName === "DT" && text(n) === "Ran on")!.nextSibling!;
    expect(text(dd.all().find((n) => cls(n).includes("sb-cli")))).toBe("C");
    expect(field("Time")).toBe("38 min · 212k tokens");
  });

  it("the last run's agent decides the effort; a run without a CLI of its own ran on Claude Code; an unknown model is left out", async () => {
    await draw(card(), RUNS);
    expect(field("Ran on"), "QA's run: its agent's effort").toBe("CClaude 2 · Opus 5.5 · Extra high");
    await draw(card(), [run({ adapter: null, model: null })]);
    expect(field("Ran on")).toBe("CClaude Code · High");
    await draw(card(), [run({ adapter: "codex", model: "gpt-5.5-codex" })]);
    expect(field("Ran on")).toBe("XCodex · gpt-5.5-codex · High");
  });

  it("a running run counts up to now; a card without runs has neither field", async () => {
    await draw(card({ stateId: "s-prog", stateName: "In progress", stateCategory: "in_progress" }), [run({ status: "running", startedAt: Date.now() - 12 * MIN, endedAt: null, inputTokens: 0, outputTokens: 0 })]);
    expect(field("Time")).toBe("12 min · 0 tokens");
    await draw(card(), []);
    expect([field("Ran on"), field("Time")]).toEqual([null, null]);
  });
});

describe("HT-23: a card made from a request on another model", () => {
  const pick = (o: Record<string, unknown> = {}) => ({ cli: "claude-2", model: "claude-opus-5-5", effort: "max", from: "card", ...o });

  it("before its first run: Runs on with its pick, ending with 'this card only'; no Ran on or Time", async () => {
    api.line = pick({ effort: "high" });
    await draw(card({ stateId: "s-todo", stateName: "To do", stateCategory: "ready" }), []);
    expect(field("Runs on")).toBe("CClaude 2 · Opus 5.5 · High, this card only");
    expect([field("Ran on"), field("Time")]).toEqual([null, null]);
    api.line = pick({ cli: "codex", model: "gpt-5.5-codex", effort: "minimal" });
    await draw(card({ stateId: "s-todo", stateName: "To do", stateCategory: "ready" }), []);
    expect(field("Runs on")).toBe("XCodex · gpt-5.5-codex · Minimal, this card only");
  });

  it("after a run: Ran on with the run's CLI and model and the pick's effort, ending with 'this card only', QA's run too", async () => {
    api.line = pick();
    await draw(card(), RUNS);
    expect(field("Ran on")).toBe("CClaude 2 · Opus 5.5 · Max, this card only");
    expect(field("Runs on")).toBeNull();
    expect(field("Time")).toBe("38 min · 212k tokens");
  });

  it("a line from the agent, the project or the default: no 'this card only', and no row before a run", async () => {
    for (const from of ["agent", "project", "default"]) {
      api.line = pick({ from });
      await draw(card(), RUNS);
      expect(field("Ran on"), from).toBe("CClaude 2 · Opus 5.5 · Extra high");
      await draw(card(), []);
      expect([field("Ran on"), field("Runs on")], from).toEqual([null, null]);
    }
  });
});

describe("the foot of a card in Review", () => {
  it("Comment, Send back, Move to and Merge, the primary button", async () => {
    await draw(card());
    expect(footButtons()).toEqual(["Comment", "Send back", "Move to", "Merge"]);
    const merge = buttonIn(foot(), "Merge")!;
    expect(cls(merge)).toEqual(expect.arrayContaining(["btn", "primary"]));
    expect(merge.getAttribute("title")).toBe("Merges its pull request on GitHub; the card moves on");
    expect(buttonIn(foot(), "Send back")!.getAttribute("title")).toBe("Back to In progress, to Frontend Agent, with your comment");
  });

  it("a card not in Review has neither Send back nor Merge", async () => {
    for (const [stateId, stateName, stateCategory] of [["s-prog", "In progress", "in_progress"], ["s-test", "Testing", "testing"], ["s-deploy", "Deploy", "deploy"]]) {
      await draw(card({ stateId, stateName, stateCategory }));
      expect(footButtons(), stateName).not.toContain("Merge");
      expect(footButtons(), stateName).not.toContain("Send back");
    }
  });
});

describe("Merge", () => {
  it("merges the card's pull request (mergeCard with its id), spins meanwhile, and the card moves on", async () => {
    let answer!: (v: Record<string, unknown>) => void;
    api.merge = () => new Promise((r) => { answer = r; });
    await draw(card());
    await click(buttonIn(foot(), "Merge"));
    expect(api.calls).toEqual([["mergeCard", "t45"]]);
    const busy = buttons(foot()).find((b) => text(b).includes("Merging…"));
    expect(busy, "Merging…").toBeTruthy();
    expect(disabled(busy)).toBe(true);
    // GitHub merged it: the backend moves the card to Deploy
    api.task = card({ stateId: "s-deploy", stateName: "Deploy", stateCategory: "deploy", prState: "merged" } as Partial<Task>);
    await act(async () => { answer({ ok: true, done: "merged", card: "moved to Deploy" }); });
    await write();
    expect(field("Column")).toBe("Deploy");
    expect(footButtons()).not.toContain("Merge");
    expect(alert()).toBeUndefined();
  });

  it("a pull request with a failing check is refused with the reason, shown in the foot; the card stays and Merge can be pressed again", async () => {
    const why = "DU-45 isn't merged: 1 check on pull request #7 failed: CI / windows-latest. Re-running failed CI jobs is for the DevOps Agent or Jefsev. Nothing changed.";
    api.merge = () => Promise.reject(new Error(why));
    await draw(card());
    await click(buttonIn(foot(), "Merge"));
    expect(text(alert())).toBe(why);
    expect(field("Column")).toBe("Review");
    const merge = buttonIn(foot(), "Merge");
    expect(disabled(merge)).toBe(false);
    // pressed again: the old reason goes while it tries
    api.merge = () => new Promise(() => {});
    await click(merge);
    expect(alert()).toBeUndefined();
    expect(api.calls.filter((c) => c[0] === "mergeCard").length).toBe(2);
  });

  it("is off while an agent runs on the card, and says why", async () => {
    api.live = [{ runId: "r9", taskId: "t45", agentId: "a-qa" }];
    await draw(card());
    const merge = buttonIn(foot(), "Merge")!;
    expect(disabled(merge)).toBe(true);
    expect(merge.getAttribute("title")).toBe("An agent is working on it: merge once its run has ended");
  });
});

describe("Send back", () => {
  it("makes the foot the comment box; Send back posts your comment, then assigns its builder and moves the card to the bottom of In progress", async () => {
    await draw(card());
    await click(buttonIn(foot(), "Send back"));
    expect(text(container.all().find((n) => cls(n).includes("md-editor")))).toBe("What should change? The card goes back to In progress, to Frontend Agent, with your comment.");
    expect(footButtons()).toEqual(["Send back", "Cancel"]);
    await act(async () => { editor.props!.onChange("The header overlaps the menu on a phone."); });
    await settle();
    await act(async () => { editor.props!.onSave("The header overlaps the menu on a phone."); });
    await settle();
    expect(api.calls).toEqual([
      ["addComment", "t45", "The header overlaps the menu on a phone."],
      ["updateTask", "t45", { assigneeId: "a-dev" }],
      ["listTasks", { projectId: "p1" }],
      ["moveTask", "t45", "s-prog", keyBetween("a7", null)],
    ]);
    expect((api.calls[3][3] as string) > "a7", "below the column's last card").toBe(true);
    // the box closed: the foot's buttons again
    expect(footButtons()).toEqual(["Comment", "Send back", "Move to", "Merge"]);
  });

  it("when the move fails the box stays and says the comment is posted but the card didn't move", async () => {
    api.move = () => Promise.reject(new Error("DU-45 can't move: it is on hold"));
    await draw(card());
    await click(buttonIn(foot(), "Send back"));
    await act(async () => { editor.props!.onChange("Please look again."); });
    await act(async () => { editor.props!.onSave("Please look again."); });
    await settle();
    expect(text(alert())).toBe("Your comment is posted, but the card didn't move: DU-45 can't move: it is on hold");
    expect(footButtons()).toEqual(["Send back", "Cancel"]);
  });

  it("Cancel closes the box without posting or moving", async () => {
    await draw(card());
    await click(buttonIn(foot(), "Send back"));
    await click(buttonIn(foot(), "Cancel"));
    expect(api.calls).toEqual([]);
    expect(footButtons()).toEqual(["Comment", "Send back", "Move to", "Merge"]);
  });

  it("HT-114: never the first work column: a research card goes back to Research with its R&D agent", async () => {
    const rd = { ...team, members: [...team.members, { actorId: "a-rd", name: "R&D Agent", kind: "agent", status: "active", roleKey: "research", handle: "rd", isLead: false, chatEnabled: false }] } as Team;
    const was = team.members;
    team.members = rd.members;
    try {
      api.activity = [moved(T0, "To do", "Research"), moved(T0 + 30 * MIN, "Research", "Review")];
      await draw(card({ assigneeId: "a-rd" } as Partial<Task>), [run({ agentId: "a-rd", agentName: "R&D Agent" })]);
      expect(buttonIn(foot(), "Send back")!.getAttribute("title")).toBe("Back to Research, to R&D Agent, with your comment");
      await click(buttonIn(foot(), "Send back"));
      await act(async () => { editor.props!.onChange("Two more sources."); });
      await act(async () => { editor.props!.onSave("Two more sources."); });
      await settle();
      // the R&D Agent is the assignee already: no updateTask
      expect(api.calls.map((c) => c[0])).toEqual(["addComment", "listTasks", "moveTask"]);
      expect(api.calls.at(-1)!.slice(0, 3)).toEqual(["moveTask", "t45", "s-research"]);
    } finally { team.members = was; }
  });

  it("HT-114: its builder paused: the same column, no one assigned, and the title and placeholder say so", async () => {
    const was = team.members;
    team.members = was.map((m) => (m.actorId === "a-dev" ? { ...m, status: "paused" } : m));
    try {
      await draw(card());
      expect(buttonIn(foot(), "Send back")!.getAttribute("title")).toBe("Back to In progress with your comment. Frontend Agent is paused, so no one is assigned.");
      await click(buttonIn(foot(), "Send back"));
      expect(text(container.all().find((n) => cls(n).includes("md-editor"))))
        .toBe("What should change? The card goes back to In progress with your comment. Frontend Agent is paused, so no one is assigned.");
      await act(async () => { editor.props!.onChange("Fix it."); });
      await act(async () => { editor.props!.onSave("Fix it."); });
      await settle();
      expect(api.calls.map((c) => c[0])).toEqual(["addComment", "listTasks", "moveTask"]);
      expect(api.calls.at(-1)!.slice(0, 3)).toEqual(["moveTask", "t45", "s-prog"]);
    } finally { team.members = was; }
  });

  it("HT-114: a card without a building run: no box, nothing posted or moved, and the line under the buttons", async () => {
    await draw(card(), [RUNS[0]!]);
    expect(buttonIn(foot(), "Send back")!.getAttribute("title")).toBe("This card has no builder's run yet; move it with Move to.");
    await click(buttonIn(foot(), "Send back"));
    expect(container.all().find((n) => cls(n).includes("md-editor"))).toBeUndefined();
    expect(footButtons()).toEqual(["Comment", "Send back", "Move to", "Merge"]);
    expect(text(alert())).toBe("This card has no builder's run yet; move it with Move to.");
    expect(api.calls).toEqual([]);
  });

  it("Comment stays a plain comment: it posts and doesn't move the card", async () => {
    await draw(card());
    await click(buttonIn(foot(), "Comment"));
    expect(footButtons()).toEqual(["Comment", "Cancel"]);
    await act(async () => { editor.props!.onChange("Looks good."); });
    await act(async () => { editor.props!.onSave("Looks good."); });
    await settle();
    expect(api.calls).toEqual([["addComment", "t45", "Looks good."]]);
  });
});
