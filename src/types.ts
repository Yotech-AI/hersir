// Mirrors gizai-core models (camelCase on the wire).
export type Client = {
  id: string; name: string; legalName?: string | null; kind: string; vatNumber?: string | null; cocNumber?: string | null;
  iban?: string | null; email?: string | null; phone?: string | null; website?: string | null; street?: string | null;
  postalCode?: string | null; city?: string | null; country?: string | null; currency: string; paymentTermsDays?: number | null;
  status: string; notesMd?: string | null; mainContact?: string | null; openTasks: number; projects: number; updatedAt: number;
};
export type ClientInput = {
  name: string; legalName?: string | null; kind?: string | null; vatNumber?: string | null; cocNumber?: string | null;
  iban?: string | null; email?: string | null; phone?: string | null; website?: string | null; street?: string | null;
  postalCode?: string | null; city?: string | null; country?: string | null; paymentTermsDays?: number | null;
  status?: string | null; notesMd?: string | null;
};
export type Contact = { id: string; clientId: string; name: string; role?: string | null; email?: string | null; phone?: string | null; isPrimary: boolean };
export type Person = { id: string; name: string; handle: string; title?: string | null; email?: string | null; openTasks: number };
export type Project = {
  id: string; clientId?: string | null; clientName?: string | null; number: string; key: string; name: string; status: string;
  color?: string | null; goalMd?: string | null; repoPath?: string | null; repoUrl?: string | null; defaultBranch: string;
  /** The team whose board its cards are on (GA-225): its own, else the first team. */
  teamId?: string | null; teamName?: string | null;
  budgetAmountMinor?: number | null; budgetHours?: number | null; openTasks: number; doneTasks: number; updatedAt: number;
  /** AI usage: the API cost of the runs on its cards this month (UTC), an estimate at API prices; and how many of those runs
   *  have an unknown cost (tokens but no cost: a CLI that reports none). */
  aiCostUsdMicros: number; aiUnknownCostRuns: number;
  /** How a new worktree is prepared: paths copied from the main checkout, the install of what is missing, a setup command. */
  worktreeCopy: string[]; worktreeInstall: boolean; worktreeSetup?: string | null;
  /** Team Lead may merge (GA-86): the Team Lead may merge a pull request QA passed, once its checks are green. Off by default. */
  leadMayMerge?: boolean;
  /** Screenshots (GA-182, contract CP; project form → Preview). */
  screenshots: ProjectScreenshots;    // (SB1)
  previewCommand: string | null;      // null or "": no preview          (SB2)
  previewStartSecs: number;           // 120, 10–600                     (SB2)
  /** Test runs at once (GA-212): how many of its cards may be in a test run (a run on a card in a Testing column) at the
   *  same time, 1–20. null: no limit of its own. */
  testRunsAtOnce?: number | null;
  /** Docs: the project is listed in the sidebar's Docs section, with its own Docs page there. Off by default. */
  devDocs?: boolean;
  /** Docs: the sections switched off on its Docs page (reference, guides, api, changelog, decisions, mcp). Empty: all on. */
  docsOff?: string[];
  /** HT-22: its own line (Settings → Defaults → Per project); null or absent: Default, the agents' line. */
  runsOn?: RunsOn | null;
  /** HT-155: its website, and what was read from it in the background after a save and on Refresh. */
  websiteUrl?: string | null;          // http(s) only
  site?: ProjectSite | null;           // null: never read
  siteIcon?: string | null;            // "data:image/png;base64,…", 64 × 64, or null: show the colour dot
};
/** HT-155: what a project's website said when it was last read. `error` is one of: "The site didn't answer.", "The site
 *  sent no web page.", "The site has no icon.", "The page is too big to read.", "That address isn't allowed.". */
export type ProjectSite = {
  title: string | null; description: string | null; siteName: string | null; imageUrl: string | null;
  fetchedAt: number;                 // ms
  error: string | null;              // one short line for the project page, or null
};
/** HT-22: what a run starts on: a coding CLI's id (Settings → Coding CLIs, "claude_code" for the built-in Claude Code), a
 *  model and an effort; a null model or effort is the CLI's own default. */
export type RunsOn = { cli: string; model?: string | null; effort?: string | null };
/** HT-23: a pick sent with a chat message: the project named with @ (by its key) and the line its cards made from that
 *  message run on. */
export type RunsOnPick = { project: string; runsOn: RunsOn };
/** HT-22: Settings → Defaults: what the Chief, the Coordinators and the agents start on. */
export type RunsOnDefaults = { chief: RunsOn; coordinators: RunsOn; agents: RunsOn };
/** HT-59: what the Coordinators' next turns run on: the line, or null when they differ, and how many run on each line. */
export type CoordinatorsRunsOn = { line: RunsOn | null; counts: { line: RunsOn; n: number }[] };
/** HT-22: the line a card's next run uses, and where it comes from (in this order: the card's own pick, the agent's own, the
 *  project's, the agents' default). */
export type ResolvedRunsOn = { cli: string; model: string | null; effort: string | null; from: "card" | "agent" | "project" | "default" };
export type ProjectScreenshots = {
  on: boolean;                                                // true
  sizes: { name: string; width: number; height: number }[];   // 1–4 sizes; width 320–3840, height 320–2400;
                                                              // default Desktop 1280×800 and Mobile 390×844
  bothThemes: boolean;                                        // false
  fullPage: boolean;                                          // false
};
export type ProjectInput = {
  clientId?: string | null; name: string; key: string; status?: string | null; goalMd?: string | null; repoPath?: string | null; repoUrl?: string | null;
  defaultBranch?: string | null; color?: string | null; budgetAmountMinor?: number | null; budgetHours?: number | null;
  /** Left out (null): kept as they are. */
  worktreeCopy?: string[] | null; worktreeInstall?: boolean | null; worktreeSetup?: string | null;
  /** Left out (null): kept as it is. Only a person sets it (here, in the app). */
  leadMayMerge?: boolean | null;
  /** Screenshots (GA-182, contract CP; project form → Preview). Left out (null): kept as they are. The Preview command is
   *  set only by a person, in the app; "" removes it. */
  screenshots?: ProjectScreenshots | null;  // (SB1)
  previewCommand?: string | null;     // null or "": no preview          (SB2)
  previewStartSecs?: number | null;   // 120, 10–600                     (SB2)
  /** Test runs at once (GA-212): 1–20; 0 removes it (no limit of its own). Left out (null): kept as it is. */
  testRunsAtOnce?: number | null;
  /** Docs on or off. Left out (null): kept as it is (off for a new project). */
  devDocs?: boolean | null;
  /** The Docs page's sections to switch off; others the page doesn't know are left out. Left out (null): kept as they are. */
  docsOff?: string[] | null;
  /** The project's team (GA-225). Left out (null): the first team for a new project, kept on an edit. Another team moves the
   *  project and all its cards there; refused while one of its cards has a run live or starting. */
  teamId?: string | null;
  /** HT-155: its website, http:// or https:// only, else refused with "Use a website address that starts with http:// or
   *  https://." and nothing is saved. "" removes it with what was read; left out (null): kept as it is. A new address is
   *  read in the background: saving doesn't wait for it. */
  websiteUrl?: string | null;
};
/** What moving a project to another team does, for the project form's question (GA-225). `cards`: all of them, archived
 *  ones included: they all move. */
export type TeamMove = { project: string; from: string; to: string; cards: number };
export type Label = { id: string; name: string; color?: string | null };
export type Task = {
  id: string; identifier: string; projectId?: string | null; projectName?: string | null; projectColor?: string | null;
  title: string; descriptionMd: string; acceptanceMd?: string | null; stateId: string; stateName: string; stateCategory: string;
  priority: number; assigneeId?: string | null; assigneeName?: string | null; assigneeKind?: string | null; labels: Label[];
  hold?: string | null; holdReason?: string | null;
  /** When the current hold was set (ms); none without a hold. A new hold has a new time, also after a cleared one. */
  holdAt?: number | null;
  /** GA-261: which hold it is, when that matters: `waiting_for_ok` (HOLD_WAITING_FOR_OK) for the one the Chief's change put on
   *  after a tool from outside Hersir in the chat, which only you take off. */
  holdKind?: string | null;
  bounceCount: number; failCount: number; sortKey: string;
  branch?: string | null;
  /** The card's pull request on GitHub or Bitbucket, and its state as Gizai last saw it. */
  prUrl?: string | null; prState?: PullState | null;
  /** On: the QA Agent tests the card before Review. Off: it goes straight to Review (a small fix). */
  testing: boolean;
  createdAt: number; updatedAt: number;
  /** Archived from Done: when, and who archived it. Null for a card on the board. */
  archivedAt?: number | null; archivedBy?: string | null;
  /** Run this for me: while the card is on hold, the commands its latest run asks you to run; Done, continue resumes that run. */
  runForMe?: string[];
  /** On hold for a decision, and the question is with the Team Lead (GA-70): it answers, or asks you. It doesn't wait for you meanwhile. */
  withLead?: boolean;
  /** HT-56: while its question is with its project's Coordinator (withLead), that Coordinator's name ("HT Coordinator"); null while
   *  it is with the Chief (a project without a Coordinator). */
  withCoordinator?: string | null;
  byHand: boolean;         // pinned to a person: agents leave it alone
  /** Screenshots before Review (GA-182, contract CP; the card's Properties). */
  screenshots: boolean | null;        // null: the project's switch       (SB1)
  /** Builds on (GA-228): the cards it builds on that aren't merged yet, by number. It waits for them: no agent takes it,
   *  and Run is refused, until they are in Deploy or Done. Empty: it waits for none. */
  waitsFor?: string[];
  /** HT-111: the batch it is in, or whose QA card it is; null for a card in no batch. */
  batchId?: string | null;
};
/** HT-111: a card of a batch, in the batch's order (`pos` from 1). `merged`: its pull request is merged into the batch's
 *  feature branch. */
