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
// phone's chats (PhoneChat) is a stand-in that shows the chip and the band the window gives it (e2e/web covers its own).
const layout = { phone: false };
vi.mock("../components/phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => layout.phone, useVisualViewport: () => {} }));
vi.mock("../components/phone/PhoneChat", async (importOriginal) => {
  const real = await importOriginal<typeof import("../components/phone/PhoneChat")>();
  return {
    ...real,
    PhoneChat: ({ id, archive, chip, band }: { id?: string; archive?: boolean; chip?: unknown; band?: unknown }) =>
      createElement("section", { "data-phone-chat": id ?? "", "data-archive": String(!!archive) },
        createElement("div", { "data-chip": "" }, chip as never), createElement("div", { "data-band": "" }, band as never)),
  };
});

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
  it("the chip says which computer the chat works on and opens YOUR COMPUTERS", () => {
    const html = at("#/chat");
    expect(html).toContain('aria-label="PC: Connected · you work on PC now. Your computers"');
    expect(html).toContain('aria-haspopup="dialog"');
    expect(at("#/chat", { id: "h2", name: "MacBook", state: "offline", message: null })).toContain('aria-label="MacBook: Offline. Your computers"');
  });

  it("no network: S8 instead of the chat, naming the computers, and the chip shows the offline mark", () => {
    const html = at("#/chat", undefined, { online: false, hosts: [{ id: "h1", name: "PC", state: "connected", message: null }, { id: "h2", name: "MacBook", state: "connected", message: null }] });
    expect(html).toContain(">No connection</h2>");
    expect(html).toContain("This phone is offline, so Hersir can&#x27;t reach PC or MacBook. It tries again as soon as the phone is back online.");
    expect(html).toContain("Try again");
    expect(html).not.toContain("data-chat-page");
    expect(html).toContain('aria-label="PC: Offline. Your computers"');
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

  it("the chats: the phone's frame, the chip given to the list's top bar (its left), and no desktop top bar or side tools", () => {
    const html = phoneAt("#/chat");
    expect(html).toContain('class="app side-closed web-app phone"');
    expect(html).toContain("data-phone-chat");
    expect(html).not.toContain("data-chat-page");
    expect(after(html, "data-chip")).toMatch(/^data-chip=""><button type="button" class="web-chip"[^>]*aria-label="PC: Connected · you work on PC now. Your computers"/);
    expect(html).not.toContain("web-side-tools");
    expect(html).not.toContain('class="topbar"');
    // no band while PC is connected
    expect(after(html, "data-band")).toMatch(/^data-band=""><\/div>/);
  });

  it("a chat and the Archive get the chip and no band too; PhoneChat puts Back there itself", () => {
    expect(phoneAt("#/chat/t1")).toContain('data-phone-chat="t1" data-archive="false"');
    expect(phoneAt("#/chats")).toContain('data-phone-chat="" data-archive="true"');
  });

  it("no network (S8): the phone's top bar with the chip's offline mark at its left and Chat, then S8 in the island; no chat", () => {
    const html = phoneAt("#/chat/t1", undefined, { online: false, hosts: [{ id: "h1", name: "PC", state: "connected", message: null }, { id: "h2", name: "MacBook", state: "connected", message: null }] });
    expect(html).toMatch(/<header class="phone-top"><button type="button" class="web-chip"[^>]*aria-label="PC: Offline. Your computers"[\s\S]*?<h1 class="phone-title">Chat<\/h1><\/header><div class="phone-island"><div class="content web-center" role="status">/);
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

  it("a computer that is off (P12): the chip and its name in the phone's top bar, its offline page in the island with Check again, not main's Try again", () => {
    const html = phoneAt("#/chat", { id: "h2", name: "MacBook", state: "offline", message: null });
    expect(html).toMatch(/<header class="phone-top"><button type="button" class="web-chip"[^>]*aria-label="MacBook: Offline. Your computers"[\s\S]*?<h1 class="phone-title">MacBook<\/h1><\/header><div class="phone-island"><div class="content"><section class="host-off"/);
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
    expect(html).toContain('<h1 class="phone-title">MacBook</h1>');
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

  it("at 600px and wider the desktop's layout stays: the chip in the side tools, the Chat page, no phone frame", () => {
    const html = at("#/chat");
    expect(html).not.toContain("web-app phone");
    expect(html).toMatch(/<div class="side-tools web-side-tools"><button type="button" class="web-chip"/);
    expect(html).toContain("data-chat-page");
    expect(html).not.toContain("phone-top");
  });
});
