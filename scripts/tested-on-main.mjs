#!/usr/bin/env node
// Whether CI already tested a commit on main, for the release's pull request into production (HT-122). Its head is
// main, and the push to main that made that commit runs CI in full; so the release's CI takes that run's result instead
// of building and testing the same tree a second time (docs/RELEASING.md, step 2).
//
//   node scripts/tested-on-main.mjs wait <commit> <job name>...
//     Finds CI's push run on main for <commit>, waits until it has ended, and prints its id when it has a job of each
//     name (the systems: ubuntu-24.04, macos-15 and windows-latest). Both runs start together when the release's pull
//     request is open as main moves, so it waits for the push run to show up too.
//     Exit code 0: it ended, whatever its result: each system's job reads its own (job, below). 2: no such run, it
//     still runs after the wait, it lacks one of the jobs, or it can't tell (gh failed): then CI builds and tests here.
//   node scripts/tested-on-main.mjs bump <commit> <job name>...
//     For the release's version bump (HT-124): when <commit>, main's commit, changes nothing but Hersir's version since
//     the commit before it on main (its first parent, which the checkout must have; scripts/version-only.mjs), the
//     pull request into main that made <commit> had a green CI run of its own (the bump's npm test), and CI's push run
//     on main for that earlier commit passed with a job of each name that passed, it prints that earlier run's id at
//     once: the bump changes no file a build or a test of those jobs reads beyond what the bump's own CI tested.
//     Exit code 0: it counts. 2: anything else, and it says why: then CI waits for <commit>'s own push run (wait).
//   node scripts/tested-on-main.mjs job <run id> <job name>
//     Says how that run's job of that name ended, in its latest attempt. Exit code 0: it passed. 1: it failed, was
//     cancelled or timed out, it runs again, it isn't there, or it can't tell (gh failed): it says what to re-run.
//
// It asks GitHub with gh api, about GITHUB_REPOSITORY, with GH_TOKEN (the job needs actions: read). For its tests:
// TESTED_ON_MAIN_FIND, how long to wait for the push run to show up (seconds, 180), TESTED_ON_MAIN_WAIT, how long to
// wait for it to end (minutes, 80), and TESTED_ON_MAIN_POLL, the seconds between two looks (30).
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const WORKFLOW = "ci.yml";

class Answer extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

const number = (name, fallback) => {
  const n = Number(process.env[name]);
  return process.env[name] !== undefined && process.env[name] !== "" && Number.isFinite(n) && n >= 0 ? n : fallback;
};

// GitHub's answer to GET repos/<repository>/<path>, or undefined when gh fails or gives no JSON (`why` says what).
function api(path, why) {
  const repo = process.env.GITHUB_REPOSITORY;
  if (!repo) {
    why.text = "GITHUB_REPOSITORY isn't set";
    return undefined;
  }
  try {
    const out = execFileSync("gh", ["api", `repos/${repo}/${path}`], { encoding: "utf8", maxBuffer: 1 << 26, stdio: ["ignore", "pipe", "pipe"] });
    return JSON.parse(out);
  } catch (e) {
    why.text = `gh api ${path} failed: ${String(e.stderr || e.message).trim()}`;
    return undefined;
  }
}

const sleep = (s) => new Promise((done) => setTimeout(done, s * 1000));

function asked(path) {
  const why = {};
  const answer = api(path, why);
  if (answer === undefined) throw new Answer(2, `tested-on-main: ${why.text}. CI builds and tests here.`);
  return answer;
}

function pushRun(commit) {
  const runs = asked(`actions/workflows/${WORKFLOW}/runs?event=push&branch=main&head_sha=${commit}&per_page=10`).workflow_runs ?? [];
  return runs.find((r) => r.head_sha === commit && r.event === "push" && r.head_branch === "main");
}

