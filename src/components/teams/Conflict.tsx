// HT-142 (HT-f; HT-134's TC01; research 3.3): a shared card's description (or acceptance criteria) that Hersir Cloud
// refused because someone changed it while you wrote. It shows where it happened, above the text: Hersir Cloud's sentence
// ("Ana Ruiz changed this while you wrote. Yours is kept."), "Yours is kept below. Pick one; the other is in the card's
// Activity.", both versions side by side, and one choice:
//
// - Keep Ana's: your change is dropped from the outbox (`outboxDrop`); the card keeps the text it has, the server's.
// - Use mine: your text is saved again, on the version the card has now, and the refused change is dropped.
//
// Read again whenever the outbox changes; nothing shows while there is no such refusal.
import { useEffect, useState } from "react";
import { GitMerge } from "lucide-react";
import { cardConflict, outboxDrop, updateTask } from "../../api";
import { CONFLICT_LINE, firstName, possessive } from "../../lib/teams";
import { useTeams } from "../../lib/useTeams";
import type { CardConflict, Task } from "../../types";
import { MarkdownView } from "../MarkdownView";
import { Notice } from "./Notice";

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

/** Who changed it, from Hersir Cloud's sentence ("Ana Ruiz changed this while you wrote."), else null. */
export const conflictBy = (message: string): string | null => /^(.+?) changed (?:this|the)\b/.exec(message.trim())?.[1] ?? null;

/** The card's conflict, read again as the outbox changes. */
export function useCardConflict(taskId: string, shared: boolean): CardConflict | null {
  const { outbox } = useTeams();
  const [c, setC] = useState<CardConflict | null>(null);
  useEffect(() => {
    if (!shared) { setC(null); return; }
    let alive = true;
    cardConflict(taskId).then((x) => { if (alive) setC(x); }).catch(() => { if (alive) setC(null); });
    return () => { alive = false; };
  }, [taskId, shared, outbox]);
  return c;
}

export function ConflictBlock({ task, conflict, label }: { task: Task; conflict: CardConflict; label: string }) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const by = conflictBy(conflict.message);
  const theirs = conflict.field === "acceptanceMd" ? task.acceptanceMd ?? "" : task.descriptionMd;
  const act = (f: () => Promise<unknown>) => {
    setBusy(true);
    setErr(null);
    f().catch((e) => setErr(why(e))).finally(() => setBusy(false));
  };
  const keep = () => act(() => outboxDrop(conflict.id));
  const mine = () => act(async () => {
    await updateTask(task.id, conflict.field === "acceptanceMd" ? { acceptanceMd: conflict.mine } : { descriptionMd: conflict.mine });
    await outboxDrop(conflict.id);
  });
  return (
    <section className="block md-block conflict-block" aria-label={`${label}: two versions`}>
      <Notice icon={GitMerge} role="alert" title={conflict.message} text={CONFLICT_LINE} actions={<>
        <button type="button" className="btn sm" disabled={busy} onClick={keep}>{by ? `Keep ${possessive(firstName(by))}` : "Keep theirs"}</button>
        <button type="button" className="btn sm primary" disabled={busy} onClick={mine}>Use mine</button>
      </>} />
      <div className="conflict">
        <div><h5>{by ? `${possessive(firstName(by))}, now` : "Theirs, now"}</h5><div className="prose"><MarkdownView md={theirs || "_Empty_"} /></div></div>
        <div><h5>Yours</h5><div className="prose"><MarkdownView md={conflict.mine || "_Empty_"} /></div></div>
      </div>
      {err && <p className="error" role="alert" style={{ color: "var(--danger)", marginTop: 8 }}>{err}</p>}
    </section>
  );
}
