// Browser mode's demo chat: a made-up conversation with the Chief about the fixtures' Kade portal, so the chat's screens
// (your messages, the Chief's text and tool calls, a question answered and one waiting, a call waiting for your OK) show
// without a backend. A ready answer sent for a question folds it and shows as your message, until the page is reloaded.
import { emit } from "@tauri-apps/api/event";
import type { ChatAsk, ChatMessage, ChatStatus, ChatThread, EditorFolder, FolderGit, OpenedFile, PendingAction, Waiting } from "../types";

type Row = Record<string, unknown>;

const THREAD = "demo-chat";
const CHIEF = "01a1b19a-2fda-749f-abb5-da4dc775f938";
const KADE_PROJECT = "01a1b19a-2be5-77c9-94a7-49c1eb4154a3";
const KADE_1 = "01a1b19a-2be7-7753-b1c5-51e9c36c3a66";
const KADE_2 = "01a1b19a-2be8-777e-b55a-c693701536ec";
const KADE_3 = "01a1b19a-2be9-759c-86c1-365829fbd085";
const KADE_4 = "01a1b19a-2bea-7134-badf-129243bc5788";
const MIN = 60_000;

/** The demo as it is now: messages and the calls waiting for your OK. Made when the module loads, so times are recent. */
function demo() {
  const t0 = Date.now() - 40 * MIN;
  let n = 0;
  const msg = (role: string, at: number, m: Partial<ChatMessage> = {}): ChatMessage =>
    ({ id: `demo-${++n}`, threadId: THREAD, role, createdAt: t0 + at * MIN, ...(role === "user" ? {} : { authorId: CHIEF, authorName: "Chief" }), ...m });
  const tool = (at: number, run: string, toolName: string, input: Row, result?: unknown, isError = false) =>
    msg("tool", at, { runId: run, toolName, tool: { id: `call-${n + 1}`, input, ...(result === undefined ? {} : { result: typeof result === "string" ? result : JSON.stringify(result), isError }) } });
  const ask = (a: Partial<ChatAsk> & Pick<ChatAsk, "kind" | "title" | "answers">): ChatAsk =>
    ({ taskIds: [], tasks: [], waiting: true, answeredAt: null, dismissedAt: null, recommended: null, closed: null, ...a });
  const messages: ChatMessage[] = [
    msg("user", 0, { bodyMd: "What's left on the Kade portal before Friday's demo?" }),
    msg("agent", 1, { runId: "run-1", bodyMd: "I'll check the board first." }),
    tool(1, "run-1", "mcp__hersir__check_board", { project: "KADE" }, { count: 4 }),
    tool(1, "run-1", "mcp__hersir__list_tasks", { project: "KADE" }, { count: 4 }),
    tool(1, "run-1", "Read", { file_path: "/home/you/code/kade/app/Exports/InvoiceCsv.php" }, "<?php …"),
    tool(1, "run-1", "Grep", { pattern: "RateLimiter::for" }, "routes/api.php:14"),
    tool(1, "run-1", "mcp__hersir__update_task", { task: "KADE-9" }, "KADE-9 isn't a card in Kade portal", true),
    msg("agent", 2, { runId: "run-1", bodyMd: "Four cards are open on **Kade portal**:\n\n- KADE-1 Export invoices as CSV, in progress\n"
      + "- KADE-2 Rate limit the public tracking endpoint, in testing\n- KADE-3 Remember column order per user, in review\n"
      + "- KADE-4 Driver app offline queue, still in the backlog\n\nKADE-1 to KADE-3 make Friday. KADE-4 doesn't.\n\n"
      + "KADE-1's export is in `app/Exports/InvoiceCsv.php`, and the CSV's header row at `app/Exports/InvoiceCsv.php:18`." }),
    msg("agent", 2, { runId: "run-1", bodyMd: "KADE-4 is still a one-page spec. Should I move it out of this week, or split off a smaller first step we can show?",
      item: ask({ kind: "question", title: "What to do with KADE-4 before the demo?", taskIds: [KADE_4], tasks: ["KADE-4"],
        answers: ["Move it to next week", "Split off a smaller first step", "Keep it, I'll decide Thursday"], recommended: 2,
        waiting: false, answeredAt: t0 + 5 * MIN }) }),
    msg("user", 5, { bodyMd: "Split off a smaller first step" }),
    msg("agent", 6, { runId: "run-2", bodyMd: "Done. I made the first step its own card and read the demo notes Jeffrey linked." }),
    tool(6, "run-2", "mcp__hersir__create_task", { title: "Driver app: offline queue, first step", project: "KADE" },
      { link: { page: "task", id: KADE_4, label: "KADE-4" } }),
    tool(6, "run-2", "WebFetch", { url: "https://notes.example.com/kade-demo" }, "Demo checklist …"),
    tool(7, "run-2", "mcp__hersir__write_doc", { doc: "Demo checklist" },
      "write_doc wasn't run: this answer used WebFetch, so Hersir keeps the call for the user to approve.", true),
    msg("agent", 7, { runId: "run-2", bodyMd: "Adding KADE-1 to the demo checklist waits for your OK, as I read a web page in this answer." }),
    msg("agent", 8, { runId: "run-2", bodyMd: "KADE-3 passed QA and its pull request #212 is green. Merge it into main?",
      item: ask({ kind: "approval", title: "Merge KADE-3?", taskIds: [KADE_3], tasks: ["KADE-3"], answers: ["Merge it", "Not yet"], recommended: 1 }) }),
  ];
  const pending: PendingAction[] = [{
    id: "demo-pending-1", threadId: THREAD, runId: "run-2", actorId: CHIEF, tool: "mcp__hersir__write_doc", args: { doc: "Demo checklist" },
    outsideTool: "WebFetch", status: "pending", createdAt: t0 + 7 * MIN,
    preview: { line: "Adds a line to the doc Demo checklist", fields: [{ label: "Doc", value: "Demo checklist" }], text: "- [ ] Export invoices as CSV (KADE-1)" },
  }];
  // a question the Kade Coordinator asked in its own thread, after the Chief's: Waiting for you lists it with the Chief's
  const elsewhere: ChatMessage[] = [{ id: "demo-coord-ask", threadId: "demo-coord", role: "agent", authorId: "demo-coord", authorName: "KADE Coordinator",
    createdAt: t0 + 9 * MIN, bodyMd: "KADE-2's rate limit is 60 a minute per IP. The tracking page polls every 5 s, so one open page uses 12. Keep 60?\n\n"
      + "To see what a page uses now, run:\n\n```\ncurl -s -o /dev/null -w '%{http_code} %{time_total}s\\n' -H 'Accept: application/json' "
      + "'https://kade-portal.test/api/tracking/KD-20931?poll=1&client=driver-app'\n```\n\nThen:\n\n```\ncd ~/kade-portal\nphp artisan route:list --path=tracking\n```",
    item: ask({ kind: "question", title: "Rate limit for the tracking endpoint?", tasks: ["KADE-2"], answers: ["Keep 60 a minute", "Raise it to 120"], recommended: 1 }) }];
  // Jeffrey's boss sees five and more waiting: cards wait too, as waiting() gives them, the oldest first
  const card = (kind: Waiting["kind"], id: string, ref: string, name: string, at: number, w: Pick<Waiting, "title"> & Partial<Waiting>): Waiting =>
    ({ id: `${kind}:${id}`, kind, project: { id: KADE_PROJECT, name: "Kade portal" }, card: { id: ref, title: name }, since: t0 + at * MIN,
      links: [{ card: { id: ref, title: name }, pullRequest: null }], ...w });
  const cards = [
    card("hold", KADE_4, "KADE-4", "Driver app offline queue", 3, { title: "Kade portal has a card on hold",
      text: "Waits for the sync endpoint, which isn't made yet. Its first real run also waits until you say which test phones to use." }),
    card("review", KADE_3, "KADE-3", "Remember column order per user", 4, { title: "Kade portal is ready for your review" }),
    card("run_for_me", KADE_1, "KADE-1", "Export invoices as CSV", 6, { title: "Kade portal asks you to run a command",
      text: "The CSV test needs PHP's zip extension.", commands: ["sudo apt install php8.3-zip"] }),
    card("hold", KADE_2, "KADE-2", "Rate limit the public tracking endpoint", 8, { title: "Kade portal has a card on hold",
      text: "Waits for your answer on the rate limit: 60 or 120 a minute." }),
  ];
  return { messages, pending, elsewhere, cards };
}

