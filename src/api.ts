// The only file that talks to Tauri. Swap this file to change the shell.
import { Channel } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow, type Effects } from "@tauri-apps/api/window";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { shared } from "./lib/share";
// Tauri's own invoke and listen, counted in a perf run only (GA-188, lib/perf.ts)
import { invoke as tauriInvoke, listen } from "./lib/perf";
import type * as T from "./types";
import type { CommitPatches as DocsCommitPatches, Index as DocsIndex, SourceFile as DocsSourceFile } from "./docs/types";

// GA-328: while the window shows another computer that can't be reached (lib/hosts.ts), its commands are refused at once
// with that computer's sentence ("PC is offline."), never sent or queued. The window's own commands and the hosts' still
// run on this computer, and so does this computer's own Hersir Cloud that Computers and the offline page use: Add a
// computer lists the account's computers (cloud_computers), and Renew opens the account page (cloud_open_account).
// GA-325's forwarding (forward.rs) must keep the same commands on this computer, never send them to the host.
let hostRefusal: string | null = null;
export const setHostRefusal = (sentence: string | null) => { hostRefusal = sentence; };
const WINDOW_OWN = /^(app_info|exit_app|selftest_|tour_|set_unsaved_edits|close_answer|glass_support|onboarding_pending|finish_onboarding|skip_onboarding|dismiss_unexpected_end|remote_|hosts$|host_|repo_elsewhere$|cloud_computers$|cloud_open_account$)/;

// HT-138: while app.hersir.dev shows a workspace's board, Hersir Cloud answers its commands (src/web/teams/cloud.ts), not
// the computer: they aren't refused for a computer that can't be reached.
let answeredHere: (cmd: string) => boolean = () => false;
export const setAnsweredHere = (f: ((cmd: string) => boolean) | null) => { answeredHere = f ?? (() => false); };

// Every call: in a screen's data hook, a read another hook has on its way with the same arguments is shared (GA-190).
const invoke = <R>(cmd: string, args?: Record<string, unknown>): Promise<R> =>
  hostRefusal !== null && !WINDOW_OWN.test(cmd) && !answeredHere(cmd) ? Promise.reject(hostRefusal) : shared(cmd, args, () => tauriInvoke<R>(cmd, args));

export const appInfo = () => invoke<T.AppInfo>("app_info");
/** GA-374: you on the computer the window shows (`appInfo`'s `you_id` is this computer's): on another computer's
 *  workspace it is that computer's own person, so what waits for you and the views for you are yours there. */
export const youId = () => invoke<string>("you_id");
/** HT-57: the file name of your shell (`os::user_shell`), like "fish", "bash" or "zsh"; "" when it is unknown. The commands
 *  Hersir asks you to run are wrapped in `bash -c` when it isn't bash, zsh or sh (`lib/shell`). */
export const userShell = (): Promise<string> => invoke<string>("user_shell");
export const selftestReport = (json: unknown) => invoke<void>("selftest_report", { json: JSON.stringify(json) });
export const exitApp = (code = 0) => invoke<void>("exit_app", { code });
// GA-148, the product tour (scripts/tour-capture.sh): a still of the screen, and the steps with what they clicked
export const tourStill = (name: string) => invoke<void>("tour_still", { name });
export const tourSteps = (json: unknown) => invoke<void>("tour_steps", { json: JSON.stringify(json) });
/** GA-222, Linux: the paste guard's self-test step (scripts/ui-test.sh). Puts `clipboard` on the clipboard when given (the
 *  primary selection for PasteGlobalSelection), then makes WebKit paste into the field with the focus, as Ctrl+V ("Paste")
 *  or middle-click ("PasteGlobalSelection") does. Resolves with how often the guard turned an empty clipboard's count of
 *  -1 into 0 before this paste, which WebKit does afterwards; with neither it only gives that count. Refused outside a
 *  self-test run; macOS and Windows have no such command. */
export const selftestPaste = (command: "Paste" | "PasteGlobalSelection" | null, clipboard?: string) =>
  invoke<number>("selftest_paste", { command, clipboard: clipboard ?? null });
/** GA-281: the panic hook's self-test. Panics on Hersir's main thread a moment after it resolves, so Hersir's log gets a
 *  `panic:` line with a backtrace, and Hersir most likely ends there, as after a crash. Refused outside a self-test run. */
export const selftestPanic = () => invoke<void>("selftest_panic");

// ---- Hersir's own log (GA-281): one file per start in <data folder>/logs ----
/** The logs folder, this start's log, and the previous start that ended unexpectedly, until it is dismissed. */
export const getLogsInfo = () => invoke<T.LogsInfo>("get_logs_info");
/** Opens the logs folder in the system's file manager. */
export const openLogsFolder = () => invoke<void>("open_logs_folder");
/** Dismisses the unexpected end: getLogsInfo's unexpectedEnd is null from then on, also after a restart. */
export const dismissUnexpectedEnd = () => invoke<void>("dismiss_unexpected_end");

// The first start's onboarding (GA-162, GA-164): it waits on a new install until it is finished or skipped.
export const onboardingPending = () => invoke<boolean>("onboarding_pending");
/** Saves your name, the team's, the agents' CLI and what they may do, then starts the Chief's chat with its first message:
 *  resolves with its thread id, or null when the Chief can't answer (no Claude Code). An empty name, an unknown CLI or a
 *  folder the Chief may not have fails and changes nothing. */
export const finishOnboarding = (input: T.OnboardingInput) => invoke<string | null>("finish_onboarding", { input });
/** Skip setup: the onboarding no longer waits; nothing else changes. */
export const skipOnboarding = () => invoke<void>("skip_onboarding");
/** The git repositories in a folder and one level under it. Reads files only; no git runs. */
export const scanProjectsFolder = (folder: string) => invoke<T.ProjectScan>("scan_projects_folder", { folder });
/** The folder your projects are probably in (~/projects, ~/code, ~/Herd …), or null. */
export const projectsFolderGuess = () => invoke<string | null>("projects_folder_guess");

// Closing Gizai with unsaved text in an editor (GA-122). The page says when it has some; then closing the window or
// quitting waits for the page's answer: "asking" (the question shows), "close" (go on closing) or "stay".
export type CloseAnswer = "asking" | "close" | "stay";
export const setUnsavedEdits = (unsaved: boolean) => invoke<void>("set_unsaved_edits", { unsaved });
export const closeAnswer = (answer: CloseAnswer) => invoke<void>("close_answer", { answer });
/** The window's close button. Gizai hides the window itself (or waits for `closeAnswer`), so Tauri's own close never runs. */
export const onCloseRequested = (cb: () => void): Promise<UnlistenFn> =>
  getCurrentWindow().onCloseRequested((e) => { e.preventDefault(); cb(); });
/** A request to quit while the page has unsaved text: Gizai waits for `closeAnswer`. */
export const onQuitRequested = (cb: () => void): Promise<UnlistenFn> => listen("quit-requested", () => cb());

// The glass behind the islands (GA-292, lib/glass.ts). What blurs the desktop behind the window: "vibrancy" on macOS,
// "mica" on Windows 11, "compositor" on Hyprland (by its own rules), "none" on an older Windows and other Linux desktops.
export const glassSupport = () => invoke<"vibrancy" | "mica" | "compositor" | "none">("glass_support");
/** Asks the system for the window's effect (vibrancy, Mica), or clears it with null. Linux has none: there it does nothing. */
export const setWindowEffects = (effects: Effects | null): Promise<void> =>
  effects ? getCurrentWindow().setEffects(effects) : getCurrentWindow().clearEffects();

export const listClients = () => invoke<T.Client[]>("list_clients");
export const getClient = (id: string) => invoke<T.Client>("get_client", { id });
export const saveClient = (id: string | null, input: T.ClientInput) => invoke<string>("save_client", { id, input });
export const archiveClient = (id: string) => invoke<void>("archive_client", { id });
export const listContacts = (clientId: string) => invoke<T.Contact[]>("list_contacts", { clientId });
export const saveContact = (contact: T.Contact) => invoke<string>("save_contact", { contact });
export const removeContact = (id: string) => invoke<void>("remove_contact", { id });
export const listUsers = () => invoke<T.Person[]>("list_users");
export const addUser = (name: string, email: string | null) => invoke<string>("add_user", { name, email });

