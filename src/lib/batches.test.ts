// HT-112 QA: a batch's state in words and its stage, the batches as the board shows them, and a lane with each batch's
// cards together (at the place of its first card, in the batch's order, its QA card last; other cards keep their order).
import { describe, expect, it } from "vitest";
import type { Batch, BatchCard, Task } from "../types";
import { batchState, boardBatches, gatherBatches, gatherLane, laneRuns, STAGE_CATEGORY, type BoardBatch } from "./batches";

const bc = (n: number, pos: number, merged = false): BatchCard => ({
  id: `t${n}`, identifier: `HT-${n}`, title: `Card ${n}`, column: "To do", category: "ready", pos, merged,
});
const batch = (more: Partial<Batch> = {}): Batch => ({
  id: "b1", projectId: "p1", name: "team-templates", branch: "hersir/batch-team-templates", createdAt: 0,
  cards: [bc(1, 1), bc(2, 2), bc(3, 3)], ...more,
});
type Pr = Pick<Task, "id" | "prUrl" | "prState">;
const pr = (id: string, prState: Task["prState"]): Pr => ({ id, prUrl: "https://github.com/o/r/pull/9", prState });

describe("batchState: the batch's state in one short line (HT-112)", () => {
  it("counts the cards merged into the feature branch while one isn't yet", () => {
    expect(batchState(batch())).toEqual({ stage: "building", text: "0 of 3 merged into the feature branch" });
    expect(batchState(batch({ cards: [bc(1, 1, true), bc(2, 2, true), bc(3, 3)] })))
      .toEqual({ stage: "building", text: "2 of 3 merged into the feature branch" });
  });

  it("still counts when every card is merged but there is no QA card yet", () => {
    expect(batchState(batch({ cards: [bc(1, 1, true), bc(2, 2, true), bc(3, 3, true)] })))
      .toEqual({ stage: "building", text: "3 of 3 merged into the feature branch" });
  });

  it("is With QA once every card is merged and the QA card is made", () => {
    const b = batch({ cards: [bc(1, 1, true), bc(2, 2, true), bc(3, 3, true)], qaTaskId: "qa" });
    expect(batchState(b)).toEqual({ stage: "qa", text: "With QA" });
    expect(batchState(b, null)).toEqual({ stage: "qa", text: "With QA" });
    // a closed pull request isn't an open one
    expect(batchState(b, pr("qa", "closed"))).toEqual({ stage: "qa", text: "With QA" });
  });

  it("is Pull request to main open when the QA card's pull request is open or a draft", () => {
    const b = batch({ cards: [bc(1, 1, true), bc(2, 2, true), bc(3, 3, true)], qaTaskId: "qa" });
    expect(batchState(b, pr("qa", "open"))).toEqual({ stage: "pull", text: "Pull request to main open" });
    expect(batchState(b, pr("qa", "draft"))).toEqual({ stage: "pull", text: "Pull request to main open" });
    // without a pull request's address, no pull request
    expect(batchState(b, { prUrl: null, prState: "open" } as Pr)).toEqual({ stage: "qa", text: "With QA" });
  });

  it("goes back to the count when QA's fail sends a card back (it isn't merged there any more)", () => {
    const b = batch({ cards: [bc(1, 1, true), bc(2, 2, false), bc(3, 3, true)], qaTaskId: "qa" });
    expect(batchState(b, pr("qa", "open"))).toEqual({ stage: "building", text: "2 of 3 merged into the feature branch" });
  });

  it("is Merged once the batch is merged into main, or its QA card's pull request is merged", () => {
    expect(batchState(batch({ mergedAt: 1_700_000_000 }))).toEqual({ stage: "merged", text: "Merged" });
    const b = batch({ cards: [bc(1, 1, true), bc(2, 2, true), bc(3, 3, true)], qaTaskId: "qa" });
    expect(batchState(b, pr("qa", "merged"))).toEqual({ stage: "merged", text: "Merged" });
  });

  it("each stage has the dot of a board column kind", () => {
    expect(STAGE_CATEGORY).toEqual({ building: "in_progress", qa: "testing", pull: "review", merged: "done" });
  });

  it("no state says Inbox, New task or New chat", () => {
    const texts = [
      batchState(batch()).text,
      batchState(batch({ cards: [] })).text,
      batchState(batch({ cards: [bc(1, 1, true)], qaTaskId: "qa" })).text,
      batchState(batch({ cards: [bc(1, 1, true)], qaTaskId: "qa" }), pr("qa", "open")).text,
      batchState(batch({ mergedAt: 1 })).text,
    ];
    for (const t of texts) expect(t).not.toMatch(/inbox|new task|new chat/i);
  });
});

