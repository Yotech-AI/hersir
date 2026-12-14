// GA-90 QA: the sidebar's Agents and Memory fold with a caret at the end of their heading. The sidebar is rendered to
// HTML on the server with its data handed in (useData, the team, the live runs and the drawers are replaced). React's
// useState keeps its values in `slots` by call order, so a caret's or a heading's click is tried on the element tree
// (components called as functions) and the next render shows what it did; emptying `slots` is a reload, which reads
// localStorage again (a Map here).
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { LiveRun, Member, MemoryNote, Project } from "../types";

const slots: unknown[] = [];
let slot = 0;
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init?: unknown) => {
    const k = slot++;
    if (!(k in slots)) slots[k] = typeof init === "function" ? (init as () => unknown)() : init;
    return [slots[k], (v: unknown) => { slots[k] = typeof v === "function" ? (v as (x: unknown) => unknown)(slots[k]) : v; }];
  }) as unknown as typeof R.useState;
  const useEffect = (() => {}) as typeof R.useEffect;
  // The Terminal section (GA-136) reads the open terminals from their store: the snapshot, outside React too
  const useSyncExternalStore = ((_subscribe: unknown, snapshot: () => unknown) => snapshot()) as typeof R.useSyncExternalStore;
  // GA-391: your name at the foot (YouMenu) keeps its button and menu in refs and focuses in a layout effect: plain values
  // and nothing, outside React too
  const useRef = ((current: unknown) => ({ current })) as typeof R.useRef;
  const useLayoutEffect = (() => {}) as typeof R.useLayoutEffect;
  const hooks = { useState, useEffect, useSyncExternalStore, useRef, useLayoutEffect };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});

const state = vi.hoisted(() => ({
  data: {} as Record<string, unknown>,
  live: [] as { runId: string; taskId: string; agentId: string }[],
  // HT-52: the chat turns running now (Chat's "working")
  chatLive: [] as unknown[],
  open: vi.fn(),
  go: vi.fn(),
}));
vi.mock("../api", async (orig) => {
  // Each list the sidebar loads names itself, so the replaced useData hands back its fixture at once.
  const as = (key: string) => () => { const p = { key, catch: () => p }; return p; };
  return { ...(await orig<object>()), listProjects: as("projects"), listTasks: as("tasks"), getTeam: as("team"), memoryNotes: as("notes"), listChatThreads: as("threads"), listUsers: as("users"),
    // HT-52: what each project's Coordinator does now (lib/coordinators' useCoordinators)
    coordinators: as("coordinators") };
});
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => { key: string }) => ({ data: state.data[fetch().key] ?? null, error: null, reload: () => {}, setData: () => {} }),
}));
vi.mock("../lib/team", async (orig) => ({ ...(await orig<object>()), useCurrentTeam: () => ["t1", () => {}] }));
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => state.live }));
vi.mock("../lib/drawers", async (orig) => ({ ...(await orig<object>()), useDrawer: () => state.open }));
vi.mock("../router", async (orig) => ({ ...(await orig<object>()), go: state.go }));
vi.mock("./chat/useChat", () => ({ useChatLive: () => state.chatLive }));
vi.mock("./UpdateNotice", () => ({ UpdateNotice: () => null }));

const { Sidebar } = await import("./Sidebar");

const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, String(v)); },
  removeItem: (k: string) => { store.delete(k); },
});

const agent = (actorId: string, name: string, roleKey: string, more: Partial<Member> = {}): Member => ({
  actorId, name, kind: "agent", roleKey, handle: name.toLowerCase().replace(/ /g, "-"), status: "active", isLead: false,
  chatEnabled: false, ...more,
});
const lead = agent("lead", "Team Lead", "lead", { isLead: true, chatEnabled: true });
const backend = agent("be", "Backend Agent", "backend");
const frontend = agent("fe", "Frontend Agent", "frontend", { status: "paused" });
const qa = agent("qa", "QA Agent", "qa");
const you: Member = { ...agent("u1", "Jeffrey", "owner"), kind: "user" };
const project = (id: string, name: string, color: string): Project =>
  ({ id, name, color, status: "active", number: "1", key: id.toUpperCase(), defaultBranch: "main", openTasks: 0, doneTasks: 0, updatedAt: 1, aiCostUsdMicros: 0, aiUnknownCostRuns: 0, worktreeCopy: [], worktreeInstall: false,
    screenshots: { on: true, sizes: [{ name: "Desktop", width: 1280, height: 800 }, { name: "Mobile", width: 390, height: 844 }], bothThemes: false,
    fullPage: false }, previewCommand: null, previewStartSecs: 120 });
const note = (id: string, path: string, scope: "shared" | "agent", ownerId?: string): MemoryNote =>
  ({ id, path, scope, ownerId, bodyMd: "", currentVersion: 1, updatedAt: 1, chars: 0 });
const run = (agentId: string, n: number): LiveRun => ({ runId: `r-${agentId}-${n}`, taskId: `t-${n}`, agentId });
let cards = 0;
/** HT-52: a card assigned to `assigneeId`, in progress, without a hold unless `more` gives one. */
const card = (assigneeId: string | null, more: Record<string, unknown> = {}) => {
  const n = ++cards;
  return { id: `c${n}`, identifier: `HT-${n}`, title: `Card ${n}`, stateCategory: "in_progress", assigneeId, hold: null, withLead: false, ...more };
};

function team(members: Member[]) {
  state.data = {
    projects: [project("kade", "Kade portal", "var(--c-yellow)")],
    tasks: [],
    threads: [],
    coordinators: [],
    team: { id: "t1", name: "Software", members, states: [], labels: [] },
    notes: [
      note("n1", "shared/client.md", "shared"), note("n2", "agents/backend-agent/notes.md", "agent", "be"),
      note("n3", "agents/backend-agent/more.md", "agent", "be"), note("n4", "agents/qa-agent/notes.md", "agent", "qa"),
    ],
  };
}

const props = { route: { page: "tasks" } as const, youId: "u1" };
/** A render of the sidebar as it is now (its state kept). */
const html = () => { slot = 0; return renderToStaticMarkup(<Sidebar {...props} />); };
/** A reload: the state starts again from localStorage. */
const reload = () => { slots.length = 0; return html(); };

