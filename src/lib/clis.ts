// The coding CLIs agents run on (Settings → Coding CLIs): what each kind offers in the agent form, and the rows of the
// Settings list. The backend checks the same rules (gizai-core clis.rs).
import type { Cli, CliKind } from "../types";

export const CLAUDE_CODE = "claude_code";

/** Settings → Coding CLIs' first line (HT-32, Figma frame 05): Hersir has no settings of its own for what a CLI settles. */
export const CLIS_TEXT = "Hersir starts the CLIs you already use, with their own settings, MCP servers and logins.";

export const KIND_LABEL: Record<CliKind, string> = { claude_code: "Claude Code", codex: "Codex", gemini: "Gemini", other: "Other" };
export const KINDS: CliKind[] = ["claude_code", "codex", "gemini", "other"];

/** What each kind of CLI does with the agent's folders (agent form → Folders); the backend's `cli::task_exec`. */
export const FOLDERS_NOTE: Record<CliKind, string> = {
  claude_code: "Claude Code may use each folder with its file tools, and can't edit or write files in a read folder.",
  codex: "Codex reads every folder anyway; it may write a read and change folder in its workspace-write sandbox, which covers its commands too.",
  gemini: "Gemini can't keep a folder read only, so it gets only the read and change folders.",
  other: "This CLI can't limit folders: Hersir passes it none of them.",
};

/** Effort levels per kind, lowest first; none for Gemini and Other. */
export const EFFORTS_BY_KIND: Record<CliKind, string[]> = {
  claude_code: ["low", "medium", "high", "xhigh", "max"],
  codex: ["minimal", "low", "medium", "high", "xhigh"],
  gemini: [],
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
