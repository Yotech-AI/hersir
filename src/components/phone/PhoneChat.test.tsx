// HT-10 QA: the phone shows the one chat, as the Chat page does since HT-9 (pages/ChatPage.test.tsx). #/chat is the chat you
// write in, full screen, with the computer chip at its top bar's left and Chat; no list of chats, no New chat, no Archive.
// #/chat/<id> of another chat is an earlier chat to read: Back and its title, handed to the conversation read only.
// #/chats is Earlier chats, with Back, without the chat you write in. #/chat?item=<id> (where a push goes, HT-7) opens the
// chat that was asked in at that item. Rendered to HTML on the server, with the data hooks replaced so the page gets its
// data at once, as ChatPage.test.tsx does; the phone in a browser is e2e/web/phone.spec.ts.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatItem, ChatStatus, ChatThread, Member } from "../../types";

/** An answer that is there at once, as a promise reads it: then and catch run during the render. */
class AtOnce {
  constructor(readonly value: unknown, readonly failed = false) {}
  then(f: (v: never) => unknown): AtOnce { return this.failed ? this : AtOnce.of(f(this.value as never)); }
  catch(f: (e: never) => unknown): AtOnce { return this.failed ? AtOnce.of(f(this.value as never)) : this; }
  static of(v: unknown): AtOnce { return v instanceof AtOnce ? v : new AtOnce(v); }
}
const atOnce = (v: unknown) => new AtOnce(v);
const refused = (why: string) => new AtOnce(why, true);

// What the mocked api answers, by function name; anything else never answers (its useData stays empty).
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
vi.mock("../../lib/useData", () => ({
  useData: (fetch: () => unknown) => {
    const v = fetch();
    const now = v instanceof AtOnce;
    return { data: now && !v.failed ? v.value : null, error: now && v.failed ? String(v.value) : null, reload: () => {}, setData: () => {} };
  },
}));
// the web app's ChatSetup says to set the Chief up on the computer
vi.mock("../../lib/webApp", async (orig) => ({ ...(await orig<Record<string, unknown>>()), isWebApp: () => true }));
let live: ChatStatus[] = [];
vi.mock("../chat/useChat", () => ({ useChatLive: () => live }));
// The conversation itself is tested on its own: here only what it was handed.
type Handed = { threadId: string | null; thread?: ChatThread; item?: string; readOnly?: boolean; earlier?: boolean; onCreated?: unknown };
let handed: Handed[] = [];
vi.mock("../chat/ChatThread", () => ({
  ChatThread: ({ threadId, thread, item, readOnly, earlier, onCreated }: Handed) => {
    handed.push({ threadId, thread, item, readOnly, earlier, onCreated });
    return <section data-conversation={threadId ?? "none"} />;
  },
}));
// Earlier chats' search results: its first null-initialised states (what was found, the error) take these values.
const states: unknown[] = [];
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => R.useState(init === null && states.length > 0 ? states.shift() : init)) as typeof R.useState;
  return { ...R, default: { ...R, useState }, useState };
});

const { PhoneChat } = await import("./PhoneChat");
const phoneChat = await import("./PhoneChat");

const HOUR = 3_600_000;
const now = Date.now();
const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "chief", status: "active", isLead: false, allowedTools: [],
  chatEnabled: true } as Member;
const chat = (n: number, more: Partial<ChatThread> = {}): ChatThread => ({
  id: `c${n}`, agentId: "lead", title: `Chat ${n}`, createdAt: now - n * HOUR, updatedAt: now - n * HOUR, costUsdMicros: 0, inputTokens: 0, outputTokens: 0, ...more,
});
/** The chat you write in. */
const main = chat(0, { id: "main", title: "Chat with the Chief" });
const old = chat(99, { title: "An old plan" });
const CHIP = <button type="button" className="web-chip" aria-label="PC: Connected">PC</button>;
const render = (p: { id?: string; item?: string; archive?: boolean; band?: boolean } = {}) =>
  renderToStaticMarkup(<PhoneChat id={p.id} item={p.item} archive={p.archive} chip={CHIP} band={p.band ? <div className="host-band" role="status">PC went offline</div> : null} />);
