// HT-144 QA: CI's Linux job runs on the self-hosted runner hersir on Jefsev's computer, and never a fork's code.
// - Every workflow, as it is: a job that can get the self-hosted runner gets it only for a push to Yotech-AI/hersir or a
//   pull request from a branch in it. Its runs-on, container: and if: are worked out with a small evaluator of GitHub's
//   expressions, for a fork's pull request, a run in a fork, a pull request from a branch here and a push. Such a job
//   uses no secret, and its workflow has no pull_request_target or workflow_run. A changed workflow that breaks one of
//   these rules fails here; the same check, run on made-up workflows, shows it finds each kind of mistake.
// - ci.yml's test job: ubuntu-24.04 runs on [self-hosted, linux, hersir] in the container pinned by digest, with
//   --cpus 4 --memory 8g, CARGO_BUILD_JOBS 4 and the cache folder; a fork's pull request, a run in a fork and Tested on
//   main take GitHub's ubuntu-24.04 without a container; macos-15 and windows-latest stay where they were.
// - The last steps (memory peak, the 20 GB cap, root's files back), also after a failed or cancelled run; the cap's
//   script runs with bash on a small cache folder, with the cap made small.
// - Round 2: no CARGO_TARGET_DIR; the checkout's target/ is a link to /cache/target, made before npm and cargo, so the
//   tests find target/debug/hersir-mcp. Its script runs with bash in a scratch git repository: the build lands in the
//   cache, git status stays clean, and the next checkout's git clean -ffdx removes only the link.
// - One run per branch, every action pinned by its SHA, and docs/CI.md, RELEASING.md and AGENTS.md say it.
// HT-159 QA: the job moved to yotech-ci, the Yotech-AI organisation's runner, and its cap to 6 GB.
// - ubuntu-24.04 takes [self-hosted, linux, yotech-ci] in the same cases as before, with --cpus 4 --memory 6g; its timeout
//   is 45 minutes, macos-15's and windows-latest's stay 90.
// - Watch the container's memory starts after the chown to ci and before npm ci, on the runner only. Its script runs
//   here on a made-up memory.stat: it keeps the highest anon+shmem+kernel, not the latest, with its time and processes,
//   and The container's memory peak prints that file.
// - docs/CI.md, RELEASING.md and AGENTS.md say yotech-ci and 6 GB.
// HT-163: three runners have the label yotech-ci (yotech-ci, yotech-ci-2, yotech-ci-3) and share /cache. In one shared
//   /cache/target a pull request's cargo took main's crates, built at the same time by another runner at the same path
//   in its container, as fresh. So each runner builds in /cache/target-<runner name>:
// - the link, the chown to ci and the cap name that folder; no other step makes or uses /cache/target. The link's
//   script runs for two runners: each checkout's build lands in its own runner's folder.
// - The cap is 30 GB for /cache as a whole. Its script runs on a small cache: over the cap it empties only this runner's
//   folder, never another's, also when du can't read another runner's folder; the old /cache/target goes once nothing
//   in it changed for an hour, and stays while a run on the old ci.yml may still build there.
// - docs/CI.md names the three runners, the folder per runner and the 30 GB cap.
import { spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { chmodSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const unix = process.platform !== "win32";
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const WORKFLOWS = readdirSync(join(ROOT, ".github/workflows")).filter((f) => /\.ya?ml$/.test(f)).sort();
const RUNNER = ["self-hosted", "linux", "yotech-ci"];

// ---- Child processes: every one has a time limit ----
// This file runs in npm test on the runner too. A child that waits for ever there (round 4: unshare in the container)
// held the whole job until its 90-minute timeout. So each child gets a limit and a timeout fails its test by name.
const CHILD_LIMIT_MS = 60_000;
function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { encoding: "utf8", killSignal: "SIGKILL", ...opts, timeout: opts.timeout ?? CHILD_LIMIT_MS });
  if (r.error?.code === "ETIMEDOUT") throw new Error(`${cmd} ${args.slice(0, 3).join(" ")}… didn't finish within ${opts.timeout ?? CHILD_LIMIT_MS} ms`);
  if (r.error) throw r.error;
  return r;
}

// Unprivileged user namespaces with subordinate uids (unshare --map-auto). Docker refuses them: there unshare --map-auto
// leaves a helper waiting for ever that keeps unshare's output open, so a probe that reads the output never returns.
// The probe tries --map-root-user first (it starts no helper), ignores the output and has a time limit.
function canUnshareRoot(env = process.env, timeout = 10_000) {
  if (process.platform !== "linux") return false;
  const ok = (args) => spawnSync("unshare", [...args, "true"], { env, stdio: "ignore", killSignal: "SIGKILL", timeout }).status === 0;
  return ok(["--map-root-user"]) && ok(["--map-auto", "--map-root-user"]);
}

// ---- GitHub's expressions: enough of them for runs-on, container: and if: ----

function tokens(text) {
  const re = /\s*(?:(\|\||&&|==|!=|<=|>=|[()!<>,])|'((?:[^']|'')*)'|(-?\d+(?:\.\d+)?)\b|([A-Za-z_][\w-]*(?:\.(?:[A-Za-z_][\w-]*|\*))*))/y;
  const out = [];
  re.lastIndex = 0;
  while (re.lastIndex < text.length) {
    if (/^\s*$/.test(text.slice(re.lastIndex))) break;
    const at = re.lastIndex;
    const m = re.exec(text);
    if (!m || re.lastIndex === at) throw new Error(`can't read the expression at "${text.slice(at)}"`);
    if (m[1]) out.push({ op: m[1] });
    else if (m[2] !== undefined) out.push({ value: m[2].replace(/''/g, "'") });
    else if (m[3]) out.push({ value: Number(m[3]) });
    else out.push({ name: m[4] });
  }
  return out;
}

const toNumber = (v) => {
  if (v === null) return 0;
  if (typeof v === "boolean") return v ? 1 : 0;
  if (typeof v === "number") return v;
  if (typeof v === "string") return v.trim() === "" ? 0 : Number(v.trim());
  return NaN;
};
const truthy = (v) => !(v === false || v === null || v === "" || v === 0 || Number.isNaN(v) || v === undefined);
// GitHub compares strings without case, and anything of two types as numbers.
function equal(a, b) {
  if (typeof a === "string" && typeof b === "string") return a.toLowerCase() === b.toLowerCase();
  if (a === null && b === null) return true;
  if (typeof a === typeof b && typeof a === "object") return a === b;
  if (typeof a === typeof b && typeof a !== "object") return a === b;
  const x = toNumber(a);
  const y = toNumber(b);
  return !Number.isNaN(x) && !Number.isNaN(y) && x === y;
}

const FUNCTIONS = {
  fromjson: (s) => JSON.parse(s),
  tojson: (v) => JSON.stringify(v),
  always: () => true,
  success: () => true,
  failure: () => false,
  cancelled: () => false,
  contains: (a, b) => (Array.isArray(a) ? a.some((x) => equal(x, b)) : String(a ?? "").toLowerCase().includes(String(b ?? "").toLowerCase())),
  startswith: (a, b) => String(a ?? "").toLowerCase().startsWith(String(b ?? "").toLowerCase()),
  endswith: (a, b) => String(a ?? "").toLowerCase().endsWith(String(b ?? "").toLowerCase()),
};