export const listProjects = () => invoke<T.Project[]>("list_projects");
export const getProject = (id: string) => invoke<T.Project>("get_project", { id });
export const saveProject = (id: string | null, input: T.ProjectInput) => invoke<string>("save_project", { id, input });
/** HT-155: reads the project's website again (its title, description and icon) and gives the project with what was read
 *  (HOST_ONLY: the read goes out from this computer). */
export const refreshProjectSite = (id: string) => invoke<T.Project>("refresh_project_site", { id });
/** What moving project `id` to team `teamId` would do, for the project form's question (GA-225); nothing changes. */
export const projectTeamMove = (id: string, teamId: string) => invoke<T.TeamMove>("project_team_move", { id, teamId });

export const listTasks = (filter: T.TaskFilter = {}) => invoke<T.Task[]>("list_tasks", { filter });
export const getTask = (id: string) => invoke<T.Task>("get_task", { id });
export const updateTask = (id: string, patch: T.TaskPatch) => invoke<void>("update_task", { id, patch });
export const moveTask = (id: string, stateId: string, sortKey: string) => invoke<void>("move_task", { id, stateId, sortKey });
export const setTaskLabels = (id: string, labelIds: string[]) => invoke<void>("set_task_labels", { id, labelIds });
/** GA-228: the cards a card builds on and those that build on it; add one (by its identifier or id) or take one off. A
 *  refusal (a loop, the card itself, more than 20) says why. */
export const getBuildsOn = (id: string) => invoke<T.BuildsOn>("get_builds_on", { id });
export const addBuildsOn = (id: string, on: string) => invoke<void>("add_builds_on", { id, on });
export const removeBuildsOn = (id: string, on: string) => invoke<void>("remove_builds_on", { id, on });
/** HT-111: a project's batches (or every project's), the newest first. Make one of 2 to 20 cards (identifiers or ids, in
 *  order): Hersir pushes its feature branch to GitHub first. Add a card at a batch's end, or take one out. A refusal says why. */
export const listBatches = (projectId: string | null = null) => invoke<T.Batch[]>("list_batches", { projectId });
export const createBatch = (projectId: string, name: string, cardIds: string[]) =>
  invoke<T.Batch>("create_batch", { projectId, name, cardIds });
export const addToBatch = (batchId: string, cardId: string) => invoke<T.Batch>("add_to_batch", { batchId, cardId });
export const removeFromBatch = (cardId: string) => invoke<void>("remove_from_batch", { cardId });
/** The archived cards (the bin) of one project, or of all: the most recently archived first. */
export const listArchivedTasks = (projectId: string | null = null) => invoke<T.Task[]>("list_archived_tasks", { projectId });
/** Archives a card in Done; fails with a plain message for another column or while an agent works on it. */
export const archiveTask = (id: string) => invoke<void>("archive_task", { id });
/** Puts an archived card back at the bottom of its Done column. */
export const restoreTask = (id: string) => invoke<void>("restore_task", { id });
/** GA-306: moves the cards to the bottom of the column, in their order, in one write. A card an agent is working on, or one
 *  that can't move, is skipped with why (`skipped`); the others go (`done`). */
export const moveTasks = (ids: string[], stateId: string) => invoke<T.BulkResult>("move_tasks", { ids, stateId });
/** GA-306: archives the cards (each in Done), in one write. A card an agent is working on, or one outside Done, is skipped
 *  with why; the others go. */
export const archiveTasks = (ids: string[]) => invoke<T.BulkResult>("archive_tasks", { ids });
/** GA-306: puts archived cards back at the bottom of their Done column, in their order (the Undo of `archiveTasks`). */
export const restoreTasks = (ids: string[]) => invoke<T.BulkResult>("restore_tasks", { ids });
export const taskActivity = (taskId: string) => invoke<T.ChangeEntry[]>("task_activity", { taskId });
export const listComments = (taskId: string) => invoke<T.Comment[]>("list_comments", { taskId });
export const addComment = (taskId: string, bodyMd: string) => invoke<string>("add_comment", { taskId, bodyMd });

export const listTeams = () => invoke<T.TeamSummary[]>("list_teams");
export const getTeam = (id?: string | null) => invoke<T.Team>("get_team", { id: id ?? null });

export const listDocs = (projectId: string) => invoke<T.Doc[]>("list_docs", { projectId });
export const getDoc = (id: string) => invoke<T.Doc>("get_doc", { id });
export const createDoc = (projectId: string, title: string) => invoke<string>("create_doc", { projectId, title });
/** Fails with "doc changed since you opened it" when baseVersion is not the current version. */
export const saveDoc = (id: string, bodyMd: string, baseVersion: number) => invoke<number>("save_doc", { id, bodyMd, baseVersion });
export const renameDoc = (id: string, title: string) => invoke<void>("rename_doc", { id, title });
export const docVersions = (id: string) => invoke<T.DocVersion[]>("doc_versions", { id });
export const docVersionBody = (id: string, version: number) => invoke<string>("doc_version_body", { id, version });
/** The Chief's own notes in Memory, Chief/Notes (made the first time); null for an agent that isn't the Chief (HT-90). */
export const agentNotes = (agentId: string) => invoke<T.MemoryNote | null>("agent_notes", { agentId });
/** The Memory page (GA-68), as you: every note by path, with their text when `text`. */
export const memoryNotes = (text = false) => invoke<T.MemoryNote[]>("memory_notes", { text });
/** A new note at `path` (folder and title); refused when the path is taken, the folder isn't `Chief/` or a folder in it
 *  (HT-90), it is in `Chief/Archive/`, or Memory would pass 10,000 characters. */
export const memoryCreate = (path: string, bodyMd: string) => invoke<T.MemorySaved>("memory_create", { path, bodyMd });
/** Moves or renames a note: `to` is a whole path, or a folder ending in / that keeps its title. Links to it follow. */
export const memoryMove = (id: string, to: string) => invoke<T.MemoryNote>("memory_move", { id, to });
/** Words, "phrases", path:Folder and tag:name. */
export const memorySearch = (query: string, limit?: number) => invoke<T.MemoryHit[]>("memory_search", { query, limit: limit ?? null });
/** Notes by their last saved version, newest first, with who wrote it. */
export const memoryRecent = (limit?: number) => invoke<T.MemoryChange[]>("memory_recent", { limit: limit ?? null });
/** How full Memory is (HT-90): the characters of the Chief's notes in Chief/ outside Chief/Archive/, of its limit. */
export const memorySize = (): Promise<T.MemorySize> => invoke<T.MemorySize>("memory_size");
/** Memory for every agent (Settings → Runs). */
export const memoryEnabled = () => invoke<boolean>("memory_enabled");
export const setMemoryEnabled = (on: boolean) => invoke<void>("set_memory_enabled", { on });
/** HT-113: every team's rules (Settings → Team), in the order the teams were made. */
export const teamRules = () => invoke<T.TeamRules[]>("team_rules");
/** HT-113: saves a team's rules; over 3,000 characters it is refused with the reason. Only on the host itself. */
export const setTeamRules = (teamId: string, text: string) => invoke<T.TeamRules>("set_team_rules", { teamId, text });
/** Agents ask the Team Lead before you (Settings → Runs, GA-70). */
export const askLeadEnabled = () => invoke<boolean>("ask_lead_enabled");
export const setAskLeadEnabled = (on: boolean) => invoke<void>("set_ask_lead_enabled", { on });

export const addFiles = (ownerType: T.FileOwner, ownerId: string, paths: string[]) => invoke<T.AddFilesResult>("add_files", { ownerType, ownerId, paths });
export const listFiles = (ownerType: T.FileOwner, ownerId: string) => invoke<T.FileRow[]>("list_files", { ownerType, ownerId });
export const removeFile = (id: string) => invoke<void>("remove_file", { id });
export const openFile = (id: string) => invoke<void>("open_file", { id });

export const addTeam = (name: string) => invoke<string>("add_team", { name });
export const addAgent = (teamId: string, input: T.AgentInput) => invoke<string>("add_agent", { teamId, input });
export const updateAgent = (actorId: string, input: T.AgentInput) => invoke<void>("update_agent", { actorId, input });
export const setAgentStatus = (actorId: string, status: "active" | "paused") => invoke<void>("set_agent_status", { actorId, status });
/** The agent form's Folders: why each one is refused, or a warning. */
export const checkAgentFolders = (folders: T.AgentFolder[]) => invoke<T.FolderCheck[]>("check_agent_folders", { folders });
export const renameState = (stateId: string, name: string) => invoke<void>("rename_state", { stateId, name });
/** A new column right after `afterId`, Manual and without agents; resolves with its id. `kind`: waiting (like To do), work (like In
 * progress), testing, review, deploy, done or backlog (a category works too). Fails with "this team already has a column called X". */