export type BatchCard = {
  id: string; identifier: string; title: string; column: string; category: string; pos: number; merged: boolean;
  hold?: string | null;
};
/** HT-111: a batch of related cards: its feature branch (hersir/batch-<name>), its cards in order, and the QA card Hersir
 *  makes once every card is merged into the feature branch. `mergedAt`: when its pull request into main was merged. */
export type Batch = {
  id: string; projectId: string; name: string; branch: string; qaTaskId?: string | null; qaTask?: string | null;
  mergedAt?: number | null; createdAt: number; cards: BatchCard[];
};
/** A card a card builds on, or one that builds on it (GA-228). `merged`: in a Deploy or Done column (archived ones too). */
export type BuildsOnCard = {
  id: string; identifier: string; title: string; projectId?: string | null; column: string; category: string;
  merged: boolean; hold?: string | null; archived: boolean;
};
/** A card's Builds on and Needed by (the cards that build on it), each by number. */
export type BuildsOn = { buildsOn: BuildsOnCard[]; neededBy: BuildsOnCard[] };
export type PullState = "open" | "draft" | "merged" | "closed";
/** A card's pull request; `note` says something worth knowing (uncommitted changes left out, what a merge cleaned up). */
export type PullInfo = { url: string; number?: number | null; state: PullState; note?: string | null };
/** Every field optional; "" clears an optional value. */
export type TaskPatch = Partial<{
  title: string; descriptionMd: string; acceptanceMd: string; priority: number; assigneeId: string; pinnedActorId: string;
  dueOn: string; hold: string; holdReason: string;
  /** The Testing switch. */
  testing: boolean;
  /** Screenshots before Review (GA-182, contract CP): left out keeps it. */
  screenshots: boolean | null;        // null: the project's switch       (SB1)
}>;
export type TaskFilter = { projectId?: string | null; openOnly?: boolean };
export type Comment = { id: string; authorId: string; authorName: string; authorKind: string; bodyMd: string; runId?: string | null; createdAt: number };
export type ChangeEntry = { at: number; actorName?: string | null; table: string; op: string; diff: unknown };
/** GA-306: what a move, archive or restore of several cards did: the ids of the cards that went, and the cards skipped with
 *  the reason a single move or archive gives ("An agent is working on this card"). */
export type BulkResult = { done: string[]; skipped: { identifier: string; reason: string }[] };
export type TeamSummary = { id: string; name: string };
export type Member = {
  actorId: string; name: string; kind: string; roleKey: string; title?: string | null; adapter?: string | null; instructionsMd?: string | null;
  handle: string; status: string; isLead: boolean;
  /* HT-21: no permission mode and no allowed commands: Hersir has no tool rules of its own. */
  model?: string | null; wakeup?: string | null; heartbeatMinutes?: number | null;
  budgetUsdMicros?: number | null; lastHeartbeatAt?: number | null; chatEnabled: boolean;
  /** Claude Code --effort; null = Claude Code's default. */
  effort?: string | null;
  /** Cards it works on at once (1 when absent). */
  maxRuns?: number;
  /** The Team Lead checks the board this often (minutes); null = off. */
  boardCheckMinutes?: number | null;
  boardCheckedAt?: number | null;
  /** Why its board check stopped (three failed checks in a row); null = not paused. */
  boardCheckPaused?: string | null;
  /** Folders besides its worktree its file tools may read, or read and change. */
  folders?: AgentFolder[];
  /** Its CLI's own tools as saved: web search, fetching pages, built-in tools. HT-20: the agent form has no Tools section;
   *  it changes only the Chief's Auto for tools from outside Hersir (GA-418). HT-21: only get_agent gives them. */
  cliTools?: CliTools;
  /** Its runs get a Memory section and its learned lines are kept (on when absent). */
  useMemory?: boolean;
  /** The agent whose memory folder it shares, the group's owner (GA-96); null or absent: its own folder. */
  sharesMemoryWith?: string | null;
  /** HT-44: the id of the project it is the Coordinator of; null or absent for every other agent and for people. */
  coordinatorOf?: string | null;
  /** HT-22: Runs on, Model and Effort on "Default": it follows its default line (the chief line for the Chief, the
   *  coordinators line for a Coordinator, else its card's project's line, else the agents' line); `adapter`, `model` and
   *  `effort` are its own line, kept for later. */
  runsOnDefault?: boolean;
};
/** A folder an agent's file tools may use besides its worktree: "read", or "change" (read and change). */
export type AgentFolder = { path: string; access: "read" | "change" };
/** What the agent form shows next to a folder: why it's refused, or a warning. `path` as it would be saved. */
export type FolderCheck = { path: string; error?: string | null; warning?: string | null };
/** A coding CLI agents run on (Settings → Coding CLIs); "claude_code" is the built-in Claude Code. HT-100: the kinds of
 *  docs/research/every-coding-cli.md; Settings offers those Hersir can start (`KINDS` in src/lib/clis.ts). */
export type CliKind = "claude_code" | "codex" | "opencode" | "grok" | "muse" | "antigravity" | "acp" | "other";

/** What a kind of CLI can do as Hersir drives it (gizai_agents::wire::Abilities). */
export type CliCan = {
  chat: boolean; asks: boolean; alwaysAllow: boolean; textAsWritten: boolean; says: boolean;
  context: boolean; limits: boolean; cost: boolean; models: boolean;
};
export type Cli = {
  /** Empty for a new one: saving gives it an id. */
  id: string; name: string; kind: CliKind;
  /** The program: a path or a name on your login shell's PATH. With `shell`: the command you type (`claude2`). */
  command: string;
  /** NAME=value lines, e.g. CLAUDE_CONFIG_DIR=~/.claude-2: an account set up before HT-15 keeps them, read only. */
  env: string[];
  /** Other only: the arguments, with {prompt} and {model}. */
  args: string;
  /** HT-15: `command` is what you type in a terminal (an alias, a function or a script), started through your own shell
   *  and tried once before it is saved. Absent or false: a program, started directly. */
  shell?: boolean;
  /** HT-104, Grok Build only: its runs load your Claude Code setup (skills, rules, MCP servers and hooks). Absent or false:
   *  off, as Hersir starts it by default. */
  claudeSetup?: boolean;
};
/** A CLI and the program that would run; `problem` when it isn't found, or (HT-15) what the shell said when the command
 *  you type didn't start. `version`: what that command printed for --version. `chief`: the chat with the Chief runs on
 *  it; `agents`: the other agents on it, by name. HT-100: `can`, what its kind can do; `login` and `loginHint`, below. */
export type CliStatus = Cli & {
  path?: string | null; problem?: string | null; version?: string | null; chief?: boolean; agents?: string[];
  can: CliCan;
  /** "yes", "no" or "unknown" (the CLI has no way to tell, or wasn't asked yet). */
  login: "yes" | "no" | "unknown";
  /** What to type to sign in, like `codex login`; null for a kind without one. */
  loginHint: string | null;
};
/** A model Claude Code offers (its /model list). */
export type ModelOption = { value: string; resolvedModel?: string | null; displayName: string; description: string; supportsEffort: boolean; effortLevels: string[] };
export type Wakeup = "manual" | "on_assign" | "heartbeat";
export type AgentInput = {
  name: string; roleKey: string; title?: string | null; adapter?: string; model?: string | null; instructionsMd?: string | null;
  wakeup?: Wakeup; heartbeatMinutes?: number | null; budgetUsdMicros?: number | null;
  /** Answers on the Chat page; null/absent leaves it unchanged on update. */
  chatEnabled?: boolean | null;
  /** Claude Code --effort; null = Claude Code's default. */
  effort?: string | null;
  /** Cards it works on at once (1–10); null leaves it unchanged on update. */
  maxRuns?: number | null;
  /** The Team Lead's board check every this many minutes (5–1440), 0 = off; null leaves it unchanged on update. */
  boardCheckMinutes?: number | null;
  /** Its folders; null/absent leaves them unchanged on update (none for a new agent). */
  folders?: AgentFolder[] | null;
  /** Memory for its runs; null/absent: on for a new agent, unchanged on update. */
  useMemory?: boolean | null;
  /** The id of the agent whose memory folder it shares (that agent's group's owner when it shares one; never the Team
   *  Lead), "" for its own folder (GA-96); null/absent: its own folder for a new agent, unchanged on update. */
  sharesMemoryWith?: string | null;
  /** HT-22: on "Default" (true) or on its own Runs on, Model and Effort (false); null/absent: Default for a new agent that
   *  names no Runs on, model or effort, unchanged on update. */
  runsOnDefault?: boolean | null;
};
/** A column's category: its name can change, the gates key off this. Deploy: merged, not deployed yet (worked by you). */
export type StateCategory = "backlog" | "ready" | "in_progress" | "testing" | "review" | "deploy" | "done" | "cancelled";
/** A board column. auto: the agents on it (agentIds, in order) pick up its cards by themselves; Manual: only Run starts one.
 * nextStateId: the column its cards go to next. Backlog, Review, Done and Cancelled columns take no agents and are never Auto. */
export type WorkflowState = { id: string; name: string; category: string; wipLimit?: number | null; color?: string | null; sortKey: string;
  auto?: boolean; nextStateId?: string | null; agentIds?: string[];
  /** Gone with label routing (GA-49): Gizai no longer sends it; only older test fixtures still carry it. */
  ownerRole?: string | null };
/** A branch of the organisation chart: the team's agents with one of its roles. */
export type Branch = { key: string; name: string; roles: string[] };
export type Team = { id: string; name: string; members: Member[]; states: WorkflowState[]; labels: Label[]; branches?: Branch[];
  /** Gone with label routing (GA-49): Gizai no longer sends routing rules; only older test fixtures still carry it. */
  rules?: unknown[] };
