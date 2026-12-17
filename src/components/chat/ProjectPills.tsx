// HT-23 (Figma frames 16 to 19): a pill per project named with @ in the chat's text box, first of the pills under the
// box (HT-97, before the Coordinators' and the box's own): HT-65's RunsOnPill with the project's name as who ("website
// · C Opus 5.5 · High"), showing what its agents run on (the project's own line, else the agents' line of Settings →
// Defaults). Its popover is HT-65's, with a first choice "Back to the project's default". A pick holds for this message
// only (the Composer keeps it until it is sent, and forgets it once the project is no longer named): the pill is then
// in the accent colour and ends with "this request".
import { listProjects, runsOnDefaults } from "../../api";
import { loadChatClis } from "../../lib/chatClis";
import { useEffect, useState } from "react";
import { useData } from "../../lib/useData";
import { agentClis, BACK_TO_DEFAULT, BACK_TO_DEFAULT_TITLE, projectLine, projectPillTitle, sameLine, type Picks } from "../../lib/projectPicks";
import type { ChatCli, RunsOn } from "../../types";
import { RunsOnPill } from "./RunsOnPill";

export function ProjectPills({ keys, picks, onPick }: {
  /** The keys of the projects the text names, in order. */
  keys: readonly string[];
  picks: Picks;
  /** A pick for the project `key`; null: back to its default. */
  onPick: (key: string, line: RunsOn | null) => void;
}) {
  const projects = useData(() => listProjects(), [], { counts: false });
  const defaults = useData(() => runsOnDefaults(), [], { counts: false });
  // the coding CLIs, asked once while the pills show (HT-96): they don't change with a write, and asking can start the
  // login shell
  const [clis, setClis] = useState<ChatCli[]>([]);
  useEffect(() => {
    let alive = true;
    loadChatClis().then((c) => alive && setClis(c)).catch(() => {});
    return () => { alive = false; };
  }, []);
  if (!projects.data) return null;
  const offered = agentClis(clis);
  const shown = keys.flatMap((key) => {
    const p = projects.data!.find((x) => x.key.toUpperCase() === key && x.status !== "archived");
    return p ? [{ key, p }] : [];
  });
  if (shown.length === 0) return null;
  return (
    <div className="composer-picks">
      {shown.map(({ key, p }) => {
        const base = projectLine(p, defaults.data?.agents);
        const pick = picks[key];
        const changed = !!pick && !sameLine(pick, base);
        return (
          <RunsOnPill key={key} who={p.name} value={pick ?? base} clis={offered} changed={changed} title={projectPillTitle(p.name)}
            onPick={async (r) => onPick(key, sameLine(r, base) ? null : r)}
            byDefault={{ line: base, on: !changed, label: BACK_TO_DEFAULT, title: BACK_TO_DEFAULT_TITLE, pick: async () => onPick(key, null) }} />
        );
      })}
    </div>
  );
}
