// HT-171 QA: each state of HT-134's design (design/teams/README.md) that HT-142 left and HT-171 builds, rendered to HTML
// on the server as TeamsScreens.test.tsx does, with the Teams store (lib/useTeams) replaced by a fixture:
// - Open on this computer's "Starts cards by itself" (TD15): a box on each column here, ticked and enabled only where it
//   works (a column that takes agents, with an agent picked and a next column), and what Open sends (`auto`);
// - a teammate's run on the card page (TD22; TW44 on app.hersir.dev): "Frontend Agent for Ben Smit is working · 12 min"
//   with the teal dot, "Taken by Ben Smit on MacBook · Claude Code, Opus 5.5" and where its log is; without a run going,
//   "Taken by Ben Smit on MacBook";
// - "Assigned to you by Ana Ruiz" where a card waits for your Take (TD21), from the card's activity, gold;
// - the notices: the card deleted while you wrote (TC02), a comment that looks like a secret (TC05), you were removed
//   (TC06), you became a viewer (TC07). The store's side of them is src/lib/useTeams.ht171.test.tsx.
import { describe, expect, it, vi, beforeEach } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ReactElement, ReactNode } from "react";
import type { CardClaim, ChangeEntry, OutboxEntry, RunSummary, Task, Team, Workspace, WorkspaceMember, WorkspaceProject } from "../../types";

const h = vi.hoisted(() => ({
  state: null as unknown,
  claim: undefined as unknown,
  members: null as unknown,
  team: null as unknown,
  live: [] as { taskId: string; agentId: string; runId: string }[],
  /** useState's first values, in order, for the next render (the server never runs a click or an effect). */
  queue: [] as unknown[],
  /** Calling a component as a function, outside React: every hook answers here (a click's handler can then be called). */
  direct: false,
  sets: [] as { at: number; value: unknown }[],
  opened: [] as unknown[][],
  dropped: [] as string[],
}));

vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    if (h.direct) {
      const at = h.sets.length;
      const v = h.queue.length ? h.queue.shift() : typeof init === "function" ? (init as () => unknown)() : init;
      h.sets.push({ at, value: v });
      return [v, (x: unknown) => { h.sets[at]!.value = typeof x === "function" ? (x as (p: unknown) => unknown)(h.sets[at]!.value) : x; }];
    }
    return h.queue.length ? [h.queue.shift(), () => {}] : R.useState(init);
  }) as typeof R.useState;
  const useMemo = ((f: () => unknown, d: unknown[]) => (h.direct ? f() : R.useMemo(f, d))) as typeof R.useMemo;
  const useEffect = ((f: () => void, d?: unknown[]) => (h.direct ? undefined : R.useEffect(f, d))) as typeof R.useEffect;
  const useRef = ((v: unknown) => (h.direct ? { current: v } : R.useRef(v))) as typeof R.useRef;
  const over = { useState, useMemo, useEffect, useRef };
  return { ...R, ...over, default: { ...R, ...over } };
});
vi.mock("../../lib/useTeams", async (orig) => ({
  ...(await orig<object>()),
  useTeams: () => h.state,
  useClaim: () => h.claim,
  useMembers: () => h.members,
  refreshClaim: () => {},
  refreshTeams: () => {},
}));
vi.mock("../../lib/useLiveRuns", () => ({ useLiveRuns: () => h.live }));
vi.mock("../../lib/useData", () => ({
  useData: (f: () => unknown) => ({ data: String(f).includes("getTeam") ? h.team : [], error: null, loading: false, reload: () => {} }),
}));
vi.mock("../../lib/drawers", () => ({ useDrawer: () => () => {} }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: () => Promise.resolve(null) }));
vi.mock("../RunPanel", () => ({ RunPanel: () => <div className="run-panel-stub">The usual Agent run</div> }));
vi.mock("../../api", () => {
  const never = () => new Promise(() => {});
  return { suggestAgent: never, takeCard: never, releaseCard: never, cardRunSummaries: never, onRowsChanged: never, checkRepo: never, getTeam: never,
    listProjects: never,
    openSharedProject: (...args: unknown[]) => { h.opened.push(args); return new Promise(() => {}); },
    outboxDrop: (id: string) => { h.dropped.push(id); return new Promise(() => {}); } };
});

