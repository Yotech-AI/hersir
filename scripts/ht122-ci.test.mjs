// HT-122 QA: CI runs less and waits less. Tests for what decides it:
// - scripts/ci-result.mjs, CI's last check (CI result): green only when every job passed or was skipped on purpose;
// - scripts/docs-only.mjs, in a small git repository: docs, design, site, root Markdown and the scripts' tests are docs
//   only, unless a Rust file names them; src/, a crate's Markdown and anything else run Rust;
// - scripts/tested-on-main.mjs against a stand-in gh: wait finds CI's push run on main and waits for it to end, job reads
//   one system's result there;
// - ci.yml as it is: a pull request into main has no macos-15, Rust's cache saves only on main, CI result needs every
//   job, cargo runs only when Rust does; and its two steps that decide (What to test, What runs here) run with bash
//   against stand-ins for git and node, as GitHub runs them;
// - install.yml's update from 0.16.0 runs once per system.
// The steps and gh's stand-in are shell scripts: not on Windows.
import { spawnSync } from "node:child_process";
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const unix = process.platform !== "win32";
const scratch = realpathSync(mkdtempSync(join(tmpdir(), "ht122-ci-")));
afterAll(() => rmSync(scratch, { recursive: true, force: true }));

const read = (path) => readFileSync(join(ROOT, path), "utf8");
const script = (name) => join(ROOT, "scripts", name);
let dirs = 0;
const fresh = (name) => {
  const dir = join(scratch, `${name}-${++dirs}`);
  mkdirSync(dir, { recursive: true });
  return dir;
};

function node(args, { cwd = ROOT, env = {} } = {}) {
  const r = spawnSync(process.execPath, args, { cwd, encoding: "utf8", env: { ...process.env, ...env } });
  return { code: r.status, out: r.stdout, err: r.stderr };
}

// ---- CI result ----

const ok = (outputs = {}) => ({ result: "success", outputs });
const NEEDS_GREEN = {
  plan: ok({ test: "true", rust: "true" }),
  test: ok(),
  "aur-changes": ok({ changed: "false" }),
  arch: { result: "skipped", outputs: {} },
  "homebrew-changes": ok({ changed: "false" }),
  homebrew: { result: "skipped", outputs: {} },
  "scoop-changes": ok({ changed: "false" }),
  scoop: { result: "skipped", outputs: {} },
};
const ciResult = (needs) => node([script("ci-result.mjs")], { env: { NEEDS: typeof needs === "string" ? needs : JSON.stringify(needs) } });

describe("ci-result.mjs: CI result is green only when every job passed or was skipped on purpose", () => {
  it("is green when every job passed and the package jobs skipped as their files didn't change", () => {
    const r = ciResult(NEEDS_GREEN);
    expect(r.code).toBe(0);
    expect(r.out).toContain("Arch Linux (hersir-bin): skipped, as AUR package changed? says its files didn't change");
    expect(r.out).toContain("CI result: green.");
  });

  it("is green when the package jobs ran and passed", () => {
    const r = ciResult({ ...NEEDS_GREEN, "aur-changes": ok({ changed: "true" }), arch: ok() });
    expect(r.code).toBe(0);
  });

  it.each([
    ["failure", "failed"],
    ["cancelled", "was cancelled"],
    ["skipped", "was skipped"],
  ])("is red when the systems' jobs ended %s", (result, words) => {
    const r = ciResult({ ...NEEDS_GREEN, test: { result, outputs: {} } });
    expect(r.code).toBe(1);
    expect(r.out).toContain(`NOT  ubuntu-24.04, macos-15 and windows-latest: ${words}`);
    expect(r.out).toContain("CI result: red, as one job didn't pass.");
  });

  it("is red when What to test failed, and names every job that didn't pass", () => {
    const r = ciResult({ ...NEEDS_GREEN, plan: { result: "failure", outputs: {} }, test: { result: "skipped", outputs: {} } });
    expect(r.code).toBe(1);
    expect(r.out).toContain("What to test: failed");
    expect(r.out).toContain("CI result: red, as 2 jobs didn't pass.");
  });

  it("is red when a package job skipped though its files changed, or its changed? job didn't pass", () => {
    expect(ciResult({ ...NEEDS_GREEN, "aur-changes": ok({ changed: "true" }) }).code).toBe(1);
    expect(ciResult({ ...NEEDS_GREEN, "homebrew-changes": { result: "failure", outputs: {} } }).code).toBe(1);
    expect(ciResult({ ...NEEDS_GREEN, "scoop-changes": { result: "cancelled", outputs: {} } }).code).toBe(1);
    expect(ciResult({ ...NEEDS_GREEN, scoop: { result: "failure", outputs: {} } }).code).toBe(1);
  });

  it("says it can't tell (exit 2) without a needs context", () => {
    for (const bad of ["", "not json", "[]", "{}", "null"]) expect(ciResult(bad).code, bad).toBe(2);
  });
});

