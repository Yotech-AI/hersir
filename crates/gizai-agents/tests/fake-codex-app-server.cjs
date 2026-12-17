// HT-102: stands in for Codex (docs/research/every-coding-cli.md, 4.2, 7.3 and 7.7): `codex app-server`, JSON-RPC on stdio, one
// message a line without the "jsonrpc" field (as Codex writes it), the app server's side of `wires::codex`; and `codex login
// status`, `codex --version`. It runs with node on every system: a test saves the CLI as `node` with this file as its first
// argument (`node <path>/fake-codex-app-server.cjs app-server`), or on Linux and macOS as the file itself. The shapes are Codex
// 0.175.0's (tests/fixtures/codex-app-server-0.175.0/).
//
// Its commands:
// - `login status`: prints "Not logged in" and exits 1, unless FAKE_LOGGED_IN=1 ("Logged in using ChatGPT", exit 0).
// - `--version`: "codex-cli <version>" (FAKE_CODEX_VERSION, else 0.175.0).
// - `app-server`: the conversation below. With FAKE_CODEX_OLD=no-app-server it has none: it says "error: unrecognized
//   subcommand 'app-server'" on stderr and exits 2. With FAKE_CODEX_OLD=v1 it speaks only the first protocol: `initialize`
//   answers (version 0.40.0), and every other request "Invalid request: unknown variant `<method>`" (-32600).
//
// The conversation:
// - `initialize`: {userAgent: "<client name>/<version> (Fake; x86_64) fake", codexHome, platformFamily, platformOs}.
//   `initialized` is a notification.
// - `model/list`: two pages (nextCursor "2"): gpt-fake-sol (the default; low, medium, high, xhigh, max, ultra), then
//   gpt-fake-luna (low, medium, high) and a hidden gpt-fake-old. It answers without a login.
// - `account/read`: {account: null, requiresOpenaiAuth: true} when not logged in (FAKE_LOGGED_IN isn't 1), else a ChatGPT account.
// - `account/rateLimits/read`: not logged in, the error -32600 "codex account authentication required to read rate limits", as
//   Codex 0.175.0 answers; logged in, {rateLimits: {limitId: "codex", primary: 12% of 300 minutes, secondary: 40% of 10080}}.
// - `thread/start`: a thread of its own (fake-codex-<n>-<pid>), with the model asked for (else gpt-fake-sol). It starts the MCP
//   servers of `config.mcp_servers` (stdio: command, args, env over its own; the real hersir-mcp shim in Hersir's flows), says
//   `initialize`, lists their tools, and tells `mcpServer/startupStatus/updated` (starting, then ready or failed). An ephemeral
//   thread isn't kept.
// - `thread/resume`: the thread again when it knows it (kept in fake-codex-threads.json), its MCP servers started anew; one it
//   doesn't know, or that is lost: -32600 "no rollout found for thread id <id>".
// - `turn/start`: {turn: {id, status: inProgress}}, `turn/started`, then the answer (below), `thread/tokenUsage/updated` and
//   `turn/completed`. The effort must be one of the model's: another is refused (-32602 "unsupported reasoning effort").
// - `turn/steer` while a turn is under way, with its id as `expectedTurnId`: {turnId}, and the text goes in the answer
//   ("Heard: <text>"); with no turn under way, or another id: -32600.
// - `turn/interrupt`: {}; the turn under way ends `interrupted`, and each question it waits on counts as cancelled.
// - When stdin closes it exits 0, once what it wrote is out.
//
// The answer: reasoning ("What is on the board?"), "Sure, on it." as an agent message written in two deltas, then for each
// "FAKE_ASK <tool>" line a tool call and the app server's question about it, and it waits for the answer: Bash (or any name it
// doesn't know) a `commandExecution` (`npm test`) with `item/commandExecution/requestApproval`; Write a `fileChange` (fake-ask.txt
// in its working folder, written when allowed) with `item/fileChange/requestApproval`; Permissions a
// `item/permissions/requestApproval` for the network. accept, acceptForSession, decline or cancel ("allowed once", "allowed for
// the session", "denied", "cancelled"; a permissions answer by its scope, or "denied" when it grants nothing). Then, with MCP
// servers, a tool of the first: create_task with "create task <title> in <KEY>" in the prompt, else get_overview, as an
// `mcpToolCall` item. Before it, it asks with `mcpServer/elicitation/request` (`_meta.codex_approval_kind` "mcp_tool_call") unless
// that server's config has `default_tools_approval_mode: "approve"`, as Hersir's has; FAKE_MCP_ASKS=1 asks anyway. A decline
// there fails the turn with "Hersir's tool was not allowed". Last an agent message: one line per asked tool, then "Done:
// <identifier>." or "Here is the overview."; with no MCP servers "Done."; a prompt that names HERSIR_RESULT ends it with a
// HERSIR_RESULT line (ready_for_testing).
//
// Each turn's tokens: 1000 input (200 from the cache) and 100 output, in `thread/tokenUsage/updated` with the thread's total so
// far (kept with the thread, so a resumed thread's total grows) and a context window of 200000.
//
// The prompt steers it, with the words the other fakes use:
//   FAKE_ASK <tool>       (a line of its own, one per tool) asks whether that tool may run, as above
//   FAKE_NO_ALWAYS        accepted for the ACP fake's sake: the app server's questions always offer acceptForSession
//   FAKE_NOT_LOGGED_IN    the turn fails as Codex's does without a login: an `error` (codexErrorInfo unauthorized, "Not logged in:
//                         run `codex login`") and `turn/completed` failed with it. FAKE_NOT_LOGGED_IN=1 in its environment: every turn
//   FAKE_CHAT_HANG        after "Thinking about ", waits until turn/interrupt (status interrupted) or SIGINT (exit 130)
//   FAKE_CHAT_FAIL        the turn fails: `turn/completed` failed, error "the fake failed" (codexErrorInfo other)
//   FAKE_CONTEXT <n>      the last call's tokens are <n> (`last.totalTokens`), of FAKE_WINDOW <n> (else 200000)
//   FAKE_LOST_SESSION     the thread is lost after this turn: its next thread/resume fails; FAKE_LOST_SESSION=1 in its
//                         environment: every one
//   FAKE_LIMITS           an `account/rateLimits/updated` during the answer: primary 37% of 300 minutes, secondary 64% of 10080
//                         ("FAKE_LIMITS <p> <s>" for other percentages)
//   FAKE_STEER            after "Sure, on it." it waits (at most 10 s) for a `turn/steer`, and answers what it heard
//   FAKE_LEARNED          (HT-108) the HERSIR_RESULT line has `learned: ["Learned on codex."]` (GA-19)
//
// HT-108: a card's run on Codex runs here too, as Hersir starts it (`codex app-server`; fake-codex.sh starts this file on Linux
// and macOS), so it also says what fake-cli.sh said of a card's run before: "account: <FAKE_ACCOUNT, else none>" and "auto
// memory: <CLAUDE_CODE_DISABLE_AUTO_MEMORY, else unset>" as it starts, and "prompt chars: <n>" for each turn's prompt. With
// FAKE_TEMP=1 in its environment it writes TMPDIR, TMP and TEMP, whether that folder is there and what is in it as it starts
// ("temp: …", "temp exists: yes", "temp entries: …"), leaves a file and a folder in it for Hersir to empty, and writes each
// turn's whole prompt ("prompt>>…<<prompt"). With FAKE_TOOLS=<n> in its environment each turn runs `git status` n times
// (`commandExecution` items, no question) after "Sure, on it.", so a test can stop a run at its tool cap.
//
// It writes its arguments ("argv: …") and each line it reads ("read: …") to stderr, and appends one line per process to
// fake-codex-calls.jsonl in FAKE_CODEX_DIR (else the system's temp folder): {argv, cwd, requests: [{method, params}], prompts,
// answers: [{tool, line}], steers: [text], thread, ephemeral, mcp: [names], config, developerInstructions, effort, model}.
"use strict";
const fs = require("fs");
const os = require("os");
const path = require("path");
const readline = require("readline");
const { spawn } = require("child_process");

