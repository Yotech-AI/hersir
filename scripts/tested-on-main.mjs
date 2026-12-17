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
//   node scripts/tested-on-main.mjs job <run id> <job name>
//     Says how that run's job of that name ended, in its latest attempt. Exit code 0: it passed. 1: it failed, was
//     cancelled or timed out, it runs again, it isn't there, or it can't tell (gh failed): it says what to re-run.
//
// It asks GitHub with gh api, about GITHUB_REPOSITORY, with GH_TOKEN (the job needs actions: read). For its tests:
// TESTED_ON_MAIN_FIND, how long to wait for the push run to show up (seconds, 180), TESTED_ON_MAIN_WAIT, how long to
// wait for it to end (minutes, 80), and TESTED_ON_MAIN_POLL, the seconds between two looks (30).
import { execFileSync } from "node:child_process";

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

function job(runId, name) {
  const again = process.env.GITHUB_RUN_ID ? `gh run rerun ${process.env.GITHUB_RUN_ID} --failed` : "re-run its failed jobs";
  if (!/^\d+$/.test(runId)) throw new Answer(1, `tested-on-main: ${runId} is not a run's id.`);
  const why = {};
  const jobs = api(`actions/runs/${runId}/jobs?filter=latest&per_page=100`, why)?.jobs;
  if (!jobs) throw new Answer(1, `Couldn't read ${name}'s result on main (${why.text}): re-run this job (${again}).`);
  const found = jobs.find((j) => j.name === name);
  if (!found) throw new Answer(1, `CI's push run on main for this commit has no job ${name} any more: re-run this pull request's run in full (gh run rerun ${process.env.GITHUB_RUN_ID ?? "<id>"}), which then builds and tests here.`);
  if (found.status !== "completed") {
    throw new Answer(1, `${name} runs again on main for this commit (${found.html_url}): once it has passed, re-run this job (${again}).`);
  }
  if (found.conclusion !== "success") {
    const how = { failure: "failed", cancelled: "was cancelled", timed_out: "timed out" }[found.conclusion] ?? `ended ${found.conclusion}`;
    throw new Answer(1, `${name} ${how} on main for this commit (${found.html_url}). Re-run it there (gh run rerun ${runId} --failed), and once it has passed, this job (${again}).`);
  }
  return `Tested on main: ${name} passed in CI's push run on main for this commit (${found.html_url}), so the build and tests skip here.`;
}

try {
  const [what, ...args] = process.argv.slice(2);
  if (what === "wait" && args.length >= 1) console.log(await wait(args[0], args.slice(1)));
  else if (what === "job" && args.length === 2) console.log(job(...args));
  else throw new Answer(2, "Usage: node scripts/tested-on-main.mjs wait <commit> <job name>... | job <run id> <job name>");
} catch (e) {
  const answer = e instanceof Answer ? e : new Answer(2, `tested-on-main: ${e?.stack ?? e}`);
  console.error(answer.message);
  process.exitCode = answer.code;
}