type Props = Record<string, unknown> & { children?: ReactNode };
/** The elements of the sidebar's tree (components called as functions, lucide's icons left as they are). */
function tree(): ReactElement<Props>[] {
  slot = 0;
  const all: ReactElement<Props>[] = [];
  const walk = (n: ReactNode): void => {
    if (!n || typeof n !== "object") return;
    if (Array.isArray(n)) { n.forEach(walk); return; }
    const el = n as ReactElement<Props>;
    if (typeof el.type === "function") { walk((el.type as (p: unknown) => ReactNode)(el.props)); return; }
    all.push(el);
    walk(el.props?.children);
  };
  walk(Sidebar(props));
  return all;
}
type Section = "editor" | "agents" | "docs" | "memory";
const caret = (section: Section) => {
  const found = tree().filter((el) => el.type === "button" && el.props["aria-controls"] === `side-${section}`);
  expect(found).toHaveLength(1);
  return found[0]!.props as { onClick: () => void };
};
const heading = (section: Section) => {
  const name = section === "agents" ? "Agents" : section === "editor" ? "Editor" : section === "docs" ? "Docs" : "Memory";
  const found = tree().filter((el) => el.type === "span" && el.props.className === "fold" && [el.props.children].flat().includes(name));
  expect(found).toHaveLength(1);
  return found[0]!.props as { onClick: () => void };
};

/** A section of the rendered sidebar, from its heading to the next section. */
function section(page: string, name: string): string {
  const labelled = name === "Memory" || name === "Editor" || name === "Docs";
  const start = page.indexOf(`<div class="nav-section"${labelled ? ` aria-label="${name}"` : ""}><div class="nav-label">${name === "Agents" || labelled ? '<span class="fold">' : ""}${name}`);
  expect(start, `the ${name} section`).toBeGreaterThan(-1);
  // the next section, or the foot (GA-391: no Company section there any more, so the last section ends where the foot begins)
  const ends = [page.indexOf('<div class="nav-section"', start + 1), page.indexOf('<div class="side-foot"', start + 1)].filter((i) => i > -1);
  return page.slice(start, ends.length ? Math.min(...ends) : undefined);
}
/** The heading row of a section. */
const head = (page: string, name: string) => { const s = section(page, name); return s.slice(0, s.indexOf("</div>") + 6); };
const KEY = "gizai.sidebar.folded";

beforeEach(() => {
  slots.length = 0; store.clear(); state.live = []; state.chatLive = []; state.open.mockReset(); state.go.mockReset();
  team([you, lead, backend, frontend, qa]);
});

describe("the carets on Agents and Memory (GA-90)", () => {
  it("are at the right end of both headings, chevron down while open, saying they fold the section", () => {
    const page = html();
    expect(head(page, "Agents")).toMatch(/^<div class="nav-section"><div class="nav-label"><span class="fold">Agents<\/span><button aria-expanded="true" aria-controls="side-agents" aria-label="Fold Agents" title="Fold Agents"><svg[^>]*class="lucide lucide-chevron-down icon sm"[^>]*>.*<\/svg><\/button><\/div>$/);
    expect(head(page, "Memory")).toMatch(/<span class="fold">Memory<\/span><button aria-expanded="true" aria-controls="side-memory" aria-label="Fold Memory" title="Fold Memory"><svg[^>]*class="lucide lucide-chevron-down icon sm"[^>]*>.*<\/svg><\/button><\/div>$/);
  });
  it("point at the section's list, which is there open or folded", () => {
    expect(html()).toContain('<div class="nav-list" id="side-agents">');
    expect(html()).toContain('<div class="nav-list" id="side-memory">');
    store.set(KEY, "agents,memory");
    const page = reload();
    expect(page).toContain('<div class="nav-list" id="side-agents" hidden=""></div>');
    expect(page).toContain('<div class="nav-list" id="side-memory" hidden=""></div>');
  });
  it("are only on Terminal (GA-136), Editor (GA-113), Agents, Docs and Memory: Work and Projects have none, and Company is gone (GA-391)", () => {
    const page = html();
    // GA-291: Close sidebar has aria-expanded too (it controls the whole sidebar, #sidebar); since HT-41 the foot has no
    // button with your name (it opened a menu) any more; the carets are the rest
    expect(page.match(/aria-expanded=/g)).toHaveLength(6);
    expect(page.match(/aria-expanded="true" aria-controls="sidebar"/g)).toHaveLength(1);
    expect(page).not.toContain("aria-haspopup");
    expect(page.match(/aria-expanded="(true|false)" aria-controls="side-/g)).toHaveLength(5);
    expect(page.match(/lucide-chevron-(down|up)/g)).toHaveLength(5);
    expect([...page.matchAll(/aria-controls="side-(\w+)"/g)].map((m) => m[1])).toEqual(["terminal", "editor", "agents", "docs", "memory"]);
    expect(head(page, "Work")).toBe('<div class="nav-section"><div class="nav-label">Work</div>');
    expect(page).not.toContain("Company");
  });
  it("are buttons, so Tab reaches them and Enter or Space clicks them", () => {
    const page = html();
    expect(page).not.toMatch(/tabindex="-1"/);
    expect(tree().filter((el) => el.type === "button" && String(el.props["aria-controls"] ?? "").startsWith("side-")).map((el) => typeof el.props.onClick)).toEqual(["function", "function", "function", "function", "function"]);
  });
});

describe("folding and opening (GA-90)", () => {
  it("a click on Agents' caret leaves only its heading, with a chevron up that says Show Agents", () => {
    state.live = [run("be", 1)];
    caret("agents").onClick();
    const agents = section(html(), "Agents");
    expect(agents).toMatch(/<button aria-expanded="false" aria-controls="side-agents" aria-label="Show Agents" title="Show Agents"><svg[^>]*class="lucide lucide-chevron-up icon sm"/);
    expect(agents).toContain('<div class="nav-list" id="side-agents" hidden=""></div>');
    expect(agents).not.toContain("nav-item");
    expect(agents).not.toContain("Backend Agent");
  });
  // HT-52: Agents lists only who works or waits for you, so a run gives it a row to show again
  it("another click on it shows its rows again", () => {
    state.live = [run("be", 1)];
    const before = section(html(), "Agents");
    expect(before).toContain("Backend Agent");
    caret("agents").onClick();
    caret("agents").onClick();
    expect(section(html(), "Agents")).toBe(before);
  });
  it("does the same for Memory: Fold Memory, then Show Memory, then every entry again", () => {
    const before = section(html(), "Memory");
    caret("memory").onClick();
    const memory = section(html(), "Memory");
    expect(memory).toMatch(/aria-expanded="false" aria-controls="side-memory" aria-label="Show Memory" title="Show Memory"><svg[^>]*class="lucide lucide-chevron-up icon sm"/);
    expect(memory).toContain('<div class="nav-list" id="side-memory" hidden=""></div>');
    expect(memory).not.toContain("nav-item");
    caret("memory").onClick();
    expect(section(html(), "Memory")).toBe(before);
  });
  it("a click on the heading's text does what the caret does", () => {
    const before = html();
    heading("agents").onClick();
    expect(head(html(), "Agents")).toContain('aria-label="Show Agents"');
    heading("memory").onClick();
    expect(head(html(), "Memory")).toContain('aria-label="Show Memory"');
    expect(store.get(KEY)).toBe("agents,memory");
    heading("agents").onClick();
    heading("memory").onClick();
    expect(html()).toBe(before);
  });
  it("folding one leaves the other as it was", () => {
    const open = html();
    caret("memory").onClick();
    const page = html();
    expect(section(page, "Agents")).toBe(section(open, "Agents"));
    caret("agents").onClick();
    caret("memory").onClick();
    const now = html();
    expect(section(now, "Memory")).toBe(section(open, "Memory"));
    expect(head(now, "Agents")).toContain('aria-expanded="false"');
  });
  it("Projects keeps its +, which opens New project, and Agents has no Add agent any more", () => {
    const page = html();
    expect(page).not.toContain("Add agent");
    expect(head(page, "Agents")).not.toContain("lucide-plus");
    expect(head(page, "Projects")).toMatch(/<div class="nav-label">Projects<button aria-label="New project" title="New project"><svg[^>]*class="lucide lucide-plus icon sm"/);
    const plus = tree().find((el) => el.type === "button" && el.props["aria-label"] === "New project")!;
    (plus.props.onClick as () => void)();
    expect(state.open).toHaveBeenCalledWith({ kind: "project" });
  });
});

describe("kept on this computer (GA-90)", () => {
  it("both start open on a computer that never folded them", () => {
    const page = reload();
    expect(head(page, "Agents")).toContain('aria-expanded="true"');
    expect(head(page, "Memory")).toContain('aria-expanded="true"');
    expect(store.has(KEY)).toBe(false);
  });
  it("keeps a fold in gizai.sidebar.folded, and a reload shows it folded", () => {
    caret("agents").onClick();
    expect(store.get(KEY)).toBe("agents");
    const page = reload();
    expect(head(page, "Agents")).toContain('aria-label="Show Agents"');
    expect(head(page, "Memory")).toContain('aria-label="Fold Memory"');
    caret("memory").onClick();
    expect(store.get(KEY)).toBe("agents,memory");
    const both = reload();
    expect(head(both, "Agents")).toContain('aria-expanded="false"');
    expect(head(both, "Memory")).toContain('aria-expanded="false"');
  });
  it("keeps an opened section open after a reload", () => {
    state.live = [run("be", 1)];
    store.set(KEY, "agents,memory");
    reload();
    caret("agents").onClick();
    expect(store.get(KEY)).toBe("memory");
    const page = reload();
    expect(head(page, "Agents")).toContain('aria-expanded="true"');
    expect(section(page, "Agents")).toContain("Backend Agent");
    expect(head(page, "Memory")).toContain('aria-expanded="false"');
  });
  it("opens both, and still folds, when localStorage can't be used (private mode)", () => {
    vi.stubGlobal("localStorage", { getItem: () => { throw new Error("denied"); }, setItem: () => { throw new Error("denied"); } });
    try {
      const page = reload();
      expect(head(page, "Agents")).toContain('aria-expanded="true"');
      expect(() => caret("agents").onClick()).not.toThrow();
      expect(head(html(), "Agents")).toContain('aria-expanded="false"');
    } finally {
      vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); }, removeItem: (k: string) => { store.delete(k); } });
    }
  });
});

