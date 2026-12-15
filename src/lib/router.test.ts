import { describe, expect, it } from "vitest";
import { href, inWindow, parseHash, SETTINGS_TABS, USAGE_TABS, type Route } from "../router";

describe("router", () => {
  it("round-trips routes", () => {
    for (const r of [{ page: "tasks" }, { page: "task", id: "0192-abc" }, { page: "client", id: "x" }, { page: "board" }] as const)
      expect(parseHash(href(r))).toEqual(r);
  });
  // HT-35: Hersir opens on the chat. An empty address (how Hersir starts), #/ and an address that isn't a page are the
  // one chat; #/tasks and #/board stay the board. HT-13: the Inbox is gone, and #/inbox opens the chat.
  it("defaults to the chat for empty or unknown hashes (HT-35)", () => {
    expect(parseHash("")).toEqual({ page: "chat" });
    expect(parseHash("#")).toEqual({ page: "chat" });
    expect(parseHash("#/")).toEqual({ page: "chat" });
    expect(parseHash("#/nope")).toEqual({ page: "chat" });
    expect(parseHash("#/nothing-here")).toEqual({ page: "chat" });
    expect(parseHash("#/nothing-here/abc")).toEqual({ page: "chat" });
    expect(href(parseHash(""))).toBe("#/chat");
  });
  it("keeps #/tasks, #/board and #/chat as they were (HT-35)", () => {
    expect(parseHash("#/tasks")).toEqual({ page: "tasks" });
    expect(parseHash("#/board")).toEqual({ page: "board" });
    expect(parseHash("#/chat")).toEqual({ page: "chat" });
    expect(parseHash("#/chat/c1")).toEqual({ page: "chat", id: "c1" });
  });
  it("ignores an id on pages that don't take one", () => {
    expect(parseHash("#/clients/abc")).toEqual({ page: "clients" });
  });
});

describe("doc pages", () => {
  it("opens a doc by id and falls back to projects without one", () => {
    expect(parseHash("#/doc/abc")).toEqual({ page: "doc", id: "abc" });
    expect(parseHash("#/doc")).toEqual({ page: "projects" });
  });
});

describe("Docs pages", () => {
  it("opens a project's Docs by the project's id, and falls back to projects without one", () => {
    expect(parseHash("#/devdocs/p1")).toEqual({ page: "devdocs", id: "p1" });
    expect(href({ page: "devdocs", id: "p1" })).toBe("#/devdocs/p1");
    expect(parseHash("#/devdocs")).toEqual({ page: "projects" });
  });
  it("keeps the Docs page's own address after the project's id, query and all", () => {
    const docs = "reference/app%2FUser.php%23User@L5?kind=class,method&folder=app";
    expect(parseHash(`#/devdocs/p1/${docs}`)).toEqual({ page: "devdocs", id: "p1", docs });
    expect(href({ page: "devdocs", id: "p1", docs })).toBe(`#/devdocs/p1/${docs}`);
    expect(parseHash("#/devdocs/p1/decisions/0001")).toEqual({ page: "devdocs", id: "p1", docs: "decisions/0001" });
    expect(parseHash("#/devdocs/p1/")).toEqual({ page: "devdocs", id: "p1" });
  });
});

describe("team page", () => {
  it("can select an agent and stays on the team page without one", () => {
    expect(parseHash("#/team/agent-1")).toEqual({ page: "team", id: "agent-1" });
    expect(parseHash("#/team")).toEqual({ page: "team" });
  });
});

// HT-13: the Inbox is gone; what waits for you is in the chat (Waiting for you, HT-12). An old link or a bookmark to
// #/inbox, with or without a project, opens the chat.
describe("#/inbox (HT-13)", () => {
  it("opens the chat, with or without a project after it", () => {
    expect(parseHash("#/inbox")).toEqual({ page: "chat" });
    expect(parseHash("#/inbox/")).toEqual({ page: "chat" });
    expect(parseHash("#/inbox/project/0192-p1")).toEqual({ page: "chat" });
    expect(parseHash("#/inbox/whatever/p1")).toEqual({ page: "chat" });
    expect(href(parseHash("#/inbox"))).toBe("#/chat");
  });
});

