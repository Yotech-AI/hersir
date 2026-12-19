// HT-153 QA (design/pwa-2/README.md, *The desktop app on the web*, step 1, and *The screens* → "The board is read-only
// first"; Figma Giz-AI B1 and B2): the board on a phone (PhoneBoard) and a card's page (PhoneCardPage), read-only.
// - B1: the project's name in the top bar opens the project picker; the columns are tabs with their counts; the cards are
//   rows (the id in mono, the title, a dot for an agent at work or a card on hold); the read-only line; a pick changes the
//   address in this same step.
// - B2: Back and the card's id; its title, Column, Agent and Priority, the working line with the live dot, Description,
//   Runs and Comments; nothing that writes (no Move to, Run, Stop or comment field); the text box "Ask the Chief about
//   KADE-131" sends "About KADE-131: …" to the chat you write in and opens the chat.
// - Everything is read through lib/boardSource: only the computer's reads are called, and send_chat from the text box.
// React itself renders (react-dom/client) into a small stand-in DOM, as in PhoneBlocks.test.tsx. The api is faked: each
// call is kept and answers what the test says.
import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Comment, LiveRun, Project, Run, Task, Team } from "../../types";

// ---- a stand-in DOM, as much of it as React DOM uses (from pages/TasksWorkDotLive.test.tsx) ----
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
  scrollHeight = 0;
  clientHeight = 0;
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
  querySelector() { return null; }
  value = "";
  scrollIntoView() {}
  focus() {}
  blur() {}
  getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0 }; }
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1, location: { hash: "#/chat" },
  addEventListener() {}, removeEventListener() {}, dispatchEvent() { return true; },
  matchMedia: () => ({ matches: true, addEventListener() {}, removeEventListener() {} }) };
// oninput: React DOM sees the input event, so a typed text box changes as in a browser
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, hidden: false, oninput: null });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
vi.stubGlobal("requestAnimationFrame", (f: () => void) => { f(); return 0; });
vi.stubGlobal("CustomEvent", class { constructor(public type: string, public init?: unknown) {} });
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** An event at `target`, through the listeners on the way as a browser calls them (capture down, then bubble up). */
function fire(target: FakeNode, type: string) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
}
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ").filter(Boolean);
const has = (n: FakeNode, c: string) => cls(n).includes(c);


