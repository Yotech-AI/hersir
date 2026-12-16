import { useEffect, useRef, useState } from "react";
import { RefreshCw } from "lucide-react";
import { addAgent, claudeModels, getAgent, getTeam, listClis, roleTemplate, runsOnDefaults, saveAgentCliTools, updateAgent } from "../api";
import { go } from "../router";
import { draftFrom, inputFrom, isLeadDraft, ROLES, roleLabel, type AgentDraft, type AgentPreset } from "../lib/agents";
import { CLAUDE_CODE, EFFORTS_BY_KIND, KIND_LABEL, kindOf, CLAUDE_STAND_IN } from "../lib/clis";
import { cliToolsToSave, fitCliTools, sameCliTools } from "../lib/cliTools";
import { modKey } from "../lib/keys";
import { effortChoices, effortsFor, findModel, listsModels, modelHint } from "../lib/models";
import { defaultChoice, defaultLineName, defaultLineOf } from "../lib/runsOn";
import { effortLabel, modelLabel } from "../lib/statusBar";
import type { CliStatus, ModelOption, RunsOnDefaults } from "../types";
export type { AgentPreset } from "../lib/agents";
import { Drawer } from "./Drawer";
import { Field, FormSection } from "./Form";
import { MarkdownEditor } from "./MarkdownEditor";
import { OutsideChoice } from "./OutsideChoice";
import { ChangeOnHost } from "./HostOffline";
import { useWorkspace } from "../lib/hosts";

/** HT-22: the choice "Default" in Runs on, Model and Effort. */
const DEFAULT = "__default";
const EFFORT_LABEL: Record<string, string> = { minimal: "Minimal", low: "Low", medium: "Medium", high: "High", xhigh: "Extra high", max: "Max", ultra: "Ultra" };
const MODEL_EXAMPLE: Record<string, string> = { codex: "gpt-5-codex", other: "provider/model" };

/** The model picker: Claude Code's own list, an "Other model id…" escape, and a refresh. */
function ModelField({ value, onChange, models, error, onRefresh }: {
  value: string; onChange: (v: string) => void; models: ModelOption[] | null; error: string | null; onRefresh: () => void;
}) {
  const [other, setOther] = useState(false);
  const found = findModel(value, models);
  const unknown = !!models && !!value.trim() && !found;
  if (error || other) {
    return (
      <Field label="Model" htmlFor="a-model"
        hint={error ? `Couldn't ask Claude Code for its models (${error}). Type an alias like opus or a full id.` : "A full model id, like claude-opus-5-5"}>
        <div className="input-group">
          <input id="a-model" className="input" value={value} onChange={(e) => onChange(e.target.value)} placeholder="opus" />
          <button type="button" className="btn ghost sm" onClick={() => { setOther(false); if (error) onRefresh(); }}>{error ? "Try again" : "Back to the list"}</button>
        </div>
      </Field>
    );
  }
  return (
    <Field label="Model" htmlFor="a-model" hint={unknown ? null : modelHint(value, models)} warn={unknown ? modelHint(value, models) : null}>
      <div className="input-group">
        <select id="a-model" className="select" disabled={!models} value={unknown ? value : found?.value ?? "default"}
          onChange={(e) => e.target.value === "__other" ? setOther(true) : onChange(e.target.value === "default" ? "" : e.target.value)}>
          {!models && <option>Asking Claude Code for its models…</option>}
          {models?.map((m) => <option key={m.value} value={m.value}>{m.displayName}{m.resolvedModel && m.value !== "default" ? ` · ${m.resolvedModel}` : ""}</option>)}
          {unknown && <option value={value}>{value} (not offered)</option>}
          {models && <option value="__other">Other model id…</option>}
        </select>
        <button type="button" className="btn ghost sm icon-only" aria-label="Ask Claude Code again" title="Ask Claude Code again" onClick={onRefresh}><RefreshCw className="icon" /></button>
      </div>
    </Field>
  );
}

