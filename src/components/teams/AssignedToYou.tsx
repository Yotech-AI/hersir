// HT-142 (HT-f; HT-134's TD30): in Waiting for you, the shared cards someone assigned to you that nobody has taken yet: one
// block per workspace, "Assigned to you" with "2 cards in Yotech", a row per card (its title, opening it beside the chat;
// under it its number and column) and Take, gold: the card waits for your Take. Take claims it here (takeCard), and the
// row leaves once the claim is this computer's. Only with TEAMS_ON, on the desktop, and only where your role writes. Which
// cards wait is lib/useTeams' useWaitingTakes, which the chat reads, so Waiting for you knows whether anything waits.
import { useState } from "react";
import { Hand } from "lucide-react";
import { takeCard } from "../../api";
import { openCardTab } from "../../lib/chatSide";
import { refreshClaim, type WaitingTakes } from "../../lib/useTeams";
import type { Task } from "../../types";

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

/** The blocks, one per workspace (`groups`, from useWaitingTakes in lib/useTeams). Loaded with import() from Waiting for
 *  you, so the start files don't carry it. */
export function AssignedToYou({ groups }: { groups: WaitingTakes }) {
  return <>{groups.map((g) => <TakeBlock key={g.workspace} workspace={g.workspace} cards={g.cards} />)}</>;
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
