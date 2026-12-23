// GA-396 QA: the web app's window shows only the Chief's chat: the app's own Chat page for #/chat, #/chat/<id> and
// #/chats, and Open this on a computer. for every other address, a card's included (where a card's link in a chat
// goes in the web app). No sidebar. A computer that can't be reached shows its sentence and Try again instead of the chat.
// WebApp is rendered to markup (react-dom/server); the Chat page, the hosts and the drawers are stand-ins.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";

type Host = { id: string; name: string; state: string; message: string | null; offlineSince?: number | null; projects?: unknown[]; inbox?: number };
type Shown = Host | null;
const ws: { shown: Shown; selected: string | null; epoch: number; hosts: Host[]; went: { hostId: string; at: number } | null } =
  { shown: null, selected: null, epoch: 0, hosts: [], went: null };

vi.mock("../lib/hosts", () => ({ useWorkspace: () => ws, startHosts: () => {} }));
vi.mock("../lib/drawers", () => ({ DrawerHost: ({ children }: { children: unknown }) => children }));
vi.mock("../pages/ChatPage", () => ({
  // HT-152 QA: and the item it opens at (#/waiting/<id> on the desktop)
  ChatPage: ({ id, archive, item }: { id?: string; archive?: boolean; item?: string }) =>
    createElement("section", { "data-chat-page": id ?? "", "data-archive": String(!!archive), ...(item ? { "data-item": item } : {}) }, "the Chat page"),
}));
// GA-397 after GA-398 (merged): under 600px the phone's layout. `layout.phone` stands for usePhoneLayout's query; the
// phone's chats (PhoneChat) is a stand-in that shows what the window gives it (e2e/web covers its own). HT-146: ☰ (menu),
// the computer's name with ⌄ (computer) and the Places bar (places) in place of the chip, and the band.
const layout = { phone: false };
vi.mock("../components/phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => layout.phone, useVisualViewport: () => {} }));
vi.mock("../components/phone/PhoneChat", async (importOriginal) => {
  const real = await importOriginal<typeof import("../components/phone/PhoneChat")>();
  return {
    ...real,
    // HT-150 QA: and the band of C6 or C7 (`notice`) and what a message written now waits for (`waitsFor`)
    PhoneChat: ({ id, archive, at, menu, computer, places, band, notice, waitsFor }: { id?: string; archive?: boolean; at?: string; menu?: unknown; computer?: unknown; places?: unknown; band?: unknown; notice?: unknown; waitsFor?: string | null }) =>
      createElement("section", { "data-phone-chat": id ?? "", "data-archive": String(!!archive), "data-at": at ?? "", "data-waits": waitsFor ?? "" },
        createElement("div", { "data-menu": "" }, menu as never), createElement("div", { "data-computer": "" }, computer as never),
        createElement("div", { "data-places": "" }, places as never), createElement("div", { "data-band": "" }, band as never),
        createElement("div", { "data-notice": "" }, notice as never)),
  };
});

// HT-137 QA: the account's workspaces (teams/store.ts) as a stand-in: none read yet, as before the device signed in
// (`teamsList.now`: the list a test gives)
const teamsList: { now: unknown[] | null } = { now: null };
vi.mock("./teams/store", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useWorkspaces: () => ({ list: teamsList.now, error: null }),
  useMembersEpoch: () => 0, usePlanEpoch: () => 0 }));

// HT-146: what waits for you, as the Places bar and the Waiting for you placeholder read it
const waitList: { now: unknown[] | null } = { now: null };
vi.mock("../lib/waiting", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useWaiting: (on: boolean) => (on ? waitList.now : []) }));

// HT-150 QA: localStorage for what the phone keeps of the chat (components/phone/outbox.ts); empty unless a test keeps one
const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v); },
  removeItem: (k: string) => { store.delete(k); },
});

const { WebApp } = await import("./WebApp");
const { ON_A_COMPUTER } = await import("../lib/webApp");
const { href } = await import("../router");

const g = globalThis as unknown as { window?: { location: { hash: string } } & Record<string, unknown>; location?: unknown };
const before = g.window;
const beforeLocation = g.location;
// HT-137 QA: the web app reads `location` itself too (teams/route.ts), as a browser has it beside `window.location`
afterEach(() => { g.window = before; g.location = beforeLocation; });

/** A host as the web app's window lists it (main.ts hostList): no projects, no Inbox. */
const host = (h: Host): Host => ({ offlineSince: null, projects: [], inbox: 0, ...h });

/** The web app's window at an address. `hosts`: the window's computers (the shown one alone by default); `online`: the
 *  phone's network; `went`: the shown host went offline while its page was open. */
function at(hash: string, shown: Shown = { id: "h1", name: "PC", state: "connected", message: null },
  { hosts, online = true, went = null }: { hosts?: Host[]; online?: boolean; went?: { hostId: string; at: number } | null } = {}): string {
  g.window = { location: { hash }, addEventListener() {}, removeEventListener() {} };
  g.location = g.window.location;
  ws.shown = shown && host(shown);
  ws.selected = shown?.id ?? null;
  ws.hosts = (hosts ?? (shown ? [shown] : [])).map(host);
  ws.went = went;
  return renderToStaticMarkup(createElement(WebApp, { retry: async () => {}, note: null, closeNote: () => {}, online }));
}

