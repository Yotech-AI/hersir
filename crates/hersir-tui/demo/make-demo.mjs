// Makes hersir-tui's demo data (`hersir-tui --demo`) from the window's browser preview, src/browser/fixtures.json, plus what
// the terminal's board needs to show that the preview has none of: a second team, agents at work (live_runs), a hold, a
// card in Deploy on you, a card that builds on another, a long title and a card with every kind of Markdown.
//
//   node crates/hersir-tui/demo/make-demo.mjs
//
// It writes one file per command into this folder, in the fixtures' format: a command's answer, or {"$by": <argument>,
// "$answers": {<that argument's value>: <answer>}}. writtenAt.json holds when the times were written: --demo moves every
// time (a field named `at` or ending in `At`) by now − writtenAt, as the browser preview does, so "2 h ago" stays so.
import { readFileSync, writeFileSync } from "node:fs";
import { deflateSync } from "node:zlib";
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

// ---- Changes, screenshots and files (GA-411) ----
// GFW-2 (Review, pull request #41) has the preview's changes from its branch, its six screenshot sets and its diffs;
// GFW-1 (an agent works on it) has its worktree's changes: added, changed, renamed, binary and not committed yet, a
// long line and a long path; GFW-8 (merged) the range saved at its merge. Every run has its own changes.
const changes = structuredClone(c.card_changes.$answers);
const diffs = structuredClone(c.card_file_diff.$answers);
const shots = structuredClone(c.list_screenshots.$answers);

