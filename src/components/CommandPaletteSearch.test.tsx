// HT-28 QA: the search (components/CommandPalette.tsx, Figma hersir-slim frame 26), opened by Ctrl+K or the search icon.
// Typing asks the host's search (src/api.ts search, HT-27) once typing rests, and shows its hits in groups (Messages, Cards,
// Pull requests, Files) with the matching words marked; a message says who wrote it and when, and the earlier chat it is in;
// a card its id, title and column; a pull request its number and state. The chips narrow it to one group, with their counts;
// All projects narrows it to one project. ↑ and ↓ move, Enter on a message shows it in its chat (#/chat?at=<id>, an earlier
// chat's #/chat/<chat id>?at=<id>), on a card or a pull request opens a Card tab beside the chat. Projects, clients and Memory
// notes stay under Everything. A small hook runtime stands in for React (the palette runs as a function, its effects by
// their deps), as in AppSidebarKey.test.tsx; the rows' content is rendered to HTML. The api, the router and the side panel
// are fakes.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { SearchMatch, SearchResults } from "../types";

const h = vi.hoisted(() => ({
  slots: [] as unknown[],
  slot: 0,
  effects: [] as { deps?: unknown[]; cleanup?: unknown }[],
  effect: 0,
  queued: [] as (() => void)[],
  /** What search was asked: [query, scope, projectId]. */
  searched: [] as unknown[][],
  /** How the fake host answers a search; by default with `results`. */
  answer: null as null | ((query: string, scope: string, project: string | null, limit?: number | null) => Promise<unknown>),
  went: [] as unknown[],
  tabs: [] as string[],
  web: false,
}));

vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = (init: unknown) => {
    const k = h.slot++;
    if (!(k in h.slots)) h.slots[k] = typeof init === "function" ? (init as () => unknown)() : init;
    return [h.slots[k], (v: unknown) => { h.slots[k] = typeof v === "function" ? (v as (x: unknown) => unknown)(h.slots[k]) : v; }];
  };
  const useRef = (current: unknown) => {
    const k = h.slot++;
    if (!(k in h.slots)) h.slots[k] = { current };
    return h.slots[k];
  };
  const useEffect = (f: () => unknown, deps?: unknown[]) => {
    const k = h.effect++;
    const was = h.effects[k];
    if (was && deps && was.deps && deps.length === was.deps.length && deps.every((d, i) => Object.is(d, was.deps![i]))) return;
    h.queued.push(() => {
      if (typeof was?.cleanup === "function") (was.cleanup as () => void)();
      h.effects[k] = { deps, cleanup: f() };
    });
  };
  const useMemo = (f: () => unknown) => f();
  return { ...R, useState, useRef, useEffect, useMemo, default: { ...R, useState, useRef, useEffect, useMemo } };
});
vi.mock("../api", () => ({
  listTasks: () => Promise.resolve([{ id: "t9", identifier: "KADE-9", title: "Webhook retries" }]),
  listProjects: () => Promise.resolve([{ id: "p1", name: "Kade portal", number: "2026-011", key: "KADE" }, { id: "p2", name: "Havn", number: "2026-012", key: "HAV" }]),
  listClients: () => Promise.resolve([{ id: "c1", name: "Webhook Logistics", city: "Amsterdam" }]),
  memoryNotes: () => Promise.resolve([{ id: "n1", path: "Clients/Webhook setup" }]),
  // the side panel watches the terminals once a tab opens
  terminalList: () => Promise.resolve([]),
  onTerminalsChanged: () => Promise.resolve(() => {}),
  search: (...a: unknown[]) => {
    h.searched.push(a);
    return h.answer ? h.answer(a[0] as string, a[1] as string, a[2] as string | null, a[3] as number | null | undefined) : Promise.resolve(results());
  },
}));
vi.mock("../router", () => ({ go: (r: unknown) => { h.went.push(r); } }));
// the side panel's own store, so where a Card tab lands can be seen; the calls are counted too
vi.mock("../lib/chatSide", async (orig) => {
  const real = await orig<typeof import("../lib/chatSide")>();
  return { ...real, openCardTab: (id: string) => { h.tabs.push(id); real.openCardTab(id); } };
});
vi.mock("../lib/webApp", () => ({ isWebApp: () => h.web }));

