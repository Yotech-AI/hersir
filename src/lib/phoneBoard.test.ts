// HT-153 QA (design/pwa-2/README.md, *The screens* → "The board is read-only first"; Figma Giz-AI B1 and B2): the words of
// the board and a card's page on a phone (lib/phoneBoard.ts), word for word as the card gives them, and the pure helpers
// that pick the project and the column a board opens at.
import { describe, expect, it } from "vitest";
import type { BoardColumn, BoardProject, CardRun } from "./boardSource";
import * as lib from "./phoneBoard";

const NOW = 1_800_000_000_000;
const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

const project = (id: string, o: Partial<BoardProject> = {}): BoardProject =>
  ({ id, key: id.toUpperCase(), name: `Project ${id}`, teamId: null, openCards: 0, active: true, updatedAt: 0, ...o });
const card = (id: string, o: Partial<BoardColumn["cards"][number]> = {}) => ({ id, identifier: `HT-${id}`, title: id, working: null, onHold: false, ...o });
const column = (id: string, category: string, cards: BoardColumn["cards"] = []): BoardColumn => ({ id, name: id, category, cards });
const run = (o: Partial<CardRun> = {}): CardRun =>
  ({ id: "r1", agent: "Frontend", startedMs: NOW - 12 * MIN, endedMs: null, running: true, result: "live", outcome: "", ...o });

describe("the card's words, word for word", () => {
  it("the board's one line", () => {
    expect(lib.READ_ONLY_LINE).toBe("Read-only on the phone. Ask the Chief to move or change a card.");
  });

  it("a card's page: Column, Agent and Priority; Description, Runs and Comments", () => {
    expect([lib.COLUMN_LABEL, lib.AGENT_LABEL, lib.PRIORITY_LABEL]).toEqual(["Column", "Agent", "Priority"]);
    expect([lib.DESCRIPTION_HEAD, lib.RUNS_HEAD, lib.COMMENTS_HEAD]).toEqual(["Description", "Runs", "Comments"]);
  });

  it("the text box's hint names the card: Ask the Chief about HT-131", () => {
    expect(lib.askAbout("HT-131")).toBe("Ask the Chief about HT-131");
    expect(lib.askAbout("GA-7")).toBe("Ask the Chief about GA-7");
  });

  it("what the text box sends names the card first: About HT-131: …, what was typed trimmed", () => {
    expect(lib.aboutCard("HT-131", "  why is this on hold?\n")).toBe("About HT-131: why is this on hold?");
  });

  it("the working line: Frontend is working · 12 min, without a time or a name while they aren't known", () => {
    expect(lib.workingLine({ agent: "Frontend", sinceMs: NOW - 12 * MIN }, NOW)).toBe("Frontend is working · 12 min");
    expect(lib.workingLine({ agent: "Frontend", sinceMs: NOW - 2 * HOUR }, NOW)).toBe("Frontend is working · 2 h");
    expect(lib.workingLine({ agent: "Frontend", sinceMs: NOW }, NOW)).toBe("Frontend is working · just now");
    expect(lib.workingLine({ agent: "Frontend", sinceMs: null }, NOW)).toBe("Frontend is working");
    expect(lib.workingLine({ agent: "  ", sinceMs: null }, NOW)).toBe("An agent is working");
  });

  it("a run's row: Frontend · started 12 min ago while it works; Frontend · yesterday · ready for testing once it ended", () => {
    expect(lib.runLine(run(), NOW)).toBe("Frontend · started 12 min ago");
    expect(lib.runLine(run({ running: false, endedMs: NOW - DAY - HOUR, result: "success", outcome: "ready for testing" }), NOW))
      .toBe("Frontend · yesterday · ready for testing");
    expect(lib.runLine(run({ running: false, endedMs: NOW - 3 * DAY, outcome: "" }), NOW)).toBe("Frontend · 3 days ago");
    // no end known: when it started
    expect(lib.runLine(run({ running: false, startedMs: NOW - 5 * MIN, endedMs: null, outcome: "stopped" }), NOW)).toBe("Frontend · 5 min ago · stopped");
    expect(lib.runLine(run({ agent: "" }), NOW)).toBe("An agent · started 12 min ago");
  });

  it("a comment's head: QA · 1 h ago", () => {
    expect(lib.commentHead("QA", NOW - HOUR, NOW)).toBe("QA · 1 h ago");
    expect(lib.commentHead(" ", NOW, NOW)).toBe("Someone · just now");
  });

  it("how long ago: just now, N min ago, N h ago, yesterday, N days ago", () => {
    expect([0, 12 * MIN, HOUR, DAY, 2 * DAY].map((d) => lib.ago(NOW - d, NOW))).toEqual(["just now", "12 min ago", "1 h ago", "yesterday", "2 days ago"]);
  });

  it("priority by its number, and the agent or None", () => {
    expect([0, 1, 2, 3, 4, 9].map(lib.priorityName)).toEqual(["None", "Urgent", "High", "Medium", "Low", "None"]);
    expect(lib.agentName("Frontend")).toBe("Frontend");
    expect(lib.agentName(null)).toBe("None");
    expect(lib.agentName("  ")).toBe("None");
  });

  it("empty states and the picker's counts", () => {
    expect(lib.emptyColumn("To do")).toBe("No cards in To do.");
    expect(lib.noProjects("PC")).toBe("No projects on PC yet.");
    expect(lib.noProjects(null)).toBe("No projects on your computer yet.");
    expect([0, 1, 4].map(lib.openCards)).toEqual(["No open cards", "1 open card", "4 open cards"]);
    expect([lib.NO_RUNS, lib.NO_COMMENTS, lib.NO_DESCRIPTION]).toEqual(["No runs yet.", "No comments yet.", "No description."]);
  });

  it("no word the plan retired", () => {
    const all = (Object.values(lib) as unknown[]).filter((v): v is string => typeof v === "string").join(" ");
    expect(all).not.toMatch(/Inbox|New task|New chat/);
  });
});

