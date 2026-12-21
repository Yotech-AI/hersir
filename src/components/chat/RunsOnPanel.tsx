// HT-123: the one trigger under the Chief chat's text box, on the right of the row with the @ hint (HT-97's place for the
// pills): "Chief · C Opus 5.5", the CLI's letter before the model, the effort only in its title. "Chief" never gives way;
// the model's name does. While projects named with @ have a pick of their own for this message, it ends with "· 1 change"
// (or "· 2 changes") in the accent colour.
// A click opens a panel upward over the chat, kept inside the window, with a row per line, everything visible at once:
// - Chief: what the Chief answers on (`chief.onPick`: setChiefRunsOn).
// - Coordinators: every Coordinator at once (`coordinators.onPick`: setCoordinatorsRunsOn), "mixed" when they differ, its
//   title saying how many run on which (HT-59's counts). Not in the phone app, and only once there is a Coordinator.
// - Each Coordinator the side panel's Projects tab lists (useCoordinators), by name ("HT Coordinator"): its own line, or
//   Default, the Coordinators' line (setCoordinatorRunsOn, HT-71).
// - Under "This request", each project named with @: its line for this message only (HT-23: the Composer keeps the pick
//   until it is sent), with "Back to the project's default" while it differs.
// A row: its name; a CLI switch (each coding CLI's letter; one that can't run that line greyed, its title saying why, and a
// click on it says why under the row, as HT-106's rail does); the model's select (the CLI's list, with a search beside it
// when long; a text box for a CLI that lists none) and Reasoning's select when the CLI has efforts. A change saves at once
// and holds from the next message. Tab moves between the controls and stays in the panel; Esc closes it and gives the
// trigger the focus, and so does a click outside, without taking the focus.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, Search } from "lucide-react";
import { listProjects, runsOnDefaults, setCoordinatorRunsOn, threadRunsOn } from "../../api";
import { CLAUDE_CODE, KIND_LABEL } from "../../lib/clis";
import { coordinatorName, useCoordinators } from "../../lib/coordinators";
import { findModel } from "../../lib/models";
import { useModels } from "../../lib/modelList";
import { agentClis, BACK_TO_DEFAULT, BACK_TO_DEFAULT_TITLE, namedRows, projectPillTitle, sameLine, type Picks } from "../../lib/projectPicks";
import {
  changesText, cliOf, countsTitle, defaultEffort, effortsFor, kindIn, listsModels, LONG_MODELS, matchModels, modelName, optionName, pickCli,
  pickEffort, pickModel, pillText, pillTitle, railTitle, triggerTitle,
} from "../../lib/runsOnPill";
import { cliLetter, effortLabel } from "../../lib/statusBar";
import { useData } from "../../lib/useData";
import type { ChatCli, CoordinatorState, RunsOn, RunsOnDefaults } from "../../types";

/** What the Composer hands the panel: the keys of the projects the text names with @ (in order), their picks for this
 *  message, and how to pick (null: back to the project's default). */
export type RequestProjects = { keys: readonly string[]; picks: Picks; onPick: (key: string, line: RunsOn | null) => void };

/** The Chief's line, and how a change saves it. */
export type ChiefLine = { value: RunsOn; onPick: (r: RunsOn) => Promise<void> };

/** The Coordinators' line (null: they differ), how many run on each, and how a change saves it for all of them. */
export type CoordinatorsLine = { value: RunsOn | null; counts: { line: RunsOn; n: number }[]; onPick: (r: RunsOn) => Promise<void> };

/** The trigger's own words: "Chief". */
const CHIEF = "Chief";

/** The model select's choice while the Coordinators' lines differ. */
const MIXED = "\u0000mixed";