const state = demo();

// The Kade portal's folder in the Editor's folders, with the one file the demo names: its file link shows, and opens it.
const KADE_FOLDER: EditorFolder = { id: "/home/you/code/kade", path: "~/code/kade", name: "kade", kind: "project",
  projectId: KADE_PROJECT, taskId: null, readOnly: false, readOnlyWhy: null };
const FILES: Record<string, string> = {
  "app/Exports/InvoiceCsv.php": ["<?php", "", "namespace App\\Exports;", "", "use App\\Models\\Invoice;", "use Illuminate\\Support\\Collection;", "",
    "/** Invoices as CSV, for the office's monthly export (KADE-1). */", "class InvoiceCsv", "{", "    public function __construct(private Collection $invoices)",
    "    {", "    }", "", "    public function rows(): array", "    {", "        $rows = [];", "        $rows[] = ['Number', 'Customer', 'Date', 'Total'];",
    "        foreach ($this->invoices as $i) {", "            $rows[] = [$i->number, $i->customer->name, $i->issued_on->toDateString(), $i->total];",
    "        }", "        return $rows;", "    }", "}", ""].join("\n"),
};
const opened = ({ path }: Row): OpenedFile => ({ path: String(path), text: FILES[String(path)] ?? "", binary: false, tooLarge: false, readOnly: true,
  readOnlyWhy: "Browser mode's demo", crlf: false, bom: false, version: "demo" });
