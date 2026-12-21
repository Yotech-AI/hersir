// HT-142 QA (criterion 1 and 4, on the desktop): each state of HT-a's design (HT-134, research 5.1 and 3.3) that the
// Teams screens draw from 5.3's commands, rendered to HTML on the server as the board's tests do. The store
// (lib/useTeams) is replaced by a fixture: the workspaces with your role, the shared projects, the outbox, the members and
// each card's claim. Covered:
// - a shared card's Agent run (SharedRun, TD21–TD29): it waits for your Take (the gold dot and the gold Take, the one
//   place --needs shows), nobody's (Take above the usual Agent run), Hersir Cloud out of reach (Take off), taken here (the
//   usual Agent run with "Taken by you on PC" and Release; a teal dot only while a run goes), taken by you on another
//   computer, taken by someone else ("Taken by Ben Smit on MacBook", whose log is on Ben's MacBook), and a viewer (whose
//   it is, "You can only view …", nothing that writes);
// - the description conflict's two choices (ConflictBlock, TC01): Hersir Cloud's sentence, both versions, Keep Ana's and
//   Use mine;
// - Waiting for you's Assigned to you (TD30): a block per workspace with its count and Take on each card;
// - the sidebar (TD18–TD20): a section per workspace with its shared projects, a project not here yet dim with Open, and
//   the outbox's line in its three forms with the list's Try again and Drop for a refused change;
// - the board's tags (Waits for your Take in gold with the card's gold edge, Taken by …, Numbered once sent), and a
//   viewer's cards locked: no Archive, no checkbox, Move all and Archive all leave them out;
// - the card's Properties for a shared card: the workspace's members as assignees (a viewer offered but disabled, "Viewer:
//   can't take cards"), Taken by, Workspace.
import { describe, expect, it, vi, beforeEach } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { CardClaim, CardConflict, OutboxItem, Project, SharedProject, Task, Team, Workspace, WorkspaceMember, WorkspaceProject, WorkflowState } from "../../types";

const h = vi.hoisted(() => ({
  state: null as unknown,
  claim: undefined as unknown,
  live: [] as { taskId: string; agentId: string; runId: string }[],
  /** useState's first values, in order, for the next render (the server never runs a click or an effect). */
  queue: [] as unknown[],
}));

vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => (h.queue.length ? [h.queue.shift(), () => {}] : R.useState(init))) as typeof R.useState;
  return { ...R, useState, default: { ...R, useState } };
});
vi.mock("../../lib/useTeams", async (orig) => ({
  ...(await orig<object>()),
  useTeams: () => h.state,
  useClaim: () => h.claim,
  useMembers: () => null,
  refreshClaim: () => {},
  refreshTeams: () => {},
}));
vi.mock("../../lib/useLiveRuns", () => ({ useLiveRuns: () => h.live }));
vi.mock("../RunPanel", () => ({ RunPanel: () => <div className="run-panel-stub">The usual Agent run</div> }));
vi.mock("../MarkdownView", () => ({ MarkdownView: ({ md }: { md: string }) => <div className="md">{md}</div> }));
vi.mock("../../lib/chatSide", () => ({ openCardTab: () => {} }));
// a picker's menu drawn open under its value, as a click opens it
vi.mock("../Popover", () => ({
  Popover: ({ button, children }: { button: () => React.ReactNode; children: React.ReactNode | ((close: () => void) => React.ReactNode) }) =>
    <>{button()}<div className="menu-open">{typeof children === "function" ? children(() => {}) : children}</div></>,
}));
vi.mock("../../api", () => {
  const never = () => new Promise(() => {});
  return { suggestAgent: never, takeCard: never, releaseCard: never, cardConflict: never, outboxDrop: never, outboxRetry: never, updateTask: never,
    checkRepo: never, getTeam: never, listProjects: never, openSharedProject: never, setTaskLabels: never, listLabels: never, createLabel: never,
    getProject: never, cardShots: never, listBuildsOn: never, setBuildsOn: never };
});

const { SharedRun } = await import("./SharedRun");
const { ConflictBlock } = await import("./Conflict");
const { AssignedToYou } = await import("./AssignedToYou");
const { WorkspaceSections, OutboxLine } = await import("./SidebarTeams");
const { Board } = await import("../Board");
const { Properties } = await import("../Properties");

// ---- the fixture ----