const win = { location: { hash: "#/board" } };
vi.stubGlobal("window", win);

const { CommandPalette } = await import("./CommandPalette");

// ---- what the host finds for "webhook" ----
const NOW = Date.now();
const msg = (n: number, o: Partial<Extract<SearchMatch, { kind: "message" }>> = {}): SearchMatch => ({ kind: "message", id: `m${n}`, threadId: "main",
  threadTitle: "Chat with the Chief", earlier: false, role: "user", authorName: "Jeffrey", createdAt: NOW, snippet: `The webhook fails, ${n}`, ranges: [[4, 11]], ...o });
const card: SearchMatch = { kind: "card", id: "t1", identifier: "KADE-41", title: "Webhook retries", column: "In progress", category: "started", projectId: "p1",
  updatedAt: NOW, snippet: "Webhook retries", ranges: [[0, 7]] };
const pr: SearchMatch = { kind: "pull_request", taskId: "t2", identifier: "KADE-42", title: "Retry the webhook", number: 418, state: "merged",
  url: "https://github.com/x/y/pull/418", branch: "b", projectId: "p1", updatedAt: NOW, snippet: "Retry the webhook", ranges: [[10, 17]] };
const fileOnMessage: SearchMatch = { kind: "file", id: "f1", name: "webhook-log.txt", mime: "text/plain", sizeBytes: 10, createdAt: NOW, ownerType: "chat_message",
  messageId: "m77", threadId: "c-old", earlier: true, taskId: null, identifier: null, snippet: "webhook-log.txt", ranges: [[0, 7]] };
const fileOnCard: SearchMatch = { kind: "file", id: "f2", name: "webhook.png", mime: "image/png", sizeBytes: 10, createdAt: NOW, ownerType: "task",
  messageId: null, threadId: null, earlier: false, taskId: "t1", identifier: "KADE-41", snippet: "webhook.png", ranges: [[0, 7]] };
const messages = [
  msg(1),
  msg(2, { role: "agent", authorName: "Chief Kade", earlier: true, threadId: "c-old", threadTitle: "An old plan" }),
  msg(3), msg(4), msg(5), msg(6), msg(7),
];
function results(over: Partial<SearchResults> = {}): SearchResults {
  return {
    query: "webhook", scope: "all", projectId: null,
    groups: [
      { scope: "messages", total: 12, hits: messages },
      { scope: "cards", total: 1, hits: [card] },
      { scope: "pull_requests", total: 1, hits: [pr] },
      { scope: "files", total: 2, hits: [fileOnMessage, fileOnCard] },
    ],
    counts: { messages: 12, cards: 1, pullRequests: 1, files: 2 }, messagesSearched: 2318, ...over,
  };
}