// ---- Docs only ----

function git(dir, ...args) {
  const r = spawnSync("git", args, { cwd: dir, encoding: "utf8" });
  if (r.status !== 0) throw new Error(`git ${args.join(" ")}: ${r.stderr}`);
  return r.stdout.trim();
}

function write(dir, files) {
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
}

// A repository with main, where Rust reads docs/features/chief.md (as include_str!), docs/agent-tools.md (as
// "/../docs/…") and README.md (from its crate, "../../../README.md"); then a branch "pr" that changes `files`.
function docsRepo(files) {
  const dir = fresh("docs-only");
  git(dir, "init", "-q", "-b", "main");
  git(dir, "config", "user.email", "t@t");
  git(dir, "config", "user.name", "t");
  write(dir, {
    "README.md": "# Hersir\n",
    "AGENTS.md": "# Rules\n",
    "docs/features/chief.md": "# Chief\n",
    "docs/agent-tools.md": "# Tools\n",
    "docs/RELEASING.md": "# Releasing\n",
    "crates/gizai-agents/tests/it/prompt_test.rs": 'const CHIEF: &str = include_str!("../../../../docs/features/chief.md");\n',
    "crates/gizai-agents/README.md": "# Agents\n",
    "src-tauri/tests/it/tools_test.rs": 'let t = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/agent-tools.md"));\n',
    "src-tauri/tests/it/notes_test.rs": 'let r = include_str!("../../../README.md");\n',
    "src/api.ts": "export {};\n",
    "scripts/x.test.mjs": "// x\n",
    "scripts/x.mjs": "// x\n",
  });
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "main");
  git(dir, "checkout", "-q", "-b", "pr");
  write(dir, files);
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "pr");
  return dir;
}

const docsOnly = (files) => node([script("docs-only.mjs"), "main", "pr"], { cwd: docsRepo(files) });

