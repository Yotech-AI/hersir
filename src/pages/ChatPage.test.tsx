// HT-9: the Chat page shows one chat. #/chat is the chat you write in (mainChat, HT-6), with no list of chats, no New chat and
// no chat's title; #/chat/<id> of another chat hands it to the conversation read only, with the way to Earlier chats in the top
// bar; #/chat?item=<id> opens the chat at what the Chief asked (HT-7). #/chats is Earlier chats (GA-46's Archive) in the
// conversation's place, without the chat you write in, with its empty states and its rows (label, when, the snippet with the
// match marked). Rendered to HTML on the server: the data hooks are replaced so the page gets its data at once, and the
// search's results are handed in as its state. What the conversation does with a read only chat: chat/ChatEarlier.test.tsx.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatHit, ChatItem, ChatMessage, ChatStatus, ChatThread, Member } from "../types";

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
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => { calls.push([k, a]); return answers[k] ? answers[k](...a) : new Promise(() => {}); };
  }
  return out;
});
// useData hands over what the api answered at once (a pending promise: nothing yet).
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => unknown) => {
    const v = fetch();
    const now = v instanceof AtOnce;
    return { data: now && !v.failed ? v.value : null, error: now && v.failed ? String(v.value) : null, reload: () => {}, setData: () => {} };
  },
}));
let live: ChatStatus[] = [];
vi.mock("../components/chat/useChat", () => ({ useChatLive: () => live }));
// The conversation itself is tested on its own: here only what it was handed.
type Handed = { threadId: string | null; thread?: ChatThread; item?: string; at?: string; readOnly?: boolean; earlier?: boolean };
let handed: Handed[] = [];
vi.mock("../components/chat/ChatThread", () => ({
  ChatThread: ({ threadId, thread, item, at, readOnly, earlier }: Handed) => {
    handed.push({ threadId, thread, item, at, readOnly, earlier });
    return <section data-conversation={threadId ?? "none"} />;
  },
}));
// HT-39: the side-panel button (editor/FolderPickerTerminal.test.tsx clicks it) keeps its picker in a state that starts
// null, which would take the search's states below: a stand-in without state here.
vi.mock("../components/chat/ChatSide", async (orig) => ({
  ...(await orig<typeof import("../components/chat/ChatSide")>()),
  SidePanelButton: () => <button type="button" className="sb-panel" aria-label="Side panel" />,
}));
// HT-25: the status bar (chat/StatusBar.test.tsx tests it) keeps what fits in a state that starts null, which would take the
// search's states below too: a stand-in without state, which says whether it was handed compact. HT-36 QA: it keeps the
// onOpen it was handed, the click on a chip or on "+N idle" (chat/StatusBarLive.test.tsx clicks them). HT-39: it draws the
// `end` it was handed (the side-panel button) as its last child, as the real one does.
let barOpens: unknown[] = [];
vi.mock("../components/chat/StatusBar", () => ({
  StatusBar: ({ compact = false, onOpen, end }: { compact?: boolean; onOpen?: unknown; end?: React.ReactNode }) => {
    barOpens.push(onOpen);
    return <div className="status-bar" data-compact={String(compact)}>{end}</div>;
  },
}));
// HT-39: the gear's props as the page drew them (its click is called here; a server render has none), and where it went
const g = vi.hoisted(() => ({ gear: null as { onClick?: () => void } | null, went: [] as unknown[] }));
const keepGear = (props: unknown) => {
  const p = props as { className?: unknown } | null;
  if (typeof p?.className === "string" && p.className.includes("chat-gear")) g.gear = p as { onClick?: () => void };
};
vi.mock("react/jsx-dev-runtime", async (orig) => {
  const R = await orig<typeof import("react/jsx-dev-runtime")>();
  return { ...R, jsxDEV: (type: never, props: unknown, ...rest: never[]) => { keepGear(props); return (R.jsxDEV as (...a: unknown[]) => unknown)(type, props, ...rest); } };
});
vi.mock("react/jsx-runtime", async (orig) => {
  const R = await orig<typeof import("react/jsx-runtime")>();
  const wrap = (f: (...a: unknown[]) => unknown) => (type: unknown, props: unknown, ...rest: unknown[]) => { keepGear(props); return f(type, props, ...rest); };
  return { ...R, jsx: wrap(R.jsx as never), jsxs: wrap(R.jsxs as never) };
});
vi.mock("../router", async (orig) => ({ ...(await orig<object>()), go: (r: unknown) => { g.went.push(r); } }));
// HT-36 QA: the web app (GA-396) has no side panel, so its status bar opens nothing.
let webApp = false;
vi.mock("../lib/webApp", async (orig) => ({ ...(await orig<typeof import("../lib/webApp")>()), isWebApp: () => webApp }));
// HT-25: what the Chat page has right of the conversation (the side panel's island, its strip, or nothing).
let sideShows: "island" | "strip" | null = null;
// HT-41: the side panel's tab on show (a tab key such as "projects:projects"), or null for what the store says
let sideCurrent: string | null = null;
vi.mock("../lib/chatSide", async (orig) => {
  const real = await orig<typeof import("../lib/chatSide")>();
  return {
    ...real, useSideShows: () => sideShows,
    useChatSide: () => { const snap = real.useChatSide(); return sideCurrent === null ? snap : { ...snap, side: { ...snap.side, current: sideCurrent } }; },
  };
});
// The search's results: its first null-initialised states (what was found, the error) take these values.
const states: unknown[] = [];
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => R.useState(init === null && states.length > 0 ? states.shift() : init)) as typeof R.useState;
  return { ...R, default: { ...R, useState }, useState };
});

