// HT-16: stands in for `claude -p --input-format stream-json --permission-prompt-tool stdio` (`ClaudeArgs::permission_prompt`):
// a run that asks before a tool runs and reads the answers on stdin. fake-claude.sh hands such a run to this script; it
// runs with node on every system.
// - stdin's first line must be the prompt as one stream-json user message
//   ({"type":"user","message":{"role":"user","content":[{"type":"text","text":…}]}}), else it exits 1.
// - It prints the init line, then for each tool it asks for: the assistant's tool_use and a control_request with subtype
//   can_use_tool (request id fake-ask-<n>, the tool, its input, its permission_suggestions), and waits for the answer line.
//   The tools: one per prompt line "FAKE_ASK <tool>", in order; none: Write. Write's input writes fake-ask.txt in its
//   working folder; Bash's runs `npm test` (it doesn't run).
// - The answer must be a control_response for that request id (else it exits 1; stdin closed before it: exit 1, "stdin
//   closed before the answer to fake-ask-<n>" on stderr). Allow: the tool runs with updatedInput (Write writes its file)
//   and its result is a success. Deny: its result is an error with the answer's message, and the result line's
//   permission_denials lists it.
// - Each answer goes to stderr as it came ("answer: <line>"), and the last text and the result line say for each tool
//   "<tool>: allowed", "<tool>: allowed always" (updatedPermissions are its own suggestions, unchanged), "<tool>: allowed
//   with other permissions" (they aren't), "<tool>: denied (<message>)"; " with other input" when updatedInput isn't the
//   input it asked with.
// - After the result line it waits for stdin to close, as Claude Code waits for the next message, writes "stdin closed" to
//   stderr and exits 0. A line after the result goes to stderr ("after the result: <line>").
// Its arguments go to stderr first ("argv: …").
// HT-19: a card's run on your own setup reaches it through fake-claude.sh only with a "FAKE_ASK <tool>" line, its first
// stdin line in FAKE_FIRST_LINE. A "FAKE_ASK_DONE" line ends its last text with a HERSIR_RESULT line (ready_for_testing,
// what each tool was told as the summary).
const fs = require("fs");
const path = require("path");
const readline = require("readline");

const argv = process.argv.slice(2);
const after = (flag) => { const i = argv.indexOf(flag); return i >= 0 ? argv[i + 1] : undefined; };
const session = after("--session-id") || after("--resume") || "fake-session";
const out = (o) => process.stdout.write(JSON.stringify(o) + "\n");
const log = (s) => process.stderr.write(s + "\n");
// Exits once what was written is out (pipes are asynchronous on macOS and Windows).
const end = (code) => process.stdout.write("", () => process.stderr.write("", () => process.exit(code)));

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
const lines = rl[Symbol.asyncIterator]();
// HT-19: fake-claude.sh read the first line already (a card's run on your own setup) and hands it over in FAKE_FIRST_LINE.
let handed = process.env.FAKE_FIRST_LINE;
const next = async () => {
  if (handed !== undefined) { const l = handed; handed = undefined; return l; }
  const r = await lines.next();
  return r.done ? null : r.value;
};

/** JSON with its keys sorted, so two values compare as JSON, whatever order their keys came in. */
const canon = (v) => JSON.stringify(v, (_, x) => (x && typeof x === "object" && !Array.isArray(x)
  ? Object.fromEntries(Object.keys(x).sort().map((k) => [k, x[k]])) : x));

function inputOf(tool) {
  if (tool === "Write") return { file_path: path.join(process.cwd(), "fake-ask.txt"), content: "Written after the answer.\n" };
  if (tool === "Bash") return { command: "npm test", description: "Run the tests" };
  return { note: `the fake asks for ${tool}` };
}

function suggestionsOf(tool) {
  if (tool === "Write") {
    return [
      { type: "addRules", rules: [{ toolName: "Write", ruleContent: `/${process.cwd().replace(/\\/g, "/")}/**` }], behavior: "allow", destination: "session" },
      { type: "setMode", mode: "acceptEdits", destination: "session" },
    ];
  }
  const rule = tool === "Bash" ? { toolName: "Bash", ruleContent: "npm test:*" } : { toolName: tool };
  return [{ type: "addRules", rules: [rule], behavior: "allow", destination: "localSettings" }];
}