const { SharedRun, HeldElsewhere, assigner, teammateRun } = await import("./SharedRun");
const { OpenSharedProject, mayStartItself } = await import("./OpenSharedProject");
const { CardGone, SecretComment } = await import("./CardNotices");
const { TeamsNotices } = await import("./TeamsNotices");
const words = await import("../../lib/teams");

// ---- the fixture ----

const yotech: Workspace = { id: "ws-y", name: "Yotech", role: "member", memberId: "m-you", openHere: true };
const members: WorkspaceMember[] = [
  { memberId: "m-ana", actorId: "m-ana", name: "Ana Ruiz", role: "owner", isYou: false },
  { memberId: "m-you", actorId: "m-you", name: "Jeffrey", role: "member", isYou: true },
];
const base = () => ({
  workspaces: [yotech], shared: [{ projectId: "p-ht", workspaceId: "ws-y", mode: "copy" }], outbox: [] as OutboxEntry[], cloud: "ok", error: null,
  members: new Map([["ws-y", members]]), projects: new Map(), claims: new Map(), you: "you-here", notices: [] as unknown[],
});
const st = () => h.state as ReturnType<typeof base>;

const task = (over: Partial<Task> = {}): Task => ({
  id: "t-12", identifier: "GFW-12", projectId: "p-ht", title: "Sign-in page", descriptionMd: "", acceptanceMd: "", stateId: "s-todo", stateName: "To do",
  stateCategory: "ready", priority: 0, labels: [], hold: null, holdReason: null, bounceCount: 0, failCount: 0, sortKey: "a1", testing: true, createdAt: 0,
  updatedAt: 0, byHand: false, screenshots: null, ...over,
} as Task);
const team = { id: "team", name: "My team", labels: [], branches: [], members: [], states: [] } as unknown as Team;
const of = { workspace: yotech, mode: "copy" as const };
const claim = (over: Partial<CardClaim> = {}): CardClaim => ({ taskId: "t-12", memberId: "m-ben", memberName: "Ben Smit", deviceName: "MacBook",
  expiresAt: Date.now() + 60_000, isYours: false, ...over });
const summary = (over: Partial<RunSummary> = {}): RunSummary => ({ runId: "r-1", taskId: "t-12", agentName: "Frontend Agent", agentRole: "frontend",
  memberId: "m-ben", computerName: "MacBook", cli: "claude_code", model: "claude-opus-5-5", startedAt: Date.now() - 12.5 * 60_000, endedAt: null,
  status: "running", outcome: null, summary: null, branch: "hersir/gfw-12-sign-in", ...over });

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();
const buttons = (html: string) => [...html.matchAll(/<button\b([^>]*)>(.*?)<\/button>/g)].map((m) => ({ attrs: m[1]!, label: text(m[2]!) }));

beforeEach(() => {
  h.state = base();
  h.claim = undefined;
  h.members = members;
  h.team = null;
  h.live = [];
  h.queue = [];
  h.direct = false;
  h.sets = [];
  h.opened = [];
  h.dropped = [];
});

// ---- Starts cards by itself (TD15) ----

