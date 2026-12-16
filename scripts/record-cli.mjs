#!/usr/bin/env node
// HT-101: records one real turn of a coding CLI that speaks ACP (docs/research/every-coding-cli.md, 7.7), for the tests to replay
// through Hersir's ACP wire (`wires::acp::replay`):
//
//   node scripts/record-cli.mjs <kind> [--only initialize] [--scratch-home] -- <command…>
//
//   node scripts/record-cli.mjs opencode -- opencode acp
//   node scripts/record-cli.mjs grok -- grok agent stdio
//   node scripts/record-cli.mjs opencode --only initialize --scratch-home -- opencode acp
//
// It starts <command…> in a fresh folder of its own (with one file, hello.txt), and says what Hersir's wire says, with the same
// request ids: `initialize` (1), `session/new` (3) without MCP servers, and `session/prompt` (8) with "Say hi, then list this
// folder". A question whether a tool may run is answered with its allow_once option (listing a folder changes nothing). When the
// prompt is answered, stdin closes. `--only initialize` stops after `initialize`, which needs no login.
//
// Every line both ways goes to crates/gizai-agents/tests/fixtures/<kind>-<version>.jsonl (with `--only initialize`:
// <kind>-<version>-initialize.jsonl), the version from the CLI's `agentInfo`, else its `_meta.agentVersion` (Grok Build 1.x
// has no `agentInfo`), as Hersir's wire reads it (`wires::acp::agent_version`): first a header line
// {"recording": "acp", kind, version, command, only, prompt, recorded}, then one line per message, {"sent": …} for what Hersir's
// side wrote and {"got": …} for what the CLI wrote. Before it is saved: your home folder becomes "~", the turn's folder "<cwd>",
// email addresses "<email>", and what looks like a key or a token (sk-…, xai-…, gh?_…, a JWT, a long run of letters and digits,
// and every value of a field named like a token, key, secret or password) "<token>". Read the file before you commit it.
//
// It runs with your own login and costs one small turn: Jefsev runs it once per CLI; an agent never does (only `--only
// initialize` with `--scratch-home`). `--scratch-home` sets HOME, USERPROFILE, the XDG_* folders, CLAUDE_CONFIG_DIR, CODEX_HOME,
// GROK_HOME and GEMINI_CLI_HOME to a fresh folder first, so the CLI reads and writes none of yours.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import readline from "node:readline";
import { fileURLToPath } from "node:url";

const PROMPT = "Say hi, then list this folder";
const ID = { initialize: 1, new: 3, prompt: 8 };

function usage(why) {
  if (why) process.stderr.write(`${why}\n`);
  process.stderr.write("usage: node scripts/record-cli.mjs <kind> [--only initialize] [--scratch-home] -- <command…>\n");
  process.exit(2);
}

const args = process.argv.slice(2);
const dash = args.indexOf("--");
if (dash < 1 || dash === args.length - 1) usage();
const [kind, ...opts] = args.slice(0, dash);
const command = args.slice(dash + 1);
if (!/^[a-z0-9_-]+$/.test(kind)) usage(`a kind is lower case letters, digits, - or _, not ${kind}`);
let only = null;
let scratchHome = false;
for (let i = 0; i < opts.length; i++) {
  if (opts[i] === "--only" && opts[i + 1] === "initialize") { only = "initialize"; i++; }
  else if (opts[i] === "--scratch-home") scratchHome = true;
  else usage(`unknown option ${opts[i]}`);
}

const here = path.dirname(fileURLToPath(import.meta.url));
const fixtures = path.join(here, "..", "crates", "gizai-agents", "tests", "fixtures");
const home = os.homedir();
const work = fs.mkdtempSync(path.join(os.tmpdir(), "record-cli-"));
const cwd = path.join(work, "folder");
fs.mkdirSync(cwd);
fs.writeFileSync(path.join(cwd, "hello.txt"), "Hello from Hersir's recording.\n");

const env = { ...process.env };
if (scratchHome) {
  const h = path.join(work, "home");
  for (const d of ["", ".config", ".local/share", ".local/state", ".cache", ".claude", ".codex", ".grok", ".gemini"]) {
    fs.mkdirSync(path.join(h, d), { recursive: true });
  }
  Object.assign(env, {
    HOME: h, USERPROFILE: h, XDG_CONFIG_HOME: path.join(h, ".config"), XDG_DATA_HOME: path.join(h, ".local/share"),
    XDG_STATE_HOME: path.join(h, ".local/state"), XDG_CACHE_HOME: path.join(h, ".cache"), CLAUDE_CONFIG_DIR: path.join(h, ".claude"),
    CODEX_HOME: path.join(h, ".codex"), GROK_HOME: path.join(h, ".grok"), GEMINI_CLI_HOME: path.join(h, ".gemini"),
  });
}

// ---- cutting out what is yours ----