export function RunsOnPanel({ chief, coordinators, clis, projects, web = false }: {
  chief: ChiefLine;
  /** Null: no Coordinators' row (none yet, or the phone app). */
  coordinators: CoordinatorsLine | null;
  /** The coding CLIs as the chat lists them, each with why it can't run the chat (`loadChatClis`). */
  clis: ChatCli[];
  projects: RequestProjects;
  /** The phone app (the web app): no Coordinators' rows. */
  web?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  // the projects and their default lines, once a project is named or the panel opens (ProjectPills asked the same)
  const want = open || projects.keys.length > 0;
  const projectList = useData(() => (want ? listProjects() : Promise.resolve(null)), [want], { counts: false });
  const defaults = useData(() => (want ? runsOnDefaults() : Promise.resolve(null)), [want], { counts: false });
  const named = useMemo(() => namedRows(projects.keys, projectList.data ?? [], projects.picks, defaults.data?.agents),
    [projects.keys, projectList.data, projects.picks, defaults.data]);
  const changes = named.filter((r) => r.changed).length;
  const cliId = chief.value.cli || CLAUDE_CODE;
  const kind = kindIn(cliId, clis);
  const cli = cliOf(cliId, clis);
  const models = useModels(cliId, listsModels(kind));
  const model = modelName(chief.value.model, models);
  useEffect(() => {
    if (!open) return;
    const down = (e: MouseEvent) => { if (!wrap.current?.contains(e.target as Node)) setOpen(false); };
    window.addEventListener("mousedown", down);
    return () => window.removeEventListener("mousedown", down);
  }, [open]);
  const close = () => { setOpen(false); button.current?.focus(); };
  const cliName = cli?.name ?? KIND_LABEL[kind];
  return (
    <div className={`runs-on-trigger${changes ? " changed" : ""}`} data-who="chief" ref={wrap}>
      <button ref={button} type="button" className={`btn ghost runs-on-trigger-btn${open ? " on" : ""}`}
        title={triggerTitle(cliName, chief.value, models, changes)} aria-haspopup="dialog" aria-expanded={open}
        aria-label={`${CHIEF}: ${cliName}, ${pillText(chief.value, models)}${changes ? `, ${changesText(changes)}` : ""}`}
        onClick={() => setOpen((o) => !o)}>
        <span className="runs-on-trigger-who">{CHIEF} ·</span>
        <span className="sb-cli" aria-hidden>{cliLetter(kind, cli?.name)}</span>
        <span className="runs-on-trigger-text">{model}</span>
        {changes > 0 && <span className="runs-on-trigger-changes">· {changesText(changes)}</span>}
        <ChevronDown className="icon sm" aria-hidden />
      </button>
      {open && (
        <Panel chief={chief} coordinators={coordinators} clis={clis} named={named} projects={projects} web={web}
          defaults={defaults.data ?? null} reloadDefaults={defaults.reload} onClose={close} />
      )}
    </div>
  );
}

/** The controls Tab moves between, in the panel `el`. */
const controls = (el: HTMLElement) =>
  [...el.querySelectorAll<HTMLElement>("button:not(:disabled), select:not(:disabled), input:not(:disabled)")];

function Panel({ chief, coordinators, clis, named, projects, web, defaults, reloadDefaults, onClose }: {
  chief: ChiefLine; coordinators: CoordinatorsLine | null; clis: ChatCli[]; named: ReturnType<typeof namedRows>; projects: RequestProjects;
  web: boolean; defaults: RunsOnDefaults | null; reloadDefaults: () => void; onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [error, setError] = useState<string | null>(null);
  // the Coordinators the Projects tab lists, each with what its next turn runs on: its conversation's line, else the
  // Coordinators' line (as its own pill reads it, CoordinatorChat); their rows show once those are read
  const list = useCoordinators(!web);
  const coords = useMemo(() => (web ? [] : list ?? []), [web, list]);
  const threads = coords.map((c) => `${c.projectId}:${c.threadId ?? ""}`).join("\n");
  const own = useData(() => Promise.all(coords.map(async (c) => [c.projectId, c.threadId ? await threadRunsOn(c.threadId).catch(() => null) : null] as const))
    .then((pairs) => new Map(pairs)), [threads], { counts: false });
  const reloadOwn = own.reload;
  const coordinatorsLine = defaults?.coordinators ?? null;
  const agentLines = useMemo(() => agentClis(clis), [clis]);
  // the Chief's CLI takes the focus
  useEffect(() => {
    const el = ref.current;
    (el?.querySelector<HTMLElement>(".rop-row-clis [aria-pressed=true]") ?? (el ? controls(el)[0] : undefined))?.focus();
  }, []);
  const report = useCallback((e: string | null) => setError(e), []);
  const pickCoordinators = async (r: RunsOn) => {
    await coordinators!.onPick(r);
    // every Coordinator goes on Default (its own line cleared): their rows read again
    reloadDefaults();
    reloadOwn();
  };
  const onKey = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    } else if (e.key === "Tab" && ref.current) {
      // Tab stays in the panel: from the last control to the first, and back
      const all = controls(ref.current);
      const at = all.indexOf(document.activeElement as HTMLElement);
      const next = e.shiftKey ? (at <= 0 ? all[all.length - 1] : null) : (at === all.length - 1 ? all[0] : null);
      if (next) { e.preventDefault(); next.focus(); }
    }
  };
  return (
    <div ref={ref} className="pop up right runs-on-panel" role="dialog" aria-label="What the Chief, the Coordinators and this request run on"
      onKeyDown={onKey}>
      <table className="rop-table">
        <colgroup><col className="rop-col-name" /><col className="rop-col-clis" /><col className="rop-col-model" /><col className="rop-col-effort" /></colgroup>
        <thead>
          <tr><td /><th scope="col">Runs on</th><th scope="col">Model</th><th scope="col">Reasoning</th></tr>
        </thead>
        <tbody>
        <LineRow name={CHIEF} title={pillTitle("")} value={chief.value} clis={clis} onPick={chief.onPick} report={report} />
        {coordinators && (
          <LineRow name="Coordinators" value={coordinators.value} counts={coordinators.counts} clis={clis} onPick={pickCoordinators} report={report}
            title="What every Coordinator answers on. A change applies from its next turn" />
        )}
        {own.data && coords.map((c) => (
          <CoordinatorRow key={c.projectId} c={c} own={own.data?.get(c.projectId) ?? null} coordinatorsLine={coordinatorsLine} clis={clis}
            report={report} reload={reloadOwn} />
        ))}
        </tbody>
        {named.length > 0 && (
          <tbody className="rop-request">
            <tr><th className="rop-group" colSpan={4} scope="colgroup">This request</th></tr>
            {named.map(({ key, project: p, base, pick, changed }) => (
              <LineRow key={key} name={p.name} title={projectPillTitle(p.name)} value={pick ?? base} clis={agentLines} changed={changed} report={report}
                onPick={async (r) => projects.onPick(key, sameLine(r, base) ? null : r)}
                back={changed ? () => projects.onPick(key, null) : undefined} />
            ))}
          </tbody>
        )}
      </table>
      {error && <div className="rop-error" role="alert">{error}</div>}
    </div>
  );
}

