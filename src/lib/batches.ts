// HT-112: a batch on the board (HT-111's feature batches). In each lane, the batch's cards there sit together under its
// name and its state, in the batch's order (its QA card last), at the place of its first card in that lane; each of its
// cards names the batch in its quiet line. The state is one short line, with a dot of the board's column kinds:
// "2 of 3 merged into the feature branch", "With QA", "Pull request to main open", "Merged". Pure, so it is tested.
import type { Batch, Task } from "../types";

/** How far a batch is: its cards are being built and merged into the feature branch, its QA card tests the whole, its pull
 *  request into main is open, or that pull request is merged. */
export type BatchStage = "building" | "qa" | "pull" | "merged";

/** A batch as the board shows it: its name, its state in words and its stage, each card's place in it (task id → its place
 *  from 1; the QA card after the last card), and its QA card's id (its title names the batch already). */
export type BoardBatch = {
  id: string; name: string; stage: BatchStage; state: string; order: ReadonlyMap<string, number>; qaTaskId: string | null;
};

/** The column kind whose dot a stage gets (lib/boardCard.ts dotKind): In progress's, Testing's, Review's, Done's. */
export const STAGE_CATEGORY: Readonly<Record<BatchStage, string>> = { building: "in_progress", qa: "testing", pull: "review", merged: "done" };

/** The batch's state: "Merged" once its pull request into main is merged; "2 of 3 merged into the feature branch" while a
 *  card isn't merged there yet (QA's fail sends cards back there too); then "Pull request to main open" when its QA card's
 *  pull request is open, "With QA" while there is a QA card. `qa`: the batch's QA card, when the board has it. */
export function batchState(b: Pick<Batch, "cards" | "qaTaskId" | "mergedAt">, qa?: Pick<Task, "prUrl" | "prState"> | null): { stage: BatchStage; text: string } {
  if (b.mergedAt != null || (qa?.prUrl && qa.prState === "merged")) return { stage: "merged", text: "Merged" };
  const n = b.cards.length;
  const merged = b.cards.filter((c) => c.merged).length;
  if (n === 0) return { stage: "building", text: "No cards" };
  if (merged < n || !b.qaTaskId) return { stage: "building", text: `${merged} of ${n} merged into the feature branch` };
  if (qa?.prUrl && (qa.prState === "open" || qa.prState === "draft")) return { stage: "pull", text: "Pull request to main open" };
  return { stage: "qa", text: "With QA" };
}

/** The batches as the board shows them, by id. `tasks`: the board's cards, where each batch's QA card is found. */
export function boardBatches(batches: readonly Batch[] | null | undefined, tasks: readonly Pick<Task, "id" | "prUrl" | "prState">[]): Map<string, BoardBatch> {
  const out = new Map<string, BoardBatch>();
  if (!batches?.length) return out;
  const byId = new Map(tasks.map((t) => [t.id, t]));
  for (const b of batches) {
    const qa = b.qaTaskId ? byId.get(b.qaTaskId) : undefined;
    const { stage, text } = batchState(b, qa);
    const order = new Map<string, number>();
    for (const c of b.cards) order.set(c.id, c.pos);
    if (b.qaTaskId) order.set(b.qaTaskId, Math.max(0, ...b.cards.map((c) => c.pos)) + 1);
    out.set(b.id, { id: b.id, name: b.name, stage, state: text, order, qaTaskId: b.qaTaskId ?? null });
  }
  return out;
}

/** A lane's cards (ids, in board order) with each batch's cards together: at the place of its first card in the lane, in the
 *  batch's order. Cards in no batch keep their order. `batchOf`: a card's batch, undefined for none. */
export function gatherLane(ids: readonly string[], batchOf: (id: string) => BoardBatch | undefined): string[] {
  const groups = new Map<string, string[]>();
  for (const id of ids) {
    const b = batchOf(id);
    if (b) { const g = groups.get(b.id); g ? g.push(id) : groups.set(b.id, [id]); }
  }
  if (groups.size === 0) return [...ids];
  const out: string[] = [];
  const placed = new Set<string>();
  for (const id of ids) {
    const b = batchOf(id);
    if (!b) { out.push(id); continue; }
    if (placed.has(b.id)) continue;
    placed.add(b.id);
    const g = groups.get(b.id)!;
    // a stable sort: two cards with the same place keep their board order
    out.push(...g.map((x, i) => [x, i] as const)
      .sort((p, q) => (b.order.get(p[0]) ?? Infinity) - (b.order.get(q[0]) ?? Infinity) || p[1] - q[1]).map(([x]) => x));
  }
  return out;
}

/** Every lane's cards with each batch's cards together (`gatherLane`). */
export function gatherBatches(cols: Record<string, string[]>, batchOf: (id: string) => BoardBatch | undefined): Record<string, string[]> {
  const out: Record<string, string[]> = {};
  for (const [k, ids] of Object.entries(cols)) out[k] = gatherLane(ids, batchOf);
  return out;
}

/** A lane's cards (ids, in the order shown) in runs: each run the cards next to each other of one batch, or of none. */
export function laneRuns(ids: readonly string[], batchOf: (id: string) => BoardBatch | undefined): { batch: BoardBatch | null; ids: string[] }[] {
  const out: { batch: BoardBatch | null; ids: string[] }[] = [];
  for (const id of ids) {
    const b = batchOf(id) ?? null;
    const last = out[out.length - 1];
    if (last && (last.batch?.id ?? null) === (b?.id ?? null)) last.ids.push(id);
    else out.push({ batch: b, ids: [id] });
  }
  return out;
}