const SECRET_FIELD = /token|secret|password|passwd|api_?key|apikey|credential|cookie|authorization/i;
const TOKENS = [
  /\b(sk|xai|pk|rk)-[A-Za-z0-9_-]{8,}/g,
  /\bgh[opusr]_[A-Za-z0-9]{16,}/g,
  /\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}/g,
  /\b(?=[A-Za-z0-9+/_-]*\d)(?=[A-Za-z0-9+/_-]*[A-Za-z])[A-Za-z0-9+/_-]{40,}={0,2}/g,
];
const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
// the turn's folder before the folder it is in, and both before your home folder
const places = [[fs.realpathSync(cwd), "<cwd>"], [cwd, "<cwd>"], [fs.realpathSync(work), "<cwd>/.."], [work, "<cwd>/.."], ...(home ? [[home, "~"]] : [])]
  .filter(([p]) => p && p.length > 1)
  .flatMap(([p, to]) => [[p, to], [p.replace(/\\/g, "/"), to], [p.replace(/\\/g, "\\\\"), to]]);

function cutText(s) {
  let t = s;
  for (const [p, to] of places) t = t.replace(new RegExp(escape(p), "g"), to);
  t = t.replace(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g, "<email>");
  for (const re of TOKENS) t = t.replace(re, "<token>");
  return t;
}

function cut(v, key = "") {
  if (typeof v === "string") return SECRET_FIELD.test(key) && v ? "<token>" : cutText(v);
  if (Array.isArray(v)) return v.map((x) => cut(x, key));
  if (v && typeof v === "object") {
    // an environment variable as ACP gives one: {name, value}
    if (typeof v.name === "string" && "value" in v && SECRET_FIELD.test(v.name)) return { ...v, value: "<token>" };
    return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, cut(x, k)]));
  }
  return v;
}

// ---- the conversation ----

const lines = [];
const header = { recording: "acp", kind, version: "unknown", command: [path.basename(command[0]), ...command.slice(1)], only, prompt: only ? null : PROMPT,
                 recorded: new Date().toISOString().slice(0, 10) };
const child = spawn(command[0], command.slice(1), { cwd, env, stdio: ["pipe", "pipe", "pipe"], shell: process.platform === "win32" });
child.stderr.on("data", (d) => process.stderr.write(`[${kind}] ${d}`));
child.on("error", (e) => { process.stderr.write(`couldn't start ${command[0]}: ${e.message}\n`); process.exit(1); });

const send = (msg) => {
  lines.push({ sent: msg });
  child.stdin.write(JSON.stringify(msg) + "\n");
};
const request = (id, method, params) => send({ jsonrpc: "2.0", id, method, params });

let finished = false;
function finish(code, why) {
  if (finished) return;
  finished = true;
  if (why) process.stderr.write(`${why}\n`);
  try { child.stdin.end(); } catch { /* gone */ }
  const save = () => {
    if (code === 0) {
      const name = `${kind}-${String(header.version).replace(/[^A-Za-z0-9._-]/g, "_")}${only ? "-initialize" : ""}.jsonl`;
      const file = path.join(fixtures, name);
      const body = [header, ...lines].map((l) => JSON.stringify(cut(l))).join("\n") + "\n";
      fs.writeFileSync(file, body);
      process.stdout.write(`saved ${lines.length} lines to ${path.relative(process.cwd(), file)}: read it before you commit it\n`);
    }
    try { fs.rmSync(work, { recursive: true, force: true }); } catch { /* left */ }
    process.exit(code);
  };
  // the CLI gets 5 s to end once its stdin is closed
  const t = setTimeout(() => { try { child.kill(); } catch { /* gone */ } save(); }, 5000);
  child.on("exit", () => { clearTimeout(t); save(); });
  if (child.exitCode !== null) { clearTimeout(t); save(); }
}

const limit = setTimeout(() => finish(1, `no answer from ${command[0]} in time`), only ? 60_000 : 300_000);
limit.unref();

readline.createInterface({ input: child.stdout, crlfDelay: Infinity }).on("line", (line) => {
  let m;
  try { m = JSON.parse(line); } catch { lines.push({ got_text: line }); return; }
  lines.push({ got: m });
  if (m.method === "session/request_permission" && m.id !== undefined) {
    const o = (m.params?.options || []).find((x) => x.kind === "allow_once");
    return send({ jsonrpc: "2.0", id: m.id, result: { outcome: o ? { outcome: "selected", optionId: o.optionId } : { outcome: "cancelled" } } });
  }
  if (m.method !== undefined && m.id !== undefined) {
    return send({ jsonrpc: "2.0", id: m.id, error: { code: -32601, message: `Hersir doesn't take ${m.method}` } });
  }
  if (m.method !== undefined) return;
  if (m.error) return finish(1, `${command[0]} answered request ${m.id} with an error: ${JSON.stringify(m.error)}`);
  if (m.id === ID.initialize) {
    header.version = [m.result?.agentInfo?.version, m.result?._meta?.agentVersion]
      .map((v) => (typeof v === "string" ? v.trim() : "")).find((v) => v) || "unknown";
    if (only) return finish(0);
    return request(ID.new, "session/new", { cwd, mcpServers: [] });
  }
  if (m.id === ID.new) {
    return request(ID.prompt, "session/prompt", { sessionId: m.result.sessionId, prompt: [{ type: "text", text: PROMPT }] });
  }
  if (m.id === ID.prompt) return finish(0);
});
child.on("exit", (code) => { if (!finished) finish(1, `${command[0]} exited (${code}) before the turn was done`); });

request(ID.initialize, "initialize", {
  protocolVersion: 1,
  clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false },
  clientInfo: { name: "hersir", title: "Hersir", version: "record-cli" },
});