const yotech: Workspace = { id: "ws-y", name: "Yotech", role: "member", memberId: "m-you", openHere: true };
const kadeLog: Workspace = { id: "ws-k", name: "Kade Logistics", role: "viewer", memberId: "m-you-k", openHere: true };
const members: WorkspaceMember[] = [
  { memberId: "m-ana", actorId: "m-ana", name: "Ana Ruiz", role: "owner", isYou: false },
  { memberId: "m-you", actorId: "m-you", name: "Jeffrey", role: "member", isYou: true },
  { memberId: "m-cas", actorId: "m-cas", name: "Cas", role: "viewer", isYou: false },
];
type State = { workspaces: Workspace[] | null; shared: SharedProject[]; outbox: OutboxItem[]; cloud: "ok" | "signed_out" | "offline"; error: string | null;
  members: Map<string, WorkspaceMember[]>; projects: Map<string, WorkspaceProject[]>; claims: Map<string, CardClaim | null>; you: string | null };
const base = (): State => ({
  workspaces: [yotech, kadeLog],
  shared: [{ projectId: "p-ht", workspaceId: "ws-y", mode: "copy" }, { projectId: "p-gfw", workspaceId: "ws-y", mode: "host" },
    { projectId: "p-kl", workspaceId: "ws-k", mode: "copy" }],
  outbox: [], cloud: "ok", error: null, members: new Map([["ws-y", members]]), projects: new Map(), claims: new Map(), you: "you-here",
});

const task = (over: Partial<Task> = {}): Task => ({
  id: "t-12", identifier: "HT-12", projectId: "p-ht", title: "Sign-in page", descriptionMd: "Theirs: the form first.", acceptanceMd: "- [ ] Theirs",
  stateId: "s-todo", stateName: "To do", stateCategory: "ready", priority: 0, labels: [], hold: null, holdReason: null, bounceCount: 0, failCount: 0,
  sortKey: "a1", testing: true, createdAt: 0, updatedAt: 0, byHand: false, screenshots: null, ...over,
} as Task);
const team = { id: "team", name: "My team", labels: [], branches: [], members: [], states: [] } as unknown as Team;
const of = (w: Workspace = yotech) => ({ workspace: w, mode: "copy" as const });
const claim = (over: Partial<CardClaim> = {}): CardClaim => ({ taskId: "t-12", memberId: "m-ben", memberName: "Ben Smit", deviceName: "MacBook",
  expiresAt: Date.now() + 60_000, isYours: false, ...over });

/** Tags and text only, for reading. */
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();
const buttons = (html: string) => [...html.matchAll(/<button\b([^>]*)>(.*?)<\/button>/g)].map((m) => ({ attrs: m[1]!, label: text(m[2]!) }));

beforeEach(() => {
  h.state = base();
  h.claim = undefined;
  h.live = [];
  h.queue = [];
});

const run = (t: Task = task(), w: Workspace = yotech) => renderToStaticMarkup(<SharedRun task={t} team={team} of={of(w)} />);

// ---- a shared card's Agent run ----