// HT-41 (Figma frame 20): "3 working" in accent (side-working, no pulse) beside Agents, folded or not; an agent's row says
// "working", or "2 working" with two runs.
describe("the working tag on Agents (GA-90, HT-41)", () => {
  const tag = (n: number) => `<span class="side-working">${n} working</span>`;
  it("shows the total of live runs while folded", () => {
    state.live = [run("be", 1), run("be", 2), run("qa", 3)];
    caret("agents").onClick();
    expect(head(html(), "Agents")).toContain(`<span class="fold">Agents${tag(3)}</span><button aria-expanded="false"`);
    expect(head(html(), "Agents")).not.toContain("live-tag");
  });
  it("shows it on the heading while open too, and each agent shows its own", () => {
    state.live = [run("be", 1), run("be", 2), run("qa", 3)];
    const agents = section(html(), "Agents");
    expect(head(html(), "Agents")).toContain(`<span class="fold">Agents${tag(3)}</span><button aria-expanded="true"`);
    expect(agents).toMatch(new RegExp(`Backend Agent</span><span class="meta">${tag(2)}</span>`));
    expect(agents).toMatch(new RegExp(`QA Agent</span><span class="meta"><span class="side-working">working</span></span>`));
    expect(agents).not.toContain("pulse");
  });
  it("shows no tag when folded with nothing running", () => {
    caret("agents").onClick();
    const agents = section(html(), "Agents");
    expect(agents).toContain('aria-label="Show Agents"');
    expect(agents).not.toContain("live-tag");
    expect(agents).not.toContain("side-working");
    expect(agents).not.toContain("pulse");
  });
  it("counts only the agents the sidebar lists, like their tags, and never shows on Memory", () => {
    state.live = [run("be", 1), run("other-team", 2)];
    caret("agents").onClick();
    caret("memory").onClick();
    const page = html();
    expect(head(page, "Agents")).toContain(tag(1));
    expect(head(page, "Memory")).not.toContain("side-working");
  });
});

