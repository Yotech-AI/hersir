// HT-104 QA: scripts/record-cli.mjs names a recording by the CLI's version: ACP's agentInfo.version, else Grok Build 1.x's
// initialize `_meta.agentVersion` (1.x has no agentInfo), so a 1.x recording is grok-1.0.112, not grok-unknown.
// It runs a copy of the script in a scratch folder (it writes its recording next to itself, in crates/gizai-agents/tests/fixtures),
// with `--only initialize --scratch-home` against the node fake (crates/gizai-agents/tests/fake-acp.cjs): no login, no turn.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";

const here = path.dirname(fileURLToPath(import.meta.url));
const FAKE = path.join(here, "..", "crates", "gizai-agents", "tests", "fake-acp.cjs");
const scratch = [];

afterEach(() => {
  for (const d of scratch.splice(0)) fs.rmSync(d, { recursive: true, force: true });
});

/** Records `initialize` of the fake with `env`, as `kind`; the files it saved. */
function record(kind, env) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "record-cli-test-"));
  scratch.push(root);
  const fixtures = path.join(root, "crates", "gizai-agents", "tests", "fixtures");
  fs.mkdirSync(fixtures, { recursive: true });
  fs.mkdirSync(path.join(root, "scripts"));
  const script = path.join(root, "scripts", "record-cli.mjs");
  fs.copyFileSync(path.join(here, "record-cli.mjs"), script);
  const r = spawnSync(process.execPath, [script, kind, "--only", "initialize", "--scratch-home", "--", process.execPath, FAKE, "agent", "stdio"], {
    env: { ...process.env, FAKE_ACP_DIR: root, ...env }, encoding: "utf8", timeout: 60_000,
  });
  expect(r.status, `${r.stdout}\n${r.stderr}`).toBe(0);
  return Object.fromEntries(fs.readdirSync(fixtures).map((f) => [f, fs.readFileSync(path.join(fixtures, f), "utf8")]));
}

describe("record-cli names a recording by the CLI's version", () => {
  it("Grok Build 1.x: from initialize's _meta.agentVersion", () => {
    const saved = record("grok", { FAKE_KIND: "grok" });
    expect(Object.keys(saved)).toEqual(["grok-1.0.112-initialize.jsonl"]);
    const header = JSON.parse(saved["grok-1.0.112-initialize.jsonl"].split("\n")[0]);
    expect(header).toMatchObject({ recording: "acp", kind: "grok", version: "1.0.112", only: "initialize" });
  });

  it("a CLI with ACP's agentInfo: its version first", () => {
    expect(Object.keys(record("grok", { FAKE_KIND: "grok", FAKE_GROK_AGENT_INFO: "2.0.21" }))).toEqual(["grok-2.0.21-initialize.jsonl"]);
    expect(Object.keys(record("fake", { FAKE_KIND: "" }))).toEqual(["fake-0.0.1-initialize.jsonl"]);
  });
});