const toolResult = (id, content, isError) =>
  ({ type: "user", message: { role: "user", content: [{ type: "tool_result", tool_use_id: id, content, is_error: isError }] }, session_id: session });

(async () => {
  log("argv: " + argv.join(" "));
  const first = await next();
  if (first === null) { log("stdin closed before the prompt"); return end(1); }
  let msg;
  try { msg = JSON.parse(first); } catch { log("not a stream-json line: " + first); return end(1); }
  const content = msg && msg.message && msg.message.content;
  if (!Array.isArray(content) || msg.type !== "user" || msg.message.role !== "user") { log("not a user message: " + first); return end(1); }
  const prompt = content.filter((c) => c.type === "text").map((c) => c.text).join("\n");
  log("prompt: " + JSON.stringify(prompt));
  out({ type: "system", subtype: "init", session_id: session, model: "claude-fake", cwd: process.cwd(), tools: ["Bash", "Read", "Write"],
        mcp_servers: [], permissionMode: after("--permission-mode") || "default" });

  const tools = [...prompt.matchAll(/^FAKE_ASK (\S+)\s*$/gm)].map((m) => m[1]);
  if (!tools.length) tools.push("Write");
  const said = [];
  const denials = [];
  for (const [i, tool] of tools.entries()) {
    const id = `toolu_fake_${i + 1}`;
    const requestId = `fake-ask-${i + 1}`;
    const input = inputOf(tool);
    const suggestions = suggestionsOf(tool);
    out({ type: "assistant", message: { id: `msg_fake_${i + 1}`, type: "message", role: "assistant", model: "claude-fake",
          content: [{ type: "tool_use", id, name: tool, input }] }, session_id: session });
    out({ type: "control_request", request_id: requestId,
          request: { subtype: "can_use_tool", tool_name: tool, input, permission_suggestions: suggestions, tool_use_id: id } });
    const line = await next();
    if (line === null) { log(`stdin closed before the answer to ${requestId}`); return end(1); }
    log("answer: " + line);
    let a;
    try { a = JSON.parse(line); } catch { log("not JSON: " + line); return end(1); }
    const r = (a && a.response) || {};
    if (a.type !== "control_response" || r.subtype !== "success" || r.request_id !== requestId) {
      log(`not the answer to ${requestId}: ${line}`);
      return end(1);
    }
    const res = r.response || {};
    if (res.behavior === "allow") {
      const used = res.updatedInput || input;
      if (tool === "Write" && used.file_path) fs.writeFileSync(used.file_path, used.content || "");
      out(toolResult(id, tool === "Write" ? `File created successfully at: ${used.file_path}` : "ok", false));
      const perms = res.updatedPermissions === undefined ? "" : canon(res.updatedPermissions) === canon(suggestions) ? " always" : " with other permissions";
      said.push(`${tool}: allowed${perms}${canon(used) === canon(input) ? "" : " with other input"}`);
    } else if (res.behavior === "deny") {
      out(toolResult(id, res.message || "", true));
      denials.push({ tool_name: tool, tool_use_id: id, tool_input: input });
      said.push(`${tool}: denied (${res.message || ""})`);
    } else {
      log("no behavior in " + line);
      return end(1);
    }
  }
  // HT-19: with a "FAKE_ASK_DONE" line the agent ends with its result line, what it was told as the summary
  const done = /^FAKE_ASK_DONE\s*$/m.test(prompt)
    ? `\n\nHERSIR_RESULT: ${JSON.stringify({ outcome: "ready_for_testing", summary: said.join("; "), issues: [] })}` : "";
  const text = said.join("\n") + done;
  out({ type: "assistant", message: { id: "msg_fake_done", type: "message", role: "assistant", model: "claude-fake",
        content: [{ type: "text", text }] }, session_id: session });
  out({ type: "result", subtype: "success", is_error: false, result: text, session_id: session, num_turns: tools.length + 1,
        total_cost_usd: 0.01, usage: { input_tokens: 10, output_tokens: 5 }, permission_denials: denials });
  // Claude Code reading stream-json waits for the next message, and ends when stdin closes.
  for (let l = await next(); l !== null; l = await next()) log("after the result: " + l);
  log("stdin closed");
  end(0);
})();