const { ChatPage } = await import("./ChatPage");
const { ChatArchive } = await import("../components/chat/ChatArchive");

const HOUR = 3_600_000;
const now = Date.now();
const lead = { actorId: "lead", name: "Team Lead", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: false, allowedTools: [],
  chatEnabled: true } as Member;
const chat = (n: number, more: Partial<ChatThread> = {}): ChatThread => ({
  id: `c${n}`, agentId: "lead", title: `Chat ${n}`, createdAt: now - n * HOUR, updatedAt: now - n * HOUR, costUsdMicros: 0, inputTokens: 0, outputTokens: 0, ...more,
});
const msg = (thread: string, role: string, body: string, authorName: string | null): ChatMessage => ({
  id: `m-${thread}`, threadId: thread, role, authorId: role === "user" ? "you" : "lead", authorName, bodyMd: body, runId: null, toolName: null, tool: null,
  createdAt: now,
});

/** The chat you write in. */
const main = chat(0, { id: "main", title: "Plan the week" });
const page = (id?: string, archive = false, item?: string, at?: string) => renderToStaticMarkup(<ChatPage id={id} archive={archive} item={item} at={at} />);
const between = (html: string, from: string, to: string) => html.slice(html.indexOf(from), html.indexOf(to, html.indexOf(from)));
// HT-25: the top bar's actions are "actions chat-actions", so the status bar can take their free width
const crumbs = (html: string) => between(html, 'class="crumbs"', 'class="actions');
const asked = (name: string) => calls.filter(([k]) => k === name).map(([, a]) => a);

beforeEach(() => {
  for (const k of Object.keys(answers)) delete answers[k];
  calls.length = 0;
  states.length = 0;
  live = [];
  handed = [];
  sideShows = null;
  sideCurrent = null;
  barOpens = [];
  webApp = false;
  answers.chatAgent = () => atOnce(lead);
  answers.mainChat = () => atOnce(main);
  answers.listChatThreads = () => atOnce([main, chat(1)]);
});