/** Changes to a column; only what is given changes. nextStateId "" clears it; afterId "" moves it to the front. */
export type ColumnInput = { name?: string; agentIds?: string[]; auto?: boolean; nextStateId?: string; afterId?: string };
/** What removing a column does, for its confirm. blocked: why it can't be removed now (the bin's tooltip). */
export type ColumnRemoval = { cards: number; archived: number; defaultTarget?: string | null; relinked: string[]; unlinked: string[]; blocked?: string | null };
/** A label with the number of cards that carry it. */
export type LabelInfo = { id: string; name: string; color?: string | null; cards: number };
/* Team templates (GA-226, contract TT; the file is docs/team-template-format.md). TemplateSource holds one of a built-in's
 * key, the path of a file the person picked, or the file's text. */
export type TemplateSource = { builtin?: string; path?: string; json?: string };
export type TemplateWarning = { agent: string | null; field: string; kind: "email" | "path" | "url" | "secret"; excerpt: string };
export type TemplatePlanAgent = { name: string; fileName: string; role: string; cliName: string; model: string | null; effort: string | null;
  missingServers: string[]; active: boolean };
export type TemplatePlan = { teamName: string; columns: { name: string; kind: string; auto: boolean; next: string | null; agents: string[] }[];
  agents: TemplatePlanAgent[]; labelsAdded: string[]; notes: string[] };
// check_team_export(teamId) -> TemplateWarning[]                      (writes nothing)
// save_team_template(teamId, path) -> void                             (writes the file, format 1)
// team_templates() -> { key: string; name: string; description: string }[]
// preview_team_template(source: TemplateSource) -> TemplatePlan        (a refusal is an error string)
// import_team_template(source: TemplateSource, name: string) -> string  (the new team's id)
export type AppInfo = { version: string; data_dir: string; selftest: boolean; you_id: string; start_route?: string | null; selftest_mode?: string | null; data_label?: string | null };
/** Hersir's own log (GA-281, src-tauri's logs.rs): the logs folder, this start's log (full paths; current is "" when this
 *  Hersir keeps none), and the previous start that ended without quitting, until it is dismissed. Times are ISO 8601 UTC
 *  ("2026-11-13T14:50:26Z"); lastWrittenAt is its log's modification time, at most a minute before it ended. */
export type LogsInfo = {
  folder: string;
  current: string;
  unexpectedEnd: { file: string; startedAt: string; lastWrittenAt: string } | null;
};
/** What the first start's onboarding saves (GA-162): your name, the team's, and the id of a CLI in Settings → Coding CLIs
 *  for the Backend, Frontend, QA and DevOps Agents (null: they stay where the seed put them). */
export type OnboardingInput = { youName: string; teamName: string; agentsCli: string | null;
  /** The chat's first message instead of the welcome; null: the welcome. */
  firstMessage?: string | null };
/** A git repository scan_projects_folder found: origin's link written as a project's is, what its top files say it is
 *  built with, when its HEAD last moved (ms), and the project that has its folder already. */
export type FoundRepo = { path: string; name: string; remoteUrl: string | null; branch: string | null; stack: string[]; lastActivityAt: number | null;
  project: string | null };
/** `problems`: what couldn't be read, as sentences to show. */
export type ProjectScan = { folder: string; repos: FoundRepo[]; problems: string[] };
export type Doc = { id: string; projectId?: string | null; title: string; bodyMd: string; currentVersion: number; updatedAt: number;
  /** "memory" for a memory note (GA-19), with its path like "Chief/Notes"; "doc" for a project's. */
  kind?: string; path?: string | null };
export type DocVersion = { version: number; authorName?: string | null; createdAt: number };
export type FileRow = { id: string; name: string; mime?: string | null; sizeBytes: number; sha256: string; createdAt: number };
export type FileOwner = "client" | "project" | "task" | "comment" | "doc";

// ---- Screenshots (GA-182, contract CS) ----
export type ScreenshotSet = {
  runId: string;
  agentId: string;
  agentName: string;
  role: string | null;           // "frontend", "design", "qa", …
  outcome: string | null;        // "ready_for_testing", "qa_pass", "qa_fail", "needs_decision"; null without a result line
  status: "succeeded" | "failed" | "cancelled" | "timed_out";
  endedAt: number;               // ms since 1970
  commit: string | null;  // the run's head_sha: the commit in each run's heading
  shots: Screenshot[];           // by file name
  leftOut: string[];             // "13-board.png: over the limit of 12 a run", "notes.txt: not an image"
  preview: string | null;        // why there was no preview, when there wasn't: "It didn't answer on port 47130 in 120 s"
};
export type Screenshot = {
  fileId: string;
  name: string;                  // "01-board-with-cards-desktop-dark.png"
  caption: string;               // from captions.json, else made from the name
  width: number;
  height: number;
  sizeBytes: number;
  sha256: string;                // the same picture in two runs has the same hash: Compare says "Unchanged"
};
export type AddFilesResult = { added: FileRow[]; failed: string[] };

export type RunEvent =
  | { kind: "init"; session_id: string; model: string }
  | { kind: "text"; text: string }
  | { kind: "tool_use"; name: string; summary: string }
  | { kind: "tool_result"; is_error: boolean; preview: string }
  | { kind: "result"; is_error: boolean; subtype: string; text: string; cost_usd?: number | null; input_tokens: number; output_tokens: number; num_turns: number;
      /** HT-11: the part of input_tokens read from the prompt cache (absent in a run log from before). */
      cache_read_tokens?: number }
  | { kind: "other"; raw_type: string }
  /** A note from Gizai, such as a folder the run goes without. */
  | { kind: "note"; text: string }
  /** The MCP servers Claude Code's init line names, with their state (connected, failed, needs-auth). */
  | { kind: "mcp_servers"; servers: { name: string; status: string }[] }
  /** A tool call the CLI refused: it needed an approval nobody can give in a headless run. */
  | { kind: "refused"; tool: string; input: string; reason: string }
  /** HT-19: the run asks whether a tool may run; the question waits under Waiting for you in the chat (answerPermission). */
  | { kind: "permission_ask"; request_id: string; tool: string; input: unknown; suggestions: unknown[] };
export type SeqEvent = { seq: number; event: RunEvent };
/** How a run ended, from its HERSIR_RESULT line (GIZAI_RESULT before GA-434); `deployed` is the DevOps Agent's. */
export type RunOutcome = "ready_for_testing" | "qa_pass" | "qa_fail" | "needs_decision" | "deployed" | "no_result" | "error";
export type Run = {
  id: string; agentId: string; agentName: string; taskId?: string | null; roleKey?: string | null; trigger: string; status: string;
  outcome?: RunOutcome | null; summaryMd?: string | null; createdAt: number; startedAt?: number | null; endedAt?: number | null;
  costUsdMicros: number; inputTokens: number; outputTokens: number; branch?: string | null; worktreePath?: string | null;
  sessionId?: string | null; error?: string | null; logPath: string;
  /** The commit its worktree was at when it started. */
  baseSha?: string | null;
  /** The id of the coding CLI it ran on. */
  adapter?: string | null;
  /** The commit its worktree was at when it ended; null while it runs and for runs from before Gizai saved it. */
  headSha?: string | null;
  /** The tool calls its CLI refused (Refused in this run): Claude Code reports them, other CLIs don't. */
  refused?: Refusal[];
  /** Gizai's own nudge after a run ended without its result line (trigger result_nudge; before GA-31 it was a nudge too). */
  nudged?: boolean;
  /** Run this for me: the commands its needs_decision result asks you to run for it. */
  runForMe?: string[];
  /** The memory notes its prompt was given (GA-19). */
  memory?: GivenNote[];
  /** It ended asking for a decision and the Team Lead took the question (GA-70): what it did with it. */
  lead?: LeadAnswer | null;
  /** A Team Lead's run on a question (trigger question, GA-70): the card the question is on. */
  questionTaskId?: string | null;
  /** HT-11: how many of its input tokens the CLI read from its prompt cache (part of inputTokens; 0 when it didn't say). */
  cacheReadTokens?: number;
  /** HT-26: the model it ran with (null: the CLI's own default). */
  model?: string | null;
};
/** What the Team Lead did with a run's question (GA-70). state: asking (it looks at it now), answering (it answered and Gizai
 *  continues the agent), answered, escalated (it asked you in the chat), dropped (the card moved on before it was done),
 *  skipped (it can't run here, reason says why: the question went to you as before) or limit (the limits sent it to you,
 *  reason says which). */
export type LeadAnswer = {
  state: "asking" | "answering" | "answered" | "escalated" | "dropped" | "skipped" | "limit" | string;
  leadId?: string | null;
  /** HT-56: the name of the project's Coordinator that took the question ("HT Coordinator"); null when the Chief took it. */
  coordinator?: string | null;
  /** The Team Lead's run on the question. */
  runId?: string | null;
  /** Escalated: why you decide. */
  reason?: string | null;
  /** Answered: the start of its answer (the card's comment has it all). */
  answer?: string | null;
  /** The memory note the answer was kept in. */
  note?: string | null;
  /** What the Team Lead's run on it cost (it counts toward the Team Lead's budget). */
  costUsdMicros: number;
  /** You answered after it escalated, and the Team Lead kept your answer in memory. */
  learned?: boolean;
  /** Escalated: the Team Lead's comment that asks you. */
  commentId?: string | null;
};
/** A memory note a run's prompt was given: its path, its length and how much of it the prompt showed (less when cut). */
export type GivenNote = { path: string; chars: number; shown: number };
/** A note in Gizai's Memory (GA-19): a doc of kind memory, with a path like "Chief/Notes". */
export type MemoryNote = { id: string; path: string; scope: "shared" | "agent"; ownerId?: string | null; bodyMd: string; currentVersion: number;
  updatedAt: number; updatedBy?: string | null; chars: number };
/** How full Memory is (HT-90): the characters of the Chief's notes in Chief/ outside Chief/Archive/, and the limit (10,000). */
export type MemorySize = { chars: number; limit: number };
/** HT-113: a team's rules (Settings → Team, `gizai_core::team_rules::TeamRules`): the text every Coordinator of the team and the
 *  Chief get, its length in characters and the most it may have (3,000). */