/** A Coordinator's row: its own line, or Default (the Coordinators' line). */
function CoordinatorRow({ c, own, coordinatorsLine, clis, report, reload }: {
  c: CoordinatorState; own: RunsOn | null; coordinatorsLine: RunsOn | null; clis: ChatCli[]; report: (e: string | null) => void; reload: () => void;
}) {
  const name = coordinatorName(c.key);
  const value = own ?? coordinatorsLine;
  if (!value) return null;
  return (
    <LineRow name={name} title={`What ${name} answers on. A change applies from its next turn`} value={value} clis={clis} report={report}
      onPick={async (r) => { await setCoordinatorRunsOn(c.projectId, r); reload(); }}
      byDefault={coordinatorsLine ? {
        line: coordinatorsLine, on: sameLine(value, coordinatorsLine),
        pick: async () => { await setCoordinatorRunsOn(c.projectId, null); reload(); },
      } : undefined} />
  );
}

/** One line's row: its name, the CLI switch, the model and Reasoning. `value` null: the Coordinators' lines differ. */
function LineRow({ name, title, value, clis, onPick, report, counts, byDefault, changed = false, back }: {
  name: string; title: string; value: RunsOn | null; clis: ChatCli[]; onPick: (r: RunsOn) => Promise<void>; report: (e: string | null) => void;
  /** HT-59: how many run on each line, for the title while `value` is null ("mixed"). */
  counts?: { line: RunsOn; n: number }[];
  /** HT-71: a Coordinator's Default, the Coordinators' line: the first choice of its CLI switch. */
  byDefault?: { line: RunsOn; on: boolean; pick: () => Promise<void> };
  /** HT-23: a project's pick differs from its default (the name in the accent colour). */
  changed?: boolean;
  /** HT-23: back to the project's default. */
  back?: () => void;
}) {
  // a change shows at once; the line read back replaces it
  const [picked, setPicked] = useState<RunsOn | null>(null);
  const [pickedDefault, setPickedDefault] = useState(false);
  const said = value ? [value.cli, value.model ?? "", value.effort ?? ""].join("\n") : null;
  useEffect(() => { setPicked(null); setPickedDefault(false); }, [said, byDefault?.on]);
  const line = picked ?? value;
  const mixed = !line;
  // while they differ, the CLI most of them run on lists its models
  const shown = line ?? counts?.[0]?.line ?? null;
  const cliId = shown?.cli || CLAUDE_CODE;
  const kind = kindIn(cliId, clis);
  const models = useModels(cliId, listsModels(kind));
  const onDefault = !!byDefault && (pickedDefault || (!picked && byDefault.on));
  const efforts = effortsFor(kind, line?.model ?? null, models);
  const typing = !listsModels(kind) || (!!models && models.length === 0);
  // HT-106: a click on a CLI that can't run this line says why, under the row
  const [why, setWhy] = useState<string | null>(null);
  const save = (r: RunsOn) => {
    report(null);
    setWhy(null);
    setPicked(r);
    setPickedDefault(false);
    onPick(r).catch((e) => { setPicked(null); report(String(e)); });
  };
  const toDefault = () => {
    if (!byDefault || onDefault) return;
    report(null);
    setWhy(null);
    setPicked(byDefault.line);
    setPickedDefault(true);
    byDefault.pick().catch((e) => { setPicked(null); setPickedDefault(false); report(String(e)); });
  };
  const pickOn = (c: ChatCli) => {
    if (c.problem) { setWhy(railTitle(c)); return; }
    if (!onDefault && line && (line.cli || CLAUDE_CODE) === c.id) return;
    save(pickCli(line, c.id, clis));
  };
  const nameTitle = mixed && counts && counts.length > 1 ? countsTitle(counts, models, clis) : title;
  return (<>
    <tr className={`rop-row${changed ? " changed" : ""}${why ? " with-why" : ""}`} data-who={name}>
      <th scope="row" className="rop-row-name" title={nameTitle}>
        <span className="rop-row-who">{name}</span>
        {mixed && <span className="rop-row-mixed">mixed</span>}
        {back && (
          <button type="button" className="btn ghost sm rop-row-back" title={BACK_TO_DEFAULT_TITLE} onClick={() => { report(null); back(); }}>
            {BACK_TO_DEFAULT}</button>
        )}
      </th>
      <td><div className="seg rop-row-clis" role="group" aria-label={`${name}: CLI`}>
        {byDefault && (
          <button type="button" className="rop-row-default" aria-pressed={onDefault} onClick={toDefault}
            title={`Default: the Coordinators' line, ${pillText(byDefault.line, null)}`} aria-label={`Default · ${pillText(byDefault.line, null)}`}>Default</button>
        )}
        {clis.map((c) => (
          <button key={c.id} type="button" className={c.problem ? "off" : undefined} aria-pressed={!onDefault && !!line && (line.cli || CLAUDE_CODE) === c.id}
            aria-disabled={c.problem ? true : undefined} title={railTitle(c)} aria-label={railTitle(c)} onClick={() => pickOn(c)}>
            <span className="sb-cli" aria-hidden>{cliLetter(c.kind, c.name)}</span>
          </button>
        ))}
      </div></td>
      <td className="rop-row-model">
        {typing ? (
          <TypedModel key={cliId} name={name} kind={kind} cliName={cliOf(cliId, clis)?.name ?? KIND_LABEL[kind]} value={mixed ? null : line?.model ?? null}
            onSave={(m) => save(pickModel(line, cliId, m, effortsFor(kind, m, models)))} />
        ) : (
          <ModelSelect key={cliId} name={name} kind={kind} models={models} value={line?.model ?? null} mixed={mixed}
            onPick={(m) => save(pickModel(line, cliId, m, effortsFor(kind, m, models)))} />
        )}
      </td>
      <td className="rop-row-effort">
        {efforts.length > 0 && (
          <select className="select" aria-label={`${name}: reasoning`} value={mixed ? MIXED : line?.effort ?? ""}
            onChange={(e) => save(pickEffort(line, cliId, e.target.value || null))}>
            {mixed && <option value={MIXED} disabled>mixed</option>}
            <option value="">{defaultEffort(kind)}</option>
            {efforts.map((l) => <option key={l} value={l}>{effortLabel(l)}</option>)}
            {!!line?.effort && !efforts.includes(line.effort) && <option value={line.effort}>{effortLabel(line.effort)} (not offered)</option>}
          </select>
        )}
      </td>
    </tr>
    {why && <tr className="rop-row-why"><td /><td colSpan={3} role="status">{why}</td></tr>}
  </>);
}