describe("the one chat (#/chat)", () => {
  it("is the chat you write in, which the conversation gets to write in", () => {
    const html = page();
    expect(asked("mainChat").length).toBeGreaterThan(0);
    expect(html).toContain('data-conversation="main"');
    expect(handed).toEqual([{ threadId: "main", thread: main, item: undefined, readOnly: false, earlier: true }]);
    expect(asked("getChatThread"), "the chat came with mainChat").toEqual([]);
  });

  it("has no list of chats, no New chat, no pins and no chat's title anywhere", () => {
    const html = page();
    expect(html).not.toContain("<aside");
    expect(html).not.toContain("chat-threads");
    expect(html).not.toMatch(/New chat/i);
    expect(html).not.toMatch(/>(Recent|Pinned|Archive)</);
    expect(html).not.toMatch(/aria-label="(Pin to the top|Unpin|Rename)"/);
    expect(html).not.toContain("Plan the week");
    expect(html).not.toContain("Chat 1");
    // HT-39 changed this on purpose (Figma frame 01): the chat you write in has no crumb, not even Chat
    expect(html).not.toContain('class="crumbs"');
    // the page's own layout: the conversation alone in it, with nothing open beside it
    expect(html).toContain('<div class="chat"><section data-conversation="main">');
  });

  it("is the same at its own address, #/chat/<its id>", () => {
    const html = page("main");
    expect(handed).toEqual([{ threadId: "main", thread: main, item: undefined, readOnly: false, earlier: true }]);
    expect(html).not.toContain('class="crumbs"');
  });

  it("says whether there are earlier chats: any chat besides this one, asked for with two", () => {
    page();
    expect(asked("listChatThreads")).toEqual([[2]]);
    for (const [chats, earlier] of [[[main], false], [[], false], [[chat(1), chat(2)], true], [[chat(1), main], true]] as const) {
      answers.listChatThreads = () => atOnce(chats);
      handed = [];
      page();
      expect(handed[0]!.earlier, JSON.stringify(chats.map((c) => c.id))).toBe(earlier);
    }
  });

  it("shows no conversation until it knows which chat that is, so none can be written in by mistake", () => {
    delete answers.mainChat;
    for (const id of [undefined, "c9"]) expect(page(id), String(id)).not.toContain("data-conversation");
    expect(page(undefined, true), "nor Earlier chats, which would list it").not.toContain("archive-search");
    expect(handed).toEqual([]);
  });

  it("says why it can't be had", () => {
    answers.mainChat = () => refused("Couldn't read the chats");
    const html = page();
    expect(html).toContain('<div class="error-banner" role="alert">Couldn&#x27;t read the chats</div>');
    expect(html).not.toContain("data-conversation");
  });
});

describe("an earlier chat (#/chat/<id>)", () => {
  it("is asked for on its own and handed to the conversation read only", () => {
    answers.getChatThread = (id) => atOnce(chat(99, { id: String(id), title: "An old plan" }));
    const html = page("c99");
    expect(asked("getChatThread")).toEqual([["c99"]]);
    expect(html).toContain('data-conversation="c99"');
    expect(handed).toEqual([{ threadId: "c99", thread: chat(99, { title: "An old plan" }), item: undefined, readOnly: true, earlier: false }]);
    expect(asked("listChatThreads"), "its own Earlier chats link is in the top bar").toEqual([]);
  });

  it("has Earlier chats in the top bar, a link back to them, and not its title", () => {
    answers.getChatThread = (id) => atOnce(chat(99, { id: String(id), title: "An old plan" }));
    const html = page("c99");
    expect(crumbs(html)).toContain('<a href="#/chat">Chat</a><span class="sep">/</span><a href="#/chats">Earlier chats</a></div>');
    expect(html).not.toContain("An old plan");
  });

  it("is read only also before its own answer comes", () => {
    page("c99");
    expect(handed).toEqual([{ threadId: "c99", thread: undefined, item: undefined, readOnly: true, earlier: false }]);
  });
});

describe("what the Chief asked (#/chat?item=<id>, HT-7)", () => {
  const item = (threadId: string): ChatItem => ({ id: "ask-1", threadId, kind: "question", title: "CSV or JSON?", taskIds: ["t1"], tasks: ["KADE-1"], answers: [], waiting: true, bodyMd: "CSV or JSON?",
    createdAt: now, answer: null, closed: null, recommended: null });

  it("opens the chat you write in at that item, to answer it there", () => {
    answers.waitingItems = () => atOnce([item("main")]);
    const html = page(undefined, false, "ask-1");
    expect(html).toContain('data-conversation="main"');
    expect(handed).toEqual([{ threadId: "main", thread: main, item: "ask-1", readOnly: false, earlier: true }]);
  });

  it("opens the same chat once it waits no longer", () => {
    answers.waitingItems = () => atOnce([]);
    page(undefined, false, "ask-1");
    expect(handed.map((h) => [h.threadId, h.readOnly])).toEqual([["main", false]]);
  });

  it("shows no conversation while it finds out", () => {
    const html = page(undefined, false, "ask-1");
    expect(html).not.toContain("data-conversation");
  });
});

