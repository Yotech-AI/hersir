// Makes hersir-tui's demo data (`hersir-tui --demo`) from the window's browser preview, src/browser/fixtures.json, plus what
// the terminal's board needs to show that the preview has none of: a second team, agents at work (live_runs), a hold, a
// card in Deploy on you, a card that builds on another, a long title and a card with every kind of Markdown; and for the
// Inbox (GA-410): the Chief's chats (a question that waits for you, the thread "Chief in the terminal" with two calls that
// wait for your Approve, chats that don't wait), their messages, a card whose agent asks you to run a command and a card
// that waits for your OK after a tool from outside Hersir.
//
//   node crates/hersir-tui/demo/make-demo.mjs
//
// It writes one file per command into this folder, in the fixtures' format: a command's answer, or {"$by": <argument>,
// "$answers": {<that argument's value>: <answer>}}. writtenAt.json holds when the times were written: --demo moves every
// time (a field named `at` or ending in `At`) by now − writtenAt, as the browser preview does, so "2 h ago" stays so.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const fixtures = JSON.parse(readFileSync(join(here, "../../../src/browser/fixtures.json"), "utf8"));
const c = structuredClone(fixtures.commands);
const now = fixtures.writtenAt;
const MIN = 60_000, HOUR = 60 * MIN, DAY = 24 * HOUR;

const you = c.app_info.you_id;
const team1 = c.list_teams[0];
const board1 = c.get_team.$answers[team1.id];
const state = (name) => board1.states.find((s) => s.name === name);
const member = (name) => board1.members.find((m) => m.name === name);
const project = (key) => c.list_projects.find((p) => p.key === key);
const tasks = c.list_tasks;
const byIdent = (ident) => tasks.find((t) => t.identifier === ident);
const pages = c.get_task.$answers;

/** A new card like `like`, with `patch` over it. */
function card(like, patch) {
  const t = { ...structuredClone(like), labels: [], hold: null, holdAt: null, holdReason: null, holdKind: null, prUrl: null, prState: null,
    branch: null, runForMe: [], waitsFor: [], withLead: false, byHand: false, acceptanceMd: null, ...patch };
  if (patch.stateName) Object.assign(t, { stateId: patch.stateId ?? state(patch.stateName).id, stateCategory: patch.stateCategory ?? state(patch.stateName).category });
  return t;
}
function assign(t, name) {
  const m = board1.members.find((x) => x.name === name) ?? c.list_users.find((x) => x.name === name);
  Object.assign(t, { assigneeId: m.actorId ?? m.id, assigneeName: m.name, assigneeKind: m.kind ?? "person" });
  return t;
}
function add(t) {
  tasks.push(t);
  pages[t.id] = structuredClone(t);
  return t;
}
const gfw = project("GFW"), kade = project("KADE");
const label = (name) => board1.labels.find((l) => l.name === name);
const like = byIdent("GFW-3");

// A run like an existing one: `running` without an end and outcome.
const anyRun = Object.values(c.list_runs.$answers).flat()[0];
function run(t, agent, patch) {
  const a = member(agent);
  return { ...structuredClone(anyRun), id: `demo-run-${t.identifier.toLowerCase()}-${patch.n ?? 1}`, agentId: a.actorId, agentName: a.name,
    roleKey: a.roleKey, taskId: t.id, branch: `gizai/${t.identifier.toLowerCase()}`, worktreePath: null, sessionId: null, error: null,
    summaryMd: null, refused: [], runForMe: [], memory: [], lead: null, nudged: false, pid: null, headSha: null, trigger: "routed", ...patch, n: undefined };
}

// ---- My team: more cards, so the columns fill and Deploy has one ----
const gfw1 = byIdent("GFW-1");
const rich = {
  descriptionMd: [
    "## Context",
    "",
    "Mollie calls our **webhook** when a payment changes. When the shop is down for a deploy, the call fails and the order stays *open*, even though the customer paid.",
    "",
    "### What to build",
    "",
    "1. Keep each webhook call in `payment_events` before handling it.",
    "2. Retry a failed one after 1, 5 and 30 minutes.",
    "3. After the third failure, put the order on the **Needs attention** list.",
    "",
    "- The retry runs in the queue worker, not in the request.",
    "- Mollie's own retries stay on; ours only cover our downtime.",
    "",
    "```php",
    "Schedule::job(new RetryPaymentEvents)->everyMinute();",
    "```",
    "",
    "> Mollie's docs: a webhook must answer within 15 seconds.",
    "",
    "See [Mollie's webhook guide](https://docs.mollie.com/reference/webhooks).",
  ].join("\n"),
  acceptanceMd: [
    "- [x] A failed webhook call is kept with its payload",
    "- [x] It is retried after 1, 5 and 30 minutes",
    "- [ ] After three failures the order shows on Needs attention",
    "- [ ] The retries show in the order's history",
  ].join("\n"),
};
Object.assign(gfw1, rich);
Object.assign(pages[gfw1.id], rich);