describe("agent pages", () => {
  it("open an agent by id and fall back to the team page", () => {
    expect(parseHash("#/agent/a1")).toEqual({ page: "agent", id: "a1" });
    expect(parseHash("#/agent")).toEqual({ page: "team" });
  });
  it("knows the chat page, with or without a thread", () => {
    expect(parseHash("#/chat")).toEqual({ page: "chat" });
    expect(parseHash("#/chat/abc")).toEqual({ page: "chat", id: "abc" });
  });
  it("opens the chat at what the Chief asked there (HT-7), what a notification links to", () => {
    expect(parseHash("#/chat?item=0193a5c2-4d5e")).toEqual({ page: "chat", item: "0193a5c2-4d5e" });
    expect(href({ page: "chat", item: "0193a5c2-4d5e" })).toBe("#/chat?item=0193a5c2-4d5e");
    for (const id of ["m1", "a b", "a&b=c", "50%"]) expect(parseHash(href({ page: "chat", item: id })), id).toEqual({ page: "chat", item: id });
    // no item, or a broken one, is still the chat; a chat the address names goes before an item
    for (const h of ["#/chat?", "#/chat?item=", "#/chat?other=1"]) expect(parseHash(h), h).toEqual({ page: "chat" });
    expect(parseHash("#/chat?item=%E0%A4%A").page).toBe("chat");
    expect(href({ page: "chat", id: "c1", item: "m1" })).toBe("#/chat/c1");
  });
  // HT-28 QA: a search hit's message, in the chat you write in or in an earlier chat
  it("opens a chat at a message a search hit names (HT-28): #/chat?at=<id>, #/chat/<chat id>?at=<id>", () => {
    expect(parseHash("#/chat?at=0193a5c2-4d5e")).toEqual({ page: "chat", at: "0193a5c2-4d5e" });
    expect(parseHash("#/chat/c9?at=m41")).toEqual({ page: "chat", id: "c9", at: "m41" });
    expect(parseHash("#chat/c9/?at=m41")).toEqual({ page: "chat", id: "c9", at: "m41" });
    expect(href({ page: "chat", at: "m41" })).toBe("#/chat?at=m41");
    expect(href({ page: "chat", id: "c9", at: "m41" })).toBe("#/chat/c9?at=m41");
    for (const at of ["m1", "a b", "a&b=c", "50%", "x?y/z"]) {
      expect(parseHash(href({ page: "chat", at })), at).toEqual({ page: "chat", at });
      expect(parseHash(href({ page: "chat", id: "c/9 x", at })), at).toEqual({ page: "chat", id: "c/9 x", at });
    }
    // no message, or an empty one, is the chat as before; an earlier chat keeps its id
    for (const h of ["#/chat?at=", "#/chat?other=1"]) expect(parseHash(h), h).toEqual({ page: "chat" });
    expect(parseHash("#/chat/c9?")).toEqual({ page: "chat", id: "c9" });
    expect(parseHash("#/chat/c9?at=")).toEqual({ page: "chat", id: "c9" });
    // an item belongs to the chat you write in: an earlier chat's address has none
    expect(parseHash("#/chat/c9?item=a&at=m41")).toEqual({ page: "chat", id: "c9", at: "m41" });
    expect(parseHash("#/chat?item=a&at=m41")).toEqual({ page: "chat", item: "a", at: "m41" });
    // without at, the addresses are as before
    expect(href({ page: "chat" })).toBe("#/chat");
    expect(href({ page: "chat", id: "c9" })).toBe("#/chat/c9");
    expect(parseHash("#/chats")).toEqual({ page: "chats" });
  });
});

describe("chat archive (GA-46)", () => {
  it("is #/chats, a page of its own", () => {
    expect(parseHash("#/chats")).toEqual({ page: "chats" });
    expect(href({ page: "chats" })).toBe("#/chats");
    expect(parseHash(href({ page: "chats" }))).toEqual({ page: "chats" });
  });
  it("takes no id, and chat/<id> is still one chat", () => {
    expect(parseHash("#/chats/abc")).toEqual({ page: "chats" });
    expect(parseHash("#/chat/archive")).toEqual({ page: "chat", id: "archive" });
  });
});