// HT-28 QA: a search hit opens the chat at its message (#/chat?at=<id>), or an earlier chat read only at it
// (#/chat/<chat id>?at=<id>); the search icon is in the top bar on every one of the Chat page's views.
describe("a message a search hit names (#/chat?at=<id>, HT-28)", () => {
  it("opens the chat you write in at it, still to write in", () => {
    const html = page(undefined, false, undefined, "m-41");
    expect(html).toContain('data-conversation="main"');
    expect(handed).toEqual([{ threadId: "main", thread: main, at: "m-41", readOnly: false, earlier: true }]);
  });

  it("opens an earlier chat at it, read only", () => {
    answers.getChatThread = (id) => atOnce(chat(99, { id: String(id), title: "An old plan" }));
    const html = page("c99", false, undefined, "m-7");
    expect(html).toContain('data-conversation="c99"');
    expect(handed).toEqual([{ threadId: "c99", thread: chat(99, { title: "An old plan" }), at: "m-7", readOnly: true, earlier: false }]);
    expect(crumbs(html)).toContain('<a href="#/chats">Earlier chats</a>');
  });

  it("hands no message to a chat the address doesn't name one in", () => {
    page();
    expect(handed.map((h) => h.at)).toEqual([undefined]);
  });

  it("has the search icon, named Search with its keys, in the top bar of the chat, an earlier chat and Earlier chats", () => {
    answers.getChatThread = (id) => atOnce(chat(99, { id: String(id) }));
    for (const html of [page(), page("c99"), page(undefined, true)]) {
      expect(html).toMatch(/<button type="button" class="btn ghost sm icon-only chat-search" aria-label="Search" title="Search \((Ctrl|Cmd)\+K\)"><svg[^>]*lucide-search/);
    }
  });
});

describe("Earlier chats (#/chats)", () => {
  it("says Chat / Earlier chats and shows them in the conversation's place", () => {
    const html = page(undefined, true);
    expect(crumbs(html)).toContain('<a href="#/chat">Chat</a><span class="sep">/</span><span>Earlier chats</span></div>');
    expect(html).not.toContain("data-conversation");
    expect(html).toContain('<section class="chat-main chat-archive" aria-label="Earlier chats">');
    expect(html).not.toMatch(/New chat|>Archive</);
  });

  it("puts the search box at the top, before the list, and leaves the chat you write in out", () => {
    states.push({ query: "", hits: [main, chat(1), chat(2)].map((thread) => ({ thread })) });
    const html = page(undefined, true);
    const archive = html.slice(html.indexOf('class="chat-main chat-archive"'));
    expect(archive).toMatch(/<input class="input archive-search" type="search"[^>]*aria-label="Search earlier chats"/);
    expect(archive.indexOf("archive-search")).toBeLessThan(archive.indexOf('class="archive-list"'));
    expect(archive).toContain('role="list" aria-label="Earlier chats"');
    expect([...archive.matchAll(/class="archive-row" href="#\/chat\/(\w+)"/g)].map((m) => m[1])).toEqual(["c1", "c2"]);
    expect(archive).not.toContain("Plan the week");
  });

  it("says there are none when the chat you write in is the only one found", () => {
    states.push({ query: "", hits: [{ thread: main }] }, null);
    const html = page(undefined, true);
    expect(html).toContain("<b>No earlier chats.</b><span>Chats from before your chat with the Chief show here.</span>");
    expect(html).not.toContain("archive-list");
  });

  it("says no chats match when only the chat you write in does", () => {
    states.push({ query: "week", hits: [{ thread: main }] }, null);
    expect(page(undefined, true)).toContain("No chats match “week”.");
  });
});

