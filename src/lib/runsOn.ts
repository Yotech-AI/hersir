// HT-22: Settings → Defaults and the agent form's "Default": what a run starts on (a coding CLI's account, a model and an
// effort, "a line"), in words, and what fits when the account changes. The backend resolves and checks the same lines
// (gizai-core runs_on.rs).
import type { Cli, CliKind, Member, RunsOn, RunsOnDefaults } from "../types";
import { CLAUDE_CODE, EFFORTS_BY_KIND, KIND_LABEL, kindOf } from "./clis";
import { effortLabel, modelLabel } from "./statusBar";

/** Settings → Defaults, word for word as the card has them. */
export const DEFAULTS_TITLE = "Defaults";
export const DEFAULTS_TEXT = "What the Chief and the agents start on. They use your coding CLI's own settings, MCP servers and logins; here you only pick the account, model and effort. At the text box you can pick something else for one request.";
export const PER_PROJECT = "Per project";
export const PER_PROJECT_NOTE = "Default follows the agents' line above";

/** The table's rows: who, what that is, and which line of the setting. */
export const DEFAULT_ROWS: { key: keyof RunsOnDefaults; who: string; text: string }[] = [
  { key: "chief", who: "The Chief", text: "Answers you and hands out the work." },
  { key: "coordinators", who: "Coordinators", text: "Each project's Coordinator: it plans the project's cards and runs its board." },
  { key: "agents", who: "Agents", text: "The agents that work the cards on the board." },
];

/** The lines before anything is read: the built-in Claude Code with its own model and effort. */
export const BUILTIN: RunsOn = { cli: CLAUDE_CODE, model: null, effort: null };

/** A CLI's name as Settings lists it; the id when it is gone. */
export function cliName(cliId: string | null | undefined, clis: Cli[] | null): string {
  const id = cliId || CLAUDE_CODE;
  return clis?.find((c) => c.id === id)?.name ?? (id === CLAUDE_CODE ? KIND_LABEL.claude_code : id);
}

/** "Claude 2 · Opus 5.5 · High": the account, then the model and effort when it has its own. */
export function lineText(r: RunsOn | null | undefined, clis: Cli[] | null): string {
  const line = r ?? BUILTIN;
  return [cliName(line.cli, clis), modelLabel(line.model), effortLabel(line.effort)].filter(Boolean).join(" · ");
}

/** The first choice of a select that follows a line: "Default · Claude 2 · Opus 5.5 · High". */
export const defaultChoice = (r: RunsOn | null | undefined, clis: Cli[] | null) => `Default · ${lineText(r, clis)}`;

/** The line on another account: the model stays on the same kind of CLI, the effort when the new kind takes it. */
export function onCli(line: RunsOn, cliId: string, clis: Cli[] | null): RunsOn {
  const was: CliKind = kindOf(line.cli, clis);
  const kind: CliKind = kindOf(cliId, clis);
  const effort = line.effort && EFFORTS_BY_KIND[kind].includes(line.effort) ? line.effort : null;
  return { cli: cliId, model: kind === was ? line.model ?? null : null, effort };
}

/** Whether two lines are the same (an empty model or effort is none). */
export function sameLine(a: RunsOn | null | undefined, b: RunsOn | null | undefined): boolean {
  const n = (r: RunsOn | null | undefined) => [r?.cli || CLAUDE_CODE, (r?.model ?? "").trim(), (r?.effort ?? "").trim()].join("\n");
  return n(a) === n(b);
}

/** The line an agent on Default follows outside a card: the chief line for the Chief, the coordinators line for a
 *  Coordinator, else the agents' line (a card's project may have its own). */
export function defaultLineOf(m: Pick<Member, "chatEnabled" | "coordinatorOf"> | null | undefined, d: RunsOnDefaults | null): RunsOn {
  if (!d) return BUILTIN;
  if (m?.chatEnabled) return d.chief;
  if (m?.coordinatorOf) return d.coordinators;
  return d.agents;
}

/** Which line of Settings → Defaults an agent's "Default" follows, in words. */
export function defaultLineName(m: Pick<Member, "chatEnabled" | "coordinatorOf"> | null | undefined): string {
  if (m?.chatEnabled) return "the Chief's line";
  if (m?.coordinatorOf) return "the Coordinators' line";
  return "the agents' line (or its card's project's line)";
}
