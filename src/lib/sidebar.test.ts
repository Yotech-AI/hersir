// GA-90 QA: which of the sidebar's Agents and Memory are folded, as kept in localStorage, and the live runs folded
// Agents shows on its heading.
import { describe, expect, it } from "vitest";
import { agentRows, cardWaits, coordinatorDot, FOLDED_KEY, foldedOf, isSidebarKey, liveTotal, menuTip, OLD_CLOSED_KEY, OPEN_KEY, openOf, projectRows, sidebarKeyName, toggleFold, type ProjectCoordinator, type SideCard, type SideCoordinator } from "./sidebar";

describe("the sidebar's folded sections in localStorage (GA-90)", () => {
  it("is kept under gizai.sidebar.folded", () => {
    expect(FOLDED_KEY).toBe("gizai.sidebar.folded");
  });
  it("starts with nothing folded on a computer that never folded them", () => {
    expect(foldedOf(null)).toEqual([]);
    expect(foldedOf("")).toEqual([]);
  });
  it("reads the comma list, leaving out blanks and spaces", () => {
    expect(foldedOf("agents,memory")).toEqual(["agents", "memory"]);
    expect(foldedOf(" memory , ,agents,")).toEqual(["memory", "agents"]);
  });
  it("folds an open section and opens a folded one", () => {
    expect(toggleFold(null, "agents")).toBe("agents");
    expect(toggleFold("agents", "agents")).toBe("");
    expect(toggleFold("", "memory")).toBe("memory");
  });
  it("leaves the other section as it was", () => {
    expect(toggleFold("agents", "memory")).toBe("agents,memory");
    expect(toggleFold("agents,memory", "agents")).toBe("memory");
    expect(toggleFold("agents,memory", "memory")).toBe("agents");
    expect(foldedOf(toggleFold(toggleFold(null, "memory"), "agents"))).toEqual(["memory", "agents"]);
  });
  it("folds a section only once, even when it was kept twice", () => {
    expect(toggleFold("agents,agents", "agents")).toBe("");
  });
});

describe("the live runs on folded Agents' heading (GA-90)", () => {
  const agents = [{ actorId: "a1" }, { actorId: "a2" }, { actorId: "a3" }];
  it("adds up every live run of the agents the sidebar lists", () => {
    expect(liveTotal([{ agentId: "a1" }, { agentId: "a1" }, { agentId: "a3" }], agents)).toBe(3);
  });
  it("is 0 with nothing running", () => {
    expect(liveTotal([], agents)).toBe(0);
    expect(liveTotal([], [])).toBe(0);
  });
  it("leaves out runs of agents the sidebar doesn't list (another team's), like the per-agent tags", () => {
    expect(liveTotal([{ agentId: "a2" }, { agentId: "elsewhere" }], agents)).toBe(1);
  });
});

