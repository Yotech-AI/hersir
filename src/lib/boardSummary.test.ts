// HT-73 QA: what a summary of the boards holds on screen (lib/boardSummary.ts), and how the chat groups it (lib/chat.ts). Pure.
// - The head's counts: "2 running · 1 waits for you · 1 on hold · 3 finished", leaving out the parts that are 0.
// - A row's chip: the column for running and finished cards, "Waits for you" or "On hold" for the others.
// - "and N more projects" with their keys.
// - The summary read from a message's meta (the card's contract): bad rows and empty projects left out, null for any other
//   message.
// - A summary is always a group of its own, never part of the Chief's answer before or after it.
import { describe, expect, it } from "vitest";
import type { ChatMessage } from "../types";
import { BOARD_SUMMARY, isBoardSummary, moreProjects, rowChip, SUMMARY_SHOWN, summaryCounts, summaryOf, type SummaryRow } from "./boardSummary";
import { groupMessages } from "./chat";

const row = (group: SummaryRow["group"], column = "In progress", agent: string | null = null, n = 1): SummaryRow =>
  ({ taskId: `t${n}`, identifier: `HT-${n}`, title: `Card ${n}`, group, column, agent });

describe("the head's counts", () => {
  it("says each group with its count, in the card's order, leaving out the parts that are 0", () => {
    const rows = [row("finished"), row("running"), row("waiting"), row("held"), row("running"), row("finished"), row("finished")];
    expect(summaryCounts(rows)).toBe("2 running · 1 waits for you · 1 on hold · 3 finished");
    expect(summaryCounts([row("held")])).toBe("1 on hold");
    expect(summaryCounts([row("running"), row("finished")])).toBe("1 running · 1 finished");
    expect(summaryCounts([row("waiting"), row("waiting")])).toBe("2 wait for you");
    expect(summaryCounts([])).toBe("");
  });
});

describe("a row's chip", () => {
  it("is the column for a running or finished card, else Waits for you or On hold", () => {
    expect(rowChip(row("running", "In progress"))).toEqual({ text: "In progress", cls: "info" });
    expect(rowChip(row("finished", "Deploy"))).toEqual({ text: "Deploy", cls: "" });
    expect(rowChip(row("finished", "Done"))).toEqual({ text: "Done", cls: "" });
    expect(rowChip(row("waiting", "Review"))).toEqual({ text: "Waits for you", cls: "needs" });
    expect(rowChip(row("held", "To do"))).toEqual({ text: "On hold", cls: "warn" });
  });

  it("uses gold (needs) only for what waits for you, never teal (live)", () => {
    for (const g of ["running", "held", "finished"] as const) expect(rowChip(row(g)).cls).not.toBe("needs");
    for (const g of ["running", "waiting", "held", "finished"] as const) expect(rowChip(row(g)).cls).not.toBe("live");
  });
});

describe("the projects a summary left out", () => {
  it("reads 'and N more projects: AB, CD', one project in the singular, nothing with none", () => {
    expect(moreProjects(["AB", "CD"])).toBe("and 2 more projects: AB, CD");
    expect(moreProjects(["AB"])).toBe("and 1 more project: AB");
    expect(moreProjects([])).toBe("");
  });
});

const msg = (meta: unknown, more: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id: "s1", threadId: "main", role: "agent", bodyMd: "What moved on the boards since 13:45.", createdAt: 1_000, authorName: "Chief",
     meta: meta as ChatMessage["meta"], ...more });

