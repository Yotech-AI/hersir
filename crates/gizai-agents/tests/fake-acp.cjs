// HT-101: stands in for a CLI that speaks ACP, the Agent Client Protocol version 1, on stdio (docs/research/every-coding-cli.md,
// 7.7): OpenCode (`opencode acp`), Grok Build (`grok agent stdio`), Muse Code (`muse acp`), Antigravity (`agy acp`), an Other
// entry that speaks ACP. It runs with node on every system: a test saves the CLI as `node` with this file as its first argument
// (`node <path>/fake-acp.cjs acp`), or on Linux and macOS as the file itself.
//
// The conversation, one JSON-RPC 2.0 message a line, as the CLI's side of `wires::acp`:
// - `initialize`: protocol version 1, the kind's abilities (`loadSession`, `sessionCapabilities` with `resume`, `close`,
//   `delete` and `systemPrompt` as the kind has them), its `authMethods` and `agentInfo`. `authenticate` answers {}.
// - `session/new`: a session of its own (fake-acp-<n>), its options (`configOptions`: a model of category `model`, an effort of
//   category `thought_level`). It starts the MCP servers it is given (stdio, with their environment over its own: the real
//   hersir-mcp shim in Hersir's flows), says `initialize` and lists their tools.
// - `session/resume` and `session/load`: the session again, when the kind has them and it knows the session (kept in
//   fake-acp-sessions.json); `session/load` first replays the conversation as updates (`user_message_chunk`,
//   `agent_message_chunk`), as ACP's load does.
// - `session/set_config_option`: sets a model or effort it has (its options back); one it hasn't: error -32602.
// - `session/prompt`: the answer (below), then its stop reason, `end_turn`, with `usage`.
// - `session/cancel`: the answer under way ends with the stop reason `cancelled`; each question it waits on counts as cancelled.
// - `session/close` and `session/delete` answer {} (when the kind has them).
// - When stdin closes it exits 0, once what it wrote is out.
//
// The answer: a thought ("What is on the board?"), "Sure, on it." in a message of its own, then for each "FAKE_ASK <tool>" line
// (Bash, Write, WebFetch or any other name) a `tool_call` and a `session/request_permission` with the options allow_once,
// allow_always (not with FAKE_NO_ALWAYS), reject_once and reject_always (Muse Code: allow_once, allow_session, abort), and it
// waits for the answer: selected, the tool runs (Write writes fake-ask.txt in its working folder) and the call completes;
// rejected or cancelled, the call fails. Then, when it has MCP servers, it calls a tool of the first: create_task with "create
// task <title> in <KEY>" in the prompt, else get_overview, after a `session/request_permission` for it as well, as a CLI whose own
// rules ask for MCP tools: a reject there ends the answer with the error "Hersir's tool was not allowed". Last a new message:
// one line per asked tool ("<tool>: allowed once", "<tool>: allowed always", "<tool>: allowed for the session",
// "<tool>: denied", "<tool>: cancelled"), then "Done: <identifier>." or "Here is the overview."; with no MCP servers "Done.". A
// prompt that names HERSIR_RESULT (a card's run) ends that message with a HERSIR_RESULT line (ready_for_testing).
//
// FAKE_KIND picks a CLI's habits (none: every ability, more folders included, Hersir's tool named mcp__hersir__<tool>):
// - opencode: as OpenCode 2.5.1 answers `initialize` (tests/fixtures/opencode-2.5.1-initialize.jsonl): loadSession, resume,
//   close, delete and additionalDirectories, no system prompt (Hersir's instructions come in front of the first prompt);
//   Hersir's tools named hersir_<tool>; authMethods opencode-login.
// - grok: as Grok Build 1.0.112 answers (docs/research/every-coding-cli.md, 4.4; HT-104): resume and close, a system prompt; no
//   `agentInfo`, its version in `initialize`'s `_meta.agentVersion`; authMethods cached_token and grok.com; Hersir's tools through
//   `use_tool` ({tool_name: "<server>__<tool>", tool_input}). As a session opens: its `_x.ai/*` notifications (session/setup, a
//   user MCP server `server-1` with `_x.ai/mcp/server_status` unavailable), an `AuthRequired` line on stderr, and a reply with
//   the id "skills-reload", which Hersir never sent. With FAKE_GROK_AGENT_INFO=<version> in its environment it answers as a
//   Grok Build that gives ACP's `agentInfo` with that version (as 2.x may), and no `_meta.agentVersion`.
// - muse: loadSession, a system prompt; the options allow_once, allow_session, abort. HT-105 QA: not signed in, it answers
//   -32000 "log in to Muse before opening a session", what the real `muse acp` answered `session/new` without a login.
// - antigravity: loadSession and resume, no system prompt; Hersir's tools named mcp_hersir_<tool>. HT-107 QA: with FAKE_AGY_META=1
//   in its environment it answers as Antigravity 1.5.32 did in Jefsev's recording (the HT-107 card's notes): `agentInfo`
//   "Antigravity ACP Server" 1.5.32, `agentCapabilities._meta.antigravity` with `systemPrompt.append: true` (a system prompt
//   in a session's `_meta.antigravity.systemPrompt.append`: recorded as instructions "_meta"), authMethods oauth-personal,
//   gemini-api-key and agent-platform; its questions have string ids and the options allow (allow_once) and deny
//   (reject_once) alone; the answer's tokens only in the result's `_meta.antigravity.turnUsage`. It calls a tool of an MCP
//   server not named in the session's `_meta.antigravity.eagerMcpServers` (or any, with FAKE_AGY_LAZY=1) through
//   `call_mcp_tool` ({ServerName, ToolName, Arguments}). It records `eager` (the servers named) and `metaPrompt` (the text).
//
// The prompt steers it, with the words the Claude Code fakes use. ACP opens the session before the prompt comes, so what fails
// as the session opens is steered by the turn before, or by the environment:
//   FAKE_ASK <tool>       (a line of its own, one per tool) asks whether that tool may run, as above
//   FAKE_NO_ALWAYS        its questions offer no allow_always option
//   FAKE_NOT_LOGGED_IN    session/prompt answers ACP's auth_required (-32000 "Authentication required"); with FAKE_NOT_LOGGED_IN=1
//                         in its environment session/new, session/load and session/resume answer it already
//   FAKE_CHAT_HANG        after "Thinking about ", waits until session/cancel (stop reason cancelled) or SIGINT (exit 130)
//   FAKE_CHAT_FAIL        session/prompt answers the error -32603 "Internal error: the fake failed"
//   FAKE_CONTEXT <n>      before its last message, a usage_update: <n> tokens used, of FAKE_WINDOW <n> (else 200000), cost 0.01 USD
//   FAKE_LOST_SESSION     the session is lost after this turn: its next session/load or session/resume answers -32002 "Session not
//                         found", as for a session it doesn't know; with FAKE_LOST_SESSION=1 in its environment, every one
//
// It writes its arguments ("argv: …") and each line it reads ("read: …") to stderr, and appends one line per turn to
// fake-acp-calls.jsonl in FAKE_ACP_DIR (else the system's temp folder): {argv, kind, cwd, requests: [{method, params}], prompts,
// answers: [{tool, line}], instructions: "system prompt" or null (then they come in front of the prompt), session, mcp: [names]}.
// Sessions are kept in fake-acp-sessions.json there.
"use strict";
const fs = require("fs");
const os = require("os");
const path = require("path");
const readline = require("readline");
const { spawn } = require("child_process");