describe("nothing else changes (GA-90)", () => {
  // HT-52: only who works now or waits for you, each with its link, icon and tag; no row says paused any more
  it("Agents lists who works or waits for you with their links, icons and tags, and no row says paused (HT-52)", () => {
    state.live = [run("be", 1)];
    state.data.tasks = [card("fe", { hold: "Which colour?" })];
    const agents = section(html(), "Agents");
    expect(agents).toMatch(/<a class="nav-item" href="#\/agent\/be"><svg[^>]*class="lucide lucide-server icon"[^>]*>.*?<\/svg><span>Backend Agent<\/span><span class="meta"><span class="side-working">working<\/span><\/span><\/a>/);
    expect(agents).toMatch(/<a class="nav-item" href="#\/agent\/fe"><svg[^>]*>.*?<\/svg><span>Frontend Agent<\/span><span class="meta"><span class="side-waits">waits for you<\/span><\/span><\/a>/);
    expect(agents).not.toContain("Team Lead");
    expect(agents).not.toContain("QA Agent");
    expect(agents).not.toContain("paused");
    expect(agents).not.toContain("Jeffrey");
  });
  it("marks the agent page you are on", () => {
    slot = 0;
    const page = renderToStaticMarkup(<Sidebar {...props} route={{ page: "agent", id: "qa" }} />);
    expect(section(page, "Agents")).toContain('<a class="nav-item on" href="#/agent/qa">');
  });
  it("says No agents yet, with a link to Team, when the team has none", () => {
    team([you]);
    const agents = section(html(), "Agents");
    expect(agents).toContain('<a class="nav-item" href="#/team"><span class="faint">No agents yet</span></a>');
  });
  it("Memory has the Team Lead with every note first, then each agent's own count", () => {
    const memory = section(html(), "Memory");
    expect(memory).toMatch(/<a class="nav-item" href="#\/memory" title="Team Lead: every note \(its own, the shared folders and each agent&#x27;s\)">.*?<span>Team Lead<\/span><span class="meta"><span class="count" title="Notes">4<\/span><\/span><\/a>/);
    expect(memory).toMatch(/href="#\/memory\/agent\/be" title="Backend Agent: its own folder">.*?<span class="count" title="Notes">2<\/span>/);
    expect(memory).toMatch(/href="#\/memory\/agent\/qa" title="QA Agent: its own folder">.*?<span class="count" title="Notes">1<\/span>/);
    expect(memory).toMatch(/href="#\/memory\/agent\/fe" title="Frontend Agent: its own folder">.*?<span class="count" title="Notes">0<\/span>/);
    expect(memory).not.toContain("Set up the Chief");
  });
  it("Memory without a Chief has Shared notes and Set up the Chief, which opens the agent form on Team", () => {
    team([you, backend, qa]);
    const memory = section(html(), "Memory");
    expect(memory).toMatch(/<a class="nav-item" href="#\/memory\/shared" title="The shared folders">.*?<span>Shared notes<\/span><span class="meta"><span class="count" title="Notes">1<\/span><\/span><\/a>/);
    expect(memory).toMatch(/<button class="nav-item"><svg[^>]*class="lucide lucide-crown icon"[^>]*>.*?<\/svg><span>Set up the Chief<\/span><\/button>/);
    const setUp = tree().find((el) => el.type === "button" && [el.props.children].flat().some((c) => (c as ReactElement<Props>)?.props?.children === "Set up the Chief"))!;
    (setUp.props.onClick as () => void)();
    expect(state.go).toHaveBeenCalledWith({ page: "team" });
    expect(state.open).toHaveBeenCalledWith({ kind: "agent", teamId: "t1", preset: { name: "Chief", role: "lead", chat: true } });
  });
  it("keeps Memory's section label, folded or open", () => {
    expect(html()).toContain('<div class="nav-section" aria-label="Memory">');
    caret("memory").onClick();
    expect(html()).toContain('<div class="nav-section" aria-label="Memory">');
  });
  it("keeps Projects and Work as they were; the foot has Usage, Users and Settings instead of Company (GA-391, HT-41)", () => {
    const page = html();
    expect(section(page, "Projects")).toMatch(/<a class="nav-item" href="#\/project\/kade"><span class="dot" style="background:var\(--c-yellow\)"><\/span><span>Kade portal<\/span><\/a>/);
    expect(section(page, "Work")).toContain('href="#/tasks"');
    expect(page).toMatch(/<div class="side-foot"><div class="side-foot-rows"><a class="nav-item" href="#\/usage">/);
    expect(page).not.toContain(">Company<");
  });
});

// GA-96: an agent that shares another agent's memory folder shows the group's folder and its count, titled so.
describe("Memory entries for agents that share one folder (GA-96)", () => {
  const be2 = agent("be2", "Backend Agent 2", "backend", { sharesMemoryWith: "be" });
  const shop = agent("shop", "Shop Agent", "backend", { sharesMemoryWith: "other" });
  beforeEach(() => {
    team([you, lead, backend, be2, qa, shop]);
    state.data.notes = [
      note("n1", "Standards/Rust style", "shared"), note("n2", "Agents/Backend Agent/Notes", "agent", "be"),
      note("n3", "Agents/Backend Agent/Gotchas", "agent", "be"), note("n4", "Agents/QA Agent/Notes", "agent", "qa"),
      note("n5", "Agents/Other Team Agent/Notes", "agent", "other"),
    ];
  });

  it("gives every member of a group the group's folder and its count, titled Shares <owner>'s folder", () => {
    const memory = section(html(), "Memory");
    expect(memory).toMatch(/href="#\/memory\/agent\/be2" title="Shares Backend Agent&#x27;s folder">.*?<span>Backend Agent 2<\/span><span class="meta"><span class="count" title="Notes">2<\/span>/);
    expect(memory).toMatch(/href="#\/memory\/agent\/be" title="Backend Agent: its own folder, shared with Backend Agent 2">.*?<span class="count" title="Notes">2<\/span>/);
    // an owner on another team: its folder's name from the notes
    expect(memory).toMatch(/href="#\/memory\/agent\/shop" title="Shares Other Team Agent&#x27;s folder">.*?<span class="count" title="Notes">1<\/span>/);
  });

  it("leaves an agent that shares with nobody as it was", () => {
    const memory = section(html(), "Memory");
    expect(memory).toMatch(/href="#\/memory\/agent\/qa" title="QA Agent: its own folder">.*?<span class="count" title="Notes">1<\/span>/);
    expect(memory).toMatch(/<span>Team Lead<\/span><span class="meta"><span class="count" title="Notes">5<\/span>/);
  });
});