describe("Open on this computer: Starts cards by itself (TD15)", () => {
  const cols = [
    { id: "s-back", name: "Backlog", category: "backlog", nextStateId: "s-todo" },
    { id: "s-todo", name: "To do", category: "ready", nextStateId: "s-doing" },
    { id: "s-doing", name: "In progress", category: "in_progress", nextStateId: "s-test" },
    { id: "s-test", name: "Testing", category: "testing", nextStateId: null },
    { id: "s-rev", name: "Review", category: "review", nextStateId: "s-done" },
    { id: "s-done", name: "Done", category: "done", nextStateId: null },
  ];
  const project: WorkspaceProject = { workspaceId: "ws-y", projectId: "p-gfw", key: "GFW", name: "Groene Fiets webshop", color: null,
    repoUrl: "https://github.com/groene-fiets/webshop.git", defaultBranch: "main", columns: cols, here: false, keyTaken: null };
  const agents = { members: [{ actorId: "a-fe", name: "Frontend Agent", kind: "agent", status: "active" }], states: [] };
  /** The row of a column, as drawn. */
  const row = (html: string, name: string) => {
    const at = html.indexOf(`<b>${name}</b>`);
    return html.slice(at, html.indexOf('<div class="ws-row"', at) < 0 ? html.indexOf("</div></div>", at) : html.indexOf('<div class="ws-row"', at));
  };
  const box = (r: string) => /<input type="checkbox"([^>]*)>/.exec(r)?.[1] ?? "";

  it("mayStartItself: a column that takes agents and has a next column", () => {
    expect(cols.filter(mayStartItself).map((c) => c.name)).toEqual(["To do", "In progress"]);
  });

  it("each column here has the box; it is on only where it works, and ticked as you set it", () => {
    h.team = agents;
    // folder, clone, picks, auto, busy, err
    h.queue = ["", null, { "s-back": "a-fe", "s-todo": "a-fe", "s-test": "a-fe", "s-rev": "a-fe" },
      { "s-back": true, "s-todo": true, "s-doing": true, "s-test": true, "s-rev": true }, false, null];
    const html = renderToStaticMarkup(<OpenSharedProject project={project} workspace={yotech} onClose={() => {}} />);
    expect(text(html)).toContain("Its columns here");
    expect(text(html)).toContain(words.OPEN_PROJECT_COLUMNS_HINT);
    // Done starts nothing: not offered
    expect(html).not.toContain("<b>Done</b>");
    expect(html.match(/Starts cards by itself<\/label>/g)).toHaveLength(5);
    expect(html).toContain('aria-label="To do: Starts cards by itself"');
    // To do: an agent and a next column: on, ticked
    expect(box(row(html, "To do"))).not.toContain("disabled");
    expect(box(row(html, "To do"))).toContain("checked");
    expect(row(html, "To do")).toContain('class="check"');
    // In progress: no agent picked; Testing: no next column; Backlog and Review take no agents: off, not ticked
    for (const name of ["In progress", "Testing", "Backlog", "Review"]) {
      expect(box(row(html, name)), name).toContain("disabled");
      expect(box(row(html, name)), name).not.toContain("checked");
      expect(row(html, name), name).toContain('class="check off"');
    }
  });

  it("Open sends the ticked columns that may start cards by themselves as `auto`, and every column's agent", () => {
    h.team = agents;
    h.direct = true;
    h.queue = ["/home/me/webshop", null, { "s-todo": "a-fe", "s-doing": "a-fe", "s-test": "a-fe", "s-rev": "a-fe" },
      { "s-todo": true, "s-doing": false, "s-test": true, "s-rev": true }, false, null];
    const tree = OpenSharedProject({ project: { ...project, repoUrl: null }, workspace: yotech, onClose: () => {} }) as ReactElement;
    const open = find(tree, (e) => e.type === "button" && textOf(e) === "Open")!;
    (open.props as { onClick: () => void }).onClick();
    expect(h.opened).toEqual([["ws-y", "p-gfw", "/home/me/webshop",
      { "s-back": [], "s-todo": ["a-fe"], "s-doing": ["a-fe"], "s-test": ["a-fe"], "s-rev": ["a-fe"] }, ["s-todo"]]]);
  });

  it("picking an agent from Nobody ticks the box where it works; Nobody unticks it", () => {
    h.team = agents;
    h.direct = true;
    h.queue = ["", null, { "s-todo": "", "s-doing": "a-fe" }, { "s-todo": false, "s-doing": true }, false, null];
    const tree = OpenSharedProject({ project, workspace: yotech, onClose: () => {} }) as ReactElement;
    const select = (name: string) => find(tree, (e) => e.type === "select" && (e.props as { "aria-label"?: string })["aria-label"] === `Agent on ${name}`)!;
    const autoState = () => h.sets[3]!.value as Record<string, boolean>;
    (select("To do").props as { onChange: (e: unknown) => void }).onChange({ target: { value: "a-fe" } });
    expect(autoState()["s-todo"]).toBe(true);
    (select("In progress").props as { onChange: (e: unknown) => void }).onChange({ target: { value: "" } });
    expect(autoState()["s-doing"]).toBe(false);
    // Backlog takes no agents: an agent picked there doesn't tick it
    (select("Backlog").props as { onChange: (e: unknown) => void }).onChange({ target: { value: "a-fe" } });
    expect(autoState()["s-back"]).toBeUndefined();
  });
});

