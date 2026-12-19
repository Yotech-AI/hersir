// HT-146 QA: the phone's shell (PhoneShell.tsx; design/pwa-2/README.md, C8 to C10 and the part Places). The top bar's ☰ and
// the computer's name with ⌄, the Places bar (Chat, Waiting for you with its count and dot, Board: 22 px icons named for
// screen readers, the current one on a pill), the side menu (C9: Search chats and cards, the four latest earlier chats, All
// earlier chats, you at its foot opening Settings) and the sheet from the bottom that Switch computer (C10) sits in.
// Rendered to markup (react-dom/server) with the data hooks replaced; taps, Escape, the drag and the keyboard are in the
// browser (e2e/web/shell-phone.spec.ts).
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatThread, SearchMatch, SearchResults, Waiting } from "../../types";

// What the mocked api answers, by function name; anything else never answers.
const answers: Record<string, (...a: unknown[]) => unknown> = {};
const calls: [string, unknown[]][] = [];
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => { calls.push([k, a]); return answers[k] ? answers[k](...a) : new Promise(() => {}); };
  }
  return out;
});
// useData: what each call fetched is kept (`fetched`), and it answers with the next of `data` (null when there is none)
let fetched: unknown[] = [];
let data: { data?: unknown; error?: string }[] = [];
vi.mock("../../lib/useData", () => ({
  useData: (fetch: () => unknown) => {
    fetched.push(fetch());
    const next = data.shift();
    return { data: next?.data ?? null, error: next?.error ?? null, reload: () => {}, setData: () => {} };
  },
}));
// what waits for you, as the Places bar reads it; `waitingOn`: whether it asked
let waits: Waiting[] | null = null;
let waitingOn: boolean[] = [];
vi.mock("../../lib/waiting", () => ({ useWaiting: (on: boolean) => { waitingOn.push(on); return waits; } }));
// the side menu's search field: its first "" states (the text, then the query) take these values
const texts: string[] = [];
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => R.useState(init === "" && texts.length > 0 ? texts.shift() : init)) as typeof R.useState;
  return { ...R, default: { ...R, useState }, useState };
});

const shell = await import("./PhoneShell");
const { BottomSheet, ComputerTitle, LATEST, MenuButton, PLACE_NAMES, PlacesBar, SideMenu, countText, placeOf, waitingName, youInitials } = shell;
const { parseHash } = await import("../../router");

const now = Date.now();
const chat = (n: number, more: Partial<ChatThread> = {}): ChatThread => ({
  id: `c${n}`, agentId: "lead", title: `Chat ${n}`, createdAt: now - n, updatedAt: now - n, costUsdMicros: 0, inputTokens: 0, outputTokens: 0, ...more,
});
const wait = (n: number): Waiting => ({ id: `w${n}` } as unknown as Waiting);
/** The page's text: tags out, entities read, spaces as one. */
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&")
  .replace(/\s+/g, " ").trim();
const render = (el: Parameters<typeof renderToStaticMarkup>[0]) => renderToStaticMarkup(el);

beforeEach(() => {
  for (const k of Object.keys(answers)) delete answers[k];
  calls.length = 0;
  texts.length = 0;
  fetched = [];
  data = [];
  waits = null;
  waitingOn = [];
});

describe("the places (placeOf)", () => {
  it("the chat you write in, Waiting for you and the board are places; everything one level down is none", () => {
    const of = (hash: string) => placeOf(parseHash(hash));
    expect(of("#/chat")).toBe("chat");
    expect(of("")).toBe("chat");
    expect(of("#/chat?item=ask-1")).toBe("chat");
    expect(of("#/waiting")).toBe("waiting");
    expect(of("#/board")).toBe("board");
    expect(of("#/tasks")).toBe("board");
    // HT-153 (changed on purpose): a project's board, as the board's project picker names it, is the Board place too
    expect(of("#/board/project/p1")).toBe("board");
    expect(of("#/tasks/project/p1")).toBe("board");
    for (const hash of ["#/chat/c9", "#/chats", "#/settings", "#/task/GA-12", "#/projects"]) {
      expect(of(hash), hash).toBeNull();
    }
  });

  it("their names, as screen readers say them and as the top bar's title", () => {
    expect(PLACE_NAMES).toEqual({ chat: "Chat", waiting: "Waiting for you", board: "Board" });
    expect(waitingName(0)).toBe("Waiting for you");
    expect(waitingName(2)).toBe("Waiting for you: 2");
    expect(countText(7)).toBe("7");
    expect(countText(99)).toBe("99");
    expect(countText(100)).toBe("99+");
  });
});