const gfw5 = byIdent("GFW-5");
const hold = { hold: "needs_decision", holdAt: now - 40 * MIN, holdReason: "Should a wishlist without an account live in the browser, or ask the customer to sign in first?" };
Object.assign(gfw5, hold);
Object.assign(pages[gfw5.id], hold);

const gfw6 = add(assign(card(like, { id: "demo-task-gfw-6", identifier: "GFW-6", title: "Checkout: show the delivery date before payment", stateName: "To do",
  priority: 2, sortKey: "a3", labels: [label("frontend")], createdAt: now - 3 * DAY, updatedAt: now - 3 * DAY,
  descriptionMd: "Show the expected delivery date on the checkout's last step, from the warehouse's stock and the carrier's days." }), "Frontend Agent"));
const gfw7 = add(card(like, { id: "demo-task-gfw-7", identifier: "GFW-7", title: "Stock sync with the warehouse every 15 minutes, and a warning when it fails twice in a row",
  stateName: "To do", priority: 3, sortKey: "a4", labels: [label("backend")], waitsFor: ["GFW-1"], createdAt: now - 2 * DAY, updatedAt: now - 2 * DAY,
  descriptionMd: "The shop's stock comes from the warehouse's CSV export. Read it every 15 minutes; warn in the admin when two reads in a row fail." }));
const kade5 = add(card(like, { id: "demo-task-kade-5", identifier: "KADE-5", title: "Driver app: sign-off photo on delivery", stateName: "Backlog",
  projectId: kade.id, projectName: kade.name, projectColor: kade.color, priority: 0, sortKey: "a1", createdAt: now - 6 * DAY, updatedAt: now - 6 * DAY,
  descriptionMd: "The driver takes a photo of the parcel at the door; the client sees it on the tracking page." }));
const kade6 = add(assign(card(like, { id: "demo-task-kade-6", identifier: "KADE-6", title: "Invoice PDF: client logo and IBAN in the footer", stateName: "In progress",
  projectId: kade.id, projectName: kade.name, projectColor: kade.color, priority: 3, sortKey: "a2", labels: [label("frontend")],
  branch: "gizai/kade-6-invoice-pdf-client-logo-and-iban", createdAt: now - 1 * DAY, updatedAt: now - 20 * MIN,
  descriptionMd: "Put the client's logo at the top of the invoice PDF and their IBAN in the footer." }), "Frontend Agent"));
const gfw8 = add(assign(card(like, { id: "demo-task-gfw-8", identifier: "GFW-8", title: "Mollie refunds from the order page", stateName: "Deploy",
  priority: 2, sortKey: "a0", labels: [label("backend")], prUrl: "https://github.com/groene-fiets/webshop/pull/39", prState: "merged",
  branch: "gizai/gfw-8-mollie-refunds-from-the-order-page", createdAt: now - 8 * DAY, updatedAt: now - 5 * HOUR,
  descriptionMd: "A refund button on the order page that refunds through Mollie and notes it in the order's history." }), "Jeffrey"));
const gfw9 = add(card(like, { id: "demo-task-gfw-9", identifier: "GFW-9", title: "Size guide per frame type", stateName: "Backlog",
  priority: 4, sortKey: "a2", createdAt: now - 9 * DAY, updatedAt: now - 9 * DAY, descriptionMd: "A size guide on each bike's page, by frame type." }));
const kade8 = add(card(like, { id: "demo-task-kade-8", identifier: "KADE-8", title: "Urgent: tracking page shows another client's parcels", stateName: "To do",
  projectId: kade.id, projectName: kade.name, projectColor: kade.color, priority: 1, sortKey: "a5", labels: [label("bug")],
  createdAt: now - 2 * HOUR, updatedAt: now - 2 * HOUR, descriptionMd: "A tracking link with a changed number shows another client's parcels." }));