/** git diff -U0's hunks between two texts, from their longest common lines. */
function hunks(a, b) {
  const A = a ? a.replace(/\n$/, "").split("\n") : [], B = b ? b.replace(/\n$/, "").split("\n") : [];
  const L = Array.from({ length: A.length + 1 }, () => new Array(B.length + 1).fill(0));
  for (let i = A.length - 1; i >= 0; i--) for (let j = B.length - 1; j >= 0; j--) L[i][j] = A[i] === B[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
  const out = [];
  let i = 0, j = 0, h = null;
  const close = () => { if (h) { out.push(h); h = null; } };
  while (i < A.length || j < B.length) {
    if (i < A.length && j < B.length && A[i] === B[j]) { close(); i++; j++; continue; }
    if (!h) h = { oldStart: i, oldLines: 0, newStart: j, newLines: 0 };
    if (j < B.length && (i >= A.length || L[i][j + 1] >= L[i + 1][j])) { h.newLines++; j++; } else { h.oldLines++; i++; }
  }
  close();
  // a side with lines starts at its first line; a side without at the line before
  for (const x of out) { if (x.oldLines) x.oldStart++; if (x.newLines) x.newStart++; }
  const count = (x, k) => x.reduce((n, y) => n + y[k], 0);
  return { hunks: out, additions: count(out, "newLines"), deletions: count(out, "oldLines") };
}
function textDiff(path, oldText, newText) {
  const { hunks: hs } = hunks(oldText, newText);
  return { path, oldText, newText, hunks: hs, patch: null, binary: false, tooLarge: false, oldSize: oldText ? Buffer.byteLength(oldText) : 0,
    newSize: newText ? Buffer.byteLength(newText) : 0, crlf: false };
}
function fileOf(path, oldText, newText, patch = {}) {
  const h = hunks(oldText, newText);
  diffs[path] = textDiff(path, oldText, newText);
  return { path, oldPath: null, status: oldText == null ? "added" : newText == null ? "deleted" : "modified", additions: h.additions, deletions: h.deletions,
    binary: false, uncommitted: false, ...patch };
}
const controllerOld = [
  "<?php", "", "namespace App\\Http\\Controllers;", "", "use App\\Models\\Order;", "use Illuminate\\Http\\Request;", "use Mollie\\Laravel\\Facades\\Mollie;", "",
  "class MollieWebhookController extends Controller", "{", "    public function __invoke(Request $request)", "    {",
  "        $payment = Mollie::api()->payments->get($request->input('id'));", "        $order = Order::where('payment_id', $payment->id)->firstOrFail();", "",
  "        if ($payment->isPaid()) {", "            $order->markPaid();", "        }", "", "        return response()->noContent();", "    }", "}", "",
].join("\n");
const controllerNew = [
  "<?php", "", "namespace App\\Http\\Controllers;", "", "use App\\Jobs\\HandlePaymentEvent;", "use App\\Models\\PaymentEvent;", "use Illuminate\\Http\\Request;", "",
  "class MollieWebhookController extends Controller", "{", "    public function __invoke(Request $request)", "    {",
  "        // keep the call first: when handling it fails (a deploy, a database that restarts), RetryPaymentEvents tries it again after 1, 5 and 30 minutes",
  "        $event = PaymentEvent::create(['payment_id' => $request->input('id'), 'received_at' => now()]);", "",
  "        HandlePaymentEvent::dispatch($event);", "", "        return response()->noContent();", "    }", "}", "",
].join("\n");
const jobNew = [
  "<?php", "", "namespace App\\Jobs;", "", "use App\\Models\\PaymentEvent;", "", "class RetryPaymentEvents", "{",
  "    /** Minutes after the first failure. */", "    public const AFTER = [1, 5, 30];", "", "    public function handle(): void", "    {",
  "        PaymentEvent::failed()->get()->each(function (PaymentEvent $event) {", "            if ($event->attempts > count(self::AFTER)) {",
  "                $event->order->needsAttention('Mollie's webhook failed three times');", "                return;", "            }",
  "            HandlePaymentEvent::dispatch($event);", "        });", "    }", "}", "",
].join("\n");
const docs = "# Payments\n\nMollie calls the webhook when a payment changes.\n";
const gfw1Files = [
  fileOf("app/Http/Controllers/MollieWebhookController.php", controllerOld, controllerNew),
  fileOf("app/Jobs/RetryPaymentEvents.php", null, jobNew),
  { path: "docs/payments/webhooks.md", oldPath: "docs/payments.md", status: "renamed", additions: 0, deletions: 0, binary: false, uncommitted: false },
  { path: "public/img/needs-attention.png", oldPath: null, status: "added", additions: null, deletions: null, binary: true, uncommitted: true },
  fileOf("resources/views/components/orders/needs-attention/list-of-orders-that-need-attention.blade.php", null,
    "<ul class=\"needs-attention\">\n  @foreach ($orders as $order)\n    <li>{{ $order->number }}: {{ $order->attention_reason }}</li>\n  @endforeach\n</ul>\n", { uncommitted: true }),
];
diffs["docs/payments/webhooks.md"] = { ...textDiff("docs/payments/webhooks.md", docs, docs), hunks: [] };
diffs["public/img/needs-attention.png"] = { path: "public/img/needs-attention.png", oldText: null, newText: null, hunks: [], patch: null, binary: true, tooLarge: false, oldSize: 0, newSize: 14_822, crlf: false };
const sum = (files, k) => files.reduce((n, f) => n + (f[k] ?? 0), 0);
const cardChanges = (source, files, patch = {}) => ({ source, from: "3f1c0de9a1b2c3d4e5f60718293a4b5c6d7e8f90", to: null, baseLabel: "origin/main",
  additions: sum(files, "additions"), deletions: sum(files, "deletions"), files, note: null, ...patch });
changes[gfw1.id] = cardChanges("worktree", gfw1Files);
const gfw8Refund = fileOf("app/Actions/RefundOrder.php", null, "<?php\n\nnamespace App\\Actions;\n\nclass RefundOrder\n{\n    public function __invoke(Order $order): void\n    {\n        $order->refund();\n    }\n}\n");
changes[gfw8.id] = cardChanges("merge", [gfw8Refund], { to: "9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d", note: "From the range saved at its merge." });
const none = { source: "none", from: null, to: null, baseLabel: "origin/main", additions: 0, deletions: 0, files: [], note: "No changes yet: the first run makes this card's branch." };

// one run's changes: the newest run that ended with commits has the card's, the older ones its first file
const runChanges = {};
for (const [taskId, list] of Object.entries(runs)) {
  const card = changes[taskId];
  list.forEach((r, i) => {
    const files = card && card.files.length ? (i === 0 || i === 1 ? card.files.filter((f) => !f.uncommitted) : card.files.slice(0, 1)) : [];
    runChanges[r.id] = { ...cardChanges("run", files, { from: r.baseSha ?? null, to: r.headSha ?? null }),
      note: files.length ? null : "This run made no commits." };
  });
}

// the client's and the project's files, and what opening each gives
c.list_files.$answers[gfw.id] = [
  { id: "demo-file-3", name: "api-notes.md", mime: "text/markdown", sizeBytes: 2_310, sha256: "3".repeat(64), createdAt: now - 9 * DAY },
];
c.list_files.$answers[gfw.clientId] = [
  { id: "demo-file-4", name: "brand-guide.pdf", mime: "application/pdf", sizeBytes: 2_480_112, sha256: "4".repeat(64), createdAt: now - 30 * DAY },
  { id: "demo-file-5", name: "colours.txt", mime: "text/plain", sizeBytes: 96, sha256: "5".repeat(64), createdAt: now - 30 * DAY },
];
const opened = {
  "demo-file-1": { name: "mollie-webhook-sample.json", mime: "application/json", text: "{\n  \"id\": \"tr_WDqYK6vllg\",\n  \"status\": \"paid\"\n}\n" },
  "demo-file-2": { name: "order-history.png", mime: "image/png", picture: true },
  "demo-file-3": { name: "api-notes.md", mime: "text/markdown", text: "# API notes\n\nMollie retries a failed webhook call itself; ours only cover our own downtime.\n" },
  "demo-file-4": { name: "brand-guide.pdf", mime: "application/pdf", text: "%PDF-1.4\n" },
  "demo-file-5": { name: "colours.txt", mime: "text/plain", text: "Green: #2f8f4e\nCream: #f6f1e7\nInk: #1d2420\n" },
};
for (const [t, list] of Object.entries(c.list_files.$answers)) for (const f of list) opened[f.id] ??= { name: f.name, mime: f.mime ?? null, text: "" };

// Every card has an answer for each of its commands
for (const t of tasks) {
  comments[t.id] ??= [];
  runs[t.id] ??= [];
  c.list_files.$answers[t.id] ??= [];
  buildsOn[t.id] ??= { buildsOn: [], neededBy: [] };
  changes[t.id] ??= none;
  shots[t.id] ??= [];
}
c.list_files.$answers[kade.clientId] ??= [];
c.list_files.$answers[kade.id] ??= [];
c.list_files.$answers[kda.id] ??= [];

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
  card_changes: { $by: "taskId", $answers: changes },
  run_changes: { $by: "runId", $answers: runChanges },
  card_file_diff: { $by: "path", $answers: diffs },
  list_screenshots: { $by: "taskId", $answers: shots },
  // not the window's answers: what --demo writes to a file to give its path (`demo.rs`), by file id
  open_file: { $by: "id", $answers: opened },
};
for (const [cmd, answer] of Object.entries(out)) writeFileSync(join(here, `${cmd}.json`), JSON.stringify(answer, null, 1) + "\n");
writeFileSync(join(here, "writtenAt.json"), JSON.stringify(now) + "\n");
writeFileSync(join(here, "shot.png"), boardPicture());

