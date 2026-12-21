// Tiny hash router: #/page or #/page/id.
import { startTransition, useEffect, useState } from "react";

export const PAGES_WITH_ID = ["task", "project", "client", "doc", "devdocs", "team", "agent", "chat"] as const;
// chat: the one chat you write in; chat/<id>: an earlier chat, to read. chats: Earlier chats, with a search.
// waiting: Waiting for you, one of the web app's three places on a phone (HT-146); the desktop app shows the chat there,
// where Waiting for you is at its end. HT-152: #/waiting/<item id> is one thing open there (`item`); on the desktop, the chat
// at that item, as #/chat?item=<id>.
// devdocs: a project's page in the sidebar's Docs section, #/devdocs/<project id>; doc is one of a project's documents.
export const PAGES = ["chat", "chats", "waiting", "tasks", "board", "task", "projects", "project", "clients", "client", "doc", "devdocs", "team", "agent", "users", "settings", "usage", "memory", "editor", "terminal"] as const;
export type Page = (typeof PAGES)[number];
// The Editor (GA-113): #/editor is the Editor with no folder open, #/editor/<folder> a folder (an EditorFolder id, its
// path, encoded as one part).
// The Terminal page (GA-135): #/terminal starts a new terminal, #/terminal/<id> is one open terminal.
/** On the Memory page, `view` "graph" is its graph (GA-69).
 *  On a task, `view` "changes" is its Changes tab, and `run` one run's changes there (GA-112); "screenshots" its
 *  Screenshots tab, and `run` one run's set there (GA-185). On a project, `view` "time" is its Time tracking tab (GA-331),
 *  "overview" its Overview (HT-80); without one, the project's first tab (its Coordinator's, or Overview without one).
 *  On a project's Docs page, `docs` is the page's own address after #/devdocs/<project id>/ (src/docs/route.ts).
 *  On the chat, `item` is what the Chief asked that it opens at (HT-7): #/chat?item=<id>, what a notification links to.
 *  HT-152: on Waiting for you, the thing open (#/waiting/<id>).
 *  HT-28: `at`, a message the chat opens at, marked (a search hit): #/chat?at=<message id> in the chat you write in,
 *  #/chat/<chat id>?at=<message id> in an earlier chat. */
export type Route = { page: Page; id?: string; view?: "graph" | "changes" | "screenshots" | "time" | "overview"; run?: string; docs?: string; project?: string;
  item?: string; at?: string };
// One project's tasks (GA-372): #/tasks/project/<project id>, and so on the board; #/tasks and #/board are every
// project's. The project is in the address only, never kept on the device, so Tasks in the sidebar
// always shows every project and Back goes to the project's tasks again.
export const PROJECT_PAGES = ["tasks", "board"] as const;
const scoped = (page: Page) => (PROJECT_PAGES as readonly string[]).includes(page);
// Settings' tabs (GA-42): #/settings/<tab> opens one; #/settings, or a tab it doesn't know, opens General. Hersir Cloud
// (GA-360) is #/settings/cloud. HT-20: no MCP servers tab, so #/settings/mcp opens General, with Claude Desktop.
// HT-32: Agents and runs is split into Coding CLIs, Defaults and Runs; #/settings/agents, its old address, opens Runs.
// HT-113: Team (#/settings/team), after Runs: the team rules every Coordinator and the Chief get.
export const SETTINGS_TABS = ["general", "appearance", "notifications", "clis", "defaults", "runs", "team", "github", "cloud"] as const;
export type SettingsTab = (typeof SETTINGS_TABS)[number];
/** Addresses of Settings' tabs that are gone, and the tab each opens now (HT-32): Agents and runs' opens Runs, where Pause
 *  all agents and the screenshot settings are. */