export const addState = (teamId: string, name: string, afterId: string, kind: string) =>
  invoke<string>("add_state", { teamId, name, afterId, category: kind });
/** Sets up a column: its agents (the full list), Auto or Manual, its next column, its name or its place (afterId). Refuses agents on
 * Backlog, Review, Done and Cancelled, a link to itself and Auto without a next column, each with a reason. */
export const setColumn = (stateId: string, input: T.ColumnInput) => invoke<void>("set_column", { stateId, input });
/** Puts an agent on a column (a drag from the organisation chart, or "+ Agent"). */
export const addColumnAgent = (stateId: string, agentId: string) => invoke<void>("add_column_agent", { stateId, agentId });
/** Takes an agent off a column (×). */
export const removeColumnAgent = (stateId: string, agentId: string) => invoke<void>("remove_column_agent", { stateId, agentId });
/** What removing a column does: its cards (archived ones included), the default target, the columns relinked or unlinked, or why not. */
export const columnRemoval = (stateId: string) => invoke<T.ColumnRemoval>("column_removal", { stateId });
/** Removes a column; its cards move to `targetId`. */
export const removeState = (stateId: string, targetId: string) => invoke<void>("remove_state", { stateId, targetId });
/** Every label with its number of cards. */
export const listLabels = () => invoke<T.LabelInfo[]>("list_labels");
/** Creates a label (id null) or renames or recolours one; resolves with its id. Fails for a name in use, ignoring case. */
export const saveLabel = (id: string | null, name: string, color?: string | null) => invoke<string>("save_label", { id, name, color: color ?? null });
/** Removes a label from every card; resolves with how many cards carried it. */
export const removeLabel = (id: string) => invoke<number>("remove_label", { id });
/** Adds a branch to the team's organisation chart (its role key is made from the name); resolves with the branches. */
export const addBranch = (teamId: string, name: string) => invoke<T.Branch[]>("add_branch", { teamId, name });
/** Removes a branch without agents; resolves with the branches. */
export const removeBranch = (teamId: string, key: string) => invoke<T.Branch[]>("remove_branch", { teamId, key });
// Team templates (GA-226, contract TT): the screens pick a path with the dialog's open or save, these read or write the file.
/** Export's check: each place in the team's template that looks private, with the agent it is in. Writes nothing. */
export const checkTeamExport = (teamId: string) => invoke<T.TemplateWarning[]>("check_team_export", { teamId });
/** Writes the team to `path` as a template, format 1 (`<team name>.hersir-team.json`). */
export const saveTeamTemplate = (teamId: string, path: string) => invoke<void>("save_team_template", { teamId, path });
/** The built-in templates. */
export const teamTemplates = () => invoke<{ key: string; name: string; description: string }[]>("team_templates");
/** What importing the template makes; rejects with why when it is refused. Writes nothing. */
export const previewTeamTemplate = (source: T.TemplateSource) => invoke<T.TemplatePlan>("preview_team_template", { source });
/** Makes a new team called `name` from the template; resolves with the new team's id. */
export const importTeamTemplate = (source: T.TemplateSource, name: string) => invoke<string>("import_team_template", { source, name });
export const getAgent = (id: string) => invoke<T.Member>("get_agent", { id });
/** The models this user's Claude Code offers (kept for half an hour; refresh asks Claude Code again). `cli`: another Claude Code
 * CLI (a second account); other kinds of CLI have no list. */
export const claudeModels = (refresh = false, cli: string | null = null) => invoke<T.ModelOption[]>("claude_models", { refresh, cli });
/** An agent's CLI tools as saved (HT-20: the agent form changes only the Chief's Auto for tools from outside Hersir). */
export const saveAgentCliTools = (agentId: string, tools: T.CliToolsSave) => invoke<T.CliTools>("save_agent_cli_tools", { agentId, tools });
/** Settings → General → Claude Desktop (GA-338): its status; Connect makes a new key (the old one ends) and, with
 *  addToConfig, adds the entry to Claude Desktop's settings; Disconnect ends the key. */
export const claudeDesktopStatus = () => invoke<T.ClaudeDesktopStatus>("claude_desktop_status");
export const claudeDesktopConnect = (addToConfig: boolean) => invoke<T.ClaudeDesktopConnection>("claude_desktop_connect", { addToConfig });
export const claudeDesktopDisconnect = () => invoke<T.ClaudeDesktopStatus>("claude_desktop_disconnect");

/** HT-22: Settings → Defaults: what the Chief, the Coordinators and the agents start on. */
export const runsOnDefaults = () => invoke<T.RunsOnDefaults>("runs_on_defaults");
export const setRunsOnDefaults = (d: T.RunsOnDefaults) => invoke<T.RunsOnDefaults>("set_runs_on_defaults", { defaults: d });
/** HT-22: a project's own line, or null: Default again (the agents' line). */
export const setProjectRunsOn = (projectId: string, r: T.RunsOn | null) => invoke<T.RunsOn | null>("set_project_runs_on", { projectId, runsOn: r });
/** HT-22: what the next run on the card runs on, and where that comes from. */
export const resolveRunsOn = (cardId: string) => invoke<T.ResolvedRunsOn>("resolve_runs_on", { cardId });
/** HT-65: what the next answer in that chat runs on: its own Runs on, else its agent's own line, else its default line. */
export const threadRunsOn = (threadId: string): Promise<T.RunsOn> => invoke<T.RunsOn>("thread_runs_on", { threadId });
/** HT-65: the pill under the chat's text box: the chief line becomes `r`, the Chief goes on Default, the main chat's own
 *  Runs on is cleared. Refused, changing nothing, for a CLI that can't run the chat or an effort it doesn't take. */
export const setChiefRunsOn = (r: T.RunsOn): Promise<void> => invoke<void>("set_chief_runs_on", { runsOn: r });
/** HT-59: what every Coordinator's next turn runs on, or null when they differ; `counts` says how many run on each line. */
export const coordinatorsRunsOn = (): Promise<{ line: T.RunsOn | null; counts: { line: T.RunsOn; n: number }[] }> =>
  invoke<T.CoordinatorsRunsOn>("coordinators_runs_on");
/** HT-59: the Coordinators' pill: the coordinators line becomes `r`, every Coordinator goes on Default, each Coordinator
 *  conversation's own Runs on is cleared. Refused, changing nothing, as `setChiefRunsOn` is. */
export const setCoordinatorsRunsOn = (r: T.RunsOn): Promise<void> => invoke<void>("set_coordinators_runs_on", { runsOn: r });
/** HT-71: a Coordinator's own pill, under its text box: that Coordinator's own line, or null for Default (the coordinators
 *  line), with its conversation's own Runs on cleared. Refused, changing nothing, as `setChiefRunsOn` is. */
export const setCoordinatorRunsOn = (projectId: string, r: T.RunsOn | null): Promise<void> =>
  invoke<void>("set_coordinator_runs_on", { projectId, runsOn: r });

/** Settings → Coding CLIs. */
export const listClis = () => invoke<T.CliStatus[]>("list_clis");
export const saveClis = (clis: T.Cli[]) => invoke<T.CliStatus[]>("save_clis", { clis });
/** Known coding CLIs installed here that aren't listed yet. */
export const findClis = () => invoke<T.Cli[]>("find_clis");
export const agentStats = (id: string, days = 14) => invoke<T.DayStat[]>("agent_stats", { id, days });
export const agentRuns = (id: string, limit = 20) => invoke<T.Run[]>("agent_runs", { id, limit });
export const agentNextTask = (id: string) => invoke<string | null>("agent_next_task", { id });
/** The Usage page: tokens and API cost of all runs and chat turns in the period, in total, per day, per agent and per project. */
export const usageSummary = (period: T.UsagePeriod) => invoke<T.Usage>("usage_summary", { period });
/** A project's Time tracking tab (GA-331, GA-354): per card its runs, agent time, tokens and API cost, and the UTC days for the
 *  charts, for the runs that started from `since` up to (not including) `until`, Unix ms; without them, for all runs. */