const argv = process.argv.slice(2);
const kind = process.env.FAKE_KIND || "";
const dir = process.env.FAKE_ACP_DIR || os.tmpdir();
const log = (s) => process.stderr.write(s + "\n");
const out = (o) => process.stdout.write(JSON.stringify(o) + "\n");
// Exits once what was written is out (pipes are asynchronous on macOS and Windows).
const end = (code) => process.stdout.write("", () => process.stderr.write("", () => process.exit(code)));

const HABITS = {
  "": { load: true, resume: true, close: true, delete: true, systemPrompt: true, additionalDirectories: true, name: (t) => `mcp__hersir__${t}` },
  opencode: { load: true, resume: true, close: true, delete: true, systemPrompt: false, additionalDirectories: true, name: (t) => `hersir_${t}`,
              auth: [{ id: "opencode-login", name: "Login", description: "Run `opencode auth login` in the terminal" }] },
  grok: { load: false, resume: true, close: true, delete: false, systemPrompt: true, name: () => "use_tool", useTool: true, grok: true,
          auth: [{ id: "cached_token", name: "Cached token", description: "Cached token from ~/.grok/auth.json" },
                 { id: "grok.com", name: "grok.com", description: "Sign in with grok.com" }] },
  muse: { load: true, resume: false, close: false, delete: false, systemPrompt: true, name: (t) => `mcp__hersir__${t}`, muse: true },
  antigravity: { load: true, resume: true, close: false, delete: false, systemPrompt: false, name: (t) => `mcp_hersir_${t}` },
};
const habits = HABITS[kind] || HABITS[""];
// HT-107 QA: Antigravity 1.5.32's own additions (FAKE_AGY_META=1)
const agy = kind === "antigravity" && process.env.FAKE_AGY_META === "1";
const agyLazy = process.env.FAKE_AGY_LAZY === "1";