const argv = process.argv.slice(2);
const dir = process.env.FAKE_CODEX_DIR || os.tmpdir();
const loggedIn = process.env.FAKE_LOGGED_IN === "1";
const old = process.env.FAKE_CODEX_OLD || "";
const version = old === "v1" ? "0.40.0" : (process.env.FAKE_CODEX_VERSION || "0.175.0");
const log = (s) => process.stderr.write(s + "\n");
const out = (o) => process.stdout.write(JSON.stringify(o) + "\n");
// Exits once what was written is out (pipes are asynchronous on macOS and Windows).
const end = (code) => process.stdout.write("", () => process.stderr.write("", () => process.exit(code)));

log("argv: " + argv.join(" "));
if (argv[0] === "--version") {
  process.stdout.write(`codex-cli ${version}\n`);
  end(0);
  return;
}
if (argv[0] === "login" && argv[1] === "status") {
  process.stdout.write(loggedIn ? "Logged in using ChatGPT\n" : "Not logged in\n");
  end(loggedIn ? 0 : 1);
  return;
}
if (argv[0] !== "app-server" || old === "no-app-server") {
  process.stderr.write(`error: unrecognized subcommand '${argv[0] || ""}'\n\nUsage: codex [OPTIONS] [PROMPT]\n`);
  end(2);
  return;
}