// GA-113 QA: the Editor section, above Agents. It folds like Agents and Memory (the caret, the heading's text), its fold is
// kept in gizai.sidebar.folded with theirs, and it lists the folders you opened (gizai.editor.opened, in its saved order: GA-157).
describe("the Editor section (GA-113)", () => {
  const OPENED = "gizai.editor.opened";
  it("sits between Projects and Agents, open at first, with + to open a folder before its caret", () => {
    const page = reload();
    expect(page.indexOf('aria-label="Editor"')).toBeGreaterThan(page.indexOf(">Projects<"));
    expect(page.indexOf('aria-label="Editor"')).toBeLessThan(page.indexOf('<span class="fold">Agents'));
    expect(head(page, "Editor")).toMatch(/^<div class="nav-section" aria-label="Editor"><div class="nav-label"><span class="fold">Editor<\/span><button aria-label="Open a folder" title="Open a folder"><svg[^>]*lucide-plus[^>]*>.*?<\/svg><\/button><button aria-expanded="true" aria-controls="side-editor" aria-label="Fold Editor" title="Fold Editor"><svg[^>]*class="lucide lucide-chevron-down icon sm"/);
  });
  it("says Open a folder while no folder was opened yet", () => {
    expect(section(html(), "Editor")).toMatch(/<button class="nav-item"><svg[^>]*lucide-folder-code[^>]*>.*?<\/svg><span>Open a folder<\/span><\/button>/);
  });
  it("lists the folders you opened, in their saved order, each linking to its Editor page", () => {
    store.set(OPENED, JSON.stringify(["/home/you/Herd/kade-portal", "/home/you/Herd/invoice-api"]));
    const editor = section(reload(), "Editor");
    expect([...editor.matchAll(/<a class="nav-item" href="([^"]+)"[^>]*>.*?<span>([^<]+)<\/span>/g)].map((m) => [m[1], m[2]])).toEqual([
      ["#/editor/%2Fhome%2Fyou%2FHerd%2Fkade-portal", "kade-portal"],
      ["#/editor/%2Fhome%2Fyou%2FHerd%2Finvoice-api", "invoice-api"],
    ]);
    expect(editor).not.toContain("<span>Open a folder</span>");
  });
  it("marks the folder whose Editor page is open", () => {
    store.set(OPENED, JSON.stringify(["/home/you/Herd/kade-portal"]));
    slots.length = 0; slot = 0;
    const page = renderToStaticMarkup(<Sidebar {...props} route={{ page: "editor", id: "/home/you/Herd/kade-portal" }} />);
    expect(section(page, "Editor")).toContain('<a class="nav-item on" href="#/editor/%2Fhome%2Fyou%2FHerd%2Fkade-portal"');
  });
  // GA-157 QA: a click on a row opens its Editor page, which remembers the folder (rememberFolder): every row stays put
  it("keeps every row in its place when a folder in it opens, and marks only that one", async () => {
    const { rememberFolder } = await import("../lib/editor");
    const ids = ["kade-portal", "invoice-api", "blog", "shop"].map((n) => `/home/you/Herd/${n}`);
    store.set(OPENED, JSON.stringify(ids));
    const rows = (page: string) => [...section(page, "Editor").matchAll(/<a class="nav-item( on)?" href="([^"]+)"/g)].map((m) => [decodeURIComponent(m[2]!.replace("#/editor/", "")), !!m[1]]);
    for (const id of [ids[2]!, ids[0]!, ids[3]!, ids[1]!]) {
      rememberFolder(id);
      slots.length = 0; slot = 0;
      const page = renderToStaticMarkup(<Sidebar {...props} route={{ page: "editor", id }} />);
      expect(rows(page)).toEqual(ids.map((x) => [x, x === id]));
    }
  });
  it("shows a folder opened for the first time at the bottom", async () => {
    const { rememberFolder } = await import("../lib/editor");
    store.set(OPENED, JSON.stringify(["/home/you/Herd/kade-portal", "/home/you/Herd/invoice-api"]));
    rememberFolder("/home/you/Herd/blog");
    const names = [...section(reload(), "Editor").matchAll(/<a class="nav-item" href="[^"]+"[^>]*>.*?<span>([^<]+)<\/span>/g)].map((m) => m[1]);
    expect(names).toEqual(["kade-portal", "invoice-api", "blog"]);
  });
  it("folds with its caret, leaving only the heading, and shows its list again", () => {
    store.set(OPENED, JSON.stringify(["/home/you/Herd/kade-portal"]));
    const before = section(reload(), "Editor");
    caret("editor").onClick();
    const folded = section(html(), "Editor");
    expect(folded).toMatch(/aria-expanded="false" aria-controls="side-editor" aria-label="Show Editor" title="Show Editor"><svg[^>]*class="lucide lucide-chevron-up icon sm"/);
    expect(folded).toContain('<div class="nav-list" id="side-editor" hidden=""></div>');
    expect(folded).not.toContain("kade-portal");
    caret("editor").onClick();
    expect(section(html(), "Editor")).toBe(before);
  });
  it("folds with a click on its heading's text too, and leaves Agents and Memory as they were", () => {
    const open = html();
    heading("editor").onClick();
    const page = html();
    expect(head(page, "Editor")).toContain('aria-label="Show Editor"');
    expect(section(page, "Agents")).toBe(section(open, "Agents"));
    expect(section(page, "Memory")).toBe(section(open, "Memory"));
  });
  it("is remembered: kept in gizai.sidebar.folded, and a reload shows it folded", () => {
    caret("editor").onClick();
    expect(store.get(KEY)).toBe("editor");
    const page = reload();
    expect(head(page, "Editor")).toContain('aria-expanded="false"');
    expect(head(page, "Agents")).toContain('aria-expanded="true"');
    caret("agents").onClick();
    expect(store.get(KEY)).toBe("editor,agents");
    caret("editor").onClick();
    expect(store.get(KEY)).toBe("agents");
    const again = reload();
    expect(head(again, "Editor")).toContain('aria-expanded="true"');
    expect(head(again, "Agents")).toContain('aria-expanded="false"');
  });
});

