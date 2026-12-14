// The rules of the first start's onboarding (src/pages/OnboardingPage.tsx shows it): the coding CLIs found on this
// computer, the repositories a scan found as groups to tick, the projects finishing makes from them, what the agents
// may do, and the chat's first message.
import { CLAUDE_CODE } from "./clis";
import { relTime } from "./format";
import { suggestKey } from "./projectKey";
import type { Cli, CliStatus, FoundRepo, Project } from "../types";

export const STEPS = ["Welcome", "Projects", "Team", "Access", "Start"] as const;

/** The chat's first message when finishing made no projects, yours, word for word: finishing sends it
 *  (`gizai_core::onboarding::WELCOME`), and the last step shows it first, so nothing is sent in your name unseen. */
export const WELCOME = "Hi! I just installed Hersir and set up my team. Please welcome me, tell me in a few lines what you and the team can do, and ask whether I'd like help setting up agents, clients, projects, tasks or anything else.";

/** Where to read how to install Claude Code (the page docs/install.md links). */
export const CLAUDE_CODE_DOCS = "https://docs.claude.com/en/docs/claude-code";

/** The coding CLIs Hersir knows how to find besides the built-in Claude Code: `KNOWN` in src-tauri/src/clis.rs. */
export const KNOWN_CLIS = ["Codex", "Gemini", "OpenCode", "Cursor Agent", "Crush"];

/** The built-in template a new install's first team is made from already (`templates::SOFTWARE`). */
export const SEED_TEMPLATE = "software";

// ---- the coding CLIs ----

/** A CLI's key: its name in lower case (Settings → Coding CLIs gives each its own name). */
const cliKey = (c: { name: string }) => c.name.trim().toLowerCase();

// HT-15: `shell` goes along, so saving the list again keeps an account that is the command you type as it is
const bare = (c: CliStatus): Cli => ({ id: c.id, name: c.name, kind: c.kind, command: c.command, env: c.env, args: c.args, ...(c.shell ? { shell: true } : {}) });

/** A CLI found on this computer. */
export type CliRow = {
  key: string;
  cli: Cli;
  /** Claude Code: always in Settings → Coding CLIs. */
  builtIn: boolean;
  /** Why it can't run although it is found (on Windows, Claude Code without Git Bash). */
  problem?: string | null;
};

/** The CLIs in Settings → Coding CLIs whose program is found, or (HT-15) whose command you type started when it was tried
 *  (`listed`: list_clis), and the ones found but not listed yet (`found`: find_clis). Claude Code first, then the others in `KNOWN_CLIS`' order. */
export function cliRows(listed: CliStatus[], found: Cli[]): CliRow[] {
  const rows: CliRow[] = listed.filter((c) => !!c.path || (!!c.shell && !c.problem)).map((c) => ({ key: cliKey(c), cli: bare(c), builtIn: c.id === CLAUDE_CODE, problem: c.problem }));
  for (const c of found) if (!rows.some((r) => r.key === cliKey(c))) rows.push({ key: cliKey(c), cli: c, builtIn: false });
  const order = (r: CliRow) => (r.builtIn ? -1 : KNOWN_CLIS.findIndex((n) => n.toLowerCase() === r.key) + 1 || KNOWN_CLIS.length + 1);
  return rows.sort((a, b) => order(a) - order(b));
}

/** Whether Claude Code is installed: list_clis found its program. */
export const claudeCodeFound = (listed: CliStatus[]) => !!listed.find((c) => c.id === CLAUDE_CODE)?.path;

/** What the first step saves in Settings → Coding CLIs (save_clis takes the whole list, without the built-in Claude
 *  Code): what is listed, plus the ones found. Null when none is new. */
export function clisToSave(listed: CliStatus[], found: Cli[]): Cli[] | null {
  const now = listed.filter((c) => c.id !== CLAUDE_CODE);
  const add = found.filter((c) => !now.some((l) => cliKey(l) === cliKey(c)));
  return add.length ? [...now.map(bare), ...add] : null;
}

/** The CLI the agents that build get: Claude Code when it is found, else the first one found. None before it is saved. */
export const agentsCli = (rows: CliRow[]): string | null => (rows.find((r) => r.builtIn) ?? rows[0])?.cli.id || null;

/** Why there is no chat with the Chief after finishing (finish_onboarding gave none), shown above the board. */
export function noChatNote(claudeCode: boolean): string {
  return claudeCode
    ? "The Chief's chat couldn't start. You can start one on the Chat page."
    : "There's no chat with the Chief yet: it needs Claude Code, which isn't installed. Once it is, start one on the Chat page.";
}

// ---- the repositories a scan found ----

/** A repository whose HEAD moved in the last 90 days is ticked to start with. */
export const ACTIVE_DAYS = 90;
const DAY = 86_400_000;