/** Add an agent to a team (no `agent`) or edit one, in a wide drawer. */
export function AgentDrawer({ teamId, agentId, preset, onClose }: { teamId?: string | null; agentId?: string; preset?: AgentPreset; onClose: () => void }) {
  const isNew = !agentId;
  const [initial, setInitial] = useState<AgentDraft | null>(isNew ? draftFrom(null, preset) : null);
  const [models, setModels] = useState<ModelOption[] | null>(null);
  const [modelsErr, setModelsErr] = useState<string | null>(null);
  const [clis, setClis] = useState<CliStatus[] | null>(null);
  useEffect(() => {
    listClis().then(setClis).catch(() => setClis([CLAUDE_STAND_IN]));
  }, []);
  // HT-22: Settings → Defaults, for the line "Default" follows; the agent's project when it is a Coordinator
  const [defaults, setDefaults] = useState<RunsOnDefaults | null>(null);
  useEffect(() => { runsOnDefaults().then(setDefaults).catch(() => {}); }, []);
  const [coordinatorOf, setCoordinatorOf] = useState<string | null>(null);
  const [d, setD] = useState<AgentDraft | null>(initial);
  const line = defaultLineOf({ chatEnabled: !!d?.chat, coordinatorOf }, defaults);
  // On Default it runs on its default line's account: that account's kind and models
  const cliId = (d?.runsOnDefault ? line.cli : d?.cli) || CLAUDE_CODE;
  const kind = kindOf(cliId, clis);
  // Claude Code's model list, asked from the CLI the agent runs on (another account can offer other models). HT-102: Codex's
  // too, from its app server, for its models' own efforts.
  const asked = useRef("");
  const loadModels = (refresh = false) => {
    setModelsErr(null);
    setModels(null);
    asked.current = cliId;
    const mine = (f: () => void) => { if (asked.current === cliId) f(); }; // a slower answer for another CLI is dropped
    claudeModels(refresh, cliId === CLAUDE_CODE ? null : cliId).then((m) => mine(() => setModels(m))).catch((e) => mine(() => setModelsErr(String(e))));
  };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => { if (listsModels(kind)) loadModels(); }, [cliId, kind]);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const edited = useRef(!isNew); // once the instructions are edited, a role change no longer replaces them
  const added = useRef<string | null>(null);
  const lastTemplate = useRef("");
  useEffect(() => {
    if (isNew) return;
    getAgent(agentId!).then((m) => { const dr = draftFrom(m); setCoordinatorOf(m.coordinatorOf ?? null); setInitial(dr); setD(dr); }).catch((e) => setErr(String(e)));
  }, [agentId, isNew]);
  const role = d?.role;
  useEffect(() => {
    if (edited.current || role === undefined) return;
    roleTemplate(role || "agent").then((t) => { lastTemplate.current = t; setD((x) => (x ? { ...x, instructions: t } : x)); setInitial((x) => (x && isNew ? { ...x, instructions: t } : x)); }).catch(() => {});
  }, [role, isNew]);
  // GA-328 (research 3.12): an agent is changed on its own computer; on another computer's workspace the form is read-only.
  // useWorkspace is a hook, so it comes before the early return below: an existing agent's first render returns there (GA-387).
  const ws = useWorkspace();
  const host = ws.remote ? ws.shown?.name ?? null : null;
  if (!d || !initial) return null;
  const set = <K extends keyof AgentDraft>(k: K, v: AgentDraft[K]) => {
    if (k === "instructions" && v !== lastTemplate.current) edited.current = true;
    setD((x) => (x ? { ...x, [k]: v } : x));
  };
  const custom = !ROLES.includes(d.role);
  /** HT-49: the Chief (as saved, or the Chief a preset adds) and a Coordinator keep only Runs on, Model, Effort and
   *  Instructions; a board agent also its Name, Role and Cards at once. */
  const chief = isLeadDraft(initial);
  const basicsOnly = chief || !!coordinatorOf;
  const cli = clis?.find((c) => c.id === cliId);
  const cliName = cli?.name ?? KIND_LABEL[kind];
  /** Moving to another CLI keeps what still fits it: the effort of its kind, the model of the same kind. HT-22: "Default"
   *  follows Settings → Defaults again; from Default, an account of its own starts from the default line. */
  const pickCli = (id: string) => setD((x) => {
    if (!x) return x;
    if (id === DEFAULT) return { ...x, runsOnDefault: true };
    const from = x.runsOnDefault ? { ...x, cli: line.cli, model: line.model ?? "", effort: line.effort ?? "" } : x;
    const k = kindOf(id, clis);
    return { ...from, runsOnDefault: false, cli: id, effort: EFFORTS_BY_KIND[k].includes(from.effort) ? from.effort : "",
      model: k === kind ? from.model : "" };
  });
  /** HT-22: on Default, a model or effort of its own takes it off Default, on its default line's account. */
  const ownFrom = (patch: Partial<AgentDraft>) => setD((x) => (x ? { ...x, runsOnDefault: false, cli: line.cli, model: line.model ?? "",
    effort: line.effort ?? "", ...patch } : x));
  const follows = `Follows ${defaultLineName({ chatEnabled: d.chat, coordinatorOf })} in Settings → Defaults`;
  const save = async () => {
    setBusy(true);
    try {
      // A new agent added already, when saving its tools failed: saving again changes it rather than adding another.
      let id = agentId ?? added.current;
      if (id) await updateAgent(id, inputFrom(d));
      // Opened from outside the Team page (Chat's setup panel) without a team: the first team.
      else { id = await addAgent(teamId || (await getTeam(null)).id, inputFrom(d)); added.current = id; }
      // HT-20: the form has no Tools section. Its CLI tools as saved go on as they are, as far as its CLI takes them; only the
      // Chief's Auto for tools from outside Hersir (GA-418) changes here.
      const cliTools = fitCliTools(d.cliTools, kind);
      if (!sameCliTools(cliTools, initial.cliTools)) await saveAgentCliTools(id, cliToolsToSave(cliTools, initial.cliTools));
      onClose();
      if (isNew) go({ page: "agent", id });
    } catch (e) { setErr(String(e)); setBusy(false); }
  };
  return (
    <Drawer wide title={isNew ? "Add agent" : `${initial.name} settings`} subtitle="Each agent runs its coding CLI headless in its own git worktree, with the instructions below and your CLI's own settings."
      onClose={onClose} dirty={JSON.stringify(d) !== JSON.stringify(initial)} error={err} hint={`${modKey()}+Enter saves`}
      actions={<><button className="btn ghost" onClick={onClose}>Cancel</button><button className="btn primary" disabled={busy || !d.name.trim() || !!host} onClick={save}>{isNew ? "Add agent" : "Save changes"}</button></>}>
      {host && <ChangeOnHost host={host} />}
      <form className="form" onSubmit={(e) => { e.preventDefault(); if (!host) save(); }} onKeyDown={(e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); if (!host) save(); } }}>
        <fieldset className="host-locked" disabled={!!host}>
        <FormSection title="Agent" text={basicsOnly ? `The coding CLI ${chief ? "the Chief" : "this Coordinator"} runs on, its model and how hard it thinks.`
          : "Its name and the job it does. The role gives it its starting instructions, its branch in the organisation chart and its usual columns."}>
          {!basicsOnly && <>
          <Field label="Name" htmlFor="a-name"><input id="a-name" className="input" autoFocus={isNew} value={d.name} onChange={(e) => set("name", e.target.value)} placeholder="Frontend Agent" /></Field>
          <Field label="Role" htmlFor="a-role">
            <div className="input-group">
              <select id="a-role" className="select" value={custom ? "custom" : d.role} onChange={(e) => set("role", e.target.value === "custom" ? "" : e.target.value)}>
                {ROLES.map((r) => <option key={r} value={r}>{roleLabel(r)}</option>)}
                <option value="custom">Other…</option>
              </select>
              {custom && <input className="input" aria-label="Custom role" value={d.role} onChange={(e) => set("role", e.target.value)} placeholder="docs" />}
            </div></Field>
          </>}
          <Field label="Runs on" htmlFor="a-cli" hint={cli?.problem ? null : d.runsOnDefault ? follows : "Settings → Coding CLIs adds Codex, other CLIs and more accounts"}
            warn={clis && !cli ? "This CLI is no longer in Settings: pick another" : cli?.problem
              ?? (d.chat && cli && kind !== "claude_code" && !cli.can.chat ? `${cli.name} can't run the Chief's chat: pick another CLI` : null)}>
            <select id="a-cli" className="select" value={d.runsOnDefault ? DEFAULT : d.cli} disabled={!clis} onChange={(e) => pickCli(e.target.value)}>
              {!clis && <option value={d.runsOnDefault ? DEFAULT : d.cli}>Loading…</option>}
              {clis && <option value={DEFAULT}>{defaultChoice(line, clis)}</option>}
              {clis?.map((c) => <option key={c.id} value={c.id}>{c.name}{c.id !== CLAUDE_CODE && c.name !== KIND_LABEL[c.kind] ? ` (${KIND_LABEL[c.kind]})` : ""}</option>)}
              {clis && !cli && !d.runsOnDefault && <option value={d.cli}>{d.cli} (missing)</option>}
            </select></Field>
          {d.runsOnDefault ? (<>
            {/* HT-22: on Default, Model and Effort follow the default line too; a pick of its own takes it off Default */}
            <Field label="Model" htmlFor="a-model" hint={follows}>
              <select id="a-model" className="select" value={DEFAULT} onChange={(e) => { if (e.target.value !== DEFAULT) ownFrom({ model: e.target.value === "default" ? "" : e.target.value }); }}>
                <option value={DEFAULT}>Default · {modelLabel(line.model) || `${cliName}'s default`}</option>
                {listsModels(kind) && models?.filter((m) => m.value !== "default").map((m) => <option key={m.value} value={m.value}>{m.displayName}</option>)}
              </select></Field>
            {(kind === "claude_code" || kind === "codex") && (
              <Field label="Effort" htmlFor="a-effort" hint={follows}>
                <select id="a-effort" className="select" value={DEFAULT} onChange={(e) => { if (e.target.value !== DEFAULT) ownFrom({ effort: e.target.value }); }}>
                  <option value={DEFAULT}>Default · {effortLabel(line.effort) || `${cliName} decides`}</option>
                  {effortsFor(kind, line.model, models).map((l) => <option key={l} value={l}>{EFFORT_LABEL[l] ?? l}</option>)}
                </select></Field>
            )}
          </>) : kind === "claude_code" ? (
            <ModelField value={d.model} models={models} error={modelsErr} onRefresh={() => loadModels(true)}
              onChange={(v) => { set("model", v); if (d.effort && models && !effortChoices(v, models).includes(d.effort)) set("effort", ""); }} />
          ) : (
            <Field label="Model" htmlFor="a-model" hint={kind === "other" ? `Empty: ${cliName}'s default. Used where its arguments say {model}.` : `Empty: ${cliName}'s default model`}>
              {/* HT-102: Codex's own models to pick from, as its app server lists them; any other name can be typed */}
              <input id="a-model" className="input" value={d.model} onChange={(e) => set("model", e.target.value)} placeholder={MODEL_EXAMPLE[kind]}
                list={kind === "codex" && models?.length ? "a-model-list" : undefined} />
              {kind === "codex" && !!models?.length && (
                <datalist id="a-model-list">{models.map((m) => <option key={m.value} value={m.value}>{m.displayName}</option>)}</datalist>
              )}</Field>
          )}
          {!d.runsOnDefault && kind === "codex" && (() => {
            // HT-102: the model's own levels, as Codex lists them; minimal, saved before, runs as low
            const levels = effortsFor(kind, d.model, models);
            const bad = !!d.effort && !levels.includes(d.effort);
            return (
              <Field label="Effort" htmlFor="a-effort" hint="How hard it reasons: higher is slower and uses more of your plan"
                warn={!bad ? null : d.effort === "minimal" ? "Codex no longer takes minimal: it runs on low. Pick another level" : `This model doesn't take ${d.effort}; pick another level`}>
                <select id="a-effort" className="select" value={d.effort} onChange={(e) => set("effort", e.target.value)}>
                  <option value="">Codex decides</option>
                  {levels.map((l) => <option key={l} value={l}>{EFFORT_LABEL[l] ?? l}</option>)}
                  {bad && <option value={d.effort}>{EFFORT_LABEL[d.effort] ?? d.effort} (not offered)</option>}
                </select></Field>
            );
          })()}
          {!d.runsOnDefault && kind === "claude_code" && (() => {
            const levels = effortChoices(d.model, models);
            const bad = !!d.effort && !levels.includes(d.effort);
            return (
              <Field label="Effort" htmlFor="a-effort" hint={levels.length === 0 ? "This model takes no effort level" : "How hard it thinks: higher is slower and costs more"}
                warn={bad ? `This model doesn't take ${d.effort}; pick another level` : null}>
                <select id="a-effort" className="select" value={d.effort} disabled={levels.length === 0 && !d.effort} onChange={(e) => set("effort", e.target.value)}>
                  <option value="">Claude Code decides</option>
                  {levels.map((l) => <option key={l} value={l}>{EFFORT_LABEL[l] ?? l}</option>)}
                  {bad && <option value={d.effort}>{d.effort} (not offered)</option>}
                </select>
              </Field>
            );
          })()}
          {/* GA-418, HT-20: the Chief's one setting for tools from outside Hersir (A4). HT-21: no permission mode and no allowed
              commands, HT-49: no folders and no monthly budget: your CLI's own settings have those. */}
          {d.chat && (
            <Field label="Tools from outside Hersir" wide>
              <OutsideChoice auto={!!d.cliTools.outsideAuto} onChange={(v) => set("cliTools", { ...d.cliTools, outsideAuto: v })} />
            </Field>
          )}
        </FormSection>
        {!basicsOnly && <FormSection title="Work" text={isNew
          ? "The columns it is on decide when it works (Team → Workflow). A new agent goes on its role's usual columns: builders on To do and In progress, QA on Testing, DevOps on Deploy, the Chief on none."
          : "The columns it is on decide when it works (Team → Workflow): on an Auto column it takes cards by itself, on a Manual one Run starts it."}>
          <Field label="Cards at once" htmlFor="a-runs" hint="1 to 10. Each card gets its own git worktree; Settings sets the limit for all agents together."
            warn={d.maxRuns.trim() !== "" && !(Number(d.maxRuns) >= 1 && Number(d.maxRuns) <= 10) ? "Pick a number from 1 to 10" : null}>
            <input id="a-runs" className="input" type="number" min={1} max={10} style={{ width: 90 }} value={d.maxRuns} onChange={(e) => set("maxRuns", e.target.value)} /></Field>
        </FormSection>}
        <FormSection title="Instructions" text="Sent with every run, before the task. Must end by asking for the HERSIR_RESULT line.">
          <Field label="Instructions" wide><MarkdownEditor value={d.instructions} onChange={(md) => set("instructions", md)} ariaLabel="Instructions" minHeight={260} disabled={!!host} /></Field>
        </FormSection>
        </fieldset>
      </form>
    </Drawer>
  );
}