describe("the Docs section", () => {
  /** Kade portal and Shop, with Docs on for the ones named. */
  const withDocs = (...on: string[]) => {
    state.data.projects = [project("kade", "Kade portal", "var(--c-yellow)"), project("shop", "Shop", "var(--c-blue)")]
      .map((p) => ({ ...p, devDocs: on.includes(p.id) }));
  };
  it("sits right below Agents, before Memory, and folds with its caret like them", () => {
    withDocs("kade");
    const page = reload();
    expect(page.indexOf('aria-label="Docs"')).toBeGreaterThan(page.indexOf('<span class="fold">Agents'));
    expect(page.indexOf('aria-label="Docs"')).toBeLessThan(page.indexOf('aria-label="Memory"'));
    expect(head(page, "Docs")).toMatch(/<span class="fold">Docs<\/span><button aria-expanded="true" aria-controls="side-docs" aria-label="Fold Docs" title="Fold Docs">/);
    caret("docs").onClick();
    const folded = section(html(), "Docs");
    expect(folded).toContain('<div class="nav-list" id="side-docs" hidden=""></div>');
    expect(folded).not.toContain("Kade portal");
  });
  it("lists only the projects with Docs on, each linking to its Docs page", () => {
    withDocs("kade");
    const docs = section(html(), "Docs");
    expect(docs).toMatch(/<a class="nav-item" href="#\/devdocs\/kade"><span class="dot" style="background:var\(--c-yellow\)"><\/span><span>Kade portal<\/span><\/a>/);
    expect(docs).not.toContain("Shop");
  });
  it("marks the project whose Docs page is open", () => {
    withDocs("kade", "shop");
    slot = 0;
    const docs = section(renderToStaticMarkup(<Sidebar {...props} route={{ page: "devdocs", id: "shop" }} />), "Docs");
    expect(docs).toContain('<a class="nav-item on" href="#/devdocs/shop">');
    expect(docs).toContain('<a class="nav-item" href="#/devdocs/kade">');
  });
  it("says No project has Docs on, with a link to Projects, while none has it on", () => {
    withDocs();
    expect(section(html(), "Docs")).toContain('<a class="nav-item" href="#/projects"><span class="faint">No project has Docs on</span></a>');
  });
});

// GA-372 QA: the sidebar's Tasks always goes to #/tasks, every project's: on a project's tasks (#/tasks/project/<id>, its
// or its board) too, and with an old project filter still stored. It is marked there, as on every tasks page.
describe("Tasks in the sidebar on a project's tasks (GA-372)", () => {
  const tasksLink = (route: Record<string, string>) => {
    slot = 0;
    const page = renderToStaticMarkup(<Sidebar {...props} route={route as never} />);
    // each link of Work on its own, then the one named Tasks
    return (section(page, "Work").match(/<a [^>]*>[\s\S]*?<\/a>/g) ?? []).filter((l) => l.includes("<span>Tasks</span>"))
      .map((l) => ({ on: /class="nav-item on"/.test(l), current: l.includes('aria-current="page"'), href: /href="([^"]*)"/.exec(l)![1] }));
  };
  beforeEach(() => team([you, lead, backend]));
  it("is #/tasks on a project's tasks and on its board, and marked as the page you are on", () => {
    expect(tasksLink({ page: "tasks", project: "kade" })).toEqual([{ on: true, current: true, href: "#/tasks" }]);
    expect(tasksLink({ page: "board", project: "kade" })).toEqual([{ on: true, current: true, href: "#/tasks" }]);
    expect(tasksLink({ page: "tasks" })).toEqual([{ on: true, current: true, href: "#/tasks" }]);
  });
  it("is #/tasks from a project's page, not marked there", () => {
    expect(tasksLink({ page: "project", id: "kade" })).toEqual([{ on: false, current: false, href: "#/tasks" }]);
  });
  it("has no Inbox link to mark any more (HT-13)", () => {
    slot = 0;
    expect(renderToStaticMarkup(<Sidebar {...props} route={{ page: "tasks", project: "kade" }} />)).not.toContain("#/inbox");
  });
  it("stays #/tasks with a project kept by an older Hersir", () => {
    store.set("gizai-task-project", "kade");
    expect(tasksLink({ page: "project", id: "kade" })[0].href).toBe("#/tasks");
    store.delete("gizai-task-project");
  });
});

// GA-391 QA: Team is the first row under Agents (the Team page, with the Network icon), above the agents and above "No agents
// yet", marked while the Team page is open. The foot has no Company section any more: your name (YouMenu) is its last row,
// under the test-data tag (and the notices, UpdateNotice.test.tsx and restoreContract.test.ts; the connected line,
// SidebarHost.test.tsx). Your name is the users list's name for youId, else You.
describe("Team under Agents, and the foot's rows (GA-391, HT-41)", () => {
  const JEFFREY = { id: "u1", name: "Jeffrey Sevinga", handle: "jeffrey", email: "jeffrey@example.com", openTasks: 0 };
  const render = (route: Record<string, string> = { page: "tasks" }, more: Record<string, unknown> = {}) => {
    slot = 0;
    return renderToStaticMarkup(<Sidebar {...props} route={route as never} {...more} />);
  };
  /** The rows under Agents: their link, whether marked, their icon and their text. */
  const agentRows = (page: string) => {
    const list = section(page, "Agents");
    return (list.match(/<a [^>]*>[\s\S]*?<\/a>/g) ?? []).map((l) => ({
      href: /href="([^"]*)"/.exec(l)![1], on: /class="nav-item on"/.test(l), current: l.includes('aria-current="page"'),
      icon: /class="lucide (lucide-[\w-]+)/.exec(l)?.[1] ?? null, text: l.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim(),
    }));
  };

  it("Team is the first row under Agents, with the Network icon, linking to #/team, above the agents it lists", () => {
    // HT-52: the agents that work now, in the team's order (not the runs')
    state.live = [run("qa", 1), run("be", 2), run("lead", 3)];
    const rows = agentRows(render());
    expect(rows[0]).toEqual({ href: "#/team", on: false, current: false, icon: "lucide-network", text: "Team" });
    expect(rows.slice(1).map((r) => r.href)).toEqual(["#/agent/lead", "#/agent/be", "#/agent/qa"]);
    expect(rows.filter((r) => r.text === "Team")).toHaveLength(1);
  });
  it.each([[{ page: "team" }], [{ page: "team", id: "workflow" }]])("Team is marked (on, aria-current) while the Team page is open: %j", (route) => {
    const rows = agentRows(render(route));
    expect(rows[0]).toMatchObject({ href: "#/team", on: true, current: true });
    expect(rows.slice(1).some((r) => r.on)).toBe(false);
  });
  it.each([[{ page: "tasks" }], [{ page: "agent", id: "be" }], [{ page: "usage" }], [{ page: "users" }], [{ page: "settings" }]])("Team is not marked elsewhere: %j", (route) => {
    expect(agentRows(render(route))[0]).toMatchObject({ href: "#/team", on: false, current: false });
  });
  it("an agent's page still marks only that agent", () => {
    const rows = agentRows(render({ page: "agent", id: "be" }));
    expect(rows.filter((r) => r.on).map((r) => r.href)).toEqual(["#/agent/be"]);
  });
  it("with no agents, No agents yet stays under Team", () => {
    team([you]);
    const rows = agentRows(render());
    expect(rows.map((r) => [r.href, r.text])).toEqual([["#/team", "Team"], ["#/team", "No agents yet"]]);
  });
  it("folding Agents folds Team with it, and opening it shows Team first again", () => {
    caret("agents").onClick();
    expect(section(html(), "Agents")).not.toContain('href="#/team"');
    caret("agents").onClick();
    expect(agentRows(html())[0]!.text).toBe("Team");
  });
  // HT-41 (Figma frame 20): the foot is Usage, Users and Settings under a line, as the sidebar's rows, in place of the menu
  // your name opened (GA-391); your name and email no longer show in the sidebar
  /** The foot's rows: their link, whether marked, their icon, their text and their tooltip. */
  const footRows = (page: string) => {
    const foot = page.slice(page.indexOf('<div class="side-foot-rows">'));
    return (foot.match(/<a [^>]*>[\s\S]*?<\/a>/g) ?? []).map((l) => ({
      href: /href="([^"]*)"/.exec(l)![1], on: /class="nav-item on"/.test(l), current: l.includes('aria-current="page"'),
      icon: /class="lucide (lucide-[\w-]+)/.exec(l)?.[1] ?? null, text: l.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim(),
      title: /title="([^"]*)"/.exec(l)?.[1] ?? null,
    }));
  };
  it("has no Company section; Usage, Users and Settings are the foot's rows, and nowhere else in the sidebar", () => {
    const page = render();
    expect(page).not.toContain("Company");
    expect(footRows(page)).toEqual([
      { href: "#/usage", on: false, current: false, icon: "lucide-chart-column", text: "Usage", title: null },
      { href: "#/users", on: false, current: false, icon: "lucide-users", text: "Users", title: null },
      { href: "#/settings", on: false, current: false, icon: "lucide-settings", text: "Settings", title: "Settings (Ctrl ,)" },
    ]);
    for (const h of ["#/usage", "#/users", "#/settings"]) expect(page.match(new RegExp(`href="${h}"`, "g"))).toHaveLength(1);
  });
  it.each([["usage", "#/usage"], ["users", "#/users"], ["settings", "#/settings"]])("marks the foot's row of the page you are on (on, aria-current): %s", (p, h) => {
    const rows = footRows(render({ page: p }));
    expect(rows.filter((r) => r.on && r.current).map((r) => r.href)).toEqual([h]);
    expect(agentRows(render({ page: p }))[0]).toMatchObject({ on: false });
  });
  it("ends the foot with its rows: the test-data tag first, then Usage, Users and Settings", () => {
    const page = render({ page: "tasks" }, { dataLabel: "qa", dataDir: "/tmp/qa" });
    const foot = page.slice(page.indexOf('<div class="side-foot">'));
    expect(foot).toMatch(/^<div class="side-foot"><div class="data-tag" title="\/tmp\/qa"><svg[^>]*lucide-flask-conical[^>]*>.*?<\/svg>Test data: qa<\/div><div class="side-foot-rows"><a class="nav-item" href="#\/usage">.*<\/a><\/div><\/div><\/aside>$/);
  });
  it("shows neither your name nor your email any more, and no menu", () => {
    state.data.users = [{ ...JEFFREY, id: "u2", name: "Someone Else" }, JEFFREY];
    const page = render();
    for (const gone of ["Jeffrey Sevinga", "jeffrey@example.com", "you-wrap", "you-btn", "you-name", "you-menu", "aria-haspopup"]) expect(page).not.toContain(gone);
  });
});