describe("the summary a message holds", () => {
  const META = { kind: "board_summary", since: 900, projects: [
    { id: "p-ht", key: "HT", name: "Hersir trimmed", color: "#4f8cff", rows: [
      { taskId: "t1", identifier: "HT-1", title: "Export invoices", group: "running", column: "In progress", agent: "Backend Agent" },
      { taskId: "t2", identifier: "HT-2", title: "Review me", group: "waiting", column: "Review", agent: null }] },
    { id: "p-ga", key: "GA", name: "Gizai", color: null, rows: [
      { taskId: "t3", identifier: "GA-3", title: "Held", group: "held", column: "To do", agent: null }] }] };

  it("reads the card's contract: since, the projects with their rows, and more", () => {
    expect(summaryOf(msg(META))).toEqual({ since: 900, more: [], projects: [
      { id: "p-ht", key: "HT", name: "Hersir trimmed", color: "#4f8cff", rows: [
        { taskId: "t1", identifier: "HT-1", title: "Export invoices", group: "running", column: "In progress", agent: "Backend Agent" },
        { taskId: "t2", identifier: "HT-2", title: "Review me", group: "waiting", column: "Review", agent: null }] },
      { id: "p-ga", key: "GA", name: "Gizai", color: null, rows: [
        { taskId: "t3", identifier: "GA-3", title: "Held", group: "held", column: "To do", agent: null }] }] });
    expect(summaryOf(msg({ ...META, more: ["AB", "", 3, "CD"] }))!.more).toEqual(["AB", "CD"]);
    expect(isBoardSummary({ kind: BOARD_SUMMARY })).toBe(true);
    expect(isBoardSummary({ kind: "coordinator" })).toBe(false);
    expect(isBoardSummary(null)).toBe(false);
  });

  it("leaves out rows of an unknown group or without an id, and projects without rows; a project without a name shows its key", () => {
    const s = summaryOf(msg({ kind: "board_summary", since: 900, projects: [
      { id: "p1", key: "AB", name: "", rows: [{ identifier: "AB-1", title: "x", group: "stuck", column: "To do" }, { title: "no id", group: "held" },
        { identifier: "AB-2", title: "kept", group: "finished", column: "Done", agent: "" }] },
      { id: "p2", key: "CD", name: "Empty", rows: [] }, null, "junk"] }))!;
    expect(s.projects).toEqual([{ id: "p1", key: "AB", name: "AB", color: null, rows: [
      { taskId: "", identifier: "AB-2", title: "kept", group: "finished", column: "Done", agent: null }] }]);
  });

  it("is null for any other message, and for a summary with no rows", () => {
    expect(summaryOf(msg(null))).toBeNull();
    expect(summaryOf(msg({ kind: "coordinator", project: "HT" }))).toBeNull();
    expect(summaryOf(msg({ kind: "board_summary", since: 1, projects: [] }))).toBeNull();
    expect(summaryOf(msg({ kind: "board_summary", since: 1 }))).toBeNull();
  });

  it("shows 6 rows before Show all", () => {
    expect(SUMMARY_SHOWN).toBe(6);
  });
});

describe("how the chat groups a summary", () => {
  const said = (id: string, role: ChatMessage["role"], at: number, meta?: unknown): ChatMessage =>
    ({ id, threadId: "main", role, bodyMd: id, createdAt: at, authorName: role === "user" ? "You" : "Chief", meta: meta as ChatMessage["meta"] });
  const SUM = { kind: "board_summary", since: 1, projects: [] };

  it("is a group of its own between two answers of the Chief's, also a minute apart", () => {
    const t = new Date("2026-12-12T14:00:00Z").getTime();
    const g = groupMessages([said("you", "user", t), said("answer", "agent", t + 1_000), said("sum", "agent", t + 60_000, SUM),
                             said("later", "agent", t + 120_000)]);
    expect(g.map((x) => [x.items.map((m) => m.id), x.summary ?? false])).toEqual([[["you"], false], [["answer"], false], [["sum"], true], [["later"], false]]);
  });

  it("two summaries in a row are two groups", () => {
    const t = new Date("2026-12-12T14:00:00Z").getTime();
    const g = groupMessages([said("s1", "agent", t, SUM), said("s2", "agent", t + 1_000, SUM)]);
    expect(g.map((x) => x.items.map((m) => m.id))).toEqual([["s1"], ["s2"]]);
    expect(g.every((x) => x.summary === true && x.side === "agent")).toBe(true);
  });
});