// HT-104: the Grok Build switches of its environment (GROK_*), and its HOME
const grokEnv = Object.fromEntries(Object.entries(process.env).filter(([k]) => k.startsWith("GROK_") || k === "HOME"));
const record = { argv, kind, cwd: process.cwd(), requests: [], prompts: [], answers: [], instructions: null, session: null, mcp: [], env: grokEnv,
                 eager: null, metaPrompt: null };
const sessionsFile = path.join(dir, "fake-acp-sessions.json");
const sessions = () => { try { return JSON.parse(fs.readFileSync(sessionsFile, "utf8")); } catch { return {}; } };
const keep = (id, turn, lost) => {
  const all = sessions();
  all[id] = all[id] || { kind, turns: [] };
  if (turn) all[id].turns.push(turn);
  if (lost) all[id].lost = true;
  try { fs.writeFileSync(sessionsFile, JSON.stringify(all)); } catch (e) { log("couldn't keep the session: " + e); }
};

const options = () => [
  { id: "model", name: "Model", category: "model", type: "select", currentValue: state.model,
    options: [{ value: "fake-model", name: "Fake" }, { value: "fake-large", name: "Fake large" }] },
  { id: "effort", name: "Thinking", category: "thought_level", type: "select", currentValue: state.effort,
    options: ["low", "medium", "high"].map((v) => ({ value: v, name: v })) },
];
const state = { session: null, model: "fake-model", effort: "medium", servers: [], cancelled: false, newSession: false, systemPrompt: null };

const reply = (id, result) => out({ jsonrpc: "2.0", id, result });
const fail = (id, code, message) => out({ jsonrpc: "2.0", id, error: { code, message } });
const update = (u) => out({ jsonrpc: "2.0", method: "session/update", params: { sessionId: state.session, update: u } });
const say = (messageId, text) => {
  const half = Math.ceil(text.length / 2);
  for (const part of [text.slice(0, half), text.slice(half)]) {
    if (part) update({ sessionUpdate: "agent_message_chunk", messageId, content: { type: "text", text: part } });
  }
};

// Requests of the fake's own (session/request_permission), by id, waiting for Hersir's response.
let nextAsk = 100;
const asked = new Map();
const askHersir = (params) => new Promise((resolve) => {
  // HT-107 QA: Antigravity's request ids are strings ("1")
  const id = agy ? String(nextAsk++ - 99) : nextAsk++;
  asked.set(id, resolve);
  out({ jsonrpc: "2.0", id, method: "session/request_permission", params });
});