describe("the list of chats found", () => {
  const archive = (found: { query: string; hits: ChatHit[] } | null) => {
    states.push(found, null);
    return renderToStaticMarkup(<ChatArchive live={live} />);
  };

  it("says there are none when there are none", () => {
    const html = archive({ query: "", hits: [] });
    expect(html).toContain("No earlier chats.");
    expect(html).not.toContain("No chats match");
  });

  it("lists every chat, with its own names, where no chat is the one you write in (the phone)", () => {
    const html = archive({ query: "", hits: [{ thread: main }, { thread: chat(1) }] });
    expect(html).toContain('<section class="chat-main chat-archive" aria-label="All chats">');
    expect(html).toContain('aria-label="Search all chats"');
    expect(html).toContain('role="list" aria-label="All chats"');
    expect(html.split('class="archive-row"')).toHaveLength(3);
    expect(html).toContain('href="#/chat/main"');
  });

  it("has no button beside a chat: its row is its link alone", () => {
    const html = archive({ query: "", hits: [{ thread: chat(1) }] });
    expect(html).not.toContain("<button");
    expect(html).toMatch(/<div role="listitem"><a class="archive-row" [^]*?<\/a><\/div>/);
  });

  it("says no chats match the search", () => {
    const html = archive({ query: "zebra", hits: [] });
    expect(html).toContain("No chats match “zebra”.");
    expect(html).not.toContain("No earlier chats");
    expect(html).toContain("The search looks in chat titles and in your messages and the Chief&#x27;s, not in tool calls or Hersir&#x27;s notes.");
  });

  it("shows no empty state while the first answer is on its way", () => {
    const html = archive(null);
    expect(html).not.toContain("No chats");
    expect(html).toContain("archive-search");
  });

  it("lists every chat as found, newest first, each with its title, when and label, opening the chat", () => {
    const threads = [chat(0, { kind: "question", waiting: true }), chat(5, { kind: "approval", waiting: true }), chat(30), chat(31, { kind: "question" }),
      chat(48)];
    const html = archive({ query: "", hits: threads.map((thread) => ({ thread, message: null })) });
    const rows = html.split('class="archive-row"').slice(1);
    expect(rows).toHaveLength(5);
    expect(rows.map((r) => r.match(/^ href="#\/chat\/(c\d+)"/)?.[1])).toEqual(["c0", "c5", "c30", "c31", "c48"]);
    expect(rows[0]).toContain(">Question<");
    expect(rows[1]).toContain(">Approval<");
    expect(rows[2]).not.toContain("badge");
    expect(rows[3]).toContain(">Chief<");
    expect(rows[0]).toContain(">Chat 0<");
    expect(rows[0]).toContain(">just now<");
    expect(rows[1]).toContain(">5h ago<");
    expect(rows[4]).toContain(">2d ago<");
    expect(html).not.toContain("snippet");
    expect(html).not.toContain("<mark>");
  });

  it("shows a found message's snippet with the match marked and who wrote it; a title-only hit has none", () => {
    const html = archive({ query: "warehouse", hits: [
      { thread: chat(1, { title: "Dashboard" }), message: msg("c1", "agent", "The **Warehouse** dashboard is ready.", "Team Lead") },
      { thread: chat(2, { title: "Stock" }), message: msg("c2", "user", "Please check the warehouse\n\nstock", "Jeffrey") },
      { thread: chat(40, { title: "Warehouse invoices" }), message: null },
    ] });
    const rows = html.split('class="archive-row"').slice(1);
    expect(rows).toHaveLength(3);
    expect(rows[0]).toContain('<span class="snippet"><span class="who">Team Lead:</span> The <mark>Warehouse</mark> dashboard is ready.</span>');
    expect(rows[1]).toContain('<span class="who">You:</span> Please check the <mark>warehouse</mark> stock</span>');
    expect(rows[2]).not.toContain("snippet");
    expect(rows[2]).toContain("<mark>Warehouse</mark> invoices");
    expect(rows[2]).toContain('href="#/chat/c40"');
  });

  it("marks the search as typed, % and _ included", () => {
    const html = archive({ query: "50%_", hits: [{ thread: chat(1, { title: "Plan" }), message: msg("c1", "user", "We are 50%_ done, not 500 done", "Jeffrey") }] });
    expect(html).toContain("We are <mark>50%_</mark> done, not 500 done");
  });

  it("shows a chat the Team Lead is answering in now as working", () => {
    live = [{ threadId: "c1", runId: "r", draft: "", seq: 0, startedAt: 0, step: "thinking", stepSince: 0 }];
    const html = archive({ query: "", hits: [{ thread: chat(1) }, { thread: chat(2) }] });
    const rows = html.split('class="archive-row"').slice(1);
    expect(rows[0]).toContain('class="pulse"');
    expect(rows[1]).not.toContain("pulse");
  });
});