// Who works now, and their runs
const kade2 = byIdent("KADE-2");
c.live_runs = [
  { runId: "demo-run-gfw-1-2", taskId: gfw1.id, agentId: member("Backend Agent").actorId },
  { runId: "demo-run-kade-6-1", taskId: kade6.id, agentId: member("Frontend Agent").actorId },
  { runId: "demo-run-kade-2-2", taskId: kade2.id, agentId: member("QA Agent").actorId },
];
const runs = c.list_runs.$answers;
runs[gfw1.id] = [
  run(gfw1, "Backend Agent", { n: 1, status: "failed", outcome: "error", error: "The run hit its limit of 600 tool calls", createdAt: now - 3 * HOUR,
    startedAt: now - 3 * HOUR, endedAt: now - 3 * HOUR + 47 * MIN, inputTokens: 2_400_000, outputTokens: 31_000, costUsdMicros: 3_100_000 }),
  run(gfw1, "Backend Agent", { n: 2, status: "running", outcome: null, trigger: "nudge", createdAt: now - 14 * MIN, startedAt: now - 14 * MIN, endedAt: null,
    inputTokens: 410_000, outputTokens: 5_200, costUsdMicros: 620_000 }),
];
runs[kade6.id] = [run(kade6, "Frontend Agent", { status: "running", outcome: null, createdAt: now - 2 * MIN, startedAt: now - 2 * MIN, endedAt: null,
  inputTokens: 52_000, outputTokens: 900, costUsdMicros: 90_000 })];
runs[kade2.id] = [...(runs[kade2.id] ?? []), run(kade2, "QA Agent", { n: 2, status: "running", outcome: null, createdAt: now - 6 * MIN, startedAt: now - 6 * MIN,
  endedAt: null, inputTokens: 180_000, outputTokens: 2_100, costUsdMicros: 260_000 })];
runs[gfw8.id] = [run(gfw8, "Backend Agent", { status: "succeeded", outcome: "ready_for_testing", createdAt: now - 2 * DAY, startedAt: now - 2 * DAY,
  endedAt: now - 2 * DAY + 38 * MIN, inputTokens: 1_900_000, outputTokens: 22_000, costUsdMicros: 2_400_000 }),
  run(gfw8, "QA Agent", { n: 2, status: "succeeded", outcome: "qa_pass", createdAt: now - 1 * DAY, startedAt: now - 1 * DAY, endedAt: now - 1 * DAY + 21 * MIN,
    inputTokens: 1_100_000, outputTokens: 9_800, costUsdMicros: 1_300_000 })];

const comments = c.list_comments.$answers;
const comment = (t, who, minsAgo, bodyMd, i = 1) => {
  const m = member(who) ?? { actorId: you, name: who, kind: "person" };
  return { id: `demo-comment-${t.identifier.toLowerCase()}-${i}`, authorId: m.actorId, authorName: m.name, authorKind: m.kind, bodyMd, runId: null, createdAt: now - minsAgo * MIN };
};
comments[gfw1.id] = [
  comment(gfw1, "Backend Agent", 140, "Stopped at the run's limit. Done: `payment_events` and the retry job. Left: the **Needs attention** list.", 1),
  comment(gfw1, "Jeffrey", 30, "Go on with the list. Keep the retries at 1, 5 and 30 minutes.", 2),
];
comments[gfw5.id] = [comment(gfw5, "Frontend Agent", 40, "Should a wishlist without an account live in the browser, or ask the customer to sign in first?\n\n- In the browser: no sign-in, but it is gone on another device.\n- Sign in first: it follows the customer.")];
comments[gfw8.id] = [comment(gfw8, "QA Agent", 24 * 60 - 21, "QA passed: a refund shows in Mollie and in the order's history. Merged pull request #39.")];

// Files
c.list_files.$answers[gfw1.id] = [
  { id: "demo-file-1", name: "mollie-webhook-sample.json", mime: "application/json", sizeBytes: 1_284, sha256: "0".repeat(64), createdAt: now - 3 * DAY },
  { id: "demo-file-2", name: "order-history.png", mime: "image/png", sizeBytes: 182_330, sha256: "1".repeat(64), createdAt: now - 2 * DAY },
];

// Builds on
const linked = (t) => ({ id: t.id, identifier: t.identifier, title: t.title, projectId: t.projectId, column: t.stateName, category: t.stateCategory,
  merged: t.stateCategory === "deploy" || t.stateCategory === "done", hold: t.hold, archived: false });
const buildsOn = { [gfw7.id]: { buildsOn: [linked(gfw1)], neededBy: [] }, [gfw1.id]: { buildsOn: [linked(byIdent("GFW-4"))], neededBy: [linked(gfw7)] } };

// ---- A second team, for the team switcher ----
const team2 = { id: "demo-team-mobile", name: "Mobile" };
const st2 = [["Backlog", "backlog"], ["To do", "ready"], ["In progress", "in_progress"], ["Testing", "testing"], ["Review", "review"], ["Done", "done"]]
  .map(([name, category], i) => ({ id: `demo-state-mobile-${i}`, name, category, wipLimit: null, color: null, sortKey: `a${i}`, auto: category === "ready" || category === "in_progress",
    nextStateId: null, agentIds: [] }));
