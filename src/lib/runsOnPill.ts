// HT-65: the words of the pill under the chat's text box (components/chat/RunsOnPill.tsx) and what its popover lists.
// HT-123: the Chief chat's one trigger, "Chief · Opus 5.5", and its panel with a row per line (components/chat/RunsOnPanel.tsx)
// use the same words and picks.
import type { ChatCli, ModelOption, RunsOn } from "../types";
import { CLAUDE_CODE, KIND_LABEL } from "./clis";
import { effortsFor, findModel } from "./models";
import { effortLabel, modelLabel } from "./statusBar";

/** How many models the popover lists before Show more. */
export const FIRST_MODELS = 4;

/** The pill's title: what it sets, and when a change applies. */
export function pillTitle(who: string): string {
  return `What ${who ? who : "the Chief"} ${who ? "answer" : "answers"} on. A change applies from the next message`;
}

/** A model in words: the name of what it stands for today ("opus" → "Opus 5.5" from Claude Code's list), else its own name
 *  ("Opus 5.5" from "claude-opus-5-5"), "Default" for the CLI's own default. */
export function modelName(model: string | null | undefined, models: ModelOption[] | null): string {
  const m = findModel(model, models);
  const named = modelLabel(m?.resolvedModel) || (m && m.value !== "default" ? m.displayName : "");
  return named || modelLabel(model) || "Default";
}

/** "Opus 5.5 · High": the model, then the effort when it has one. */
export function pillText(value: RunsOn, models: ModelOption[] | null): string {
  return [modelName(value.model, models), effortLabel(value.effort)].filter(Boolean).join(" · ");
}

/** HT-59: the Coordinators' pill's title when their lines differ: how many run on which, the line most run on first
 *  ("28 on Opus 5.5 · Max, 2 on Sonnet 5.5 · High"). When they run on more than one CLI, each line names its CLI too
 *  ("28 on Claude Code · Opus 5.5 · Max, 2 on Claude 2 · Opus 5.5 · Max"). */
export function countsTitle(counts: { line: RunsOn; n: number }[], models: ModelOption[] | null, clis: ChatCli[]): string {
  const several = new Set(counts.map((c) => c.line.cli || CLAUDE_CODE)).size > 1;
  return counts.map(({ line, n }) => {
    const cli = several ? `${cliOf(line.cli, clis)?.name ?? line.cli} · ` : "";
    return `${n} on ${cli}${pillText(line, models)}`;
  }).join(", ");
}

/** The CLI a line runs on, from Settings → Coding CLIs; undefined when it is gone. */
export const cliOf = (cliId: string | null | undefined, clis: ChatCli[]) => clis.find((c) => c.id === (cliId || CLAUDE_CODE));

/** The kind of the CLI `id`: from Settings → Coding CLIs, else Claude Code for the built-in one. */
export const kindIn = (id: string | null | undefined, clis: ChatCli[]): ChatCli["kind"] =>
  cliOf(id, clis)?.kind ?? ((id || CLAUDE_CODE) === CLAUDE_CODE ? "claude_code" : "other");

/** A CLI's button in the popover's rail: its name, and why it can't run the chat. */
export const railTitle = (c: ChatCli) => (c.problem ? `${c.name}: ${c.problem}` : c.name);

/** A model's row in the popover: what it stands for today ("Sonnet 5.5"); the CLI's own default by its own name
 *  ("Default (recommended)"). */
export function optionName(m: ModelOption): string {
  if (m.value === "default") return m.displayName || "Default";
  return modelLabel(m.resolvedModel) || m.displayName || m.value;
}

/** The models the popover lists for `query` (by name, alias or full id; all for an empty one). The CLI's own default
 *  (Claude Code's "default") comes first, as the agent form has it. */
export function matchModels(models: ModelOption[], query: string): ModelOption[] {
  const q = query.trim().toLowerCase();
  if (!q) return models;
  return models.filter((m) => [optionName(m), m.displayName, m.value, m.resolvedModel ?? "", m.description].some((s) => s.toLowerCase().includes(q)));
}

/** Whether the list starts folded to its first four: not while searching, and not when the current model is further down. */
export function startsFolded(models: ModelOption[], current: string | null | undefined): boolean {
  const at = models.findIndex((m) => m === findModel(current, models));
  return models.length > FIRST_MODELS && at < FIRST_MODELS;
}

/** Whether `m` is the model a line saved (an empty one is the CLI's own default). */
export const isModel = (m: ModelOption, current: string | null | undefined, models: ModelOption[]) => findModel(current, models) === m;

/** HT-102: whether the popover lists that kind of CLI's models, and the efforts it offers for a model on it: the same as
 *  Settings → Defaults and the agent form (`models.ts`). */
export { effortsFor, listsModels } from "./models";

/** The line a model's pick saves: that model on `cliId`, the effort kept when the model takes it (`efforts`). */
export function pickModel(value: RunsOn | null, cliId: string, model: string | null, efforts: string[]): RunsOn {
  const effort = value?.effort && efforts.includes(value.effort) ? value.effort : null;
  return { cli: cliId, model, effort };
}

/** The line an effort's pick saves: the line's model on `cliId` (the chat's CLIs are all Claude Code accounts, which take
 *  the same models), with that effort; null: the CLI's own default. */
export function pickEffort(value: RunsOn | null, cliId: string, effort: string | null): RunsOn {
  return { cli: cliId, model: value?.model ?? null, effort };
}

/** The CLI's own default effort, in words. */
export const defaultEffort = (kind: ChatCli["kind"]) => `${KIND_LABEL[kind]}'s default`;

/** HT-123: a list of models longer than this gets a search beside its select in the panel. */
export const LONG_MODELS = 8;

/** HT-123: what the trigger ends with while projects of this request have a pick of their own: "1 change", "2 changes". */
export const changesText = (n: number) => `${n} ${n === 1 ? "change" : "changes"}`;

/** HT-123: the trigger's title: what the Chief answers on, with its CLI and effort, when a change applies, and how many
 *  projects of this request run on a pick of their own. */
export function triggerTitle(cliName: string, line: RunsOn, models: ModelOption[] | null, changes = 0): string {
  const own = changes === 0 ? "" : changes === 1 ? ". 1 project of this request runs on a pick of its own"
    : `. ${changes} projects of this request run on a pick of their own`;
  return `What the Chief answers on: ${cliName} · ${pillText(line, models)}. A change applies from the next message${own}`;
}

/** HT-123: the line a CLI's switch saves: the line's model on a CLI of the same kind (Claude Code accounts take the same
 *  models), else that CLI's own default; the effort kept when that CLI takes it. */
export function pickCli(value: RunsOn | null, cliId: string, clis: ChatCli[]): RunsOn {
  const kind = kindIn(cliId, clis);
  const model = value && kindIn(value.cli, clis) === kind ? value.model ?? null : null;
  return pickModel(value, cliId, model, effortsFor(kind, model, null));
}