export type TeamRules = { teamId: string; teamName: string; text: string; chars: number; max: number };
/** What saving a memory note did. */
export type MemorySaved = { id: string; path: string; version: number; created: boolean };
/** A memory search result: the note (without its text) and the line that matched. */
export type MemoryHit = { note: MemoryNote; snippet: string };
/** A note's last saved version (Memory → Recently changed): who wrote it, the run and its card when a run did, and when. */
export type MemoryChange = { note: MemoryNote; version: number; at: number; authorId?: string | null; authorName?: string | null;
  authorKind?: string | null; runId?: string | null; taskId?: string | null; taskIdentifier?: string | null };
/** A tool call a run's CLI refused: the tool, what it asked for (the command, the file) and why, when the CLI said. */
export type Refusal = { tool: string; input: string; reason?: string };
/** A commit a run made: its id and the first line of its message. */
export type Commit = { sha: string; subject: string };
/** Where a card's changes come from (§3.2 Q1). "merge": the range saved at the merge, or the merge commit against its first
 *  parent. "pull": GitHub's or Bitbucket's diff, without the files' texts. */
export type ChangeSource = "worktree" | "branch" | "merge" | "pull" | "run" | "none";
export type FileStatus = "added" | "modified" | "deleted" | "renamed" | "copied" | "typechange";
export type FileChange = {
  path: string;
  oldPath: string | null;     // renamed or copied from
  status: FileStatus;
  additions: number | null;   // null for a binary file
  deletions: number | null;
  binary: boolean;
  uncommitted: boolean;       // not committed yet (worktree only); an untracked file is "added" and uncommitted
};
export type CardChanges = {
  source: ChangeSource;
  from: string | null;        // the commit the changes are measured from: the merge base, the saved base, or the merge commit's first parent
  to: string | null;          // the commit they end at; null for the worktree as it is on disk
  baseLabel: string;          // "origin/main", or "main" for a project without a link
  additions: number;
  deletions: number;
  files: FileChange[];        // in path order
  note: string | null;        // why there is nothing to show, or where the changes come from when not the worktree
};
/** One hunk as git prints it with -U0: "@@ -oldStart,oldLines +newStart,newLines @@". Lines count from 1; when a side has
 *  0 lines, its start is the line before the change (0 at the top), as in git. */
export type DiffHunk = { oldStart: number; oldLines: number; newStart: number; newLines: number };
export type FileDiff = {
  path: string;
  oldText: string | null;     // null when added, binary or too large
  newText: string | null;     // null when deleted, binary or too large
  hunks: DiffHunk[];          // git's hunks between oldText and newText, in order; [] when binary, too large or source "pull"
  patch: string | null;       // only for source "pull": this file's part of the diff
  binary: boolean;
  tooLarge: boolean;          // over 1 MB on a side
  oldSize: number;
  newSize: number;
  crlf: boolean;
};
export type LiveRun = { runId: string; taskId: string; agentId: string };
export type Settings = { claudeBin?: string | null; dataDir: string; maxConcurrentRuns: number; agentsPaused: boolean; maxRunUsd?: number | null; maxRunMinutes: number; maxRunToolCalls: number;
  /** HT-64: Hersir watches the boards. True (the default): it wakes the projects' Coordinators on what happens on their
   *  boards. False: no board checks at all. */
  watchBoards: boolean;
  /** Settings → Runs → Memory for agent runs (GA-202), in GB: all agent runs together, half of the computer's memory
   *  until set. Read-only next to it: the computer's memory in GB (0 when the system doesn't say), and whether the system
   *  enforces the limit (Linux with a systemd user session; elsewhere Gizai only waits for free memory before a run). */
  runsMemoryGb?: number; computerMemoryGb?: number; runsMemoryEnforced?: boolean;
  /** Settings → Runs → Memory per run (GA-277), in GB: one run at most, half of Memory for agent runs until set (and it
   *  follows that), never more than Memory for agent runs. Sent back unchanged, it keeps what was saved. Next to it, to be
   *  sent back as it came: Memory per run as get_settings gave it, so a save tells a value the page showed (also after
   *  another save changed it) from one someone typed. */
  runsMemoryPerRunGb?: number; runsMemoryPerRunShownGb?: number;
  /** Settings → Runs → CPU for agents (GA-369), in cores: all agents' work together, all of the computer's cores but a
   *  quarter (at least 2 left free) until set. Read-only next to it: the computer's cores (0 when unknown); how the system
   *  holds the cap (`slice` on Linux, `job` on Windows; no cap: `macos`, `no_slice` Linux without a systemd user
   *  session, `no_cpu` the slice lacks the cpu controller); the controllers the agent runs' slice lacks (`cpu`, `io`)
   *  and the one command that turns them on, shown as Run this for me. */
  runsCpuCores?: number; computerCores?: number; runsCpuCap?: string;
  runsMissingControllers?: string[]; runsControllersFix?: string | null;
  /** Settings → Runs: the limits of an answer of the Team Lead (also a board check and its look at a question). */
  maxChatMinutes: number; maxChatToolCalls: number;
  /** The GitHub CLI; null = found when needed. */
  ghBin?: string | null;
  /** How Open pull request and Push branch reach GitHub. */
  pushOver: PushOver;
  /** Settings → Notifications: a desktop notification per kind, on or off. */
  notifications: NotificationSwitches;
  editorRoots: string[];   // Settings → General → Editor folders; default ["~/Herd"]
  // Settings → Runs → Screenshots (GA-182, contract CP); save_settings refuses values outside the ranges.
  screenshotsPerRun: number;          // 12, 1–30                        (SB1)
  screenshotMaxMb: number;            // 10, 1–50                        (SB1)
  screenshotsKeepSets: number;        // 3, 1–20                         (SB3)
  screenshotsKeepDays: number;        // 30, 0–365; 0 keeps them         (SB3)
  previewPortFrom: number;            // 47100                           (SB2)
  previewPortTo: number;              // 47999; 1024–65535, at least 10 × maxConcurrentRuns ports (SB2)
  // HT-116: Settings → Data; get_settings always gives them, save_settings refuses values outside the ranges.
  worktreeIdleDays?: number;          // 14, 0–365; 0 keeps an idle card's worktree
  worktreeCap?: number;               // 10, 1–100: worktrees per project
};
/** The kinds of desktop notification: a card on hold, a card waiting for your review, the Chief asking you something
 *  in the chat (`ChatItem`), and the Chief's answer in a chat while Hersir is out of sight. All on by default. */
export type NotificationSwitches = { hold: boolean; waiting: boolean; leadAsks: boolean; leadAnswered: boolean };
/** A file with an uncommitted change, from git status: `path` is a renamed file's new path, an untracked folder ends in /. */
export type UncommittedFile = { path: string; change: "new" | "changed" | "deleted" };
/** A card's worktree (Settings → Data, HT-116: every card's, by project); `bytes` is its disk use. `uncommitted` counts its
 *  files with uncommitted changes, and `changes` lists the first 10 of them. `category` is its column's category (backlog,
 *  ready, in_progress, testing, review, deploy, done, cancelled) and `column` the column's name ("Archived" for an archived
 *  card). `finished`: Deploy, Done, Cancelled or archived, so Hersir removes it by itself. `unpushed`: commits of its branch
 *  on neither main nor a remote, as this computer knows. */
export type OldWorktree = {
  taskId: string; identifier: string; title: string; category: string; projectName: string; branch: string; path: string;
  bytes: number; uncommitted: number; changes: UncommittedFile[]; live: boolean;
  column?: string; projectKey?: string; finished?: boolean; unpushed?: number;
};
/** What removing one worktree did; `bytes` is the space it gave back (0 when it stayed). */
export type RemovedWorktree = { taskId: string; identifier: string; removed: boolean; note: string; bytes?: number };
/** HT-116: Settings → Data's removal in the background: `done` of `total`, `freed` bytes back, the card it is at, and a
 *  result per worktree in the order asked. `running` false: it ended. HT-162: `stopped`, after Stop: while it runs it
 *  ends after the card it is at; once ended, it ended before the rest (those have no result). */
export type WorktreeRemoval = {
  running: boolean; total: number; done: number; removed: number; freed: number; current: string | null;
  results: RemovedWorktree[]; anyway: boolean; stopped?: boolean;
};
/** HT-166: `sccache_hint` (HOST_ONLY): true when a project that isn't archived has a linked folder with a Cargo.toml at
 *  its top and sccache is not on the PATH the runs use, so Settings → Data says to install it. */
export type SccacheHint = boolean;

// ---- the Editor (GA-107, contract C2) ----
export type EditorFolder = {
  id: string;                 // the folder's canonical path
  path: string;               // as shown, ~ for the home folder
  name: string;               // its own name, or the card's identifier
  kind: "project" | "root" | "card";
  projectId: string | null;
  taskId: string | null;
  readOnly: boolean;          // a card an agent is working on now
  readOnlyWhy: string | null;
};
export type GitMark = "modified" | "added" | "deleted" | "renamed" | "untracked" | "conflicted";
export type DirEntry = {
  name: string;
  path: string;
  dir: boolean;
  size: number;
  ignored: boolean;           // git ignores it: greyed; read-only inside an ignored folder
  git: GitMark | null;        // for a folder: whether something inside it changed ("modified")
};
export type OpenedFile = {
  path: string;
  text: string | null;        // null when binary or too large
  binary: boolean;
  tooLarge: boolean;          // over 5 MB
  readOnly: boolean;
  readOnlyWhy: string | null; // "Over 1 MB", "Ignored by git", "Backend Agent is working on GA-12"
  crlf: boolean;
  bom: boolean;
  version: string;            // what editorWrite checks
};
export type SearchHit = { path: string; line: number; column: number; text: string };
export type SearchResult = { hits: SearchHit[]; truncated: boolean };
export type FolderGit = { branch: string | null; files: Record<string, GitMark>; uncommitted: number };
export type EditorApp = { id: "vscode" | "zed" | "phpstorm"; name: string };