describe("the Chat page without a Chief (GA-254)", () => {
  it("asks you to set up the Chief", () => {
    answers.chatAgent = () => atOnce(null);
    answers.mainChat = () => refused("There is no Chief");
    const html = page();
    expect(html, "why there is no chat yet is what the page says").not.toContain("error-banner");
    expect(html).toContain("<h2>Chat with your Chief</h2>");
    expect(html).toContain("To start chatting, set up the Chief: an agent with Chat turned on.");
    expect(html).toMatch(/<button class="btn primary"><svg[^>]*lucide-crown[^>]*>.*?<\/svg>Set up the Chief<\/button>/);
    expect(html).not.toContain("Team Lead");
  });
});

describe("the status bar in the top bar (HT-25)", () => {
  const actions = (html: string) => html.slice(html.indexOf('class="actions chat-actions"'), html.indexOf('<div class="chat">'));

  // HT-28 put the search icon first in the actions, at the status bar's left, on purpose. HT-39 changed the rest on purpose
  // (Figma frame 01): the side-panel button at the status bar's end, then the gear; no Chief's chip, its settings or Open.
  it("sits in the top bar's actions after the search icon, with the side-panel button at its end, then the gear", () => {
    const html = actions(page());
    expect(html).toMatch(/^class="actions chat-actions"><button [^>]*class="btn ghost sm icon-only chat-search"[^>]*>.*?<\/button><div class="status-bar" data-compact="false"><button type="button" class="sb-panel" aria-label="Side panel"><\/button><\/div><button type="button" class="btn ghost sm icon-only chat-gear" aria-label="Settings" title="Settings"><svg[^>]*lucide-settings[^>]*>.*?<\/svg><\/button><\/div><\/div>$/);
    expect(html).not.toContain("lead-chip");
    expect(html).not.toContain("Team Lead");
    expect(html).not.toContain("chat-open");
    expect(html).not.toContain("Chief paused");
  });

  it("HT-39: the gear opens Settings, as the sidebar's Settings does ({ page: 'settings' })", () => {
    g.gear = null;
    g.went = [];
    page();
    expect(g.gear, "the gear was drawn").not.toBeNull();
    g.gear!.onClick!();
    expect(g.went).toEqual([{ page: "settings" }]);
  });

  it("HT-39: while the Chief is paused, a quiet 'Chief paused' stands before the gear; not while it is active", () => {
    answers.chatAgent = () => atOnce({ ...lead, status: "paused" });
    const html = actions(page());
    expect(html).toMatch(/<\/div><span class="chat-paused">Chief paused<\/span><button type="button" class="btn ghost sm icon-only chat-gear"/);
    expect(html.match(/Chief paused/g)).toHaveLength(1);
    answers.chatAgent = () => atOnce(lead);
    expect(actions(page())).not.toContain("Chief paused");
  });

  it("is there on Earlier chats and on an earlier chat too, with the side-panel button and the gear", () => {
    answers.getChatThread = (id) => atOnce(chat(99, { id: String(id) }));
    for (const html of [page(undefined, true), page("c99")]) {
      expect(actions(html)).toContain('<div class="status-bar"');
      expect(actions(html)).toContain('class="sb-panel"');
      expect(actions(html)).toContain("chat-gear");
    }
  });

  it("is there without a Chief with the search icon and the gear, but no side-panel button (HT-28, HT-39)", () => {
    answers.chatAgent = () => atOnce(null);
    answers.mainChat = () => refused("There is no Chief");
    const html = page();
    expect(html).toMatch(/<div class="actions chat-actions"><button [^>]*chat-search[^>]*>.*?<\/button><div class="status-bar" data-compact="false"><\/div><button [^>]*chat-gear[^>]*>.*?<\/button><\/div>/);
    expect(html).not.toContain("sb-panel");
  });

  // HT-26, kept by HT-36: a click on a chip or on "+N idle" opens the side panel's Projects tab, in the app with a Chief
  it("in the app with a Chief hands the status bar the Projects tab's opener; without a Chief or in the web app, none", async () => {
    const { openProjectsTab } = await import("../lib/chatSide");
    page();
    expect(barOpens.length).toBeGreaterThan(0);
    expect(barOpens.every((f) => f === openProjectsTab), "with a Chief: openProjectsTab").toBe(true);
    barOpens = [];
    answers.chatAgent = () => atOnce(null);
    answers.mainChat = () => refused("There is no Chief");
    page();
    expect(barOpens, "without a Chief: no click").toEqual(barOpens.map(() => undefined));
    expect(barOpens.length).toBeGreaterThan(0);
    barOpens = [];
    answers.chatAgent = () => atOnce(lead);
    answers.mainChat = () => atOnce(main);
    webApp = true;
    page();
    expect(barOpens.length).toBeGreaterThan(0);
    expect(barOpens, "the web app: no click").toEqual(barOpens.map(() => undefined));
  });

  it("shows names and counts only while the side panel's island is open, not with its strip alone", () => {
    for (const [shows, compact] of [[null, "false"], ["strip", "false"], ["island", "true"]] as const) {
      sideShows = shows;
      expect(page(), String(shows)).toContain(`<div class="status-bar" data-compact="${compact}">`);
    }
  });
});