const OTHER = [
  "#/tasks", "#/board", "#/tasks/project/p1", "#/task/GA-12", "#/task/GA-12/changes", "#/task/GA-12/changes/run/r1",
  "#/task/GA-12/screenshots", "#/projects", "#/project/p1", "#/project/p1/time", "#/clients", "#/client/c1", "#/doc/d1",
  "#/devdocs/p1", "#/devdocs/p1/api", "#/team", "#/team/t1", "#/agent/a1", "#/users", "#/settings", "#/settings/cloud",
  "#/usage", "#/usage/agents", "#/memory", "#/memory/shared/n1", "#/memory/graph", "#/editor", "#/editor/src/main.ts",
  "#/terminal", "#/terminal/t1",
];

describe("the web app shows only the Chief's chat (GA-396)", () => {
  it("the sentence is the card's, word for word", () => {
    expect(ON_A_COMPUTER).toBe("Open this on a computer.");
  });

  it("#/chat, #/chat/<id> and #/chats show the app's own Chat page, its archive for #/chats", () => {
    const chat = at("#/chat");
    expect(chat).toContain('data-chat-page=""');
    expect(chat).toContain('data-archive="false"');
    expect(chat).not.toContain(ON_A_COMPUTER);
    const one = at("#/chat/0193a5b0-chat");
    expect(one).toContain('data-chat-page="0193a5b0-chat"');
    expect(one).not.toContain(ON_A_COMPUTER);
    const archive = at("#/chats");
    expect(archive).toContain('data-archive="true"');
    expect(archive).not.toContain(ON_A_COMPUTER);
  });

  // HT-13: the Inbox is gone; #/inbox, an old link, is the chat on the phone too
  it.each(["#/inbox", "#/inbox/project/p1"])("%s shows the app's own Chat page (HT-13)", (hash) => {
    const html = at(hash);
    expect(html).toContain('data-chat-page=""');
    expect(html).toContain('data-archive="false"');
    expect(html).not.toContain(ON_A_COMPUTER);
  });

  // HT-35: Hersir opens on the chat. An empty address, #/ and an address that isn't a page are the one chat, in the web
  // app too (parseHash sends them to { page: "chat" })
  it.each(["#/nonsense", "#/", ""])("%j shows the app's own Chat page (HT-35)", (hash) => {
    const html = at(hash);
    expect(html).toContain('data-chat-page=""');
    expect(html).toContain('data-archive="false"');
    expect(html).not.toContain(ON_A_COMPUTER);
  });

  it.each(OTHER)("%s says Open this on a computer., with a way back to the chat and no Chat page", (hash) => {
    const html = at(hash);
    expect(html).toContain(`<p>${ON_A_COMPUTER}</p>`);
    expect(html).toContain('href="#/chat"');
    expect(html).not.toContain("data-chat-page");
  });

  it("a card's link in a chat (its page, as the web app's chat opens it) and the other items' links say it too", () => {
    for (const r of [{ page: "task", id: "GA-12" }, { page: "project", id: "p1" }, { page: "client", id: "c1" }, { page: "agent", id: "a1" },
      { page: "doc", id: "d1" }, { page: "users" }] as const) {
      expect(at(href(r))).toContain(ON_A_COMPUTER);
    }
  });

  it("there is no sidebar and no other page's navigation", () => {
    for (const hash of ["#/chat", "#/chats", "#/tasks"]) {
      const html = at(hash);
      expect(html).not.toMatch(/class="[^"]*\bsidebar\b/);
      expect(html).not.toContain("<nav");
      expect(html).toContain("web-app");
    }
  });

  // GA-397 (GA-321 P12): the offline page of GA-317 instead of GA-396's sentence and Try again
  it("a computer that can't be reached shows its offline page (P12) instead of the chat; other addresses still say Open this on a computer.", () => {
    const off = at("#/chat", { id: "h1", name: "PC", state: "offline", message: null });
    expect(off).toContain(">PC is offline</h2>");
    expect(off).toContain("Its projects are on PC, and Hersir keeps no copies of them, so they open again when PC is on, awake and running Hersir.");
    expect(off).toContain("Check again");
    expect(off).toContain("Tell me when PC is back");
    expect(off).not.toContain("data-chat-page");
    const why = at("#/chat/x", { id: "h1", name: "PC", state: "removed", message: "This device was removed from PC." });
    expect(why).toContain(">This device was removed from PC</h2>");
    expect(why).not.toContain("data-chat-page");
    expect(at("#/tasks", { id: "h1", name: "PC", state: "offline", message: null })).toContain(ON_A_COMPUTER);
  });
});