describe.runIf(unix)("docs-only.mjs: a pull request that changes only what no Rust code reads skips Rust", () => {
  it("is docs only for docs, design, the site, Markdown at the root and the scripts' tests", () => {
    const r = docsOnly({
      "docs/RELEASING.md": "# Releasing, again\n",
      "docs/new.md": "# New\n",
      "design/tokens.json": "{}\n",
      "site/index.html": "<p>\n",
      "AGENTS.md": "# Rules, again\n",
      "scripts/x.test.mjs": "// y\n",
    });
    expect(r.code, r.out + r.err).toBe(0);
    expect(r.out).toContain("Docs only: 6 files change, and no Rust code reads them.");
  });

  it.each([
    ["docs/features/chief.md", "crates/gizai-agents/tests/it/prompt_test.rs"],
    ["docs/agent-tools.md", "src-tauri/tests/it/tools_test.rs"],
    ["README.md", "src-tauri/tests/it/notes_test.rs"],
  ])("runs Rust when %s changes, as %s reads it", (path, by) => {
    const r = docsOnly({ [path]: "changed\n" });
    expect(r.code).toBe(1);
    expect(r.out).toContain(`Not docs only: Rust reads ${path} (${by}).`);
  });

  it.each([
    ["src/api.ts", "the frontend: Rust tests read src/"],
    ["scripts/x.mjs", "a script"],
    ["crates/gizai-agents/README.md", "a crate's own Markdown"],
    [".github/workflows/ci.yml", "the workflow"],
  ])("runs Rust when %s changes (%s)", (path) => {
    const r = docsOnly({ "docs/new.md": "# New\n", [path]: "changed\n" });
    expect(r.code).toBe(1);
    expect(r.out).toContain(`Not docs only: ${path} changes too.`);
  });

  it("says it can't tell (exit 2) for a wrong commit or wrong arguments", () => {
    const dir = docsRepo({ "docs/new.md": "# New\n" });
    expect(node([script("docs-only.mjs"), "main", "nope"], { cwd: dir }).code).toBe(2);
    expect(node([script("docs-only.mjs"), "main"], { cwd: dir }).code).toBe(2);
    expect(node([script("docs-only.mjs"), "--x", "pr"], { cwd: dir }).code).toBe(2);
  });

  it("finds the Rust tests that read this repository's own docs, README and src/", () => {
    // What the card asks to list, as this repository has it now: a change to one of these runs Rust.
    const head = git(ROOT, "rev-parse", "HEAD");
    const reads = (path) => spawnSync("git", ["grep", "-l", "-F", "-e", `/${path}`, "-e", `"${path}`, head, "--", "crates/*.rs", "src-tauri/*.rs"], { cwd: ROOT, encoding: "utf8" }).stdout;
    expect(reads("docs/features/chief.md")).toContain("prompt_test.rs");
    expect(reads("docs/agent-tools.md")).toContain("lead_merge_test.rs");
    expect(reads("docs/backup-format.md")).toContain("docs_test.rs");
    expect(reads("docs/team-template-format.md")).toContain("templates_test.rs");
    expect(reads("src/api.ts")).toContain("ht29_pull_rows_test.rs");
  });
});

// ---- Tested on main ----

// A stand-in gh: `gh api repos/<repo>/<path>` answers with the first file of $GH_DIR/<path, / and ? and & and = as _>
// (.1.json, .2.json, … one per call, the last one again after), and fails when there is none.
const GH = `#!/bin/sh
[ "$1" = api ] || exit 9
key="$(printf '%s' "\${2#repos/$GITHUB_REPOSITORY/}" | tr '/?&=' '____')"
echo "$key" >> "$GH_DIR/calls"
n="$(grep -c "^$key\\$" "$GH_DIR/calls")"
while [ "$n" -gt 0 ]; do
  if [ -f "$GH_DIR/$key.$n.json" ]; then cat "$GH_DIR/$key.$n.json"; exit 0; fi
  n=$((n - 1))
done
echo "HTTP 404: Not Found" >&2
exit 1
`;

const SHA = "e6f80f70e6f80f70e6f80f70e6f80f70e6f80f70";
const RUNS = `actions_workflows_ci.yml_runs_event_push_branch_main_head_sha_${SHA}_per_page_10`;
const JOBS = "actions_runs_77_jobs_filter_latest_per_page_100";

function gh(answers) {
  const dir = fresh("gh");
  const bin = join(dir, "bin");
  mkdirSync(bin);
  writeFileSync(join(bin, "gh"), GH);
  chmodSync(join(bin, "gh"), 0o755);
  for (const [key, list] of Object.entries(answers)) list.forEach((v, i) => writeFileSync(join(dir, `${key}.${i + 1}.json`), JSON.stringify(v)));
  const env = {
    PATH: `${bin}:${process.env.PATH}`,
    GH_DIR: dir,
    GITHUB_REPOSITORY: "Yotech-AI/hersir",
    GITHUB_RUN_ID: "99",
    TESTED_ON_MAIN_POLL: "0",
    TESTED_ON_MAIN_FIND: "0",
    TESTED_ON_MAIN_WAIT: "1",
  };
  return {
    env,
    run: (...args) => node([script("tested-on-main.mjs"), ...args], { env }),
    calls: () => readFileSync(join(dir, "calls"), "utf8").trim().split("\n"),
  };
}