// HT-108: what fake-cli.sh said of a card's run (see above), before it writes anything in the temp folder
log("account: " + (process.env.FAKE_ACCOUNT || "none"));
log("auto memory: " + (process.env.CLAUDE_CODE_DISABLE_AUTO_MEMORY ?? "unset"));
const showTemp = !!process.env.FAKE_TEMP;
if (showTemp) {
  const t = process.env.TMPDIR || "";
  log(`temp: TMPDIR=${t} TMP=${process.env.TMP || ""} TEMP=${process.env.TEMP || ""}`);
  let isDir = false;
  try { isDir = t !== "" && fs.statSync(t).isDirectory(); } catch { /* not there */ }
  if (isDir) {
    log("temp exists: yes");
    // what was in it when the run started (GA-210: nothing)
    log("temp entries: " + fs.readdirSync(t).sort().map((e) => e + " ").join(""));
    fs.mkdirSync(path.join(t, "scratch"), { recursive: true });
    fs.writeFileSync(path.join(t, "scratch", "test.db"), "x\n");
    fs.writeFileSync(path.join(t, "left.txt"), "y\n");
  } else {
    log("temp exists: no");
  }
}

const MODELS = [
  { id: "gpt-fake-sol", model: "gpt-fake-sol", displayName: "GPT-Fake-Sol", description: "The fake's default.", hidden: false, isDefault: true,
    defaultReasoningEffort: "low", efforts: ["low", "medium", "high", "xhigh", "max", "ultra"] },
  { id: "gpt-fake-luna", model: "gpt-fake-luna", displayName: "GPT-Fake-Luna", description: "The fake's small one.", hidden: false, isDefault: false,
    defaultReasoningEffort: "medium", efforts: ["low", "medium", "high"] },
  { id: "gpt-fake-old", model: "gpt-fake-old", displayName: "GPT-Fake-Old", description: "Hidden.", hidden: true, isDefault: false,
    defaultReasoningEffort: "medium", efforts: ["minimal", "low"] },
].map(({ efforts, ...m }) => ({ ...m, supportedReasoningEfforts: efforts.map((e) => ({ reasoningEffort: e, description: `${e} effort` })),
                                inputModalities: ["text"], supportsPersonality: false, additionalSpeedTiers: [], serviceTiers: [] }));

const record = { argv, cwd: process.cwd(), requests: [], prompts: [], answers: [], steers: [], thread: null, ephemeral: false, mcp: [],
                 config: null, developerInstructions: null, effort: null, model: null };
const threadsFile = path.join(dir, "fake-codex-threads.json");
const threads = () => { try { return JSON.parse(fs.readFileSync(threadsFile, "utf8")); } catch { return {}; } };
const keep = (id, change) => {
  if (state.ephemeral) return;
  const all = threads();
  all[id] = all[id] || { turns: [], total: { inputTokens: 0, cachedInputTokens: 0, outputTokens: 0, reasoningOutputTokens: 0, totalTokens: 0 } };
  change(all[id]);
  // written whole and then renamed: a run ended at its tool cap mid-write (`Tree::end`) mustn't leave an empty file, which
  // would lose every thread and fail the next thread/resume
  const part = `${threadsFile}.${process.pid}.part`;
  try { fs.writeFileSync(part, JSON.stringify(all)); fs.renameSync(part, threadsFile); } catch (e) { log("couldn't keep the thread: " + e); }
};