describe("the computer chip, S8 and the band (GA-397)", () => {
  it("the chip says which computer the chat works on and opens Switch computer (HT-146: no more YOUR COMPUTERS)", () => {
    const html = at("#/chat");
    expect(html).toContain('aria-label="PC: Connected · you work on PC now. Switch computer"');
    expect(html).toContain('aria-haspopup="dialog"');
    expect(at("#/chat", { id: "h2", name: "MacBook", state: "offline", message: null })).toContain('aria-label="MacBook: Offline. Switch computer"');
    expect(html).not.toMatch(/your computers/i);
  });

  it("☰ is in the side tools before the chip (HT-146): it opens the side menu", () => {
    const html = at("#/chat");
    expect(html).toMatch(/<div class="side-tools web-side-tools"><button type="button" class="btn ghost icon-only phone-menu-btn" aria-label="Menu"[^>]*aria-haspopup="dialog" aria-expanded="false"[^>]*>[\s\S]*?<\/button><button type="button" class="web-chip"/);
  });

  it("no network: S8 instead of the chat, naming the computers, and the chip shows the offline mark", () => {
    const html = at("#/chat", undefined, { online: false, hosts: [{ id: "h1", name: "PC", state: "connected", message: null }, { id: "h2", name: "MacBook", state: "connected", message: null }] });
    expect(html).toContain(">No connection</h2>");
    expect(html).toContain("This phone is offline, so Hersir can&#x27;t reach PC or MacBook. It tries again as soon as the phone is back online.");
    expect(html).toContain("Try again");
    expect(html).not.toContain("data-chat-page");
    expect(html).toContain('aria-label="PC: Offline. Switch computer"');
  });

  it("a computer that went offline while its chat was open keeps the chat under the band (P13)", () => {
    const at0 = new Date(2026, 11, 4, 9, 12).getTime();
    const html = at("#/chat", { id: "h1", name: "PC", state: "offline", message: null, offlineSince: at0 }, { went: { hostId: "h1", at: at0 } });
    expect(html).toContain("PC went offline at");
    expect(html).toContain("What you see may be out of date; changes can&#x27;t be sent.");
    expect(html).toContain("data-chat-page");
    expect(html).toContain("host-gone");
  });
});