/** The model's select: the CLI's own list (its default first), and a search beside it when the list is long. */
function ModelSelect({ name, kind, models, value, mixed, onPick }: {
  name: string; kind: ChatCli["kind"]; models: ReturnType<typeof useModels>; value: string | null; mixed: boolean; onPick: (model: string | null) => void;
}) {
  const [query, setQuery] = useState("");
  const all = models ?? [];
  const found = findModel(value, all);
  const unknown = !!models && !!value && !found;
  const ownDefault = all.some((m) => m.value === "default");
  // the search narrows the list; the current model stays in it
  const matches = matchModels(all, query);
  const listed = found && !matches.includes(found) ? [found, ...matches] : matches;
  const long = all.length > LONG_MODELS;
  const current = mixed ? MIXED : found ? (found.value === "default" ? "" : found.value) : value ?? "";
  return (
    <div className="rop-row-pick">
      {long && (
        <label className="rop-row-search">
          <Search className="icon sm" aria-hidden />
          <input className="input" type="text" value={query} placeholder="Search models…" aria-label={`${name}: search models`}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key !== "Enter") return;
              e.preventDefault();
              const first = matches[0];
              if (first) { onPick(first.value === "default" ? null : first.value); setQuery(""); }
            }} />
        </label>
      )}
      <select className="select" aria-label={`${name}: model`} disabled={!models} value={current}
        onChange={(e) => onPick(e.target.value || null)}>
        {!models && <option value={current}>Asking for its models…</option>}
        {models && mixed && <option value={MIXED} disabled>mixed</option>}
        {models && !ownDefault && <option value="">{`${KIND_LABEL[kind]}'s default`}</option>}
        {listed.map((m) => <option key={m.value} value={m.value === "default" ? "" : m.value} title={m.description || undefined}>{optionName(m)}</option>)}
        {models && query.trim() && matches.length === 0 && <option value="" disabled>No model matches</option>}
        {unknown && <option value={value ?? ""}>{value} (not offered)</option>}
      </select>
    </div>
  );
}

/** HT-106: a CLI that lists no models (or whose list couldn't be asked): the model is typed, Enter or leaving the box
 *  saves it; empty is the CLI's own default. */
function TypedModel({ name, kind, cliName, value, onSave }: {
  name: string; kind: ChatCli["kind"]; cliName: string; value: string | null; onSave: (model: string | null) => void;
}) {
  const [typed, setTyped] = useState(value ?? "");
  useEffect(() => setTyped(value ?? ""), [value]);
  const save = () => { const m = typed.trim() || null; if (m !== value) onSave(m); };
  return (
    <input className="input" type="text" value={typed} placeholder={`${KIND_LABEL[kind]}'s default`} aria-label={`${name}: model`}
      title={`${cliName} lists no models: type one, or leave it empty for its default`}
      onChange={(e) => setTyped(e.target.value)} onBlur={save}
      onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); save(); } }} />
  );
}