const state = { thread: null, model: "gpt-fake-sol", ephemeral: false, servers: [], configs: {}, turn: null, total: null, turns: 0 };

const reply = (id, result) => out({ id, result });
const fail = (id, code, message) => out({ id, error: { code, message } });
const notify = (method, params) => out({ method, params });
const now = () => Date.now();
const turnId = () => state.turn && state.turn.id;
const item = (started, it) => notify(started ? "item/started" : "item/completed",
  { threadId: state.thread, turnId: turnId(), item: it, ...(started ? { startedAtMs: now() } : { completedAtMs: now() }) });
const message = (id, text) => {
  item(true, { type: "agentMessage", id, text: "" });
  const half = Math.ceil(text.length / 2);
  for (const part of [text.slice(0, half), text.slice(half)]) {
    if (part) notify("item/agentMessage/delta", { threadId: state.thread, turnId: turnId(), itemId: id, delta: part });
  }
  item(false, { type: "agentMessage", id, text });
};

// Requests of the app server's own (its questions), by id, waiting for Hersir's response.
let nextAsk = 0;
const asked = new Map();
const askHersir = (method, params) => new Promise((resolve) => {
  const id = nextAsk++;
  asked.set(id, resolve);
  out({ id, method, params: { threadId: state.thread, turnId: turnId(), startedAtMs: now(), ...params } });
});
const cancelAsks = () => { for (const [id, resolve] of asked) { asked.delete(id); resolve({ result: { decision: "cancel" } }); } };

/** What an answer to a question picked, in words. */
function picked(kind, response) {
  const r = (response && response.result) || {};
  if (kind === "permissions") {
    const granted = r.permissions && Object.keys(r.permissions).length > 0;
    if (!granted) return "denied";
    return r.scope === "session" ? "allowed for the session" : "allowed once";
  }
  if (kind === "elicitation") return { accept: "allowed once", decline: "denied", cancel: "cancelled" }[r.action] || `an unknown action ${r.action}`;
  return { accept: "allowed once", acceptForSession: "allowed for the session", decline: "denied", cancel: "cancelled" }[r.decision]
    || `an unknown decision ${JSON.stringify(r.decision)}`;
}

// ---- the MCP servers of the thread (stdio, from config.mcp_servers), as Codex starts them ----

function startServer(name, s) {
  const env = { ...process.env, ...(s.env || {}) };
  const child = spawn(s.command, s.args || [], { env, stdio: ["pipe", "pipe", "inherit"] });
  const lines = readline.createInterface({ input: child.stdout, crlfDelay: Infinity });
  const waiting = new Map();
  lines.on("line", (l) => {
    let m;
    try { m = JSON.parse(l); } catch { return; }
    const w = waiting.get(m.id);
    if (w) { waiting.delete(m.id); w(m); }
  });
  let n = 0;
  const server = {
    name, config: s, child,
    rpc: (method, params) => new Promise((resolve) => {
      const id = ++n;
      waiting.set(id, resolve);
      child.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params: params || {} }) + "\n");
    }),
    end: () => { try { child.stdin.end(); } catch { /* gone */ } },
  };
  child.on("error", (e) => { log(`MCP server ${name}: ${e}`); for (const w of waiting.values()) w({ error: String(e) }); waiting.clear(); });
  child.on("exit", () => { for (const w of waiting.values()) w({ error: "closed" }); waiting.clear(); });
  return server;
}

async function startServers(config) {
  state.servers = [];
  const list = Object.entries((config && config.mcp_servers) || {});
  for (const [name, s] of list) {
    if (!s || !s.command) continue;
    const status = (st, error) => notify("mcpServer/startupStatus/updated", { threadId: state.thread, name, environmentId: null, status: st,
                                                                                durationMs: null, error: error || null, failureReason: null });
    status("starting");
    const server = startServer(name, s);
    const init = await server.rpc("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "fake-codex", version } });
    if (init.result) {
      server.child.stdin.write(JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) + "\n");
      const tools = await server.rpc("tools/list");
      server.tools = ((tools.result && tools.result.tools) || []).map((t) => t.name);
      status("ready");
    } else {
      status("failed", `MCP client for \`${name}\` failed to start: ${JSON.stringify(init.error)}`);
    }
    state.servers.push(server);
  }
  record.mcp = state.servers.map((s) => s.name);
}