// ---- behind main in the Editor (GA-110, contract C3) ----
export type FolderMain = {
  mainLabel: string;          // "origin/main"
  fetchedAt: number | null;   // ms since 1970; null: never fetched
  fetchError: string | null;
  branch: string | null;
  onDefault: boolean;         // on the default branch
  behind: number;
  ahead: number;
  uncommitted: number;
  canUpdate: boolean;
  updateSays: string;         // what Update will do (the plan's sentence), or why it can't
  updating: boolean;
};
export type EditorUpdated = {
  folder: string;
  ok: boolean;
  said: string;               // "Moved main 3 commits to 319bf0b and ran npm ci."
  output: string;             // what git and the install printed, for Show output; "" when nothing
};

// ---- a person's card (GA-111, contract C4) ----
/** Where your card by hand is: its worktree (an EditorFolder id), its branch, files with uncommitted changes, commits not pushed. */
export type HandCard = { taskId: string; folder: string; branch: string; changed: number; unpushed: number };

// ---- terminals (GA-133, contract CT) ----
/** An open terminal; `ended` is set when its shell ended other than with exit code 0 (that one leaves the list). */
export type TerminalSession = {
  id: string;
  name: string;
  folder: string;          // the Editor folder's id (EditorFolder.id)
  folderPath: string;      // as shown, ~ for the home folder
  taskId: string | null;   // the card, for a card's worktree
  shell: string;           // "zsh", "bash", "pwsh"…
  busy: string | null;     // the program in the foreground, when it isn't the shell
  ended: TerminalEnd | null;
  cols: number;
  rows: number;
  openedAt: number;
};
/** `code` null when a signal ended the shell; `why` says what ended it ("sh ended with exit code 3"). */
export type TerminalEnd = { code: number | null; at: number; why: string | null };

// ---- Settings → GitHub ----
/** ssh: your SSH keys (the default); https: the GitHub CLI's login. */
export type PushOver = "ssh" | "https";
/** What went wrong talking to GitHub, and what to do about it. */
export type GithubProblem = { what: string; fix?: string | null };
/** Log in with GitHub: the one-time code to enter on GitHub, and where. */
export type GithubLoginCode = { code: string; url: string };
/** Whether Gizai can use GitHub: the GitHub CLI, the account it is logged in as, and how pushes go. */
export type GithubStatus = {
  ghPath?: string | null; ghVersion?: string | null; ghProblem?: GithubProblem | null;
  account?: string | null; accountProblem?: GithubProblem | null;
  pushOver: PushOver;
  /** A login in the browser that waits for its code to be entered. */
  login?: GithubLoginCode | null;
  /** The command that logs gh in from a terminal. */
  loginCommand?: string | null;
};
/** One line of Check connection. Skipped: not needed now, or it needs something that failed. Note: worth knowing, and
 *  nothing fails (a Bitbucket remote that still names the old SSH host, git@bitbucket.org); `fix` says what you can do. */
export type ConnectionCheckItem = {
  name: string; result: "ok" | "failed" | "skipped" | "note"; text: string; fix?: string | null; projectId?: string | null; repo?: string | null;
};
export type ConnectionCheck = { ok: boolean; pushOver: PushOver; checks: ConnectionCheckItem[] };

// ---- Settings → Bitbucket ----
/** Whether Gizai can use Bitbucket: your Atlassian email, whether an API token is saved (the token itself never comes back),
 * and the account it belongs to. Pushes go over SSH (ssh.bitbucket.org) with your own keys. */
export type BitbucketStatus = {
  email?: string | null;
  hasToken: boolean;
  /** Who the token belongs to. */
  account?: string | null;
  /** Why there is none, with what to do. */
  accountProblem?: GithubProblem | null;
};

// ---- the keychain (HT-127) ----
/** Whether the keychain said no in this run of Hersir: then `message` is the line Hersir Cloud and Bitbucket show, with Try again. */
export type KeychainStatus = { saidNo: boolean; message: string | null };

// ---- updates: Settings → Updates and the notice above Company ----
/** A release on GitHub: `version` "0.1.6" from the tag "v0.1.6"; `url` is its page, `notes` its Markdown notes.
 * `assets`: the files attached to it (its ready-made builds, SHA256SUMS, its signature hersir-X.Y.Z.sig); null when a
 * Hersir from before GA-253 found it. */
export type Release = {
  version: string; tag: string; name?: string | null; url?: string | null; publishedAt?: string | null; notes?: string | null;
  assets?: { name: string; url: string }[] | null;
};
/** While an update runs: source (getting it and checking its signature), download (its ready-made build), build (from
 * source, when there is no ready-made build or it didn't work), backup, install. When it has ended: installed, failed,
 * stopped. */
export type UpdateStep = "source" | "download" | "build" | "backup" | "install" | "installed" | "failed" | "stopped";
export type UpdateJob = {
  version: string; step: UpdateStep; startedAt: number; endedAt?: number | null;
  /** Its log: every command and what it said. */
  log: string;
  /** The backup of your data made before installing. */
  backup?: string | null;
  /** Why it failed, and the end of what the failed command said. For an installed update: what the installer said
   * went wrong after the new version was in place. */
  problem?: string | null; output?: string | null;
  /** When it failed: whether the Gizai installed before is still in place, as it was (unless the install failed partway). */
  unchanged: boolean;
  /** Why it builds from source instead of installing the release's ready-made build, in a sentence without its full stop. */
  fromSource?: string | null;
};
export type UpdateStatus = {
  /** This Gizai's version. */
  current: string;
  /** Check for new releases (at start and every six hours). */
  autoCheck: boolean;
  checking: boolean;
  /** The last check: when, the latest release it found, and why it didn't work. */
  checkedAt?: number | null; latest?: Release | null; problem?: GithubProblem | null;
  /** The latest release when it is newer than this Gizai and signed: only that one is offered. */
  available?: Release | null;
  /** The latest release when it is newer than this Gizai but not signed yet. */
  unsigned?: Release | null;
  /** A newer version that is installed already: a restart starts it. */
  installed?: string | null;
  /** Where an update installs, or why this Gizai can't update itself (a dev build). */
  installTo?: string | null; cannotInstall?: string | null;
  /** The package manager this Hersir came from ("aur", "homebrew", "scoop", …), or null: an install script's Hersir or a dev build. */
  package?: string | null;
  /** The command that updates a package's Hersir ("yay -Syu"), or null. */
  updateCommand?: string | null;
  /** The update that runs now, or the last one since Gizai started. */
  job?: UpdateJob | null;
  /** Where releases come from. */
  repo: string;
};

// ---- backups (GA-216, contract BK): snapshots in a backups folder, on a schedule; docs/backup-format.md ----
// A running snapshot's `step`: "database", "files", "compress", "manifest" or "keep". `last.bytes` is its compressed
// database file's size (the files are shared by all snapshots). `next` is "now" (the time asked) when no snapshot is there yet.
export type BackupSettings = { folder: string | null; every: "daily" | "weekly" | "manual"; onQuit: boolean; keep: number };
export type BackupReason = "daily" | "weekly" | "manual" | "quit" | "before-restore";
export type BackupEntry = {
  name: string; reason: BackupReason; madeAt: number;
  deviceId: string; deviceName: string; thisComputer: boolean;
  appVersion: string; schemaVersion: number;
  dbBytes: number; filesCount: number; filesBytes: number; filesMissing: number;
  restorable: boolean; problem: string | null;
};
export type BackupStatus = {
  settings: BackupSettings;
  folder: string | null;           // the backups folder in use (…/Hersir backups), null when none is set
  folderProblem: string | null;    // why it can't be used now: missing, not a folder, can't be written
  running: { reason: BackupReason; startedAt: number; step: string } | null;
  last: { name: string; madeAt: number; bytes: number } | null;   // this computer's newest good snapshot
  lastError: { at: number; message: string } | null;
  next: number | null;             // when the next scheduled snapshot is due, null when none is
};

// ---- restore (GA-218, contract BR): check a snapshot, save today's data, stage it, swap it in at the next start ----
// docs/backup-format.md → Restore. `result` is how the last restore went at the start, kept until it is dismissed.
export type RestoreStatus = {
  state: "none" | "checking" | "saving" | "staging" | "ready" | "failed";
  folder: string | null; snapshot: BackupEntry | null;
  step: string | null;            // "Checking the database", "Saving today's data", "Copying files (120 of 300)"
  error: string | null;           // why it failed (state failed)
  savedToday: string | null;      // the before-restore snapshot's name, once it is made
  result: { ok: boolean; at: number; snapshot: string; fromComputer: string; message: string } | null;   // after the restart
};

// ---- Hersir Cloud (GA-359 and GA-360, research 5.4): the account, Cloud Backup and Restore from Hersir Cloud ----
// Times are Unix milliseconds. Refusals are sentences for people ("Sign in to Hersir Cloud first.").
export type CloudPlan = { name: "personal" | "none"; status: "active" | "past_due" | "lapsed" | "none";
  validUntil: number | null; readOnlyUntil: number | null; quotaBytes: number; usedBytes: number };
export type CloudStep = "copying" | "chunking" | "uploading" | "registering" | "downloading" | "checking";
export type CloudStatus = {
  name: string;                                 // this computer's name (GA-386), signed in or not
  signedIn: boolean; email: string | null; signingIn: boolean;
  plan: CloudPlan | null;                       // from the signed entitlement; null while signed out
  key: "missing" | "here" | "needed";           // missing: none made yet; needed: the account has one, this computer doesn't
  recoveryMadeAt: number | null;
  backup: { on: boolean; every: "daily" | "manual"; onQuit: boolean;
            running: { step: CloudStep; done: number; total: number } | null;
            last: { at: number; name: string; sentBytes: number } | null; next: number | null;
            lastError: { at: number; message: string } | null };
};
export type CloudBackup = { name: string; madeAt: number; device: { id: string; name: string; this: boolean };
  reason: "daily" | "manual" | "quit" | "before-restore"; bytes: number; restorable: boolean; problem: string | null };
export type CloudComputer = { id: string; name: string; platform: string; appVersion: string; lastSeenAt: number | null;
  online: boolean; this: boolean; chief: boolean };