const run = (status, conclusion = null) => ({ id: 77, head_sha: SHA, event: "push", head_branch: "main", status, conclusion, html_url: "https://github.com/Yotech-AI/hersir/actions/runs/77" });
const job = (name, status, conclusion) => ({ name, status, conclusion, html_url: `https://github.com/Yotech-AI/hersir/actions/runs/77/job/${name}` });
const SYSTEMS = ["ubuntu-24.04", "macos-15", "windows-latest"];
const allJobs = (conclusion = "success") => ({ jobs: [job("What to test", "completed", "success"), ...SYSTEMS.map((s) => job(s, "completed", conclusion))] });

describe.runIf(unix)("tested-on-main.mjs wait: the release's pull request takes CI's push run on main for the same commit", () => {
  it("prints the run's id once it has ended, with each system's job", () => {
    const g = gh({ [RUNS]: [{ workflow_runs: [run("completed", "success")] }], [JOBS]: [allJobs()] });
    const r = g.run("wait", SHA, ...SYSTEMS);
    expect(r.code, r.err).toBe(0);
    expect(r.out.trim()).toBe("77");
  });

  it("waits for the push run to show up and to end, then takes it (#516's two runs started in the same second)", () => {
    const g = gh({
      [RUNS]: [{ workflow_runs: [] }, { workflow_runs: [run("queued")] }],
      actions_runs_77: [run("in_progress"), run("completed", "failure")],
      [JOBS]: [allJobs("failure")],
    });
    const r = node([script("tested-on-main.mjs"), "wait", SHA, ...SYSTEMS], { env: { ...g.env, TESTED_ON_MAIN_FIND: "60" } });
    // it ended, whatever its result: each system's job reads its own
    expect(r.code, r.err).toBe(0);
    expect(r.out.trim()).toBe("77");
    expect(r.err).toContain("No push run of CI on main for");
    expect(r.err).toContain("CI's push run on main for this commit is queued");
    expect(r.err).toContain("CI's push run on main for this commit is in progress");
    expect(g.calls()).toEqual([RUNS, RUNS, "actions_runs_77", "actions_runs_77", JOBS]);
  });

  it("says CI builds and tests here (exit 2) when there is no push run for the commit", () => {
    const r = gh({ [RUNS]: [{ workflow_runs: [] }] }).run("wait", SHA, ...SYSTEMS);
    expect(r.code).toBe(2);
    expect(r.err).toContain(`CI has no push run on main for ${SHA}: it builds and tests here.`);
  });

  it("doesn't take a run of another commit, event or branch", () => {
    const other = [{ ...run("completed", "success"), head_sha: "1".repeat(40) }, { ...run("completed", "success"), event: "pull_request" }, { ...run("completed", "success"), head_branch: "production" }];
    expect(gh({ [RUNS]: [{ workflow_runs: other }] }).run("wait", SHA, ...SYSTEMS).code).toBe(2);
  });

  it("says CI builds and tests here when the push run lacks a system's job, or gh fails", () => {
    const noMac = { jobs: allJobs().jobs.filter((j) => j.name !== "macos-15") };
    const r = gh({ [RUNS]: [{ workflow_runs: [run("completed", "success")] }], [JOBS]: [noMac] }).run("wait", SHA, ...SYSTEMS);
    expect(r.code).toBe(2);
    expect(r.err).toContain("has no job macos-15: it builds and tests here.");
    expect(gh({}).run("wait", SHA, ...SYSTEMS).code).toBe(2);
  });

  it("gives up waiting (exit 2) when the push run still runs after the wait", () => {
    const g = gh({ [RUNS]: [{ workflow_runs: [run("in_progress")] }], actions_runs_77: [run("in_progress")] });
    const r = node([script("tested-on-main.mjs"), "wait", SHA, ...SYSTEMS], { env: { ...g.env, TESTED_ON_MAIN_WAIT: "0" } });
    expect(r.code).toBe(2);
    expect(r.err).toContain("still runs");
  });

  it("refuses a commit that isn't a full id", () => {
    expect(gh({}).run("wait", "e6f80f70", ...SYSTEMS).code).toBe(2);
  });
});

