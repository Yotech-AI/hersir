// HT-124 QA: a release in one go. scripts/release.sh runs as it is, with the system's bash, git and node, against a
// stand-in for gh (written below in Node.js) that keeps a fake GitHub in a scratch folder: its pull requests, their CI and
// Install runs (each run's attempts, jobs, failed log and annotations, as a scenario says), the releases and Release
// builds' runs. Its pull requests merge for real, with a merge commit, into a local bare repository that is the scratch
// checkout's origin. Never the real GitHub: HERSIR_RELEASE_REPO names a repository only the stand-in knows, gh is the
// stand-in first on PATH, HOME is a scratch folder, and the origin is a local folder.
// Also scripts/bump-version.mjs, on this repository's own five version files in a scratch repository. Not on Windows,
// where the scripts don't run.
import { spawnSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const unix = process.platform !== "win32";
const scratch = realpathSync(mkdtempSync(join(tmpdir(), "release-sh-")));
afterAll(() => rmSync(scratch, { recursive: true, force: true }));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
let dirs = 0;
const fresh = (name) => {
  const dir = join(scratch, `${name}-${++dirs}`);
  mkdirSync(dir, { recursive: true });
  return dir;
};

const FILES = ["Cargo.toml", "Cargo.lock", "package.json", "package-lock.json", "src-tauri/tauri.conf.json"];
const NOW = JSON.parse(read("package.json")).version;
const [MAJOR, MINOR] = NOW.split(".").map(Number);
const NEXT = `${MAJOR}.${MINOR + 1}.0`;
const TAG = `v${NEXT}`;
const REPO = "QA-test/hersir-fake";
// Git without the user's own settings: no signing, no hooks, a fixed name.
const GIT_ENV = {
  GIT_CONFIG_GLOBAL: "/dev/null",
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_AUTHOR_NAME: "QA",
  GIT_AUTHOR_EMAIL: "qa@hersir.invalid",
  GIT_COMMITTER_NAME: "QA",
  GIT_COMMITTER_EMAIL: "qa@hersir.invalid",
};

function git(cwd, ...args) {
  const r = spawnSync("git", args, { cwd, encoding: "utf8", env: { ...process.env, ...GIT_ENV } });
  if (r.status !== 0) throw new Error(`git ${args.join(" ")}: ${r.stderr}`);
  return r.stdout.trim();
}
function write(dir, files) {
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
}

// ---- scripts/bump-version.mjs ----

// A repository with this repository's five version files and a README, at its version now.
function versionRepo() {
  const dir = fresh("bump");
  git(dir, "init", "-q", "-b", "main");
  write(dir, Object.fromEntries(FILES.map((f) => [f, read(f)])));
  write(dir, { "README.md": "# Hersir\n" });
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "main");
  return dir;
}
const bumpVersion = (dir, ...args) => {
  const r = spawnSync(process.execPath, [join(ROOT, "scripts/bump-version.mjs"), ...args], { cwd: dir, encoding: "utf8" });
  return { code: r.status, out: r.stdout, err: r.stderr };
};
const versionOnly = (dir, base, head) =>
  spawnSync(process.execPath, [join(ROOT, "scripts/version-only.mjs"), base, head], { cwd: dir, encoding: "utf8" });