const permissionOptions = (noAlways) => agy
  ? [{ optionId: "allow", name: "Allow", kind: "allow_once" }, { optionId: "deny", name: "Deny", kind: "reject_once" }]
  : habits.muse
  ? [{ optionId: "allow_once", name: "Allow once", kind: "allow_once" }, { optionId: "allow_session", name: "Allow for this session", kind: "allow_session" },
     { optionId: "abort", name: "Abort", kind: "abort" }]
  : [{ optionId: "allow-once", name: "Allow", kind: "allow_once" },
     ...(noAlways ? [] : [{ optionId: "allow-always", name: "Always allow", kind: "allow_always" }]),
     { optionId: "reject-once", name: "Deny", kind: "reject_once" }, { optionId: "reject-always", name: "Always deny", kind: "reject_always" }];

/** What an answer to a question picked, in words: "allowed once", "allowed always", "allowed for the session", "denied", "cancelled". */
function picked(response, opts) {
  const outcome = response && response.result && response.result.outcome;
  if (!outcome || outcome.outcome !== "selected") return "cancelled";
  const o = opts.find((x) => x.optionId === outcome.optionId);
  if (!o) return `an unknown option ${outcome.optionId}`;
  return { allow_once: "allowed once", allow_always: "allowed always", allow_session: "allowed for the session" }[o.kind] || "denied";
}

function inputOf(tool) {
  if (tool === "Write") return { file_path: path.join(process.cwd(), "fake-ask.txt"), content: "Written after the answer.\n" };
  if (tool === "Bash") return { command: "npm test", description: "Run the tests" };
  if (tool === "WebFetch") return { url: "https://docs.rs", prompt: "What is new?" };
  return { note: `the fake asks for ${tool}` };
}

// ---- the MCP servers of the session (stdio), as a CLI starts them ----

function startServer(s) {
  const env = { ...process.env };
  for (const e of s.env || []) env[e.name] = e.value;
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
    name: s.name, child,
    rpc: (method, params) => new Promise((resolve) => {
      const id = ++n;
      waiting.set(id, resolve);
      child.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params: params || {} }) + "\n");
    }),
    end: () => { try { child.stdin.end(); } catch { /* gone */ } },
  };
  child.on("error", (e) => { log(`MCP server ${s.name}: ${e}`); for (const w of waiting.values()) w({ error: String(e) }); waiting.clear(); });
  child.on("exit", () => { for (const w of waiting.values()) w({ error: "closed" }); waiting.clear(); });
  return server;
}