describe.runIf(unix)("tested-on-main.mjs job: each system takes its own job's result on main", () => {
  const withJobs = (jobs) => gh({ [JOBS]: [{ jobs }] });

  it("passes when that system's job passed on main", () => {
    const r = withJobs(allJobs().jobs).run("job", "77", "macos-15");
    expect(r.code, r.err).toBe(0);
    expect(r.out).toContain("Tested on main: macos-15 passed in CI's push run on main for this commit");
  });

  it.each([
    ["failure", "failed"],
    ["cancelled", "was cancelled"],
    ["timed_out", "timed out"],
  ])("fails when that job ended %s on main, and says what to re-run", (conclusion, words) => {
    const jobs = [...allJobs().jobs.filter((j) => j.name !== "windows-latest"), job("windows-latest", "completed", conclusion)];
    const r = withJobs(jobs).run("job", "77", "windows-latest");
    expect(r.code).toBe(1);
    expect(r.err).toContain(`windows-latest ${words} on main for this commit`);
    expect(r.err).toContain("gh run rerun 77 --failed");
  });

  it("fails while that job runs again, when it isn't there, and when gh fails", () => {
    expect(withJobs([job("ubuntu-24.04", "in_progress", null)]).run("job", "77", "ubuntu-24.04").code).toBe(1);
    expect(withJobs([job("ubuntu-24.04", "completed", "success")]).run("job", "77", "macos-15").code).toBe(1);
    expect(gh({}).run("job", "77", "macos-15").code).toBe(1);
    expect(gh({}).run("job", "not-a-run", "macos-15").code).toBe(1);
  });
});

// ---- The workflows as they are ----

// A job of a workflow: its lines, from "  <id>:" to the next job.
function jobText(workflow, id) {
  const lines = read(workflow).split("\n");
  const start = lines.indexOf(`  ${id}:`);
  if (start < 0) throw new Error(`${workflow} has no job ${id}`);
  const end = lines.findIndex((l, i) => i > start && /^ {2}[a-z]/.test(l));
  return lines.slice(start, end < 0 ? lines.length : end).join("\n");
}

// The jobs of ci.yml, by their ids.
const ciJobs = () => {
  const text = read(".github/workflows/ci.yml");
  return [...text.slice(text.indexOf("\njobs:\n")).matchAll(/^ {2}([a-z][a-z-]*):$/gm)].map((m) => m[1]);
};

// The script of a step of a job, by its name: the block under its "run: |", without its indent.
function stepRun(workflow, job, name) {
  const lines = jobText(workflow, job).split("\n");
  const at = lines.findIndex((l) => l.trim() === `- name: ${name}`);
  if (at < 0) throw new Error(`${workflow}'s ${job} has no step ${name}`);
  let i = lines.findIndex((l, j) => j > at && l.trim() === "run: |");
  const keys = lines[i].search(/\S/);
  const body = [];
  for (i++; i < lines.length && (lines[i].trim() === "" || lines[i].search(/\S/) > keys); i++) body.push(lines[i]);
  const pad = Math.min(...body.filter((l) => l.trim()).map((l) => l.search(/\S/)));
  return `${body.map((l) => l.slice(pad)).join("\n").trimEnd()}\n`;
}

// The if: of a step of the test job, by its name or what it runs.
const stepIf = (what) => {
  const lines = jobText(".github/workflows/ci.yml", "test").split("\n");
  const at = lines.findIndex((l) => /^ {6}- /.test(l) && l.includes(what));
  if (at < 0) throw new Error(`ci.yml's test job has no step ${what}`);
  return (lines.slice(at + 1).find((l) => /^ {8}if: /.test(l)) ?? "").replace(/^ {8}if: /, "");
};