/** The owner in a repository's link: "https://github.com/yotech-ai/hersir" and "git@gitlab.com:yotech-ai/hersir.git" →
 *  "yotech-ai". None for a path on this computer, or a link whose path starts in a home folder. */
export function ownerOf(url: string | null): string | null {
  const link = (url ?? "").trim();
  // scheme://[user@]host[:port]/path, or git's own user@host:path
  const path = /^(?:https?|ssh|git):\/\/(?:[^@/]+@)?[^/]+\/(.+)$/.exec(link)?.[1] ?? /^(?:[^@/:]+@)?[^/:]+:(?!\/)(.+)$/.exec(link)?.[1];
  const parts = (path ?? "").split("/").filter(Boolean);
  // Azure DevOps over SSH: ssh.dev.azure.com:v3/<organisation>/<project>/<repository>
  if (parts[0] === "v3" && link.includes("ssh.dev.azure.com")) parts.shift();
  return parts.length >= 2 && !/^[~.]/.test(parts[0]) ? parts[0] : null;
}

/** A name read from disk, on one line: it becomes a project's name and a line of the chat's first message. */
const oneLine = (s: string) => s.replace(/\s+/g, " ").trim();

const ACRONYMS = ["ai", "io", "ui", "ux", "it", "hq", "bv", "nv"];

/** A client's name from an owner: "groene-fiets" → "Groene Fiets", "yotech-ai" → "Yotech AI". A word that has a capital
 *  keeps its own ("ErwinWijnveld"). */
export function clientName(owner: string): string {
  const name = owner.split(/[-_.\s]+/).filter(Boolean)
    .map((w) => (/[A-Z]/.test(w) ? w : ACRONYMS.includes(w) ? w.toUpperCase() : w[0].toUpperCase() + w.slice(1)))
    .join(" ");
  return name || owner;
}

/** The repositories of one client, or your own work (`client` null): no link, or one under your own account. */
export type RepoGroup = { key: string; client: string | null; repos: FoundRepo[] };

/** One group per owner, the biggest first, then your own work. `you` is your account on the git host. Within a group
 *  the newest first, and the ones that are a project already last. */
export function groupRepos(repos: FoundRepo[], you: string | null): RepoGroup[] {
  const byOwner = new Map<string, FoundRepo[]>();
  const own: FoundRepo[] = [];
  for (const r of repos) {
    const owner = ownerOf(r.remoteUrl)?.toLowerCase();
    if (!owner || owner === you?.toLowerCase()) own.push(r);
    else byOwner.set(owner, [...(byOwner.get(owner) ?? []), r]);
  }
  const newest = (a: FoundRepo, b: FoundRepo) => Number(!!a.project) - Number(!!b.project) || (b.lastActivityAt ?? 0) - (a.lastActivityAt ?? 0);
  const groups: RepoGroup[] = [...byOwner].map(([key, rs]) => ({ key, client: clientName(ownerOf(rs[0].remoteUrl)!), repos: [...rs].sort(newest) }))
    .sort((a, b) => b.repos.length - a.repos.length || a.client!.localeCompare(b.client!));
  if (own.length) groups.push({ key: "", client: null, repos: [...own].sort(newest) });
  return groups;
}

export const isActive = (r: FoundRepo, now = Date.now()) => r.lastActivityAt != null && now - r.lastActivityAt <= ACTIVE_DAYS * DAY;

/** The repositories ticked to start with: the active ones that aren't a project yet. */
export const defaultPicks = (repos: FoundRepo[], now = Date.now()) => repos.filter((r) => isActive(r, now) && !r.project).map((r) => r.path);

/** A row's right side: "Laravel · 3d ago", or that it is a project already. */
export function repoLine(r: FoundRepo, now = Date.now()): string {
  if (r.project) return `Already a project: ${r.project}`;
  const when = r.lastActivityAt ? relTime(r.lastActivityAt, now) : "no commits";
  return [...r.stack, when].join(" · ");
}

/** "1 project, your own work", "7 projects for 3 clients". */
export function picksLine(groups: RepoGroup[], picked: string[]): string {
  const chosen = groups.map((g) => ({ g, n: g.repos.filter((r) => picked.includes(r.path)).length })).filter((x) => x.n > 0);
  const n = chosen.reduce((sum, x) => sum + x.n, 0);
  if (n === 0) return "No projects ticked";
  const clients = chosen.filter((x) => x.g.client !== null).length;
  const projects = n === 1 ? "1 project" : `${n} projects`;
  return clients === 0 ? `${projects}, your own work` : `${projects} for ${clients === 1 ? "1 client" : `${clients} clients`}`;
}

