// HT-142 (HT-f; HT-134's TD30): in Waiting for you, the shared cards someone assigned to you that nobody has taken yet: one
// block per workspace, "Assigned to you" with "2 cards in Yotech", a row per card (its title, opening it beside the chat;
// under it its number and column) and Take, gold: the card waits for your Take. Take claims it here (takeCard), and the
// row leaves once the claim is this computer's. Only with TEAMS_ON, on the desktop, and only where your role writes.
import { useMemo, useState } from "react";
import { Hand } from "lucide-react";
import { listTasks, takeCard } from "../../api";
import { mayWrite } from "../../lib/teams";
import { openCardTab } from "../../lib/chatSide";
import { refreshClaim, teamsHere, useClaims, useTeams, youIn } from "../../lib/useTeams";
import { useData } from "../../lib/useData";
import type { Task } from "../../types";

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

/** The cards waiting for your Take, by workspace. */
function useWaitingTakes(): { workspace: string; cards: Task[] }[] {
  const t = useTeams();
  const on = teamsHere() && t.shared.length > 0;
  const tasks = useData(() => (on ? listTasks({ openOnly: true }) : Promise.resolve([] as Task[])), [on]);
  const mine = useMemo(() => (tasks.data ?? []).filter((x) => {
    const s = x.projectId ? t.shared.find((p) => p.projectId === x.projectId) : undefined;
    const w = s && t.workspaces?.find((y) => y.id === s.workspaceId);
    return !!w && mayWrite(w.role) && !!x.assigneeId && youIn(t, w.id).has(x.assigneeId) && x.stateCategory !== "done" && x.stateCategory !== "cancelled";
  }), [tasks.data, t]);
  const claims = useClaims(mine.map((x) => x.id), mine.length > 0);
  return useMemo(() => {
    const out = new Map<string, Task[]>();
    for (const x of mine) {
      if (claims.get(x.id) !== null) continue; // unknown yet, or someone holds it
      const ws = t.workspaces?.find((y) => y.id === t.shared.find((p) => p.projectId === x.projectId)?.workspaceId)?.name ?? "";
      out.set(ws, [...(out.get(ws) ?? []), x]);
    }
    return [...out].map(([workspace, cards]) => ({ workspace, cards }));
  }, [mine, claims, t]);
}

/** The blocks; `title`: Waiting for you's heading too, when nothing else waits there. */
export function AssignedToYou({ title }: { title?: boolean }) {
  const groups = useWaitingTakes();
  if (groups.length === 0) return null;
  const blocks = groups.map((g) => <TakeBlock key={g.workspace} workspace={g.workspace} cards={g.cards} />);
  return title ? <section className="waiting-for-you" aria-label="Waiting for you"><h3 className="wf-title">Waiting for you</h3>{blocks}</section> : <>{blocks}</>;
}

function TakeBlock({ workspace, cards }: { workspace: string; cards: Task[] }) {
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const take = (id: string) => {
    setBusy(id);
    setErr(null);
    takeCard(id).catch((e) => setErr(why(e))).finally(() => { refreshClaim(id); setBusy(null); });
  };
  return (
    <section className="waiting-block wf-takes" aria-label={`Assigned to you in ${workspace}`}>
      <div className="wf-head">
        <span className="d needs" aria-hidden="true" style={{ width: 8, height: 8, borderRadius: "50%", flex: "none" }} />
        <b>Assigned to you<span className="wf-head-count">{cards.length === 1 ? `1 card in ${workspace}` : `${cards.length} cards in ${workspace}`}</span></b>
      </div>
      <div className="ws-rows">
        {cards.map((c) => (
          <div className="ws-row" key={c.id}>
            <div className="grow">
              <button type="button" className="link" style={{ textAlign: "left", fontWeight: 500, color: "var(--text)" }} onClick={() => openCardTab(c.identifier)}>{c.title}</button>
              <span><span className="mono">{c.identifier}</span> · {c.stateName}</span>
            </div>
            <button type="button" className="btn sm take" disabled={busy === c.id} onClick={() => take(c.id)}><Hand className="icon" />Take</button>
          </div>
        ))}
      </div>
      {err && <p className="error" role="alert" style={{ color: "var(--danger)" }}>{err}</p>}
    </section>
  );
}