// HT-52 QA: under Team, Agents lists only the team's agents and Coordinators that work now or wait for you, in the team's
// order, and the agent whose page is open. A row says "waits for you" (side-waits, --needs) while something of it waits for
// you, also while it works; else "working" or "2 working" (side-working, accent). No row says "paused". The heading counts
// the live card runs plus each Coordinator's own turn, folded or not. The Chief's chat answers show on Chat only.
describe("Agents shows only who works or waits for you (HT-52)", () => {
  const chief = agent("lead", "Chief", "lead", { isLead: true, chatEnabled: true });
  const ht = agent("ht-c", "HT Coordinator", "coordinator", { coordinatorOf: "p-ht" });
  const ga = agent("ga-c", "GA Coordinator", "coordinator", { coordinatorOf: "p-ga" });
  const coord = (projectId: string, key: string, s: "idle" | "working" | "waits", working = s === "working") =>
    ({ projectId, key, name: `${key} Coordinator`, threadId: `th-${key}`, state: s, working, handed: false });
  const idle = () => [coord("p-ht", "HT", "idle"), coord("p-ga", "GA", "idle")];
  beforeEach(() => {
    team([you, chief, backend, frontend, qa, ht, ga]);
    state.data.coordinators = idle();
  });
  const render = (route: Record<string, string> = { page: "tasks" }) => {
    slot = 0;
    return renderToStaticMarkup(<Sidebar {...props} route={route as never} />);
  };
  /** The rows under Agents as their text, Team first. */
  const rows = (page = render()) =>
    (section(page, "Agents").match(/<a [^>]*>[\s\S]*?<\/a>/g) ?? []).map((l) => l.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim());
  /** An agent's row, from its link to its end. */
  const row = (page: string, id: string) => new RegExp(`<a class="nav-item[^"]*" href="#/agent/${id}">[\\s\\S]*?</a>`).exec(section(page, "Agents"))?.[0] ?? "";
  const tag = (n: number) => `<span class="side-working">${n} working</span>`;
  const WORKING = '<span class="meta"><span class="side-working">working</span></span>';
  const WAITS = '<span class="meta"><span class="side-waits">waits for you</span></span>';

  it("the Backend Agent on a card run and HT's Coordinator in its own thread: Team, both with working, nothing else; 2 working", () => {
    state.live = [run("be", 1)];
    state.data.coordinators = [coord("p-ht", "HT", "working"), coord("p-ga", "GA", "idle")];
    const page = render();
    expect(rows(page)).toEqual(["Team", "Backend Agent working", "HT Coordinator working"]);
    expect(row(page, "be")).toContain(WORKING);
    expect(row(page, "ht-c")).toContain(WORKING);
    expect(head(page, "Agents")).toContain(`<span class="fold">Agents${tag(2)}</span>`);
  });
  it("an agent without a run with a card on hold for you says waits for you; with the hold cleared it is gone", () => {
    const held = card("qa", { hold: "Which colour?" });
    state.data.tasks = [held, card("be")];
    const page = render();
    expect(rows(page)).toEqual(["Team", "QA Agent waits for you"]);
    expect(row(page, "qa")).toContain(WAITS);
    expect(head(page, "Agents")).not.toContain("side-working");
    // the hold cleared: the next read of the cards (a "tasks" write reloads it) has it without one
    state.data.tasks = [{ ...held, hold: null }, card("be")];
    expect(rows(render())).toEqual(["Team"]);
  });
  it("a held card that is with the Team Lead, in Done or in Cancelled lists nobody", () => {
    state.data.tasks = [card("qa", { hold: "Ask", withLead: true }), card("be", { hold: "Ask", stateCategory: "done" }),
      card("fe", { hold: "Ask", stateCategory: "cancelled" })];
    expect(rows()).toEqual(["Team"]);
  });
  it.each([["waits", false], ["waits", true]] as const)("a Coordinator whose thread waits for you says waits for you (its turn runs: %s, %s)", (s, working) => {
    state.data.coordinators = [coord("p-ht", "HT", s, working), coord("p-ga", "GA", "idle")];
    const page = render();
    expect(rows(page)).toEqual(["Team", "HT Coordinator waits for you"]);
    expect(row(page, "ht-c")).toContain(WAITS);
    // its turn still counts on the heading while it runs
    if (working) expect(head(page, "Agents")).toContain(tag(1));
    else expect(head(page, "Agents")).not.toContain("side-working");
  });
  it("an agent with a live run and a card on hold says waits for you, and the heading still counts its run", () => {
    state.live = [run("be", 1)];
    state.data.tasks = [card("be", { hold: "Run this for me" })];
    const page = render();
    expect(rows(page)).toEqual(["Team", "Backend Agent waits for you"]);
    expect(row(page, "be")).toContain(WAITS);
    expect(row(page, "be")).not.toContain("side-working");
    expect(head(page, "Agents")).toContain(tag(1));
  });
  it("a paused agent with a held card waits for you; a paused agent with nothing waiting isn't listed; no row says paused", () => {
    expect(frontend.status).toBe("paused");
    state.data.tasks = [card("fe", { hold: "Ask" })];
    expect(rows()).toEqual(["Team", "Frontend Agent waits for you"]);
    state.data.tasks = [card("fe")];
    const page = render();
    expect(rows(page)).toEqual(["Team"]);
    expect(section(page, "Agents")).not.toContain("paused");
    // also on its own page, where it stays listed
    expect(section(render({ page: "agent", id: "fe" }), "Agents")).not.toContain("paused");
  });
  it("a run that starts adds its agent with working; when it ends and nothing of it waits, it leaves", () => {
    expect(rows()).toEqual(["Team"]);
    state.live = [run("qa", 1)];
    expect(rows()).toEqual(["Team", "QA Agent working"]);
    state.live = [run("qa", 1), run("qa", 2)];
    expect(row(render(), "qa")).toContain('<span class="meta"><span class="side-working">2 working</span></span>');
    state.live = [];
    expect(rows()).toEqual(["Team"]);
  });
  it("a Coordinator's turn that ends, or what it asked that is answered, takes it off", () => {
    state.data.coordinators = [coord("p-ht", "HT", "working"), coord("p-ga", "GA", "waits", false)];
    expect(rows()).toEqual(["Team", "HT Coordinator working", "GA Coordinator waits for you"]);
    state.data.coordinators = idle();
    expect(rows()).toEqual(["Team"]);
  });
  it("while the Chief answers in the chat, Chat says working and the Chief isn't listed under Agents", () => {
    state.chatLive = [{ threadId: "main" }];
    const page = render();
    expect(section(page, "Work")).toMatch(/<span>Chat<\/span><span class="meta"><span class="side-working">working<\/span><\/span>/);
    expect(rows(page)).toEqual(["Team"]);
    expect(head(page, "Agents")).not.toContain("side-working");
  });
  it("the Chief is listed like any agent for its own card run or held card", () => {
    state.live = [run("lead", 1)];
    expect(rows()).toEqual(["Team", "Chief working"]);
    state.live = [];
    state.data.tasks = [card("lead", { hold: "Ask" })];
    expect(rows()).toEqual(["Team", "Chief waits for you"]);
  });
  it("on an idle agent's page, that agent is listed and marked, without a tag", () => {
    const page = render({ page: "agent", id: "qa" });
    expect(rows(page)).toEqual(["Team", "QA Agent"]);
    expect(section(page, "Agents")).toMatch(/<a class="nav-item on" href="#\/agent\/qa">.*?<span>QA Agent<\/span><span class="meta"><\/span><\/a>/);
    // an idle Coordinator's page too
    expect(rows(render({ page: "agent", id: "ht-c" }))).toEqual(["Team", "HT Coordinator"]);
  });
  it("with nobody working or waiting, Agents is Team alone with no working on its heading", () => {
    const page = render();
    expect(rows(page)).toEqual(["Team"]);
    expect(head(page, "Agents")).not.toContain("side-working");
    expect(section(page, "Agents")).not.toContain("No agents yet");
  });
  it("a team without agents still says No agents yet", () => {
    team([you]);
    expect(rows()).toEqual(["Team", "No agents yet"]);
  });
  it("folded, the heading shows the same N working as open, the Coordinators' turns included", () => {
    state.live = [run("be", 1), run("be", 2)];
    state.data.coordinators = [coord("p-ht", "HT", "working"), coord("p-ga", "GA", "waits", true)];
    const open = head(render(), "Agents");
    expect(open).toContain(`<span class="fold">Agents${tag(4)}</span>`);
    caret("agents").onClick();
    const folded = render();
    expect(head(folded, "Agents")).toContain(`<span class="fold">Agents${tag(4)}</span><button aria-expanded="false"`);
    expect(section(folded, "Agents")).not.toContain("nav-item");
  });
  it("before the Coordinators are read, the agents' runs and holds still show", () => {
    state.data.coordinators = null;
    state.live = [run("be", 1)];
    state.data.tasks = [card("ht-c", { hold: "Ask" })];
    expect(rows()).toEqual(["Team", "Backend Agent working", "HT Coordinator waits for you"]);
    expect(head(render(), "Agents")).toContain(tag(1));
  });
});
