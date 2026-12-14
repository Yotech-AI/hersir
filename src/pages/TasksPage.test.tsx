// GA-2: the Tasks page has its board/list toggle. HT-13: the Inbox (always the list, with no toggle) is gone. HT-42 (Figma
// hersir-slim, frame 23 Board): the toggle is Board | List, two text buttons in the top bar, and the page is called Board on
// the board. Rendered to HTML on the server, so no data loads: this checks the top bar and which view the page picks.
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

const tasks = (initialView?: "list" | "board") => renderToStaticMarkup(<TasksPage initialView={initialView} />);
// The Group button only shows in the list view, so it tells which view the page is in.
const hasGroup = (html: string) => html.includes("</svg>Group</button>");
const toggle = (html: string) => ({
  shown: html.includes('aria-label="View"'),
  board: /aria-pressed="true" title="Board \([^)]*\)">Board<\/button>/.test(html),
  list: /aria-pressed="true" title="List \([^)]*\)">List<\/button>/.test(html),
});

// HT-13: the Inbox is gone (what waits for you is in the chat), so the Tasks page has no Inbox mode: whatever it is handed,
// it is Tasks, with its toggle, and never says Inbox.
describe("no Inbox (HT-13)", () => {
  it("is Tasks with its toggle, even handed the old inboxFor", () => {
    const html = renderToStaticMarkup(<TasksPage {...({ inboxFor: "you" } as object)} />);
    expect(html).toContain("<b>Board</b>");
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
    expect(html).toContain("<b>Board</b>");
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
    expect(html).toContain("<b>Tasks</b>");
  });

  it("ignores an old Inbox choice", () => {
    store.set("gizai-inbox-view", JSON.stringify("list"));
    expect(toggle(tasks())).toEqual({ shown: true, board: true, list: false });
  });

  it("opens #/board on the board", () => {
    expect(toggle(tasks("board"))).toEqual({ shown: true, board: true, list: false });
  });
});

// HT-42 (Figma hersir-slim, frame 23 Board): the controls sit in the top bar. Left to right: the page's name, the project
// select, Board | List, the other controls (they fold: .board-tools), and on the right search, the status bar and the
// gear. The island toolbar of GA-293 and the crumbs' task count are gone. (The menu button comes before them while the
// sidebar is closed: the App puts it there, AppSidebarKey.test.)
describe("the board's top bar (HT-42)", () => {
  const html = tasks("board");
  const top = html.slice(html.indexOf('<div class="topbar board-top">'));
  const at = (s: string) => top.indexOf(s);

  it("has Board, the project select on All projects with a chevron, Board | List, the other controls, then search, the status bar and the gear", () => {
    expect(html).toContain('<div class="topbar board-top"><div class="crumbs"><b>Board</b></div>');
    expect(top).toMatch(/<button type="button" class="proj-select" title="Every project&#x27;s tasks"><span class="proj-name">All projects<\/span><svg[^>]*lucide-chevron-down/);
    expect(top).toMatch(/<div class="seg view-seg" role="group" aria-label="View"><button type="button" aria-pressed="true" title="Board \(Ctrl\+B\)">Board<\/button><button type="button" aria-pressed="false" title="List \(Ctrl\+B\)">List<\/button><\/div><div class="board-tools">/);
    const order = ["<b>Board</b>", 'class="proj-select"', 'aria-label="View"', 'class="board-tools"', 'aria-label="Search tasks"', ">Filters</button>",
      ">Sort</button>", 'aria-label="Archived cards"', ">Ask the Chief for a card</button>", 'class="actions board-actions"', 'aria-label="Search"',
      'class="sb-room"', 'aria-label="Settings"'];
    const where = order.map(at);
    expect(where.every((n) => n >= 0)).toBe(true);
    expect(where).toEqual([...where].sort((a, b) => a - b));
    expect(top).toContain('title="Search (Ctrl+K)"');
  });

  it("has no island toolbar, no task count in the crumbs, and no icon-only Board and List", () => {
    expect(html).not.toMatch(/island-bar|island-toolbar|class="toolbar/);
    expect(html).not.toContain('class="faint"');
    expect(html).not.toMatch(/lucide-columns3|lucide-columns-3|lucide-list"/);
    expect(html).not.toContain("with-ask");
  });

  it("the list keeps the same top bar, with Group, under the name Tasks", () => {
    const list = tasks("list");
    expect(list).toContain('<div class="topbar board-top"><div class="crumbs"><b>Tasks</b></div>');
    expect(list).toContain('class="proj-select"');
    expect(hasGroup(list)).toBe(true);
    expect(list).toContain('aria-label="Settings"');
  });
});