const mobileAgent = { ...structuredClone(member("Frontend Agent")), actorId: "demo-agent-mobile", name: "Mobile Agent", handle: "mobile-agent", roleKey: "mobile" };
const board2 = { ...structuredClone(board1), id: team2.id, name: team2.name, states: st2, members: [structuredClone(member("Jeffrey")), mobileAgent, structuredClone(member("QA Agent"))] };
const kda = { ...structuredClone(kade), id: "demo-project-kda", key: "KDA", number: "P-0003", name: "Kade driver app", color: "#e86f9a", teamId: team2.id, teamName: team2.name, openTasks: 3, doneTasks: 1 };
c.list_projects.push(kda);
const m2 = (ident, title, s, patch = {}) => add(card(like, { id: `demo-task-${ident.toLowerCase()}`, identifier: ident, title, stateId: st2[s].id, stateName: st2[s].name,
  stateCategory: st2[s].category, projectId: kda.id, projectName: kda.name, projectColor: kda.color, priority: 3, sortKey: "a0",
  createdAt: now - 4 * DAY, updatedAt: now - 4 * DAY, descriptionMd: `${title}.`, ...patch }));
m2("KDA-1", "Scan a parcel without signal and send it later", 1, { priority: 2 });
m2("KDA-2", "Route list sorted by the next stop", 2, { assigneeId: mobileAgent.actorId, assigneeName: mobileAgent.name, assigneeKind: "agent" });
m2("KDA-3", "Dark mode for night routes", 4, { assigneeId: c.list_users[1].id, assigneeName: c.list_users[1].name, assigneeKind: "person" });
m2("KDA-4", "Sign in with the driver's code", 5, { priority: 0 });

c.list_teams = [team1, team2];
c.get_team.$answers[team2.id] = board2;

// ---- The Inbox (GA-410) ----
// Run this for me: an agent asks you to run a command it may not run
Object.assign(kade5, assign(kade5, "Frontend Agent"), { hold: "blocked", holdAt: now - 50 * MIN, holdReason: "The Frontend Agent needs adb to put the driver app on the test phone.",
  runForMe: ["sudo pacman -S android-tools"], updatedAt: now - 50 * MIN });
pages[kade5.id] = structuredClone(kade5);
// Waits for your OK: the Chief moved it after reading a web page
const okHold = { hold: "needs_decision", holdKind: "waiting_for_ok", holdAt: now - 12 * MIN, updatedAt: now - 12 * MIN,
  holdReason: "Waiting for your OK: the Chief put this card here after using WebFetch, a tool from outside Hersir. Check it, then take it off hold." };
Object.assign(gfw6, okHold);
Object.assign(pages[gfw6.id], okHold);

const chief = member("Chief") ?? board1.members.find((m) => m.isLead) ?? board1.members.find((m) => m.kind === "agent");
const thread = (id, title, patch) => ({ id, agentId: chief.actorId, title, sessionId: null, createdAt: now - DAY, updatedAt: now - DAY,
  costUsdMicros: 0, inputTokens: 0, outputTokens: 0, createdBy: null, kind: null, taskIds: [], tasks: [], answeredAt: null, dismissedAt: null,
  waiting: false, cli: null, sessionCli: null, pendingActions: 0, outsideTool: null, lastRole: null, lastText: null, ...patch });
const msg = (threadId, n, role, minsAgo, bodyMd) => ({ id: `demo-msg-${threadId}-${n}`, threadId, role, authorId: role === "user" ? you : chief.actorId,
  authorName: role === "user" ? "Jeffrey" : role === "agent" ? chief.name : null, bodyMd, runId: null, toolName: null, tool: null, createdAt: now - minsAgo * MIN,
  meta: null, files: [] });