describe("ci.yml: macOS after the merge, Rust only when it is needed, one result", () => {
  const test = jobText(".github/workflows/ci.yml", "test");

  it("runs on pull requests and pushes to main, not on a push to production", () => {
    const on = read(".github/workflows/ci.yml").match(/\non:\n([\s\S]*?)\n\S/)[1];
    expect(on).toMatch(/push:\n\s+branches: \[main\]|push:\n\s+branches:\n\s+- main/);
    expect(on).not.toContain("production");
  });

  it("leaves macos-15 out of a pull request into main, and keeps all three systems otherwise", () => {
    expect(test).toContain("os: [ubuntu-24.04, macos-15, windows-latest]");
    expect(test).toContain("- os: ${{ github.event_name == 'pull_request' && github.base_ref == 'main' && 'macos-15' || 'none' }}");
    expect(test).toContain("fail-fast: false");
  });

  it("takes main's result on a Linux runner, else runs on its own system", () => {
    expect(test).toContain("runs-on: ${{ needs.plan.outputs.main != '' && 'ubuntu-24.04' || matrix.os }}");
  });

  it("saves Rust's cache only on main", () => {
    expect(test).toMatch(/- uses: Swatinem\/rust-cache@v2\n\s+if: steps\.run\.outputs\.rust == 'true'\n\s+with:\n\s+save-if: \$\{\{ github\.ref == 'refs\/heads\/main' \}\}/);
  });

  it("runs npm test whenever it tests, and cargo build and cargo test only when Rust runs", () => {
    expect(stepIf("run: npm ci")).toBe("steps.run.outputs.test == 'true'");
    expect(stepIf("run: npm run build")).toBe("steps.run.outputs.test == 'true'");
    expect(stepIf("run: npm test")).toBe("steps.run.outputs.test == 'true'");
    expect(stepIf("run: cargo build --workspace")).toBe("steps.run.outputs.rust == 'true'");
    expect(stepIf("run: cargo test --workspace --no-fail-fast")).toBe("steps.run.outputs.rust == 'true'");
    // the job itself never skips, so its checks always report
    expect(test).not.toMatch(/^ {4}if: /m);
  });

  it("ends with CI result, which needs every other job and runs whatever happened", () => {
    const jobs = ciJobs();
    expect(jobs.at(-1)).toBe("result");
    const result = jobText(".github/workflows/ci.yml", "result");
    expect(result).toContain("name: CI result");
    expect(result).toContain("if: always()");
    const needs = result.match(/needs: \[([^\]]+)\]/)[1].split(",").map((s) => s.trim());
    expect(needs.sort()).toEqual(jobs.filter((j) => j !== "result").sort());
    expect(result).toContain("NEEDS: ${{ toJSON(needs) }}");
    expect(result).toContain("run: node scripts/ci-result.mjs");
  });

  it("names in ci-result.mjs each job CI result may see as skipped on purpose, by a job that exists", () => {
    const jobs = ciJobs();
    const text = read("scripts/ci-result.mjs");
    const map = JSON.parse(text.match(/SKIPPED_UNLESS_CHANGED = (\{[^}]+\})/)[1].replace(/(\w[\w-]*):/g, '"$1":').replace(/""/g, '"'));
    for (const [job, by] of Object.entries(map)) {
      expect(jobs).toContain(job);
      expect(jobs).toContain(by);
      expect(jobText(".github/workflows/ci.yml", job)).toContain(`needs: ${by}`);
    }
  });
});

describe("install.yml: the update from 0.16.0 runs once per system", () => {
  it("runs on ubuntu-24.04, macos-15 and windows-latest, without containers", () => {
    const update = jobText(".github/workflows/install.yml", "update");
    expect([...update.matchAll(/- system: (\S+)/g)].map((m) => m[1])).toEqual(["ubuntu-24.04", "macos-15", "windows-latest"]);
    expect(update).not.toMatch(/container|fedora|archlinux|opensuse/);
  });

  it("keeps the four Linux distributions' install jobs", () => {
    const install = jobText(".github/workflows/install.yml", "install");
    for (const system of ["fedora", "archlinux", "opensuse/tumbleweed"]) expect(install).toContain(`system: ${system}`);
  });
});