const OLD_SETTINGS_TABS: ReadonlyMap<string, SettingsTab> = new Map([["agents", "runs"]]);
// Usage's tabs (GA-389): #/usage/<tab>; #/usage, or a tab it doesn't know, opens Subscription.
export const USAGE_TABS = ["subscription", "total", "agents", "projects"] as const;
export type UsageTab = (typeof USAGE_TABS)[number];
// The Settings window (GA-389): Settings, Usage and Users open in one window over the page you were on, which stays behind
// it. Their addresses are the window's; the page under it keeps its own (App.tsx).
export const WINDOW_PAGES = ["settings", "usage", "users"] as const;
export const inWindow = (r: Route) => (WINDOW_PAGES as readonly string[]).includes(r.page);

// The Memory page (GA-68): #/memory is every note, and a note's id after it opens that note: #/memory/<note>. GA-69:
// #/memory/graph is the graph of the notes (a note's id is never "graph"). HT-91: Memory is the Chief's (HT-90), so the
// old addresses of the shared folders and of one agent's folder, #/memory/shared and #/memory/agent/<agent id>, and their
// note and graph forms after them (#/memory/shared/<note>, #/memory/agent/<agent id>/graph, …), open #/memory.
const OLD_MEMORY_SCOPES = ["shared", "agent"];
function memoryRoute(rest: string[]): Route {
  const a = rest[0] === undefined ? undefined : decoded(rest[0]);
  if (!a || OLD_MEMORY_SCOPES.includes(a)) return { page: "memory" };
  return a === "graph" ? { page: "memory", view: "graph" } : { page: "memory", id: a };
}

// HT-7: #/chat?item=<id> is the chat with the Chief at what it asked there. Only the chat's address has a "?" of Hersir's.
// HT-28: ?at=<message id> opens a chat at a message, also an earlier chat's: #/chat/<chat id>?at=<message id>.
const CHAT_QUERY = /^#\/?chat(?:\/([^/?]+))?\/?\?(.*)$/;
const decoded = (s: string) => { try { return decodeURIComponent(s); } catch { return s; } };