describe("under 600px the phone's frame holds GA-397's chip, S8, P12 and P13 (GA-397 merged with GA-398)", () => {
  afterEach(() => { layout.phone = false; });
  const phoneAt = (...args: Parameters<typeof at>) => { layout.phone = true; return at(...args); };
  /** The markup from the first `marker` on. */
  const after = (html: string, marker: string) => html.slice(html.indexOf(marker));

  it("the chat: the phone's frame, ☰, the computer's name with ⌄ and the Places bar given to it, and no desktop top bar, side tools or chip", () => {
    const html = phoneAt("#/chat");
    expect(html).toContain('class="app side-closed web-app phone"');
    expect(html).toContain("data-phone-chat");
    expect(html).not.toContain("data-chat-page");
    expect(after(html, "data-menu")).toMatch(/^data-menu=""><button type="button" class="btn ghost icon-only phone-menu-btn" aria-label="Menu"/);
    expect(after(html, "data-computer")).toMatch(/^data-computer=""><button type="button" class="phone-computer" aria-haspopup="dialog" aria-expanded="false" aria-label="PC. Switch computer"[^>]*><span class="phone-computer-name">PC<\/span>/);
    expect(after(html, "data-places")).toMatch(/^data-places=""><nav class="places" aria-label="Places">/);
    expect(html).not.toContain("web-chip");
    expect(html).not.toMatch(/your computers/i);
    expect(html).not.toContain("web-side-tools");
    expect(html).not.toContain('class="topbar"');
    // no band while PC is connected
    expect(after(html, "data-band")).toMatch(/^data-band=""><\/div>/);
  });

  it("a chat and the Archive get the chip and no band too; PhoneChat puts Back there itself", () => {
    expect(phoneAt("#/chat/t1")).toContain('data-phone-chat="t1" data-archive="false"');
    expect(phoneAt("#/chats")).toContain('data-phone-chat="" data-archive="true"');
  });

  it("no network (S8) on the chat: ☰ and the computer in the phone's top bar, S8 in the island and the Places bar; no chat", () => {
    const html = phoneAt("#/chat", undefined, { online: false, hosts: [{ id: "h1", name: "PC", state: "connected", message: null }, { id: "h2", name: "MacBook", state: "connected", message: null }] });
    expect(html).toMatch(/<header class="phone-top"><span class="phone-top-start"><button[^>]*aria-label="Menu"[\s\S]*?<h1 class="phone-title"><button type="button" class="phone-computer"[\s\S]*?PC<\/span>[\s\S]*?<\/h1>[\s\S]*?<\/header><div class="phone-island"><div class="content web-center" role="status">/);
    expect(html).toContain('<nav class="places"');
    expect(html).toContain(">No connection</h2>");
    expect(html).not.toContain("data-phone-chat");
  });

  it("no network (S8) one level down (an earlier chat): Back and no Places bar", () => {
    const html = phoneAt("#/chat/t1", undefined, { online: false, hosts: [{ id: "h1", name: "PC", state: "connected", message: null }, { id: "h2", name: "MacBook", state: "connected", message: null }] });
    expect(html).toMatch(/<header class="phone-top"><span class="phone-top-start"><button[^>]*aria-label="Back"[\s\S]*?<\/header><div class="phone-island"><div class="content web-center" role="status">/);
    expect(html).not.toContain('<nav class="places"');
    expect(html).toContain(">No connection</h2>");
    expect(html).toContain("This phone is offline, so Hersir can&#x27;t reach PC or MacBook. It tries again as soon as the phone is back online.");
    expect(html).toContain("Try again");
    expect(html).not.toContain("data-phone-chat");
    expect(html).not.toContain('class="topbar"');
  });

  it("no network wins over the band: S8, not the chat under the band", () => {
    const at0 = new Date(2026, 11, 4, 9, 12).getTime();
    const html = phoneAt("#/chat", { id: "h1", name: "PC", state: "offline", message: null, offlineSince: at0 }, { online: false, went: { hostId: "h1", at: at0 } });
    expect(html).toContain(">No connection</h2>");
    expect(html).not.toContain("went offline at");
    expect(html).not.toContain("data-phone-chat");
  });

  it("a computer that is off (P12): ☰ and its name in the phone's top bar, its offline page in the island with Check again, not main's Try again", () => {
    const html = phoneAt("#/chat", { id: "h2", name: "MacBook", state: "offline", message: null });
    expect(html).toMatch(/<header class="phone-top"><span class="phone-top-start"><button[^>]*aria-label="Menu"[\s\S]*?<h1 class="phone-title"><button type="button" class="phone-computer"[^>]*aria-label="MacBook. Switch computer"[\s\S]*?<\/h1>[\s\S]*?<\/header><div class="phone-island"><div class="content"><section class="host-off"/);
    expect(html).toContain('<nav class="places"');
    expect(html).toContain(">MacBook is offline</h2>");
    expect(html).toContain("Its projects are on MacBook, and Hersir keeps no copies of them, so they open again when MacBook is on, awake and running Hersir.");
    expect(html).toContain("Check again");
    expect(html).toContain("Tell me when MacBook is back");
    expect(html).not.toContain("Try again");
    // HostOffline's own desktop top bar is left out in the phone's frame
    expect(html).not.toContain('class="topbar"');
    expect(html).not.toContain("data-phone-chat");
  });

  it("a computer not reached yet: Connecting to MacBook… in the island, no chat and no Check again yet", () => {
    const html = phoneAt("#/chat", { id: "h2", name: "MacBook", state: "connecting", message: null });
    expect(html).toContain(">Connecting to MacBook…</h2>");
    expect(html).toContain('<span class="phone-computer-name">MacBook</span>');
    expect(html).not.toContain("Check again");
    expect(html).not.toContain("data-phone-chat");
  });

  it("a computer that removed this phone: its page in the island with Check again, no Add a computer (HT-178: nothing pairs)", () => {
    const html = phoneAt("#/chat", { id: "h1", name: "PC", state: "removed", message: "This device was removed from PC." });
    expect(html).toContain(">This device was removed from PC</h2>");
    expect(html).toContain("Check again");
    expect(html).not.toContain("Add a computer");
    expect(html).not.toContain("data-phone-chat");
  });

  it("HT-178: a computer the account lists as signed out: its page says so, with nothing to press; no chat and no error", () => {
    const html = phoneAt("#/chat", { id: "h1", name: "PC", state: "signed_out", message: "PC is signed out. Sign in on that computer." });
    expect(html).toContain(">PC is signed out</h2>");
    expect(html).toContain("Sign in to Hersir on PC with the same account. It shows up here by itself.");
    expect(html).not.toMatch(/Check again|Add a computer|isn&#x27;t signed in to your/);
    expect(html).not.toContain("data-phone-chat");
  });

  it("a computer that went offline while its chat was open (P13): the chat stays, with the band given to it, not the offline page", () => {
    const at0 = new Date(2026, 11, 4, 9, 12).getTime();
    const html = phoneAt("#/chat/t1", { id: "h1", name: "PC", state: "offline", message: null, offlineSince: at0 }, { went: { hostId: "h1", at: at0 } });
    expect(html).toContain('data-phone-chat="t1"');
    expect(after(html, "data-band")).toMatch(/^data-band=""><div class="host-band" role="status">/);
    expect(html).toContain("PC went offline at 09:12.");
    expect(html).not.toContain(">PC is offline</h2>");
    // the band is the phone's: no desktop band over the page island
    expect(html).not.toContain("page-island");
  });

  it("the band is only for the computer that went: another one's offline page shows as P12", () => {
    const at0 = new Date(2026, 11, 4, 9, 12).getTime();
    const html = phoneAt("#/chat", { id: "h2", name: "MacBook", state: "offline", message: null }, { went: { hostId: "h1", at: at0 } });
    expect(html).toContain(">MacBook is offline</h2>");
    expect(html).not.toContain("went offline at");
  });

  it("at 600px and wider the desktop's layout stays: ☰ and the chip in the side tools, the Chat page, no phone frame and no Places bar", () => {
    const html = at("#/chat");
    expect(html).not.toContain("web-app phone");
    expect(html).toMatch(/<div class="side-tools web-side-tools"><button[^>]*aria-label="Menu"[\s\S]*?<\/button><button type="button" class="web-chip"/);
    expect(html).toContain("data-chat-page");
    expect(html).not.toContain("phone-top");
    expect(html).not.toContain('class="places"');
  });

  it("#/waiting is the chat at 600px and wider, where Waiting for you is at its end", () => {
    const html = at("#/waiting");
    expect(html).toContain('data-chat-page=""');
    expect(html).not.toContain(ON_A_COMPUTER);
  });
});

describe("HT-146: the phone's places, their top bar and the Places bar", () => {
  afterEach(() => { layout.phone = false; waitList.now = null; });
  const phoneAt = (...args: Parameters<typeof at>) => { layout.phone = true; return at(...args); };
  /** The phone's top bar: what sits at its left and its title's text. */
  const top = (html: string) => {
    const bar = html.slice(html.indexOf('<header class="phone-top">'), html.indexOf("</header>"));
    return {
      left: bar.includes('aria-label="Menu"') ? "menu" : bar.includes('aria-label="Back"') ? "Back" : "nothing",
      title: (bar.match(/<h1 class="phone-title">([\s\S]*?)<\/h1>/)?.[1] ?? "").replace(/<[^>]+>/g, ""),
    };
  };
  /** The Places bar's current place, or null without the bar. */
  const current = (html: string) => (html.includes('<nav class="places"') ? html.match(/<a class="place on"[^>]*data-place="(\w+)"/)?.[1] ?? "none" : null);

  // HT-152: the placeholder is gone; the list of what waits (W1) and one thing open (W2, components/phone/PhoneWaiting)
  it("Waiting for you (#/waiting): ☰ and its title, the list of what waits on PC, and the Places bar with Waiting current", () => {
    const since = Date.now() - 5 * 60_000;
    waitList.now = [
      { id: "q1", kind: "question", title: "The Chief asks", card: { id: "HT-129", title: "Design" }, text: "Deploy now?", since, links: [] },
      { id: "review:t2", kind: "review", title: "billing has a card to review", card: { id: "HT-128", title: "Pick the icons" }, since, links: [] },
    ];
    const html = phoneAt("#/waiting");
    expect(top(html)).toEqual({ left: "menu", title: "Waiting for you" });
    expect(current(html)).toBe("waiting");
    expect(html).toContain('<p class="pw-count">2 things on PC</p>');
    expect(html).toContain('<a class="pw-row" href="#/waiting/q1"><span class="status-dot pw-dot" data-status="needs" aria-hidden="true"></span><span class="pw-head"><span class="pw-who">The Chief asks · HT-129</span><span class="pw-ago">5 min</span></span><span class="pw-text">Deploy now?</span></a>');
    expect(html).toContain('<span class="pw-who">Ready for your review · HT-128</span>');
    expect(html).toContain('aria-label="Waiting for you: 2"');
    expect(html).not.toContain("phone-elsewhere");
    expect(html).not.toContain("data-phone-chat");
    waitList.now = [];
    const none = phoneAt("#/waiting");
    expect(none).toContain('<p class="pw-count">Nothing waits for you on PC</p>');
    expect(none).not.toContain("pw-row");
    expect(none).not.toContain("place-count");
  });

  it("one thing open (#/waiting/<id>): Back and who asks, no Places bar; at 600px and wider the chat at that item", () => {
    waitList.now = [{ id: "q1", kind: "question", title: "The Chief asks", card: { id: "HT-129", title: "Design" }, text: "Deploy now?",
      answers: ["Deploy now", "Wait for QA"], since: Date.now(), links: [] }];
    const html = phoneAt("#/waiting/q1");
    expect(top(html)).toEqual({ left: "Back", title: "The Chief asks" });
    expect(current(html)).toBeNull();
    expect(html).toContain("pb-ask");
    expect(html).toContain("HT-129 · asked just now");
    // the desktop: the chat, at that item
    layout.phone = false;
    const wide = at("#/waiting/q1");
    expect(wide).toContain('data-chat-page=""');
    expect(wide).toContain('data-item="q1"');
    expect(wide).not.toContain("phone-top");
  });

  it("Waiting for you on a computer that is off: its offline page under ☰, with the Places bar", () => {
    const html = phoneAt("#/waiting", { id: "h2", name: "MacBook", state: "offline", message: null });
    expect(top(html)).toEqual({ left: "menu", title: "Waiting for you" });
    expect(html).toContain(">MacBook is offline</h2>");
    expect(current(html)).toBe("waiting");
  });

  // HT-153 (changed on purpose): the placeholder is gone; the board, read-only (B1, components/phone/PhoneBoard), with its
  // own top bar: ☰ and Board until the project is read, then the project's name that opens the picker
  it("the board (#/board, #/tasks, a project's): ☰ and Board, the read-only line, and the Places bar with Board current", () => {
    for (const hash of ["#/board", "#/tasks", "#/board/project/p1", "#/tasks/project/p1"]) {
      const html = phoneAt(hash);
      expect(top(html), hash).toEqual({ left: "menu", title: "Board" });
      expect(current(html), hash).toBe("board");
      expect(html.match(/<nav class="places"/g), hash).toHaveLength(1);
      expect(html, hash).toContain('<div class="phone-board">');
      expect(html, hash).toContain('<p class="pbd-readonly">Read-only on the phone. Ask the Chief to move or change a card.</p>');
      expect(html, hash).not.toContain("phone-elsewhere");
      expect(html, hash).not.toContain("The board opens in Hersir on PC.");
    }
  });

  it("the board on a computer that is off: its offline page under ☰ and Board, with the Places bar", () => {
    const html = phoneAt("#/board", { id: "h2", name: "MacBook", state: "offline", message: null });
    expect(top(html)).toEqual({ left: "menu", title: "Board" });
    expect(html).toContain(">MacBook is offline</h2>");
    expect(html).not.toContain("pbd-readonly");
    expect(current(html)).toBe("board");
  });

  it("the chat's Places bar has Chat current; one level down (an earlier chat, Earlier chats) PhoneChat leaves it out", () => {
    const html = phoneAt("#/chat");
    expect(current(html)).toBe("chat");
    expect(html.match(/<nav class="places"/g)).toHaveLength(1);
  });

  it("no network on Waiting for you and the board: S8 under their own top bar, with the Places bar", () => {
    for (const [hash, title, place] of [["#/waiting", "Waiting for you", "waiting"], ["#/board", "Board", "board"]] as const) {
      const html = phoneAt(hash, undefined, { online: false });
      expect(top(html), hash).toEqual({ left: "menu", title });
      expect(html).toContain(">No connection</h2>");
      expect(current(html), hash).toBe(place);
    }
  });

  it("no network on Earlier chats: Back and its title, no Places bar", () => {
    const html = phoneAt("#/chats", undefined, { online: false });
    expect(top(html)).toEqual({ left: "Back", title: "Earlier chats" });
    expect(current(html)).toBeNull();
  });

  it("Settings is one level down: Back and Settings, no Places bar, its headings in sentence case", () => {
    layout.phone = true;
    g.window = { location: { hash: "#/settings" }, addEventListener() {}, removeEventListener() {} };
    g.location = g.window.location;
    ws.shown = host({ id: "h1", name: "PC", state: "connected", message: null });
    ws.selected = "h1";
    ws.hosts = [ws.shown];
    ws.went = null;
    const settings = { phone: "iPhone (Safari)", account: "sam@example.com", push: "off", pair: () => {}, signOut: () => {} };
    const html = renderToStaticMarkup(createElement(WebApp, { retry: async () => {}, note: null, closeNote: () => {}, online: true, settings: settings as never }));
    expect(top(html)).toEqual({ left: "Back", title: "Settings" });
    expect(current(html)).toBeNull();
    expect(html).toContain('<h2 id="web-notifications" class="web-group">Notifications</h2>');
    expect(html).toContain('<h2 id="web-this-phone" class="web-group">This phone</h2>');
    expect(html).not.toMatch(/NOTIFICATIONS|THIS PHONE/);
  });

  it("a card and every other address one level down: open it on a computer, no Places bar", () => {
    for (const hash of ["#/task/GA-12", "#/projects"]) {
      const html = phoneAt(hash);
      expect(html, hash).not.toContain("data-phone-chat");
      expect(current(html), hash).toBeNull();
    }
  });
});

// HT-150 QA (design/pwa-2/README.md, *The chat* 5 and 6; C6 and C7): on a phone, once it kept this computer's chat
// (outbox.ts: the chat's id and its Chief), the chat stays when the phone goes offline (C6: the band No connection…, a
// message written then waits for the connection) or the computer sleeps (C7: the band PC is asleep since 14:05… with Switch,
// which opens Switch computer; a message waits for PC) or is connecting again (no band; a message waits for PC). S8 and
// P12 show only where nothing is kept. The bands' words are the card's, word for word.
const outbox = await import("../components/phone/outbox");
const { OFFLINE_BAND, asleepBand, SWITCH, AsleepBand, OfflineBand } = await import("./screens");
describe("HT-150: the chat offline and with the computer asleep", () => {
  const chief = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "chief", status: "active", isLead: true, chatEnabled: true } as never;
  const keep = (hostId = "h1") => outbox.rememberChat(hostId, "t1", chief);
  afterEach(() => { layout.phone = false; store.clear(); outbox.resetOutbox(); });
  const phoneAt = (...args: Parameters<typeof at>) => { layout.phone = true; return at(...args); };
  const after = (html: string, marker: string) => html.slice(html.indexOf(marker));
  const TWO = { hosts: [{ id: "h1", name: "PC", state: "connected", message: null }, { id: "h2", name: "MacBook", state: "connected", message: null }] };

  it("the words are the card's, word for word", () => {
    expect(OFFLINE_BAND).toBe("No connection. What is here stays, and a new message waits on this phone.");
    expect(asleepBand("PC", "14:05")).toBe("PC is asleep since 14:05. The Chief answers when it wakes.");
    expect(SWITCH).toBe("Switch");
    const off = renderToStaticMarkup(createElement(OfflineBand));
    expect(off).toMatch(/^<div class="chat-band" role="status"><span class="chat-band-mark">[\s\S]*<\/span><p class="chat-band-text">No connection\. What is here stays, and a new message waits on this phone\.<\/p><\/div>$/);
    const since = new Date().setHours(14, 5, 0, 0);
    const asleep = renderToStaticMarkup(createElement(AsleepBand, { host: "PC", since, onSwitch: () => {} })).replace(/<!-- -->/g, "");
    expect(asleep).toContain("PC is asleep since 14:05. The Chief answers when it wakes. <button");
    expect(asleep).toMatch(/<button type="button" class="chat-band-link" aria-haspopup="dialog">Switch<\/button>/);
  });

  it("C6: the phone offline with the chat kept: the chat stays under the band, a message waits for the connection; no S8", () => {
    keep();
    const html = phoneAt("#/chat", undefined, { online: false, ...TWO });
    expect(html).toContain('data-phone-chat=""');
    expect(html).toContain('data-waits="connection"');
    expect(after(html, "data-notice")).toMatch(/^data-notice=""><div class="chat-band" role="status">/);
    expect(html).toContain(OFFLINE_BAND);
    expect(html).not.toContain(">No connection</h2>");
    expect(html).not.toContain("Try again");
    // the phone's frame stays: ☰, PC ⌄ and the Places bar
    expect(after(html, "data-menu")).toMatch(/^data-menu=""><button[^>]*aria-label="Menu"/);
    expect(after(html, "data-computer")).toMatch(/^data-computer=""><button type="button" class="phone-computer"/);
    expect(after(html, "data-places")).toMatch(/^data-places=""><nav class="places"/);
    // no P13 band over it
    expect(after(html, "data-band")).toMatch(/^data-band=""><\/div>/);
  });

  it("the full-screen No connection (S8) shows only where nothing is kept: of another computer, or nothing at all", () => {
    expect(phoneAt("#/chat", undefined, { online: false, ...TWO })).toContain(">No connection</h2>");
    keep("h2");
    const html = phoneAt("#/chat", undefined, { online: false, ...TWO });
    expect(html).toContain(">No connection</h2>");
    expect(html).not.toContain("data-phone-chat");
  });

  it("C6 is the chat's: Waiting for you and the board offline keep S8 under their own top bar", () => {
    keep();
    for (const hash of ["#/waiting", "#/board"]) {
      const html = phoneAt(hash, undefined, { online: false, ...TWO });
      expect(html, hash).toContain(">No connection</h2>");
      expect(html, hash).not.toContain(OFFLINE_BAND);
    }
  });

  it("C7: the computer asleep with the chat kept: the chat stays under PC is asleep since <time>… with Switch; a message waits for PC; PC has the hollow ring", () => {
    keep();
    const since = new Date().setHours(14, 5, 0, 0);
    const html = phoneAt("#/chat", { id: "h1", name: "PC", state: "offline", message: null, offlineSince: since });
    expect(html).toContain('data-phone-chat=""');
    expect(html).toContain('data-waits="computer"');
    expect(after(html, "data-notice").replace(/<!-- -->/g, "")).toMatch(/^data-notice=""><div class="chat-band" role="status"><span class="chat-band-mark dot">[\s\S]*?<p class="chat-band-text">PC is asleep since 14:05\. The Chief answers when it wakes\. <button type="button" class="chat-band-link" aria-haspopup="dialog">Switch<\/button><\/p>/);
    // no P12, no P13 band
    expect(html).not.toContain(">PC is offline</h2>");
    expect(html).not.toContain("Check again");
    expect(after(html, "data-band")).toMatch(/^data-band=""><\/div>/);
    // the top bar's PC ⌄ has the hollow ring (StatusDot off) before its name
    expect(after(html, "data-computer")).toMatch(/^data-computer=""><button type="button" class="phone-computer"[^>]*><span class="status-dot" data-status="off"[^>]*><\/span><span class="phone-computer-name">PC<\/span>/);
  });

  it("C7 while PC went offline with its chat open (P13's case): the asleep band, not P13's", () => {
    keep();
    const at0 = new Date().setHours(9, 12, 0, 0);
    const html = phoneAt("#/chat/t1", { id: "h1", name: "PC", state: "offline", message: null, offlineSince: at0 }, { went: { hostId: "h1", at: at0 } });
    expect(html).toContain('data-phone-chat="t1"');
    expect(html).toContain("PC is asleep since 09:12. The Chief answers when it wakes.");
    expect(html).not.toContain("went offline at");
    expect(html).not.toContain("host-band");
  });

  it("the computer connecting again with the chat kept: the chat, no band, a message waits for PC; no Connecting to PC… page", () => {
    keep();
    const html = phoneAt("#/chat", { id: "h1", name: "PC", state: "connecting", message: null });
    expect(html).toContain('data-waits="computer"');
    expect(after(html, "data-notice")).toMatch(/^data-notice=""><\/div>/);
    expect(html).not.toContain(">Connecting to PC…</h2>");
  });

  it("with nothing kept, a computer asleep still shows its offline page (P12), and connected there is no band and nothing waits", () => {
    expect(phoneAt("#/chat", { id: "h1", name: "PC", state: "offline", message: null })).toContain(">PC is offline</h2>");
    keep();
    const html = phoneAt("#/chat");
    expect(html).toContain('data-waits=""');
    expect(after(html, "data-notice")).toMatch(/^data-notice=""><\/div>/);
    expect(after(html, "data-computer")).not.toMatch(/^data-computer=""><button[^>]*><span class="status-dot"/);
  });

  it("a computer that removed the phone: its own page, not the kept chat", () => {
    keep();
    const html = phoneAt("#/chat", { id: "h1", name: "PC", state: "removed", message: "This device was removed from PC." });
    expect(html).toContain(">This device was removed from PC</h2>");
    expect(html).not.toContain("data-phone-chat");
  });

  it("at 600px and wider nothing changes: no network is S8", () => {
    keep();
    const html = at("#/chat", undefined, { online: false, ...TWO });
    expect(html).toContain(">No connection</h2>");
    expect(html).not.toContain(OFFLINE_BAND);
  });

  it("a new session with the same computer doesn't draw the chat again: DrawerHost's key has no epoch, on the phone and the desktop", async () => {
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const src: string = fs.readFileSync(new URL("./WebApp.tsx", import.meta.url), "utf8");
    expect(src).toContain('const chatKey = ws.selected ?? "";');
    const keys = [...src.matchAll(/<DrawerHost key=\{([^}]+)\}>/g)].map((m) => m[1]);
    expect(keys).toEqual(["chatKey", "chatKey"]);
    // the web app's kept chats are per computer, without the epoch (useChat.ts)
    const chat: string = fs.readFileSync(new URL("../components/chat/useChat.ts", import.meta.url), "utf8");
    expect(chat).toContain('const workspace = web ? `${ws.selected ?? ""}` : `${ws.selected ?? ""}#${ws.epoch}`;');
  });
});