// ---- the runtime ----
type Props = Record<string, unknown> & { children?: ReactNode; className?: string };
let tree: ReactElement<Props> | null = null;
const props = { open: true, onClose: vi.fn() };
/** The palette's render: the hooks in their slots, then the effects whose deps changed, until none did. */
function render() {
  for (let pass = 0; pass < 6; pass++) {
    h.slot = 0; h.effect = 0;
    tree = (CommandPalette as unknown as (p: typeof props) => ReactElement<Props> | null)(props);
    const q = h.queued.splice(0);
    if (!q.length) break;
    q.forEach((f) => f());
  }
  return tree;
}
/** Lets promises and the typing's rest (120 ms) pass, then renders. */
async function rest(ms = 130) {
  await vi.advanceTimersByTimeAsync(ms);
  render();
}
async function open() {
  h.slots = []; h.effects = []; h.queued = [];
  render();
  await rest(0);
}
function all(): ReactElement<Props>[] {
  const walk = (n: ReactNode): ReactElement<Props>[] => {
    if (!n || typeof n !== "object") return [];
    if (Array.isArray(n)) return n.flatMap(walk);
    const e = n as ReactElement<Props>;
    return [e, ...walk(e.props?.children)];
  };
  return walk(tree);
}
const html = () => renderToStaticMarkup(tree!);
const field = () => all().find((e) => e.type === "input")!;
const rows = () => all().filter((e) => e.type === "button" && /\bpal-item\b/.test(String(e.props.className)));
const activeAt = () => rows().findIndex((e) => /\bactive\b/.test(String(e.props.className)));
const rowHtml = (i: number) => renderToStaticMarkup(rows()[i]!);
const chip = (label: string) => all().find((e) => e.type === "button" && /\bpal-scope\b/.test(String(e.props.className)) &&
  renderToStaticMarkup(e).replace(/<[^>]+>/g, "").startsWith(label))!;
const groups = () => [...html().matchAll(/<div class="pal-group">([^<]*)<\/div>/g)].map((m) => m[1]);
async function type(text: string) {
  (field().props.onChange as (e: unknown) => void)({ target: { value: text } });
  render();
  await rest();
}
function key(name: string) {
  let prevented = false;
  (field().props.onKeyDown as (e: unknown) => void)({ key: name, preventDefault: () => { prevented = true; } });
  render();
  return prevented;
}

beforeEach(() => {
  vi.useFakeTimers();
  h.searched = []; h.answer = null; h.went = []; h.tabs = []; h.web = false;
  win.location.hash = "#/board";
  props.onClose = vi.fn();
});
afterEach(() => { vi.useRealTimers(); });

