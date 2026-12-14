// HT-42: the board's running cards, each with its live run's CLI, model and start (list_runs of the card, list_clis for the
// CLI's kind), read again when the live runs change; and a clock that ticks each 30 seconds, so "10 min" goes on counting.
import { useEffect, useMemo, useState } from "react";
import { listClis, listRuns } from "../api";
import type { CardRun } from "./boardCard";
import type { CliStatus, LiveRun } from "../types";

/** A card's run as read: its CLI by id (Settings → Coding CLIs). */
type Read = CardRun & { cli?: string | null };

/** A call that fails when made (a stand-in api without it) fails as its promise. */
function call<T>(f: () => Promise<T>): Promise<T> {
  try { return f(); } catch (e) { return Promise.reject(e); }
}

export function useCardRuns(live: LiveRun[]): { runs: Map<string, CardRun>; now: number } {
  const key = live.map((r) => `${r.taskId}:${r.runId}:${r.agentId}`).sort().join(" ");
  const [found, setFound] = useState<Map<string, Read>>(() => new Map());
  const [clis, setClis] = useState<CliStatus[] | null>(null);
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    if (!live.length) return;
    let alive = true;
    if (!clis) call(listClis).then((c) => { if (alive) setClis(c); }).catch(() => {});
    Promise.all(live.map((l) => call(() => listRuns(l.taskId)).then((rs) => [l, rs.find((r) => r.id === l.runId)] as const).catch(() => [l, undefined] as const)))
      .then((rows) => {
        if (!alive) return;
        setFound(new Map(rows.map(([l, r]): [string, Read] => [l.taskId, { agentId: l.agentId, model: r?.model ?? null, sinceMs: r ? r.startedAt ?? r.createdAt : null, cli: r?.adapter ?? null }])));
        setNow(Date.now());
      });
    return () => { alive = false; };
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!live.length) return;
    const t = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(t);
  }, [live.length > 0]); // eslint-disable-line react-hooks/exhaustive-deps

  // Until a card's run is read, it has its agent alone; the CLI's kind and name come from list_clis.
  const runs = useMemo(() => {
    const out = new Map<string, CardRun>();
    for (const l of live) {
      const r = found.get(l.taskId);
      const cli = r?.cli ? clis?.find((c) => c.id === r.cli) : undefined;
      out.set(l.taskId, { agentId: l.agentId, model: r?.model ?? null, sinceMs: r?.sinceMs ?? null, cliKind: cli?.kind ?? null, cliName: cli?.name ?? null });
    }
    return out;
  }, [live, found, clis]);
  return { runs, now };
}