const threads = [
  thread("demo-chat-question", "GFW-5: a wishlist in the browser, or after signing in?", { kind: "question", waiting: true, createdBy: chief.actorId,
    taskIds: [gfw5.id], tasks: ["GFW-5"], createdAt: now - 30 * MIN, updatedAt: now - 25 * MIN }),
  thread("demo-chat-terminal", "Chief in the terminal, 7 Dec 14:02", { pendingActions: 2, outsideTool: "WebFetch", createdAt: now - 40 * MIN, updatedAt: now - 12 * MIN }),
  thread("demo-chat-mine", "Plan the release notes", { createdAt: now - 3 * HOUR, updatedAt: now - 3 * HOUR }),
  thread("demo-chat-answered", "Move KADE-1 to Review?", { kind: "approval", waiting: false, createdBy: chief.actorId, answeredAt: now - 5 * HOUR,
    taskIds: [byIdent("KADE-1").id], tasks: ["KADE-1"], createdAt: now - 6 * HOUR, updatedAt: now - 5 * HOUR }),
];
const messages = {
  "demo-chat-question": [
    msg("demo-chat-question", 1, "agent", 25, [
      "GFW-5 waits for a decision, and I'd rather ask you than guess.",
      "",
      "Should a wishlist without an account live in the **browser**, or should the shop ask the customer to **sign in** first?",
      "",
      "- In the browser: it works at once, but it is gone on another device.",
      "- Sign in first: one list everywhere, one step more.",
    ].join("\n")),
  ],
  "demo-chat-terminal": [
    msg("demo-chat-terminal", 1, "user", 40, "Read the warehouse's CSV spec at https://warehouse.example/spec and get GFW-7 going."),
    msg("demo-chat-terminal", 2, "agent", 12, "I read the spec: the export has a `stock_on_hand` column per SKU, every 15 minutes. GFW-7 can start, and I noted the format in Memory. Both wait for your OK, as this chat read a web page."),
  ],
  "demo-chat-mine": [
    msg("demo-chat-mine", 1, "user", 185, "What went to Deploy this week?"),
    msg("demo-chat-mine", 2, "agent", 180, "GFW-8, Mollie refunds from the order page. It waits for you in Deploy."),
  ],
  "demo-chat-answered": [
    msg("demo-chat-answered", 1, "agent", 360, "KADE-1's tests pass. Shall I move it to Review?"),
    msg("demo-chat-answered", 2, "user", 300, "Yes, go ahead."),
  ],
};
const call = (id, threadId, tool, minsAgo, preview) => ({ id, threadId, runId: null, actorId: chief.actorId, tool, args: {}, outsideTool: "WebFetch",
  status: "pending", createdAt: now - minsAgo * MIN, decidedAt: null, resultMd: null, preview });
const gfw7Title = "Stock sync with the warehouse every 15 minutes, and a warning when it fails twice in a row";
const pending = {
  "demo-chat-question": [],
  "demo-chat-mine": [],
  "demo-chat-answered": [],
  "demo-chat-terminal": [
    call("demo-call-move", "demo-chat-terminal", "move_task", 12, { line: "Move GFW-7 to In progress", fields: [
      { label: "Card", value: `GFW-7 ${gfw7Title.slice(0, 57)}…`, from: null }, { label: "Column", value: "In progress", from: "To do" }],
      text: null, diff: null, warning: null }),
    call("demo-call-note", "demo-chat-terminal", "memory_write", 12, { line: "Save a new version of the note Lessons/Warehouse CSV",
      fields: [{ label: "Note", value: "Lessons/Warehouse CSV", from: null }], text: null, warning: null, diff: [
        { kind: "same", text: "# Warehouse CSV" }, { kind: "same", text: "" },
        { kind: "same", text: "The warehouse exports its stock as CSV, one row per SKU." },
        { kind: "del", text: "It comes once a day." },
        { kind: "add", text: "It comes every 15 minutes, in `stock_on_hand`." },
        { kind: "add", text: "Two failed reads in a row warn in the admin." },
      ] }),
  ],
};

// Every card has an answer for each of its commands
for (const t of tasks) {
  comments[t.id] ??= [];
  runs[t.id] ??= [];
  c.list_files.$answers[t.id] ??= [];
  buildsOn[t.id] ??= { buildsOn: [], neededBy: [] };
}

const out = {
  you_id: you,
  list_teams: c.list_teams,
  get_team: c.get_team,
  list_projects: c.list_projects,
  list_tasks: tasks,
  get_task: c.get_task,
  get_builds_on: { $by: "id", $answers: buildsOn },
  list_comments: c.list_comments,
  list_runs: c.list_runs,
  list_files: c.list_files,
  live_runs: c.live_runs,
  list_chat_threads: threads,
  chat_messages: { $by: "threadId", $answers: messages },
  pending_actions: { $by: "threadId", $answers: pending },
  chat_live: [],
};
for (const [cmd, answer] of Object.entries(out)) writeFileSync(join(here, `${cmd}.json`), JSON.stringify(answer, null, 1) + "\n");
writeFileSync(join(here, "writtenAt.json"), JSON.stringify(now) + "\n");
console.log(`Wrote ${Object.keys(out).length} answers to ${here}`);