describe("typing shows grouped hits with the match marked", () => {
  it("asks the host once typing rests, with the words, Everything and all projects", async () => {
    await open();
    (field().props.onChange as (e: unknown) => void)({ target: { value: "we" } });
    render();
    await rest(50);
    (field().props.onChange as (e: unknown) => void)({ target: { value: "webhook " } });
    render();
    await rest(50);
    expect(h.searched, "nothing while typing").toEqual([]);
    await rest(100);
    expect(h.searched).toEqual([["webhook", "all", null]]);
  });

  it("shows Messages, Cards, Pull requests and Files under their headings, the words marked in each", async () => {
    await open();
    await type("webhook");
    expect(groups().slice(0, 4)).toEqual(["Messages", "Cards", "Pull requests", "Files"]);
    const page = html();
    expect(page).toContain("<mark>webhook</mark>");
    expect(page).toContain("<mark>Webhook</mark>");
    // a message: who wrote it, when, its line; the Chief's by its name, in the earlier chat it is in
    expect(rowHtml(0)).toMatch(/<b>You<\/b><span class="faint">Today \d\d:\d\d<\/span>/);
    expect(rowHtml(0)).toContain("<span>The </span><mark>webhook</mark><span> fails, 1</span>");
    expect(rowHtml(0)).not.toContain("pal-where");
    expect(rowHtml(1)).toContain("<b>Chief Kade</b>");
    expect(rowHtml(1)).toContain('<span class="faint pal-where">in An old plan</span>');
    // a card: its id, its title with the match, its column
    const cardRow = rows().findIndex((e) => /pal-card/.test(String(e.props.className)));
    expect(rowHtml(cardRow)).toMatch(/<span class="id">KADE-41<\/span>.*<mark>Webhook<\/mark><span> retries<\/span>.*<span class="badge">In progress<\/span>/);
    // a pull request: its number, its title, its state
    const prRow = rows().findIndex((e) => /pal-pull_request/.test(String(e.props.className)));
    expect(rowHtml(prRow)).toMatch(/<span class="id">#418<\/span>.*Retry the <\/span><mark>webhook<\/mark>.*<span class="badge info">Merged<\/span>/);
    // a file: its name, and where it is
    const fileRows = rows().filter((e) => /pal-file/.test(String(e.props.className))).map((e) => renderToStaticMarkup(e));
    expect(fileRows[0]).toContain("an earlier chat");
    expect(fileRows[1]).toContain("KADE-41");
  });

  it("shows the chips with their counts, the project filter, and the foot with the keys and the messages searched", async () => {
    await open();
    expect(html(), "no counts before a search").not.toContain('class="n"');
    await type("webhook");
    const page = html();
    for (const [label, n] of [["Messages", 12], ["Cards", 1], ["Pull requests", 1], ["Files", 2]] as const) {
      expect(page).toContain(`${label}<span class="n">${n}</span>`);
    }
    expect(page).toMatch(/aria-pressed="true">Everything<\/button>/);
    expect(page).toContain("<span>All projects</span>");
    expect(page).toContain('<span class="kbd" aria-hidden="true">Esc</span>');
    expect(page).toContain("<span>↑↓ to move · Enter shows it in the chat · Esc closes</span>");
    expect(page).toContain("<span>2,318 messages searched, also the ones not loaded</span>");
  });

  it("under Everything: five messages, then Show all 12 messages, which shows Messages alone", async () => {
    await open();
    await type("webhook");
    const all12 = rows().findIndex((e) => renderToStaticMarkup(e).includes("Show all 12 messages"));
    expect(all12, "the row after the first five").toBe(5);
    for (let i = 0; i < 5; i++) key("ArrowDown");
    expect(html()).toContain("Enter shows all messages · Esc closes");
    key("Enter");
    expect(props.onClose).not.toHaveBeenCalled();
    await rest();
    expect(h.searched.at(-1)).toEqual(["webhook", "messages", null]);
    expect(html()).toMatch(/aria-pressed="true">Messages<span class="n">12<\/span><\/button>/);
  });

  // the host gives at most `limit` hits a group: 20 when not given, at most 200 (src/api.ts search, HT-27)
  it("Show all 47 messages shows all 47, not only the first 20 the host gives by default", async () => {
    const all47 = Array.from({ length: 47 }, (_, i) => msg(100 + i));
    h.answer = (_q, scope, _p, limit) => {
      const n = Math.min(200, Math.max(1, limit ?? 20));
      const hits = scope === "all" || scope === "messages" ? all47.slice(0, n) : [];
      return Promise.resolve(results({ scope: scope as SearchResults["scope"], groups: hits.length ? [{ scope: "messages", total: 47, hits }] : [],
        counts: { messages: 47, cards: 0, pullRequests: 0, files: 0 } }));
    };
    await open();
    await type("webhook");
    const more = rows().findIndex((e) => renderToStaticMarkup(e).includes("Show all 47 messages"));
    expect(more).toBe(5);
    (rows()[more]!.props.onClick as () => void)();
    render();
    await rest();
    expect(html()).toMatch(/aria-pressed="true">Messages<span class="n">47<\/span>/);
    expect(rows().filter((e) => /pal-message/.test(String(e.props.className))), "every message the chip counts").toHaveLength(47);
  });

  // HT-28 QA round 2: in one scope the search asks the host for as many hits as the chip counts (at most 200), also after a
  // new query or project there; over 200 a line under the list says so. Everything and 20 or less still ask for the host's 20.
  /** The host with `totalFor(query)` messages for a query: as many hits as `limit` asks for (20 when not given, at most 200). */
  function manyMessages(totalFor: (q: string) => number) {
    h.answer = (q, scope, _p, limit) => {
      const total = totalFor(q);
      const n = Math.min(total, 200, Math.max(1, limit ?? 20));
      const hits = scope === "all" || scope === "messages" ? Array.from({ length: n }, (_, i) => msg(100 + i)) : [];
      return Promise.resolve(results({ scope: scope as SearchResults["scope"], groups: hits.length ? [{ scope: "messages", total, hits }] : [],
        counts: { messages: total, cards: 0, pullRequests: 0, files: 0 } }));
    };
  }
  const messageRows = () => rows().filter((e) => /pal-message/.test(String(e.props.className)));

  it("the Messages chip with 47 asks the host for all 47 at once, and lists them", async () => {
    manyMessages(() => 47);
    await open();
    await type("webhook");
    expect(h.searched).toEqual([["webhook", "all", null]]);
    (chip("Messages").props.onClick as () => void)();
    render();
    await rest();
    expect(h.searched.at(-1)).toEqual(["webhook", "messages", null, 47]);
    expect(messageRows()).toHaveLength(47);
    expect(html(), "no line under them: all are there").not.toContain("The first");
  });

  it("a new query or project in Messages with more hits than the host gave asks again, for all of them", async () => {
    const totals: Record<string, number> = { webhook: 47, webhooks: 90 };
    manyMessages((q) => totals[q] ?? 0);
    await open();
    (chip("Messages").props.onClick as () => void)(); // before any query: no count known yet
    render();
    await type("webhook");
    await rest();
    expect(h.searched).toEqual([["webhook", "messages", null], ["webhook", "messages", null, 47]]);
    expect(messageRows()).toHaveLength(47);
    await type("webhooks");
    await rest();
    expect(h.searched.slice(2)).toEqual([["webhooks", "messages", null, 47], ["webhooks", "messages", null, 90]]);
    expect(messageRows()).toHaveLength(90);
    expect(html()).toMatch(/aria-pressed="true">Messages<span class="n">90<\/span>/);
    // a project keeps asking for all of them
    (all().find((e) => e.type === "select")!.props.onChange as (e: unknown) => void)({ target: { value: "p1" } });
    render();
    await rest();
    expect(h.searched.at(-1)).toEqual(["webhooks", "messages", "p1", 90]);
    expect(messageRows()).toHaveLength(90);
  });

  it("Show all 1,234 messages shows the first 200, the most the host gives, and says so under them", async () => {
    manyMessages(() => 1234);
    await open();
    await type("webhook");
    const more = rows().findIndex((e) => renderToStaticMarkup(e).includes("Show all 1234 messages"));
    expect(more).toBe(5);
    (rows()[more]!.props.onClick as () => void)();
    render();
    await rest();
    expect(h.searched.slice(1)).toEqual([["webhook", "messages", null, 200]]);
    expect(messageRows()).toHaveLength(200);
    expect(html()).toContain('<div class="pal-empty">The first 200 of 1,234 messages. Type more words to find the others.</div>');
    // back under Everything: the host's 20 a group again, five shown, no line
    (chip("Everything").props.onClick as () => void)();
    render();
    await rest();
    expect(h.searched.at(-1)).toEqual(["webhook", "all", null]);
    expect(messageRows()).toHaveLength(5);
    expect(html()).not.toContain("The first");
  });

  it("keeps projects, clients and Memory notes under Everything, not cards from the device; a scope or a project leaves them out", async () => {
    await open();
    await type("webhook");
    expect(groups()).toEqual(["Messages", "Cards", "Pull requests", "Files", "Clients", "Notes"]);
    expect(html()).not.toContain("Webhook retries</span><span class=\"kind\">Task</span>");
    await type("kade");
    expect(groups()).toContain("Projects");
    (chip("Cards").props.onClick as () => void)();
    render();
    await rest();
    expect(h.searched.at(-1)).toEqual(["kade", "cards", null]);
    expect(groups()).not.toContain("Projects");
  });

  it("says when nothing matches, and shows the host's error", async () => {
    await open();
    h.answer = () => Promise.resolve(results({ groups: [], counts: { messages: 0, cards: 0, pullRequests: 0, files: 0 }, messagesSearched: 2318 }));
    await type("zzzq");
    expect(html()).toContain('<div class="pal-empty">Nothing matches “zzzq”</div>');
    h.answer = () => Promise.reject("The search failed: the database is locked");
    await type("zzzqq");
    expect(html()).toContain('<div class="pal-empty bad" role="alert">The search failed: the database is locked</div>');
  });

  it("leaves out an answer to an older question that comes late", async () => {
    await open();
    let late: (r: SearchResults) => void = () => {};
    h.answer = (q) => (q === "web" ? new Promise((ok) => { late = ok; }) : Promise.resolve(results()));
    await type("web");
    h.answer = () => Promise.resolve(results());
    await type("webhook");
    expect(groups()[0]).toBe("Messages");
    late(results({ groups: [{ scope: "cards", total: 1, hits: [card] }], counts: { messages: 0, cards: 1, pullRequests: 0, files: 0 } }));
    await rest(0);
    expect(groups()[0], "still the answer for webhook").toBe("Messages");
    expect(html()).toContain("Messages<span class=\"n\">12</span>");
  });
});

describe("the arrow keys and Enter", () => {
  it("↓ and ↑ move through the rows of every group, and stop at either end", async () => {
    await open();
    await type("webhook");
    expect(activeAt()).toBe(0);
    expect(key("ArrowDown"), "the field's cursor doesn't move").toBe(true);
    expect(activeAt()).toBe(1);
    for (let i = 0; i < 40; i++) key("ArrowDown");
    expect(activeAt()).toBe(rows().length - 1);
    key("ArrowUp");
    expect(activeAt()).toBe(rows().length - 2);
    for (let i = 0; i < 40; i++) key("ArrowUp");
    expect(activeAt()).toBe(0);
  });

  it("Enter on a message in your chat shows it there, marked: #/chat?at=<id>", async () => {
    await open();
    await type("webhook");
    expect(key("Enter")).toBe(true);
    expect(props.onClose).toHaveBeenCalledTimes(1);
    expect(h.went).toEqual([{ page: "chat", at: "m1" }]);
  });

  // HT-28 QA round 2: Enter on the hit the address names already leaves the address as it is, so the chat is told to show
  // the message again (hersir:show-message with its id, components/chat/ChatThread.tsx), after it went there
  it("Enter on a message says to show it again, by its id, after going to it: the address may name it already", async () => {
    const sent: unknown[] = [];
    Object.assign(win, { dispatchEvent: (e: Event) => { sent.push([e.type, (e as CustomEvent<unknown>).detail, h.went.length]); return true; } });
    try {
      win.location.hash = "#/chat?at=m1";
      await open();
      await type("webhook");
      key("Enter");
      expect(h.went).toEqual([{ page: "chat", at: "m1" }]);
      expect(sent).toEqual([["hersir:show-message", "m1", 1]]);
      // a message in an earlier chat the same way
      await open();
      await type("webhook");
      key("ArrowDown");
      key("Enter");
      expect(h.went.at(-1)).toEqual({ page: "chat", id: "c-old", at: "m2" });
      expect(sent.at(-1)).toEqual(["hersir:show-message", "m2", 2]);
    } finally {
      delete (win as { dispatchEvent?: unknown }).dispatchEvent;
    }
  });

  it("Enter on a message in an earlier chat opens that chat at it: #/chat/<chat id>?at=<id>", async () => {
    await open();
    await type("webhook");
    key("ArrowDown");
    key("Enter");
    expect(h.went).toEqual([{ page: "chat", id: "c-old", at: "m2" }]);
  });

  it("Enter on a card or a pull request opens the card in a Card tab beside the chat, going to the chat first from another page", async () => {
    await open();
    await type("webhook");
    const cardRow = rows().findIndex((e) => /pal-card/.test(String(e.props.className)));
    for (let i = 0; i < cardRow; i++) key("ArrowDown");
    expect(html()).toContain("Enter opens the card · Esc closes");
    key("Enter");
    expect(h.went).toEqual([{ page: "chat" }]);
    expect(h.tabs).toEqual(["KADE-41"]);
    // on the chat, it stays there
    win.location.hash = "#/chat?at=m1";
    await open();
    await type("webhook");
    const prRow = rows().findIndex((e) => /pal-pull_request/.test(String(e.props.className)));
    for (let i = 0; i < prRow; i++) key("ArrowDown");
    key("Enter");
    expect(h.went).toEqual([{ page: "chat" }]);
    expect(h.tabs).toEqual(["KADE-41", "KADE-42"]);
  });

  it("a file shows its message, or opens its card", async () => {
    await open();
    await type("webhook");
    const files = rows().map((e, i) => (/pal-file/.test(String(e.props.className)) ? i : -1)).filter((i) => i >= 0);
    (rows()[files[0]!]!.props.onClick as () => void)();
    expect(h.went).toEqual([{ page: "chat", id: "c-old", at: "m77" }]);
    await open();
    await type("webhook");
    (rows()[files[1]!]!.props.onClick as () => void)();
    expect(h.tabs).toEqual(["KADE-41"]);
  });

  it("in the phone's web app, with no side panel, a card opens at its own address", async () => {
    h.web = true;
    await open();
    await type("webhook");
    const cardRow = rows().findIndex((e) => /pal-card/.test(String(e.props.className)));
    (rows()[cardRow]!.props.onClick as () => void)();
    expect(h.went).toEqual([{ page: "task", id: "KADE-41" }]);
    expect(h.tabs).toEqual([]);
  });

  // HT-14: New task is gone from Go to (it opened the New task drawer); Chat with the Chief is the one action left
  it("Go to has no New task; Chat with the Chief, the one action left, opens the chat on Enter", async () => {
    const none = () => Promise.resolve(results({ groups: [], counts: { messages: 0, cards: 0, pullRequests: 0, files: 0 }, messagesSearched: 0 }));
    await open();
    h.answer = none;
    for (const q of ["new task", "new", "task"]) {
      await type(q);
      expect(html(), q).not.toContain("New task");
      expect(groups(), q).not.toContain("Go to");
    }
    await type("chat");
    expect(groups()).toEqual(["Go to"]);
    expect(rows().map((_, i) => rowHtml(i).replace(/<[^>]+>/g, "|"))).toEqual([expect.stringContaining("|Chat with the Chief|")]);
    key("Enter");
    expect(props.onClose).toHaveBeenCalledTimes(1);
    expect(h.went).toEqual([{ page: "chat" }]);
  });

  it("Esc closes the search", async () => {
    await open();
    await type("webhook");
    key("Escape");
    expect(props.onClose).toHaveBeenCalledTimes(1);
    expect(h.went).toEqual([]);
  });
});

describe("the project filter", () => {
  it("lists All projects and each project, and asks the host for the one picked", async () => {
    await open();
    await type("webhook");
    const select = all().find((e) => e.type === "select")!;
    expect(renderToStaticMarkup(select)).toContain('<option value="" selected="">All projects</option><option value="p1">Kade portal</option><option value="p2">Havn</option>');
    (select.props.onChange as (e: unknown) => void)({ target: { value: "p1" } });
    render();
    await rest();
    expect(h.searched.at(-1)).toEqual(["webhook", "all", "p1"]);
    expect(html()).toContain("<span>Kade portal</span>");
    expect(groups(), "no projects, clients or notes in one project").toEqual(["Messages", "Cards", "Pull requests", "Files"]);
  });

  it("starts at Everything and All projects each time it opens", async () => {
    await open();
    await type("webhook");
    (chip("Files").props.onClick as () => void)();
    render();
    (all().find((e) => e.type === "select")!.props.onChange as (e: unknown) => void)({ target: { value: "p2" } });
    render();
    await rest();
    expect(h.searched.at(-1)).toEqual(["webhook", "files", "p2"]);
    // closed and opened again
    props.open = false; render();
    props.open = true; render();
    await rest(0);
    expect(field().props.value).toBe("");
    expect(html()).toMatch(/aria-pressed="true">Everything<\/button>/);
    expect(html()).toContain("<span>All projects</span>");
  });
});

// HT-28 QA: Enter on a card from another page goes to the chat you write in (#/chat) and opens the card there. The side
// panel keeps tabs per chat (lib/chatSide: the chat on show, set by the Chat page as it shows one), so the tab has to land
// in the chat you write in, which the Chat page shows next, whichever chat was shown last.
const side = await vi.importActual<typeof import("../lib/chatSide")>("../lib/chatSide");
describe("a Card tab opened from another page", () => {
  const cardsIn = (key: string) => side.sideNow(key).tabs.filter((t) => t.kind === "card").map((t) => t.id);
  async function enterOnCard() {
    await open();
    await type("webhook");
    const cardRow = rows().findIndex((e) => /pal-card/.test(String(e.props.className)));
    (rows()[cardRow]!.props.onClick as () => void)();
  }

  it("is beside the chat you write in when that was the chat shown last", async () => {
    side.showChat("main");
    win.location.hash = "#/board";
    await enterOnCard();
    expect(h.went).toEqual([{ page: "chat" }]);
    side.showChat("main"); // the Chat page shows the chat you write in
    expect(cardsIn("main")).toContain("KADE-41");
  });

  it("is beside the chat you write in also when an earlier chat, Earlier chats or no chat yet was shown last", async () => {
    for (const [last, mainId] of [["c-old", "main-2"], [side.ARCHIVE, "main-3"], [side.NO_CHAT, "main-4"]] as const) {
      side.showChat(mainId); side.showChat(last); // you read an earlier chat (a search hit opened it), then went to the board
      win.location.hash = "#/board";
      h.went = [];
      await enterOnCard();
      expect(h.went).toEqual([{ page: "chat" }]);
      side.showChat(mainId); // the Chat page shows the chat you write in
      expect.soft(cardsIn(mainId), `after ${last}`).toContain("KADE-41");
      expect.soft(cardsIn(last), `not left beside ${last}, which no longer shows`).not.toContain("KADE-41");
    }
  });

  // HT-28 QA round 2: on the chat page itself
  it("on the chat you write in before the page knows that chat (none shown yet), waits for it and opens beside it", async () => {
    side.showChat("before-1"); // nothing left on its way from another test
    side.showChat(side.NO_CHAT);
    win.location.hash = "#/chat";
    h.went = [];
    await enterOnCard();
    expect(h.went, "it stays on the chat").toEqual([]);
    expect(cardsIn(side.NO_CHAT)).not.toContain("KADE-41");
    side.showChat("main-7"); // the Chat page knows the chat you write in now
    expect(cardsIn("main-7")).toContain("KADE-41");
    expect(side.chatNow()).toBe("main-7");
  });

  it("on an earlier chat, or on the chat you write in, opens beside the chat shown at once", async () => {
    side.showChat("before-2");
    for (const [shown, hash] of [["c-old-3", "#/chat/c-old-3"], ["c-old-4", "#/chat/c-old-4?at=m2"], ["main-8", "#/chat"], ["main-9", "#/chat?at=m1"]] as const) {
      side.showChat(shown);
      win.location.hash = hash;
      h.went = [];
      expect(cardsIn(shown)).not.toContain("KADE-41");
      await enterOnCard();
      expect(h.went, hash).toEqual([]);
      expect.soft(cardsIn(shown), hash).toContain("KADE-41");
      expect.soft(side.sideNow(shown).current, `${hash}: shown`).toBe("card:KADE-41");
    }
  });
});
