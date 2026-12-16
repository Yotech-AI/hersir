// The coding CLIs agents run on (Settings → Coding CLIs): what each kind offers in the agent form, and the rows of the
// Settings list. The backend checks the same rules (gizai-core clis.rs).
import type { Cli, CliCan, CliKind, CliStatus } from "../types";

export const CLAUDE_CODE = "claude_code";

/** HT-100: what a CLI can do when Hersir doesn't say (`CliStatus::can` is the backend's, from its kind): nothing. */
export const CAN_NOTHING: CliCan = {
  chat: false, asks: false, alwaysAllow: false, textAsWritten: false, says: false, context: false, limits: false, cost: false, models: false,
};

/** The built-in Claude Code while Settings → Coding CLIs can't be read: what it can do and its login not known. */
export const CLAUDE_STAND_IN: CliStatus = {
  id: CLAUDE_CODE, name: "Claude Code", kind: "claude_code", command: "", env: [], args: "", can: CAN_NOTHING, login: "unknown", loginHint: null,
};

/** Settings → Coding CLIs' first line (HT-32, Figma frame 05): Hersir has no settings of its own for what a CLI settles. */
export const CLIS_TEXT = "Hersir starts the CLIs you already use, with their own settings, MCP servers and logins.";

/** HT-103: OpenCode's line in Settings → Coding CLIs (the backend's `kinds::opencode::SETTINGS_LINE`): it asks only what your
 *  own OpenCode permissions say to ask, and has no sandbox. */
export const OPENCODE_ALLOWS = "OpenCode allows everything unless your OpenCode permissions say ask or deny.";

/** HT-103: a CLI's line when it says you aren't signed in to it (`CliStatus::login` "no"), around what to type (`loginHint`). */
export const NOT_SIGNED_IN = ["Not signed in. Type", "in a terminal, then open this page again."] as const;

/** HT-104: the switch on a Grok Build account (`Cli::claude_setup`): Grok Build reads your Claude Code setup unless it is off,
 *  and in Hersir's runs it is off unless this is on. */
export const GROK_CLAUDE_SETUP = "Load your Claude Code skills, MCP servers and hooks in Hersir's runs";

/** HT-100: every kind has its name; Settings offers only those in `KINDS`. */
export const KIND_LABEL: Record<CliKind, string> = {
  claude_code: "Claude Code", codex: "Codex", opencode: "OpenCode", grok: "Grok Build", muse: "Muse Code", antigravity: "Antigravity",
  acp: "ACP", other: "Other",
};
export const KINDS: CliKind[] = ["claude_code", "codex", "other"];

/** What each kind of CLI does with the agent's folders (agent form → Folders); the backend's `cli::task_exec`. HT-100: for
 *  the kinds Hersir starts; the others' own cards say what each does with folders. */
export const FOLDERS_NOTE: Record<Extract<CliKind, "claude_code" | "codex" | "other">, string> = {
  claude_code: "Claude Code may use each folder with its file tools, and can't edit or write files in a read folder.",
  codex: "Codex reads every folder anyway; it may write a read and change folder in its workspace-write sandbox, which covers its commands too.",
  other: "This CLI can't limit folders: Hersir passes it none of them.",
};

/** Effort levels per kind, lowest first; none for Other (HT-100: nor, yet, for the kinds Hersir can't start). HT-102: Codex's
 *  are each model's own, as its app server lists them (`models.ts`, `effortsFor`); these are the levels its models take, for
 *  when that list isn't in. Its `minimal` is gone: an agent that has it saved runs on low. */
export const EFFORTS_BY_KIND: Record<CliKind, string[]> = {
  claude_code: ["low", "medium", "high", "xhigh", "max"],
  codex: ["low", "medium", "high", "xhigh", "max", "ultra"],
  opencode: [], grok: [], muse: [], antigravity: [], acp: [],
  other: [],
};

export function kindOf(cliId: string | null | undefined, clis: Cli[] | null): CliKind {
  const id = cliId || CLAUDE_CODE;
  return (clis?.find((c) => c.id === id)?.kind as CliKind | undefined) ?? (id === CLAUDE_CODE ? "claude_code" : "other");
}

/** "CLAUDE_CONFIG_DIR=~/.claude-2" lines → the list the backend takes. */
export function parseEnv(text: string): string[] {
  return text.split("\n").map((l) => l.trim()).filter(Boolean);
}

/** One line under a CLI in the list: what it runs. */
export function cliSummary(c: Cli & { path?: string | null }): string {
  const prog = c.path || c.command || "found when needed";
  const env = c.env.length ? `${c.env.join(" ")} ` : "";
  const args = c.kind === "other" && c.args ? ` ${c.args}` : "";
  return `${env}${prog}${args}`;
}

/** The name of the CLI an agent runs on; "Coding CLI" while the list loads. */
export function cliName(adapter: string | null | undefined, clis: Cli[] | null | undefined): string {
  const id = adapter || CLAUDE_CODE;
  return clis?.find((c) => c.id === id)?.name ?? (id === CLAUDE_CODE ? "Claude Code" : clis ? "Unknown CLI" : "Coding CLI");
}