describe("Settings tabs (GA-42)", () => {
  it("opens a tab from #/settings/<tab>, for each of the eight tabs (GA-360 added Hersir Cloud, #/settings/cloud; HT-20 took MCP servers out; HT-32 split Agents and runs in three)", () => {
    for (const tab of ["general", "appearance", "notifications", "clis", "defaults", "runs", "github", "cloud"])
      expect(parseHash(`#/settings/${tab}`)).toEqual({ page: "settings", id: tab });
  });
  it("lists the tabs in the order Settings shows them", () => {
    expect(SETTINGS_TABS).toEqual(["general", "appearance", "notifications", "clis", "defaults", "runs", "github", "cloud"]);
  });
  it("opens Runs for #/settings/agents, Agents and runs' old address (HT-32), and only that old address moves", () => {
    expect(parseHash("#/settings/agents")).toEqual({ page: "settings", id: "runs" });
    expect(parseHash("#/settings/agents/")).toEqual({ page: "settings", id: "runs" });
    expect(SETTINGS_TABS as readonly string[]).not.toContain("agents");
    // Usage keeps its own Agents tab
    expect(parseHash("#/usage/agents")).toEqual({ page: "usage", id: "agents" });
    expect(parseHash("#/settings/Agents")).toEqual({ page: "settings" });
    // a link always gets the new address
    expect(href({ page: "settings", id: "runs" })).toBe("#/settings/runs");
  });
  it("opens General (no tab) for #/settings, and for a tab it doesn't know", () => {
    expect(parseHash("#/settings")).toEqual({ page: "settings" });
    expect(parseHash("#/settings/")).toEqual({ page: "settings" });
    expect(parseHash("#/settings/nope")).toEqual({ page: "settings" });
    expect(parseHash("#/settings/Appearance")).toEqual({ page: "settings" });
    // HT-20: the MCP servers tab is gone, so an old link to it opens General
    expect(parseHash("#/settings/mcp")).toEqual({ page: "settings" });
  });
  it("round-trips a tab through href, the link a page or notice uses", () => {
    expect(href({ page: "settings", id: "appearance" })).toBe("#/settings/appearance");
    expect(parseHash(href({ page: "settings", id: "github" }))).toEqual({ page: "settings", id: "github" });
    expect(href({ page: "settings", id: "cloud" })).toBe("#/settings/cloud");
    expect(parseHash(href({ page: "settings", id: "cloud" }))).toEqual({ page: "settings", id: "cloud" });
    expect(parseHash(href({ page: "settings" }))).toEqual({ page: "settings" });
  });
  it("leaves the other pages with an id as they were", () => {
    expect(parseHash("#/task/abc")).toEqual({ page: "task", id: "abc" });
    // GA-389: Usage has its own tabs in the address now (below); one it does not know is Subscription, as before
    expect(parseHash("#/usage/nope")).toEqual({ page: "usage" });
  });
});

// GA-389 QA: Usage's tabs are the Settings window's items under Usage, #/usage/<tab>; #/usage is Subscription. The window
// opens on #/settings, #/usage and #/users, and on no other page.
describe("Usage tabs and the Settings window's addresses (GA-389)", () => {
  it("lists Usage's tabs in the order the window shows them", () => {
    expect(USAGE_TABS).toEqual(["subscription", "total", "agents", "projects"]);
  });
  it("opens each tab at #/usage/<tab>, and Subscription (no tab) at #/usage or a tab it does not know", () => {
    for (const tab of USAGE_TABS) {
      expect(parseHash(`#/usage/${tab}`)).toEqual({ page: "usage", id: tab });
      expect(href({ page: "usage", id: tab })).toBe(`#/usage/${tab}`);
    }
    expect(parseHash("#/usage")).toEqual({ page: "usage" });
    expect(parseHash("#/usage/")).toEqual({ page: "usage" });
    expect(parseHash("#/usage/Total")).toEqual({ page: "usage" });
    expect(href({ page: "usage" })).toBe("#/usage");
  });
  it("#/users keeps working, without an id", () => {
    expect(parseHash("#/users")).toEqual({ page: "users" });
    expect(parseHash("#/users/x")).toEqual({ page: "users" });
  });
  it("puts Settings, Usage and Users in the window, and every other page under it", () => {
    for (const h of ["#/settings", "#/settings/github", "#/usage", "#/usage/agents", "#/users"]) expect(inWindow(parseHash(h)), h).toBe(true);
    for (const h of ["", "#/board", "#/task/t1", "#/team", "#/projects", "#/memory", "#/chat/c1", "#/agent/a1"]) expect(inWindow(parseHash(h)), h).toBe(false);
  });
});