function evaluate(text, context) {
  const t = tokens(text);
  let i = 0;
  const peek = () => t[i];
  const take = (op) => (t[i]?.op === op ? t[i++] : null);
  const need = (op) => take(op) ?? (() => { throw new Error(`expected ${op} in ${text}`); })();
  const lookup = (path) => path.split(".").reduce((v, k) => (v !== null && typeof v === "object" && k in v ? v[k] : null), context);
  function primary() {
    if (take("(")) {
      const v = or();
      need(")");
      return v;
    }
    const tok = t[i++];
    if (!tok) throw new Error(`the expression ends too soon: ${text}`);
    if ("value" in tok) return tok.value;
    if (tok.name === "true") return true;
    if (tok.name === "false") return false;
    if (tok.name === "null") return null;
    if (tok.name && peek()?.op === "(") {
      i++;
      const args = [];
      if (!take(")")) {
        do args.push(or());
        while (take(","));
        need(")");
      }
      const f = FUNCTIONS[tok.name.toLowerCase()];
      if (!f) throw new Error(`no stand-in for ${tok.name}()`);
      return f(...args);
    }
    if (tok.name) return lookup(tok.name);
    throw new Error(`unexpected ${tok.op} in ${text}`);
  }
  function unary() {
    return take("!") ? !truthy(unary()) : primary();
  }
  function compare() {
    let v = unary();
    for (let op; (op = peek()?.op) && ["==", "!=", "<", ">", "<=", ">="].includes(op); ) {
      i++;
      const w = unary();
      if (op === "==") v = equal(v, w);
      else if (op === "!=") v = !equal(v, w);
      else {
        const [x, y] = [toNumber(v), toNumber(w)];
        v = op === "<" ? x < y : op === ">" ? x > y : op === "<=" ? x <= y : x >= y;
      }
    }
    return v;
  }
  function and() {
    let v = compare();
    while (take("&&")) {
      const w = compare();
      v = truthy(v) ? w : v;
    }
    return v;
  }
  function or() {
    let v = and();
    while (take("||")) {
      const w = and();
      v = truthy(v) ? v : w;
    }
    return v;
  }
  const v = or();
  if (i < t.length) throw new Error(`can't read the rest of ${text}`);
  return v;
}