describe("the top bar's buttons", () => {
  it("☰ is named Menu and says it opens a dialog, and whether it is open", () => {
    const html = render(createElement(MenuButton, { open: false, onOpen: () => {} }));
    expect(html).toMatch(/^<button type="button" class="btn ghost icon-only phone-menu-btn" aria-label="Menu" title="Menu" aria-haspopup="dialog" aria-expanded="false">/);
    expect(html).toContain("lucide-menu");
    expect(html).toContain('width="22"');
    expect(render(createElement(MenuButton, { open: true, onOpen: () => {} }))).toContain('aria-expanded="true"');
  });

  it("on the chat the title is the computer's name with ⌄, which opens Switch computer", () => {
    const html = render(createElement(ComputerTitle, { name: "MacBook", open: false, onOpen: () => {} }));
    expect(html).toMatch(/^<button type="button" class="phone-computer" aria-haspopup="dialog" aria-expanded="false" aria-label="MacBook. Switch computer" title="Switch computer">/);
    expect(html).toContain('<span class="phone-computer-name">MacBook</span>');
    expect(html).toContain("lucide-chevron-down");
    expect(text(html)).toBe("MacBook");
  });
});

describe("the Places bar", () => {
  /** Each place's link: its place, name, address, whether it is current and its count. */
  const links = (html: string) => [...html.matchAll(/<a class="place( on)?" href="([^"]*)" aria-label="([^"]*)" title="[^"]*"(?: aria-current="page")? data-place="(\w+)">([\s\S]*?)<\/a>/g)]
    .map(([all, on, to, name, place, inner]) => ({ place, name, to, on: !!on, current: all.includes('aria-current="page"'), count: text(inner) || null, inner }));

  it("Chat, Waiting for you and Board as 22 px icons without labels, each named for screen readers, in a nav named Places", () => {
    const html = render(createElement(PlacesBar, { place: "chat", ask: true }));
    expect(html).toMatch(/^<nav class="places" aria-label="Places">/);
    const l = links(html);
    expect(l.map((p) => [p.place, p.name, p.to])).toEqual([["chat", "Chat", "#/chat"], ["waiting", "Waiting for you", "#/waiting"], ["board", "Board", "#/board"]]);
    for (const p of l) {
      expect(p.inner, p.place).toMatch(/<svg[^>]*width="22"[^>]*height="22"/);
      expect(p.count, `${p.place} has no label`).toBeNull();
    }
    expect(text(html), "no words on the bar").toBe("");
  });

  it("the current place is marked (aria-current page, on its pill), and only that one", () => {
    for (const place of ["chat", "waiting", "board"] as const) {
      const l = links(render(createElement(PlacesBar, { place, ask: true })));
      expect(l.filter((p) => p.on).map((p) => p.place), place).toEqual([place]);
      expect(l.filter((p) => p.current).map((p) => p.place), place).toEqual([place]);
    }
  });

  it("Waiting for you has its count with the needs dot, and screen readers hear it", () => {
    waits = [wait(1), wait(2)];
    const html = render(createElement(PlacesBar, { place: "chat", ask: true }));
    const w = links(html).find((p) => p.place === "waiting")!;
    expect(w.name).toBe("Waiting for you: 2");
    expect(w.inner).toContain('<span class="place-count" aria-hidden="true"><span class="status-dot" data-status="needs" aria-hidden="true"></span>2</span>');
    expect(links(html).filter((p) => p.inner.includes("place-count")).map((p) => p.place)).toEqual(["waiting"]);
    waits = Array.from({ length: 120 }, (_, i) => wait(i));
    expect(render(createElement(PlacesBar, { place: "chat", ask: true }))).toContain("</span>99+</span>");
  });

  it("no count while nothing waits, while it isn't known, and while the computer can't be asked (it isn't asked then)", () => {
    waits = [];
    expect(render(createElement(PlacesBar, { place: "chat", ask: true }))).not.toContain("place-count");
    waits = null;
    expect(render(createElement(PlacesBar, { place: "chat", ask: true }))).not.toContain("place-count");
    waits = [wait(1)];
    waitingOn = [];
    const off = render(createElement(PlacesBar, { place: "chat", ask: false }));
    expect(off).not.toContain("place-count");
    expect(off).toContain('aria-label="Waiting for you"');
    expect(waitingOn).toEqual([false]);
  });
});

describe("the side menu (C9)", () => {
  const menu = (p: Partial<Parameters<typeof SideMenu>[0]> = {}) =>
    render(createElement(SideMenu, { you: "sam.jansen@example.com", ask: true, onClose: () => {}, ...p }));

  it("Search chats and cards, the latest earlier chats, All earlier chats, and you at its foot, which opens Settings", () => {
    data.push({ data: [chat(1), chat(2), chat(3), chat(4)] });
    const html = menu();
    expect(html).toMatch(/^<div class="web-scrim side-scrim"><div class="side-menu" role="dialog" aria-modal="true" aria-label="Menu" tabindex="-1">/);
    expect(html).toMatch(/<form class="menu-search" role="search">[\s\S]*?<input class="input" type="search" placeholder="Search chats and cards" aria-label="Search chats and cards"[^>]*value=""/);
    expect([...html.matchAll(/<a class="menu-row" href="#\/chat\/(\w+)"/g)].map((m) => m[1])).toEqual(["c1", "c2", "c3", "c4"]);
    expect(html).toContain('<h3 id="menu-earlier" class="menu-head">Earlier chats</h3>');
    expect(html).toContain('<a class="menu-row menu-all" href="#/chats">All earlier chats</a>');
    expect(html).toMatch(/<a class="menu-you" href="#\/settings"><span class="menu-avatar" aria-hidden="true">SJ<\/span><span class="menu-you-text"><span class="menu-row-title">sam.jansen@example.com<\/span><span class="menu-row-line">Settings and account<\/span>/);
    // its order: the search, the earlier chats, you at the foot
    expect(html.indexOf("menu-search")).toBeLessThan(html.indexOf("menu-earlier"));
    expect(html.indexOf("menu-all")).toBeLessThan(html.indexOf("menu-you"));
    expect(text(html)).toBe("Earlier chats Chat 1 Chat 2 Chat 3 Chat 4 All earlier chats SJ sam.jansen@example.com Settings and account");
  });

  it("asks for the four latest earlier chats: the newest chats but the one you write in", async () => {
    expect(LATEST).toBe(4);
    answers.listChatThreads = () => Promise.resolve([chat(1), { ...chat(0), id: "main" }, chat(2), chat(3), chat(4)]);
    answers.mainChat = () => Promise.resolve({ id: "main" });
    menu();
    expect(await fetched[0]).toEqual([chat(1), chat(2), chat(3), chat(4)]);
    expect(calls.filter(([k]) => k === "listChatThreads").map(([, a]) => a)).toEqual([[5]]);
    // without the chat you write in among them, the newest four; and when the main chat can't be read, still a list
    fetched = [];
    answers.listChatThreads = () => Promise.resolve([chat(1), chat(2), chat(3), chat(4), chat(5)]);
    answers.mainChat = () => Promise.reject(new Error("no chief"));
    menu();
    expect(await fetched[0]).toEqual([chat(1), chat(2), chat(3), chat(4)]);
  });

  it("says when there are no earlier chats, why they can't be read, and doesn't ask a computer that can't be asked", async () => {
    data.push({ data: [] });
    expect(text(menu())).toContain("Earlier chats No earlier chats yet. All earlier chats");
    data.push({ error: "Couldn't read the chats" });
    expect(menu()).toContain('<p class="menu-note" role="alert">Couldn&#x27;t read the chats</p>');
    fetched = [];
    calls.length = 0;
    menu({ ask: false });
    expect(await fetched[0]).toBeNull();
    expect(calls).toEqual([]);
  });

  it("marks you while Settings is open; without your name it says You and ?", () => {
    expect(menu({ inSettings: true })).toContain('<a class="menu-you on" href="#/settings" aria-current="page">');
    const anon = menu({ you: null });
    expect(anon).toContain('<span class="menu-avatar" aria-hidden="true">?</span>');
    expect(anon).toContain('<span class="menu-row-title">You</span>');
  });

  it("your initials are letters only, from the first two words", () => {
    expect(youInitials("sam.jansen@example.com")).toBe("SJ");
    expect(youInitials("iPhone (Safari)")).toBe("IS");
    expect(youInitials("jeffrey")).toBe("J");
    expect(youInitials("Ömer Çelik")).toBe("ÖÇ");
    expect(youInitials("anna-maria de vries")).toBe("AM");
    expect(youInitials("")).toBe("?");
    expect(youInitials("@@@")).toBe("?");
  });

  describe("Search chats and cards", () => {
    const message = (id: string, more: Partial<SearchMatch & { kind: "message" }> = {}): SearchMatch => ({
      kind: "message", id, threadId: "c7", threadTitle: "Pairing plan", earlier: true, role: "agent", authorName: null, createdAt: now,
      snippet: "the pairing code works", ranges: [[4, 11]], ...more,
    } as SearchMatch);
    const card: SearchMatch = { kind: "card", id: "t1", identifier: "HT-12", title: "Pair a phone", column: "todo", category: "todo", projectId: "p1", updatedAt: now,
      snippet: "Pair a phone", ranges: [[0, 4]] };
    const results = (hits: { messages?: SearchMatch[]; cards?: SearchMatch[] }): SearchResults =>
      ({ groups: [{ scope: "messages", total: 0, hits: hits.messages ?? [] }, { scope: "cards", total: 0, hits: hits.cards ?? [] }] } as unknown as SearchResults);
    /** The side menu with `typed` in its field and the search for it answered with `found`. */
    const searching = (typed: string, found?: { data?: unknown; error?: string }, p: Partial<Parameters<typeof SideMenu>[0]> = {}) => {
      texts.push(typed, typed.trim());
      data.push({}); // the earlier chats (not shown while it searches)
      if (found) data.push(found);
      return menu(p);
    };

    it("finds the messages' chats, then the cards, with the matches marked; a hit opens its chat at the message, or the card", () => {
      const html = searching("pairing", { data: { query: "pairing", r: results({ messages: [message("m1"), message("m2", { earlier: false, threadTitle: "" })], cards: [card] }) } });
      expect(html).not.toContain("menu-earlier");
      expect(html).not.toContain("All earlier chats");
      expect(html).toContain('<section class="menu-group" aria-label="Chats"><h3 class="menu-head">Chats</h3>');
      expect(html.indexOf('aria-label="Chats"')).toBeLessThan(html.indexOf('aria-label="Cards"'));
      expect([...html.matchAll(/<a class="menu-row two" href="([^"]*)"/g)].map((m) => m[1])).toEqual(["#/chat/c7?at=m1", "#/chat?at=m2", "#/task/HT-12"]);
      expect(html).toContain('<span class="menu-row-line">the <mark>pairing</mark> code works</span>');
      expect(html).toContain('<span class="menu-row-title"><span class="id">HT-12</span> Pair a phone</span>');
      expect(html).toContain('<span class="menu-row-title">Chat</span>');
      // you stay at its foot
      expect(html).toContain("Settings and account");
    });

    it("asks the computer for five hits of each, and says Searching…, nothing found or why it failed", async () => {
      answers.search = (...a) => Promise.resolve({ groups: [], a });
      const busy = searching("pair", {});
      expect(busy).toContain('<p class="menu-note" role="status">Searching…</p>');
      expect(calls.filter(([k]) => k === "search").map(([, a]) => a)).toEqual([["pair", "all", null, 5]]);
      expect(searching("pair", { data: { query: "pair", r: results({}) } })).toContain('<p class="menu-note" role="status">Nothing matches “pair”.</p>');
      expect(searching("pair", { error: "Search failed" })).toContain('<p class="menu-note" role="alert">Search failed</p>');
      // an answer for an older query is not shown as this one's
      expect(searching("pairing", { data: { query: "pair", r: results({ cards: [card] }) } })).toContain("Searching…");
    });

    it("says it works while the computer is on, and doesn't ask one that can't be asked", () => {
      const html = searching("pair", undefined, { ask: false });
      expect(html).toContain('<p class="menu-note">Search works while the computer is on.</p>');
      expect(calls.filter(([k]) => k === "search")).toEqual([]);
    });
  });
});

describe("the sheet from the bottom (C10's)", () => {
  it("a dialog named by its title, with its grabber, on a scrim", () => {
    const html = render(<BottomSheet title="Computers" onClose={() => {}}><p>rows</p></BottomSheet>);
    expect(html).toBe('<div class="web-scrim sheet-scrim"><div class="sheet" role="dialog" aria-modal="true" aria-labelledby="sheet-title" tabindex="-1">'
      + '<div class="sheet-head"><span class="sheet-grabber" aria-hidden="true"></span><h2 id="sheet-title" class="sheet-title">Computers</h2></div><p>rows</p></div></div>');
  });
});