export type CloudSettingsChange = { on?: boolean; every?: "daily" | "manual"; onQuit?: boolean };

// ---- Hersir Cloud Teams (HT-136; research 5.3, the app's commands, word for word) ----
// A workspace on Hersir Cloud, a project shared with one (from this computer: "host"; opened here: "copy", phase 3), and
// a change that hasn't gone to Hersir Cloud yet (refused: why, as a sentence; null while it waits).
export type WorkspaceRole = "owner" | "admin" | "member" | "viewer";
export type Workspace = { id: string; name: string; role: WorkspaceRole; memberId: string; openHere: boolean };
export type SharedProject = { projectId: string; workspaceId: string; mode: "host" | "copy" };
export type OutboxItem = { id: string; what: string; at: number; refused: string | null };
/** HT-171: what the outbox sends of each item besides HT-136's OutboxItem (which stays word for word): the refusal's code
 *  (`version`, `deleted`, `role`, `looks_secret` …), its workspace, the card it is of, the table and row it changes (a
 *  comment's id), and what you wrote in it (a comment, a description, a title), so a screen tells it where it happened. */
export type OutboxEntry = OutboxItem & {
  error?: string | null; workspaceId?: string; taskId?: string | null; tbl?: string; rowId?: string; text?: string | null };
/** HT-139: research 5.3's `Member`, word for word; named apart from a team's `Member` above. */
export type WorkspaceMember = { memberId: string; actorId: string; name: string; role: WorkspaceRole; isYou: boolean };
/** HT-140: whose a shared card's claim is (research 5.3, word for word): the member, their computer, when its lease ends (ms). */
export type CardClaim = { taskId: string; memberId: string; memberName: string; deviceName: string; expiresAt: number; isYours: boolean };
/** HT-142: a project a workspace shares, for Open on this computer: its columns, its repository, whether it is here already
 *  (shared from here or opened here), and the sentence when a project here has its key. */
export type WorkspaceColumn = { id: string; name: string; category: string;
  /** HT-171: the column its finished cards go to; one without can't start cards by itself. */
  nextStateId?: string | null };
export type WorkspaceProject = {
  workspaceId: string; projectId: string; key: string; name: string; color: string | null; repoUrl: string | null; defaultBranch: string | null;
  columns: WorkspaceColumn[]; here: boolean; keyTaken: string | null;
};
/** HT-142: a shared card's description (or acceptance criteria) Hersir Cloud refused because someone changed it meanwhile
 *  (409 version): the outbox item, which field, your text, and the refusal's sentence. */
export type CardConflict = { id: string; field: "descriptionMd" | "acceptanceMd"; mine: string; message: string };
/** HT-171: a run of a shared card as the team sees it (research 3.2's run summary): the agent, whose member and which
 *  computer ran it, its CLI and model, when it started and ended (ms), its status and outcome. */
export type RunSummary = {
  runId: string; taskId: string; agentName: string; agentRole: string | null; memberId: string | null; computerName: string;
  cli: string | null; model: string | null; startedAt: number | null; endedAt: number | null; status: string; outcome: string | null;
  summary: string | null; branch: string | null;
};

// ---- Hersir on your other computers (GA-328; research 5.8, Hersir's commands for the remote screens) ----
// A host holds projects and does their work; a device (this window, on another computer) shows a host's workspace.
export type RemoteScope = "full" | "board";
// HT-176: a device of the account this computer hosts: every device signed in to your Hersir Cloud account (no pairing).
// `online`: in the account's presence now; `lastSeenAt`: its last session here or its last call to Hersir Cloud; `pairedAt`:
// when this computer first kept it (the name stays, as the column's).
export type RemoteDevice = { id: string; name: string; kind: "desktop" | "web"; scope: RemoteScope;
  connected: boolean; online: boolean; lastSeenAt: number | null; pairedAt: number; push: boolean };
export type RemoteStatus = { on: boolean; keepAwake: boolean; signedIn: boolean; plan: boolean;
  devices: RemoteDevice[];                       // the account's other devices, not removed
  problem: null | { kind: "signed_out" | "plan" | "offline" | "web_mismatch"; message: string } };
export type RemoteAction = { at: number; cmd: string; target: string | null };
// HT-178: `signed_out`, on app.hersir.dev only: a computer the account lists as signed out or removed
export type HostState = "this" | "connected" | "connecting" | "offline" | "remote_off" | "old_version" | "removed" | "signed_out";
export type HostProject = { id: string; key: string; name: string; color: string | null; repoUrl: string | null };
// `inbox`: how many things wait for you on that computer (HT-13: its waiting(); the field keeps its old name, which other
// computers send)
export type Host = { id: string; name: string; state: HostState; offlineSince: number | null; inbox: number;
  projects: HostProject[];                       // the directory
  message: string | null };                      // the offline page's sentence
export type RepoElsewhere = { hostId: string; hostName: string; hostState: HostState; offlineSince: number | null;
  projectId: string; key: string; name: string };
export type DayStat = { dayStart: number; succeeded: number; failed: number; other: number };

// ---- the Usage page (gizai-core usage.rs) ----
export type UsagePeriod = "today" | "7d" | "30d" | "month";
/** What a set of runs used. `runs` includes the chat turns; input tokens include cache reads and writes; the cost leaves out the
 *  `unknownCostRuns` (tokens but no cost: a CLI that reports none) and is an estimate at API prices, not a bill. */
export type UsageTotals = { runs: number; chatTurns: number; inputTokens: number; outputTokens: number; costUsdMicros: number; unknownCostRuns: number };
export type UsageDay = { dayStart: number; totals: UsageTotals };
export type AgentUsage = { agentId: string; name: string; roleKey?: string | null; totals: UsageTotals };
export type ProjectUsage = { projectId: string; number: string; key: string; name: string; color?: string | null; totals: UsageTotals };
/** One period (UTC days, from `since` up to `until`). The agents add up to `total`; so do the projects with `chat` (runs without a
 *  card: the Team Lead's chat turns and board checks) and `noProject` (runs on cards without a project). */
export type Usage = { since: number; until: number; total: UsageTotals; days: UsageDay[]; agents: AgentUsage[]; projects: ProjectUsage[];
  chat: UsageTotals; noProject: UsageTotals };

// ---- a project's Time tracking tab (gizai-core usage.rs, GA-331, GA-354) ----
/** One card and what its runs in the period added up to (all of them without a period). `runs`: the runs that started;
 *  `timeMs`: the ended runs' time (an interrupted run counts at most the run time limit); `runningSince`: the start of the run
 *  working on it now; input tokens include cache reads and writes; `costUsdMicros`: the API cost that is known, an estimate at
 *  API prices; `unknownCostRuns`: runs with tokens but no cost. */
export type CardTime = { taskId: string; identifier: string; title: string; column: string; archived: boolean; runs: number;
  timeMs: number; runningSince: number | null; inputTokens: number; outputTokens: number; costUsdMicros: number; unknownCostRuns: number };
/** One UTC day (`dayStart`, midnight UTC): what the runs that started on it added up to. */
export type TimeDay = { dayStart: number; runs: number; timeMs: number; inputTokens: number; outputTokens: number;
  costUsdMicros: number; unknownCostRuns: number };
/** The tab for a period: the runs that started from `since` up to (not including) `until`, both null for all of them.
 *  `firstRun`: when the project's first run started, whatever the period. `cards`: all time, every card of the project; in a
 *  period, the cards with a run that started in it. `days`: all time, from the day of the first run to today; in a period,
 *  each of its days, oldest first. */
export type ProjectTime = { since: number | null; until: number | null; firstRun: number | null; cards: CardTime[]; days: TimeDay[] };

// ---- the Usage page's Subscription tab (gizai-core limits.rs) ----
/** One reading of a subscription limit, as the coding CLI reported it in a run or chat turn. `usedPercent`: 0 to 100 (more past the
 *  cap), null when the CLI only said the limit was reached; `status`: allowed, allowed_warning (near it) or rejected (reached);
 *  `resetsAt`, `observedAt`: Unix ms; `resetsText`: the reset as the CLI wrote it, when it gave no time stamp. */
export type LimitReading = { key: string; usedPercent?: number | null; status?: string | null; resetsAt?: number | null; resetsText?: string | null;
  windowMinutes?: number | null; observedAt: number; runId?: string | null };
/** A limit of a coding CLI: Claude Code's weekly (seven_day) and Fable (seven_day_overage_included) limits (its session limit,
 *  five_hour, is kept but not shown, HT-98), or a Codex window (primary, secondary); `reading` null until a run on that CLI reports it. */
export type SubscriptionLimit = { key: string; name: string; windowMinutes?: number | null; reading?: LimitReading | null };
/** One coding CLI's block (Settings → Coding CLIs): `readable` for Claude Code and Codex; `accountDir` holds the account (Claude
 *  Code's CLAUDE_CONFIG_DIR, Codex's CODEX_HOME). */
export type CliLimits = { cliId: string; name: string; kind: CliKind; readable: boolean; accountDir?: string | null; limits: SubscriptionLimit[] };

// ---- chat with the Team Lead ----
export type ChatThread = { id: string; agentId: string; title: string; sessionId?: string | null; createdAt: number; updatedAt: number;
  costUsdMicros: number; inputTokens: number; outputTokens: number;
  /** A chat the Chief started during a board check, before HT-7: question | approval; null = your own chat. Since HT-7 what
   *  the Chief asks is a `ChatItem` in the main chat. */
  kind?: "question" | "approval" | null;
  /** The identifiers of the cards a Team Lead chat is about. */
  tasks?: string[];
  answeredAt?: number | null; dismissedAt?: number | null;
  /** A Team Lead chat that still waits for you. */
  waiting?: boolean;
  /** The chat's own Runs on (a coding CLI's id); null: it follows the Team Lead's. */
  cli?: string | null;
  /** The coding CLI whose account holds the chat's session. */
  sessionCli?: string | null;
  /** GA-102: the Team Lead's calls that wait for your approval in it; while there are any, the chat waits for you. */
  pendingActions?: number;
  /** GA-398: the newest of your messages (user) and the Chief's (agent) that has text, and its first 300 characters as
   *  written (Markdown for the Chief's): the phone's chats list shows it under the title. Null: no message with text yet. */
  lastRole?: "user" | "agent" | null; lastText?: string | null };