/** The top bar: what sits at its left and its title. */
const top = (html: string) => {
  const bar = html.slice(html.indexOf('<header class="phone-top">'), html.indexOf("</header>") + "</header>".length);
  return {
    left: bar.includes('class="web-chip"') ? "chip" : bar.includes('aria-label="Back"') ? "Back" : "nothing",
    title: bar.match(/<h1 class="phone-title">(.*?)<\/h1>/)?.[1] ?? null,
    actions: bar.slice(bar.indexOf("</h1>")).replace("</h1>", "").replace("</header>", ""),
  };
};
const asked = (name: string) => calls.filter(([k]) => k === name).map(([, a]) => a);
const item = (threadId: string): ChatItem => ({ id: "ask-1", threadId, kind: "question", title: "CSV or JSON?", taskIds: ["t1"], tasks: ["KADE-1"], answers: [],
  waiting: true, bodyMd: "CSV or JSON?", createdAt: now, answer: null, closed: null, recommended: null });

beforeEach(() => {
  for (const k of Object.keys(answers)) delete answers[k];
  calls.length = 0;
  states.length = 0;
  live = [];
  handed = [];
  answers.chatAgent = () => atOnce(lead);
  answers.mainChat = () => atOnce(main);
  answers.listChatThreads = () => atOnce([main, chat(1)]);
  answers.getChatThread = (id) => atOnce(id === old.id ? old : chat(50, { id: String(id) }));
});

describe("the phone's one chat (#/chat)", () => {
  it("is the chat you write in, full screen: the chip at the top bar's left, Chat, and the conversation to write in", () => {
    const html = render();
    expect(top(html)).toEqual({ left: "chip", title: "Chat", actions: "" });
    expect(html.indexOf('class="web-chip"')).toBeLessThan(html.indexOf('class="phone-title"'));
    expect(html).toContain('<section data-conversation="main">');
    expect(handed).toEqual([{ threadId: "main", thread: main, item: undefined, readOnly: false, earlier: true, onCreated: undefined }]);
    expect(asked("getChatThread"), "the chat came with mainChat").toEqual([]);
  });

  it("has no list of chats, no New chat and no Archive", () => {
    const html = render();
    expect(html).not.toMatch(/New chat/i);
    expect(html).not.toMatch(/>(Recent|Pinned|Archive)</i);
    expect(html).not.toContain("phone-threads");
    expect(html).not.toContain("phone-th");
    expect(html).not.toContain('aria-label="Chats"');
    expect(html).not.toContain('href="#/chat/new"');
    expect(html).not.toContain("Chat 1");
    // the list's thirty newest chats are no longer asked for: only whether there is an earlier one, with two
    expect(asked("listChatThreads")).toEqual([[2]]);
  });

  it("no longer exports what the list and New chat needed", () => {
    expect(Object.keys(phoneChat).sort()).toEqual(["BackButton", "PhoneChat", "PhoneTopBar"]);
  });

  it("is the same at its own address, #/chat/<its id>", () => {
    const html = render({ id: "main" });
    expect(top(html)).toEqual({ left: "chip", title: "Chat", actions: "" });
    expect(handed).toEqual([{ threadId: "main", thread: main, item: undefined, readOnly: false, earlier: true, onCreated: undefined }]);
  });

  it("says whether there are earlier chats (the link above its first message): any chat besides this one", () => {
    for (const [chats, earlier] of [[[main], false], [[], false], [[chat(1), chat(2)], true], [[chat(1), main], true]] as const) {
      answers.listChatThreads = () => atOnce(chats);
      handed = [];
      render();
      expect(handed[0]!.earlier, JSON.stringify(chats.map((c) => c.id))).toBe(earlier);
    }
  });

  it("shows no conversation until it knows which chat that is, so none can be written in by mistake", () => {
    delete answers.mainChat;
    for (const id of [undefined, "c9"]) expect(render({ id }), String(id)).not.toContain("data-conversation");
    expect(render({ archive: true }), "nor Earlier chats, which would list it").not.toContain("archive-search");
    expect(handed).toEqual([]);
  });

  it("says why it can't be had", () => {
    answers.mainChat = () => refused("Couldn't read the chats");
    const html = render();
    expect(html).toContain('<div class="error-banner" role="alert">Couldn&#x27;t read the chats</div>');
    expect(html).not.toContain("data-conversation");
  });
});

