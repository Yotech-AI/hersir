// HT-74: the dot right after a card's id, on the board's cards and in the List view's rows. Green (--live) while an agent
// works on the card, orange (--needs) while it is on hold; it doesn't pulse. Its words come from lib/boardCard.ts workDot.
import type { Task } from "../types";
import { workDot } from "../lib/boardCard";

export function WorkDot({ task, working }: { task: Pick<Task, "hold" | "holdReason">; working?: string | null }) {
  const dot = workDot(task, working);
  if (!dot) return null;
  return <span className={`work-dot ${dot.kind}`} role="img" aria-label={dot.label} title={dot.label} />;
}