export const projectTime = (id: string, since?: number, until?: number) => invoke<T.ProjectTime>("project_time", { id, since, until });
/** The Usage page's Subscription tab: per coding CLI, the newest reading of each of its limits and the agents on it. */
export const subscriptionLimits = () => invoke<T.CliLimits[]>("subscription_limits");
export const roleTemplate = (role: string) => invoke<string>("role_template", { role });

export const detectClaude = () => invoke<string | null>("detect_claude");
export const getSettings = () => invoke<T.Settings>("get_settings");
export const saveSettings = (settings: T.Settings) => invoke<void>("save_settings", { settings });
export const startRun = (taskId: string, agentId: string | null) => invoke<string>("start_run", { taskId, agentId });
export const stopRun = (runId: string) => invoke<void>("stop_run", { runId });
/** Continue with your note for the agent, if you wrote one: it goes into the continued run's prompt and on the card as your comment. */
export const continueRun = (runId: string, note?: string | null) => invoke<string>("continue_run", { runId, note: note?.trim() || null });
/** Run this for me: Done, continue. You ran the commands the card's latest run asked for; that run continues. Returns the new run's id. */
export const continueAfterRunForMe = (taskId: string) => invoke<string>("continue_after_run_for_me", { taskId });
export const listRuns = (taskId: string) => invoke<T.Run[]>("list_runs", { taskId });
/** The commits a finished run made, oldest first. */
export const runCommits = (runId: string) => invoke<T.Commit[]>("run_commits", { runId });
/** The run's events numbered after `afterSeq` (all of them without it), at most the last 500. */
export const runEvents = (runId: string, afterSeq: number | null = null) => invoke<T.SeqEvent[]>("run_events", { runId, afterSeq });
export const liveRuns = () => invoke<T.LiveRun[]>("live_runs");
export const suggestAgent = (taskId: string) => invoke<string | null>("suggest_agent", { taskId });
/** Each live run event, one call per event: they come in batches (`run-events`, at most one every 50 ms per run), in
 *  seq order. */
export const onRunEvent = (cb: (e: { runId: string; seq: number; event: T.RunEvent }) => void): Promise<UnlistenFn> =>
  listen<{ runId: string; events: T.SeqEvent[] }>("run-events", (m) => {
    for (const e of m.payload.events) cb({ runId: m.payload.runId, seq: e.seq, event: e.event });
  });
export const onRunsChanged = (cb: () => void): Promise<UnlistenFn> => listen("runs-changed", () => cb());

/** A card's changed files with their counts: its worktree (uncommitted changes included) against its merge base with main,
 *  else its branch, else the range saved at its merge, else its merge commit on main, else the pull request's diff.
 *  Each file's texts and hunks come from cardFileDiff. */
export const cardChanges = (taskId: string) => invoke<T.CardChanges>("card_changes", { taskId });
/** One changed file: its text at `from` and at `to` (null: the worktree as it is on disk), and git's hunks between them. */
export const cardFileDiff = (taskId: string, path: string, oldPath: string | null, from: string, to: string | null) =>
  invoke<T.FileDiff>("card_file_diff", { taskId, path, oldPath, from, to });
/** The changes one run committed: from the commit it started at to the one it ended at. */
export const runChanges = (runId: string) => invoke<T.CardChanges>("run_changes", { runId });
/** A project's docs page (the Docs section) in a browser: starts Hersir's docs server the first time (127.0.0.1 only) and
 *  gives its address with its key, new at each start, like http://127.0.0.1:4380/t/<key>. The page is at
 *  <address>/p/<project id>/; without the key every address is a 404. */
export const docsServe = () => invoke<string>("docs_serve");
/** The Docs page in this window: a project's docs index, a file's lines, a commit's changed lines (src/docs). */
export const docsIndex = (projectId: string) => invoke<DocsIndex>("docs_index", { projectId });
export const docsSource = (projectId: string, path: string) => invoke<DocsSourceFile>("docs_source", { projectId, path });
export const docsCommit = (projectId: string, hash: string) => invoke<DocsCommitPatches>("docs_commit", { projectId, hash });

// ---- Screenshots (GA-182, contract CS) ----
/** The card's screenshot sets, newest run first: every run of the card that got the Screenshots section, also one that
 *  saved none (its `shots` is empty), with what it left out and why its preview didn't start. They arrive when a run ends,
 *  before "runs-changed": reload on onRunsChanged. */
export const listScreenshots = (taskId: string) => invoke<T.ScreenshotSet[]>("list_screenshots", { taskId });
/** One screenshot's bytes (PNG, JPEG or WebP), for a blob: URL. Any id that isn't a run's screenshot is refused. */
export const screenshotBytes = (fileId: string) => invoke<ArrayBuffer>("screenshot_bytes", { fileId });

/** Pushes a Review card's branch and opens its pull request: with gh on GitHub, through Bitbucket's API on Bitbucket (keeps an open one). */
export const openPullRequest = (taskId: string) => invoke<T.PullInfo>("open_pull_request", { taskId });
/** Asks GitHub or Bitbucket about the card's pull request now; a merge moves the card to Done. */
export const checkPullRequest = (taskId: string) => invoke<T.PullInfo | null>("check_pull_request", { taskId });
/** HT-29: the pull requests of the cards a Chief answer links (identifiers or ids, in order), for the rows under it: only
 *  cards that have one. GitHub is asked about the first five (kept five minutes); a merge the PR check saw shows as merged. */
export const pullRequestsFor = (cardIds: string[]) => invoke<T.PullRow[]>("pull_requests_for", { cardIds });
export const detectGh = () => invoke<string | null>("detect_gh");
/** Settings → GitHub: whether gh is found, the account it is logged in as, and how pushes go (gh asks GitHub). */
export const githubStatus = () => invoke<T.GithubStatus>("github_status");
/** Check connection: gh, its login, ssh to GitHub, and whether you can push to each project with a GitHub link. */
export const githubCheck = () => invoke<T.ConnectionCheck>("github_check");
/** Log in with GitHub: starts gh's login in the browser; resolves with its one-time code and link. */
export const githubLogin = () => invoke<T.GithubLoginCode>("github_login");
/** Resolves when that login has ended, with the account gh logged in as (null if it didn't say); rejects with why not. */
export const githubLoginWait = () => invoke<string | null>("github_login_wait");
export const githubLoginCancel = () => invoke<void>("github_login_cancel");
/** Settings → Bitbucket: your Atlassian email, whether an API token is saved, and who it belongs to (asks Bitbucket). */
export const bitbucketStatus = () => invoke<T.BitbucketStatus>("bitbucket_status");
/** Saves your Atlassian email and API token in your keychain; fails with plain words when Bitbucket refuses them. */
export const bitbucketSaveLogin = (email: string, token: string) => invoke<void>("bitbucket_save_login", { email, token });
/** Removes the email and the token. */
export const bitbucketRemoveLogin = () => invoke<void>("bitbucket_remove_login");
/** Check connection: the token, ssh to each SSH host the Bitbucket projects push to (ssh.bitbucket.org, or your own alias for it),
 *  whether you can push to each project with a Bitbucket link, and a note for a remote that still names the old SSH host. */
export const bitbucketCheck = () => invoke<T.ConnectionCheck>("bitbucket_check");

/** HT-127: whether the keychain said no in this run of Hersir (then nothing asks it again until Try again). Never asks it. */
export const keychainStatus = () => invoke<T.KeychainStatus>("keychain_status");
/** Try again: asks the keychain once more, after it said no. */
export const keychainTryAgain = () => invoke<T.KeychainStatus>("keychain_try_again");

/** A local folder: whether it's a git repository, its branch, and its GitHub or Bitbucket remote as a link. */
export type RepoCheck = { isGit: boolean; branch?: string | null; dirty: boolean; github?: string | null; bitbucket?: string | null; suggestCopy?: string[] };
export const checkRepo = (path: string) => invoke<RepoCheck>("check_repo", { path });
/** HT-116: every card's worktree, by project, with its disk use. */
export const listOldWorktrees = () => invoke<T.OldWorktree[]>("list_old_worktrees");
/** Removes these worktrees and waits for them all (Settings → Data starts `startWorktreeRemoval` instead). */
export const removeOldWorktrees = (taskIds: string[]) => invoke<T.RemovedWorktree[]>("remove_old_worktrees", { taskIds });
/** Remove anyway: puts the worktree's uncommitted changes in git's stash, then removes it. */
export const removeOldWorktreeAnyway = (taskId: string) => invoke<T.RemovedWorktree>("remove_old_worktree_anyway", { taskId });
/** HT-116: starts removing these worktrees in the background and returns at once (`anyway`: Remove anyway); refused while
 *  one runs. */