/** One line of a preview's diff: in both texts (`same`), only in the new one (`add`) or only in the old one (`del`). */
export type DiffLine = { kind: "same" | "add" | "del"; text: string };
/** A label and the value a pending call gives; `from`: the value now, for a value that changes. */
export type PreviewField = { label: string; value: string; from?: string | null };
/** What a pending call does, as things are now: one plain line, what it is about and what changes, the text it saves or adds,
 *  what changes against the current version (a note, an agent's instructions), and why approving fails, when Gizai can tell. */
export type PendingPreview = { line: string; fields: PreviewField[]; text?: string | null; diff?: DiffLine[] | null; warning?: string | null };
/** GA-102: a call of the Chief's or a Coordinator's that wasn't run because its answer (`runId`) used a tool from outside Hersir
 *  before it (`outsideTool`; HT-18: in that answer, not earlier in the chat), or (GA-323, `outsideTool` is `NEW_COMMANDS` of
 *  lib/pending) because it gives an agent commands the Chief may only add with your OK. It waits under that answer and under
 *  Waiting for you until you approve it (it runs exactly as called, once) or discard it. status: pending, or running while an
 *  approval runs it. */
export type PendingAction = { id: string; threadId: string; runId?: string | null; actorId: string; tool: string; args: Record<string, unknown>;
  outsideTool: string; status: "pending" | "running" | "approved" | "failed" | "discarded" | "replaced"; createdAt: number;
  decidedAt?: number | null; resultMd?: string | null; preview?: PendingPreview };
/** HT-7: what a message of the Chief's asks you, when it asks something: `title` in a few words, the cards it is about (`taskIds`,
 *  and `tasks`, their identifiers, in the same order) and up to three ready answers, each sent as written. `waiting`: it still
 *  waits for you, so you didn't answer it (`answeredAt`) or dismiss it (`dismissedAt`). */
export type ChatAsk = { kind: "question" | "approval"; title: string; taskIds: string[]; tasks: string[]; answers: string[];
  answeredAt?: number | null; dismissedAt?: number | null; waiting: boolean;
  /** HT-81: the ready answer the one who asked marked as recommended, 1 for the first; null when none. */
  recommended?: number | null;
  /** HT-81: the one who asked closed it with close_ask, as it no longer mattered: `by`, its name ("HT Coordinator"), and why.
   *  It has `dismissedAt` then too; one you dismissed has null here. */
  closed?: { by: string; reason: string } | null;
  /** Chief questions: what it asks when that is more than plain answers (a line under them, a preview, several picks, several
   *  questions); none for a plain ask, which `answers` and `recommended` say (they are its first question's). */
  questions?: AskQuestion[] };
/** Chief questions: one question of an ask. `question`: its words, "" in an ask with one question (its title and text ask it);
 *  its ready answers; the one recommended, 1 for the first; and whether you may pick more than one. */
export type AskQuestion = { question: string; answers: AskAnswer[]; recommended?: number | null; multiple?: boolean };
/** Chief questions: one ready answer: `label`, what its row shows and sends; a line under it; Markdown shown beside the answers. */
export type AskAnswer = { label: string; description?: string; preview?: string };
/** HT-25: one project's chip in the chat's status bar (statusBar). `asks`: something of the project waits for your answer;
 *  `hold`: a card is on hold for you; `working`: a builder runs; `testing`: only QA runs; `review`: cards wait for your
 *  review. Model and effort are those of the live runs (those most runs use when they differ). The list comes in the bar's
 *  order: asks, hold, working and testing by time, review, idle. */
/** HT-26: what the runs in a stretch of time did (workBetween): their time (a running run up to now) and tokens. */
export type WorkTotals = { runs: number; timeMs: number; inputTokens: number; outputTokens: number };
export type ProjectStatus = {
  project: { id: string; name: string; color?: string };
  state: "asks" | "hold" | "working" | "testing" | "review" | "idle";
  cliKind?: string; account?: string; model?: string; effort?: string;
  sinceMs?: number;      // start of the oldest live run
  activeCards: number;   // cards with a live or starting run
  waiting: number;       // what waits for you in this project
};
/** HT-48: what a project's Coordinator does now (coordinators): `waits` while something of its thread waits for you, else
 *  `working` while a turn runs in its thread, else `idle`. `request`: while it works, the first line of the request its turn
 *  is on. `handed`: that request came from the main chat (the Chief handed it on), so its answer comes there. `threadId`: its
 *  own thread, null until it got its first message. `working`: a turn runs in its thread now, also while something of it
 *  waits for you. `color`: its project's. */
export type CoordinatorState = { projectId: string; key: string; color?: string; name: string; threadId: string | null;
  state: "idle" | "working" | "waits"; working: boolean; request?: string; handed: boolean };
/** HT-7: a message of the Chief's in the main chat that asks you something (waitingItems). `id` is the message's: the address
 *  #/chat?item=<id>, `dismissItem` and `sendChat`'s `answersItem` name it. HT-81: `chatItem(id)` gives one, waiting or not:
 *  `answer`, the first line of your message that answered it (at most 80 characters), null while none; `closed` and
 *  `recommended` as on `ChatAsk`. A list (waitingItems) has `answer` null, as what waits has none. */
export type ChatItem = ChatAsk & { id: string; threadId: string; bodyMd: string; createdAt: number; answer: string | null;
  closed: { by: string; reason: string } | null; recommended: number | null };
/** role: user | agent | tool | system. Tool messages carry `tool` = {id, input, result?, isError?}. */
export type ChatMessage = { id: string; threadId: string; role: string; authorId?: string | null; authorName?: string | null;
  bodyMd?: string | null; runId?: string | null; toolName?: string | null; tool?: Record<string, unknown> | null; createdAt: number;
  /** A note's details: {kind: "switch", cli, cliName} where the chat moved to another CLI, {kind: "limit", cli, cliName, limit, resets?, messageIds}
   *  where an answer hit a usage limit. */
  meta?: ChatNoteMeta | null;
  /** The files you added to the message. */
  files?: FileRow[];
  /** HT-7: what the Chief asks you with this message; left out when it asks nothing. */
  item?: ChatAsk | null };
/** GA-420: a page of a chat's messages (chat_messages_page). `messages`: in the order written, as chat_messages gives them.
 *  `hasEarlier`: the chat has messages before the first of them; `hasLater`: after the last. Without `before` (empty with
 *  it): `linkedCards`, the cards the Chief's messages link anywhere in the chat (lib/chatOpen's linkedCards, in upper case,
 *  each once, in order), and `held`, each tool message in the chat whose result put a card on the waiting-for-OK hold, in
 *  order, as lib/pending's heldCards reads them: its tool holds only the call's `id`, `isError` and a `result` with
 *  `on_hold` and the card's `id`, `identifier` and `hold_at`. */
export type ChatPage = { messages: ChatMessage[]; hasEarlier: boolean; hasLater: boolean; linkedCards: string[]; held: ChatMessage[] };
/** Paths picked or dropped for a chat message: those that can be added, and why each other one can't. */
export type FileCheck = { ok: string[]; failed: string[] };
/** A chat the search of Earlier chats found, with the newest of its messages (yours or the Chief's) whose text matches; none
 *  when only its title matches, or for an empty search. */
export type ChatHit = { thread: ChatThread; message?: ChatMessage | null };
/** HT-27: where a search looks (search, src/api.ts): everywhere, or in one group. */
export type SearchScope = "all" | "messages" | "cards" | "pull_requests" | "files";
/** HT-27: what a search found. `groups`: those in the scope that have hits, in this order: messages, cards, pull_requests,
 *  files. `counts`: each group's hits, also outside the scope (the chips). `messagesSearched`: every message of yours and the
 *  Chief's it looked through, in chats that weren't deleted, also those the chat hasn't loaded. */
export type SearchResults = { query: string; scope: SearchScope; projectId: string | null; groups: SearchGroup[];
  counts: { messages: number; cards: number; pullRequests: number; files: number }; messagesSearched: number };
/** HT-27: one group: all its hits (`total`) and the first of them, at most the limit. Messages newest first; cards those that
 *  match in their identifier or title first; pull requests by their card's last change; files newest first. */
export type SearchGroup = { scope: Exclude<SearchScope, "all">; total: number; hits: SearchMatch[] };
/** HT-27: one hit. `snippet`: one line of plain text, at most 160 characters and a "…" at an end it cut; `ranges`: where the
 *  query's words are in it, [start, end] in `snippet.slice`'s terms, in order. A message is yours (`role` user) or the
 *  Chief's (agent); `earlier`: in an earlier chat, not the main chat. Open it with chatMessagesPage(threadId, { around: id }).
 *  A pull request's `state`: open, draft, merged or closed, null before Hersir checked. A file is on a message
 *  (`messageId`, `threadId`) or on a card or one of its comments (`taskId`, `identifier`). */
export type SearchMatch = { snippet: string; ranges: [number, number][] } & (
  | { kind: "message"; id: string; threadId: string; threadTitle: string; earlier: boolean; role: "user" | "agent"; authorName: string | null;
      createdAt: number }
  | { kind: "card"; id: string; identifier: string; title: string; column: string; category: string; projectId: string | null; updatedAt: number }
  | { kind: "pull_request"; taskId: string; identifier: string; title: string; number: number | null; state: string | null; url: string;
      branch: string | null; projectId: string | null; updatedAt: number }
  | { kind: "file"; id: string; name: string; mime: string | null; sizeBytes: number; createdAt: number; ownerType: "chat_message" | "task" | "comment";
      messageId: string | null; threadId: string | null; earlier: boolean; taskId: string | null; identifier: string | null });
