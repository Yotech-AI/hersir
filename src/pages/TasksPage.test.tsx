// GA-2: the Tasks page has its board/list toggle. HT-13: the Inbox (always the list, with no toggle) is gone.
// Rendered to HTML on the server, so no data loads: this checks the toolbar and which view the page picks.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { TasksPage } from "./TasksPage";

let store: Map<string, string>;
beforeEach(() => {
  store = new Map();
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
    removeItem: (k: string) => void store.delete(k),
  });
});
afterEach(() => vi.unstubAllGlobals());

const tasks = (initialView?: "list" | "board") => renderToStaticMarkup(<TasksPage initialView={initialView} onNewTask={() => {}} />);
// The Group button only shows in the list view, so it tells which view the page is in.
const hasGroup = (html: string) => html.includes("</svg>Group</button>");
const toggle = (html: string) => ({
  shown: html.includes('aria-label="View"'),
  board: /aria-pressed="true" aria-label="Board"/.test(html),
  list: /aria-pressed="true" aria-label="List"/.test(html),
});

// HT-13: the Inbox is gone (what waits for you is in the chat), so the Tasks page has no Inbox mode: whatever it is handed,
// it is Tasks, with its toggle, and never says Inbox.
describe("no Inbox (HT-13)", () => {
  it("is Tasks with its toggle, even handed the old inboxFor", () => {
    const html = renderToStaticMarkup(<TasksPage {...({ inboxFor: "you" } as object)} onNewTask={() => {}} />);
    expect(html).toContain("<b>Tasks</b>");
    expect(toggle(html).shown).toBe(true);
    expect(html).not.toMatch(/Inbox|From the Chief|Run this for me/);
  });

  it("never says Inbox, on the list or the board", () => {
    expect(tasks("list")).not.toContain("Inbox");
    expect(tasks("board")).not.toContain("Inbox");
  });
});

describe("Tasks page", () => {
  it("keeps the toggle, with the board as the default", () => {
    const html = tasks();
    expect(html).toContain("<b>Tasks</b>");
    expect(toggle(html)).toEqual({ shown: true, board: true, list: false });
    expect(html).toContain('title="Board (Ctrl+B)"');
    expect(html).toContain('title="List (Ctrl+B)"');
    expect(hasGroup(html)).toBe(false);
  });

  it("remembers a saved list choice", () => {
    store.set("gizai-tasks-view", JSON.stringify("list"));
    const html = tasks();
    expect(toggle(html)).toEqual({ shown: true, board: false, list: true });
    expect(hasGroup(html)).toBe(true);
  });

  it("ignores an old Inbox choice", () => {
    store.set("gizai-inbox-view", JSON.stringify("list"));
    expect(toggle(tasks())).toEqual({ shown: true, board: true, list: false });
  });

  it("opens #/board on the board", () => {
    expect(toggle(tasks("board"))).toEqual({ shown: true, board: true, list: false });
  });
});