describe("the column a board opens at (firstColumn)", () => {
  const cols = [
    column("backlog", "backlog", [card("1")]),
    column("todo", "unstarted"),
    column("doing", "started", [card("2")]),
    column("testing", "started", [card("3", { working: { agent: "QA", sinceMs: null } })]),
  ];

  it("the one picked last, when it is still there", () => {
    expect(lib.firstColumn(cols, "todo")).toBe("todo");
    expect(lib.firstColumn(cols, "gone")).toBe("testing");
  });

  it("else the one an agent works in, else a started one with cards, else one with cards, else the first", () => {
    expect(lib.firstColumn(cols)).toBe("testing");
    expect(lib.firstColumn(cols.slice(0, 3))).toBe("doing");
    expect(lib.firstColumn(cols.slice(0, 2))).toBe("backlog");
    expect(lib.firstColumn([column("a", "backlog"), column("b", "started")])).toBe("a");
    expect(lib.firstColumn([])).toBeNull();
  });
});

describe("the projects in the picker and the one a board opens at", () => {
  const all = [
    project("old", { updatedAt: 1 }),
    project("new", { updatedAt: 3 }),
    project("paused", { updatedAt: 9, active: false }),
  ];

  it("the active ones, newest work first; the current one too when it isn't active", () => {
    expect(lib.pickerProjects(all).map((p) => p.id)).toEqual(["new", "old"]);
    expect(lib.pickerProjects(all, "paused").map((p) => p.id)).toEqual(["paused", "new", "old"]);
  });

  it("every project when none is active", () => {
    expect(lib.pickerProjects([project("a", { active: false, updatedAt: 1 }), project("b", { active: false, updatedAt: 2 })]).map((p) => p.id))
      .toEqual(["b", "a"]);
  });

  it("the address's project when it is there, else the first in the picker; none without projects", () => {
    expect(lib.firstProject(all, "old")?.id).toBe("old");
    expect(lib.firstProject(all, "paused")?.id).toBe("paused");
    expect(lib.firstProject(all, "nope")?.id).toBe("new");
    expect(lib.firstProject(all)?.id).toBe("new");
    expect(lib.firstProject([])).toBeNull();
  });
});