describe("scripts/bump-version.mjs: the five version files, as version-only.mjs accepts a bump (HT-124)", () => {
  it(`bumps this repository's own files from ${NOW} to ${NEXT}, changing only version lines, and version-only.mjs says version only`, () => {
    const dir = versionRepo();
    const r = bumpVersion(dir, NEXT);
    expect(r.code, r.err).toBe(0);
    expect(r.out).toMatch(new RegExp(`^Bumped Hersir from ${NOW.replaceAll(".", "\\.")} to ${NEXT.replaceAll(".", "\\.")} in Cargo\\.toml, Cargo\\.lock, package\\.json, package-lock\\.json, src-tauri/tauri\\.conf\\.json \\(Cargo\\.lock: `));
    git(dir, "checkout", "-q", "-b", "bump");
    git(dir, "commit", "-q", "-am", `Bump version to ${NEXT}`);
    expect(git(dir, "diff", "--name-only", "main", "bump").split("\n").sort()).toEqual([...FILES].sort());
    // each changed line only swaps the version, and no line comes or goes
    const diff = git(dir, "diff", "-U0", "main", "bump");
    const removed = diff.split("\n").filter((l) => l.startsWith("-") && !l.startsWith("---"));
    const added = diff.split("\n").filter((l) => l.startsWith("+") && !l.startsWith("+++"));
    expect(added).toHaveLength(removed.length);
    removed.forEach((l, i) => expect(added[i]).toBe(`+${l.slice(1).replace(`"${NOW}"`, `"${NEXT}"`)}`));
    const only = versionOnly(dir, "main", "bump");
    expect(only.status, only.stdout + only.stderr).toBe(0);
    expect(JSON.parse(readFileSync(join(dir, "src-tauri/tauri.conf.json"), "utf8")).version).toBe(NEXT);
    expect(JSON.parse(readFileSync(join(dir, "package-lock.json"), "utf8")).packages[""].version).toBe(NEXT);
  });

  it("at that version already: says so, exit 0, changes nothing", () => {
    const dir = versionRepo();
    const r = bumpVersion(dir, NOW);
    expect(r.code).toBe(0);
    expect(r.out).toBe(`Hersir is at ${NOW} already.\n`);
    expect(git(dir, "status", "--porcelain")).toBe("");
  });

  it.each([
    ["an older version", `${MAJOR}.${MINOR - 1}.9`, /isn't newer than/],
    ["not MAJOR.MINOR.PATCH", "1.2", /Usage: node scripts\/bump-version\.mjs X\.Y\.Z/],
    ["a v in front", `v${NEXT}`, /Usage/],
  ])("%s: exit 1, says why, writes nothing", (_, version, why) => {
    const dir = versionRepo();
    const r = bumpVersion(dir, version);
    expect(r.code).toBe(1);
    expect(r.err).toMatch(why);
    expect(git(dir, "status", "--porcelain")).toBe("");
  });

  it("a file missing, or the version elsewhere in a JSON file than its own places: exit 1, writes nothing", () => {
    const dir = versionRepo();
    rmSync(join(dir, "package.json"));
    const missing = bumpVersion(dir, NEXT);
    expect(missing.code).toBe(1);
    expect(missing.err).toContain("There is no package.json here: run it at the repository's root.");
    git(dir, "checkout", "-q", "--", "package.json");
    const conf = JSON.parse(read("src-tauri/tauri.conf.json"));
    // the version once more, before its own line: the line bump-version finds first isn't the version
    write(dir, { "src-tauri/tauri.conf.json": `${JSON.stringify({ other: { version: NOW }, ...conf }, null, 2)}\n` });
    git(dir, "commit", "-q", "-am", "the version twice");
    const twice = bumpVersion(dir, NEXT);
    expect(twice.code).toBe(1);
    expect(twice.err).toContain("src-tauri/tauri.conf.json's version isn't where bump-version looked: bump it by hand (docs/RELEASING.md).");
    expect(git(dir, "status", "--porcelain")).toBe("");
  });
});

// ---- scripts/release.sh against a fake GitHub ----

// The stand-in gh. Its state is $GH_STATE/state.json; each call goes to $GH_STATE/calls as JSON. A pull request's CI and
// Install runs start when it opens, a release's Release builds run when it is created; each run's attempts come from
// $GH_STATE/scenario.json: { main | production | release: { <workflow>: [attempt, …] } }, an attempt being "success" or
// { jobs: { <job>: { conclusion, tests, error, annotation } } }. A run that is re-run takes its next attempt (the last
// one again after the end). Runs are done at once: gh run watch says how the current attempt ended.
const FAKE_GH = String.raw`#!/usr/bin/env node
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");
const dir = process.env.GH_STATE;
const args = process.argv.slice(2);
fs.appendFileSync(path.join(dir, "calls"), JSON.stringify(args) + "\n");
const file = path.join(dir, "state.json");
const state = JSON.parse(fs.readFileSync(file, "utf8"));
const scenario = JSON.parse(fs.readFileSync(path.join(dir, "scenario.json"), "utf8"));
const save = () => fs.writeFileSync(file, JSON.stringify(state, null, 2));
const opt = (name) => { const i = args.indexOf(name); return i < 0 ? undefined : args[i + 1]; };
const has = (name) => args.includes(name);
const git = (...a) => execFileSync("git", a, { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }).trim();
const origin = process.env.GH_ORIGIN;
const fail = (why, code = 1) => { process.stderr.write(why + "\n"); process.exit(code); };
function answer(value) {
  const json = JSON.stringify(value);
  if (opt("--jq") !== undefined) process.stdout.write(execFileSync("jq", ["-r", opt("--jq")], { input: json, encoding: "utf8" }));
  else process.stdout.write(typeof value === "string" ? value + "\n" : json + "\n");
  process.exit(0);
}
if (opt("--repo") !== undefined && opt("--repo") !== process.env.HERSIR_RELEASE_REPO) fail("HTTP 404: Not Found (another repository)");
const url = (kind, id) => "https://github.invalid/" + process.env.HERSIR_RELEASE_REPO + "/" + kind + "/" + id;
const JOBS = {
  CI: ["What to test", "ubuntu-24.04", "windows-latest", "macos-15", "CI result"],
  Install: ["Version only?", "ready-made / build linux-x86_64", "signed test release", "install on ubuntu-24.04"],
  "Release builds": ["What to build", "builds / build linux-x86_64", "upload to the release"],
};
const attemptOf = (run) => run.attempts[Math.min(run.attempt, run.attempts.length) - 1];
function view(run) {
  const now = attemptOf(run);
  const jobs = run.jobs ?? JOBS[run.workflowName].map((name, i) => {
    const bad = now === "success" ? undefined : now.jobs[name];
    return { databaseId: run.id * 100 + i, name, status: "completed", conclusion: bad ? bad.conclusion : "success" };
  });
  const conclusion = run.status !== "completed" ? null : jobs.every((j) => j.conclusion === "success" || j.conclusion === "skipped") ? "success" : "failure";
  return { databaseId: run.id, workflowName: run.workflowName, headSha: run.headSha, headBranch: run.headBranch, event: run.event,
    createdAt: run.createdAt, displayTitle: run.displayTitle, status: run.status, conclusion, attempt: run.attempt, url: url("actions/runs", run.id), jobs };
}
function startRun(workflowName, headSha, event, kind, extra = {}) {
  const id = state.next++;
  state.runs.push({ id, workflowName, headSha, event, status: "completed", attempt: 1,
    attempts: (scenario[kind] && scenario[kind][workflowName]) || ["success"], createdAt: new Date().toISOString(), ...extra });
  return id;
}
const [a, b] = args;
const run = (id) => state.runs.find((r) => String(r.id) === String(id)) || fail("HTTP 404: no run " + id);
switch (a + " " + b) {
  case "auth status": process.exit(0);
  case "repo view": answer({ hasDiscussionsEnabled: process.env.FAKE_DISCUSSIONS !== "false" });
  case "pr list": {
    const st = opt("--state");
    answer(state.prs.filter((p) => p.base === opt("--base") && p.head === opt("--head") && (st === "all" || p.state.toLowerCase() === st))
      .sort((x, y) => y.number - x.number).map((p) => ({ number: p.number, state: p.state, title: p.title })));
  }
  case "pr create": {
    if (has("--label")) fail("could not add label: 'release' not found");
    const base = opt("--base"), head = opt("--head");
    const number = state.next++;
    const headSha = git("--git-dir", origin, "rev-parse", "refs/heads/" + head);
    state.prs.push({ number, base, head, headSha, title: opt("--title"), body: opt("--body"), state: "OPEN" });
    startRun("CI", headSha, "pull_request", base);
    startRun("Install", headSha, "pull_request", base);
    save();
    answer(url("pull", number));
  }
  case "pr view": {
    const p = state.prs.find((x) => String(x.number) === args[2]) || fail("no pull request " + args[2]);
    answer({ headRefOid: git("--git-dir", origin, "rev-parse", "refs/heads/" + p.head) });
  }
  case "pr merge": {
    const p = state.prs.find((x) => String(x.number) === args[2]);
    if (!has("--merge")) fail("QA: merge only with a merge commit");
    const work = path.join(dir, "work");
    if (!fs.existsSync(work)) git("clone", "-q", origin, work);
    git("-C", work, "fetch", "-q", "origin");
    git("-C", work, "checkout", "-q", "-B", p.base, "origin/" + p.base);
    git("-C", work, "merge", "-q", "--no-ff", "-m", "Merge pull request #" + p.number + " from " + p.head, "origin/" + p.head);
    git("-C", work, "push", "-q", "origin", p.base);
    p.state = "MERGED";
    save();
    process.exit(0);
  }
  case "run list": {
    const names = { "release-builds.yml": "Release builds", "one-line.yml": "One-line install", "deploy-web.yml": "Deploy app.hersir.dev" };
    answer(state.runs.filter((r) => (!opt("--commit") || r.headSha === opt("--commit")) && (!opt("--event") || r.event === opt("--event"))
      && (!opt("--workflow") || r.workflowName === names[opt("--workflow")])).sort((x, y) => y.id - x.id).map(view));
  }
  case "run view": {
    const r = run(args[2]);
    if (has("--log-failed")) {
      const now = attemptOf(r);
      if (now === "success") process.exit(0);
      for (const [job, bad] of Object.entries(now.jobs)) {
        for (const line of bad.lines || []) process.stdout.write(job + "\tRun tests\t2026-12-17T10:00:00.1234567Z " + line + "\n");
        for (const t of bad.tests || []) process.stdout.write(job + "\tRun tests\t2026-12-17T10:00:00.1234567Z test " + t + " ... FAILED\n");
        if (bad.error) process.stdout.write(job + "\tRun tests\t2026-12-17T10:00:01.0000000Z ##[error]" + bad.error + "\n");
      }
      process.exit(0);
    }
    answer(view(r));
  }
  case "run watch": {
    const r = run(args[2]);
    if (!has("--exit-status")) fail("QA: watch with --exit-status");
    const v = view(r);
    if (v.conclusion === "success" && r.workflowName === "Release builds") {
      const rel = state.releases[r.headBranch];
      for (const name of ["hersir-" + rel.version + "-linux-x86_64.tar.gz", "hersir-" + rel.version + "-macos-arm64.tar.gz",
        "hersir-" + rel.version + "-windows-x86_64.zip", "hersir-web-" + rel.version + ".zip", "SHA256SUMS"]) rel.assets[name] = new Date().toISOString();
      save();
    }
    process.exit(v.conclusion === "success" ? 0 : 1);
  }
  case "run rerun": {
    const r = run(args[2]);
    if (!has("--failed")) fail("QA: re-run the failed jobs only");
    r.attempt++;
    save();
    process.exit(0);
  }
  case "release view": {
    const rel = state.releases[args[2]];
    if (!rel) fail("release not found");
    answer({ assets: Object.entries(rel.assets).map(([name, updatedAt]) => ({ name, updatedAt })) });
  }
  case "release create": {
    const tag = args[2];
    if (state.releases[tag]) fail("a release with the same tag name already exists: " + tag);
    const target = opt("--target");
    const sha = git("--git-dir", origin, "rev-parse", "refs/heads/" + target);
    state.releases[tag] = { version: tag.slice(1), target, sha, notes: fs.readFileSync(opt("--notes-file"), "utf8"), assets: {} };
    startRun("Release builds", sha, "release", "release", { headBranch: tag });
    save();
    answer(url("releases/tag", tag));
  }
  default:
    if (a === "api") {
      const m = /check-runs\/(\d+)\/annotations$/.exec(b);
      if (m) {
        const id = Math.floor(Number(m[1]) / 100), r = run(id), now = attemptOf(r);
        const job = view(r).jobs.find((j) => j.databaseId === Number(m[1]));
        const bad = now === "success" ? undefined : now.jobs[job.name];
        answer(bad && bad.annotation ? [{ message: bad.annotation }] : []);
      }
    }
    fail("HTTP 404: Not Found (" + args.join(" ") + ")");
}
`;

// A fake GitHub and a checkout: origin, a bare repository with main and production at this repository's five version
// files (at its version now) and a README; the checkout, a clone of it on the card's branch; gh, the stand-in first on PATH.
function world({ scenario = {} } = {}) {
  const dir = fresh("world");
  const origin = join(dir, "origin.git");
  git(dir, "init", "-q", "--bare", "-b", "main", origin);
  const seed = join(dir, "seed");
  git(dir, "clone", "-q", origin, seed);
  write(seed, Object.fromEntries(FILES.map((f) => [f, read(f)])));
  write(seed, { "README.md": "# Hersir\n" });
  git(seed, "add", "-A");
  git(seed, "commit", "-q", "-m", "Hersir as it is");
  git(seed, "push", "-q", "origin", "HEAD:main", "HEAD:production");
  // main moves on after the last release: a change that is in this release
  write(seed, { "README.md": "# Hersir\n\nA change for the next release.\n" });
  git(seed, "commit", "-q", "-am", "A change for the next release");
  git(seed, "push", "-q", "origin", "HEAD:main");
  const work = join(dir, "work");
  git(dir, "clone", "-q", origin, work);
  git(work, "checkout", "-q", "-b", "hersir/ht-200-release");
  const state = join(dir, "gh");
  mkdirSync(join(state, "bin"), { recursive: true });
  writeFileSync(join(state, "bin/gh"), FAKE_GH);
  chmodSync(join(state, "bin/gh"), 0o755);
  writeFileSync(join(state, "state.json"), JSON.stringify({ next: 500, prs: [], runs: [], releases: {} }));
  writeFileSync(join(state, "scenario.json"), JSON.stringify(scenario));
  writeFileSync(join(state, "calls"), "");
  mkdirSync(join(dir, "home"));
  mkdirSync(join(dir, "tmp"));
  writeFileSync(join(dir, "notes.md"), "Hersir now releases in one go.\n\nMore in the notes.\n");
  return { dir, origin, work, state, notes: join(dir, "notes.md") };
}

// Runs scripts/release.sh in the checkout, with the stand-in gh. Returns status, stdout, stderr and gh's calls.
function release(w, args = [NEXT, "--notes", w.notes], env = {}) {
  const before = readFileSync(join(w.state, "calls"), "utf8").split("\n").filter(Boolean).length;
  const r = spawnSync("bash", [join(ROOT, "scripts/release.sh"), ...args], {
    cwd: w.work,
    encoding: "utf8",
    timeout: 60_000,
    env: {
      PATH: `${join(w.state, "bin")}:${process.env.PATH}`,
      HOME: join(w.dir, "home"),
      TMPDIR: join(w.dir, "tmp"),
      LC_ALL: "C",
      GH_STATE: w.state,
      GH_ORIGIN: w.origin,
      HERSIR_RELEASE_REPO: REPO,
      HERSIR_RELEASE_POLL: "0",
      HERSIR_RELEASE_FIND: "0",
      HERSIR_RELEASE_CHECK: "0",
      ...GIT_ENV,
      ...env,
    },
  });
  // this run's calls only
  const calls = readFileSync(join(w.state, "calls"), "utf8").split("\n").filter(Boolean).slice(before).map((l) => JSON.parse(l));
  return { status: r.status, out: r.stdout, err: r.stderr, calls, gh: calls.map((c) => c.join(" ")) };
}
const state = (w) => JSON.parse(readFileSync(join(w.state, "state.json"), "utf8"));
const setState = (w, change) => {
  const s = state(w);
  change(s);
  writeFileSync(join(w.state, "state.json"), JSON.stringify(s));
};
const versionAt = (w, ref) => JSON.parse(git(w.dir, "--git-dir", w.origin, "show", `${ref}:package.json`)).version;
const count = (r, prefix) => r.gh.filter((l) => l.startsWith(prefix)).length;

// Jobs that fail: a job name and its failed tests (cargo's "test <name> ... FAILED" lines), as an attempt.
const failing = (jobs) => ({ jobs });
const CHANCE = "builds_on_flow_test::b_starts_by_itself_once_its_card_is_ready";

// Each test makes a local origin and runs release.sh once or more, with a git or node process for every step: about 3 s
// a run on GitHub's runners, and up to 11 s for a test with four runs, more than vitest's 5 s. Such a test passed and
// still failed, on that limit alone (HT-143). release() itself stops a run that hangs after 60 s.
describe.runIf(unix)("scripts/release.sh against a fake GitHub, with a stand-in gh and a local origin (HT-124)", { timeout: 60_000 }, () => {
  it("does the whole release in one go: the bump, its pull request, the release's pull request, the release, Release builds, then prints Jeffrey's one command", () => {
    const w = world();
    const r = release(w);
    expect(r.status, r.out + r.err).toBe(0);
    const s = state(w);

    // 1. The bump: one commit on the card's branch, "Bump version to X.Y.Z", the five files and nothing else, pushed.
    expect(git(w.work, "log", "-1", "--format=%s")).toBe(`Bump version to ${NEXT}`);
    expect(git(w.work, "diff", "--name-only", "HEAD^", "HEAD").split("\n").sort()).toEqual([...FILES].sort());
    expect(git(w.dir, "--git-dir", w.origin, "rev-parse", "refs/heads/hersir/ht-200-release")).toBe(git(w.work, "rev-parse", "HEAD"));

    // 2 and 3. Two pull requests, neither with a label, each merged with a merge commit once its checks passed.
    expect(s.prs.map((p) => [p.base, p.head, p.title, p.state])).toEqual([
      ["main", "hersir/ht-200-release", `Bump version to ${NEXT}`, "MERGED"],
      ["production", "main", `Release ${TAG}`, "MERGED"],
    ]);
    expect(r.gh.some((l) => l.includes("--label"))).toBe(false);
    expect(s.prs[1].body).toBe("Hersir now releases in one go.");
    expect(r.calls.filter((c) => c[0] === "pr" && c[1] === "merge").map((c) => c.includes("--merge"))).toEqual([true, true]);
    expect(versionAt(w, "main")).toBe(NEXT);
    expect(versionAt(w, "production")).toBe(NEXT);
    const production = git(w.dir, "--git-dir", w.origin, "rev-parse", "production");
    expect(git(w.dir, "--git-dir", w.origin, "log", "-1", "--format=%s", production)).toBe(`Merge pull request #${s.prs[1].number} from main`);
    expect(git(w.dir, "--git-dir", w.origin, "rev-parse", "production^{tree}")).toBe(git(w.dir, "--git-dir", w.origin, "rev-parse", "main^{tree}"));

    // Each pull request's CI and Install, watched with gh run watch --exit-status, before its merge: no tight loop.
    const watched = r.calls.filter((c) => c[0] === "run" && c[1] === "watch");
    expect(watched).toHaveLength(5);
    for (const c of watched) expect(c).toEqual(expect.arrayContaining(["--exit-status", "--interval", "0"]));
    const firstMerge = r.gh.findIndex((l) => l.startsWith("pr merge"));
    expect(r.gh.slice(0, firstMerge).filter((l) => l.startsWith("run watch"))).toHaveLength(2);

    // 4. The release on production, with the notes above GitHub's list, in Announcements.
    const create = r.calls.find((c) => c[0] === "release" && c[1] === "create");
    expect(create).toEqual(["release", "create", TAG, "--repo", REPO, "--target", "production", "--title", TAG, "--notes-file", w.notes,
      "--generate-notes", "--discussion-category", "Announcements"]);
    expect(s.releases[TAG].sha).toBe(production);
    expect(r.calls.some((c) => c.includes("--draft") || c.includes("--prerelease"))).toBe(false);

    // 5 and 6. Release builds watched, its five files there, and Jeffrey's one command.
    expect(Object.keys(s.releases[TAG].assets)).toHaveLength(5);
    expect(r.out).toContain(`The release ${TAG} has its five files`);
    expect(r.out).toContain(`== 6. Jeffrey's one command\n${TAG} is built and waits for its signature.`);
    expect(r.out).toContain(`\n  scripts/sign-release.sh ${TAG}\n`);
    // It never signs, approves a deploy, publishes a package or re-runs anything itself.
    expect(r.gh.some((l) => /pending_deployments|release upload|workflow run|run rerun/.test(l))).toBe(false);
    expect(r.err).toBe("");
  });

  it("without Discussions on the repository: creates the release without Announcements, and says so", () => {
    const w = world();
    const r = release(w, undefined, { FAKE_DISCUSSIONS: "false" });
    expect(r.status, r.out + r.err).toBe(0);
    expect(r.out).toContain("The repository has no Discussions, so the release isn't posted in Announcements.");
    expect(r.calls.find((c) => c[0] === "release" && c[1] === "create")).not.toContain("--discussion-category");
  });

  it("stops on a red job with the workflow, the job and its first failing test, and merges nothing into production", () => {
    const w = world({ scenario: { production: { CI: [failing({ "ubuntu-24.04": { conclusion: "failure", tests: ["trimmed_docs_test::names_the_version", "other_test::also"] } })] } } });
    const r = release(w);
    expect(r.status).toBe(1);
    const run = state(w).runs.find((x) => x.workflowName === "CI" && x.event === "pull_request" && x.headSha === state(w).prs[1].headSha);
    expect(r.err).toBe(
      `Stopped: CI / ubuntu-24.04 failure (the release's pull request #${state(w).prs[1].number}): test trimmed_docs_test::names_the_version failed, and 1 more. ` +
        `See https://github.invalid/${REPO}/actions/runs/${run.id}. Once it is fixed or re-run (gh run rerun ${run.id} --repo ${REPO} --failed), run scripts/release.sh ${NEXT} again.\n`,
    );
    expect(count(r, "run rerun")).toBe(0);
    expect(state(w).prs[1].state).toBe("OPEN");
    expect(versionAt(w, "production")).toBe(NOW);
    expect(count(r, "release create")).toBe(0);
  });

  it("names the first error when a red job has no failing test (an npm test or a build)", () => {
    const w = world({ scenario: { main: { CI: [failing({ "ubuntu-24.04": { conclusion: "failure", lines: [" FAIL  scripts/trimmed-hersir-docs.test.mjs > names the version 0.24.0"], error: "Process completed with exit code 1." } })] } } });
    const r = release(w);
    expect(r.status).toBe(1);
    expect(r.err).toMatch(/^Stopped: CI \/ ubuntu-24\.04 failure \(the bump's pull request #\d+\): FAIL {2}scripts\/trimmed-hersir-docs\.test\.mjs > names the version 0\.24\.0\. See /);
    // the bump stays unmerged: main is at the version it was
    expect(versionAt(w, "main")).toBe(NOW);
    expect(state(w).prs.map((p) => p.base)).toEqual(["main"]);
  });

  it.each([
    ["an error line that ends with a full stop", "The archives are x, not y.", /\): The archives are x, not y\. See /],
    ["only GitHub's own error line", "Process completed with exit code 1.", /\): Process completed with exit code 1\. See /],
    ["an error line with spaces and full stops at its end", "The archives are x, not y. . ", /\): The archives are x, not y\. See /],
  ])("a stop on %s shows one full stop before See, never two", (_, error, text) => {
    const w = world({ scenario: { main: { Install: [failing({ "signed test release": { conclusion: "failure", error } })] } } });
    const r = release(w);
    expect(r.status).toBe(1);
    expect(r.err).toMatch(/^Stopped: Install \/ signed test release failure \(the bump's pull request #\d+\)/);
    expect(r.err).toMatch(text);
    expect(r.err).not.toMatch(/\.\s*\. See /);
  });

  it(`re-runs a job once when every test it failed is on AGENTS.md's "Fail by chance" list, then goes on`, () => {
    expect(read("AGENTS.md")).toMatch(/^- Fail by chance.*`builds_on_flow_test::b_starts_by_itself_once…`/m);
    const w = world({ scenario: { production: { CI: [failing({ "macos-15": { conclusion: "failure", tests: [CHANCE] } }), "success"] } } });
    const r = release(w);
    expect(r.status, r.out + r.err).toBe(0);
    expect(r.calls.filter((c) => c[0] === "run" && c[1] === "rerun")).toEqual([["run", "rerun", expect.any(String), "--repo", REPO, "--failed"]]);
    expect(r.out).toContain(`Re-running CI's failed jobs once (the release's pull request #${state(w).prs[1].number}): macos-15: ${CHANCE} fails by chance (AGENTS.md).`);
    expect(versionAt(w, "production")).toBe(NEXT);
    expect(r.out).toContain(`scripts/sign-release.sh ${TAG}`);
  });

  it(`re-runs a job once when GitHub cancelled it as no runner took it ("not acquired by Runner")`, () => {
    const annotation = "The job was not acquired by Runner of type hosted even after multiple attempts";
    const w = world({ scenario: { production: { Install: [failing({ "install on ubuntu-24.04": { conclusion: "cancelled", annotation } }), "success"] } } });
    const r = release(w);
    expect(r.status, r.out + r.err).toBe(0);
    expect(count(r, "run rerun")).toBe(1);
    expect(r.out).toContain("install on ubuntu-24.04: GitHub cancelled it: no runner took it (not acquired by Runner)");
    expect(r.gh.some((l) => /^api repos\/QA-test\/hersir-fake\/check-runs\/\d+\/annotations/.test(l))).toBe(true);
  });

  it("re-runs only once: a chance test that fails again stops it, saying it was re-run already", () => {
    const w = world({ scenario: { production: { CI: [failing({ "macos-15": { conclusion: "failure", tests: [CHANCE] } })] } } });
    const r = release(w);
    expect(r.status).toBe(1);
    expect(count(r, "run rerun")).toBe(1);
    expect(r.err).toMatch(new RegExp(`^Stopped: CI / macos-15 failure \\(attempt 2: it was re-run already\\) \\(the release's pull request #\\d+\\): test ${CHANCE} failed\\. `));
  });

  it("doesn't re-run when a failed test isn't on the list, and names that one, not the chance one", () => {
    const w = world({ scenario: { production: { CI: [failing({ "macos-15": { conclusion: "failure", tests: [CHANCE, "real_test::broke"] } })] } } });
    const r = release(w);
    expect(r.status).toBe(1);
    expect(count(r, "run rerun")).toBe(0);
    expect(r.err).toContain("Stopped: CI / macos-15 failure (the release's pull request #");
    expect(r.err).toContain("): test real_test::broke failed, and 1 more. See ");
  });

  it("doesn't re-run a job cancelled for another reason, nor a job that failed without tests", () => {
    const w = world({ scenario: { production: { Install: [failing({ "install on ubuntu-24.04": { conclusion: "cancelled", annotation: "The operation was canceled." } })] } } });
    const r = release(w);
    expect(r.status).toBe(1);
    expect(count(r, "run rerun")).toBe(0);
    expect(r.err).toContain("Stopped: Install / install on ubuntu-24.04 cancelled (the release's pull request #");
  });

  it("goes on from where it stopped: run again after the red job passes, it opens nothing twice and finishes", () => {
    const w = world({ scenario: { production: { CI: [failing({ "windows-latest": { conclusion: "failure", tests: ["real_test::broke"] } })] } } });
    const first = release(w);
    expect(first.status).toBe(1);
    const bump = git(w.work, "rev-parse", "HEAD");
    // someone re-ran it on GitHub and it passed
    setState(w, (s) => {
      const run = s.runs.find((x) => x.workflowName === "CI" && x.headSha === s.prs[1].headSha);
      run.attempts.push("success");
      run.attempt = 2;
    });
    const again = release(w);
    expect(again.status, again.out + again.err).toBe(0);
    // no second bump, bump pull request or release pull request; the bump's checks aren't watched again
    expect(git(w.work, "rev-parse", "HEAD")).toBe(bump);
    expect(count(again, "pr create")).toBe(0);
    expect(again.gh.filter((l) => l.startsWith("pr merge"))).toEqual([`pr merge ${state(w).prs[1].number} --repo ${REPO} --merge`]);
    expect(state(w).prs).toHaveLength(2);
    expect(versionAt(w, "production")).toBe(NEXT);
    expect(again.out).toContain(`scripts/sign-release.sh ${TAG}`);
  });

  it("goes on from a stop on the bump's own checks: the same pull request, merged once green", () => {
    const w = world({ scenario: { main: { Install: [failing({ "signed test release": { conclusion: "failure", error: "The archives are x, not y" } })] } } });
    const first = release(w);
    expect(first.status).toBe(1);
    expect(first.err).toMatch(/^Stopped: Install \/ signed test release failure \(the bump's pull request #\d+\): The archives are x, not y\. See /);
    setState(w, (s) => {
      const run = s.runs.find((x) => x.workflowName === "Install");
      run.attempts.push("success");
      run.attempt = 2;
    });
    const again = release(w);
    expect(again.status, again.out + again.err).toBe(0);
    expect(again.out).toContain("This branch has the bump to");
    expect(state(w).prs.map((p) => [p.base, p.state])).toEqual([["main", "MERGED"], ["production", "MERGED"]]);
    expect(count(again, "pr create")).toBe(1);
  });

  it("run again once everything is done and before the signature: changes nothing and prints the one command again", () => {
    const w = world();
    expect(release(w).status).toBe(0);
    const again = release(w);
    expect(again.status, again.out + again.err).toBe(0);
    expect(again.gh.filter((l) => /^(pr create|pr merge|release create|run watch|run rerun)/.test(l))).toEqual([]);
    expect(again.out).toContain(`Release ${TAG}: main is at ${NEXT}, production at ${NEXT}, and the release exists.`);
    expect(again.out).toContain(`scripts/sign-release.sh ${TAG}`);
    // the notes are only needed to create the release
    expect(release(w, [NEXT]).status).toBe(0);
  });

  it("stops when Release builds fails, with its job, and doesn't print the one command", () => {
    const w = world({ scenario: { release: { "Release builds": [failing({ "builds / build linux-x86_64": { conclusion: "failure", error: "install.sh --build-only failed" } })] } } });
    const r = release(w);
    expect(r.status).toBe(1);
    expect(r.err).toMatch(new RegExp(`^Stopped: Release builds / builds / build linux-x86_64 failure \\(the release ${TAG.replaceAll(".", "\\.")}\\): install\\.sh --build-only failed\\. `));
    expect(r.out).not.toContain("sign-release.sh");
  });

  describe("7. once signed: One-line install, Linux and Windows waited for, macOS reported", () => {
    // A finished, signed release, and One-line install's run since the signature with these jobs.
    function signed(jobs) {
      const w = world();
      expect(release(w).status).toBe(0);
      setState(w, (s) => {
        s.releases[TAG].assets[`hersir-${NEXT}.sig`] = "2026-12-17T10:00:00Z";
        s.runs.push({ id: 900, workflowName: "One-line install", event: "workflow_dispatch", headSha: "x", status: "completed", attempt: 1,
          attempts: ["success"], createdAt: "2026-12-17T10:00:05Z", jobs: jobs.map(([name, status, conclusion], i) => ({ databaseId: 90000 + i, name, status, conclusion })) });
        s.runs.push({ id: 901, workflowName: "Deploy app.hersir.dev", event: "release", headSha: "x", status: "completed", attempt: 1,
          attempts: ["success"], createdAt: "2026-12-17T09:00:00Z", displayTitle: `Deploy app.hersir.dev ${TAG}`, jobs: [] });
      });
      return w;
    }

    it("Linux and Windows green, macOS still running: done, and macOS is reported as it stands", () => {
      const w = signed([["one line on ubuntu-24.04", "completed", "success"], ["one line on windows-latest", "completed", "success"], ["one line on macos-15", "in_progress", null]]);
      const r = release(w);
      expect(r.status, r.out + r.err).toBe(0);
      expect(r.out).toContain(`== 7. The check: One-line install of the signed ${TAG}`);
      expect(r.out).toContain(`  Linux: installed ${TAG} with the one line.`);
      expect(r.out).toContain(`  Windows: installed ${TAG} with the one line.`);
      expect(r.out).toContain(`  macOS: still in_progress; it reports when done (gh run watch 900 --repo ${REPO}).`);
      expect(r.out).toContain(`  app.hersir.dev: completed success https://github.invalid/${REPO}/actions/runs/901`);
      expect(r.out).toContain(`Done: ${TAG} is released, signed and installs with the one line on Linux and Windows.`);
      expect(r.gh.some((l) => l.startsWith("run watch 900"))).toBe(false);
    });

    it("a red Linux or Windows job fails the check; a red macOS job is only reported", () => {
      const linux = release(signed([["one line on ubuntu-24.04", "completed", "failure"], ["one line on windows-latest", "completed", "success"], ["one line on macos-15", "completed", "success"]]));
      expect(linux.status).toBe(1);
      expect(linux.err).toContain("One-line install didn't install");
      const mac = release(signed([["one line on ubuntu-24.04", "completed", "success"], ["one line on windows-latest", "completed", "success"], ["one line on macos-15", "completed", "failure"]]));
      expect(mac.status, mac.out + mac.err).toBe(0);
      expect(mac.out).toContain("  macOS: failure (");
    });
  });

  describe("what it refuses, before it changes anything", () => {
    it.each([
      ["no version", [], /^Stopped: Give the version, like 1\.2\.3/],
      ["a version that isn't X.Y.Z", ["1.2"], /^Stopped: 1\.2 isn't a version like 1\.2\.3\./],
      ["two versions", [NEXT, "9.9.9"], /^Stopped: Give one version, not/],
      ["an unknown option", [NEXT, "--label", "release"], /^Stopped: --label isn't an option of release\.sh/],
      ["a notes file that isn't there", [NEXT, "--notes", "/nonexistent/notes.md"], /^Stopped: The notes file \/nonexistent\/notes\.md isn't there or is empty\./],
    ])("%s", (_, args, why) => {
      const w = world();
      const r = release(w, args);
      expect(r.status).toBe(1);
      expect(r.err).toMatch(why);
      expect(r.gh).toEqual([]);
    });

    it("a version that isn't newer than main's", () => {
      const w = world();
      const r = release(w, [`${MAJOR}.${MINOR - 1}.0`, "--notes", w.notes]);
      expect(r.status).toBe(1);
      expect(r.err).toBe(`Stopped: ${MAJOR}.${MINOR - 1}.0 isn't newer than main's version, ${NOW}.\n`);
      expect(state(w).prs).toEqual([]);
    });

    it("a branch with commits main doesn't have, or uncommitted changes: no bump", () => {
      const w = world();
      write(w.work, { "src.txt": "work\n" });
      git(w.work, "add", "-A");
      git(w.work, "commit", "-q", "-m", "other work");
      const r = release(w);
      expect(r.status).toBe(1);
      expect(r.err).toMatch(/has commits main doesn't have: the bump goes on a branch with nothing else/);
      const v = world();
      write(v.work, { "README.md": "changed\n" });
      const dirty = release(v);
      expect(dirty.status).toBe(1);
      expect(dirty.err).toBe("Stopped: This checkout has uncommitted changes: commit or remove them first.\n");
      expect(state(w).prs).toEqual([]);
      expect(state(v).prs).toEqual([]);
    });

    it("without the notes: does the pull requests, then stops before the release, asking for them", () => {
      const w = world();
      const r = release(w, [NEXT]);
      expect(r.status).toBe(1);
      expect(r.err).toBe(`Stopped: Give the release's notes to create it: scripts/release.sh ${NEXT} --notes <notes.md> (docs/RELEASING.md, Release notes).\n`);
      expect(versionAt(w, "production")).toBe(NEXT);
      expect(count(r, "release create")).toBe(0);
    });
  });

  it("reads nothing from the terminal and asks only the repository it is given", () => {
    const w = world();
    const r = release(w);
    expect(r.status).toBe(0);
    expect(r.calls.filter((c) => c.includes("--repo")).every((c) => c[c.indexOf("--repo") + 1] === REPO)).toBe(true);
    expect(read("scripts/release.sh")).toContain('github() { gh "$@" </dev/null 2>"$tmp/error"; }');
  });
});