describe("a shared card's Agent run (SharedRun)", () => {
  it("draws nothing while its claim is read", () => {
    h.claim = undefined;
    expect(run()).toBe("");
  });

  it("waits for your Take: assigned to you, nobody holds it: the gold dot, Assigned to you, which of your agents start it, and the gold Take", () => {
    h.claim = null;
    // HT-171: the card's run summaries (none: nobody holds it), err, busy, the agent suggestAgent named
    h.queue = [[], null, false, "Frontend"];
    const html = run(task({ assigneeId: "m-you", assigneeName: "Jeffrey" }));
    expect(text(html)).toContain("Assigned to you Your agents start it on this computer: Frontend, on To do.");
    expect(text(html)).toContain("Nobody runs it before you take it.");
    expect(html).toContain('<span class="d needs" aria-hidden="true">');
    const take = buttons(html).filter((b) => b.label === "Take");
    expect(take).toHaveLength(1);
    expect(take[0]!.attrs).toContain('class="btn sm take"');
    expect(html).not.toContain("run-panel-stub");
    // you on this computer counts as you too (a card assigned here before its change went up)
    h.claim = null;
    expect(text(run(task({ assigneeId: "you-here" })))).toContain("Assigned to you");
  });

  it("nobody's: Nobody has taken it, a plain Take, and the usual Agent run under it", () => {
    h.claim = null;
    const html = run(task({ assigneeId: "m-ana", assigneeName: "Ana Ruiz" }));
    expect(text(html)).toContain("Nobody has taken it Take it, and your agents start it on this computer.");
    const take = buttons(html).find((b) => b.label === "Take")!;
    expect(take.attrs).toContain('class="btn sm"');
    expect(take.attrs).not.toContain("take");
    expect(html).toContain("run-panel-stub");
    expect(html).not.toContain("needs");
  });

  it("Hersir Cloud out of reach: Take works once it can be reached, and Take is off", () => {
    h.claim = null;
    (h.state as State).cloud = "offline";
    const html = run(task({ assigneeId: "m-you" }));
    expect(text(html)).toContain("Take works once Hersir Cloud can be reached A shared card needs its claim from Hersir Cloud first, so no two computers run it.");
    expect(buttons(html).find((b) => b.label === "Take")!.attrs).toContain("disabled");
  });

  it("taken here: the usual Agent run with Taken by you on PC and Release; no teal dot while no run goes", () => {
    h.claim = claim({ memberId: "m-you", memberName: "Jeffrey", deviceName: "PC", isYours: true });
    const html = run();
    expect(text(html)).toContain("Taken by you on PC");
    expect(buttons(html).map((b) => b.label)).toContain("Release");
    expect(html).toContain("run-panel-stub");
    expect(html).toContain('class="d off"');
    expect(html).not.toContain('class="d live"');
  });

  it("taken here with a run going: the teal dot, and no Release", () => {
    h.claim = claim({ memberId: "m-you", memberName: "Jeffrey", deviceName: "PC", isYours: true });
    h.live = [{ taskId: "t-12", agentId: "fe", runId: "r-1" }];
    const html = run();
    expect(html).toContain('class="d live"');
    expect(buttons(html).map((b) => b.label)).not.toContain("Release");
  });

  it("taken by you on another computer: your agents here leave it", () => {
    h.claim = claim({ memberId: "m-you", memberName: "Jeffrey", deviceName: "MacBook", isYours: false });
    const html = run();
    expect(text(html)).toContain("Taken by you on MacBook Your agents here leave it. Release it on MacBook to take it here.");
    expect(buttons(html)).toEqual([]);
    expect(html).not.toContain("run-panel-stub");
  });

  it("taken by someone else: Taken by Ben Smit on MacBook, your agents leave it, and its log and worktree are on Ben's MacBook", () => {
    h.claim = claim();
    const html = run(task({ assigneeId: "m-you" }));
    expect(text(html)).toContain("Taken by Ben Smit on MacBook Your agents leave it. Ask Ben in a comment if you want it back.");
    expect(text(html)).toContain("The run's log, the worktree and the editor are on Ben's MacBook.");
    expect(buttons(html)).toEqual([]);
    expect(html).not.toContain("needs");
    expect(html).not.toContain("run-panel-stub");
  });

  it("a viewer (criterion 4): whose it is and You can only view Kade Logistics' projects., with no button and no Agent run", () => {
    for (const c of [null, claim()]) {
      h.claim = c;
      const html = run(task({ projectId: "p-kl", assigneeId: "m-you-k" }), kadeLog);
      expect(text(html)).toContain(c ? "Taken by Ben Smit on MacBook" : "Nobody has taken it");
      expect(text(html)).toContain("You can only view Kade Logistics' projects.");
      expect(buttons(html)).toEqual([]);
      expect(html).not.toContain("run-panel-stub");
      expect(html).not.toContain("needs");
    }
  });
});

// ---- the description conflict ----

