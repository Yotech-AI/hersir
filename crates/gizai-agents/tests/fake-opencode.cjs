// HT-103 QA: stands in for OpenCode's own program (`opencode`), which Hersir starts with arguments of its own (the entry's are
// left out). It runs with node on every system: a test starts it through a wrapper named opencode (a shell script; on Windows
// opencode.cmd), so Hersir starts `<wrapper> acp` as it starts the real one.
//
// Each start appends {argv, config} to fake-opencode-starts.jsonl in FAKE_ACP_DIR (else the system's temp folder): its
// arguments, and OPENCODE_CONFIG_CONTENT (null when not set). Then, by its arguments:
// - `acp`: the fake ACP CLI (fake-acp.cjs) with OpenCode's habits (FAKE_KIND=opencode);
// - `auth list …`: prints FAKE_AUTH_LIST, else `[]` (as OpenCode 2.5.1 does in a home without a login), and exits 0;
// - `--version …`: prints 2.5.1;
// - anything else: says so on stderr and exits 2.
"use strict";
const fs = require("fs");
const os = require("os");
const path = require("path");

const argv = process.argv.slice(2);
const dir = process.env.FAKE_ACP_DIR || os.tmpdir();
fs.appendFileSync(path.join(dir, "fake-opencode-starts.jsonl"),
  JSON.stringify({ argv, config: process.env.OPENCODE_CONFIG_CONTENT === undefined ? null : process.env.OPENCODE_CONFIG_CONTENT }) + "\n");

if (argv[0] === "acp") {
  process.env.FAKE_KIND = "opencode";
  require("./fake-acp.cjs");
} else if (argv[0] === "auth" && argv[1] === "list") {
  process.stdout.write((process.env.FAKE_AUTH_LIST || "[]") + "\n", () => process.exit(0));
} else if (argv[0] === "--version") {
  process.stdout.write("2.5.1\n", () => process.exit(0));
} else {
  process.stderr.write(`fake-opencode: not a command it knows: ${argv.join(" ")}\n`, () => process.exit(2));
}