export const startWorktreeRemoval = (taskIds: string[], anyway: boolean) =>
  invoke<T.WorktreeRemoval>("start_worktree_removal", { taskIds, anyway });
/** HT-116: the removal started last, running or ended; null before the first since Hersir started. */
export const worktreeRemoval = () => invoke<T.WorktreeRemoval | null>("worktree_removal");
/** HT-162: Stop: the removal ends after the worktree it is on, never in the middle of one; the removal as it is now
 *  (`stopped`), null before the first. One that already ended stays as it was. */
export const cancelWorktreeRemoval = () => invoke<T.WorktreeRemoval | null>("cancel_worktree_removal");
/** HT-166: true when Settings → Data says to install sccache: a project that isn't archived has a linked folder with a
 *  Cargo.toml at its top, and sccache is not on the PATH the runs use (HOST_ONLY: it looks at this computer). */
export const sccacheHint = () => invoke<T.SccacheHint>("sccache_hint");

// ---- the Editor (GA-107, contract C2): `folder` is always an EditorFolder.id, `path` always relative to it, with / ----
/** The folders the Editor may open: projects' linked folders, the folders under Settings → Editor folders, card worktrees. */
export const editorFolders = () => invoke<T.EditorFolder[]>("editor_folders");
/** One folder level, folders first; `dir` "" for the top. */
export const editorList = (folder: string, dir: string) => invoke<T.DirEntry[]>("editor_list", { folder, dir });
export const editorRead = (folder: string, path: string) => invoke<T.OpenedFile>("editor_read", { folder, path });
/** Saves; refuses with "changed on disk" when the file's version isn't `version` any more. Resolves with the new version. */
export const editorWrite = (folder: string, path: string, text: string, version: string) =>
  invoke<string>("editor_write", { folder, path, text, version });
export const editorCreate = (folder: string, path: string, dir: boolean) => invoke<void>("editor_create", { folder, path, dir });
export const editorRename = (folder: string, from: string, to: string) => invoke<void>("editor_rename", { folder, from, to });
export const editorDelete = (folder: string, path: string) => invoke<void>("editor_delete", { folder, path });
/** Go to file: tracked and untracked files git doesn't ignore. */
export const editorFiles = (folder: string) => invoke<string[]>("editor_files", { folder });
export const editorSearch = (folder: string, query: string, caseSensitive: boolean, wholeWord: boolean, regex: boolean) =>
  invoke<T.SearchResult>("editor_search", { folder, query, caseSensitive, wholeWord, regex });
/** The branch and each changed file's git status (local, no fetch). */
export const editorGit = (folder: string) => invoke<T.FolderGit>("editor_git", { folder });
/** The current version of each path ("" for a file that is gone), to notice outside changes. */
export const editorVersions = (folder: string, paths: string[]) => invoke<string[]>("editor_versions", { folder, paths });
/** VS Code, Zed and PhpStorm, those found on this computer (under any of their names, such as zeditor). */
export const editorApps = () => invoke<T.EditorApp[]>("editor_apps");
/** Opens the folder, or a file in it (at a line when given), in that editor. */
export const openInApp = (app: T.EditorApp["id"], folder: string, path: string | null, line: number | null) =>
  invoke<void>("open_in_app", { app, folder, path, line });

// ---- behind main in the Editor (GA-110, contract C3): how a folder stands against main, Fetch and Update ----
/** How the folder stands against main as last fetched (local only). */
export const editorMain = (folder: string) => invoke<T.FolderMain>("editor_main", { folder });
/** Fetches main first (at most 60 s; not again within a minute), then as editorMain. */
export const editorFetch = (folder: string) => invoke<T.FolderMain>("editor_fetch", { folder });
/** Starts Update in the background: resolves with what it will do, or rejects with why not (nothing changed). */
export const editorUpdate = (folder: string) => invoke<string>("editor_update", { folder });
export const onEditorUpdated = (cb: (e: T.EditorUpdated) => void): Promise<UnlistenFn> =>
  listen<T.EditorUpdated>("editor-updated", (m) => cb(m.payload));

// ---- a person's card (GA-111, contract C4): a card you do by hand, in the Editor or your own editor ----
/** Open in editor, on a card assigned to you: makes and prepares its worktree as for an agent, pins the card to you and moves
 *  it on from To do. Resolves with where it is (its folder is an EditorFolder id). */
export const startByHand = (taskId: string) => invoke<T.HandCard>("start_by_hand", { taskId });
export const handCard = (taskId: string) => invoke<T.HandCard>("hand_card", { taskId });
/** Commits every change in the card's worktree with this message. */
export const handCommit = (taskId: string, message: string) => invoke<T.Commit>("hand_commit", { taskId, message });
/** Pushes the card's branch like Gizai's push after a run; resolves with what it did ("Pushed hersir/ga-123-… (2 commits)."). */
export const handPush = (taskId: string) => invoke<string>("hand_push", { taskId });
/** Refuses uncommitted changes; pushes, moves the card to Testing (Review with its Testing switch off) and takes the pin off.
 *  Resolves with the column's name. */
export const handOver = (taskId: string) => invoke<string>("hand_over", { taskId });

// ---- terminals (GA-133, contract CT): your shell in one of the Editor's folders, kept in memory while Gizai runs ----
/** Every open terminal, in the order they were opened. */
export const terminalList = () => invoke<T.TerminalSession[]>("terminal_list");
/** Starts your shell in one of the Editor's folders (an EditorFolder id), at this size. Refuses, with the Editor's reason,
 *  a folder the Editor can't open or a card's worktree an agent is working on. `name` null: the folder's name, numbered. */
export const terminalOpen = (folder: string, cols: number, rows: number, name: string | null) =>
  invoke<T.TerminalSession>("terminal_open", { folder, cols, rows, name });
/** Sends the terminal's output to `onBytes`: first what it kept in memory (at most 256 KB), then everything new, in order.
 *  One listener per terminal: attaching again replaces the last one. */
export function terminalAttach(id: string, onBytes: (bytes: Uint8Array) => void): Promise<void> {
  const output = new Channel<ArrayBuffer>((b) => onBytes(new Uint8Array(b)));
  return invoke<void>("terminal_attach", { id, output });
}
/** What you typed or pasted (xterm's onData), or with `binary` xterm's onBinary: one byte per character. */
export const terminalInput = (id: string, data: string, binary = false) => invoke<void>("terminal_input", { id, data, binary });
/** The place showing the terminal has this size now; 0 columns or rows keeps the size it has. */
export const terminalResize = (id: string, cols: number, rows: number) => invoke<void>("terminal_resize", { id, cols, rows });
/** xterm.js has written this many more bytes (its write callback; send it every 100,000 bytes or so). Above 500,000 bytes
 *  not yet acknowledged the backend stops reading until it is back under 200,000, and the program waits, as in any terminal. */
export const terminalAck = (id: string, bytes: number) => invoke<void>("terminal_ack", { id, bytes });
/** Trimmed, at most 40 characters; an empty name gives the default back. */
export const terminalRename = (id: string, name: string) => invoke<T.TerminalSession>("terminal_rename", { id, name });
/** Ends the shell and everything it started; resolves when they are gone (at most about 3 s; on Windows at once). */
export const terminalClose = (id: string) => invoke<void>("terminal_close", { id });
/** After an open, a rename, a close, a shell's end and a change of `busy`: every open terminal. */
export const onTerminalsChanged = (cb: (list: T.TerminalSession[]) => void): Promise<UnlistenFn> =>
  listen<T.TerminalSession[]>("terminals-changed", (m) => cb(m.payload));
/** The clipboard's text, through the clipboard plugin (its one right: clipboard-manager:allow-read-text), so pasting
 *  into a terminal with Ctrl+Shift+V on Linux doesn't show WebKit's own Paste prompt. */
export const readClipboardText = () => readText();

