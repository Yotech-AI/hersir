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
  "#/tasks", "#/board", "#/inbox", "#/tasks/project/p1", "#/task/GA-12", "#/task/GA-12/changes", "#/task/GA-12/changes/run/r1",
  "#/task/GA-12/screenshots", "#/projects", "#/project/p1", "#/project/p1/time", "#/clients", "#/client/c1", "#/doc/d1",
  "#/devdocs/p1", "#/devdocs/p1/api", "#/team", "#/team/t1", "#/agent/a1", "#/users", "#/settings", "#/settings/cloud",
  "#/usage", "#/usage/agents", "#/memory", "#/memory/shared/n1", "#/memory/graph", "#/editor", "#/editor/src/main.ts",
  "#/terminal", "#/terminal/t1", "#/nonsense", "#/", "",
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
