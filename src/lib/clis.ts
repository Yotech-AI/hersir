// The coding CLIs agents run on (Settings → Coding CLIs): what each kind offers in the agent form, and the rows of the
// Settings list. The backend checks the same rules (gizai-core clis.rs).
import type { ChatCli, Cli, CliCan, CliKind, CliStatus } from "../types";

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

/** HT-103: a CLI's line when it says you aren't signed in to it (`CliStatus::login` "no"), around what to type (`loginHint`).
 *  HT-106: beside it, Check again asks the CLI again; Hersir never signs in for you. */
export const NOT_SIGNED_IN = ["Not signed in. Type", "in a terminal, then Check again."] as const;
export const CHECK_AGAIN = "Check again";

/** HT-106: the signed-in mark on a CLI's row (`CliStatus::login`): a dot with its words, none while it is "unknown". */
export const LOGIN_WORDS: Record<CliStatus["login"], string | null> = { yes: "signed in", no: "not signed in", unknown: null };

/** HT-104: the switch on a Grok Build account (`Cli::claude_setup`): Grok Build reads your Claude Code setup unless it is off,
 *  and in Hersir's runs it is off unless this is on. */
export const GROK_CLAUDE_SETUP = "Load your Claude Code skills, MCP servers and hooks in Hersir's runs";

/** HT-100: every kind has its name; Settings offers those in `KINDS`. HT-106: an Other that speaks ACP (`acp`) is Other too. */
export const KIND_LABEL: Record<CliKind, string> = {
  claude_code: "Claude Code", codex: "Codex", opencode: "OpenCode", grok: "Grok Build", muse: "Muse Code", antigravity: "Antigravity",
  acp: "Other", other: "Other",
};
export const KINDS: CliKind[] = ["claude_code", "codex", "opencode", "grok", "muse", "antigravity", "acp", "other"];

/** HT-106: each kind's letter (the pills, Settings and the status bar); an Other CLI has its name's first letter. */
export const KIND_LETTER: Partial<Record<CliKind, string>> = { claude_code: "C", codex: "X", opencode: "O", grok: "G", muse: "M", antigravity: "A" };

/** HT-106: Other's two forms in Settings → Coding CLIs: `other` reads the CLI's output as plain text, `acp` speaks ACP with it
 *  (HT-101), started with its arguments. */
export const OTHER_FORMS: { kind: Extract<CliKind, "other" | "acp">; label: string }[] = [
  { kind: "other", label: "Reads plain text: cards only" },
  { kind: "acp", label: "Speaks ACP: chat and cards" },
];

/** The backend's words for a CLI whose kind can't run the chat (`gizai_core::clis::NO_CHAT`); the pills say `chatReason`'s. */
export const NO_CHAT_WORDS = "the chat runs on Claude Code only";
/** HT-106: why an Other that reads plain text isn't a choice for the Chief or the Coordinators (7.5's table). */
export const PLAIN_TEXT_ONLY = "reads plain text only: the chat needs a CLI that streams its answer and takes Hersir's tools";
/** HT-106: why a CLI you aren't signed in to isn't a choice in the pills. */
export const NOT_SIGNED_IN_SHORT = "not signed in";

/** HT-106: whether a CLI can run the chat with the Chief and the Coordinators (`can.chat`). Claude Code always can: its stand-in,
 *  while Settings → Coding CLIs can't be read, knows nothing of what it can do. */
export const canChat = (c: { kind: CliKind; can: CliCan }) => c.kind === "claude_code" || c.can.chat;

/** HT-106: why a CLI whose kind can't run the chat isn't a choice for it. */
export const cantChat = (c: { kind: CliKind }) => (c.kind === "other" ? PLAIN_TEXT_ONLY : `${KIND_LABEL[c.kind]} can't run the chat`);

/** HT-106: why a CLI isn't a choice in the Chief's and the Coordinators' pills, or null when it is: its kind can't run the chat,
 *  what the backend found (not found, a Codex too old for the chat, what its sign-in check said), or you aren't signed in. */
export function chatReason(c: ChatCli, login?: CliStatus["login"]): string | null {
  if (!canChat(c)) return cantChat(c);
  if (c.problem && c.problem !== NO_CHAT_WORDS) return c.problem;
  return login === "no" ? NOT_SIGNED_IN_SHORT : null;
}

/** HT-106: whether `c`'s reason (`chatReason`, in `problem`) is only that its kind can't run the chat: a card's run may still be
 *  on it (a project's pill). */
export const onlyCantChat = (c: ChatCli) => !!c.problem && (c.problem === NO_CHAT_WORDS || (!canChat(c) && c.problem === cantChat(c)));

/** HT-106: a CLI's limits line (Settings → Coding CLIs, Usage → Subscription) when it doesn't report them. */
export const noLimits = (name: string) => `${name} doesn't report your plan's limits to Hersir.`;

/** HT-106: what a CLI that runs the chat can't do, a line each of about 80 characters (7.5's table), in the table's order;
 *  none for Claude Code, the measure, or a kind that can't run the chat (its form or its reason says that). */
export function cantLines(name: string, c: { kind: CliKind; can: CliCan }): string[] {
  if (c.kind === "claude_code" || !c.can.chat) return [];
  const { can } = c;
  const efforts = EFFORTS_BY_KIND[c.kind].length > 0;
  return [
    !can.alwaysAllow && `${name} asks with Allow and Deny only: it has no Always allow.`,
    !can.textAsWritten && `${name}'s answer shows a message at a time, not as it is written.`,
    !can.says && `A message you send while ${name} answers waits in the queue.`,
    !can.context && `${name} doesn't say how full its context is: the status bar leaves it out.`,
    !can.limits && noLimits(name),
    !can.cost && `${name} doesn't report what a run costs: Usage shows a dash.`,
    !can.models && (efforts ? `${name} lists no models: you type the model.` : `${name} lists no models and no effort levels: you type the model.`),
    can.models && !efforts && `${name} takes no effort level.`,
  ].filter((l): l is string => !!l);
}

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
  const args = (c.kind === "other" || c.kind === "acp") && c.args ? ` ${c.args}` : "";
  return `${env}${prog}${args}`;
}

/** The name of the CLI an agent runs on; "Coding CLI" while the list loads. */
export function cliName(adapter: string | null | undefined, clis: Cli[] | null | undefined): string {
  const id = adapter || CLAUDE_CODE;
  return clis?.find((c) => c.id === id)?.name ?? (id === CLAUDE_CODE ? "Claude Code" : clis ? "Unknown CLI" : "Coding CLI");
}