/** The first element in a tree (host elements and their children; components aren't called) that `ok` picks. */
function find(node: ReactNode, ok: (e: ReactElement) => boolean): ReactElement | null {
  if (Array.isArray(node)) { for (const n of node) { const f = find(n, ok); if (f) return f; } return null; }
  if (!node || typeof node !== "object" || !("props" in node)) return null;
  const e = node as ReactElement;
  if (ok(e)) return e;
  return find((e.props as { children?: ReactNode }).children, ok);
}
function textOf(node: ReactNode): string {
  if (Array.isArray(node)) return node.map(textOf).join("");
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (!node || typeof node !== "object" || !("props" in node)) return "";
  return textOf(((node as ReactElement).props as { children?: ReactNode }).children);
}

// ---- a teammate's run (TD22) ----

describe("a teammate's run on the card page (TD22, HeldElsewhere)", () => {
  it("while Ben's run goes: Frontend Agent for Ben Smit is working · 12 min, the teal dot, Taken by Ben Smit on MacBook · Claude Code, Opus 5.5", () => {
    const html = renderToStaticMarkup(<HeldElsewhere claim={claim()} runs={[summary()]} line="Your agents leave it." />);
    expect(text(html)).toContain("Frontend Agent for Ben Smit is working · 12 min Taken by Ben Smit on MacBook · Claude Code, Opus 5.5");
    expect(text(html)).toContain("The run's log, the worktree and the editor are on Ben's MacBook.");
    expect(html).toContain('<span class="pulse" aria-hidden="true">');
    expect(html).not.toContain("needs");
    expect(buttons(html)).toEqual([]);
  });

  it("without a run going (ended, or another member's): Taken by Ben Smit on MacBook, no teal dot", () => {
    for (const runs of [[], [summary({ status: "done", endedAt: Date.now() })], [summary({ memberId: "m-ana", computerName: "PC" })]]) {
      const html = renderToStaticMarkup(<HeldElsewhere claim={claim()} runs={runs} line="Your agents leave it. Ask Ben in a comment if you want it back." />);
      expect(text(html)).toContain("Taken by Ben Smit on MacBook Your agents leave it. Ask Ben in a comment if you want it back.");
      expect(text(html)).not.toContain("is working");
      expect(html).not.toContain("pulse");
    }
  });

  it("teammateRun: a going run of the holder (queued and waiting for approval too); one without a member counts by its computer", () => {
    for (const status of ["running", "queued", "waiting_approval"]) expect(teammateRun([summary({ status })], claim())?.runId).toBe("r-1");
    expect(teammateRun([summary({ memberId: null })], claim())?.runId).toBe("r-1");
    expect(teammateRun([summary({ memberId: null, computerName: "PC" })], claim())).toBeNull();
    expect(teammateRun([summary({ status: "failed" })], claim())).toBeNull();
  });

  it("the CLI and model as people say them; none known: the line ends at the computer; an hour reads 1 h", () => {
    const say = (r: Partial<RunSummary>) => text(renderToStaticMarkup(<HeldElsewhere claim={claim()} runs={[summary(r)]} />));
    expect(say({ cli: "codex", model: "gpt-5" })).toContain("Taken by Ben Smit on MacBook · Codex, gpt-5");
    expect(say({ cli: null, model: null })).toContain("is working · 12 min Taken by Ben Smit on MacBook The run's log");
    expect(say({ startedAt: Date.now() - 61 * 60_000 })).toContain("Frontend Agent for Ben Smit is working · 1 h");
  });

  it("SharedRun shows it for a card another member holds, from the card's run summaries", () => {
    h.claim = claim();
    h.queue = [[summary()], null, false, null]; // the run summaries, err, busy, agent
    const html = renderToStaticMarkup(<SharedRun task={task({ assigneeId: "m-ben" })} team={team} of={of} />);
    expect(text(html)).toContain("Frontend Agent for Ben Smit is working · 12 min Taken by Ben Smit on MacBook · Claude Code, Opus 5.5");
    expect(html).not.toContain("run-panel-stub");
  });
});

// ---- Assigned to you by (TD21) ----