describe("Memory page (GA-68)", () => {
  it("#/memory is every note, with a note's id after it to open that note", () => {
    expect(parseHash("#/memory")).toEqual({ page: "memory" });
    expect(parseHash("#/memory/")).toEqual({ page: "memory" });
    expect(parseHash("#/memory/n1")).toEqual({ page: "memory", id: "n1" });
  });
  it("#/memory/shared is the shared folders, with or without a note", () => {
    expect(parseHash("#/memory/shared")).toEqual({ page: "memory", scope: "shared" });
    expect(parseHash("#/memory/shared/n1")).toEqual({ page: "memory", scope: "shared", id: "n1" });
  });
  it("#/memory/agent/<agent id> is one agent's folder, with or without a note", () => {
    expect(parseHash("#/memory/agent/a1")).toEqual({ page: "memory", scope: "a1" });
    expect(parseHash("#/memory/agent/a1/n1")).toEqual({ page: "memory", scope: "a1", id: "n1" });
  });
  it("#/memory/agent without an agent's id is every note", () => {
    expect(parseHash("#/memory/agent")).toEqual({ page: "memory" });
    expect(parseHash("#/memory/agent/")).toEqual({ page: "memory" });
  });
  it("decodes percent-encoded ids", () => {
    expect(parseHash("#/memory/n%201")).toEqual({ page: "memory", id: "n 1" });
    expect(parseHash("#/memory/shared/n%2F1")).toEqual({ page: "memory", scope: "shared", id: "n/1" });
    expect(parseHash("#/memory/agent/a%2F1/n%201")).toEqual({ page: "memory", scope: "a/1", id: "n 1" });
  });
  it("writes each shape as its hash", () => {
    expect(href({ page: "memory" })).toBe("#/memory");
    expect(href({ page: "memory", id: "n1" })).toBe("#/memory/n1");
    expect(href({ page: "memory", scope: "shared" })).toBe("#/memory/shared");
    expect(href({ page: "memory", scope: "shared", id: "n1" })).toBe("#/memory/shared/n1");
    expect(href({ page: "memory", scope: "a1" })).toBe("#/memory/agent/a1");
    expect(href({ page: "memory", scope: "a1", id: "n1" })).toBe("#/memory/agent/a1/n1");
  });
  it("round-trips every shape through href, also ids that need encoding", () => {
    const routes: Route[] = [
      { page: "memory" },
      { page: "memory", id: "0192-abc" },
      { page: "memory", scope: "shared" },
      { page: "memory", scope: "shared", id: "0192-abc" },
      { page: "memory", scope: "0192-agent" },
      { page: "memory", scope: "0192-agent", id: "0192-abc" },
      { page: "memory", id: "n 1/x%y" },
      { page: "memory", scope: "shared", id: "n/1 é" },
      { page: "memory", scope: "a/1 #x", id: "n?1&2" },
    ];
    for (const r of routes) expect(parseHash(href(r)), JSON.stringify(r)).toEqual(r);
  });
  it("leaves #/doc/<id> as it was: a doc page by id", () => {
    expect(parseHash("#/doc/abc")).toEqual({ page: "doc", id: "abc" });
    expect(parseHash(href({ page: "doc", id: "a b" }))).toEqual({ page: "doc", id: "a b" });
    expect(parseHash("#/doc")).toEqual({ page: "projects" });
  });
});

describe("Memory graph (GA-69)", () => {
  it("#/memory/graph, #/memory/shared/graph and #/memory/agent/<id>/graph are the graph of those notes", () => {
    expect(parseHash("#/memory/graph")).toEqual({ page: "memory", view: "graph" });
    expect(parseHash("#/memory/shared/graph")).toEqual({ page: "memory", scope: "shared", view: "graph" });
    expect(parseHash("#/memory/agent/a1/graph")).toEqual({ page: "memory", scope: "a1", view: "graph" });
  });
  it("writes the graph's hash for each scope, without the note open last", () => {
    expect(href({ page: "memory", view: "graph" })).toBe("#/memory/graph");
    expect(href({ page: "memory", scope: "shared", view: "graph" })).toBe("#/memory/shared/graph");
    expect(href({ page: "memory", scope: "a1", view: "graph" })).toBe("#/memory/agent/a1/graph");
    expect(href({ page: "memory", scope: "a1", id: "n1", view: "graph" })).toBe("#/memory/agent/a1/graph");
  });
  it("round-trips the graph routes, and leaves a note's route a note's", () => {
    const routes: Route[] = [
      { page: "memory", view: "graph" },
      { page: "memory", scope: "shared", view: "graph" },
      { page: "memory", scope: "0192-agent", view: "graph" },
      { page: "memory", scope: "a/1 #x", view: "graph" },
      { page: "memory", id: "0192-graph" },
      { page: "memory", scope: "shared", id: "graphs" },
    ];
    for (const r of routes) expect(parseHash(href(r)), JSON.stringify(r)).toEqual(r);
    expect(parseHash("#/memory/agent/graph")).toEqual({ page: "memory", scope: "graph" });
  });
});