// ---- updates: the release check and Update to <version> ----
/** This version, what the release check found, and the update that runs (or ran). */
export const updateStatus = () => invoke<T.UpdateStatus>("update_status");
/** Asks GitHub for the latest release now. */
export const checkForUpdates = () => invoke<T.UpdateStatus>("check_for_updates");
/** Check for new releases (at start and every six hours): on or off. */
export const setUpdateAutoCheck = (on: boolean) => invoke<T.UpdateStatus>("set_update_auto_check", { on });
/** Builds `version` in the background, backs up your data and installs it; resolves at once. */
export const startUpdate = (version: string) => invoke<T.UpdateStatus>("start_update", { version });
/** Stops an update while it gets the source or builds. */
export const stopUpdate = () => invoke<T.UpdateStatus>("stop_update");
/** Quits and starts the Gizai an update installed (agents at work are stopped first, as when you quit). */
export const restartGizai = () => invoke<void>("restart_gizai");
export const onUpdateChanged = (cb: () => void): Promise<UnlistenFn> => listen("update-changed", () => cb());

// ---- backups (GA-216, contract BK): snapshots in a backups folder, on a schedule ----
/** The settings, the backups folder in use and why it can't be used now, the snapshot that runs, the last one, the last
 *  error and when the next scheduled one is due. */
export const backupStatus = () => invoke<T.BackupStatus>("backup_status");
/** Rejects Keep outside 1..100 and a folder that can't be written, saying why. */
export const saveBackupSettings = (settings: T.BackupSettings) => invoke<T.BackupStatus>("save_backup_settings", { settings });
/** The snapshots in a folder, newest first; null: the folder in Settings. */
export const listBackups = (folder: string | null) => invoke<T.BackupEntry[]>("list_backups", { folder });
/** Starts one in the background; rejected without a folder or while one runs. */
export const backUpNow = () => invoke<T.BackupStatus>("back_up_now");
/** A snapshot started, took a step, ended or failed, or the settings changed. */
export const onBackupsChanged = (cb: (s: T.BackupStatus) => void): Promise<UnlistenFn> =>
  listen<T.BackupStatus>("backups-changed", (m) => cb(m.payload));

// ---- restore (GA-218, contract BR): check a snapshot, save today's data, stage it, swap it in at the next start ----
/** Starts restoring snapshot `name` from `folder` in the background; rejected while a backup or another restore runs. */
export const startRestore = (folder: string, name: string) => invoke<T.RestoreStatus>("start_restore", { folder, name });
/** What a restore is doing, and how the last one went at the start until it is dismissed. */
export const restoreStatus = () => invoke<T.RestoreStatus>("restore_status");
/** Removes the staged restore (a running one stops); the before-restore snapshot stays. */
export const cancelRestore = () => invoke<T.RestoreStatus>("cancel_restore");
/** Quits and starts the same Gizai again, which swaps the staged restore in (agents at work are stopped first); rejected
 *  while no restore is ready. */
export const restartToRestore = () => invoke<void>("restart_to_restore");
export const dismissRestoreResult = () => invoke<T.RestoreStatus>("dismiss_restore_result");
/** A restore started, took a step, was ready, failed or was cancelled, or its result was dismissed. */
export const onRestoreChanged = (cb: (s: T.RestoreStatus) => void): Promise<UnlistenFn> =>
  listen<T.RestoreStatus>("restore-changed", (m) => cb(m.payload));

// ---- Hersir Cloud (GA-359, research 5.4): the account, Cloud Backup and Restore from Hersir Cloud ----
// Each refusal is a sentence for people, shown as it is.
export const cloudStatus = () => invoke<T.CloudStatus>("cloud_status");
/** Opens the browser to sign in and waits for it, up to 10 minutes; cloudCancelSignIn stops the wait. */
export const cloudSignIn = () => invoke<T.CloudStatus>("cloud_sign_in");
export const cloudCancelSignIn = () => invoke<void>("cloud_cancel_sign_in");
export const cloudSignOut = () => invoke<T.CloudStatus>("cloud_sign_out");
/** The first computer only: makes the account key and answers its recovery code, shown once. */
export const cloudMakeKey = () => invoke<{ recoveryCode: string }>("cloud_make_key");
/** The recovery code's last group, typed back: the account's first code turns Cloud Backup on; a new code
 *  (cloudNewRecovery) replaces the old one, and Cloud Backup's settings stay. */
export const cloudConfirmRecovery = (lastGroup: string) => invoke<T.CloudStatus>("cloud_confirm_recovery", { lastGroup });
/** A computer whose key is "needed": the account's key from its recovery code. */
export const cloudEnterRecovery = (code: string) => invoke<T.CloudStatus>("cloud_enter_recovery", { code });
/** A new recovery code: the old one keeps working until the new one's last group is typed back (cloudConfirmRecovery). */
export const cloudNewRecovery = () => invoke<{ recoveryCode: string }>("cloud_new_recovery");
export const cloudSaveSettings = (s: T.CloudSettingsChange) => invoke<T.CloudStatus>("cloud_save_settings", { s });
/** GA-386: renames this computer (trimmed, 1 to 60 characters; else refused with its sentence, and nothing changes). Signed
 *  in, Hersir Cloud hears it before the answer; signed out, at the next sign-in. Its name in the status is the new one, and
 *  the rail and Use from other devices hear it (`hosts-changed`, `remote-changed`). */
export const cloudSetName = (name: string) => invoke<T.CloudStatus>("cloud_set_name", { name });
export const cloudBackUpNow = () => invoke<T.CloudStatus>("cloud_back_up_now");
/** The account's backups, newest first, each with the computer that made it. */
export const cloudListBackups = () => invoke<T.CloudBackup[]>("cloud_list_backups");
/** Downloads backup `name`, then GA-218's restore takes over (restore_status, restore-changed, restart_to_restore). */
export const cloudStartRestore = (name: string) => invoke<T.RestoreStatus>("cloud_start_restore", { name });
export const cloudComputers = () => invoke<T.CloudComputer[]>("cloud_computers");
export const cloudRemoveComputer = (id: string, lost: boolean) => invoke<T.CloudComputer[]>("cloud_remove_computer", { id, lost });
/** The account page in the browser. */
export const cloudOpenAccount = () => invoke<void>("cloud_open_account");
/** The account, the plan, the key or Cloud Backup changed (a backup's step too). */
export const onCloudChanged = (cb: (s: T.CloudStatus) => void): Promise<UnlistenFn> =>
  listen<T.CloudStatus>("cloud-changed", (m) => cb(m.payload));

// ---- Hersir Cloud Teams (HT-136; research 5.3, word for word) ----
// Shown only when TEAMS_ON (lib/teams.ts). Each refusal is a sentence for people, shown as it is.
/** The account's workspaces, each with your role and whether it is open on this computer. */
export const workspaces = () => invoke<T.Workspace[]>("workspaces");
/** Opens the workspace on this computer (HOST_ONLY: it downloads data to this computer). */
export const workspaceOpen = (workspaceId: string) => invoke<void>("workspace_open", { workspaceId });
/** Closes it here; refused while this computer shares a project with it (HOST_ONLY). */
export const workspaceClose = (workspaceId: string) => invoke<void>("workspace_close", { workspaceId });
/** Shares the project with the workspace from this computer, and keeps it current (HOST_ONLY: it sends data off this computer). */
export const shareProject = (projectId: string, workspaceId: string) => invoke<void>("share_project", { projectId, workspaceId });
/** Stops sharing it: it stays here as it is (HOST_ONLY). */
export const unshareProject = (projectId: string) => invoke<void>("unshare_project", { projectId });
export const sharedProjects = () => invoke<T.SharedProject[]>("shared_projects");
/** What hasn't gone to Hersir Cloud: changes waiting, and refused ones with why. */
export const outbox = () => invoke<T.OutboxEntry[]>("outbox");
/** Try again: a refused change waits to be sent again. */
export const outboxRetry = (id: string) => invoke<void>("outbox_retry", { id });
/** Drop: a refused change is never sent; the row stays as it is here. */
export const outboxDrop = (id: string) => invoke<void>("outbox_drop", { id });
/** HT-139: opens a workspace's shared project on this computer, as a copy: `folder` is your clone of its repository,
 *  `columns` the agents that work each of its columns (column id → agent ids). Refused while a project here has its key
 *  (HOST_ONLY: it downloads data to this computer). HT-171: `auto`, the column ids whose agents start its cards by
 *  themselves here (Starts cards by itself); refused for a column that takes no agents, has none picked or no next column. */
export const openSharedProject = (workspaceId: string, projectId: string, folder: string, columns: Record<string, string[]>, auto: string[] = []) =>
  invoke<void>("open_shared_project", { workspaceId, projectId, folder, columns, auto });