// ---- the api, faked: every call kept; an answer the test didn't give never comes ----
const h = vi.hoisted(() => ({ calls: [] as [string, unknown[]][], answers: {} as Record<string, (...a: unknown[]) => unknown>,
  went: [] as unknown[], replaced: [] as unknown[] }));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => {
      h.calls.push([k, a]);
      const f = h.answers[k];
      return f ? Promise.resolve().then(() => f(...a)) : new Promise(() => {});
    };
  }
  return out;
});
vi.mock("./usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => true, useVisualViewport: () => {} }));
vi.mock("../MarkdownView", () => ({ MarkdownView: ({ md }: { md: string }) => md }));
vi.mock("../../router", async (orig) => {
  const real = await orig<typeof import("../../router")>();
  return { ...real, go: (r: unknown) => { h.went.push(r); } };
});
vi.mock("./back", async (orig) => ({ ...(await orig<Record<string, unknown>>()), replaceRoute: (r: unknown) => { h.replaced.push(r); } }));

const { createRoot } = await import("react-dom/client");
const { PhoneBoard } = await import("./PhoneBoard");
const { PhoneCardPage } = await import("./PhoneCardPage");

/** The computer's reads the board may make, and the change events it listens to (to read again); anything else it called
 *  would be a write. */
const READS = ["listProjects", "getTeam", "listTasks", "itemId", "getTask", "listRuns", "liveRuns", "listComments", "onRowsChanged", "onRunsChanged"];
const writes = () => h.calls.map(([k]) => k).filter((k) => !READS.includes(k));

// ---- drawing ----
let roots: { unmount: () => void }[] = [];
async function settle() { await act(async () => { for (let i = 0; i < 30; i++) await Promise.resolve(); }); }
async function draw(el: React.ReactNode): Promise<FakeNode> {
  const box = doc.createElement("div");
  body.appendChild(box);
  const root = createRoot(box as unknown as Element);
  roots.push(root);
  await act(async () => { root.render(el); });
  await settle();
  return box;
}
const find = (box: FakeNode, f: (n: FakeNode) => boolean) => box.all().filter((n) => n.nodeType === 1 && f(n));
const byClass = (box: FakeNode, c: string) => find(box, (n) => has(n, c));
const buttons = (box: FakeNode) => find(box, (n) => n.nodeName === "BUTTON");
const dots = (box: FakeNode) => byClass(box, "status-dot").map((n) => n.getAttribute("data-status"));
async function tap(n: FakeNode) { await act(async () => { fire(n, "click"); }); await settle(); }

afterEach(async () => {
  await act(async () => { for (const r of roots) r.unmount(); });
  roots = []; body.childNodes = []; h.calls = []; h.answers = {}; h.went = []; h.replaced = [];
});

const NOW = Date.now();
const MIN = 60_000;
const team = (): Team => ({
  id: "team1", name: "Team", labels: [], members: [{ actorId: "a-fe", name: "Frontend Agent" }],
  states: [
    { id: "s-backlog", name: "Backlog", category: "backlog", sortKey: "a" },
    { id: "s-todo", name: "To do", category: "unstarted", sortKey: "b" },
    { id: "s-doing", name: "In progress", category: "started", sortKey: "c" },
    { id: "s-done", name: "Done", category: "done", sortKey: "d" },
  ],
} as unknown as Team);
const task = (n: number, o: Partial<Task> = {}): Task => ({
  id: `t${n}`, identifier: `KADE-${n}`, title: `Card ${n}`, projectId: "p1", stateId: "s-backlog", stateName: "Backlog", sortKey: String(n),
  priority: 0, hold: null, withLead: false, archivedAt: null, assigneeName: null, descriptionMd: "", ...o,
} as unknown as Task);
const projects = () => [
  { id: "p1", key: "KADE", name: "Kade portal", teamId: "team1", openTasks: 4, status: "active", updatedAt: 9 },
  { id: "p2", key: "OO", name: "Oranjeuil", teamId: "team1", openTasks: 1, status: "active", updatedAt: 5 },
] as unknown as Project[];

function answerBoard() {
  h.answers.listProjects = projects;
  h.answers.getTeam = team;
  h.answers.listTasks = () => [
    task(1), task(2), task(3, { hold: "Which colour?" } as Partial<Task>),
    task(4, { stateId: "s-doing", stateName: "In progress" }),
  ];
  h.answers.liveRuns = () => [{ runId: "r1", taskId: "t4", agentId: "a-fe" }] as LiveRun[];
  h.answers.listRuns = () => [{ id: "r1", agentName: "Frontend Agent", status: "running", createdAt: NOW - 12 * MIN, startedAt: NOW - 12 * MIN }] as unknown as Run[];
}

const board = () => draw(<PhoneBoard ask host="PC" menu={<span data-menu="" />} places={<nav className="places" />} />);
const tabs = (box: FakeNode) => find(box, (n) => n.getAttribute("role") === "tab");
const tabText = (t: FakeNode) => `${byClass(t, "pbd-name")[0]!.textContent} ${byClass(t, "pbd-count")[0]!.textContent}`;

// ---------- B1 ----------

describe("B1: the board on a phone, read-only", () => {
  it("the project's name in the top bar, the columns as tabs with their counts, the read-only line, and only reads", async () => {
    answerBoard();
    const box = await board();
    const title = byClass(box, "phone-title")[0]!;
    expect(title.textContent).toBe("Kade portal");
    const name = find(title, (n) => n.nodeName === "BUTTON")[0]!;
    expect(name.getAttribute("aria-haspopup")).toBe("dialog");
    expect(name.getAttribute("aria-label")).toBe("Kade portal. Switch project");
    expect(tabs(box).map(tabText)).toEqual(["Backlog 3", "To do 0", "In progress 1", "Done 0"]);
    expect(byClass(box, "pbd-readonly")[0]!.textContent).toBe("Read-only on the phone. Ask the Chief to move or change a card.");
    expect(find(box, (n) => n.getAttribute("data-menu") === "").length).toBe(1);
    expect(byClass(box, "places").length).toBe(1);
    expect(writes()).toEqual([]);
  });

  it("it opens at the column an agent works in: its row has the id in mono, the title and the live dot with who and how long", async () => {
    answerBoard();
    const box = await board();
    const on = tabs(box).find((t) => t.getAttribute("aria-selected") === "true")!;
    expect(tabText(on)).toBe("In progress 1");
    const rows = byClass(box, "pbd-row");
    expect(rows.length).toBe(1);
    expect(rows[0]!.getAttribute("href")).toBe("#/task/KADE-4");
    expect(byClass(rows[0]!, "id")[0]!.textContent).toBe("KADE-4");
    expect(byClass(rows[0]!, "pbd-title")[0]!.textContent).toBe("Card 4");
    expect(byClass(rows[0]!, "pbd-state")[0]!.textContent).toBe("Frontend Agent is working · 12 min");
    expect(dots(box)).toEqual(["live"]);
  });

  it("another tab shows its cards (a card on hold for you with the gold dot), or says it has none", async () => {
    answerBoard();
    const box = await board();
    await tap(tabs(box).find((t) => tabText(t) === "Backlog 3")!);
    expect(byClass(box, "pbd-row").map((r) => r.getAttribute("href"))).toEqual(["#/task/KADE-1", "#/task/KADE-2", "#/task/KADE-3"]);
    expect(byClass(box, "pbd-state").map((n) => n.textContent)).toEqual(["On hold"]);
    expect(dots(box)).toEqual(["needs"]);
    await tap(tabs(box).find((t) => tabText(t) === "To do 0")!);
    expect(byClass(box, "pbd-row")).toEqual([]);
    expect(byClass(box, "pbd-note")[0]!.textContent).toBe("No cards in To do.");
    expect(writes()).toEqual([]);
  });

  it("the project picker: Projects, each with its open cards, the current one ticked; a pick changes the address in this step", async () => {
    answerBoard();
    const box = await board();
    await tap(find(byClass(box, "phone-title")[0]!, (n) => n.nodeName === "BUTTON")[0]!);
    const sheet = find(box, (n) => n.getAttribute("role") === "dialog")[0] ?? find(body, (n) => n.getAttribute("role") === "dialog")[0]!;
    expect(sheet.textContent).toContain("Projects");
    const rows = find(sheet, (n) => n.getAttribute("data-project") !== null);
    expect(rows.map((r) => [r.getAttribute("data-project"), byClass(r, "computer-name")[0]!.textContent, byClass(r, "computer-state")[0]!.textContent,
      r.getAttribute("aria-current")])).toEqual([["p1", "Kade portal", "4 open cards", "true"], ["p2", "Oranjeuil", "1 open card", null]]);
    await tap(rows[1]!);
    expect(h.replaced).toEqual([{ page: "board", project: "p2" }]);
    expect(writes()).toEqual([]);
  });

  it("a computer without projects says so; nothing on the board writes", async () => {
    h.answers.listProjects = () => [];
    const box = await board();
    expect(byClass(box, "pbd-note")[0]!.textContent).toBe("No projects on PC yet.");
    expect(byClass(box, "phone-title")[0]!.textContent).toBe("Board");
    expect(tabs(box)).toEqual([]);
  });

  it("the address's project (#/board/project/<id>) opens that project's board", async () => {
    answerBoard();
    await draw(<PhoneBoard project="p2" ask host="PC" menu={null} places={null} />);
    expect(h.calls.find(([k]) => k === "listTasks")?.[1]).toEqual([{ projectId: "p2" }]);
  });
});

// ---------- B2 ----------

function answerCard() {
  h.answers.itemId = () => "t131";
  h.answers.getTask = () => task(131, { identifier: "KADE-131", title: "The board on a phone", stateName: "In progress", priority: 2,
    descriptionMd: "Read-only first." } as Partial<Task>);
  h.answers.listRuns = () => [
    { id: "r2", agentName: "Frontend", status: "running", createdAt: NOW - 12 * MIN, startedAt: NOW - 12 * MIN, endedAt: null },
    { id: "r1", agentName: "Frontend", status: "succeeded", outcome: "ready_for_testing", createdAt: NOW - 30 * 60 * MIN,
      startedAt: NOW - 30 * 60 * MIN, endedAt: NOW - 25 * 60 * MIN },
  ] as unknown as Run[];
  h.answers.listComments = () => [{ id: "c1", authorName: "QA", bodyMd: "Looks good on WebKit.", createdAt: NOW - 60 * MIN }] as Comment[];
  h.answers.liveRuns = () => [{ runId: "r2", taskId: "t131", agentId: "a-fe" }] as LiveRun[];
}

describe("B2: a card's page on a phone, read-only", () => {
  it("Back and the card's id; its title, Column, Agent, Priority, the working line, Description, Runs and Comments", async () => {
    answerCard();
    const box = await draw(<PhoneCardPage id="KADE-131" />);
    const top = byClass(box, "phone-top")[0]!;
    expect(buttons(top).map((b) => b.getAttribute("aria-label"))).toEqual(["Back"]);
    expect(byClass(top, "pcp-id")[0]!.textContent).toBe("KADE-131");
    expect(has(byClass(top, "pcp-id")[0]!, "id")).toBe(true);
    expect(byClass(box, "pcp-title")[0]!.textContent).toBe("The board on a phone");
    expect(byClass(box, "pcp-prop").map((p) => [find(p, (n) => n.nodeName === "DT")[0]!.textContent, find(p, (n) => n.nodeName === "DD")[0]!.textContent]))
      .toEqual([["Column", "In progress"], ["Agent", "Frontend"], ["Priority", "High"]]);
    expect(byClass(box, "pcp-state")[0]!.textContent).toBe("Frontend is working · 12 min");
    expect(byClass(box, "pcp-head").map((n) => n.textContent)).toEqual(["Description", "Runs", "Comments"]);
    expect(byClass(box, "pcp-description")[0]!.textContent).toBe("Read-only first.");
    expect(byClass(box, "pcp-run").map((n) => n.textContent)).toEqual(["Frontend · started 12 min ago", "Frontend · yesterday · ready for testing"]);
    expect(byClass(box, "pcp-comment-head").map((n) => n.textContent)).toEqual(["QA · 1 h ago"]);
    expect(byClass(box, "pcp-comment")[0]!.textContent).toContain("Looks good on WebKit.");
    expect(dots(box)).toEqual(["live", "live", "success"]);
    // no Places bar on a page one level down
    expect(byClass(box, "places")).toEqual([]);
  });

  it("nothing writes: only Back and Send, no Move to, Run, Stop or comment field; one text box", async () => {
    answerCard();
    const box = await draw(<PhoneCardPage id="KADE-131" />);
    expect(buttons(box).map((b) => b.getAttribute("aria-label"))).toEqual(["Back", "Send"]);
    expect(box.textContent).not.toMatch(/Move to|\bRun\b|\bStop\b|Add a comment|Open this on a computer/);
    expect(find(box, (n) => n.nodeName === "TEXTAREA" || n.nodeName === "INPUT").length).toBe(1);
    expect(writes()).toEqual([]);
  });

  it("the text box says Ask the Chief about KADE-131; what is typed goes to the chat you write in, the card named first, and the chat opens", async () => {
    answerCard();
    h.answers.mainChat = () => ({ id: "chat1" });
    h.answers.sendChat = () => null;
    const box = await draw(<PhoneCardPage id="KADE-131" />);
    const field = find(box, (n) => n.nodeName === "TEXTAREA")[0]!;
    expect(field.getAttribute("placeholder")).toBe("Ask the Chief about KADE-131");
    expect(field.getAttribute("aria-label")).toBe("Ask the Chief about KADE-131");
    const send = buttons(box).find((b) => b.getAttribute("aria-label") === "Send")!;
    // empty: Send is off, and a submit sends nothing
    expect(send.hasAttribute("disabled")).toBe(true);
    await act(async () => { fire(find(box, (n) => n.nodeName === "FORM")[0]!, "submit"); });
    await settle();
    expect(h.calls.map(([k]) => k)).not.toContain("sendChat");
    // typed
    field.value = "why is this on hold?";
    await act(async () => { fire(field, "input"); });
    await settle();
    expect(send.hasAttribute("disabled")).toBe(false);
    await act(async () => { fire(find(box, (n) => n.nodeName === "FORM")[0]!, "submit"); });
    await settle();
    expect(h.calls.filter(([k]) => k === "sendChat").map(([, a]) => a.slice(0, 2))).toEqual([["chat1", "About KADE-131: why is this on hold?"]]);
    expect(h.went).toEqual([{ page: "chat" }]);
    // the only call that isn't a read
    expect(writes()).toEqual(["mainChat", "sendChat"]);
  });

  it("a send that fails says why and keeps the text, and the chat doesn't open", async () => {
    answerCard();
    h.answers.mainChat = () => ({ id: "chat1" });
    h.answers.sendChat = () => { throw new Error("PC is asleep"); };
    const box = await draw(<PhoneCardPage id="KADE-131" />);
    const field = find(box, (n) => n.nodeName === "TEXTAREA")[0]!;
    field.value = "still there?";
    await act(async () => { fire(field, "input"); });
    await settle();
    await act(async () => { fire(find(box, (n) => n.nodeName === "FORM")[0]!, "submit"); });
    await settle();
    expect(find(box, (n) => n.getAttribute("role") === "alert")[0]!.textContent).toBe("PC is asleep");
    expect(field.value).toBe("still there?");
    expect(h.went).toEqual([]);
  });

  it("a card nobody works on, on hold for you: On hold with the gold dot; no text, runs or comments said in their sections", async () => {
    h.answers.getTask = () => task(7, { hold: "Which colour?", priority: 0 } as Partial<Task>);
    h.answers.listRuns = () => [];
    h.answers.listComments = () => [];
    h.answers.liveRuns = () => [];
    const box = await draw(<PhoneCardPage id="t7" />);
    expect(h.calls.map(([k]) => k)).not.toContain("itemId");
    expect(byClass(box, "pcp-state")[0]!.textContent).toBe("On hold");
    expect(dots(box)).toEqual(["needs"]);
    expect(byClass(box, "pcp-prop").map((p) => find(p, (n) => n.nodeName === "DD")[0]!.textContent)).toEqual(["Backlog", "None", "None"]);
    expect(byClass(box, "pcp-none").map((n) => n.textContent)).toEqual(["No description.", "No runs yet.", "No comments yet."]);
  });
});
