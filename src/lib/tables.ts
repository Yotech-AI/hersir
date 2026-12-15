// Which tables each read shows (GA-190; research docs/research/performance.md F1, P2). After a write the backend sends
// `rows-changed` with the table it wrote (src-tauri: commands.rs, runs.rs, chat.rs, tools/, …), and a screen reloads a
// read only when the notice names one of the read's tables. A read that isn't here reloads after any write, as before.
//
// The names are the notices' names, which aren't always the table written: "team" is an agent's MCP servers and tools
// (agent_configs, save_agent_mcp and save_agent_cli_tools), "subscription_limits" a settings row;
// "actors" also covers agent_configs and team_members, "teams" a new team's members and columns, "workflow_states" the
// columns' agents, "projects" the repositories, "docs" a doc's versions, "tasks" a card's labels. Some writes name another table than one
// they also change, so a read lists that notice too: a saved chat message also changes its chat's last activity but sends
// "chat_messages"; a run's start sets its card's branch but sends "runs"; a run's end writes the run but sends "tasks"
// and "comments"; the Team Lead's own notes can appear with a chat answer or a board check ("chat_messages", "runs").

const CARDS = ["tasks", "workflow_states", "projects", "actors", "runs", "labels"];
const CHATS = ["chat_threads", "chat_messages", "pending_actions", "tasks"];
const MEMBERS = ["actors", "team", "teams"];

/** The tables each read command's answer comes from, by command (src/api.ts). */
export const READS: Readonly<Record<string, readonly string[]>> = {
  list_tasks: CARDS,
  get_task: CARDS,
  get_builds_on: CARDS,
  list_archived_tasks: CARDS,
  // HT-112: a batch's cards, their columns, their merge into the feature branch and its QA card. Every batch write sends
  // "tasks" (src-tauri/src/batches.rs; the PR check's merge into the feature branch or into main moves or notes a card)
  list_batches: ["tasks", "workflow_states"],
  task_activity: ["tasks", "comments", "actors", "runs"],
  list_comments: ["comments", "actors"],
  list_teams: ["teams"],
  get_team: ["teams", "team", "actors", "workflow_states", "labels"],
  get_agent: MEMBERS,
  // HT-22: the Chief on its line, which Settings → Defaults may give it
  chat_agent: [...MEMBERS, "settings"],
  // HT-22: Settings → Defaults; what a card's next run runs on (its pick, its agent, its project's line, the defaults)
  runs_on_defaults: ["settings"],
  resolve_runs_on: ["tasks", "actors", "projects", "settings", "workflow_states"],
  // HT-65: a chat's own Runs on, its agent's line, Settings → Defaults (and Settings → Coding CLIs)
  thread_runs_on: ["chat_threads", "actors", "settings"],
  // HT-59: each Coordinator's line and its conversation's own Runs on
  coordinators_runs_on: ["chat_threads", "actors", "settings"],
  list_projects: ["projects", "clients", "tasks", "runs"],
  get_project: ["projects", "clients", "tasks", "runs"],
  list_users: ["actors", "tasks"],
  list_clients: ["clients", "contacts", "tasks", "projects"],
  get_client: ["clients", "contacts", "tasks", "projects"],
  list_contacts: ["contacts"],
  memory_notes: ["docs", "actors", "runs", "chat_messages"],
  memory_recent: ["docs", "actors", "runs", "tasks"],
  agent_notes: ["docs", "actors", "team", "teams", "tasks", "runs", "chat_messages"],
  // HT-91: how full Memory is (the sidebar's Memory row, the Memory page's bar); the Chief's notes change with its answers
  memory_size: ["docs", "runs", "chat_messages"],
  list_chat_threads: CHATS,
  get_chat_thread: CHATS,
  main_chat: CHATS,
  // what the Chief asks names its cards by their identifiers, which never change: a card's write doesn't read it again
  waiting_items: ["chat_messages", "chat_threads"],
  // HT-81: one ask; your answer to it may wait in the chat's queue, which sends "chat_messages" too
  chat_item: ["chat_messages", "chat_threads"],
  // HT-12: what the Chief asks, the calls that wait for Approve, and the cards that need you (a run's end sends "tasks")
  waiting: ["chat_messages", "chat_threads", "pending_actions", "tasks", "runs", "projects"],
  // HT-25: a run's start sends "runs", its end "tasks"; what the Chief asks "chat_messages"; the agents' effort "team"
  status_bar: ["runs", "tasks", "projects", "chat_messages", "chat_threads", "actors", "team", "settings"],
  // HT-48: a turn's messages, what a Coordinator asks and its calls kept for Approve; the projects and their Coordinators
  coordinators: ["chat_messages", "chat_threads", "pending_actions", "projects", "actors"],
  // HT-26: a run's start sends "runs", its end "tasks"
  work_between: ["runs", "tasks"],
  list_runs: ["runs", "tasks", "actors"],
  agent_runs: ["runs", "tasks", "actors"],
  agent_stats: ["runs", "tasks"],
  list_files: ["files"],
  list_docs: ["docs"],
  get_doc: ["docs"],
  doc_versions: ["docs", "actors"],
  list_labels: ["labels", "tasks"],
  usage_summary: ["runs", "tasks", "actors", "projects", "teams"],
  // a run's start sends "runs", its end "tasks"; a column renamed "workflow_states"
  project_time: ["runs", "tasks", "workflow_states"],
  subscription_limits: ["subscription_limits", "settings", "actors", "team", "teams", "chat_threads"],
};

/** Of a read's tables, those that only feed counts and sums in it: a project's open and done cards and this month's
 *  cost, a person's open cards, a client's projects and cards. A screen that doesn't show them (the sidebar, the board,
 *  a card's pickers) leaves them out (useData's `counts: false`), so a card's write doesn't reload its projects. */
export const COUNTS: Readonly<Record<string, readonly string[]>> = {
  list_projects: ["tasks", "runs"],
  get_project: ["tasks", "runs"],
  list_users: ["tasks"],
  list_clients: ["tasks", "projects"],
  get_client: ["tasks", "projects"],
};

/** The tables a fetch that called `commands` shows, or null when a write to any table counts: it called a read this
 *  map doesn't know, or none before it returned (it may call one later). `counts: false` leaves out COUNTS. */
export function tablesOf(commands: readonly string[], counts = true): Set<string> | null {
  if (commands.length === 0) return null;
  const out = new Set<string>();
  for (const c of commands) {
    const tables = READS[c];
    if (!tables) return null;
    const skip = counts ? undefined : COUNTS[c];
    for (const t of tables) if (!skip?.includes(t)) out.add(t);
  }
  return out;
}
