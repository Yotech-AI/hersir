// HT-25: the status bar on top of the chat (Figma frame 01 and "Status bar · states"): one chip per project, read with
// statusBar() and read again on the notices the board uses (lib/tables.ts), so a run that starts or ends changes its chip
// without a reload. A project that asks comes first, in amber. HT-36: idle projects never get a chip beside busy ones; they
// always fold into "+N idle" at the end, also when there is room. When the busy chips don't fit beside it, they show name
// and count only, then the last ones fold into "+N more" (idle ones counted in); with the side panel open the chips show
// name and count only. HT-26: with `onOpen` (beside a chat with a side panel) a click on a chip opens the side panel's
// Projects tab with that project opened; on the fold chip or the all-idle chip, the tab alone. HT-39: `end` (the side-panel
// button) sits at the bar's right end, after a hair line, in every state of the bar.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { statusBar } from "../../api";
import { useData } from "../../lib/useData";
import { useDrawer } from "../../lib/drawers";
import { isWebApp } from "../../lib/webApp";
import { allIdle, chipTitle, cliLetter, compactCount, fit, modelText, quietText, unmeasured, type Fit } from "../../lib/statusBar";
import type { ProjectStatus } from "../../types";

/** Each minute, so "10 min" goes on counting. */
function useNow(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(t);
  }, []);
  return now;
}

function Chip({ s, now, compact, onOpen }: { s: ProjectStatus; now: number; compact: boolean; onOpen?: (projectId: string | null) => void }) {
  const count = compactCount(s);
  const model = modelText(s);
  const quiet = quietText(s, now);
  const Tag = onOpen ? "button" : "span";
  return (
    <Tag type={onOpen ? "button" : undefined} className={`sb-chip ${s.state}`} title={chipTitle(s, now)} data-project={s.project.id}
      onClick={onOpen ? () => onOpen(s.project.id) : undefined}>
      <span className="sb-dot" aria-hidden />
      <span className="sb-name">{s.project.name}</span>
      {compact ? (count != null && <span className="sb-quiet">{count}</span>) : (
        <>
          {/* HT-22: while it runs, the live runs' line; else the project's own line, or the agents' default */}
          {s.cliKind && <span className="sb-cli" title={s.account}>{cliLetter(s.cliKind, s.account)}</span>}
          {model && <span className="sb-model">{model}</span>}
          {quiet && <span className="sb-quiet">{quiet}</span>}
        </>
      )}
    </Tag>
  );
}

const foldText = (f: NonNullable<Fit["fold"]>) => `+${f.n} ${f.idle ? "idle" : "more"}`;

/** `compact`: the side panel is open, so each chip shows its name and a number. `onOpen`: a click on a chip opens the
 *  Projects tab (HT-26) on its project, or (null) on none. */
export function StatusBar({ compact = false, onOpen, end }: { compact?: boolean; onOpen?: (projectId: string | null) => void; end?: React.ReactNode }) {
  const { data } = useData(() => statusBar());
  const open = useDrawer();
  const now = useNow();
  const room = useRef<HTMLDivElement>(null);
  const measure = useRef<HTMLDivElement>(null);
  const list = data ?? [];
  const idle = allIdle(list);
  // what the chips say, so the bar measures again when it changes
  const words = list.map((s) => `${s.project.id}|${s.project.name}|${s.state}|${modelText(s)}|${quietText(s, now)}|${s.cliKind ?? ""}`).join("\n");
  // A layout holds positions in the list it was measured for, so it is kept with that list's words: a newer list (a
  // project gone, the order changed) never reads an older list's positions. Until it measures again, every busy chip
  // shows, with the idle ones in "+N idle".
  const key = `${compact}\n${!!end}\n${words}`;
  const [layout, setLayout] = useState<{ key: string; fit: Fit } | null>(null);

  useLayoutEffect(() => {
    const host = room.current;
    const m = measure.current;
    if (!host || !m || idle || list.length === 0) { setLayout(null); return; }
    const place = () => {
      const widths = (sel: string) => [...m.querySelectorAll<HTMLElement>(sel)].map((e) => e.getBoundingClientRect().width);
      const full = widths(".sb-full > .sb-chip");
      const small = widths(".sb-small > .sb-chip");
      const foldW = widths(".sb-fold-w > .sb-chip")[0] ?? 80;
      // the bar's own border and padding, and the button at its end (HT-39: 36 wide, with its hair line)
      const bar = 4 + (end ? 37 : 0);
      const next = fit(list, full, small, foldW, host.clientWidth - bar, compact);
      setLayout((was) => (was && was.key === key && JSON.stringify(was.fit) === JSON.stringify(next) ? was : { key, fit: next }));
    };
    place();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(place);
    ro.observe(host);
    return () => ro.disconnect();
  }, [key, idle]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!data) return <div className="sb-room" ref={room}>{end && <div className="status-bar" aria-label="Projects">{end}</div>}</div>;
  if (list.length === 0) {
    return (
      <div className="sb-room" ref={room}>
        <div className="status-bar" aria-label="Projects">
          {isWebApp() ? <span className="sb-chip">Add a project</span>
            : <button type="button" className="sb-chip sb-add" onClick={() => open({ kind: "project" })}>Add a project</button>}
          {end}
        </div>
      </div>
    );
  }
  if (idle) {
    return (
      <div className="sb-room" ref={room}>
        <div className="status-bar" aria-label="Projects" title={list.map((s) => s.project.name).join(", ")}>
          {onOpen ? <button type="button" className="sb-chip idle" onClick={() => onOpen(null)}><span className="sb-dot" aria-hidden /><span className="sb-quiet">{idle}</span></button>
            : <span className="sb-chip idle"><span className="sb-dot" aria-hidden /><span className="sb-quiet">{idle}</span></span>}
          {end}
        </div>
      </div>
    );
  }
  const measured = layout && layout.key === key ? layout.fit : null;
  const shown: Fit = measured && measured.shown.every((i) => i < list.length) ? measured : unmeasured(list, compact);
  const folded = shown.fold ? list.slice(shown.shown.length) : [];
  return (
    <div className="sb-room" ref={room}>
      <div className="status-bar" aria-label="Projects">
        {shown.shown.map((i) => <Chip key={list[i].project.id} s={list[i]} now={now} compact={shown.compact} onOpen={onOpen} />)}
        {shown.fold && (onOpen
          ? <button type="button" className="sb-chip sb-fold" title={folded.map((s) => chipTitle(s, now)).join("\n")} onClick={() => onOpen(null)}>{foldText(shown.fold)}</button>
          : <span className="sb-chip sb-fold" title={folded.map((s) => chipTitle(s, now)).join("\n")}>{foldText(shown.fold)}</span>)}
        {end}
      </div>
      {/* every chip in both forms, out of sight, to know what fits */}
      <div className="sb-measure" ref={measure} aria-hidden>
        <div className="sb-full">{list.map((s) => <Chip key={s.project.id} s={s} now={now} compact={false} />)}</div>
        <div className="sb-small">{list.map((s) => <Chip key={s.project.id} s={s} now={now} compact />)}</div>
        <div className="sb-fold-w"><span className="sb-chip sb-fold">+{list.length} more</span></div>
      </div>
    </div>
  );
}