// ---- The steps that decide, run with bash ----

// Stand-ins: git (fetch fails with $FAIL_FETCH; rev-parse prints $TREE for HEAD's tree and $HEAD_TREE for HEAD^2's) and
// node (version-only.mjs exits $VERSION_ONLY, docs-only.mjs $DOCS_ONLY, tested-on-main.mjs prints $MAIN_RUN and exits
// $MAIN_EXIT); each writes what it was asked to $RAN.
const STAND_INS = {
  git: `#!/bin/sh
echo "git $*" >> "$RAN"
case "$1" in
  fetch) exit "\${FAIL_FETCH:-0}" ;;
  rev-parse) case "$2" in 'HEAD^{tree}') echo "$TREE" ;; 'HEAD^2^{tree}') echo "$HEAD_TREE" ;; esac ;;
esac
`,
  node: `#!/bin/sh
echo "node $*" >> "$RAN"
case "$1" in
  scripts/version-only.mjs) exit "\${VERSION_ONLY:-1}" ;;
  scripts/docs-only.mjs) exit "\${DOCS_ONLY:-1}" ;;
  scripts/tested-on-main.mjs) [ -n "$MAIN_RUN" ] && echo "$MAIN_RUN"; exit "\${MAIN_EXIT:-2}" ;;
esac
exit 9
`,
};

// A step's script, run as GitHub runs a bash step, with its outputs.
function runStep(text, env) {
  const dir = fresh("step");
  const bin = join(dir, "bin");
  mkdirSync(bin);
  for (const [name, body] of Object.entries(STAND_INS)) {
    writeFileSync(join(bin, name), body);
    chmodSync(join(bin, name), 0o755);
  }
  writeFileSync(join(dir, "step.sh"), text);
  writeFileSync(join(dir, "out"), "");
  writeFileSync(join(dir, "ran"), "");
  const r = spawnSync("bash", ["--noprofile", "--norc", "-eo", "pipefail", join(dir, "step.sh")], {
    cwd: dir,
    encoding: "utf8",
    env: { PATH: `${bin}:/usr/bin:/bin`, GITHUB_OUTPUT: join(dir, "out"), RAN: join(dir, "ran"), GITHUB_SERVER_URL: "https://github.com", GITHUB_REPOSITORY: "Yotech-AI/hersir", GITHUB_SHA: "m".repeat(40), ...env },
  });
  const outputs = Object.fromEntries(readFileSync(join(dir, "out"), "utf8").trim().split("\n").filter(Boolean).map((l) => [l.slice(0, l.indexOf("=")), l.slice(l.indexOf("=") + 1)]));
  return { code: r.status, out: r.stdout, err: r.stderr, outputs, ran: readFileSync(join(dir, "ran"), "utf8").trim().split("\n").filter(Boolean) };
}