describe("Assigned to you by (TD21)", () => {
  const you = new Set(["m-you", "you-here"]);
  const yourNames = new Set(["Jeffrey"]);
  const change = (actorName: string | null, diff: Record<string, unknown>, table = "tasks"): ChangeEntry => ({ at: 0, actorName, table, op: "update", diff });

  it("assigner: who last set the card's assignee to you", () => {
    expect(assigner([change("Ana Ruiz", { assigneeId: "m-you" })], you, yourNames)).toBe("Ana Ruiz");
    expect(assigner([change("Ben Smit", { assigneeId: "m-ben" }), change("Ana Ruiz", { title: "x" }), change("Ana Ruiz", { assigneeId: "m-you" }),
      change("Ana Ruiz", { title: "y" })], you, yourNames)).toBe("Ana Ruiz");
    // the last assignment is to someone else, or you did it, or nobody is named: not known
    expect(assigner([change("Ana Ruiz", { assigneeId: "m-you" }), change("Ben Smit", { assigneeId: "m-ben" })], you, yourNames)).toBeNull();
    expect(assigner([change("Jeffrey", { assigneeId: "m-you" })], you, yourNames)).toBeNull();
    expect(assigner([change(null, { assigneeId: "m-you" })], you, yourNames)).toBeNull();
    expect(assigner([change("Ana Ruiz", { assigneeId: "m-you" }, "comments")], you, yourNames)).toBeNull();
    expect(assigner(null, you, yourNames)).toBeNull();
  });

  it("assigner: a teammate's change pulled from Hersir Cloud has the column's name, assignee_actor_id", () => {
    expect(assigner([change("Ana Ruiz", { assignee_actor_id: "m-you", title: "Fix login" })], you, yourNames)).toBe("Ana Ruiz");
    // the last pulled assignment went to someone else: not known
    expect(assigner([change("Ana Ruiz", { assignee_actor_id: "m-you" }), change("Ben Smit", { assignee_actor_id: "m-ben" })], you, yourNames)).toBeNull();
    // a change made here after a pulled one counts, whichever key it has
    expect(assigner([change("Ben Smit", { assignee_actor_id: "m-ben" }), change("Ana Ruiz", { assigneeId: "m-you" })], you, yourNames)).toBe("Ana Ruiz");
    // a pulled unassignment (null) is not you
    expect(assigner([change("Ana Ruiz", { assignee_actor_id: "m-you" }), change("Ana Ruiz", { assignee_actor_id: null })], you, yourNames)).toBeNull();
  });

  it("a card a teammate's computer assigned to you says Assigned to you by them, with the gold dot", () => {
    h.claim = null;
    h.queue = [[], null, false, "Frontend Agent"];
    const html = renderToStaticMarkup(<SharedRun task={task({ assigneeId: "m-you" })} team={team} of={of}
      activity={[change("Ana Ruiz", { assignee_actor_id: "m-you" })]} />);
    expect(text(html)).toContain("Assigned to you by Ana Ruiz");
    expect(html).toContain('<span class="d needs" aria-hidden="true">');
  });

  it("a card that waits for your Take says Assigned to you by Ana Ruiz, with the gold dot and the gold Take", () => {
    h.claim = null;
    h.queue = [[], null, false, "Frontend Agent"];
    const html = renderToStaticMarkup(<SharedRun task={task({ assigneeId: "m-you" })} team={team} of={of}
      activity={[change("Ana Ruiz", { assigneeId: "m-you" })]} />);
    expect(text(html)).toContain("Assigned to you by Ana Ruiz Your agents start it on this computer: Frontend Agent, on To do.");
    expect(text(html)).toContain("Nobody runs it before you take it.");
    expect(html).toContain('<span class="d needs" aria-hidden="true">');
    expect(buttons(html).find((b) => b.label === "Take")!.attrs).toContain('class="btn sm take"');
  });

  it("not known who: Assigned to you", () => {
    h.claim = null;
    h.queue = [[], null, false, null];
    const html = renderToStaticMarkup(<SharedRun task={task({ assigneeId: "m-you" })} team={team} of={of} activity={[]} />);
    expect(text(html)).toContain("Assigned to you Your agents start it on this computer once you take it.");
    expect(text(html)).not.toContain("Assigned to you by");
  });

  it("gold only while it waits for your Take: a teammate's card that nobody holds, or one taken, has none", () => {
    h.claim = null;
    h.queue = [[], null, false, null];
    expect(renderToStaticMarkup(<SharedRun task={task({ assigneeId: "m-ana" })} team={team} of={of} />)).not.toContain("needs");
    h.claim = claim();
    h.queue = [[summary()], null, false, null];
    expect(renderToStaticMarkup(<SharedRun task={task({ assigneeId: "m-you" })} team={team} of={of} />)).not.toContain("needs");
  });
});

// ---- the notices ----