// HT-52 QA: Agents lists, under Team, only the team's agents and Coordinators that work now or wait for you, in the team's
// order, and the agent whose page is open. Works now: a live card run of its own, or a Coordinator's own turn (`working`).
// Waits for you: a card assigned to it on hold that waits for you (a hold, not with the Team Lead, not in Done or
// Cancelled, as tasks::needs_you), or a Coordinator whose state is `waits`. The heading counts the runs and the turns.
describe("who Agents lists, and what each row says (HT-52)", () => {
  const chief = { actorId: "chief", name: "Chief" };
  const be = { actorId: "be", name: "Backend Agent" };
  const fe = { actorId: "fe", name: "Frontend Agent", status: "paused" };
  const qa = { actorId: "qa", name: "QA Agent" };
  const ht = { actorId: "ht-c", name: "HT Coordinator", coordinatorOf: "p-ht" };
  const ga = { actorId: "ga-c", name: "GA Coordinator", coordinatorOf: "p-ga" };
  const team = [chief, be, fe, qa, ht, ga];
  const coord = (projectId: string, state: "idle" | "working" | "waits", working = state === "working"): SideCoordinator => ({ projectId, state, working });
  const idle = [coord("p-ht", "idle"), coord("p-ga", "idle")];
  const card = (assigneeId: string | null, more: Partial<SideCard> = {}): SideCard => ({ assigneeId, hold: null, withLead: false, stateCategory: "in_progress", ...more });
  const held = (assigneeId: string, more: Partial<SideCard> = {}) => card(assigneeId, { hold: "Needs a decision", ...more });
  /** The rows as names with their working count and whether they wait. */
  const rows = (agents: typeof team, live: { agentId: string }[], cards: SideCard[], coordinators: SideCoordinator[] | null | undefined, shownId?: string | null) =>
    agentRows(agents, live, cards, coordinators, shownId).map((r) => `${r.agent.name}:${r.working}${r.waits ? ":waits" : ""}`);

  it("the card's example: the Backend Agent on a card run, HT's Coordinator in its own thread, the rest idle; the heading says 2", () => {
    const live = [{ agentId: "be" }];
    const coordinators = [coord("p-ht", "working"), coord("p-ga", "idle")];
    expect(rows(team, live, [card("qa"), card("fe")], coordinators)).toEqual(["Backend Agent:1", "HT Coordinator:1"]);
    expect(liveTotal(live, team, coordinators)).toBe(2);
  });
  it("lists nobody with nothing working or waiting, and the heading counts 0", () => {
    expect(agentRows(team, [], [card("be"), card("qa")], idle)).toEqual([]);
    expect(liveTotal([], team, idle)).toBe(0);
  });
  it("lists nobody for a team without agents", () => {
    expect(agentRows([], [{ agentId: "be" }], [held("be")], idle)).toEqual([]);
  });
  it("keeps the team's order, not the order of the runs", () => {
    const live = [{ agentId: "qa" }, { agentId: "chief" }, { agentId: "be" }];
    expect(rows(team, live, [], idle)).toEqual(["Chief:1", "Backend Agent:1", "QA Agent:1"]);
  });
  it("counts two runs of one agent as 2, and the heading counts both", () => {
    const live = [{ agentId: "be" }, { agentId: "be" }];
    expect(rows(team, live, [], idle)).toEqual(["Backend Agent:2"]);
    expect(liveTotal(live, team, idle)).toBe(2);
  });
  it("an agent without a run and a held card for you waits for you; with the hold cleared it is gone", () => {
    expect(rows(team, [], [held("qa")], idle)).toEqual(["QA Agent:0:waits"]);
    expect(rows(team, [], [card("qa")], idle)).toEqual([]);
  });
  it("a held card that is with the Team Lead, in Done or in Cancelled lists nobody", () => {
    expect(agentRows(team, [], [held("qa", { withLead: true })], idle)).toEqual([]);
    expect(agentRows(team, [], [held("qa", { stateCategory: "done" })], idle)).toEqual([]);
    expect(agentRows(team, [], [held("qa", { stateCategory: "cancelled" })], idle)).toEqual([]);
  });
  it("a held card counts for its assignee only: not for another agent, nor one without an assignee", () => {
    expect(rows(team, [], [held("be"), { ...held("x"), assigneeId: null }], idle)).toEqual(["Backend Agent:0:waits"]);
  });
  it("cardWaits is tasks::needs_you's hold rule: a hold, not with the Team Lead, open", () => {
    expect(cardWaits(held("a"))).toBe(true);
    expect(cardWaits(held("a", { stateCategory: "review" }))).toBe(true);
    expect(cardWaits(held("a", { stateCategory: "todo" }))).toBe(true);
    expect(cardWaits(card("a"))).toBe(false);
    expect(cardWaits(card("a", { hold: "" }))).toBe(false);
    expect(cardWaits(held("a", { withLead: true }))).toBe(false);
    expect(cardWaits(held("a", { stateCategory: "done" }))).toBe(false);
    expect(cardWaits(held("a", { stateCategory: "cancelled" }))).toBe(false);
    // the API may leave withLead out: then it isn't with the Team Lead
    expect(cardWaits({ assigneeId: "a", hold: "x", stateCategory: "in_progress" })).toBe(true);
  });
  it("a Coordinator whose thread waits for you waits for you, also while its turn runs (and then counts on the heading)", () => {
    expect(rows(team, [], [], [coord("p-ht", "waits", false), coord("p-ga", "idle")])).toEqual(["HT Coordinator:0:waits"]);
    const both = [coord("p-ht", "waits", true), coord("p-ga", "idle")];
    expect(rows(team, [], [], both)).toEqual(["HT Coordinator:1:waits"]);
    expect(liveTotal([], team, both)).toBe(1);
  });
  it("a Coordinator works by a card run of its own too, and its turn adds one", () => {
    const coordinators = [coord("p-ht", "working"), coord("p-ga", "idle")];
    expect(rows(team, [{ agentId: "ht-c" }], [], coordinators)).toEqual(["HT Coordinator:2"]);
    expect(liveTotal([{ agentId: "ht-c" }], team, coordinators)).toBe(2);
  });
  it("a Coordinator waits by a held card of its own too", () => {
    expect(rows(team, [], [held("ga-c")], idle)).toEqual(["GA Coordinator:0:waits"]);
  });
  it("an agent with a live run and a held card waits for you, and the heading still counts its run", () => {
    const live = [{ agentId: "be" }];
    expect(rows(team, live, [held("be")], idle)).toEqual(["Backend Agent:1:waits"]);
    expect(liveTotal(live, team, idle)).toBe(1);
  });
  it("a paused agent shows by the same rule: with a held card it waits, with nothing it isn't listed", () => {
    expect(rows(team, [], [held("fe")], idle)).toEqual(["Frontend Agent:0:waits"]);
    expect(agentRows(team, [], [card("fe")], idle)).toEqual([]);
  });
  it("a run that starts adds its agent, and it leaves when the run ends and nothing of it waits", () => {
    expect(agentRows(team, [], [], idle)).toEqual([]);
    expect(rows(team, [{ agentId: "qa" }], [], idle)).toEqual(["QA Agent:1"]);
    expect(agentRows(team, [], [], idle)).toEqual([]);
    // with a held card it stays, waiting
    expect(rows(team, [], [held("qa")], idle)).toEqual(["QA Agent:0:waits"]);
  });
  it("a Coordinator's turn that ends, or what it asked that is answered, takes it off", () => {
    expect(rows(team, [], [], [coord("p-ht", "working"), coord("p-ga", "waits", false)])).toEqual(["HT Coordinator:1", "GA Coordinator:0:waits"]);
    expect(agentRows(team, [], [], idle)).toEqual([]);
  });
  it("the agent whose page is open stays listed while it neither works nor waits", () => {
    expect(rows(team, [], [], idle, "qa")).toEqual(["QA Agent:0"]);
    expect(rows(team, [{ agentId: "be" }], [], idle, "qa")).toEqual(["Backend Agent:1", "QA Agent:0"]);
    expect(agentRows(team, [], [], idle, null)).toEqual([]);
    // another team's agent: nothing to list
    expect(agentRows(team, [], [], idle, "elsewhere")).toEqual([]);
  });
  it("the Chief counts like any agent: only its card runs and its held cards (its chat answers aren't runs)", () => {
    expect(rows(team, [{ agentId: "chief" }], [], idle)).toEqual(["Chief:1"]);
    expect(rows(team, [], [held("chief")], idle)).toEqual(["Chief:0:waits"]);
    expect(agentRows(team, [], [], idle)).toEqual([]);
  });
  it("works before the Coordinators are read (null) and with a Coordinator of a project that has no state", () => {
    expect(rows(team, [{ agentId: "be" }], [held("ht-c")], null)).toEqual(["Backend Agent:1", "HT Coordinator:0:waits"]);
    expect(rows(team, [], [], undefined)).toEqual([]);
    expect(liveTotal([{ agentId: "be" }], team, null)).toBe(1);
    expect(liveTotal([{ agentId: "be" }], team)).toBe(1);
    // a state for a project whose Coordinator isn't on this team counts for nobody
    expect(agentRows(team, [], [], [coord("p-other", "working")])).toEqual([]);
    expect(liveTotal([], team, [coord("p-other", "working")])).toBe(0);
  });
  it("hands back the members as they are, for their names, links and icons", () => {
    const [row] = agentRows(team, [{ agentId: "fe" }], [], idle);
    expect(row!.agent).toBe(fe);
  });
});