/** kind "pending" (GA-102): what you decided on a call that waited for you, with `action` (its id), `tool`, `status` and `run`.
 *  GA-351: a message of yours that came from Claude Desktop (its ask_chief) has no kind, only `from: "claude-desktop"`.
 *  HT-7: `answers`, on a message of yours: the id of the `ChatItem` it answers. `title`, on the Chief's: the item's. */
export type ChatNoteMeta = { kind?: "switch" | "limit" | "pending" | string; cli?: string; cliName?: string; limit?: string; resets?: string | null; messageIds?: string[];
  action?: string; tool?: string; status?: string; run?: string | null; from?: string; answers?: string; title?: string;
  /** HT-45: a Coordinator's message in the main chat (kind "coordinator"): its project's key and its own thread. */
  project?: string; thread?: string;
  /** HT-73: a summary of the boards (kind "board_summary", lib/boardSummary.ts): since when it tells, its projects with their
   *  rows, and the keys of the projects it left out. */
  since?: number; projects?: unknown[]; more?: string[];
  /** HT-83: a pull request the PR check found merged (kind "merged"): the card's id and identifier, the pull request's
   *  number, link and provider, and who merged it in Hersir (null: outside Hersir). */
  card?: string; identifier?: string; number?: number; url?: string; provider?: string; by?: string | null;
  /** HT-177: a message of yours written on another device of your account: that device, its id and its name as Hersir Cloud
   *  lists it ("linux pc"), as the host's dispatch heard it. Left out for one written on the host itself. */
  device?: { id: string; name: string } | null };
/** HT-61: what an answer of the Chief or a Coordinator does now, as its working line says it: starting Claude Code (until its
 *  init line), thinking, writing, running a tool (until its result), compacting the conversation, waiting for your OK on a
 *  question whether a tool may run, or trying a call again that the API refused. */
export type ChatStep = "starting" | "thinking" | "writing" | "tool" | "compacting" | "asking" | "retrying";
/** `seq`: the last change to the text being written that `draft` holds. HT-61: `startedAt`, when the answer started (ms since
 *  1970); `step`, what it does now, since `stepSince` (ms since 1970); `stepTool`, the tool, when the step is "tool" or
 *  "asking". A change comes as a "step" ChatEvent. */
export type ChatStatus = { threadId: string; runId: string; draft: string; tool?: string | null; seq: number;
  startedAt: number; step: ChatStep; stepSince: number; stepTool?: string };
/** HT-187: a command that runs in the background in a chat, started by an answer there; the answer itself may be done. `jobId`: its
 *  id for stop_chat_job; `what`: its description, else the first line of its command, at most 200 characters; `startedAt`: ms since
 *  1970. */
export type ChatJob = { threadId: string; jobId: string; what: string; startedAt: number };
/** A message sent while the Team Lead answers; `held`: it waits for Send now instead of going when the answer is done. */
export type QueuedMessage = { id: string; threadId: string; bodyMd: string; createdAt: number; updatedAt: number; held: boolean;
  /** The files added to it; they go with it. */
  files?: FileRow[];
  /** GA-351: its details, which it keeps when it goes: `{from: "claude-desktop"}` for a message from Claude Desktop, and
   *  `{answers: "<item id>"}` for the answer to what the Chief asked (HT-7). */
  meta?: ChatNoteMeta | null };
/** A coding CLI in Runs on under the chat's text box; `problem`: why it can't run the chat. */
/** HT-100: `can`, what its kind can do as Hersir drives it. */
export type ChatCli = { id: string; name: string; kind: CliKind; problem?: string | null; can: CliCan };
export type ChatEvent =
  | { kind: "delta"; threadId: string; text: string; seq: number }
  | { kind: "block"; threadId: string; seq: number }
  | { kind: "tool"; threadId: string; name: string }
  | { kind: "message"; threadId: string; message: ChatMessage }
  /** HT-63: a message of yours left the chat: it went into an answer that ended before taking it in, and is queued again. */
  | { kind: "removed"; threadId: string; id: string }
  /** HT-61: what the answer does changed (ChatStatus's `step`, `stepSince`, `stepTool`). */
  | { kind: "step"; threadId: string; step: ChatStep; stepSince: number; stepTool?: string };

// ---- An agent's CLI tools (HT-20: Hersir keeps no list of MCP servers; agents use your CLI's own) ----

/** The CLI's own tools an agent has on, as saved (apart from the rest). Everything is off until switched on. */
export type CliTools = {
  webSearch: boolean; webFetch: boolean;
  /** Only these domains for fetching; none = any page. */
  fetchDomains: string[];
  /** The browser accepts self-signed certificates (local .test sites). */
  insecureCerts: boolean;
  /** The CLI's other tools switched on, by name. */
  builtin: string[];
  /** Slash commands and skills (Claude Code's SlashCommand and Skill, one switch): on, its task runs may use them. */
  slashCommands: boolean;
  /** GA-271's After the Chief uses it for Web, Allow (true), as saved before. HT-18: the form no longer shows it and nothing
   *  reads it: one switch decides for all sources (`outsideAuto`). Kept as saved. */
  webTrusted?: boolean;
  /** GA-418, for an agent with Chat on (the Chief): After the Chief uses a tool from outside Hersir, Auto (true) or Ask for my
   *  OK (false or left out, as in data saved before), for all its sources. Ask for my OK: after such a tool, what the Chief or a
   *  Coordinator does in the rest of that answer waits for your OK (HT-18: per answer, not per chat). With Auto nothing waits
   *  for your OK because of such a tool. */
  outsideAuto?: boolean;
  /** Take screenshots of what it built (GA-182, contract CP). An agent's saved tools carry it (its role's default until set). */
  screenshots: boolean;               // only with the browser on; a new agent's default: true for frontend, design and qa (SB1)
};
/** What saving an agent's CLI tools sends: Take screenshots left out keeps the saved switch (its role's default until set). */
export type CliToolsSave = Omit<CliTools, "screenshots"> & { screenshots?: boolean };
// Claude Desktop (GA-338's contract): Settings → General → Claude Desktop connects the Claude Desktop app to Hersir
// through the hersir-mcp program, with a key of its own.
export interface ClaudeDesktopStatus {
  connected: boolean;
  connectedAt: number | null;   // ms: when the current connection was made
  configPath: string | null;    // Claude Desktop's settings file, when its folder exists on this computer
  configHasHersir: boolean;     // that file has an mcpServers.hersir entry
  shimPath: string | null;      // the hersir-mcp program; null when Hersir can't find it
}
export interface ClaudeDesktopConnection {
  entry: string;                // the JSON to paste, with the key in it: shown only now
  wroteConfig: boolean;         // Hersir added the entry to configPath
  configPath: string | null;
  backupPath: string | null;    // the copy of the old settings file, when Hersir wrote over one
  configError: string | null;   // why Hersir didn't write the file, when it was asked to
  status: ClaudeDesktopStatus;  // after connecting
}
/** HT-29: a card's pull request, as a row under a Chief answer that links the card (`pullRequestsFor`). What only GitHub
 *  or Bitbucket knows (lines, files, checks, conflicts) is null when it wasn't asked or couldn't say; `base` is the
 *  project's main branch when GitHub didn't say it, and on Bitbucket. `checks`: its checks together (Bitbucket's statuses);
 *  `qa`: QA's latest verdict on the card. HT-83: `provider` says where it is; `conflicts` is true when it has conflicts
 *  with its base, false when it has none, and null when that isn't known or it is merged or closed. */
export type PullRow = {
  taskId: string; identifier: string; title: string; url: string; number?: number | null; provider: "github" | "bitbucket";
  branch: string; base: string; state: PullState; checks?: "running" | "failed" | "passed" | null; conflicts: boolean | null;
  qa?: "passed" | "failed" | null; additions?: number | null; deletions?: number | null; files?: number | null;
};

/** HT-12: one entry of `waiting()`, a block under "Waiting for you" at the end of the main chat. `id` says what it is: a
 *  Chief item's message id (question, approval), `call:<pending action id>` for a call that waits for Approve, and
 *  `<kind>:<card id>` for a card's entry (run_for_me, hold, review; HT-93: none for Deploy). `card.id` is the card's identifier ("SITE-44").
 *  `permission` is filled by HT-17 and HT-19: HT-19's, an agent run's question whether a tool may run, is
 *  `permission:<run id>:<request id>`, titled "Backend Agent asks to run a command" (with `commands`) or "QA Agent asks to
 *  use Write" (with `text`), and answered with `answerPermission`. */
export type WaitingKind = "question" | "approval" | "permission" | "run_for_me" | "hold" | "review";
/** HT-19: an answer to an agent run's question: Allow, Always allow or Deny. */
export type PermissionAnswer = "allow" | "always" | "deny";
export type Waiting = {
  id: string;
  kind: WaitingKind;
  project?: { id: string; name: string };
  card?: CardRef;
  title: string;          // "website asks", "shop-api asks you to run a command"
  text?: string;          // the question, or why the card is on hold
  answers?: string[];     // ready answers, at most three
  recommended?: number | null;  // HT-81: question, approval: the ready answer marked as recommended, 1 for the first
  questions?: AskQuestion[];    // Chief questions: question, approval: when it asks more than plain answers
  commands?: string[];    // run_for_me
  pullRequest?: PullRequest;
  screenshots?: number;
  since: number;
  /** HT-70: every card it is about (a held, run-for-me, review or permission card; the cards a question or an
   *  approval names), each with its open pull request, or null. Empty when it is about no card. */
  links: { card: CardRef; pullRequest: PullRequest | null }[];
};
/** HT-70: a card under Waiting for you: its identifier ("SITE-44") and title. */
export type CardRef = { id: string; title: string };
/** A card's pull request under Waiting for you. HT-70: `url` opens it; `provider` says where it is. On a link, lines and
 *  files GitHub or Bitbucket didn't say are 0. */
export type PullRequest = {
  number: number; title: string; added: number; removed: number; files: number; qa?: string; url: string; provider: "github" | "bitbucket";
};
/** HT-70: one link under a block: the card and its open pull request. */
export type WaitingLink = Waiting["links"][number];