describe("a card's changes (GA-112)", () => {
  it("opens the Changes tab at #/task/<id>/changes and one run's changes at …/changes/run/<run id>", () => {
    expect(parseHash("#/task/0192-abc/changes")).toEqual({ page: "task", id: "0192-abc", view: "changes" });
    expect(parseHash("#/task/0192-abc/changes/run/01HZRUN1")).toEqual({ page: "task", id: "0192-abc", view: "changes", run: "01HZRUN1" });
    expect(href({ page: "task", id: "0192-abc", view: "changes" })).toBe("#/task/0192-abc/changes");
    expect(href({ page: "task", id: "0192-abc", view: "changes", run: "01HZRUN1" })).toBe("#/task/0192-abc/changes/run/01HZRUN1");
  });
  it("keeps the card's own route, and ignores what it doesn't know after changes", () => {
    expect(parseHash("#/task/0192-abc")).toEqual({ page: "task", id: "0192-abc" });
    expect(parseHash("#/task/0192-abc/changes/run")).toEqual({ page: "task", id: "0192-abc", view: "changes" });
    expect(parseHash("#/task/0192-abc/other")).toEqual({ page: "task", id: "0192-abc" });
    expect(parseHash("#/task")).toEqual({ page: "tasks" });
  });
  it("round-trips, ids with odd characters too", () => {
    const routes: Route[] = [
      { page: "task", id: "0192-abc", view: "changes" },
      { page: "task", id: "a/b #c", view: "changes" },
      { page: "task", id: "0192-abc", view: "changes", run: "r/1 #2" },
    ];
    for (const r of routes) expect(parseHash(href(r)), JSON.stringify(r)).toEqual(r);
  });
});

describe("the Editor's address (GA-113)", () => {
  it("#/editor is the Editor with no folder open", () => {
    expect(parseHash("#/editor")).toEqual({ page: "editor" });
    expect(parseHash("#/editor/")).toEqual({ page: "editor" });
    expect(href({ page: "editor" })).toBe("#/editor");
  });
  it("#/editor/<encoded id> opens that folder, its absolute path decoded", () => {
    expect(parseHash("#/editor/%2Fhome%2Fyou%2FHerd%2Fkade-portal")).toEqual({ page: "editor", id: "/home/you/Herd/kade-portal" });
  });
  it("writes a folder's id as one encoded part, and round-trips it through parseHash", () => {
    expect(href({ page: "editor", id: "/home/you/Herd/kade-portal" })).toBe("#/editor/%2Fhome%2Fyou%2FHerd%2Fkade-portal");
    const routes: Route[] = [
      { page: "editor" },
      { page: "editor", id: "/home/you/Herd/kade-portal" },
      { page: "editor", id: "/home/you/.gizai/worktrees/GA/GA-113" },
      { page: "editor", id: "/home/you/My Projects/a#b?c%d" },
      { page: "editor", id: "C:\\Users\\you\\Herd\\app" },
    ];
    for (const r of routes) expect(parseHash(href(r)), JSON.stringify(r)).toEqual(r);
  });
  it("leaves the other pages with an id as they were", () => {
    expect(parseHash("#/task/a/b")).toEqual({ page: "task", id: "a" });
    expect(parseHash("#/usage/x")).toEqual({ page: "usage" });
  });
});