/** HT-139: the workspace's members, each a person actor here (`actorId` is the member id on every copy); `isYou` marks yours. */
export const members = (workspaceId: string) => invoke<T.WorkspaceMember[]>("members", { workspaceId });
/** HT-140: Take: this computer claims the shared card on Hersir Cloud, and its agents may run it; only the computer that took
 *  a card runs it. Refused with "Taken by Ana on PC" when another computer holds it, and offline (ALLOWED, like Run). */
export const takeCard = (taskId: string) => invoke<T.CardClaim>("take_card", { taskId });
/** HT-140: Release: this computer lets the shared card go, and its agents leave it until it is taken again. */
export const releaseCard = (taskId: string) => invoke<void>("release_card", { taskId });
/** HT-140: whose the shared card's claim is, as this computer knows it; null when nothing is known (or the card isn't shared). */
export const cardClaim = (taskId: string) => invoke<T.CardClaim | null>("card_claim", { taskId });
/** HT-142: the projects the workspace shares, each with its columns and repository, for Open on this computer. */
export const workspaceProjects = (workspaceId: string) => invoke<T.WorkspaceProject[]>("workspace_projects", { workspaceId });
/** HT-142: the shared card's description or acceptance criteria that Hersir Cloud refused because someone changed it
 *  meanwhile, with your text (Use mine, Keep theirs); null when there is none. */
export const cardConflict = (taskId: string) => invoke<T.CardConflict | null>("card_conflict", { taskId });
/** HT-171: a shared card's run summaries, newest first: a teammate's run comes from Hersir Cloud's rows (ALLOWED: it only
 *  reads). */
export const cardRunSummaries = (taskId: string) => invoke<T.RunSummary[]>("card_run_summaries", { taskId });
/** The workspaces, one opened or closed here, a share or a role changed: ask `workspaces` and `sharedProjects` again. */
export const onWorkspacesChanged = (cb: () => void): Promise<UnlistenFn> => listen<null>("workspaces-changed", () => cb());
/** The outbox changed: its items. */
export const onOutboxChanged = (cb: (items: T.OutboxEntry[]) => void): Promise<UnlistenFn> =>
  listen<T.OutboxEntry[]>("outbox-changed", (m) => cb(m.payload));
/** HT-140: a shared card was taken or released, or its claim changed (here or on another computer): the card's id, null for
 *  several. Ask `cardClaim` again. */
export const onClaimsChanged = (cb: (taskId: string | null) => void): Promise<UnlistenFn> =>
  listen<string | null>("claims-changed", (m) => cb(m.payload));
/** HT-171: you were removed from a workspace: its name (TC06, "You were removed from Yotech"). */
export const onWorkspaceRemoved = (cb: (name: string) => void): Promise<UnlistenFn> =>
  listen<{ name: string }>("workspace-removed", (m) => cb(m.payload?.name ?? ""));

// ---- Hersir on your other computers (GA-328; research 5.8, Hersir's commands for the remote screens) ----
// On a host: Use from other devices, its devices and pairing. On a device: the hosts in the rail, the window's workspace
// (host_select: from then on the window's commands go to that host), pairing by code, and the repository note (A1).
export const remoteStatus = () => invoke<T.RemoteStatus>("remote_status");
export const remoteSet = (s: { on?: boolean; keepAwake?: boolean }) => invoke<T.RemoteStatus>("remote_set", { s });
/** The host: a pairing slot of 5 minutes, its QR link and the HP- code to type. */
export const remotePairStart = () => invoke<T.Pairing>("remote_pair_start");
export const remotePairAnswer = (pairingId: string, add: boolean, scope: T.RemoteScope) =>
  invoke<T.RemoteStatus>("remote_pair_answer", { pairingId, add, scope });
export const remotePairCancel = (pairingId: string) => invoke<void>("remote_pair_cancel", { pairingId });
/** HT-148: Add (`add` true) or Not this phone on a signed-in phone's request (HOST_ONLY). */
export const remotePairRequestAnswer = (id: string, add: boolean) => invoke<T.RemoteStatus>("remote_pair_request_answer", { id, add });
export const remoteRemoveDevice = (id: string) => invoke<T.RemoteStatus>("remote_remove_device", { id });
export const remoteDisconnectAll = () => invoke<void>("remote_disconnect_all");
export const remoteDeviceLog = (id: string) => invoke<T.RemoteAction[]>("remote_device_log", { id });
/** The hosts, this computer first. */
export const hosts = () => invoke<T.Host[]>("hosts");
/** A device pairs with a host by the HP- code it shows. */
export const hostPair = (code: string) => invoke<T.Host[]>("host_pair", { code });
/** The window's workspace: this computer's, or a host's. */
export const hostSelect = (hostId: string) => invoke<void>("host_select", { hostId });
export const hostCheckAgain = (hostId: string) => invoke<T.Host>("host_check_again", { hostId });
export const hostNotifyWhenBack = (hostId: string, on: boolean) => invoke<void>("host_notify_when_back", { hostId, on });
/** A1: the projects on other hosts with this repository, from the directories this computer keeps. */
export const repoElsewhere = (repoUrl: string) => invoke<T.RepoElsewhere[]>("repo_elsewhere", { repoUrl });
/** This computer as a host, at each change. Its `pairing` is the pairing it offers now, with `joined` once a device joins
 *  and `problem` once it ended, so Add a device can ask its question (B7); its `request` a signed-in phone's request,
 *  which the window asks about by itself (HT-148). */
export const onRemoteChanged = (cb: (s: T.RemoteStatus) => void): Promise<UnlistenFn> =>
  listen<T.RemoteStatus>("remote-changed", (m) => cb(m.payload));
export const onHostsChanged = (cb: (h: T.Host[]) => void): Promise<UnlistenFn> =>
  listen<T.Host[]>("hosts-changed", (m) => cb(m.payload));

/** Fires after any write; screens refetch what they show. */
export const onRowsChanged = (cb: (table: string) => void): Promise<UnlistenFn> =>
  listen<{ table: string }>("rows-changed", (e) => cb(e.payload.table));

// ---- chat with the Team Lead ----
/** The chats, newest activity first: the `limit` newest, or all of them. */
export const listChatThreads = (limit?: number) => invoke<T.ChatThread[]>("list_chat_threads", { limit: limit ?? null });
/** One chat, such as an earlier one opened from Earlier chats. */
export const getChatThread = (threadId: string) => invoke<T.ChatThread>("get_chat_thread", { threadId });
/** HT-6: the one chat you write in: the same one each time, also after a restart, and made when you wrote in no chat yet.
 *  Every other chat is an earlier chat, there to read. */
export const mainChat = () => invoke<T.ChatThread>("main_chat");
/** Earlier chats (#/chats): the chats whose title or messages (yours and the Chief's) hold `query`, newest first; all for "". */
export const searchChatThreads = (query: string) => invoke<T.ChatHit[]>("search_chat_threads", { query });
export const chatMessages = (threadId: string) => invoke<T.ChatMessage[]>("chat_messages", { threadId });
/** GA-420: a page of a chat's messages, so a long chat opens at once (also on another computer's workspace): the newest
 *  `limit` (100 when not given, at most 500), the `limit` written just `before` a message, or those `after` one, oldest
 *  first; fewer when they are over 768 KiB of JSON together (at least one), and `hasEarlier` (`hasLater` with `after`)
 *  says there are more. Without `before` it also has the cards the Chief's messages link and the calls that put cards on
 *  hold anywhere in the chat. Not in lib/tables' READS: useChat asks for it itself and keeps what it has.
 *  HT-27: `around` (a message's id, such as a search hit) opens the chat at that message: it with the `limit` before it and
 *  the `limit` after it (50 when not given, at most 250), `hasEarlier` and `hasLater`, and the chat's cards and holds. Not
 *  with `before` or `after`. */
export const chatMessagesPage = (threadId: string, at: { limit?: number; before?: string; after?: string; around?: string } = {}) =>
  invoke<T.ChatPage>("chat_messages_page", { threadId, limit: at.limit ?? null, before: at.before ?? null, after: at.after ?? null,
    ...(at.around ? { around: at.around } : {}) });