async function wait(commit, names) {
  if (!/^[0-9a-f]{40}$/.test(commit)) throw new Answer(2, `tested-on-main: ${commit} is not a commit's full id. CI builds and tests here.`);
  const poll = number("TESTED_ON_MAIN_POLL", 30);
  const findUntil = Date.now() + number("TESTED_ON_MAIN_FIND", 180) * 1000;
  const endUntil = Date.now() + number("TESTED_ON_MAIN_WAIT", 80) * 60_000;
  let run = pushRun(commit);
  while (!run && Date.now() < findUntil) {
    console.error(`No push run of CI on main for ${commit} yet: looking again in ${poll} s.`);
    await sleep(poll);
    run = pushRun(commit);
  }
  if (!run) throw new Answer(2, `CI has no push run on main for ${commit}: it builds and tests here.`);
  while (run.status !== "completed") {
    if (Date.now() >= endUntil) throw new Answer(2, `CI's push run on main for this commit still runs (${run.html_url}): it builds and tests here.`);
    console.error(`CI's push run on main for this commit is ${String(run.status).replace(/_/g, " ")}: ${run.html_url}. Looking again in ${poll} s.`);
    await sleep(poll);
    run = asked(`actions/runs/${run.id}`);
  }
  const jobs = asked(`actions/runs/${run.id}/jobs?filter=latest&per_page=100`).jobs ?? [];
  const missing = names.filter((name) => !jobs.some((j) => j.name === name));
  if (missing.length) throw new Answer(2, `CI's push run on main for this commit (${run.html_url}) has no job ${missing.join(", ")}: it builds and tests here.`);
  console.error(`CI's push run on main for this commit has ended (${run.conclusion}): ${run.html_url}`);
  return String(run.id);
}

const short = (sha) => String(sha).slice(0, 7);