describe("the description conflict's two choices (ConflictBlock)", () => {
  const conflict = (over: Partial<CardConflict> = {}): CardConflict => ({ id: "o-1", field: "descriptionMd", mine: "Mine: the button first.",
    message: "Ana Ruiz changed this while you wrote. Yours is kept.", ...over });

  it("Hersir Cloud's sentence, the line, both versions side by side, Keep Ana's and Use mine", () => {
    const html = renderToStaticMarkup(<ConflictBlock task={task()} conflict={conflict()} label="Description" />);
    expect(html).toContain('aria-label="Description: two versions"');
    expect(html).toContain('role="alert"');
    expect(text(html)).toContain("Ana Ruiz changed this while you wrote. Yours is kept. Yours is kept below. Pick one; the other is in the card's Activity.");
    expect(buttons(html).map((b) => b.label)).toEqual(["Keep Ana's", "Use mine"]);
    expect(text(html)).toContain("Ana's, now Theirs: the form first.");
    expect(text(html)).toContain("Yours Mine: the button first.");
  });

  it("acceptance criteria show the card's criteria as theirs; a name ending in s keeps its apostrophe right", () => {
    const html = renderToStaticMarkup(<ConflictBlock task={task()} conflict={conflict({ field: "acceptanceMd", mine: "- [ ] Mine",
      message: "Someone changed this while you wrote. Yours is kept." })} label="Acceptance criteria" />);
    expect(text(html)).toContain("- [ ] Theirs");
    expect(text(html)).toContain("Yours - [ ] Mine");
    // a name ending in s: Keep Lars'
    const lars = renderToStaticMarkup(<ConflictBlock task={task()} conflict={conflict({ message: "Lars Jans changed this while you wrote. Yours is kept." })} label="Description" />);
    expect(buttons(lars).map((b) => b.label)).toEqual(["Keep Lars'", "Use mine"]);
  });
});

// ---- Waiting for you ----

describe("Assigned to you in Waiting for you (AssignedToYou)", () => {
  it("a block per workspace with its count, each card's title, number and column, and the gold Take on each", () => {
    const html = renderToStaticMarkup(<AssignedToYou groups={[
      { workspace: "Yotech", cards: [task(), task({ id: "t-13", identifier: "HT-13", title: "Password reset", stateName: "Backlog" })] },
      { workspace: "Kade Logistics", cards: [task({ id: "t-9", identifier: "KL-9", title: "Route planner" })] },
    ]} />);
    expect(html.match(/<section class="waiting-block wf-takes"/g)).toHaveLength(2);
    expect(html).toContain('aria-label="Assigned to you in Yotech"');
    expect(text(html)).toContain("Assigned to you 2 cards in Yotech");
    expect(text(html)).toContain("Assigned to you 1 card in Kade Logistics");
    expect(text(html)).toContain("Sign-in page HT-12 · To do");
    expect(text(html)).toContain("Password reset HT-13 · Backlog");
    const takes = buttons(html).filter((b) => b.label === "Take");
    expect(takes).toHaveLength(3);
    for (const t of takes) expect(t.attrs).toContain("btn sm take");
    expect(html).toContain('class="d needs"');
  });

  it("nothing waits: nothing", () => {
    expect(renderToStaticMarkup(<AssignedToYou groups={[]} />)).toBe("");
  });
});

// ---- the sidebar ----

const project = (id: string, name: string, key: string): Project => ({ id, name, key, color: "#f97316", teamId: null, status: "active" } as unknown as Project);
const route = { page: "chat" } as never;

describe("the sidebar's workspace sections (WorkspaceSections)", () => {
  it("a section per open workspace with its shared projects by name, and one not here yet dim with Open", () => {
    (h.state as State).projects = new Map([["ws-y", [
      { workspaceId: "ws-y", projectId: "p-ht", key: "HT", name: "Hersir", color: null, repoUrl: null, defaultBranch: null, columns: [], here: true, keyTaken: null },
      { workspaceId: "ws-y", projectId: "p-doq", key: "DOQ", name: "DOQ studio", color: "#22c55e", repoUrl: null, defaultBranch: null, columns: [], here: false, keyTaken: null },
    ]]]);
    const html = renderToStaticMarkup(<WorkspaceSections route={route} projects={[project("p-ht", "Hersir", "HT"), project("p-gfw", "Groene Fiets", "GFW"),
      project("p-kl", "Route", "KL"), project("p-own", "Own", "OWN")]} />);
    const yot = html.slice(html.indexOf('data-workspace="ws-y"'), html.lastIndexOf("<div", html.indexOf('data-workspace="ws-k"')));
    expect(text(yot.slice(yot.indexOf(">") + 1))).toBe("Yotech Groene Fiets Hersir DOQ studio Open");
    expect(yot).toContain('class="nav-item dim" title="Open DOQ studio on this computer"');
    expect(html).toContain('aria-label="Kade Logistics"');
    expect(text(html)).not.toContain("Own");
    // a window that shows another computer: no Open on this computer
    const remote = renderToStaticMarkup(<WorkspaceSections route={route} remote projects={[project("p-ht", "Hersir", "HT")]} />);
    expect(text(remote)).not.toContain("DOQ studio");
  });

  it("a workspace with nothing here and nothing to open has no section", () => {
    (h.state as State).shared = [];
    (h.state as State).workspaces = [{ ...yotech, openHere: false }];
    expect(renderToStaticMarkup(<WorkspaceSections route={route} projects={[]} />)).toBe("");
  });
});

