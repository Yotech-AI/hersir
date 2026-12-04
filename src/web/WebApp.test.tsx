// GA-396 QA: the web app's window shows only the Chief's chat: the app's own Chat page for #/chat, #/chat/<id> and
// #/chats, and Open this on a computer. for every other address, a card's included (where a card's link in a chat
// goes in the web app). No sidebar. A computer that can't be reached shows its sentence and Try again instead of the chat.
// WebApp is rendered to markup (react-dom/server); the Chat page, the hosts and the drawers are stand-ins.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";

type Shown = { id: string; name: string; state: string; message: string | null } | null;
const ws: { shown: Shown; selected: string | null; epoch: number } = { shown: null, selected: null, epoch: 0 };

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

/** The web app's window at an address. */
function at(hash: string, shown: Shown = { id: "h1", name: "PC", state: "connected", message: null }): string {
  g.window = { location: { hash }, addEventListener() {}, removeEventListener() {} };
  ws.shown = shown;
  ws.selected = shown?.id ?? null;
  return renderToStaticMarkup(createElement(WebApp, { retry: async () => {}, note: null, closeNote: () => {} }));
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

  it("a computer that can't be reached shows its sentence and Try again instead of the chat; other addresses still say Open this on a computer.", () => {
    const off = at("#/chat", { id: "h1", name: "PC", state: "offline", message: null });
    expect(off).toContain("PC is offline.");
    expect(off).toContain("Try again");
    expect(off).not.toContain("data-chat-page");
    const why = at("#/chat/x", { id: "h1", name: "PC", state: "removed", message: "This device was removed from PC." });
    expect(why).toContain("This device was removed from PC.");
    expect(at("#/tasks", { id: "h1", name: "PC", state: "offline", message: null })).toContain(ON_A_COMPUTER);
  });
});