// HT-41 QA (Figma frames 02, 21 and 22): while the side panel shows, the gear sits in its head (ChatSide.test.tsx) and not in
// the chat's top bar; while its Projects tab shows, the top bar has no status bar (the tab shows the same), and on the Board
// tab and a card's tab the status bar is compact. With the panel hidden (only its strip) or closed, the top bar is as HT-39 left
// it: the status bar, not compact, and the gear.
describe("the top bar beside the side panel (HT-41)", () => {
  // up to the conversation's column, which has has-side while the panel shows
  const actions = (html: string) => html.slice(html.indexOf('class="actions chat-actions"'), html.indexOf('<div class="chat'));
  const shown = (shows: typeof sideShows, current: string | null) => { sideShows = shows; sideCurrent = current; return actions(page()); };

  it("on the Projects tab: no status bar (and so no side-panel button) and no gear; the search icon stays", () => {
    const html = shown("island", "projects:projects");
    expect(html).not.toContain('class="status-bar"');
    expect(html).not.toContain("sb-panel");
    expect(html).not.toContain("chat-gear");
    expect(html).toContain("chat-search");
    expect(html).toMatch(/^class="actions chat-actions"><button [^>]*chat-search[^>]*>.*?<\/button><\/div><\/div>$/);
  });

  it.each([["the Board tab", "board:board"], ["a card's tab", "card:KADE-1"], ["a terminal's tab", "terminal:t1"]])("on %s: the status bar compact, with the side-panel button, and no gear", (_name, key) => {
    const html = shown("island", key);
    expect(html).toContain('<div class="status-bar" data-compact="true"><button type="button" class="sb-panel" aria-label="Side panel"></button></div>');
    expect(html).not.toContain("chat-gear");
  });

  it("with the panel hidden (its strip) or closed: the status bar, not compact, and the gear, whatever tab was last", () => {
    for (const shows of ["strip", null] as const) {
      for (const key of ["projects:projects", "card:KADE-1", null]) {
        const html = shown(shows, key);
        expect(html, `${shows} ${key}`).toContain('<div class="status-bar" data-compact="false">');
        expect(html, `${shows} ${key}`).toMatch(/<button type="button" class="btn ghost sm icon-only chat-gear" aria-label="Settings" title="Settings">/);
      }
    }
  });

  it("while the Chief is paused and the panel shows: 'Chief paused' stays, with no gear after it", () => {
    answers.chatAgent = () => atOnce({ ...lead, status: "paused" });
    for (const key of ["projects:projects", "card:KADE-1"]) {
      const html = shown("island", key);
      expect(html, key).toMatch(/<span class="chat-paused">Chief paused<\/span><\/div><\/div>$/);
    }
  });
});