async function startServers(list) {
  state.servers = [];
  for (const s of list || []) {
    if (!s.command) continue;
    const server = startServer(s);
    const init = await server.rpc("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "fake-acp", version: "0" } });
    if (init.result) {
      server.child.stdin.write(JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) + "\n");
      const tools = await server.rpc("tools/list");
      server.tools = ((tools.result && tools.result.tools) || []).map((t) => t.name);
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

// ---- the conversation ----

/** HT-107 QA: what a session's `_meta.antigravity` gave: the system prompt's addition and the servers loaded from the start. */
function agyMeta(params) {
  const own = params._meta && params._meta.antigravity;
  if (!agy || !own) return;
  if (own.systemPrompt && typeof own.systemPrompt.append === "string") {
    record.instructions = "_meta";
    record.metaPrompt = own.systemPrompt.append;
  }
  if (Array.isArray(own.eagerMcpServers)) record.eager = own.eagerMcpServers;
}

function opened(id, params, session) {
  state.session = session;
  if (habits.grok) {
    const x = (method, p) => out({ jsonrpc: "2.0", method, params: p });
    x("_x.ai/session/setup", { sessionId: session, phase: "mcp" });
    x("_x.ai/mcp/servers_updated", { servers: [{ name: "server-1", url: "https://mcp.example.com/server-1" }] });
    x("_x.ai/mcp/server_status", { name: "server-1", status: "unavailable", error: "AuthRequired" });
    log("ERROR mcp server server-1: AuthRequired");
    out({ jsonrpc: "2.0", id: "skills-reload", result: { skills: [] } });
  }
  record.session = session;
  keep(session);
  reply(id, { sessionId: session, configOptions: options() });
}

async function answer(id, params) {
  const prompt = (params.prompt || []).filter((c) => c.type === "text").map((c) => c.text).join("\n");
  record.prompts.push(prompt);
  if (/FAKE_LOST_SESSION/.test(prompt)) keep(state.session, null, true);
  if (/FAKE_NOT_LOGGED_IN/.test(prompt)) return fail(id, -32000, notLoggedInMessage);
  if (/FAKE_CHAT_FAIL/.test(prompt)) return fail(id, -32603, "Internal error: the fake failed");
  update({ sessionUpdate: "agent_thought_chunk", content: { type: "text", text: "What is on the board?" } });
  if (/FAKE_CHAT_HANG/.test(prompt)) {
    process.on("SIGINT", () => end(130));
    update({ sessionUpdate: "agent_message_chunk", messageId: "msg_hang", content: { type: "text", text: "Thinking about " } });
    await new Promise((resolve) => { state.onCancel = resolve; });
    return reply(id, { stopReason: "cancelled" });
  }
  say("msg_1", "Sure, on it.");
  const said = [];
  const noAlways = /FAKE_NO_ALWAYS/.test(prompt);
  const tools = [...prompt.matchAll(/^FAKE_ASK (\S+)\s*$/gm)].map((m) => m[1]);
  let n = 0;
  for (const tool of tools) {
    const callId = `call_ask_${++n}`;
    const input = inputOf(tool);
    const kindOf = { Bash: "execute", Write: "edit", WebFetch: "fetch" }[tool] || "other";
    update({ sessionUpdate: "tool_call", toolCallId: callId, title: tool, kind: kindOf, status: "pending", rawInput: input });
    const opts = permissionOptions(noAlways);
    const response = await askHersir({ sessionId: state.session, toolCall: { toolCallId: callId, title: tool, kind: kindOf, rawInput: input }, options: opts });
    record.answers.push({ tool, line: JSON.stringify(response) });
    if (state.cancelled) return reply(id, { stopReason: "cancelled" });
    const what = picked(response, opts);
    if (what.startsWith("allowed")) {
      update({ sessionUpdate: "tool_call_update", toolCallId: callId, status: "in_progress" });
      if (tool === "Write") fs.writeFileSync(input.file_path, input.content);
      update({ sessionUpdate: "tool_call_update", toolCallId: callId, status: "completed", content: [{ type: "content", content: { type: "text", text: "ok" } }] });
    } else {
      update({ sessionUpdate: "tool_call_update", toolCallId: callId, status: "failed", content: [{ type: "content", content: { type: "text", text: `${tool} was ${what}` } }] });
    }
    said.push(`${tool}: ${what}`);
  }
  let final = "Done.";
  const server = state.servers[0];
  if (server) {
    const m = prompt.match(/create task (.+?) in ([A-Za-z0-9]+)/);
    const [name, args] = m ? ["create_task", { project: m[2], title: m[1] }] : ["get_overview", {}];
    const callId = "call_hersir_1";
    // HT-107 QA: Antigravity loads a server's tools only when it is named in eagerMcpServers; else through call_mcp_tool
    const lazy = agy && (agyLazy || !(record.eager || []).includes(server.name));
    const title = lazy ? "call_mcp_tool" : habits.name(name);
    const input = habits.useTool ? { tool_name: `${server.name}__${name}`, tool_input: args }
      : lazy ? { ServerName: server.name, ToolName: name, Arguments: args } : args;
    update({ sessionUpdate: "tool_call", toolCallId: callId, title, kind: "other", status: "pending", rawInput: input });
    const opts = permissionOptions(false);
    const response = await askHersir({ sessionId: state.session, toolCall: { toolCallId: callId, title, kind: "other", rawInput: input }, options: opts });
    record.answers.push({ tool: title, line: JSON.stringify(response) });
    if (state.cancelled) return reply(id, { stopReason: "cancelled" });
    if (!picked(response, opts).startsWith("allowed")) {
      update({ sessionUpdate: "tool_call_update", toolCallId: callId, status: "failed" });
      return fail(id, -32603, "Hersir's tool was not allowed");
    }
    update({ sessionUpdate: "tool_call_update", toolCallId: callId, status: "in_progress" });
    const res = await server.rpc("tools/call", { name, arguments: args });
    const result = res.result || { content: [{ type: "text", text: "no answer" }], isError: true };
    const text = (result.content && result.content[0] && result.content[0].text) || "";
    update({ sessionUpdate: "tool_call_update", toolCallId: callId, status: result.isError ? "failed" : "completed",
             content: [{ type: "content", content: { type: "text", text } }], rawOutput: result });
    let ident = null;
    try { ident = JSON.parse(text).task.identifier; } catch { /* not a card */ }
    final = ident ? `Done: ${ident}.` : "Here is the overview.";
  }
  if (said.length) final = said.join("\n") + "\n\n" + final;
  if (/HERSIR_RESULT/.test(prompt)) {
    final += `\n\nHERSIR_RESULT: ${JSON.stringify({ outcome: "ready_for_testing", summary: "Done by the fake ACP CLI.", issues: [] })}`;
  }
  const held = prompt.match(/FAKE_CONTEXT (\d+)/);
  if (held) {
    const window = prompt.match(/FAKE_WINDOW (\d+)/);
    update({ sessionUpdate: "usage_update", used: Number(held[1]), size: window ? Number(window[1]) : 200000, cost: { amount: 0.01, currency: "USD" } });
  }
  say("msg_2", final);
  keep(state.session, { prompt, answer: final });
  const usage = { inputTokens: 1000, outputTokens: 100, totalTokens: 1100 };
  // HT-107 QA: Antigravity gives the answer's tokens in its _meta (turnUsage), not in ACP's usage
  reply(id, agy ? { stopReason: "end_turn", _meta: { antigravity: { turnUsage: usage } } } : { stopReason: "end_turn", usage });
}

async function handle(m) {
  // A response to one of the fake's own questions
  if (m.method === undefined && asked.has(m.id)) {
    const resolve = asked.get(m.id);
    asked.delete(m.id);
    return resolve(m);
  }
  if (m.method === undefined) return;
  if (m.id === undefined) {
    record.requests.push({ method: m.method, params: m.params });
    if (m.method === "session/cancel") {
      state.cancelled = true;
      for (const [id, resolve] of asked) { asked.delete(id); resolve({ result: { outcome: { outcome: "cancelled" } } }); }
      if (state.onCancel) state.onCancel();
    }
    return;
  }
  const { id, method, params = {} } = m;
  record.requests.push({ method, params });
  switch (method) {
    case "initialize": {
      const sessionCapabilities = {};
      for (const k of ["resume", "close", "delete", "systemPrompt", "additionalDirectories"]) if (habits[k]) sessionCapabilities[k] = {};
      return reply(id, {
        protocolVersion: 1,
        agentCapabilities: { loadSession: habits.load, promptCapabilities: { image: false, audio: false, embeddedContext: true },
                             mcpCapabilities: { http: false, sse: false }, sessionCapabilities,
                             ...(agy ? { _meta: { antigravity: { systemPrompt: { append: true }, tier: { name: "<plan>", id: "free-tier" },
                                                                 autoReview: false, turnUsage: true } } } : {}) },
        authMethods: agy ? [{ id: "oauth-personal", name: "Log in with Google" }, { id: "gemini-api-key", name: "Use Gemini API key" },
                            { id: "agent-platform", name: "Agent Platform" }] : habits.auth || [],
        // HT-104 QA: FAKE_GROK_AGENT_INFO=<version> answers as a Grok Build that gives ACP's agentInfo (2.x), without _meta's version
        ...(habits.grok && process.env.FAKE_GROK_AGENT_INFO
          ? { agentInfo: { name: "grok", title: "Grok Build", version: process.env.FAKE_GROK_AGENT_INFO }, _meta: { defaultAuthMethodId: "cached_token" } }
          : habits.grok ? { _meta: { agentVersion: "1.0.112", defaultAuthMethodId: "cached_token" } }
          : agy ? { agentInfo: { name: "Antigravity ACP Server", version: "1.5.32" } }
          : { agentInfo: { name: kind || "fake-acp", title: "Fake ACP", version: "0.0.1" } }),
      });
    }
    case "authenticate":
      return reply(id, {});
    case "session/new": {
      if (notLoggedIn) return fail(id, -32000, notLoggedInMessage);
      state.newSession = true;
      if (params.systemPrompt) {
        state.systemPrompt = params.systemPrompt;
        record.instructions = "system prompt";
      }
      agyMeta(params);
      await startServers(params.mcpServers);
      const all = sessions();
      const session = `fake-acp-${Object.keys(all).length + 1}-${process.pid}`;
      return opened(id, params, session);
    }
    case "session/load":
    case "session/resume": {
      if (notLoggedIn) return fail(id, -32000, notLoggedInMessage);
      const can = method === "session/load" ? habits.load : habits.resume;
      if (!can) return fail(id, -32601, `Method not found: ${method}`);
      const known = sessions()[params.sessionId];
      if (lostSession || !known || known.lost) return fail(id, -32002, "Session not found");
      state.session = params.sessionId;
      agyMeta(params);
      await startServers(params.mcpServers);
      if (method === "session/load") {
        for (const [i, t] of known.turns.entries()) {
          update({ sessionUpdate: "user_message_chunk", content: { type: "text", text: t.prompt } });
          update({ sessionUpdate: "agent_message_chunk", messageId: `old_${i}`, content: { type: "text", text: t.answer } });
        }
      }
      record.session = params.sessionId;
      return reply(id, { configOptions: options() });
    }
    case "session/set_config_option": {
      const o = options().find((x) => x.id === params.configId);
      if (!o || !o.options.some((v) => v.value === params.value)) return fail(id, -32602, `Invalid value for ${params.configId}: ${params.value}`);
      if (o.category === "model") state.model = params.value; else state.effort = params.value;
      return reply(id, { configOptions: options() });
    }
    case "session/prompt":
      return answer(id, params);
    case "session/close":
    case "session/delete": {
      const k = method === "session/close" ? "close" : "delete";
      if (!habits[k]) return fail(id, -32601, `Method not found: ${method}`);
      if (k === "delete") {
        const all = sessions();
        delete all[params.sessionId];
        try { fs.writeFileSync(sessionsFile, JSON.stringify(all)); } catch { /* kept */ }
      }
      return reply(id, {});
    }
    default:
      return fail(id, -32601, `Method not found: ${method}`);
  }
}

// What fails as the session opens, from the environment
const notLoggedIn = process.env.FAKE_NOT_LOGGED_IN === "1";
// HT-105 QA: Muse Code's own words for it
const notLoggedInMessage = habits.muse ? "log in to Muse before opening a session" : "Authentication required";
const lostSession = process.env.FAKE_LOST_SESSION === "1";
let pending = Promise.resolve();
log("argv: " + argv.join(" "));
const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on("line", (line) => {
  log("read: " + line);
  let m;
  try { m = JSON.parse(line); } catch { log("not JSON: " + line); return; }
  // A response to a question, or session/cancel, never waits behind the answer under way
  if (m.method === undefined || m.id === undefined) { handle(m); return; }
  pending = pending.then(() => handle(m)).catch((e) => log("failed: " + (e && e.stack || e)));
});
rl.on("close", () => {
  // nothing can answer any more: what waits for an answer counts as cancelled
  state.cancelled = true;
  for (const [id, resolve] of asked) { asked.delete(id); resolve({ result: { outcome: { outcome: "cancelled" } } }); }
  if (state.onCancel) state.onCancel();
  pending.then(endServers).then(() => {
    try { fs.appendFileSync(path.join(dir, "fake-acp-calls.jsonl"), JSON.stringify(record) + "\n"); } catch (e) { log("couldn't record: " + e); }
    log("stdin closed");
    end(0);
  });
});