// A YAML value as GitHub takes it: "${{ … }}" alone is the expression's value; a [list] a list; else the text.
function valueOf(raw, context) {
  const text = raw.trim();
  const whole = text.match(/^\$\{\{([\s\S]*)\}\}$/);
  if (whole && !whole[1].includes("}}")) return evaluate(whole[1], context);
  if (/^\[.*\]$/.test(text)) return text.slice(1, -1).split(",").map((s) => s.trim().replace(/^['"](.*)['"]$/, "$1"));
  return text.replace(/^['"](.*)['"]$/, "$1");
}

// ---- The workflows, as text ----

// A key's value in a block of lines at an indent: one line, a ">-" folded block, or a "- " list under it.
function keyValue(lines, indent, key) {
  const pad = " ".repeat(indent);
  const at = lines.findIndex((l) => l.startsWith(`${pad}${key}:`) && !l.startsWith(`${pad} `));
  if (at < 0) return null;
  const rest = lines[at].slice(pad.length + key.length + 1).trim();
  const under = [];
  for (let i = at + 1; i < lines.length && (lines[i].trim() === "" || lines[i].search(/\S/) > indent); i++) under.push(lines[i]);
  if (rest === ">-" || rest === ">") return under.map((l) => l.trim()).filter(Boolean).join(" ");
  if (rest === "" && under.length && under.every((l) => !l.trim() || l.trim().startsWith("- "))) return `[${under.map((l) => l.trim().slice(2)).filter(Boolean).join(", ")}]`;
  if (rest === "") return { block: under };
  return rest;
}

// The jobs of a workflow: id, its lines, runs-on, container:, if: and its matrix's os values.
function jobsOf(text) {
  const lines = text.split("\n");
  const from = lines.indexOf("jobs:");
  const jobs = [];
  for (let i = from + 1; i < lines.length; i++) {
    const m = lines[i].match(/^ {2}([A-Za-z_][\w-]*):\s*$/);
    if (!m) continue;
    let end = lines.findIndex((l, j) => j > i && /^ {2}\S/.test(l));
    if (end < 0) end = lines.length;
    const body = lines.slice(i + 1, end);
    const own = body.filter((l) => !/^\s*#/.test(l));
    const os = own.join("\n").match(/^ {8}os: \[(.*)\]$/m)?.[1].split(",").map((s) => s.trim()) ?? [];
    // matrix include entries that add a container to one os
    const withContainer = new Set();
    own.forEach((l, j) => {
      const inc = l.match(/^ {10}- os: (\S+)$/);
      if (inc && own[j + 1]?.trim() === "container:") withContainer.add(inc[1]);
    });
    jobs.push({
      id: m[1],
      lines: own,
      text: own.join("\n"),
      runsOn: keyValue(own, 4, "runs-on"),
      container: keyValue(own, 4, "container"),
      if: keyValue(own, 4, "if"),
      uses: keyValue(own, 4, "uses"),
      os,
      withContainer,
    });
    i = end - 1;
  }
  return jobs;
}

function triggers(text) {
  const block = text.match(/^on:\s*\n((?: {2}.*\n|\s*\n)*)/m)?.[1] ?? text.match(/^on: (.*)$/m)?.[1] ?? "";
  return [...block.matchAll(/^ {2}([a-z_]+):/gm)].map((m) => m[1]).concat(block.includes("\n") ? [] : block.replace(/[[\]]/g, "").split(",").map((s) => s.trim()).filter(Boolean));
}

// The cases a job must be safe in, and the ones where it should take the runner.
const event = (headRepo) => ({ pull_request: { head: { repo: { full_name: headRepo, fork: headRepo !== "Yotech-AI/hersir" } } } });
const CASES = {
  "a pull request from a branch here": { github: { repository: "Yotech-AI/hersir", event_name: "pull_request", event: event("Yotech-AI/hersir") }, safe: true },
  "a push to main here": { github: { repository: "Yotech-AI/hersir", event_name: "push", ref: "refs/heads/main", event: {} }, safe: true },
  "a fork's pull request": { github: { repository: "Yotech-AI/hersir", event_name: "pull_request", event: event("someone/hersir") }, safe: false },
  "a fork's pull request named like this repository's owner": { github: { repository: "Yotech-AI/hersir", event_name: "pull_request", event: event("Yotech-AI-fake/hersir") }, safe: false },
  "a push in a fork": { github: { repository: "someone/hersir", event_name: "push", ref: "refs/heads/main", event: {} }, safe: false },
  "a fork's pull request inside the fork": { github: { repository: "someone/hersir", event_name: "pull_request", event: event("someone/hersir") }, safe: false },
};

const onRunner = (runsOn) => [runsOn].flat().some((l) => String(l).toLowerCase() === "self-hosted");
const mentionsRunner = (job) => job.text.replace(/runner\.environment\s*[!=]=\s*'self-hosted'/g, "").includes("self-hosted");

// What a job gets in one case, for one os of its matrix: whether it runs, its runner and its container.
function place(job, github, os, { main = "" } = {}) {
  const matrix = { os, container: job.withContainer.has(os) ? { image: "the container" } : null };
  const context = { github, matrix, needs: { plan: { outputs: { main, test: "true", rust: "true" } } }, inputs: {}, vars: {}, strategy: {} };
  const runs = job.if === null ? true : truthy(valueOf(job.if.startsWith("${{") ? job.if : `\${{ ${job.if} }}`, context));
  const runsOn = typeof job.runsOn === "string" ? valueOf(job.runsOn, context) : null;
  const container = typeof job.container === "string" ? valueOf(job.container, context) : job.container?.block ? { block: true } : null;
  return { runs, runsOn, container };
}

// Every way a workflow can put a fork's code, or a secret, on the self-hosted runner.
function problems(text, name = "the workflow") {
  const found = [];
  const jobs = jobsOf(text);
  const risky = jobs.filter(mentionsRunner);
  if (!risky.length) return found;
  for (const t of triggers(text)) {
    if (t === "pull_request_target" || t === "workflow_run") found.push(`${name} can reach the self-hosted runner and runs on ${t}`);
  }
  const top = text.slice(0, text.indexOf("\njobs:"));
  if (/\$\{\{[^}]*secrets\./.test(top.split("\n").filter((l) => !/^\s*#/.test(l)).join("\n"))) found.push(`${name} gives a secret to every job, the self-hosted one too`);
  for (const job of risky) {
    if (job.uses) found.push(`${name}'s ${job.id} calls ${job.uses} and can reach the self-hosted runner`);
    // self-hosted anywhere but its runs-on (a matrix value, a step's env): no expression here can show where it goes
    const count = (t) => (t.replace(/runner\.environment\s*[!=]=\s*'self-hosted'/g, "").match(/self-hosted/g) ?? []).length;
    if (typeof job.runsOn !== "string" || count(job.text) > count(job.runsOn)) {
      found.push(`${name}'s ${job.id} names self-hosted outside its runs-on`);
      continue;
    }
    if (/\bsecrets\.|secrets:\s*inherit/.test(job.text)) found.push(`${name}'s ${job.id} can run on the self-hosted runner and uses a secret`);
    if (/^ {4}environment:/m.test(job.text)) found.push(`${name}'s ${job.id} can run on the self-hosted runner and has an environment, with its secrets`);
    for (const [what, c] of Object.entries(CASES)) {
      if (c.safe) continue;
      for (const os of job.os.length ? job.os : [undefined]) {
        let p;
        try {
          p = place(job, c.github, os);
        } catch (e) {
          found.push(`${name}'s ${job.id}: can't tell where it runs for ${what}: ${e.message}`);
          continue;
        }
        if (p.runs && onRunner(p.runsOn)) found.push(`${name}'s ${job.id}${os ? ` (${os})` : ""} runs ${what} on the self-hosted runner`);
      }
    }
  }
  return found;
}

// ---- The rules, on every workflow as it is ----

describe("every workflow: never a fork's code or a secret on the self-hosted runner", () => {
  it("reads every workflow and its jobs", () => {
    expect(WORKFLOWS).toEqual(expect.arrayContaining(["ci.yml", "builds.yml", "release-builds.yml", "deploy-web.yml", "install.yml", "one-line.yml"]));
    for (const f of WORKFLOWS) expect(jobsOf(read(`.github/workflows/${f}`)).length, f).toBeGreaterThan(0);
  });

  it.each(WORKFLOWS)("%s breaks none of the rules", (f) => {
    expect(problems(read(`.github/workflows/${f}`), f)).toEqual([]);
  });

  it("only ci.yml's test job can reach the self-hosted runner", () => {
    const risky = WORKFLOWS.flatMap((f) => jobsOf(read(`.github/workflows/${f}`)).filter(mentionsRunner).map((j) => `${f}:${j.id}`));
    expect(risky).toEqual(["ci.yml:test"]);
  });

  it("release-builds.yml, deploy-web.yml, install.yml, one-line.yml and builds.yml run on GitHub's runners alone", () => {
    for (const f of ["release-builds.yml", "deploy-web.yml", "install.yml", "one-line.yml", "builds.yml"]) {
      const text = read(`.github/workflows/${f}`);
      expect(text.split("\n").filter((l) => !/^\s*#/.test(l)).join("\n"), f).not.toMatch(/self-hosted|hersir-cloud|\[self/);
      for (const job of jobsOf(text)) expect(job.container === null || typeof job.container === "object" || !/hersir\/cache/.test(job.text), `${f}:${job.id}`).toBe(true);
    }
  });

  it("keeps release signing's secrets where they were: release-builds, builds (called by it and install) and deploy-web", () => {
    const withSecrets = WORKFLOWS.filter((f) => /\bsecrets\./.test(read(`.github/workflows/${f}`)));
    expect(withSecrets.every((f) => ["builds.yml", "release-builds.yml", "deploy-web.yml", "install.yml"].includes(f)), withSecrets.join(", ")).toBe(true);
    expect(read(".github/workflows/deploy-web.yml")).toMatch(/environment:\s*\n?\s*(name: )?pwa/);
  });
});

describe("the check finds each kind of mistake, on made-up workflows", () => {
  const workflow = (job, on = "  pull_request:\n  push:\n    branches: [main]") => `name: T\non:\n${on}\n\njobs:\n  t:\n${job}\n    steps:\n      - run: echo\n`;
  const GOOD = "    runs-on: ${{ github.repository == 'Yotech-AI/hersir' && (github.event_name == 'push' || github.event.pull_request.head.repo.full_name == github.repository) && fromJSON('[\"self-hosted\", \"linux\", \"hersir\"]') || 'ubuntu-24.04' }}";

  it("passes a job that takes the runner only for a push or a pull request from a branch here", () => {
    expect(problems(workflow(GOOD))).toEqual([]);
  });

  it("fails a job on self-hosted without the condition", () => {
    expect(problems(workflow("    runs-on: [self-hosted, linux, hersir]"))).toEqual(expect.arrayContaining([expect.stringContaining("runs a fork's pull request on the self-hosted runner")]));
    expect(problems(workflow("    runs-on:\n      - self-hosted\n      - hersir")).length).toBeGreaterThan(0);
  });

  it("fails a condition that only checks the event, or checks the fork flag the wrong way", () => {
    const eventOnly = "    runs-on: ${{ (github.event_name == 'pull_request' || github.event_name == 'push') && fromJSON('[\"self-hosted\", \"hersir\"]') || 'ubuntu-24.04' }}";
    expect(problems(workflow(eventOnly)).join("\n")).toContain("a fork's pull request on the self-hosted runner");
    const wrongWay = "    runs-on: ${{ github.event.pull_request.head.repo.fork && fromJSON('[\"self-hosted\", \"hersir\"]') || 'ubuntu-24.04' }}";
    expect(problems(workflow(wrongWay)).join("\n")).toContain("a fork's pull request on the self-hosted runner");
  });

  it("fails a condition that lets a run in a fork take a self-hosted runner", () => {
    const noRepo = "    runs-on: ${{ (github.event_name == 'push' || github.event.pull_request.head.repo.full_name == github.repository) && fromJSON('[\"self-hosted\", \"hersir\"]') || 'ubuntu-24.04' }}";
    expect(problems(workflow(noRepo)).join("\n")).toContain("runs a push in a fork on the self-hosted runner");
  });

  it("passes a literal self-hosted runs-on behind a job if: with the condition, and fails one behind a weaker if:", () => {
    const guarded = "    if: github.repository == 'Yotech-AI/hersir' && (github.event_name == 'push' || github.event.pull_request.head.repo.full_name == github.repository)\n    runs-on: [self-hosted, hersir]";
    expect(problems(workflow(guarded))).toEqual([]);
    const weak = "    if: github.event_name == 'pull_request'\n    runs-on: [self-hosted, hersir]";
    expect(problems(workflow(weak)).length).toBeGreaterThan(0);
  });

  it("fails a self-hosted job that uses a secret, or an environment", () => {
    const secret = `${GOOD}\n    env:\n      TOKEN: \${{ secrets.SIGNING_KEY }}`;
    expect(problems(workflow(secret))).toEqual(["the workflow's t can run on the self-hosted runner and uses a secret"]);
    expect(problems(workflow(`${GOOD}\n    secrets: inherit`))).toContain("the workflow's t can run on the self-hosted runner and uses a secret");
    expect(problems(workflow(`${GOOD}\n    environment: pwa`))).toContain("the workflow's t can run on the self-hosted runner and has an environment, with its secrets");
  });

  it("fails a workflow with pull_request_target or workflow_run that can reach the runner", () => {
    expect(problems(workflow(GOOD, "  pull_request_target:"))).toContain("the workflow can reach the self-hosted runner and runs on pull_request_target");
    expect(problems(workflow(GOOD, "  workflow_run:\n    workflows: [CI]"))).toContain("the workflow can reach the self-hosted runner and runs on workflow_run");
    expect(problems(workflow("    runs-on: ubuntu-24.04", "  pull_request_target:"))).toEqual([]);
  });

  it("fails self-hosted given through the matrix, where runs-on can't show it", () => {
    const viaMatrix = "    strategy:\n      matrix:\n        runner: [self-hosted]\n    runs-on: ${{ matrix.runner }}";
    expect(problems(workflow(viaMatrix))).toEqual(["the workflow's t names self-hosted outside its runs-on"]);
  });
});

// ---- ci.yml's test job ----

describe("ci.yml: ubuntu-24.04 on the runner yotech-ci in the pinned container, a fork's code on GitHub's", () => {
  const ci = read(".github/workflows/ci.yml");
  const test = jobsOf(ci).find((j) => j.id === "test");
  const where = (what, os, o) => place(test, CASES[what].github, os, o);
  const image = test.text.match(/^ {14}image: (\S+)$/m)?.[1];

  it("takes the runner yotech-ci, in the container, for a pull request from a branch here and a push to main", () => {
    for (const what of ["a pull request from a branch here", "a push to main here"]) {
      const p = where(what, "ubuntu-24.04");
      expect(p.runsOn, what).toEqual(RUNNER);
      expect(p.container, what).toEqual({ image: "the container" });
    }
  });

  it("takes GitHub's ubuntu-24.04 without a container for a fork's pull request and a run in a fork, so CI result still works", () => {
    for (const what of Object.keys(CASES).filter((w) => !CASES[w].safe)) {
      const p = where(what, "ubuntu-24.04");
      expect(p.runsOn, what).toBe("ubuntu-24.04");
      expect(p.container, what).toBe("");
    }
  });

  it("keeps Tested on main on GitHub's ubuntu-24.04, without the container, for each system's check", () => {
    for (const os of ["ubuntu-24.04", "macos-15", "windows-latest"]) {
      const p = where("a pull request from a branch here", os, { main: "77" });
      expect(p.runsOn, os).toBe("ubuntu-24.04");
      expect(p.container, os).toBe("");
    }
  });

  it("keeps macos-15 and windows-latest on GitHub's runners, without a container, in every case", () => {
    for (const what of Object.keys(CASES)) {
      for (const os of ["macos-15", "windows-latest"]) {
        const p = where(what, os);
        expect(p.runsOn, `${what} ${os}`).toBe(os);
        expect(p.container, `${what} ${os}`).toBe("");
      }
    }
  });

  it("pins the container by its digest, with 4 CPUs, 6 GB and CARGO_BUILD_JOBS 4", () => {
    expect(image).toMatch(/^ubuntu:24\.04@sha256:[0-9a-f]{64}$/);
    const options = test.text.match(/^ {14}options: (.*)$/m)[1];
    expect(options.split(/\s+/)).toEqual(["--cpus", "4", "--memory", "6g", "--init"]);
    expect(test.text).toMatch(/^ {16}CARGO_BUILD_JOBS: "4"$/m);
  });

  it("keeps cargo's and npm's downloads, Rust and target/ in one folder, ~/actions-runner/hersir/cache, and none in GitHub's cache", () => {
    expect(test.text).toMatch(/^ {16}- \/home\/jefsev\/actions-runner\/hersir\/cache:\/cache$/m);
    for (const [k, v] of [["CARGO_HOME", "/cache/cargo"], ["RUSTUP_HOME", "/cache/rustup"], ["npm_config_cache", "/cache/npm"]]) {
      expect(test.text).toMatch(new RegExp(`^ {16}${k}: ${v.replace(/\//g, "\\/")}$`, "m"));
    }
    // Round 2 (HT-144): the tests look for target/debug/hersir-mcp in the checkout, so cargo keeps its own target/
    // there (a link to /cache/target), and no CARGO_TARGET_DIR moves it.
    const code = test.text.split("\n").filter((l) => !/^\s*#/.test(l)).join("\n");
    expect(code).not.toMatch(/CARGO_TARGET_DIR/);
    expect(ci).not.toMatch(/uses: actions\/cache@/);
    expect(test.text).toMatch(/- uses: Swatinem\/rust-cache@\S+.*\n\s+if: .*runner\.environment == 'github-hosted'/);
    expect(test.text).toContain("cache: ${{ runner.environment == 'github-hosted' && 'npm' || '' }}");
  });

  it("has a timeout: 45 minutes for ubuntu-24.04, wherever it runs, and 90 for macos-15 and windows-latest", () => {
    const raw = test.text.match(/^ {4}timeout-minutes: (.*)$/m)?.[1];
    expect(raw).toBeTruthy();
    for (const [os, minutes] of [["ubuntu-24.04", 45], ["macos-15", 90], ["windows-latest", 90]]) {
      expect(valueOf(raw, { matrix: { os } }), os).toBe(minutes);
    }
  });

  it("gives the workflow's token only when it reads main's run, which happens on GitHub's runner, and keeps none in the checkout", () => {
    const tokens = [...test.text.matchAll(/^.*github\.token.*$/gm)].map((m) => m[0].trim());
    expect(tokens).toEqual(["GH_TOKEN: ${{ needs.plan.outputs.main != '' && github.token || '' }}"]);
    const checkout = test.text.match(/- uses: actions\/checkout@.*\n(?:\s{8}.*\n)*/)[0];
    expect(checkout).toContain("persist-credentials: false");
  });

  it("runs npm and cargo as the runner's own user, not root", () => {
    for (const cmd of ["npm ci", "npm run build", "npm test", "cargo build --workspace", "cargo test --workspace --no-fail-fast"]) {
      expect(test.text).toContain(`- run: \${{ env.AS_USER }} ${cmd}\n`);
    }
    expect(test.text).toContain('echo "AS_USER=setpriv --reuid=ci --regid=ci --init-groups --" >> "$GITHUB_ENV"');
  });

  // The steps after cargo test: each also after a failed or cancelled run, none can fail the job, and on the runner only.
  const steps = test.text.split(/\n(?= {6}- )/).filter((s) => /^ {6}- /.test(s));
  const lastAt = steps.findIndex((s) => s.includes("cargo test --workspace --no-fail-fast"));
  const after = steps.slice(lastAt + 1);
  const named = (name) => after.find((s) => s.includes(`- name: ${name}\n`));
  const CAP = "Keep the cache at most 30 GB";

  // HT-163: this runner's own target folder, in a step's env.
  const OWN = "/cache/target-${{ runner.name }}";
  const envOf = (s, k) => s?.match(new RegExp(`\\n {8}env:\\n(?: {10}.*\\n)*? {10}${k}: (.*)\\n`))?.[1];
  // The chown to ci: the checkout, HOME, Rust, cargo's and npm's downloads and this runner's own target folder. Not all
  // of /cache: another runner may be building in its own folder, and chown -R fails on a file removed under it.
  const TO_CI = 'chown -hR ci:ci "$GITHUB_WORKSPACE" "$HOME" "$CARGO_HOME" "$RUSTUP_HOME" "$npm_config_cache" "$CACHE_TARGET"';

  it("ends with the memory peak, the 30 GB cap and root's files going back, also after a failed or cancelled run", () => {
    expect(after.map((s) => s.match(/- name: (.*)/)[1])).toEqual(["The container's memory peak", CAP, "Give the runner's files back to its user"]);
    for (const s of after) {
      expect(s).toMatch(/\n {8}if: always\(\) && runner\.environment == 'self-hosted'\n/);
      expect(s).toMatch(/\n {8}continue-on-error: true\n/);
    }
  });

  it("gives _work and the cache, with every runner's target folder in it, back to the runner's user", () => {
    expect(named("Give the runner's files back to its user")).toContain('run: chown -hR "$(stat -c %u:%g "$RUNNER_TEMP")" "$(dirname "$RUNNER_TEMP")" /cache');
    expect(OWN.startsWith("/cache/")).toBe(true);
  });

  // HT-159: the memory the kernel couldn't drop, watched from npm ci to the job's end.
  const watcher = steps.find((s) => s.includes("- name: Watch the container's memory\n"));
  const scriptOf = (s) => s.slice(s.indexOf("run: |\n") + 7).split("\n").map((l) => l.slice(10)).join("\n");
  const MB = 1024 * 1024;

  it("watches the container's memory on the runner only, after the chown to ci and before npm ci, in the background", () => {
    expect(watcher).toBeTruthy();
    expect(watcher).toMatch(/\n {8}if: steps\.run\.outputs\.test == 'true' && runner\.environment == 'self-hosted'\n/);
    const at = steps.indexOf(watcher);
    expect(steps[at - 1]).toContain(`run: ${TO_CI}`);
    expect(steps[at + 1]).toContain("- run: ${{ env.AS_USER }} npm ci\n");
    const script = scriptOf(watcher);
    expect(script).toContain("export CGROUP=/sys/fs/cgroup OUT=/tmp/memory-kept-peak");
    expect(script).toContain("setsid bash -c watch_memory < /dev/null > /dev/null 2>&1 &");
  });

  // Linux only: the watcher lists the biggest processes with procps' ps --sort, which macOS's ps doesn't have, and it
  // only ever runs in the Linux container on the self-hosted runner (HT-164).
  it.skipIf(process.platform !== "linux")("keeps the highest anon+shmem+kernel, not the latest and without the page cache, with its time and the biggest processes", () => {
    const script = scriptOf(watcher);
    const fn = script.slice(0, script.indexOf("export -f watch_memory"));
    const dir = realpathSync(mkdtempSync(join(tmpdir(), "ht159-memory-")));
    try {
      const stat = (anon) => `anon ${anon * MB}\nfile ${90000 * MB}\nkernel ${100 * MB}\nkernel_stack ${7 * MB}\nshmem ${50 * MB}\nfile_mapped ${3 * MB}\n`;
      writeFileSync(join(dir, "memory.stat"), stat(500));
      const r = run("bash", ["--noprofile", "--norc", "-c", `${fn}
put() { printf '%s' "$1" > "$CGROUP/memory.stat.new" && mv "$CGROUP/memory.stat.new" "$CGROUP/memory.stat"; }
export CGROUP="$1" OUT="$1/kept"
watch_memory > /dev/null 2>&1 & w=$!
sleep 1.5; put "$2"; sleep 2; put "$3"; sleep 2
kill "$w"`, "bash", dir, stat(2000), stat(300)]);
      expect(r.status, r.stderr).toBe(0);
      const kept = readFileSync(join(dir, "kept"), "utf8").trimEnd().split("\n");
      expect(kept[0]).toBe("2150");
      expect(kept[1]).toMatch(/^\d\d:\d\d:\d\d$/);
      expect(kept.length).toBeGreaterThanOrEqual(3);
      expect(kept.length).toBeLessThanOrEqual(7);
      for (const l of kept.slice(2)) expect(l).toMatch(/^ *\d+ MB \S/);
      expect(existsSync(join(dir, "kept.new"))).toBe(false);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
   }, 20_000);

  it.skipIf(!unix)("prints memory.peak against the 6 GB cap, the kept peak with its processes, swap, oom and oom_kill", () => {
    const step = named("The container's memory peak");
    const dir = realpathSync(mkdtempSync(join(tmpdir(), "ht159-peak-")));
    try {
      mkdirSync(join(dir, "cgroup"));
      for (const [f, v] of [["memory.max", 6 * 1024 * MB], ["memory.peak", 6 * 1024 * MB], ["memory.swap.peak", 0], ["memory.events", "low 0\nhigh 0\nmax 812\noom 0\noom_kill 0\n"]]) {
        writeFileSync(join(dir, "cgroup", f), String(v));
      }
      const script = scriptOf(step).replaceAll("/sys/fs/cgroup", join(dir, "cgroup")).replaceAll("/tmp/memory-kept-peak", join(dir, "kept"));
      const without = run("bash", ["--noprofile", "--norc", "-eo", "pipefail", "-c", script]);
      expect(without.status, without.stderr).toBe(0);
      expect(without.stdout).toContain("Memory peak: 6144 MB of 6144 MB");
      expect(without.stdout).not.toContain("couldn't drop");
      writeFileSync(join(dir, "kept"), "3644\n12:34:56\n  2100 MB rustc --crate-name gizai\n   700 MB node vitest\n");
      const r = run("bash", ["--noprofile", "--norc", "-eo", "pipefail", "-c", script]);
      expect(r.status, r.stderr).toBe(0);
      expect(r.stdout).toContain("Peak of what the kernel couldn't drop (processes, tmpfs, the kernel's own), measured every second: 3644 MB of 6144 MB, at 12:34:56 UTC.");
      expect(r.stdout).toContain("  2100 MB rustc --crate-name gizai\n   700 MB node vitest\n");
      expect(r.stdout).toContain("Swap peak: 0 MB.");
      expect(r.stdout).toMatch(/^oom 0\noom_kill 0$/m);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  // The cap's script, with /cache in a folder here, the cap at 1 MB instead of 30 GB, and this runner's own folder as
  // the step's env names it, for the runner yotech-ci-2. `old` files go in with a time an hour and a half ago (folders
  // too), as an old shared /cache/target nobody builds in any more; `locked` folders can't be read, as du finds another
  // runner's folder while that runner's build changes it.
  const HOUR = 60 * 60;
  const capScript = () => {
    const s = named(CAP);
    const body = s.slice(s.indexOf("run: |\n") + 7).split("\n").map((l) => l.slice(10)).join("\n");
    expect(body).toContain("$((30 * 1024 * 1024))");
    return body;
  };
  function cap(files, { runner = "yotech-ci-2", old = [], locked = [] } = {}) {
    const dir = realpathSync(mkdtempSync(join(tmpdir(), "ht163-cache-")));
    try {
      for (const [path, size] of Object.entries(files)) {
        mkdirSync(join(dir, path, ".."), { recursive: true });
        writeFileSync(join(dir, path), randomBytes(size));
      }
      const then = Date.now() / 1000 - 1.5 * HOUR;
      for (const path of old) {
        // The file, then each folder up to the cache, so nothing in it looks changed within the hour.
        for (let p = path; p !== "."; p = join(p, "..")) utimesSync(join(dir, p), then, then);
      }
      for (const path of locked) chmodSync(join(dir, path), 0o000);
      const own = envOf(named(CAP), "CACHE_TARGET").replace("${{ runner.name }}", runner).replaceAll("/cache", dir);
      const script = capScript().replaceAll("/cache", dir).replace("$((30 * 1024 * 1024))", "$((1024))");
      const r = run("bash", ["--noprofile", "--norc", "-eo", "pipefail", "-c", script], { env: { PATH: process.env.PATH, CACHE_TARGET: own } });
      for (const path of locked) chmodSync(join(dir, path), 0o755);
      const tops = [...new Set(Object.keys(files).map((p) => p.split("/")[0]))];
      const left = Object.fromEntries(tops.map((p) => [p, existsSync(join(dir, p))]));
      return { code: r.status, out: r.stdout + r.stderr, left, dir };
    } finally {
      for (const path of locked) if (existsSync(join(dir, path))) chmodSync(join(dir, path), 0o755);
      rmSync(dir, { recursive: true, force: true });
    }
  }
  const BIG = 2 * 1024 * 1024;
  const SMALL = 4096;
  const downloads = { "cargo/registry/crate": SMALL, "rustup/toolchain": SMALL, "npm/pkg": SMALL, "apt/pkg.deb": SMALL };

  it("names this runner's own target folder, /cache/target-<runner name>, in the cap", () => {
    expect(envOf(named(CAP), "CACHE_TARGET")).toBe(OWN);
    expect(capScript()).toContain('rm -rf "$CACHE_TARGET"');
  });

  it.skipIf(!unix)("over 30 GB empties only this runner's own target folder, and keeps the other runners' folders, Rust and the downloads (bash, Unix only)", () => {
    const r = cap({ "target-yotech-ci-2/debug/big": BIG, "target-yotech-ci/debug/a": SMALL, "target-yotech-ci-3/debug/b": SMALL, ...downloads });
    expect(r.code, r.out).toBe(0);
    expect(r.out).toContain(`Over 30 GB: ${r.dir}/target-yotech-ci-2, this runner's own target folder, is emptied`);
    expect(r.left).toEqual({ "target-yotech-ci-2": false, "target-yotech-ci": true, "target-yotech-ci-3": true, cargo: true, rustup: true, npm: true, apt: true });
  });

  it.skipIf(!unix)("never empties another runner's folder, also when that one takes the cache over 30 GB (bash, Unix only)", () => {
    const r = cap({ "target-yotech-ci-2/debug/small": SMALL, "target-yotech-ci-3/debug/big": BIG, ...downloads });
    expect(r.code, r.out).toBe(0);
    expect(r.left["target-yotech-ci-3"]).toBe(true);
    expect(r.left["target-yotech-ci-2"]).toBe(false);
  });

  it.skipIf(!unix)("still empties its own folder over 30 GB when du can't read another runner's folder (bash, Unix only)", () => {
    // As non-root a folder without rights stands in for files another runner's build removes under du. Root reads it
    // anyway; the cap must then do the same.
    const r = cap({ "target-yotech-ci-2/debug/big": BIG, "target-yotech-ci/debug/a": SMALL, ...downloads }, { locked: ["target-yotech-ci/debug"] });
    expect(r.code, r.out).toBe(0);
    expect(r.out).toContain("Over 30 GB: ");
    expect(r.left["target-yotech-ci-2"]).toBe(false);
    expect(r.left["target-yotech-ci"]).toBe(true);
  });

  it.skipIf(!unix)("leaves every folder alone under the cap, and says the cap is for /cache as a whole (bash, Unix only)", () => {
    const r = cap({ "target-yotech-ci-2/debug/small": 64 * 1024, "target-yotech-ci/debug/a": SMALL, ...downloads });
    expect(r.code, r.out).toBe(0);
    expect(r.out).not.toContain("Over 30 GB");
    expect(r.out).toMatch(/The cache holds \d+ MB of its 30720 MB, for every runner together\./);
    expect(Object.values(r.left).every(Boolean)).toBe(true);
  });

  it.skipIf(!unix)("removes the old shared /cache/target once nothing in it changed for an hour, also under the cap (bash, Unix only)", () => {
    const r = cap({ "target/debug/deps/libold.rlib": SMALL, "target-yotech-ci-2/debug/small": SMALL, ...downloads }, { old: ["target/debug/deps/libold.rlib"] });
    expect(r.code, r.out).toBe(0);
    expect(r.out).toContain(`The old shared ${r.dir}/target is gone: each runner builds in a folder of its own.`);
    expect(r.left.target).toBe(false);
    expect(r.left["target-yotech-ci-2"]).toBe(true);
  });

  it.skipIf(!unix)("keeps the old shared /cache/target while a run on the old ci.yml may still build in it (bash, Unix only)", () => {
    const r = cap({ "target/debug/deps/libold.rlib": SMALL, "target/debug/deps/libnew.rlib": SMALL, ...downloads }, { old: ["target/debug/deps/libold.rlib"] });
    expect(r.code, r.out).toBe(0);
    expect(r.out).not.toContain("is gone");
    expect(r.left.target).toBe(true);
  });

  // ---- Round 2: the checkout's target/ is a link to the build in /cache ----
  // HT-163: to this runner's own folder, /cache/target-<runner name>, as three runners share /cache.

  const all = test.text.split(/\n(?= {6}- )/).filter((s) => /^ {6}- /.test(s));
  const at = (pred) => all.findIndex(pred);
  const LINK = "The checkout's target/ in the cache";
  const TO_CI_STEP = "The tests' user owns the checkout and the cache";
  const link = () => all.find((s) => s.includes(`- name: ${LINK}\n`));
  const codeOf = (s) => s.split("\n").filter((l) => !/^\s*#/.test(l)).join("\n");

  it("links the checkout's target/ to this runner's own folder, /cache/target-<runner name>, on the runner only, after the checkout and before npm, cargo and the chown to ci", () => {
    const step = link();
    expect(step, "the link step").toBeTruthy();
    expect(step).toMatch(/\n {8}if: steps\.run\.outputs\.test == 'true' && runner\.environment == 'self-hosted'\n/);
    expect(envOf(step, "CACHE_TARGET")).toBe(OWN);
    const i = at((s) => s.includes(`- name: ${LINK}\n`));
    expect(i).toBeGreaterThan(at((s) => /- uses: actions\/checkout@/.test(s)));
    expect(i).toBeLessThan(at((s) => s.includes(`- name: ${TO_CI_STEP}\n`)));
    for (const cmd of ["npm ci", "cargo build --workspace", "cargo test --workspace --no-fail-fast"]) {
      expect(i, cmd).toBeLessThan(at((s) => s.includes(`- run: \${{ env.AS_USER }} ${cmd}\n`)));
    }
    // No step before the link builds with cargo, so nothing lands in a target/ the link then removes.
    expect(all.slice(0, i).filter((s) => /\bcargo (build|test)\b/.test(codeOf(s)))).toEqual([]);
    // The cap and the chown to ci act on the same folder, the link's target; chown -R doesn't follow the link.
    expect(envOf(named(CAP), "CACHE_TARGET")).toBe(OWN);
    const toCi = all.find((s) => s.includes(`- name: ${TO_CI_STEP}\n`));
    expect(envOf(toCi, "CACHE_TARGET")).toBe(OWN);
    expect(toCi).toContain(`run: ${TO_CI}\n`);
  });

  it("makes and uses no shared /cache/target: only the cap names it, to remove the old one", () => {
    const shared = all.filter((s) => /\/cache\/target(?![-\w])/.test(codeOf(s))).map((s) => s.match(/- (?:name|run|uses): (.*)/)[1]);
    expect(shared).toEqual([CAP]);
    expect(codeOf(test.text.slice(0, test.text.indexOf("\n    steps:\n")))).not.toMatch(/\/cache\/target(?![-\w])/);
  });

  // The link step's script, run with bash in scratch git repositories standing in for two runners' checkouts (on the
  // runners both are /__w/hersir/hersir in their containers), with /cache in a folder here and the step's CACHE_TARGET
  // for each runner. It runs as each run would: once, again, and again after the next run's checkout cleans
  // (git clean -ffdx).
  it.skipIf(!unix)("builds land in this runner's own folder through the checkout's target/, never in another runner's, and the next checkout's clean removes only the link (bash and git, Unix only)", () => {
    const body = (() => {
      const s = link();
      return s.slice(s.indexOf("run: |\n") + 7).split("\n").map((l) => l.slice(10)).join("\n");
    })();
    expect(body).toContain('ln -s "$CACHE_TARGET" "$GITHUB_WORKSPACE/target"');
    const dir = realpathSync(mkdtempSync(join(tmpdir(), "ht163-link-")));
    try {
      const cache = join(dir, "cache");
      mkdirSync(cache);
      const own = (runner) => envOf(link(), "CACHE_TARGET").replace("${{ runner.name }}", runner).replaceAll("/cache", cache);
      const checkout = (name) => {
        const ws = join(dir, name);
        mkdirSync(ws);
        const env = { PATH: process.env.PATH, HOME: dir, GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1", GITHUB_WORKSPACE: ws };
        const git = (...args) => {
          const r = run("git", ["-c", "user.name=QA", "-c", "user.email=qa@invalid", ...args], { cwd: ws, env });
          expect(r.status, r.stderr).toBe(0);
          return r.stdout;
        };
        const step = (runner) => {
          const r = run("bash", ["--noprofile", "--norc", "-c", body.replaceAll("/cache", cache)], { env: { ...env, CACHE_TARGET: own(runner) } });
          expect(r.status, r.stdout + r.stderr).toBe(0);
        };
        git("init", "-q");
        writeFileSync(join(ws, ".gitignore"), read(".gitignore"));
        writeFileSync(join(ws, "Cargo.toml"), "[workspace]\n");
        git("add", ".");
        git("commit", "-qm", "the checkout");
        return { ws, git, step };
      };
      const { ws, git, step } = checkout("ws");
      // A target/ folder left in the checkout goes; the link takes its place.
      mkdirSync(join(ws, "target/debug"), { recursive: true });
      writeFileSync(join(ws, "target/debug/stale"), "old");

      step("yotech-ci");
      expect(lstatSync(join(ws, "target")).isSymbolicLink()).toBe(true);
      expect(realpathSync(join(ws, "target"))).toBe(join(cache, "target-yotech-ci"));
      expect(existsSync(join(cache, "target-yotech-ci/debug/stale"))).toBe(false);
      // What cargo builds in the checkout's target/ is in this runner's folder, where the tests find it.
      mkdirSync(join(ws, "target/debug"), { recursive: true });
      writeFileSync(join(ws, "target/debug/hersir-mcp"), "the shim");
      expect(readFileSync(join(cache, "target-yotech-ci/debug/hersir-mcp"), "utf8")).toBe("the shim");
      expect(git("status", "--porcelain")).toBe("");

      // Another runner's checkout, at the same time: its build lands in its own folder and sees none of the first's.
      const other = checkout("ws-2");
      other.step("yotech-ci-2");
      expect(realpathSync(join(other.ws, "target"))).toBe(join(cache, "target-yotech-ci-2"));
      expect(existsSync(join(other.ws, "target/debug/hersir-mcp"))).toBe(false);
      mkdirSync(join(other.ws, "target/debug"), { recursive: true });
      writeFileSync(join(other.ws, "target/debug/hersir-mcp"), "main's shim");
      expect(readFileSync(join(ws, "target/debug/hersir-mcp"), "utf8")).toBe("the shim");
      expect(existsSync(join(cache, "target"))).toBe(false);

      // Again (a second step run in the same checkout): one link, one exclude line.
      step("yotech-ci");
      expect(readFileSync(join(ws, ".git/info/exclude"), "utf8").split("\n").filter((l) => l === "/target")).toEqual(["/target"]);
      expect(git("status", "--porcelain")).toBe("");

      // The next run's checkout cleans: only the link goes, the build stays in the cache.
      git("clean", "-ffdx");
      expect(lstatExists(join(ws, "target"))).toBe(false);
      expect(readFileSync(join(cache, "target-yotech-ci/debug/hersir-mcp"), "utf8")).toBe("the shim");
      step("yotech-ci");
      expect(readFileSync(join(ws, "target/debug/hersir-mcp"), "utf8")).toBe("the shim");

      // Over the cap this runner's folder is emptied; its next run's step makes it again, so cargo has a folder.
      rmSync(join(cache, "target-yotech-ci"), { recursive: true, force: true });
      git("clean", "-ffdx");
      step("yotech-ci");
      expect(lstatSync(join(cache, "target-yotech-ci")).isDirectory()).toBe(true);
      expect(realpathSync(join(ws, "target"))).toBe(join(cache, "target-yotech-ci"));
      expect(readFileSync(join(cache, "target-yotech-ci-2/debug/hersir-mcp"), "utf8")).toBe("main's shim");
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  // ---- Round 3: root's git and a checkout the runner's user owns ----
  // From the second run on the checkout belongs to the runner's user (the last step gives it back), and the steps before
  // the chown to ci run git as root. Git refuses another user's repository ("dubious ownership") unless safe.directory
  // names it; Check get.sh fetches from the checkout (HERSIR_REPO), and git 2.43 (Ubuntu 24.04's) checks its .git then.

  const FIRST = "The container's packages and the tests' user";
  const CHOWN = "The tests' user owns the checkout and the cache";
  const code = (s) => s.split("\n").filter((l) => !/^\s*#/.test(l)).join("\n");
  const safeLines = () => code(all.find((s) => s.includes(`- name: ${FIRST}\n`))).split("\n").map((l) => l.trim()).filter((l) => l.startsWith("git config --global --add safe.directory"));

  it("marks the checkout and its .git safe for root's git in the first step on the runner, before the checkout", () => {
    expect(safeLines()).toEqual(['git config --global --add safe.directory "$GITHUB_WORKSPACE"', 'git config --global --add safe.directory "$GITHUB_WORKSPACE/.git"']);
    const first = all.find((s) => s.includes(`- name: ${FIRST}\n`));
    expect(first).toMatch(/\n {8}if: runner\.environment == 'self-hosted' && needs\.plan\.outputs\.test != 'false'\n/);
    expect(at((s) => s.includes(`- name: ${FIRST}\n`))).toBeLessThan(at((s) => /- uses: actions\/checkout@/.test(s)));
  });

  // Round 5: Ubuntu 24.04's own git (2.43) exits 1 without a word when another process holds index.lock, where GitHub's
  // ubuntu-24.04 image has git from the git-core PPA, which names the lock (worktree_flow_test::a_held_index_keeps_the_
  // worktree_and_loses_no_change counts on it). The container takes its git from that PPA too.
  it("installs git from the git-core PPA in the first step on the runner, as GitHub's ubuntu-24.04 image has it", () => {
    const lines = code(all.find((s) => s.includes(`- name: ${FIRST}\n`))).split("\n").map((l) => l.trim());
    const ppa = lines.findIndex((l) => /^add-apt-repository -y ppa:git-core\/ppa$/.test(l));
    expect(ppa, "add-apt-repository -y ppa:git-core/ppa").toBeGreaterThan(0);
    // add-apt-repository is installed first, and apt reads the PPA's list before git is installed.
    const props = lines.findIndex((l) => /^apt-get install .*\bsoftware-properties-common\b/.test(l));
    expect(props, "software-properties-common installed").toBeGreaterThanOrEqual(0);
    expect(props).toBeLessThan(ppa);
    const after = lines.slice(ppa + 1);
    const update = after.findIndex((l) => l === "apt-get update");
    const git = after.findIndex((l, i) => /^apt-get install\b/.test(l) && /(^|\s)git(\s|$)/.test(after.slice(i, i + 4).join(" ").replace(/\\/g, " ")));
    expect(update, "apt-get update after the PPA").toBeGreaterThanOrEqual(0);
    expect(git, "git installed after the PPA").toBeGreaterThan(update);
    // git is not installed before the PPA is there.
    const before = lines.slice(0, ppa);
    expect(before.filter((l, i) => /^apt-get install\b/.test(l) && /(^|\s)git(\s|$)/.test(before.slice(i, i + 4).join(" ").replace(/\\/g, " ")))).toEqual([]);
  });

  it("runs every root step with git, get.sh or install.sh on the runner after safe.directory is set and before the chown to ci", () => {
    const first = at((s) => s.includes(`- name: ${FIRST}\n`));
    const chown = at((s) => s.includes(`- name: ${CHOWN}\n`));
    expect(first).toBeGreaterThanOrEqual(0);
    expect(chown).toBeGreaterThan(first);
    const rootGit = all
      .map((s, i) => ({ s, i, name: s.match(/- (?:name|run|uses): (.*)/)[1] }))
      .filter(({ s, i }) => i !== first && !/^ {6}- uses: /.test(s) &&!/runner\.os == 'Windows'/.test(s) && !/runner\.environment == 'github-hosted'/.test(s))
      .filter(({ s }) => !code(s).includes("env.AS_USER") && /\bgit\b|get\.sh|install\.sh/.test(code(s).replace(/safe\.directory|\.git\/info\/exclude/g, "")));
    expect(rootGit.map((r) => r.name)).toEqual(expect.arrayContaining(["Git identity for the tests", "Check install.sh", "Check get.sh"]));
    for (const { i, name } of rootGit) {
      expect(i, name).toBeGreaterThan(first);
      expect(i, name).toBeLessThan(chown);
    }
    // After the chown, git runs only as ci (AS_USER), which owns the checkout.
    const late = all.slice(chown + 1).filter((s) => !code(s).includes("env.AS_USER") && /\bgit\b|get\.sh/.test(code(s)));
    expect(late).toEqual([]);
  });

  // The first step's safe.directory lines, then Check get.sh's fetch from the checkout and git -C in it, as root in a
  // user namespace where the checkout belongs to uid 1000, as on the runner. Needs unprivileged user namespaces with
  // subordinate uids (unshare --map-auto); skipped where they are off, as on GitHub's ubuntu-24.04 and in the container
  // (canUnshareRoot says why that probe ignores the output and has a time limit).
  const canUnshare = canUnshareRoot();
  it.skipIf(!canUnshare)("lets root fetch from and read a checkout the runner's user owns, and git refuses it without them (unshare, Linux only)", () => {
    const dir = realpathSync(mkdtempSync(join(tmpdir(), "ht144-safe-")));
    try {
      const ws = join(dir, "ws");
      const env = { PATH: process.env.PATH, HOME: join(dir, "home"), GIT_CONFIG_NOSYSTEM: "1", GITHUB_WORKSPACE: ws, LC_ALL: "C" };
      mkdirSync(env.HOME);
      const setup = [
        `git init -q "${ws}"`,
        `git -C "${ws}" -c user.name=QA -c user.email=qa@invalid commit -q --allow-empty -m "the checkout"`,
        `chown -R 1000:1000 "${ws}"`,
      ].join(" && ");
      // As in Check get.sh: get.sh's src_git fetch from HERSIR_REPO, then git -C in the checkout.
      const use = `git init -q "${dir}/src-$1" && git -C "${dir}/src-$1" fetch -q --depth 1 -- "$GITHUB_WORKSPACE" HEAD && git -C "$GITHUB_WORKSPACE" rev-parse HEAD`;
      const asRoot = (script, tag) => run("unshare", ["--map-auto", "--map-root-user", "bash", "--noprofile", "--norc", "-ec", script, "bash", tag], { env });
      const init = asRoot(setup, "setup");
      expect(init.status, init.stderr).toBe(0);

      const without = asRoot(use, "without");
      expect(without.status).not.toBe(0);
      expect(without.stderr).toContain("dubious ownership");

      const withLines = asRoot(`${safeLines().join("\n")}\n${use}`, "with");
      expect(withLines.status, withLines.stderr).toBe(0);
      expect(withLines.stdout.trim()).toMatch(/^[0-9a-f]{40}$/);
    } finally {
      // Files of uid 1000 inside the namespace are a subordinate uid here: remove them from inside it.
      run("unshare", ["--map-auto", "--map-root-user", "rm", "-rf", dir]);
      rmSync(dir, { recursive: true, force: true });
    }
  });
});

function lstatExists(path) {
  try {
    lstatSync(path);
    return true;
  } catch {
    return false;
  }
}

// ---- One run per branch, pins, docs ----

describe("one run per branch, every action pinned, and the docs", () => {
  it("cancels the older run of the same branch or pull request when a newer push comes", () => {
    const ci = read(".github/workflows/ci.yml");
    expect(ci).toMatch(/\nconcurrency:\n {2}group: ci-\$\{\{ github\.ref \}\}\n {2}cancel-in-progress: true\n/);
  });

  it("pins every action of every workflow by a 40-character SHA, with its version in a comment", () => {
    for (const f of WORKFLOWS) {
      for (const m of read(`.github/workflows/${f}`).matchAll(/^\s*(?:- )?uses: (\S+)(.*)$/gm)) {
        if (m[1].startsWith("./")) continue;
        expect(m[1], `${f}: ${m[0].trim()}`).toMatch(/^[\w.-]+\/[\w./-]+@[0-9a-f]{40}$/);
        expect(m[2], `${f}: ${m[0].trim()}`).toMatch(/^ # \S+/);
      }
    }
  });

  it("keeps no runner token in the repository", () => {
    for (const f of [...WORKFLOWS.map((w) => `.github/workflows/${w}`), "docs/CI.md", "docs/RELEASING.md", "AGENTS.md"]) {
      expect(read(f), f).not.toMatch(/--token\s+[A-Z0-9]{20,}/);
      expect(read(f), f).not.toMatch(/\bgh[pousr]_[A-Za-z0-9]{20,}/);
    }
  });

  it("docs/CI.md has the steps, the costs, the computer off, safety, removal and the way back", () => {
    const doc = read("docs/CI.md");
    expect(doc).toContain("gh api -X PATCH orgs/Yotech-AI/actions/runner-groups/1 -F allows_public_repositories=true");
    expect(doc).toContain("`runs-on: [self-hosted, linux, yotech-ci]`");
    expect(doc).toContain("gh api -X PUT repos/Yotech-AI/hersir/actions/permissions/fork-pr-contributor-approval -f approval_policy=all_external_contributors");
    for (const heading of ["## Where each job runs", "## Setting it up (Jefsev, once)", "## What it costs this computer", "## While the computer is off", "## The runner's state", "## Safety", "## Removing the old runner `hersir`", "## Leaving `yotech-ci`", "## Back to GitHub's runners"]) {
      expect(doc).toContain(heading);
    }
    expect(doc).toContain("--cpus 4 --memory 6g");
    expect(doc).not.toContain("--memory 8g");
    expect(doc).toContain("`~/actions-runner/hersir/cache`, mounted at `/cache`");
    expect(doc).toContain("24 hours");
    expect(doc).toContain("systemctl status actions.runner.Yotech-AI.yotech-ci.service");
    expect(doc).toContain("`runs-on` becomes `${{ needs.plan.outputs.main != '' && 'ubuntu-24.04' || matrix.os }}` again");
    for (const f of ["release-builds.yml", "deploy-web.yml", "install.yml", "one-line.yml"]) expect(doc).toContain(f);
  });

  it("docs/CI.md names the three runners, a target folder for each and why, and the 30 GB cap", () => {
    const doc = read("docs/CI.md");
    expect(doc).toContain("`yotech-ci`, `yotech-ci-2` and `yotech-ci-3`");
    expect(doc).toContain("`target-<runner name>/`");
    expect(doc).toContain("HT-163");
    expect(doc).toContain("- **At most 30 GB:**");
    expect(doc).not.toMatch(/\b20 GB\b/);
  });

  it("RELEASING.md links to it and AGENTS.md says it in its CI section", () => {
    const releasing = read("docs/RELEASING.md");
    expect(releasing).toContain("](CI.md)");
    expect(releasing).toContain("on `yotech-ci`, the Yotech-AI organisation's self-hosted runner, in a Docker container with 4 CPUs and 6 GB");
    expect(releasing).not.toContain("runner `hersir`");
    const agents = read("AGENTS.md");
    const ciSection = agents.slice(agents.indexOf("## CI"), agents.indexOf("\n## ", agents.indexOf("## CI") + 1));
    expect(ciSection).toContain("`docs/CI.md`");
    expect(ciSection).toContain("runner `yotech-ci` on Jefsev's PC, Docker, 6 GB");
    expect(ciSection).not.toContain("runner `hersir`");
  });
});

// ---- Round 4: no child process can hold npm test ----
// On the runner npm test hung for 87 minutes in this file: in the container, the unshare probe waited for ever.

describe("every child process of this file has a time limit", () => {
  const linux = process.platform === "linux";

  it("starts children only through run() and canUnshareRoot(), both with a timeout", () => {
    const src = read("scripts/self-hosted-ci.test.mjs");
    expect(src.match(/^import .* from "node:child_process";$/gm)).toEqual(['import { spawnSync } from "node:child_process";']);
    const calls = src.split("\n").filter((l) => new RegExp("spawn" + "Sync\\(").test(l) && !/^\s*\/\//.test(l));
    expect(calls).toHaveLength(2);
    for (const l of calls) expect(l, l.trim()).toMatch(/\btimeout\b/);
  });

  it.skipIf(!unix)("fails a child that doesn't finish, naming it, instead of waiting (Unix only)", () => {
    const t = Date.now();
    expect(() => run("sleep", ["30"], { timeout: 300 })).toThrow(/^sleep 30… didn't finish within 300 ms$/);
    expect(Date.now() - t).toBeLessThan(5000);
  });

  // A fake unshare on PATH that does what Docker's does with --map-auto: it fails, and a process it started keeps its
  // output open (sleep stands in for the helper). The probe must come back at once, with false.
  function fakeUnshare(body, probe) {
    const dir = realpathSync(mkdtempSync(join(tmpdir(), "ht144-unshare-")));
    const pids = join(dir, "pids");
    try {
      writeFileSync(join(dir, "unshare"), `#!/bin/sh\n${body}\n`, { mode: 0o755 });
      const t = Date.now();
      const ok = probe({ PATH: `${dir}:${process.env.PATH}`, PIDS: pids });
      return { ok, ms: Date.now() - t };
    } finally {
      // End the exact processes the fake started, then the folder.
      for (const pid of existsSync(pids) ? readFileSync(pids, "utf8").split("\n").filter(Boolean) : []) {
        try {
          process.kill(Number(pid), "SIGKILL");
        } catch {}
      }
      rmSync(dir, { recursive: true, force: true });
    }
  }

  it.skipIf(!linux)("the unshare probe returns false at once where unshare fails and leaves its output open, as in Docker (Linux only)", () => {
    const r = fakeUnshare('sleep 30 &\necho $! >> "$PIDS"\necho "unshare: unshare failed: Operation not permitted" >&2\nexit 1', (env) => canUnshareRoot(env));
    expect(r.ok).toBe(false);
    expect(r.ms).toBeLessThan(5000);
  });

  it.skipIf(!linux)("the unshare probe gives up on an unshare that never finishes (Linux only)", () => {
    const r = fakeUnshare('echo $$ >> "$PIDS"\nexec sleep 30', (env) => canUnshareRoot(env, 300));
    expect(r.ok).toBe(false);
    expect(r.ms).toBeLessThan(5000);
  });

  it.skipIf(!linux)("the unshare probe says yes where both forms work", () => {
    expect(fakeUnshare("exit 0", (env) => canUnshareRoot(env)).ok).toBe(true);
  });
});