const entry = (over: Partial<OutboxEntry> = {}): OutboxEntry => ({ id: "o-1", what: "Changed GFW-12 Sign-in page", at: 0, refused: null, error: null,
  workspaceId: "ws-y", taskId: "t-12", tbl: "tasks", rowId: "t-12", text: null, ...over });

describe("the card deleted while you wrote (TC02, CardGone)", () => {
  it("Hersir Cloud's sentence as its title, the line, Copy my text and your text under it", () => {
    const html = renderToStaticMarkup(<CardGone item={entry({ error: "deleted", refused: "GFW-12 was deleted by Ana Ruiz.", text: "Sign-in page, with Google" })} />);
    expect(html).toContain('aria-label="GFW-12 was deleted by Ana Ruiz"');
    expect(html).toContain('role="alert"');
    expect(text(html)).toContain("GFW-12 was deleted by Ana Ruiz What you wrote is kept below, to copy. An owner or admin can restore the card.");
    expect(buttons(html).map((b) => b.label)).toEqual(["Copy my text"]);
    expect(html).toContain('<pre class="kept-text">Sign-in page, with Google</pre>');
  });

  it("nothing written to copy: no Copy my text", () => {
    const html = renderToStaticMarkup(<CardGone item={entry({ error: "deleted", refused: "GFW-12 was deleted by Ana Ruiz.", text: null })} />);
    expect(buttons(html)).toEqual([]);
    expect(html).not.toContain("kept-text");
  });
});

describe("a comment that looks like a secret (TC05, SecretComment)", () => {
  it("the design's two lines and Keep it here, which drops its change", () => {
    const html = renderToStaticMarkup(<SecretComment item={entry({ id: "o-9", error: "looks_secret", tbl: "comments", rowId: "c-1" })} />);
    expect(text(html)).toBe("This comment looks like it holds a secret, so Hersir didn't share it Edit it, or keep it on this computer: then only you see it. Keep it here");
    expect(html).toContain('role="alert"');
    h.direct = true;
    const tree = SecretComment({ item: entry({ id: "o-9", error: "looks_secret" }) }) as ReactElement;
    const notice = find(tree, (e) => typeof e.type === "function")!;
    const keep = find((notice.props as { actions: ReactNode }).actions, (e) => e.type === "button")!;
    (keep.props as { onClick: () => void }).onClick();
    expect(h.dropped).toEqual(["o-9"]);
  });
});

describe("Teams' notices above the page (TC06, TC07: TeamsNotices)", () => {
  const notices = () => renderToStaticMarkup(<TeamsNotices />);

  it("none: nothing", () => {
    expect(notices()).toBe("");
  });

  it("you were removed from Yotech: the design's words and OK", () => {
    st().notices = [{ id: "n1", kind: "removed", workspace: "Yotech", workspaceId: null }];
    const html = notices();
    expect(text(html)).toBe("You were removed from Yotech Its projects are gone from this computer; your branches and worktrees stay. OK");
    expect(html).toContain('role="alert"');
  });

  it("you became a viewer, with 2 changes waiting: where they are, and Waiting to be sent opens them", () => {
    st().notices = [{ id: "n2", kind: "viewer", workspace: "Yotech", workspaceId: "ws-y" }];
    st().outbox = [entry({ id: "o-1" }), entry({ id: "o-2" }), entry({ id: "o-3", workspaceId: "ws-k" })];
    const html = notices();
    expect(text(html)).toBe("You can only view Yotech's projects now Your 2 waiting changes weren't sent: they are in Waiting to be sent, to copy. Waiting to be sent");
    expect(html).toMatch(/<a class="btn sm" href="[^"]*settings[^"]*cloud[^"]*">Waiting to be sent<\/a>/);
    st().outbox = [entry()];
    expect(text(notices())).toContain("Your waiting change wasn't sent: it is in Waiting to be sent, to copy.");
  });

  it("you became a viewer with nothing waiting: the title and OK", () => {
    st().notices = [{ id: "n2", kind: "viewer", workspace: "Kade Logistics", workspaceId: "ws-k" }];
    expect(text(notices())).toBe("You can only view Kade Logistics' projects now OK");
  });

  it("the design's TC07 line, with who made you a viewer when it is known", () => {
    expect(words.viewerNowLine("Ana Ruiz", 2)).toBe("Ana Ruiz made you a viewer. Your 2 waiting changes weren't sent: they are in Waiting to be sent, to copy.");
  });
});