/** When the answer to your last message started: the Chief "thinks" until Stop (it never writes one), or null. */
let answering: number | null = null;

const thread = (): ChatThread => ({ id: THREAD, agentId: CHIEF, title: "Kade portal demo", createdAt: state.messages[0]!.createdAt,
  updatedAt: state.messages.at(-1)!.createdAt, costUsdMicros: 0, inputTokens: 0, outputTokens: 0 });

/** chat_messages_page: all of them, or those before or after a message. */
function page(args: Row) {
  const all = state.messages;
  const at = (id: unknown) => all.findIndex((m) => m.id === id);
  const messages = args.after ? all.slice(at(args.after) + 1) : args.before ? all.slice(0, Math.max(0, at(args.before))) : all;
  return structuredClone({ messages, hasEarlier: false, hasLater: false, linkedCards: args.before ? [] : ["KADE-3", "KADE-4"], held: [] });
}

/** Every message that asks something, in this chat or a Coordinator's. */
const asks = () => [...state.messages, ...state.elsewhere].filter((m) => m.item);

function item(id: unknown) {
  const m = asks().find((x) => x.id === id);
  if (!m) throw new Error("No such question");
  const answer = state.messages.find((x) => x.role === "user" && (x.meta as Row | null | undefined)?.answers === id)?.bodyMd ?? null;
  return structuredClone({ ...m.item!, id: m.id, threadId: m.threadId, bodyMd: m.bodyMd ?? "", createdAt: m.createdAt, answer,
    closed: m.item!.closed ?? null, recommended: m.item!.recommended ?? null });
}

/** waiting: the asks that wait, the oldest first, as Waiting for you lists them. */
function waiting(): Waiting[] {
  const asked: Waiting[] = asks().filter((m) => m.item!.waiting).map((m) => ({
    id: m.id, kind: m.item!.kind, title: m.threadId === THREAD ? "The Chief asks" : "KADE's Coordinator asks", text: m.bodyMd ?? "",
    answers: m.item!.answers, recommended: m.item!.recommended ?? null, since: m.createdAt, links: [],
    ...(m.item!.questions ? { questions: m.item!.questions } : {}),
  }));
  return structuredClone([...asked, ...state.cards].sort((a, b) => a.since - b.since));
}

