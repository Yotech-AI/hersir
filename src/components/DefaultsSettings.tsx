// HT-22: Settings → Defaults (Figma frame 15): what the Chief, the Coordinators and the agents start on, a table of Who /
// Runs on / Model / Effort, then "Per project": a row per project with one select, whose first choice follows the agents'
// line. Each change saves at once (`setRunsOnDefaults`, `setProjectRunsOn`); the next run on it starts on the new line.
import { useEffect, useState } from "react";
import { claudeModels, listClis, listProjects, runsOnDefaults, setProjectRunsOn, setRunsOnDefaults } from "../api";
import { CLAUDE_CODE, EFFORTS_BY_KIND, KIND_LABEL, kindOf } from "../lib/clis";
import { effortChoices, findModel } from "../lib/models";
import { BUILTIN, DEFAULT_ROWS, DEFAULTS_TEXT, DEFAULTS_TITLE, defaultChoice, lineText, onCli, PER_PROJECT, PER_PROJECT_NOTE, sameLine } from "../lib/runsOn";
import { effortLabel } from "../lib/statusBar";
import { useData } from "../lib/useData";
import type { CliStatus, ModelOption, Project, RunsOn, RunsOnDefaults } from "../types";
import { Field, FormSection } from "./Form";

/** Claude Code's model list per account, asked once per Settings window. */
const MODELS = new Map<string, Promise<ModelOption[]>>();
function modelsOf(cliId: string): Promise<ModelOption[]> {
  let p = MODELS.get(cliId);
  if (!p) {
    p = claudeModels(false, cliId === CLAUDE_CODE ? null : cliId);
    p.catch(() => MODELS.delete(cliId));
    MODELS.set(cliId, p);
  }
  return p;
}

/** The account's model list on a Claude Code account; null while it is asked, or on another kind of CLI. */
function useModels(cliId: string, claude: boolean): ModelOption[] | null {
  const [models, setModels] = useState<ModelOption[] | null>(null);
  useEffect(() => {
    setModels(null);
    if (!claude) return;
    let on = true;
    modelsOf(cliId).then((m) => { if (on) setModels(m); }).catch(() => { if (on) setModels([]); });
    return () => { on = false; };
  }, [cliId, claude]);
  return models;
}

/** Runs on, Model and Effort for one line. `chat`: only Claude Code accounts (the Chief's and the Coordinators' chat needs
 *  one). `only`: just the Model and Effort (the account is picked elsewhere). */
export function RunsOnFields({ value, onChange, clis, chat, label, only, disabled }: {
  value: RunsOn; onChange: (r: RunsOn) => void; clis: CliStatus[] | null; chat?: boolean; label: string; only?: "modelEffort"; disabled?: boolean;
}) {
  const cliId = value.cli || CLAUDE_CODE;
  const kind = kindOf(cliId, clis);
  const claude = kind === "claude_code";
  const models = useModels(cliId, claude);
  const [typed, setTyped] = useState(value.model ?? "");
  useEffect(() => setTyped(value.model ?? ""), [value.model]);
  const offered = (clis ?? []).filter((c) => !chat || c.kind === "claude_code");
  const found = findModel(value.model, models);
  const unknown = !!models && !!value.model && !found;
  const levels = claude ? effortChoices(value.model, models) : EFFORTS_BY_KIND[kind];
  const set = (r: Partial<RunsOn>) => onChange({ ...value, ...r });
  return (
    <div className="runs-on-fields">
      {!only && (
        <select className="select" aria-label={`${label}: runs on`} value={cliId} disabled={disabled || !clis} onChange={(e) => onChange(onCli(value, e.target.value, clis))}>
          {!clis && <option value={cliId}>Loading…</option>}
          {offered.map((c) => <option key={c.id} value={c.id}>{c.name}{c.id !== CLAUDE_CODE && c.name !== KIND_LABEL[c.kind] ? ` (${KIND_LABEL[c.kind]})` : ""}</option>)}
          {clis && !offered.some((c) => c.id === cliId) && <option value={cliId}>{cliId} (missing)</option>}
        </select>
      )}
      {claude ? (
        <select className="select" aria-label={`${label}: model`} disabled={disabled || !models} value={unknown ? value.model ?? "" : found && found.value !== "default" ? found.value : ""}
          onChange={(e) => {
            const model = e.target.value || null;
            const fits = !value.effort || effortChoices(model, models).includes(value.effort);
            set({ model, effort: fits ? value.effort ?? null : null });
          }}>
          <option value="">{models ? "Claude Code's default" : "Asking for its models…"}</option>
          {models?.filter((m) => m.value !== "default").map((m) => <option key={m.value} value={m.value}>{m.displayName}</option>)}
          {unknown && <option value={value.model ?? ""}>{value.model} (not offered)</option>}
        </select>
      ) : (
        <input className="input" aria-label={`${label}: model`} disabled={disabled} value={typed} placeholder={`${KIND_LABEL[kind]}'s default`}
          onChange={(e) => setTyped(e.target.value)} onBlur={() => { if ((typed.trim() || null) !== (value.model ?? null)) set({ model: typed.trim() || null }); }} />
      )}
      <select className="select" aria-label={`${label}: effort`} disabled={disabled || (levels.length === 0 && !value.effort)} value={value.effort ?? ""}
        onChange={(e) => set({ effort: e.target.value || null })}>
        <option value="">{levels.length === 0 ? "None" : `${KIND_LABEL[kind]}'s default`}</option>
        {levels.map((l) => <option key={l} value={l}>{effortLabel(l)}</option>)}
        {!!value.effort && !levels.includes(value.effort) && <option value={value.effort}>{value.effort} (not offered)</option>}
      </select>
    </div>
  );
}