/** Ends the MCP servers it started, and waits (at most 3 s) until they have exited. */
const endServers = () => Promise.race([
  Promise.all(state.servers.map((s) => new Promise((resolve) => {
    if (s.child.exitCode !== null || s.child.signalCode !== null) return resolve();
    s.child.on("exit", resolve);
    s.end();
  }))),
  new Promise((resolve) => setTimeout(resolve, 3000)),
]);

const threadOf = (id) => ({ id, sessionId: id, preview: "", ephemeral: state.ephemeral, modelProvider: "openai", model: state.model,
                            createdAt: Math.floor(now() / 1000), updatedAt: Math.floor(now() / 1000), status: { type: "idle" },
                            path: null, cwd: process.cwd(), cliVersion: version, source: "vscode", turns: [] });
const opened = (id) => reply(id, { thread: threadOf(state.thread), model: state.model, modelProvider: "openai", cwd: process.cwd(),
                                   approvalPolicy: "on-request", approvalsReviewer: "user",
                                   sandbox: { type: "workspaceWrite", writableRoots: [], networkAccess: false }, reasoningEffort: null });

// ---- the answer ----

async function answer(params) {
  const turn = state.turn;
  const prompt = (params.input || []).filter((c) => c.type === "text").map((c) => c.text).join("\n");
  record.prompts.push(prompt);
  log(`prompt chars: ${prompt.length}`);
  if (showTemp) process.stderr.write(`prompt>>${prompt}<<prompt\n`);
  const done = (status, error) => {
    notify("turn/completed", { threadId: state.thread, turn: { id: turn.id, items: [], status, error: error || null, startedAt: null, completedAt: null } });
    state.turn = null;
  };
  if (/FAKE_LOST_SESSION/.test(prompt)) keep(state.thread, (t) => { t.lost = true; });
  if (/FAKE_NOT_LOGGED_IN/.test(prompt) || process.env.FAKE_NOT_LOGGED_IN === "1") {
    const error = { message: "Not logged in: run `codex login`", codexErrorInfo: "unauthorized", additionalDetails: null };
    notify("error", { threadId: state.thread, turnId: turn.id, error, willRetry: false });
    return done("failed", error);
  }
  if (/FAKE_CHAT_FAIL/.test(prompt)) return done("failed", { message: "the fake failed", codexErrorInfo: "other", additionalDetails: null });
  item(true, { type: "reasoning", id: "rs_1", summary: [], content: [] });
  notify("item/reasoning/summaryTextDelta", { threadId: state.thread, turnId: turn.id, itemId: "rs_1", delta: "What is on the board?", summaryIndex: 0 });
  item(false, { type: "reasoning", id: "rs_1", summary: ["What is on the board?"], content: [] });
  if (/FAKE_CHAT_HANG/.test(prompt)) {
    process.on("SIGINT", () => end(130));
    item(true, { type: "agentMessage", id: "msg_hang", text: "" });
    notify("item/agentMessage/delta", { threadId: state.thread, turnId: turn.id, itemId: "msg_hang", delta: "Thinking about " });
    await new Promise((resolve) => { turn.onInterrupt = resolve; });
    return done("interrupted");
  }
  message("msg_1", "Sure, on it.");
  if (/FAKE_STEER/.test(prompt) && !turn.steered.length) {
    await new Promise((resolve) => { turn.onSteer = resolve; setTimeout(resolve, 10000); });
  }
  if (turn.interrupted) return done("interrupted");
  // HT-108: FAKE_TOOLS=<n>: n commands that need no question
  for (let i = 1; i <= Number(process.env.FAKE_TOOLS || 0); i++) {
    const itemId = `call_tool_${i}`;
    const command = "git status";
    item(true, { type: "commandExecution", id: itemId, command, cwd: process.cwd(), commandActions: [], status: "inProgress" });
    item(false, { type: "commandExecution", id: itemId, command, cwd: process.cwd(), commandActions: [], status: "completed",
                  aggregatedOutput: "clean\n", exitCode: 0, durationMs: 1 });
  }
  const limits = prompt.match(/FAKE_LIMITS(?: (\d+) (\d+))?/);
  if (limits) {
    const at = Math.floor(now() / 1000);
    notify("account/rateLimits/updated", { rateLimits: { limitId: "codex", limitName: null,
      primary: { usedPercent: Number(limits[1] || 37), windowDurationMins: 300, resetsAt: at + 3600 },
      secondary: { usedPercent: Number(limits[2] || 64), windowDurationMins: 10080, resetsAt: at + 3 * 86400 },
      credits: null, planType: "plus", rateLimitReachedType: null } });
  }
  const said = [];
  const tools = [...prompt.matchAll(/^FAKE_ASK (\S+)\s*$/gm)].map((m) => m[1]);
  let n = 0;
  for (const tool of tools) {
    const itemId = `call_ask_${++n}`;
    let kind;
    let response;
    if (tool === "Write" || tool === "Edit") {
      kind = "fileChange";
      const file = path.join(process.cwd(), "fake-ask.txt");
      const changes = [{ path: file, kind: { type: "add" }, diff: "+Written after the answer.\n" }];
      item(true, { type: "fileChange", id: itemId, changes, status: "inProgress" });
      response = await askHersir("item/fileChange/requestApproval", { itemId, reason: "The fake writes a file.", grantRoot: null });
      record.answers.push({ tool, line: JSON.stringify(response) });
      const what = picked(kind, response);
      if (what.startsWith("allowed")) fs.writeFileSync(file, "Written after the answer.\n");
      item(false, { type: "fileChange", id: itemId, changes, status: what.startsWith("allowed") ? "completed" : "declined" });
      said.push(`${tool}: ${what}`);
    } else if (tool === "Permissions") {
      kind = "permissions";
      response = await askHersir("item/permissions/requestApproval", { itemId, cwd: process.cwd(), reason: "The fake needs the network.",
                                                                       permissions: { network: { enabled: true } } });
      record.answers.push({ tool, line: JSON.stringify(response) });
      said.push(`${tool}: ${picked(kind, response)}`);
    } else {
      kind = "commandExecution";
      const command = "npm test";
      item(true, { type: "commandExecution", id: itemId, command, cwd: process.cwd(), commandActions: [], status: "inProgress" });
      response = await askHersir("item/commandExecution/requestApproval", { itemId, command, cwd: process.cwd(), reason: `The fake asks for ${tool}.` });
      record.answers.push({ tool, line: JSON.stringify(response) });
      const what = picked(kind, response);
      const ok = what.startsWith("allowed");
      item(false, { type: "commandExecution", id: itemId, command, cwd: process.cwd(), commandActions: [], status: ok ? "completed" : "declined",
                    aggregatedOutput: ok ? "ok\n" : null, exitCode: ok ? 0 : null, durationMs: 1 });
      said.push(`${tool}: ${what}`);
    }
    if (turn.interrupted) return done("interrupted");
  }
  let final = "Done.";
  const server = state.servers[0];
  if (server) {
    const m = prompt.match(/create task (.+?) in ([A-Za-z0-9]+)/);
    const [name, args] = m ? ["create_task", { project: m[2], title: m[1] }] : ["get_overview", {}];
    const itemId = "call_hersir_1";
    const asks = process.env.FAKE_MCP_ASKS === "1" || server.config.default_tools_approval_mode !== "approve";
    if (asks) {
      const response = await askHersir("mcpServer/elicitation/request", {
        serverName: server.name, mode: "form", message: `Allow the ${server.name} MCP server to run tool "${name}"?`,
        requestedSchema: { type: "object", properties: {} },
        _meta: { codex_approval_kind: "mcp_tool_call", tool_name: name, tool_params: args },
      });
      record.answers.push({ tool: `mcp__${server.name}__${name}`, line: JSON.stringify(response) });
      if (turn.interrupted) return done("interrupted");
      if (!picked("elicitation", response).startsWith("allowed")) {
        return done("failed", { message: "Hersir's tool was not allowed", codexErrorInfo: "other", additionalDetails: null });
      }
    }
    item(true, { type: "mcpToolCall", id: itemId, server: server.name, tool: name, arguments: args, status: "inProgress" });
    const res = await server.rpc("tools/call", { name, arguments: args });
    const result = res.result || { content: [{ type: "text", text: "no answer" }], isError: true };
    const text = (result.content && result.content[0] && result.content[0].text) || "";
    item(false, { type: "mcpToolCall", id: itemId, server: server.name, tool: name, arguments: args, status: result.isError ? "failed" : "completed",
                  result: result.isError ? null : { content: result.content }, error: result.isError ? { message: text } : null, durationMs: 1 });
    let ident = null;
    try { ident = JSON.parse(text).task.identifier; } catch { /* not a card */ }
    final = ident ? `Done: ${ident}.` : "Here is the overview.";
  }
  if (said.length) final = said.join("\n") + "\n\n" + final;
  if (turn.steered.length) final = turn.steered.map((t) => `Heard: ${t}`).join("\n") + "\n\n" + final;
  if (/HERSIR_RESULT/.test(prompt)) {
    const result = { outcome: "ready_for_testing", summary: "Done by the fake Codex app server.", issues: [] };
    if (/FAKE_LEARNED/.test(prompt)) result.learned = ["Learned on codex."];
    final += `\n\nHERSIR_RESULT: ${JSON.stringify(result)}`;
  }
  message("msg_2", final);
  const context = prompt.match(/FAKE_CONTEXT (\d+)/);
  const window = prompt.match(/FAKE_WINDOW (\d+)/);
  const last = { inputTokens: 1000, cachedInputTokens: 200, outputTokens: 100, reasoningOutputTokens: 0, totalTokens: 1100 };
  if (context) last.totalTokens = Number(context[1]);
  const total = { ...state.total };
  for (const k of ["inputTokens", "cachedInputTokens", "outputTokens", "reasoningOutputTokens"]) total[k] += last[k];
  total.totalTokens += 1100;
  state.total = total;
  notify("thread/tokenUsage/updated", { threadId: state.thread, turnId: turn.id,
                                        tokenUsage: { last, total, modelContextWindow: window ? Number(window[1]) : 200000 } });
  keep(state.thread, (t) => { t.turns.push({ prompt, answer: final }); t.total = total; });
  done("completed");
}