// HT-80: three tabs. #/project/<id> is the first, the project's Coordinator's conversation (Overview for a project without a
// Coordinator: the page decides, the address is the same); Overview moved to #/project/<id>/overview, Time tracking stays
// #/project/<id>/time (GA-331). Each tab its own address, so Back and Forward go between them.
describe("a project's tabs (GA-331, HT-80)", () => {
  it("#/project/<id> is the first tab (no view), #/project/<id>/overview Overview, #/project/<id>/time Time tracking", () => {
    expect(parseHash("#/project/0192-p1")).toEqual({ page: "project", id: "0192-p1" });
    expect(parseHash("#/project/0192-p1/overview")).toEqual({ page: "project", id: "0192-p1", view: "overview" });
    expect(parseHash("#/project/0192-p1/time")).toEqual({ page: "project", id: "0192-p1", view: "time" });
  });
  it("and back: the first tab has no view in its address, Overview and Time tracking have theirs", () => {
    expect(href({ page: "project", id: "0192-p1" })).toBe("#/project/0192-p1");
    expect(href({ page: "project", id: "0192-p1", view: "overview" })).toBe("#/project/0192-p1/overview");
    expect(href({ page: "project", id: "0192-p1", view: "time" })).toBe("#/project/0192-p1/time");
  });
  it("round-trips all three, an id with odd characters too", () => {
    const routes: Route[] = [{ page: "project", id: "0192-p1" }, { page: "project", id: "0192-p1", view: "overview" },
      { page: "project", id: "0192-p1", view: "time" }, { page: "project", id: "a b/c" }, { page: "project", id: "a b/c", view: "overview" },
      { page: "project", id: "a b/c", view: "time" }];
    for (const r of routes) expect(parseHash(href(r)), JSON.stringify(r)).toEqual(r);
    expect(href({ page: "project", id: "a b/c", view: "overview" })).toBe("#/project/a%20b%2Fc/overview");
  });
  it("opens the first tab for what it doesn't know after the id, and Projects without an id", () => {
    expect(parseHash("#/project/0192-p1/nope")).toEqual({ page: "project", id: "0192-p1" });
    expect(parseHash("#/project/0192-p1/changes")).toEqual({ page: "project", id: "0192-p1" });
    expect(parseHash("#/project/0192-p1/coordinator")).toEqual({ page: "project", id: "0192-p1" });
    expect(parseHash("#/project")).toEqual(parseHash("#/project/"));
    // the other views stay a card's, and Overview a project's only
    expect(href({ page: "project", id: "0192-p1", view: "changes" })).toBe("#/project/0192-p1");
    expect(href({ page: "task", id: "GA-1", view: "overview" })).toBe("#/task/GA-1");
  });
});

// GA-372 QA: a project's tasks have their own address, so the sidebar's Tasks (#/tasks) is always every project's.
describe("a project's tasks (GA-372)", () => {
  it("#/tasks/project/<id> is one project's tasks, on the list and the board, and goes back to its address", () => {
    for (const page of ["tasks", "board"] as const) {
      expect(parseHash(`#/${page}/project/0192-p1`)).toEqual({ page, project: "0192-p1" });
      expect(href({ page, project: "0192-p1" })).toBe(`#/${page}/project/0192-p1`);
      expect(parseHash(href({ page, project: "0192-p1" }))).toEqual({ page, project: "0192-p1" });
    }
  });

  it("#/tasks and #/board are every project's: no project in the route, and none in their address", () => {
    for (const page of ["tasks", "board"] as const) {
      expect(parseHash(`#/${page}`)).toEqual({ page });
      expect(href({ page })).toBe(`#/${page}`);
      // the sidebar's link: Tasks
      expect(parseHash(href({ page })).project).toBeUndefined();
    }
    expect(href({ page: "tasks" })).toBe("#/tasks");
  });

  it("an id with characters an address can't hold is encoded and read back as it was", () => {
    const id = "a b/c#d?e%f";
    expect(href({ page: "tasks", project: id })).toBe(`#/tasks/project/${encodeURIComponent(id)}`);
    expect(parseHash(href({ page: "tasks", project: id }))).toEqual({ page: "tasks", project: id });
    expect(parseHash(href({ page: "board", project: id }))).toEqual({ page: "board", project: id });
  });

  it("an address without a project's id, or with something else after the page, is every project's", () => {
    expect(parseHash("#/tasks/project")).toEqual({ page: "tasks" });
    expect(parseHash("#/tasks/project/")).toEqual({ page: "tasks" });
    expect(parseHash("#/board/p1")).toEqual({ page: "board" });
    expect(parseHash("#/tasks/")).toEqual({ page: "tasks" });
    // an unknown address opens the chat (HT-35), not a project's tasks
    expect(parseHash("#/nope/project/p1")).toEqual({ page: "chat" });
  });

  it("a project only belongs on the tasks pages: elsewhere it is left out of the address", () => {
    expect(href({ page: "projects", project: "p1" })).toBe("#/projects");
    expect(href({ page: "project", id: "p1", project: "p2" })).toBe("#/project/p1");
    expect(href({ page: "task", id: "t1", project: "p1" })).toBe("#/task/t1");
    // a project's own page and its tasks are two addresses
    expect(parseHash("#/project/p1")).toEqual({ page: "project", id: "p1" });
  });
});