// HT-79 QA: under Projects, a project whose Coordinator waits for you comes first, then one whose Coordinator works, then the
// rest, each group in the list's own order, sorted before the cut at 12. Its row gets HT-74's dot at its right end: hold
// (orange) "HT Coordinator waits for you", live (green) "HT Coordinator is working", none while idle or not known yet.
describe("the order of Projects and its Coordinators' dots (HT-79)", () => {
  const p = (id: string, status = "active") => ({ id, status, name: `Project ${id}` });
  const c = (projectId: string, state: "idle" | "working" | "waits", name = `${projectId.toUpperCase()} Coordinator`): ProjectCoordinator =>
    ({ projectId, name, state });
  /** The rows as "<id>" with ":live" or ":hold" when the row has a dot. */
  const ids = (rows: ReturnType<typeof projectRows>) => rows.map((r) => `${r.project.id}${r.dot ? `:${r.dot.kind}` : ""}`);
  const list = ["a", "b", "c", "d", "e"].map((id) => p(id));

  it("waits first, then working, then the rest, each group in the list's order", () => {
    const coordinators = [c("a", "idle"), c("b", "working"), c("c", "waits"), c("d", "working"), c("e", "waits")];
    expect(ids(projectRows(list, coordinators))).toEqual(["c:hold", "e:hold", "b:live", "d:live", "a"]);
  });
  it("with nobody working or waiting, the list's own order and no dots", () => {
    const rows = projectRows(list, list.map((x) => c(x.id, "idle")));
    expect(ids(rows)).toEqual(["a", "b", "c", "d", "e"]);
    expect(rows.every((r) => r.dot === null)).toBe(true);
  });
  it("before the Coordinators are read (null or undefined), the list's own order and no dots", () => {
    expect(ids(projectRows(list, null))).toEqual(["a", "b", "c", "d", "e"]);
    expect(ids(projectRows(list, undefined))).toEqual(["a", "b", "c", "d", "e"]);
    expect(ids(projectRows(list, []))).toEqual(["a", "b", "c", "d", "e"]);
  });
  it("sorts before the cut at 12: a project 15th in the list whose Coordinator works or waits still shows", () => {
    const many = Array.from({ length: 20 }, (_, i) => p(`p${i + 1}`));
    const working = projectRows(many, [c("p15", "working")]);
    expect(working).toHaveLength(12);
    expect(ids(working)).toEqual(["p15:live", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9", "p10", "p11"]);
    const both = projectRows(many, [c("p15", "working"), c("p20", "waits"), c("p13", "idle")]);
    expect(ids(both)).toEqual(["p20:hold", "p15:live", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9", "p10"]);
    // idle again: back to the first 12 of the list, p15 left out
    expect(ids(projectRows(many, [c("p15", "idle")]))).toEqual(many.slice(0, 12).map((x) => x.id));
  });
  it("shows only active projects, also when an archived project's Coordinator works", () => {
    const mixed = [p("a"), p("old", "archived"), p("b"), p("done", "done")];
    expect(ids(projectRows(mixed, [c("old", "working"), c("done", "waits"), c("b", "working")]))).toEqual(["b:live", "a"]);
  });
  it("a state for a project that isn't listed changes nothing", () => {
    expect(ids(projectRows(list, [c("elsewhere", "waits")]))).toEqual(["a", "b", "c", "d", "e"]);
  });
  it("takes another limit, and hands back the projects as they are (for their names, colours and links)", () => {
    expect(ids(projectRows(list, [c("e", "waits")], 2))).toEqual(["e:hold", "a"]);
    const [row] = projectRows(list, [c("c", "working")]);
    expect(row!.project).toBe(list[2]);
  });
  it("the dot: orange (hold) while it waits for you, green (live) while it works, in the Coordinator's own name", () => {
    expect(coordinatorDot(c("p-ht", "waits", "HT Coordinator"))).toEqual({ kind: "hold", label: "HT Coordinator waits for you" });
    expect(coordinatorDot(c("p-ht", "working", "HT Coordinator"))).toEqual({ kind: "live", label: "HT Coordinator is working" });
    expect(coordinatorDot(c("p-ga", "working", "GA Coordinator"))).toEqual({ kind: "live", label: "GA Coordinator is working" });
  });
  it("no dot while it is idle, or without a Coordinator", () => {
    expect(coordinatorDot(c("p-ht", "idle", "HT Coordinator"))).toBeNull();
    expect(coordinatorDot(undefined)).toBeNull();
    expect(coordinatorDot(null)).toBeNull();
  });
  it("a row's dot is its own Coordinator's", () => {
    const rows = projectRows([p("p-ht"), p("p-ga")], [c("p-ht", "waits", "HT Coordinator"), c("p-ga", "working", "GA Coordinator")]);
    expect(rows.map((r) => [r.project.id, r.dot])).toEqual([
      ["p-ht", { kind: "hold", label: "HT Coordinator waits for you" }],
      ["p-ga", { kind: "live", label: "GA Coordinator is working" }],
    ]);
  });
});

// GA-291 QA: the sidebar closes (design/islands/README.md → A sidebar that closes); the key is Ctrl+\ (Cmd+\ on macOS)
// without Shift or Alt; the tooltips name it. HT-24 QA: it starts closed. Kept as "1" under hersir.sidebar.open while open,
// nothing while closed; the old gizai.sidebar.closed ("1" while closed) is deleted, so a profile from before starts closed.
describe("the open sidebar, as kept on this computer (HT-24)", () => {
  it("is kept under hersir.sidebar.open, the card's new key; the old one was gizai.sidebar.closed", () => {
    expect(OPEN_KEY).toBe("hersir.sidebar.open");
    expect(OLD_CLOSED_KEY).toBe("gizai.sidebar.closed");
  });
  it("is closed on a computer that never opened it, and open only for '1'", () => {
    expect(openOf(null)).toBe(false);
    expect(openOf("")).toBe(false);
    expect(openOf("1")).toBe(true);
    expect(openOf("0")).toBe(false);
    expect(openOf("true")).toBe(false);
  });
});

describe("Ctrl+\\ closes and opens the sidebar (GA-291)", () => {
  const key = (more: Partial<{ key: string; code: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }>) =>
    isSidebarKey({ key: "\\", code: "Backslash", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...more });
  it("is Ctrl+\\, and Cmd+\\ on macOS", () => {
    expect(key({ ctrlKey: true })).toBe(true);
    expect(key({ metaKey: true })).toBe(true);
  });
  it("needs Ctrl or Cmd: \\ alone types a backslash", () => {
    expect(key({})).toBe(false);
  });
  it("is not Ctrl+Shift+\\ or Ctrl+Alt+\\ (CodeMirror's), nor Cmd with them", () => {
    expect(key({ ctrlKey: true, shiftKey: true, key: "|" })).toBe(false);
    expect(key({ ctrlKey: true, altKey: true })).toBe(false);
    expect(key({ metaKey: true, shiftKey: true })).toBe(false);
    expect(key({ metaKey: true, altKey: true })).toBe(false);
  });
  it("is read by the key's place or by what it types, so other layouts have it too", () => {
    // the key's place on a US layout, whatever it types (a German layout types # there)
    expect(key({ ctrlKey: true, key: "#" })).toBe(true);
    // a layout with \ elsewhere: what it types
    expect(key({ ctrlKey: true, code: "IntlBackslash" })).toBe(true);
  });
  it("is no other key with Ctrl: B (the board and the Editor's), K (Search), ]", () => {
    expect(key({ ctrlKey: true, key: "b", code: "KeyB" })).toBe(false);
    expect(key({ ctrlKey: true, key: "k", code: "KeyK" })).toBe(false);
    expect(key({ ctrlKey: true, key: "]", code: "BracketRight" })).toBe(false);
  });
  it("is named Ctrl+\\ in a tooltip, Cmd+\\ on macOS", () => {
    expect(sidebarKeyName("Ctrl")).toBe("Ctrl+\\");
    expect(sidebarKeyName("Cmd")).toBe("Cmd+\\");
  });
});

// HT-24 QA: closed, the toolbar is one menu button (Show sidebar). HT-13: it no longer counts anything (the Inbox is
// gone; what waits for you is in the chat), so its tooltip and its name are the same whatever waits.
describe("the closed sidebar's menu button: its tooltip and its name (HT-24, HT-13)", () => {
  it("names itself and its key, and nothing else", () => {
    expect(menuTip("Ctrl")).toEqual({ title: "Show sidebar (Ctrl+\\)", label: "Show sidebar" });
  });
  it("says Cmd+\\ on macOS", () => {
    expect(menuTip("Cmd")).toEqual({ title: "Show sidebar (Cmd+\\)", label: "Show sidebar" });
  });
  it("takes no count any more (HT-13)", () => {
    expect(menuTip.length).toBe(1);
  });
});

describe("in a terminal Ctrl+\\ stays the shell's (GA-291)", () => {
  it("the terminal's key filter leaves it to xterm.js (its quit signal), not to Gizai, on every system", async () => {
    const { termKey } = await import("./terminals");
    const key = { key: "\\", code: "Backslash", ctrlKey: true, metaKey: false, shiftKey: false, altKey: false };
    for (const p of ["linux", "windows", "mac"] as const) {
      expect(termKey(key, p, false), p).toBeNull();
      expect(termKey(key, p, true), `${p}, with a selection`).toBeNull();
    }
    expect(termKey({ ...key, ctrlKey: false, metaKey: true }, "mac", false)).toBeNull();
  });
});