// ---- the conversation ----

async function handle(m) {
  // A response to one of the app server's own questions
  if (m.method === undefined && asked.has(m.id)) {
    const resolve = asked.get(m.id);
    asked.delete(m.id);
    return resolve(m);
  }
  if (m.method === undefined) return;
  record.requests.push({ method: m.method, params: m.params });
  if (m.id === undefined) return;
  const { id, method } = m;
  const params = m.params || {};
  if (old === "v1" && method !== "initialize") return fail(id, -32600, `Invalid request: unknown variant \`${method}\``);
  switch (method) {
    case "initialize": {
      const client = (params.clientInfo && params.clientInfo.name) || "codex";
      return reply(id, { userAgent: `${client}/${version} (Fake; x86_64) fake (${client}; ${(params.clientInfo && params.clientInfo.version) || "0"})`,
                         codexHome: process.env.CODEX_HOME || path.join(os.homedir(), ".codex"), platformFamily: "unix", platformOs: process.platform });
    }
    case "model/list": {
      const page = params.cursor === "2" ? MODELS.slice(1) : MODELS.slice(0, 1);
      return reply(id, { data: page, nextCursor: params.cursor === "2" ? null : "2" });
    }
    case "account/read":
      return reply(id, loggedIn ? { account: { type: "chatgpt", email: "fake@example.com", planType: "plus" }, requiresOpenaiAuth: true }
                                : { account: null, requiresOpenaiAuth: true });
    case "account/rateLimits/read": {
      if (!loggedIn) return fail(id, -32600, "codex account authentication required to read rate limits");
      const at = Math.floor(now() / 1000);
      return reply(id, { rateLimits: { limitId: "codex", limitName: null, primary: { usedPercent: 12, windowDurationMins: 300, resetsAt: at + 3600 },
                                       secondary: { usedPercent: 40, windowDurationMins: 10080, resetsAt: at + 3 * 86400 }, credits: null,
                                       planType: "plus", rateLimitReachedType: null } });
    }
    case "thread/start": {
      state.ephemeral = params.ephemeral === true;
      state.model = params.model || "gpt-fake-sol";
      Object.assign(record, { ephemeral: state.ephemeral, config: params.config || null, developerInstructions: params.developerInstructions || null,
                              model: params.model || null });
      state.thread = `fake-codex-${Object.keys(threads()).length + 1}-${process.pid}`;
      state.total = { inputTokens: 0, cachedInputTokens: 0, outputTokens: 0, reasoningOutputTokens: 0, totalTokens: 0 };
      record.thread = state.thread;
      keep(state.thread, () => {});
      opened(id);
      notify("thread/started", { thread: threadOf(state.thread) });
      return startServers(params.config);
    }
    case "thread/resume": {
      const known = threads()[params.threadId];
      if (process.env.FAKE_LOST_SESSION === "1" || !known || known.lost) {
        return fail(id, -32600, `no rollout found for thread id ${params.threadId}`);
      }
      state.thread = params.threadId;
      state.model = params.model || "gpt-fake-sol";
      state.total = known.total;
      Object.assign(record, { thread: state.thread, config: params.config || null, model: params.model || null });
      opened(id);
      return startServers(params.config);
    }
    case "turn/start": {
      if (params.threadId !== state.thread) return fail(id, -32600, `thread not found: ${params.threadId}`);
      if (state.turn) return fail(id, -32600, "a turn is already under way");
      const model = MODELS.find((x) => x.model === state.model);
      if (params.effort && model && !model.supportedReasoningEfforts.some((e) => e.reasoningEffort === params.effort)) {
        return fail(id, -32602, `unsupported reasoning effort ${params.effort} for ${state.model}`);
      }
      record.effort = params.effort || null;
      state.turn = { id: `turn_${++state.turns}`, steered: [], interrupted: false };
      reply(id, { turn: { id: state.turn.id, items: [], status: "inProgress", error: null } });
      notify("turn/started", { threadId: state.thread, turn: { id: state.turn.id, items: [], status: "inProgress", error: null } });
      // the answer goes on while what comes in meanwhile (an answer to a question, turn/steer, turn/interrupt) is read
      state.turn.done = answer(params).catch((e) => log("failed: " + (e && e.stack || e)));
      return;
    }
    case "turn/steer": {
      const t = state.turn;
      if (!t || params.expectedTurnId !== t.id) return fail(id, -32600, "no active turn to steer");
      const text = (params.input || []).filter((c) => c.type === "text").map((c) => c.text).join("\n");
      t.steered.push(text);
      record.steers.push(text);
      reply(id, { turnId: t.id });
      item(true, { type: "userMessage", id: `steer_${t.steered.length}`, content: params.input || [], clientId: params.clientUserMessageId || null });
      item(false, { type: "userMessage", id: `steer_${t.steered.length}`, content: params.input || [], clientId: params.clientUserMessageId || null });
      if (t.onSteer) t.onSteer();
      return;
    }
    case "turn/interrupt": {
      reply(id, {});
      const t = state.turn;
      if (t && params.turnId === t.id) {
        t.interrupted = true;
        cancelAsks();
        if (t.onInterrupt) t.onInterrupt();
        if (t.onSteer) t.onSteer();
      }
      return;
    }
    default:
      return fail(id, -32601, `Method not found: ${method}`);
  }
}

let pending = Promise.resolve();
const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on("line", (line) => {
  log("read: " + line);
  let m;
  try { m = JSON.parse(line); } catch { log("not JSON: " + line); return; }
  // A response to a question, a notification, turn/steer and turn/interrupt never wait behind the request under way
  if (m.method === undefined || m.id === undefined || m.method === "turn/steer" || m.method === "turn/interrupt") { handle(m); return; }
  pending = pending.then(() => handle(m)).catch((e) => log("failed: " + (e && e.stack || e)));
});
rl.on("close", () => {
  // nothing can answer any more: what waits for an answer counts as cancelled
  const t = state.turn;
  if (t) {
    t.interrupted = true;
    if (t.onInterrupt) t.onInterrupt();
    if (t.onSteer) t.onSteer();
  }
  cancelAsks();
  pending.then(() => (t && t.done) || null).then(endServers).then(() => {
    try { fs.appendFileSync(path.join(dir, "fake-codex-calls.jsonl"), JSON.stringify(record) + "\n"); } catch (e) { log("couldn't record: " + e); }
    log("stdin closed");
    end(0);
  });
});