/** Done with a card that waits (Clear hold, Merge, Send back, Done, continue): it waits no longer. */
function done({ cardId }: Row) {
  state.cards = state.cards.filter((w) => !w.id.endsWith(`:${String(cardId)}`));
  changed("tasks");
  return null;
}

/** A write the screens read again: the chat's messages (an ask answered or dismissed) or the calls waiting for your OK. */
const changed = (table: string) => { void emit("rows-changed", { table }); void emit("chat-changed", {}); };

/** send_chat: your message, which answers a question when it names one (`answersItem`), and an answer to it starts.
 *  Answers with the chat's id, as the backend does. */
function send({ text, answersItem }: Row): string {
  const asked = asks().find((m) => m.id === answersItem);
  if (asked) Object.assign(asked.item!, { waiting: false, answeredAt: Date.now() });
  const m: ChatMessage = { id: `demo-you-${Date.now()}`, threadId: THREAD, role: "user", bodyMd: String(text ?? ""), createdAt: Date.now(),
    ...(asked ? { meta: { answers: asked.id } } : {}) };
  state.messages.push(m);
  answering ??= Date.now();
  void emit("chat-events", { threadId: THREAD, events: [{ kind: "message", threadId: THREAD, message: m }] });
  changed("chat_messages");
  return THREAD;
}

/** chat_live: the answer while it runs. */
const live = (): ChatStatus[] => (answering === null ? [] : [{ threadId: THREAD, runId: "demo-run", draft: "", seq: 0, startedAt: answering,
  step: "thinking", stepSince: answering }]);

/** stop_chat: the answer ends with the note the backend leaves after Stop (src-tauri/src/chat.rs). */
function stop() {
  if (answering === null) return null;
  answering = null;
  state.messages.push({ id: `demo-stop-${Date.now()}`, threadId: THREAD, role: "system", bodyMd: "Stopped.", createdAt: Date.now() });
  changed("chat_messages");
  return null;
}

function dismiss({ id }: Row) {
  const m = asks().find((x) => x.id === id);
  if (m) Object.assign(m.item!, { waiting: false, dismissedAt: Date.now() });
  changed("chat_messages");
  return null;
}

/** A pending call approved or discarded: it leaves the list. */
function decide({ id }: Row) {
  state.pending = state.pending.filter((p) => p.id !== id);
  changed("pending_actions");
  return null;
}

const ANSWERS: Record<string, (args: Row) => unknown> = {
  main_chat: thread,
  list_chat_threads: () => [thread()],
  chat_messages: () => structuredClone(state.messages),
  chat_messages_page: page,
  chat_item: ({ id }) => item(id),
  waiting_items: () => asks().filter((m) => m.item!.waiting).map((m) => item(m.id)),
  waiting,
  waiting_done: done,
  // the demo's cards to review have no pull request
  pull_requests_for: () => [],
  pending_actions: () => structuredClone(state.pending),
  send_chat: send,
  chat_live: live,
  // HT-187: the demo's answers run nothing in the background
  chat_jobs: () => [],
  stop_chat_job: () => null,
  editor_folders: () => [structuredClone(KADE_FOLDER)],
  editor_versions: ({ folder, paths }) => (paths as string[]).map((p) => (folder === KADE_FOLDER.id && p in FILES ? "demo" : "")),
  editor_read: opened,
  editor_git: (): FolderGit => ({ branch: "main", files: {}, uncommitted: 0 }),
  stop_chat: stop,
  dismiss_item: dismiss,
  approve_pending_action: decide,
  discard_pending_action: decide,
};

export const isChatCommand = (cmd: string): boolean => cmd in ANSWERS;

export async function chatAnswer(cmd: string, args: Row): Promise<unknown> {
  return ANSWERS[cmd]!(args);
}