describe("an earlier chat on the phone (#/chat/<id>)", () => {
  it("has Back and its title at the top, no chip, and is handed to the conversation read only", () => {
    const html = render({ id: "c99" });
    expect(top(html)).toEqual({ left: "Back", title: "An old plan", actions: "" });
    expect(html).not.toContain('class="web-chip"');
    expect(asked("getChatThread")).toEqual([["c99"]]);
    expect(handed).toEqual([{ threadId: "c99", thread: old, item: undefined, readOnly: true, earlier: false, onCreated: undefined }]);
    expect(asked("listChatThreads"), "an earlier chat has no link to Earlier chats above it").toEqual([]);
  });

  it("is read only with Back also before its own answer comes, and before the chat you write in is known", () => {
    delete answers.getChatThread;
    const html = render({ id: "c99" });
    expect(top(html)).toEqual({ left: "Back", title: "", actions: "" });
    expect(handed).toEqual([{ threadId: "c99", thread: undefined, item: undefined, readOnly: true, earlier: false, onCreated: undefined }]);
    delete answers.mainChat;
    expect(top(render({ id: "c99" })).left).toBe("Back");
  });
});

describe("a push about an item on the phone (#/chat?item=<id>, HT-7)", () => {
  it("opens the chat you write in at that item, to answer it there: the chip and Chat", () => {
    answers.waitingItems = () => atOnce([item("main")]);
    const html = render({ item: "ask-1" });
    expect(top(html)).toEqual({ left: "chip", title: "Chat", actions: "" });
    expect(html).toContain('data-conversation="main"');
    expect(handed).toEqual([{ threadId: "main", thread: main, item: "ask-1", readOnly: false, earlier: true, onCreated: undefined }]);
  });

  it("opens an earlier chat it was asked in to read: Back and its title", () => {
    answers.waitingItems = () => atOnce([item("c99")]);
    const html = render({ item: "ask-1" });
    expect(top(html)).toEqual({ left: "Back", title: "An old plan", actions: "" });
    expect(handed).toEqual([{ threadId: "c99", thread: old, item: "ask-1", readOnly: true, earlier: false, onCreated: undefined }]);
  });

  it("opens the chat you write in once it waits no longer", () => {
    answers.waitingItems = () => atOnce([]);
    const html = render({ item: "ask-1" });
    expect(top(html).left).toBe("chip");
    expect(handed.map((h) => [h.threadId, h.readOnly, h.item])).toEqual([["main", false, "ask-1"]]);
  });

  it("shows no conversation while it finds out, under the chip and Chat", () => {
    const html = render({ item: "ask-1" });
    expect(html).not.toContain("data-conversation");
    expect(top(html)).toEqual({ left: "chip", title: "Chat", actions: "" });
  });
});

describe("Earlier chats on the phone (#/chats)", () => {
  it("has Back and Earlier chats at the top, no chip, and the list without the chat you write in", () => {
    states.push({ query: "", hits: [main, chat(1), chat(2)].map((thread) => ({ thread })) });
    const html = render({ archive: true });
    expect(top(html)).toEqual({ left: "Back", title: "Earlier chats", actions: "" });
    expect(html).not.toContain("data-conversation");
    expect(html).toContain('<section class="chat-main chat-archive" aria-label="Earlier chats">');
    expect(html).toMatch(/<input class="input archive-search" type="search"[^>]*aria-label="Search earlier chats"/);
    expect([...html.matchAll(/class="archive-row" href="#\/chat\/(\w+)"/g)].map((m) => m[1])).toEqual(["c1", "c2"]);
    expect(html).not.toContain("Chat with the Chief");
    expect(html).not.toMatch(/New chat|>Archive</);
  });
});

describe("the phone without a Chief, and with its computer gone", () => {
  it("shows the setup panel, no conversation", () => {
    answers.chatAgent = () => atOnce(null);
    answers.mainChat = () => refused("There is no Chief");
    const html = render();
    expect(html).toContain("<h2>Chat with your Chief</h2>");
    expect(html).not.toContain("error-banner");
    expect(html).not.toContain("data-conversation");
    expect(top(html)).toEqual({ left: "chip", title: "Chat", actions: "" });
  });

  it("keeps the chat under the band (P13): the page at the band's side, inert", () => {
    const html = render({ band: true });
    expect(html).toMatch(/<div class="phone-island"><div class="host-band" role="status">PC went offline<\/div><div class="phone-page host-gone" inert="">/);
    expect(html).toContain('data-conversation="main"');
  });
});