export function parseHash(hash: string): Route {
  const asked = CHAT_QUERY.exec(hash);
  if (asked) {
    const param = (name: string) => asked[2].split("&").find((p) => p.startsWith(`${name}=`))?.slice(name.length + 1);
    const id = asked[1] ? decoded(asked[1]) : undefined, item = id ? undefined : param("item"), at = param("at");
    return { page: "chat", ...(id ? { id } : {}), ...(item ? { item: decoded(item) } : {}), ...(at ? { at: decoded(at) } : {}) };
  }
  const parts = hash.replace(/^#\/?/, "").split("/").filter(Boolean);
  const page = parts[0] as Page;
  // HT-35: Hersir opens on the chat. An empty address (how Hersir starts), #/ and an address that isn't a page show the one
  // chat; #/tasks and #/board are the board. HT-13: the Inbox is gone, and #/inbox (an old link, a bookmark) opens the chat,
  // where what waits for you is now.
  if (!PAGES.includes(page)) return { page: "chat" };
  if (page === "settings") {
    const tab = OLD_SETTINGS_TABS.get(parts[1] ?? "") ?? parts[1] ?? "";
    return (SETTINGS_TABS as readonly string[]).includes(tab) ? { page, id: tab } : { page };
  }
  if (page === "usage") return (USAGE_TABS as readonly string[]).includes(parts[1] ?? "") ? { page, id: parts[1] } : { page };
  if (page === "memory") return memoryRoute(parts.slice(1));
  if (page === "waiting") return parts[1] ? { page, item: decoded(parts[1]) } : { page };
  if (scoped(page)) return parts[1] === "project" && parts[2] ? { page, project: decodeURIComponent(parts[2]) } : { page };
  // a card's changes (GA-112): #/task/<id>/changes, and one run's: #/task/<id>/changes/run/<run id>
  if (page === "task" && parts[1] && parts[2] === "changes") {
    const run = parts[3] === "run" && parts[4] ? { run: decodeURIComponent(parts[4]) } : {};
    return { page, id: decodeURIComponent(parts[1]), view: "changes", ...run };
  }
  // a card's screenshots (GA-185): #/task/<id>/screenshots, and one run's set: #/task/<id>/screenshots/<run id>
  if (page === "task" && parts[1] && parts[2] === "screenshots") {
    return { page, id: decodeURIComponent(parts[1]), view: "screenshots", ...(parts[3] ? { run: decodeURIComponent(parts[3]) } : {}) };
  }
  // a project's tabs: #/project/<id>/time is Time tracking (GA-331), #/project/<id>/overview Overview, and #/project/<id> its
  // first tab, the Coordinator's conversation (HT-80; Overview for a project without a Coordinator)
  if (page === "project" && parts[1] && (parts[2] === "time" || parts[2] === "overview")) return { page, id: decodeURIComponent(parts[1]), view: parts[2] };
  if (page === "editor") return parts[1] ? { page, id: decodeURIComponent(parts.slice(1).join("/")) } : { page };
  if (page === "terminal") return parts[1] ? { page, id: decodeURIComponent(parts[1]) } : { page };
  if (page === "devdocs" && parts[1]) {
    // the rest as written: the Docs page reads its own sections, items and filters from it
    const docs = hash.replace(/^#\/?/, "").split("/").slice(2).join("/");
    return { page, id: decodeURIComponent(parts[1]), ...(docs ? { docs } : {}) };
  }
  if ((PAGES_WITH_ID as readonly string[]).includes(page) && parts[1]) return { page, id: decodeURIComponent(parts[1]) };
  const LIST_OF: Record<string, Page> = { task: "tasks", project: "projects", client: "clients", doc: "projects", devdocs: "projects", team: "team", agent: "team", chat: "chat" };
  if ((PAGES_WITH_ID as readonly string[]).includes(page)) return { page: LIST_OF[page] };
  return { page };
}

export function href(r: Route): string {
  if (r.page === "memory") return `#/memory${r.view === "graph" ? "/graph" : r.id ? "/" + encodeURIComponent(r.id) : ""}`;
  if (r.page === "task" && r.id && r.view === "changes") {
    return `#/task/${encodeURIComponent(r.id)}/changes${r.run ? "/run/" + encodeURIComponent(r.run) : ""}`;
  }
  if (r.page === "task" && r.id && r.view === "screenshots") {
    return `#/task/${encodeURIComponent(r.id)}/screenshots${r.run ? "/" + encodeURIComponent(r.run) : ""}`;
  }
  if (scoped(r.page) && r.project) return `#/${r.page}/project/${encodeURIComponent(r.project)}`;
  if (r.page === "project" && r.id && (r.view === "time" || r.view === "overview")) return `#/project/${encodeURIComponent(r.id)}/${r.view}`;
  if (r.page === "devdocs" && r.id && r.docs) return `#/devdocs/${encodeURIComponent(r.id)}/${r.docs}`;
  if (r.page === "chat" && !r.id && r.item) return `#/chat?item=${encodeURIComponent(r.item)}`;
  if (r.page === "waiting") return `#/waiting${r.item ? "/" + encodeURIComponent(r.item) : ""}`;
  if (r.page === "chat" && r.at) return `#/chat${r.id ? "/" + encodeURIComponent(r.id) : ""}?at=${encodeURIComponent(r.at)}`;
  return `#/${r.page}${r.id ? "/" + encodeURIComponent(r.id) : ""}`;
}

export function go(r: Route) {
  window.location.hash = href(r);
}

export function useRoute(): Route {
  const [route, setRoute] = useState(() => parseHash(window.location.hash));
  useEffect(() => {
    // A transition (GA-178): a page whose code hasn't loaded yet suspends, and React keeps the page you came from on screen
    // until it has, instead of an empty page area.
    const on = () => startTransition(() => setRoute(parseHash(window.location.hash)));
    window.addEventListener("hashchange", on);
    return () => window.removeEventListener("hashchange", on);
  }, []);
  return route;
}