/** HT-27: search over every message (yours and the Chief's, in the main chat and in earlier chats, also those not loaded),
 *  cards, pull requests and files: hits in groups, each with a snippet and the ranges that match, and each group's count.
 *  Every word of `query` must be there, each as the start of a word (`webh` finds "webhook"); words joined by a sign go
 *  together (`API-41`), and so does a "phrase in quotes"; case and accents don't count. `projectId` narrows it to a project:
 *  its cards, their pull requests and files, and the messages that link it or one of its cards. `limit`: hits per group (20
 *  when not given, at most 200). */
export const search = (query: string, scope: T.SearchScope = "all", projectId?: string | null, limit?: number) =>
  invoke<T.SearchResults>("search", { query, scope, projectId: projectId ?? null, limit: limit ?? null });
/** Sends a message in the chat with the Chief (`mainChat`) and starts the answer (queued while the Chief answers there);
 *  resolves with the thread id. `threadId` names that chat or is null; with null it runs on `cli` from now on when one was
 *  picked. An earlier chat is refused: "This is an earlier chat. Write in the chat with the Chief." `files`: paths of files
 *  added to the message, which go with it (the text may be empty then); one that can't be read fails the send.
 *  `answersItem` (HT-7): the id of what the Chief asked there (`waitingItems`) that this message answers. The Chief is told
 *  which item and cards it answers, and the item no longer waits; one with an answer is refused: "You answered this already."
 *  `picks` (HT-23): the text box's pills changed for projects named with @: the cards the answer makes for such a project
 *  (also those its Coordinator makes from the Chief's hand-over in that turn) run on that line, and no later ones. A pick
 *  its CLI or effort can't take is refused before anything is stored. */
export const sendChat = (threadId: string | null, text: string, cli?: string | null, files: string[] = [], answersItem?: string, picks: T.RunsOnPick[] = []) =>
  invoke<string>("send_chat", { threadId, text, cli: cli ?? null, files, ...(answersItem ? { answersItem } : {}), ...(picks.length ? { picks } : {}) });
/** HT-7: what the Chief asked you in the main chat that still waits for you, the newest first. */
export const waitingItems = () => invoke<T.ChatItem[]>("waiting_items");
/** HT-81: one ask, waiting or not, by its id (the message's: ask_you's `item.id`, also in the result of a Coordinator's ask_you
 *  block under its answer in the main chat), with `answer`, `closed` and `recommended`. */
export const chatItem = (id: string) => invoke<T.ChatItem>("chat_item", { id });
/** HT-12: everything that waits for you, the oldest first: what the Chief asks, the calls that wait for Approve, and the cards
 *  on hold or to review (HT-93: not those in Deploy). The blocks under Waiting for you at the end of the main chat. */
export const waiting = () => invoke<T.Waiting[]>("waiting");
/** HT-12: you dealt with a card's block under Waiting for you: a note line in the main chat says so ("You merged API-41"). */
export const waitingDone = (cardId: string, done: "merged" | "sent_back" | "continued" | "cleared") => invoke<void>("waiting_done", { cardId, done });
/** HT-19: your answer to an agent run's question under Waiting for you (its id is `permission:<run id>:<request id>`):
 *  allow lets its tool run once, always lets it run and asks no more for what Claude Code suggested, deny makes the agent go
 *  on without it. Fails when the run has ended or the question was answered. */
export const answerPermission = (runId: string, requestId: string, answer: T.PermissionAnswer) =>
  invoke<void>("answer_permission", { runId, requestId, answer });
/** HT-25: the chat's status bar: one chip per project, in the bar's order (asks, hold, working and testing, review, idle). */
export const statusBar = () => invoke<T.ProjectStatus[]>("status_bar");
/** HT-48: what each project's Coordinator does now, in the projects' order. */
export const coordinators = () => invoke<T.CoordinatorState[]>("coordinators");
/** HT-48: your message in a Coordinator's conversation beside the chat: it goes to that Coordinator directly, and its answer
 *  stays in its own thread. Returns that thread's id; refused for an archived project or a Coordinator that can't answer now.
 *  HT-71: `files` (paths, as `sendChat` takes them, checked by `checkFiles`) go to the Coordinator with the message.
 *  HT-23: `picks`, as `sendChat` takes them. */
export const messageCoordinator = (projectId: string, text: string, files?: string[], picks: T.RunsOnPick[] = []): Promise<string> =>
  invoke<string>("message_coordinator", { projectId, text, files: files ?? [], ...(picks.length ? { picks } : {}) });
/** HT-26: Merge on a card in Review beside the chat: merges its pull request by the Chief's merge rules but its Chief may
 *  merge switch; refused with the reason (failing checks, conflicts, QA not on its latest commit). */
export const mergeCard = (cardId: string) => invoke<Record<string, unknown>>("merge_card", { cardId });
/** HT-26: the time and tokens of the runs created from `since` up to (not including) `until`, Unix ms. */
export const workBetween = (since: number, until: number) => invoke<T.WorkTotals>("work_between", { since, until });
/** HT-7: × on what the Chief asked: it no longer waits for you, and stays in the chat to read. */
export const dismissItem = (id: string) => invoke<void>("dismiss_item", { id });
/** Which picked or dropped paths can be added to a chat message, and a plain sentence for each that can't (a folder, over 1 GB). */
export const checkFiles = (paths: string[]) => invoke<T.FileCheck>("check_files", { paths });
/** The clipboard's image (GA-304), read by Hersir itself and saved as a PNG under `<data dir>/pasted/`: its path, or null
 *  when the clipboard holds no image. Fails with one sentence starting "The clipboard's image couldn't be pasted: ". */
export const pasteClipboardImage = () => invoke<string | null>("paste_clipboard_image");
/** The id of the page a link to a Hersir item (hersir:, or gizai: before GA-434) opens: a task by identifier (GA-12), a project by key (GA); others name their id already. */
export const itemId = (kind: string, key: string) => invoke<string>("item_id", { kind, key });
export const chatQueue = (threadId: string) => invoke<T.QueuedMessage[]>("chat_queue", { threadId });
export const editQueuedChat = (id: string, text: string) => invoke<T.QueuedMessage>("edit_queued_chat", { id, text });
export const removeQueuedChat = (id: string) => invoke<void>("remove_queued_chat", { id });
/** Send now: the chat's queued messages go together. */
export const sendChatQueue = (threadId: string) => invoke<void>("send_chat_queue", { threadId });
/** Runs on under the text box; null: the Team Lead's Runs on. */
export const setChatCli = (threadId: string, cli: string | null) => invoke<T.ChatThread>("set_chat_cli", { threadId, cli });
/** Answer on <CLI> under a usage-limit note. */
export const answerChatOn = (threadId: string, cli: string, noteId: string) => invoke<void>("answer_chat_on", { threadId, cli, noteId });
export const chatClis = () => invoke<T.ChatCli[]>("chat_clis");
export const stopChat = (threadId: string) => invoke<void>("stop_chat", { threadId });
/** A Team Lead chat no longer waits for you. */
export const dismissChat = (threadId: string) => invoke<void>("dismiss_chat", { threadId });
/** GA-102: the Team Lead's calls that wait for your approval in a chat (after a tool from outside Gizai), each with its preview. */
export const pendingActions = (threadId: string) => invoke<T.PendingAction[]>("pending_actions", { threadId });
/** Approve: runs exactly that call, once, with every other rule in force; the chat gets a note with what happened. Fails for a call
 *  that no longer waits (approved, discarded, or replaced by a newer one). */
export const approvePendingAction = (id: string) => invoke<T.PendingAction>("approve_pending_action", { id });
/** Approve all: the calls you saw, one after the other in the order given. */
export const approvePendingActions = (ids: string[]) => invoke<T.PendingAction[]>("approve_pending_actions", { ids });
/** Discard: nothing runs; the chat gets a note with what was discarded. */
export const discardPendingAction = (id: string) => invoke<T.PendingAction>("discard_pending_action", { id });
export const chatLive = () => invoke<T.ChatStatus[]>("chat_live");
export const chatAgent = () => invoke<T.Member | null>("chat_agent");
/** Each event of a chat's answer, one call per event: they come in batches (`chat-events`, at most one every 50 ms per
 *  chat, pieces of text one after the other joined into one). */
export const onChatEvent = (cb: (e: T.ChatEvent) => void): Promise<UnlistenFn> =>
  listen<{ threadId: string; events: T.ChatEvent[] }>("chat-events", (m) => { for (const e of m.payload.events) cb(e); });
export const onChatChanged = (cb: () => void): Promise<UnlistenFn> => listen("chat-changed", () => cb());