/** Settings → Defaults: the three lines and the projects' own lines. Saved as soon as one changes. */
export function DefaultsSettings({ say }: { say: (ok: boolean, text: string) => void }) {
  const [d, setD] = useState<RunsOnDefaults | null>(null);
  const [clis, setClis] = useState<CliStatus[] | null>(null);
  const projects = useData(() => listProjects(), [], { counts: false });
  useEffect(() => {
    runsOnDefaults().then(setD).catch((e) => say(false, String(e)));
    listClis().then(setClis).catch(() => setClis([{ id: CLAUDE_CODE, name: "Claude Code", kind: "claude_code", command: "", env: [], args: "" }]));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const saveLine = (key: keyof RunsOnDefaults, line: RunsOn) => {
    if (!d) return;
    const was = d;
    const next = { ...d, [key]: line };
    setD(next);
    setRunsOnDefaults(next).then(setD).catch((e) => { setD(was); say(false, String(e)); });
  };
  const shown = (projects.data ?? []).filter((p) => p.status !== "archived");
  return (
    <FormSection title={DEFAULTS_TITLE} text={DEFAULTS_TEXT}>
      <Field label="The Chief and the agents" wide hint="Saved as soon as you change one. The next run on it starts on it.">
        <table className="defaults-table">
          <thead><tr><th>Who</th><th>Runs on</th><th>Model</th><th>Effort</th></tr></thead>
          <tbody>
            {DEFAULT_ROWS.map((row) => (
              <tr key={row.key}>
                <td><div className="defaults-who">{row.who}</div><div className="faint">{row.text}</div></td>
                <td colSpan={3}>
                  <RunsOnFields label={row.who} value={d?.[row.key] ?? BUILTIN} clis={clis} chat={row.key !== "agents"} disabled={!d}
                    onChange={(line) => saveLine(row.key, line)} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Field>
      <Field label={PER_PROJECT} wide hint={PER_PROJECT_NOTE}>
        {projects.data && shown.length === 0 && <span className="faint">No projects yet.</span>}
        <div className="defaults-projects">
          {shown.map((p) => <ProjectLine key={p.id} project={p} agents={d?.agents ?? null} clis={clis} say={say} />)}
        </div>
      </Field>
    </FormSection>
  );
}

/** A project's row under Per project: one select, Default (the agents' line) or an account; with an account its Model and
 *  Effort beside it. */
function ProjectLine({ project, agents, clis, say }: { project: Project; agents: RunsOn | null; clis: CliStatus[] | null; say: (ok: boolean, text: string) => void }) {
  const [own, setOwn] = useState<RunsOn | null>(project.runsOn ?? null);
  useEffect(() => setOwn(project.runsOn ?? null), [project.runsOn]);
  const save = (line: RunsOn | null) => {
    const was = own;
    setOwn(line);
    setProjectRunsOn(project.id, line).then(setOwn).catch((e) => { setOwn(was); say(false, String(e)); });
  };
  const base = agents ?? BUILTIN;
  const label = `${project.name}`;
  return (
    <div className="defaults-project">
      <span className="defaults-project-name" title={project.key}>{project.name}</span>
      <select className="select" aria-label={`${label}: runs on`} value={own ? own.cli : ""} disabled={!clis}
        onChange={(e) => save(e.target.value ? onCli(own ?? base, e.target.value, clis) : null)}>
        <option value="">{defaultChoice(agents, clis)}</option>
        {(clis ?? []).map((c) => <option key={c.id} value={c.id}>{own?.cli === c.id ? lineText(own, clis) : lineText(onCli(base, c.id, clis), clis)}</option>)}
        {own && clis && !clis.some((c) => c.id === own.cli) && <option value={own.cli}>{own.cli} (missing)</option>}
      </select>
      {own && <RunsOnFields label={label} value={own} clis={clis} only="modelEffort" onChange={(line) => { if (!sameLine(line, own)) save(line); }} />}
    </div>
  );
}