describe("the outbox's line in the sidebar's foot (OutboxLine)", () => {
  const item = (id: string, what: string, refused: string | null = null): OutboxItem => ({ id, what, at: 0, refused });

  it("nothing waits: no line", () => {
    expect(renderToStaticMarkup(<OutboxLine />)).toBe("");
  });

  it("2 changes wait to be sent; offline: Offline: 3 changes wait to be sent", () => {
    (h.state as State).outbox = [item("1", "Changed HT-12 Sign-in page"), item("2", "Moved HT-13 to Review")];
    expect(text(renderToStaticMarkup(<OutboxLine />))).toBe("2 changes wait to be sent");
    (h.state as State).outbox.push(item("3", "Added a comment on HT-12"));
    (h.state as State).cloud = "offline";
    expect(text(renderToStaticMarkup(<OutboxLine />))).toBe("Offline: 3 changes wait to be sent");
  });

  it("a refused change: 1 change not sent with a red dot; its list has the refusal with Drop and Try again, and the waiting ones", () => {
    (h.state as State).outbox = [item("1", "Changed HT-12 Sign-in page", "Ana Ruiz changed this while you wrote. Yours is kept."),
      item("2", "Moved HT-13 to Review")];
    const line = renderToStaticMarkup(<OutboxLine />);
    expect(text(line)).toBe("1 change not sent");
    expect(line).toContain('class="side-line fail"');
    expect(line).toContain("var(--danger)");
    h.queue = [{ left: 8, bottom: 40 }]; // the list open
    const list = renderToStaticMarkup(<OutboxLine />);
    expect(list).toContain('role="dialog" aria-label="Waiting to be sent"');
    expect(text(list)).toContain("Ana Ruiz changed this while you wrote. Yours is kept. Changed HT-12 Sign-in page Drop Try again");
    expect(text(list)).toContain("Moved HT-13 to Review Waits to be sent");
    expect(buttons(list).map((b) => b.label)).toEqual(["1 change not sent", "Drop", "Try again"]);
  });
});

// ---- the board ----

describe("the board's shared cards (Board)", () => {
  const states: WorkflowState[] = [{ id: "s-todo", name: "To do", category: "ready", sortKey: "a1" },
    { id: "s-deploy", name: "Deploy", category: "deploy", sortKey: "a8" }, { id: "s-done", name: "Done", category: "done", sortKey: "a9" }];
  const deploy = { stateId: "s-deploy", stateName: "Deploy", stateCategory: "deploy" } as Partial<Task>;
  const cards = [task({ id: "a", identifier: "HT-1" }), task({ id: "b", identifier: "HT-2" }), task({ id: "c", identifier: "GFW-?" }),
    task({ id: "d", identifier: "KL-4", projectId: "p-kl", ...deploy }), task({ id: "e", identifier: "OWN-1", projectId: "p-own", ...deploy })];
  const card = (html: string, id: string) => {
    const at = html.indexOf(`data-card="${id}"`);
    const next = html.indexOf("data-card=", at + 1);
    return html.slice(html.lastIndexOf("<div", at), next < 0 ? undefined : next);
  };
  const board = (tasks: Task[], locked?: Set<string>, teamTags?: Map<string, { kind: "take" | "taken" | "unsent"; text: string }>) => renderToStaticMarkup(
    <Board states={states} tasks={tasks} onMove={() => {}} onOpen={() => {}} onArchive={() => {}} onMoveMany={() => {}} onArchiveMany={() => {}}
      teamTags={teamTags} locked={locked} />);
  const html = board(cards, new Set(["d"]), new Map([["a", { kind: "take", text: "Waits for your Take" }], ["b", { kind: "taken", text: "Taken by Ana on PC" }],
    ["c", { kind: "unsent", text: "Numbered once sent" }]]));

  it("Waits for your Take in gold, with its dot and the card's gold edge; Taken by Ana on PC; Numbered once sent", () => {
    expect(card(html, "HT-1")).toMatch(/^<div[^>]*class="card waits"/);
    expect(card(html, "HT-1")).toContain('<span class="take-tag"><span class="d" aria-hidden="true"></span>Waits for your Take</span>');
    expect(card(html, "HT-2")).toContain('<span class="who-tag">Taken by Ana on PC</span>');
    expect(card(html, "HT-2")).not.toMatch(/class="card waits"/);
    expect(text(card(html, "GFW-?"))).toContain("Numbered once sent");
    // without tags (Teams off, or a card of this computer only): none of them
    expect(board(cards)).not.toMatch(/take-tag|who-tag|card waits/);
  });

  it("a viewer's shared card (criterion 4) doesn't drag and has no checkbox; your own card beside it has both", () => {
    const locked = card(html, "KL-4");
    const own = card(html, "OWN-1");
    expect(own).toContain('type="checkbox"');
    expect(own).toContain('aria-disabled="false"');
    expect(locked).not.toContain('type="checkbox"');
    expect(locked).toContain('aria-disabled="true"');
  });

  it("Move all leaves a viewer's cards out: a column of only theirs has none", () => {
    const moveAll = (x: string) => buttons(x).filter((b) => b.attrs.includes('aria-label="Move all to Done"')).length;
    expect(moveAll(board([cards[4]!]))).toBe(1);
    expect(moveAll(board([cards[3]!], new Set(["d"])))).toBe(0);
  });
});