/** Every demo screenshot's picture (and the PNG file on GFW-1): a board in Hersir's dark colours, as a PNG. */
function boardPicture() {
  const W = 480, H = 300;
  const hex = (h) => [h >> 16, (h >> 8) & 255, h & 255];
  const rects = [[0, 0, W, H, 0x181a1c], [0, 0, W, 28, 0x22242a], [12, 9, 90, 10, 0xa5a8b1]];
  for (let col = 0; col < 4; col++) {
    const x = 12 + col * 117;
    rects.push([x, 40, 70, 8, 0xededf0], [x, 54, 105, 1, 0x3f434a]);
    for (let n = 0; n < 4 - (col % 3); n++) {
      const y = 64 + n * 52;
      rects.push([x, y, 105, 44, n === 0 && col === 1 ? 0x2e3138 : 0x1f2125], [x + 8, y + 10, 60, 6, 0xededf0], [x + 8, y + 24, 40, 5, 0x8a8e98]);
      if (col === 2 && n < 2) rects.push([x + 90, y + 8, 6, 6, 0x2fd3c6]);
      if (col === 1 && n === 1) rects.push([x + 90, y + 8, 6, 6, 0xf2a53a]);
    }
  }
  const raw = Buffer.alloc((W * 3 + 1) * H);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      let c = 0;
      for (const [rx, ry, rw, rh, rc] of rects) if (x >= rx && x < rx + rw && y >= ry && y < ry + rh) c = rc;
      raw.set(hex(c), y * (W * 3 + 1) + 1 + x * 3);
    }
  }
  const crcTable = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc = (buf) => { let c = 0xffffffff; for (const b of buf) c = crcTable[(c ^ b) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
  const chunk = (type, data) => {
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type), data]);
    const sum = Buffer.alloc(4); sum.writeUInt32BE(crc(td));
    return Buffer.concat([len, td, sum]);
  };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(W, 0); ihdr.writeUInt32BE(H, 4); ihdr.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}
console.log(`Wrote ${Object.keys(out).length} answers to ${here}`);
