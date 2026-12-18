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
  ChatPage: ({ id, archive }: { id?: string; archive?: boolean }) =>
    createElement("section", { "data-chat-page": id ?? "", "data-archive": String(!!archive) }, "the Chat page"),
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
    PhoneChat: ({ id, archive, at, menu, computer, places, band }: { id?: string; archive?: boolean; at?: string; menu?: unknown; computer?: unknown; places?: unknown; band?: unknown }) =>
      createElement("section", { "data-phone-chat": id ?? "", "data-archive": String(!!archive), "data-at": at ?? "" },
        createElement("div", { "data-menu": "" }, menu as never), createElement("div", { "data-computer": "" }, computer as never),
        createElement("div", { "data-places": "" }, places as never), createElement("div", { "data-band": "" }, band as never)),
  };
});

// HT-146: what waits for you, as the Places bar and the Waiting for you placeholder read it
const waitList: { now: unknown[] | null } = { now: null };
vi.mock("../lib/waiting", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useWaiting: (on: boolean) => (on ? waitList.now : []) }));

const { WebApp } = await import("./WebApp");
const { ON_A_COMPUTER } = await import("../lib/webApp");
const { href } = await import("../router");

const g = globalThis as unknown as { window?: unknown };
const before = g.window;
afterEach(() => { g.window = before; });

/** A host as the web app's window lists it (main.ts hostList): no projects, no Inbox. */
const host = (h: Host): Host => ({ offlineSince: null, projects: [], inbox: 0, ...h });

/** The web app's window at an address. `hosts`: the window's computers (the shown one alone by default); `online`: the
 *  phone's network; `went`: the shown host went offline while its page was open. */
function at(hash: string, shown: Shown = { id: "h1", name: "PC", state: "connected", message: null },
  { hosts, online = true, went = null }: { hosts?: Host[]; online?: boolean; went?: { hostId: string; at: number } | null } = {}): string {
  g.window = { location: { hash }, addEventListener() {}, removeEventListener() {} };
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

  it("a computer that removed this phone: its page in the island with Add a computer", () => {
    const html = phoneAt("#/chat", { id: "h1", name: "PC", state: "removed", message: "This device was removed from PC." });
    expect(html).toContain(">This device was removed from PC</h2>");
    expect(html).toContain("Add a computer");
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

  it("Waiting for you (#/waiting): ☰ and its title, a placeholder until card 8, and the Places bar with Waiting current", () => {
    waitList.now = [{ id: "w1" }, { id: "w2" }];
    const html = phoneAt("#/waiting");
    expect(top(html)).toEqual({ left: "menu", title: "Waiting for you" });
    expect(current(html)).toBe("waiting");
    expect(html).toContain('<div class="phone-elsewhere" role="status"><p class="t-section">2 waiting for you.</p><span>Answer each one at the end of the chat.</span><a class="btn" href="#/chat">Open the chat</a></div>');
    expect(html).toContain('aria-label="Waiting for you: 2"');
    expect(html).not.toContain("data-phone-chat");
    waitList.now = [];
    expect(phoneAt("#/waiting")).toContain("<p class=\"t-section\">Nothing waits for you.</p><span>When the Chief or an agent needs you, it shows in the chat.</span></div>");
  });

  it("Waiting for you on a computer that is off: its offline page under ☰, with the Places bar", () => {
    const html = phoneAt("#/waiting", { id: "h2", name: "MacBook", state: "offline", message: null });
    expect(top(html)).toEqual({ left: "menu", title: "Waiting for you" });
    expect(html).toContain(">MacBook is offline</h2>");
    expect(current(html)).toBe("waiting");
  });

  it("the board (#/board, #/tasks): ☰ and Board, a placeholder that says it opens on the computer, and the Places bar with Board current", () => {
    for (const hash of ["#/board", "#/tasks"]) {
      const html = phoneAt(hash);
      expect(top(html), hash).toEqual({ left: "menu", title: "Board" });
      expect(current(html), hash).toBe("board");
      expect(html).toContain(`<div class="phone-elsewhere" role="status">`);
      expect(html).toContain(`<p class="t-section">${ON_A_COMPUTER}</p><span>The board opens in Hersir on PC.</span>`);
    }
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
    for (const hash of ["#/task/GA-12", "#/projects", "#/board/project/p1"]) {
      const html = phoneAt(hash);
      expect(html, hash).not.toContain("data-phone-chat");
      expect(current(html), hash).toBeNull();
    }
  });
});