describe("boardBatches: the batches as the board shows them", () => {
  it("is empty without batches", () => {
    expect(boardBatches(null, []).size).toBe(0);
    expect(boardBatches(undefined, []).size).toBe(0);
    expect(boardBatches([], []).size).toBe(0);
  });

  it("gives each batch its name, state, each card's place and its QA card after the last card", () => {
    const b = batch({ cards: [bc(1, 1, true), bc(2, 2, true), bc(3, 3, true)], qaTaskId: "qa" });
    const out = boardBatches([b], [pr("qa", "open"), { id: "t1", prUrl: null, prState: null } as unknown as Pr]);
    const v = out.get("b1")!;
    expect(v.name).toBe("team-templates");
    expect(v.stage).toBe("pull");
    expect(v.state).toBe("Pull request to main open");
    expect(v.qaTaskId).toBe("qa");
    expect([...v.order.entries()]).toEqual([["t1", 1], ["t2", 2], ["t3", 3], ["qa", 4]]);
  });

  it("finds the QA card's pull request among the board's cards, and without the card it is With QA", () => {
    const b = batch({ cards: [bc(1, 1, true), bc(2, 2, true), bc(3, 3, true)], qaTaskId: "qa" });
    expect(boardBatches([b], []).get("b1")!.state).toBe("With QA");
    expect(boardBatches([b], [pr("qa", "merged")]).get("b1")!.state).toBe("Merged");
  });

  it("keeps several batches apart", () => {
    const out = boardBatches([batch(), batch({ id: "b2", name: "search", cards: [bc(7, 1, true)] })], []);
    expect([...out.keys()]).toEqual(["b1", "b2"]);
    expect(out.get("b2")!.state).toBe("1 of 1 merged into the feature branch");
  });
});

describe("gatherLane and laneRuns: a batch's cards together in a lane", () => {
  const bb = (id: string, order: [string, number][], qa: string | null = null): BoardBatch =>
    ({ id, name: id, stage: "building", state: "", order: new Map(order), qaTaskId: qa });
  const A = bb("A", [["a1", 1], ["a2", 2], ["a3", 3], ["aq", 4]], "aq");
  const B = bb("B", [["b1", 1], ["b2", 2]]);
  const of: Record<string, BoardBatch> = { a1: A, a2: A, a3: A, aq: A, b1: B, b2: B };
  const batchOf = (id: string) => of[id];

  it("leaves a lane without batch cards as it is", () => {
    expect(gatherLane(["x", "y", "z"], batchOf)).toEqual(["x", "y", "z"]);
  });

  it("puts a batch's cards at the place of its first card, in the batch's order; other cards keep theirs", () => {
    expect(gatherLane(["x", "a3", "y", "a1", "z", "a2"], batchOf)).toEqual(["x", "a1", "a2", "a3", "y", "z"]);
  });

  it("puts the QA card last, and keeps two batches apart", () => {
    expect(gatherLane(["b2", "aq", "x", "a2", "b1"], batchOf)).toEqual(["b1", "b2", "a2", "aq", "x"]);
  });

  it("keeps the board's order for a card the batch doesn't place", () => {
    const C = bb("C", [["c2", 1]]);
    const ofC = (id: string) => (id.startsWith("c") ? C : undefined);
    expect(gatherLane(["c9", "c2", "c8"], ofC)).toEqual(["c2", "c9", "c8"]);
  });

  it("gathers every lane", () => {
    expect(gatherBatches({ todo: ["a2", "x", "a1"], prog: ["a3", "b2", "b1"] }, batchOf))
      .toEqual({ todo: ["a1", "a2", "x"], prog: ["a3", "b1", "b2"] });
  });

  it("splits a lane in runs of one batch or of none", () => {
    const runs = laneRuns(["x", "a1", "a2", "y", "z", "b1", "a3"], batchOf);
    expect(runs.map((r) => [r.batch?.id ?? null, r.ids])).toEqual([
      [null, ["x"]], ["A", ["a1", "a2"]], [null, ["y", "z"]], ["B", ["b1"]], ["A", ["a3"]],
    ]);
    expect(laneRuns([], batchOf)).toEqual([]);
  });
});