describe.runIf(unix)("ci.yml's What to test: decided once, for every system", () => {
  const plan = (env) => runStep(stepRun(".github/workflows/ci.yml", "plan", "What to test"), env);
  const pr = (base, headRef = "hersir/ht-1-x") => ({ GITHUB_EVENT_NAME: "pull_request", BASE: base, HEAD_REF: headRef, HEAD_SHA: SHA, TREE: "t1", HEAD_TREE: "t1" });

  it("runs everything on a push to main, without asking anything", () => {
    const r = plan({ GITHUB_EVENT_NAME: "push" });
    expect(r.code, r.err).toBe(0);
    expect(r.outputs).toEqual({ test: "true", rust: "true", main: "", why: "" });
    expect(r.out).toContain("Everything runs.");
    expect(r.ran).toEqual([]);
  });

  it("tests nothing on a version-only pull request into main", () => {
    const r = plan({ ...pr("main"), VERSION_ONLY: "0" });
    expect(r.outputs).toMatchObject({ test: "false", rust: "true", main: "" });
    expect(r.outputs.why).toContain("Version only");
  });

  it("skips Rust on a docs-only pull request, into main or production", () => {
    for (const base of ["main", "production"]) {
      const r = plan({ ...pr(base), DOCS_ONLY: "0" });
      expect(r.outputs, base).toMatchObject({ test: "true", rust: "false", main: "" });
      expect(r.outputs.why).toBe("Docs only: npm run build and npm test run here, cargo build and cargo test don't.");
    }
  });

  it("runs everything on a pull request that touches more than docs", () => {
    const r = plan(pr("main"));
    expect(r.outputs).toEqual({ test: "true", rust: "true", main: "", why: "" });
  });

  it("runs everything when the fetch fails", () => {
    const r = plan({ ...pr("main"), FAIL_FETCH: "1", VERSION_ONLY: "0", DOCS_ONLY: "0" });
    expect(r.outputs).toEqual({ test: "true", rust: "true", main: "", why: "" });
  });

  it("takes main's push run on the release's pull request from main into production, with the same tree", () => {
    const r = plan({ ...pr("production", "main"), MAIN_RUN: "77", MAIN_EXIT: "0" });
    expect(r.code, r.err).toBe(0);
    expect(r.outputs).toMatchObject({ test: "true", rust: "true", main: "77" });
    expect(r.outputs.why).toContain("Tested on main?");
    expect(r.outputs.why).toContain("https://github.com/Yotech-AI/hersir/actions/runs/77");
    expect(r.ran).toContain(`node scripts/tested-on-main.mjs wait ${SHA} ubuntu-24.04 macos-15 windows-latest`);
  });

  it("doesn't ask main when the pull request into production isn't from main, or its merge changes the tree", () => {
    const other = plan({ ...pr("production", "hotfix"), MAIN_RUN: "77", MAIN_EXIT: "0" });
    expect(other.outputs.main).toBe("");
    expect(other.ran.some((l) => l.includes("tested-on-main"))).toBe(false);
    const tree = plan({ ...pr("production", "main"), HEAD_TREE: "t2", MAIN_RUN: "77", MAIN_EXIT: "0" });
    expect(tree.outputs.main).toBe("");
    expect(tree.ran.some((l) => l.includes("tested-on-main"))).toBe(false);
  });

  it("builds and tests everything on the release's pull request when main has no usable run", () => {
    const r = plan({ ...pr("production", "main"), MAIN_EXIT: "2" });
    expect(r.code, r.err).toBe(0);
    expect(r.outputs).toEqual({ test: "true", rust: "true", main: "", why: "" });
  });

  it("never calls a pull request into production version only", () => {
    const r = plan({ ...pr("production"), VERSION_ONLY: "0" });
    expect(r.outputs.test).toBe("true");
    expect(r.ran.some((l) => l.includes("version-only"))).toBe(false);
  });
});

describe.runIf(unix)("ci.yml's What runs here: each system's job", () => {
  const here = (env) => runStep(stepRun(".github/workflows/ci.yml", "test", "What runs here"), { SYSTEM: "macos-15", ...env });

  it("runs everything when What to test says nothing (it failed or is empty)", () => {
    expect(here({}).outputs).toEqual({ test: "true", rust: "true" });
  });

  it("follows Version only and Docs only", () => {
    expect(here({ TEST: "false", RUST: "true" }).outputs).toEqual({ test: "false", rust: "false" });
    expect(here({ TEST: "true", RUST: "false" }).outputs).toEqual({ test: "true", rust: "false" });
  });

  it("skips the build and tests when its own job passed on main (Tested on main)", () => {
    const r = here({ TEST: "true", RUST: "true", MAIN: "77", MAIN_EXIT: "0" });
    expect(r.code, r.err).toBe(0);
    expect(r.outputs).toEqual({ test: "false", rust: "false" });
    expect(r.ran).toEqual(["node scripts/tested-on-main.mjs job 77 macos-15"]);
  });

  it("fails when its own job didn't pass on main, so the release's pull request is red", () => {
    const r = here({ TEST: "true", RUST: "true", MAIN: "77", MAIN_EXIT: "1" });
    expect(r.code).not.toBe(0);
    expect(r.outputs).toEqual({});
  });
});