// HT-137 QA: the Teams switch on app.hersir.dev (src/lib/teams.ts): a workspace's pages show only with VITE_HERSIR_TEAMS=1;
// without it (a release's web build) #/ws/<id> is the chat, as any other address the web app doesn't know. The account's
// pages (Account, Devices, Plan and billing) aren't Teams: they show either way.
describe("HT-137: the Teams switch on app.hersir.dev", () => {
  const device = { deviceId: "d1", token: "t", server: "https://cloud.hersir.dev", box: {} as never, hosts: [], account: { id: "a1", email: "sam@example.com" } };
  const yotech = { id: "w1", name: "Yotech", role: "viewer", memberId: "m1", seats: 5, status: "active" };
  afterEach(() => { vi.unstubAllEnvs(); vi.resetModules(); teamsList.now = null; });

  async function webAppAt(on: string, hash: string, phone = false): Promise<string> {
    vi.stubEnv("VITE_HERSIR_TEAMS", on);
    vi.resetModules();
    const { WebApp: App } = await import("./WebApp");
    layout.phone = phone;
    g.window = { location: { hash }, addEventListener() {}, removeEventListener() {} };
    g.location = g.window.location;
    ws.shown = host({ id: "h1", name: "PC", state: "connected", message: null });
    ws.selected = "h1";
    ws.hosts = [ws.shown];
    ws.went = null;
    teamsList.now = [yotech];
    return renderToStaticMarkup(createElement(App, { retry: async () => {}, note: null, closeNote: () => {}, online: true, device: device as never }));
  }

  it("with VITE_HERSIR_TEAMS=1 a workspace's address shows its page: its name, its places and the switcher's chip", async () => {
    const html = await webAppAt("1", "#/ws/w1/members");
    expect(html).not.toContain("data-chat-page");
    expect(html).toContain("Yotech");
    expect(html).toContain('href="#/ws/w1/members"');
    // a viewer's places: no Audit log, no Plan and seats
    expect(html).not.toContain('href="#/ws/w1/audit"');
    expect(html).not.toContain('href="#/ws/w1/plan"');
  });

  it("without it (\"\", \"0\" or \"true\"), as a release's web build, the same address is the chat and nothing names a workspace", async () => {
    for (const off of ["", "0", "true"]) {
      for (const hash of ["#/ws/w1", "#/ws/w1/members", "#/ws/w1/audit", "#/ws/w1/plan", "#/invite"]) {
        const html = await webAppAt(off, hash);
        expect(html, `${off} ${hash}`).toContain("data-chat-page");
        expect(html, `${off} ${hash}`).not.toContain("Yotech");
        expect(html, `${off} ${hash}`).not.toContain("ws-switch");
        expect(html, `${off} ${hash}`).not.toContain("Workspaces");
      }
    }
  });

  // HT-138 QA: the read-only board and card page of a workspace's shared projects are Teams places too
  it("without it, a workspace's board and card addresses are the chat, at a computer's width and on a phone; nothing reads a shared board", async () => {
    for (const off of ["", "0", "true"]) {
      for (const hash of ["#/ws/w1/board", "#/ws/w1/board/p1", "#/ws/w1/card/KADE-1"]) {
        for (const phone of [false, true]) {
          const html = await webAppAt(off, hash, phone);
          const at = `${off} ${hash} ${phone ? "phone" : "computer"}`;
          expect(html, at).not.toContain("Yotech");
          expect(html, at).not.toContain("tm-board");
          expect(html, at).not.toContain("Reading the shared projects");
          expect(html, at).not.toContain("Read-only for now. Cards change on the computers that share them.");
        }
      }
    }
  });

  it("with it, a workspace's board address shows the board's place, at a computer's width and on a phone", async () => {
    for (const phone of [false, true]) {
      const html = await webAppAt("1", "#/ws/w1/board", phone);
      expect(html, phone ? "phone" : "computer").not.toContain("data-chat-page");
    }
    expect(await webAppAt("1", "#/ws/w1/board")).toContain("Reading the shared projects");
  });

  it("the account's pages show with and without it, with the links out to cloud.hersir.dev on Account", async () => {
    for (const on of ["1", ""]) {
      for (const [hash, title] of [["#/account", "Account"], ["#/account/devices", "Devices"], ["#/account/plan", "Plan and billing"]]) {
        const html = await webAppAt(on, hash);
        expect(html, `${on} ${hash}`).not.toContain("data-chat-page");
        expect(html, `${on} ${hash}`).toContain(`<h1>${title}</h1>`);
      }
      const account = await webAppAt(on, "#/account");
      expect(account).toContain("Sign-in and security, on cloud.hersir.dev");
      for (const [link, path] of [["Password", "password"], ["Two-step sign-in", "two-factor"], ["Google", "google"], ["Delete account", "delete"]]) {
        expect(account, `${on} ${link}`).toMatch(new RegExp(`href="https://cloud\\.hersir\\.dev/account/${path}"[^>]*>.*?${link}<`));
      }
      // your workspaces on Account are Teams: only with the switch
      if (on === "1") expect(account).toContain('href="#/ws/w1"');
      else expect(account).not.toContain("Yotech");
    }
  });

  it("on a phone the account's pages are one level down: Back and their title, no Places bar (HT-129's AC1, DV1, PB1)", async () => {
    for (const [hash, title] of [["#/account", "Account"], ["#/account/devices", "Devices"], ["#/account/plan", "Plan and billing"]]) {
      const html = await webAppAt("", hash, true);
      const bar = html.slice(html.indexOf('<header class="phone-top">'), html.indexOf("</header>"));
      expect(bar, hash).toContain('aria-label="Back"');
      expect(bar.match(/<h1 class="phone-title">([\s\S]*?)<\/h1>/)?.[1]?.replace(/<[^>]+>/g, ""), hash).toBe(title);
      expect(html, hash).not.toContain('<nav class="places"');
      expect(html, hash).not.toContain("data-phone-chat");
    }
  });
});