// ---- what finishing makes ----

export type NewProject = { client: string | null; name: string; key: string; repoPath: string; repoUrl: string | null; defaultBranch: string | null };

/** The project finishing makes for each ticked repository, under its group's client (`names`: the ones you renamed, by
 *  group key). A repository that `existing` has as a project already is left out, and no key of theirs is used again. */
export function projectsToMake(groups: RepoGroup[], picked: string[], names: Record<string, string>, existing: Pick<Project, "key" | "repoPath">[]): NewProject[] {
  const keys = existing.map((p) => p.key);
  const out: NewProject[] = [];
  for (const g of groups) {
    for (const r of g.repos) {
      if (!picked.includes(r.path) || r.project || existing.some((p) => p.repoPath === r.path)) continue;
      const key = freeKey(r.name, keys);
      keys.push(key);
      out.push({ client: g.client === null ? null : oneLine(names[g.key] ?? "") || g.client, name: oneLine(r.name) || key, key, repoPath: r.path,
        repoUrl: r.remoteUrl, defaultBranch: r.branch });
    }
  }
  return out;
}

/** A key none of `taken` is, 2 to 6 characters, as `gizai_core::projects::free_key` makes it. */
export function freeKey(name: string, taken: string[]): string {
  const base = (suggestKey(name) || "PRJ").padEnd(2, "P");
  const isTaken = (k: string) => taken.some((t) => t.toUpperCase() === k);
  let key = base;
  for (let n = 2; isTaken(key) && n < 100_000; n++) key = `${base.slice(0, 6 - String(n).length)}${n}`;
  return key;
}

// ---- what the agents may do ----

/** What the agents may do without asking, each level with the one before it. Balanced is one more folder under the
 *  Chief's Folders, set to read; Full speed is Claude Code's auto mode for every agent on Claude Code but the Chief.
 *  Both are an agent's own settings, so each can be changed later. */
export type Access = "careful" | "balanced" | "auto";
export const ACCESS: { key: Access; title: string; line: string }[] = [
  { key: "careful", title: "Careful", line: "Agents edit files and run the commands of their role." },
  { key: "balanced", title: "Balanced", line: "The Chief may also read everything in your projects folder." },
  { key: "auto", title: "Full speed", line: "Agents on Claude Code also run commands without asking. It still stops risky ones." },
];

/** The projects folder as the Chief would get it, and why the agent form refuses it (check_agent_folders). */
export type ChiefFolder = { path: string; problem: string | null };

/** A level's line, or why it can't be picked: Full speed needs Claude Code, Balanced a folder the Chief may have. */
export function accessLine(key: Access, claudeCode: boolean, folder: ChiefFolder | null): { line: string; off: boolean } {
  if (key === "auto" && !claudeCode) return { line: "Needs Claude Code, which isn't installed.", off: true };
  if (key !== "balanced") return { line: ACCESS.find((a) => a.key === key)!.line, off: false };
  if (!folder) return { line: "Needs a projects folder: pick one on the Projects step.", off: true };
  if (folder.problem) return { line: `The Chief can't read ${folder.path}: ${folder.problem}.`, off: true };
  return { line: `The Chief may also read everything in ${folder.path}.`, off: false };
}

/** The level that holds for the one picked: the highest one under it that can be picked. */
export function accessThatHolds(picked: Access, claudeCode: boolean, folder: ChiefFolder | null): Access {
  if (picked === "auto" && claudeCode) return "auto";
  return picked !== "careful" && folder && !folder.problem ? "balanced" : "careful";
}

// ---- the chat's first message ----

/** The most projects the first message lists by name. */
const LISTED = 20;

/** The chat's first message once finishing has made projects, yours, word for word: the last step shows it, so nothing
 *  is sent in your name unseen. It asks only for what the Chief can do: read its copies of the code, propose, plan
 *  cards. `folder`: where the projects came from, and `readable` whether the Chief may read it. */
export function firstMessage(folder: string | null, projects: Pick<NewProject, "client" | "name" | "key">[], readable = false): string {
  const lines = projects.slice(0, LISTED).map((p) => `- ${oneLine(p.name)} (${p.key})${p.client ? `, for ${oneLine(p.client)}` : ""}`);
  if (projects.length > LISTED) lines.push(`- and ${projects.length - LISTED} more`);
  return [
    `Hi! I just installed Hersir. It added these projects${folder ? ` from ${oneLine(folder)}` : ""}:`,
    ...lines,
    "",
    "Please read each project's README and CLAUDE.md in your copy of its code and propose a one-line goal for it. " +
      "Then ask me what to build first, and put those cards on the board." +
      (folder && readable ? ` You may read everything else in ${oneLine(folder)} too.` : ""),
  ].join("\n");
}