// ---- the card's Properties ----

describe("a shared card's Properties", () => {
  const people = [] as never[];
  const props = (claimed: CardClaim | null | undefined, readOnly = false, you: string | null = null) => renderToStaticMarkup(
    <Properties task={task({ assigneeId: "m-ana", assigneeName: "Ana Ruiz", projectName: "Hersir" } as Partial<Task>)} team={team} people={people}
      onError={() => {}} onClose={() => {}} readOnly={readOnly} teams={{ workspace: "Yotech", members, claim: claimed, you }} />);
  const menu = (html: string, label: string) => {
    const at = html.indexOf(`<span class="k">${label}</span>`);
    const end = html.indexOf('<div class="prop-row', at + 1);
    return html.slice(at, end < 0 ? undefined : end);
  };

  it("Taken by, Nobody yet, and the Workspace", () => {
    expect(text(props(claim()))).toContain("Taken by Ben Smit on MacBook");
    expect(text(props(claim({ isYours: true, deviceName: "PC" })))).toContain("Taken by you on PC");
    expect(text(props(null))).toContain("Taken by Nobody yet");
    expect(text(props(undefined))).not.toContain("Taken by");
    expect(text(props(null))).toContain("Workspace Yotech");
  });

  it("the assignee picker lists the workspace's members (never agents), you marked, a viewer disabled with why, and the hint", () => {
    const m = menu(props(null), "Assignee");
    expect(text(m)).toContain("Yotech's members");
    expect(text(m)).toContain("Ana Ruiz Owner");
    expect(text(m)).toContain("Jeffrey (you) Member");
    expect(text(m)).toContain("Cas Viewer: can't take cards");
    expect(text(m)).toContain("A card you give someone waits for their Take.");
    const opts = buttons(m);
    expect(opts.find((b) => b.label.includes("Cas Viewer"))!.attrs).toContain("disabled");
    expect(opts.find((b) => b.label.includes("Jeffrey (you)"))!.attrs).not.toContain("disabled");
    expect(opts.map((b) => b.label)).toContain("Unassigned");
  });

  it("on the web, Assign to me shows for a member whose card it isn't", () => {
    expect(buttons(props(null, false, "m-you")).map((b) => b.label)).toContain("Assign to me");
    expect(buttons(props(null, false, null)).map((b) => b.label)).not.toContain("Assign to me");
  });

  it("read-only (a viewer, criterion 4): the values show and nothing opens a picker or writes", () => {
    const html = props(claim(), true, "m-you");
    expect(html).not.toContain("menu-open");
    expect(html).not.toContain('role="button"');
    // only the project's link is a link; no value is editable
    expect([...html.matchAll(/class="v editable"/g)].length).toBe(1);
    expect(html).toContain('<a class="v editable" href="#/project/p-ht"');
    expect(buttons(html).map((b) => b.label)).toEqual([""]); // only Close properties, an icon
    expect(text(html)).toContain("Assignee AR Ana Ruiz");
    expect(text(html)).toContain("Taken by Ben Smit on MacBook");
  });
});