// The commit before <commit> on main: its first parent, from the checkout (the plan job fetches three deep).
function parentOf(commit) {
  try {
    return execFileSync("git", ["rev-parse", "--verify", "--quiet", `${commit}^1^{commit}`], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  } catch {
    throw new Answer(2, `The checkout has no commit before ${short(commit)}, so it can't tell whether ${short(commit)} only bumps the version: CI waits for its own push run on main.`);
  }
}

async function bump(commit, names) {
  if (!/^[0-9a-f]{40}$/.test(commit)) throw new Answer(2, `tested-on-main: ${commit} is not a commit's full id. CI waits for its own push run on main.`);
  const parent = parentOf(commit);
  // 1. Version only, as the bump's own pull request said (scripts/version-only.mjs, from the checkout).
  const versionOnly = fileURLToPath(new URL("./version-only.mjs", import.meta.url));
  const only = spawnSync(process.execPath, [versionOnly, parent, commit], { encoding: "utf8" });
  if (only.status !== 0) {
    const said = `${only.stdout ?? ""}${only.stderr ?? ""}`.trim().split("\n")[0] || "version-only.mjs said nothing";
    throw new Answer(2, `${short(commit)} isn't a version bump over ${short(parent)} (${said}): CI waits for its own push run on main.`);
  }
  // 2. The bump's own checks: the pull request into main that made this commit, and its newest CI run, which passed.
  // The pull requests into main merged last: the bump's is among them, as the release's pull request follows it.
  const prs = asked("pulls?state=closed&base=main&sort=updated&direction=desc&per_page=30");
  const pr = (Array.isArray(prs) ? prs : []).find((p) => p.merge_commit_sha === commit && p.merged_at);
  if (!pr) throw new Answer(2, `No pull request into main made ${short(commit)}, so its own checks are unknown: CI waits for its own push run on main.`);
  // Its runs are the pull_request runs of its head's commit and branch. Not by a run's pull_requests: GitHub lists only
  // open pull requests there, so once the bump is merged its runs list none (#515's run 49878501750).
  const runs = (asked(`actions/workflows/${WORKFLOW}/runs?event=pull_request&head_sha=${pr.head?.sha}&per_page=20`).workflow_runs ?? [])
    .filter((r) => r.head_sha === pr.head?.sha && r.event === "pull_request" && r.head_branch === pr.head?.ref)
    .sort((a, b) => b.id - a.id);
  const own = runs[0];
  if (!own || own.status !== "completed" || own.conclusion !== "success") {
    const how = !own ? "has no CI run" : own.status !== "completed" ? "still runs CI" : `ended ${own.conclusion}`;
    throw new Answer(2, `The bump's pull request #${pr.number} ${how}${own ? ` (${own.html_url})` : ""}: CI waits for ${short(commit)}'s own push run on main.`);
  }
  // 3. The commit before it: a green push run on main, with each system's job passed in its latest attempt. A push to
  // main runs everything, so it built and tested that tree in full.
  const run = pushRun(parent);
  if (!run) throw new Answer(2, `CI has no push run on main for ${short(parent)}, the commit before the bump: CI waits for ${short(commit)}'s own push run.`);
  if (run.status !== "completed" || run.conclusion !== "success") {
    const how = run.status !== "completed" ? `is ${String(run.status).replace(/_/g, " ")}` : `ended ${run.conclusion}`;
    throw new Answer(2, `CI's push run on main for ${short(parent)}, the commit before the bump, ${how} (${run.html_url}): CI waits for ${short(commit)}'s own push run.`);
  }
  const jobs = asked(`actions/runs/${run.id}/jobs?filter=latest&per_page=100`).jobs ?? [];
  for (const name of names) {
    const found = jobs.find((j) => j.name === name);
    if (!found || found.status !== "completed" || found.conclusion !== "success") {
      throw new Answer(2, `CI's push run on main for ${short(parent)} (${run.html_url}) has no passed job ${name}: CI waits for ${short(commit)}'s own push run.`);
    }
  }
  console.error(`${short(commit)} only bumps the version over ${short(parent)}, its pull request #${pr.number} passed CI (${own.html_url}), and CI's push run on main for ${short(parent)} is green: ${run.html_url}`);
  return String(run.id);
}

function job(runId, name) {
  const again = process.env.GITHUB_RUN_ID ? `gh run rerun ${process.env.GITHUB_RUN_ID} --failed` : "re-run its failed jobs";
  if (!/^\d+$/.test(runId)) throw new Answer(1, `tested-on-main: ${runId} is not a run's id.`);
  const why = {};
  const jobs = api(`actions/runs/${runId}/jobs?filter=latest&per_page=100`, why)?.jobs;
  if (!jobs) throw new Answer(1, `Couldn't read ${name}'s result on main (${why.text}): re-run this job (${again}).`);
  const found = jobs.find((j) => j.name === name);
  if (!found) throw new Answer(1, `CI's push run on main for this commit has no job ${name} any more: re-run this pull request's run in full (gh run rerun ${process.env.GITHUB_RUN_ID ?? "<id>"}), which then builds and tests here.`);
  // The commit that run tested: this one, or the one before a version bump (bump, above).
  const which = found.head_sha && process.env.TESTED_COMMIT && found.head_sha !== process.env.TESTED_COMMIT ? `${short(found.head_sha)}, the commit before the version bump` : "this commit";
  if (found.status !== "completed") {
    throw new Answer(1, `${name} runs again on main for ${which} (${found.html_url}): once it has passed, re-run this job (${again}).`);
  }
  if (found.conclusion !== "success") {
    const how = { failure: "failed", cancelled: "was cancelled", timed_out: "timed out" }[found.conclusion] ?? `ended ${found.conclusion}`;
    throw new Answer(1, `${name} ${how} on main for ${which} (${found.html_url}). Re-run it there (gh run rerun ${runId} --failed), and once it has passed, this job (${again}).`);
  }
  return `Tested on main: ${name} passed in CI's push run on main for ${which} (${found.html_url}), so the build and tests skip here.`;
}

try {
  const [what, ...args] = process.argv.slice(2);
  if (what === "wait" && args.length >= 1) console.log(await wait(args[0], args.slice(1)));
  else if (what === "bump" && args.length >= 1) console.log(await bump(args[0], args.slice(1)));
  else if (what === "job" && args.length === 2) console.log(job(...args));
  else throw new Answer(2, "Usage: node scripts/tested-on-main.mjs wait <commit> <job name>... | bump <commit> <job name>... | job <run id> <job name>");
} catch (e) {
  const answer = e instanceof Answer ? e : new Answer(2, `tested-on-main: ${e?.stack ?? e}`);
  console.error(answer.message);
  process.exitCode = answer.code;
}
