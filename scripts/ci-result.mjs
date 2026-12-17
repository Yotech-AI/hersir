#!/usr/bin/env node
// CI's last check, CI result (HT-122): green only when every other job of the run passed, or was skipped on purpose.
// It is the one check to read on a pull request (docs/RELEASING.md), and ready for branch protection to require.
//
//   NEEDS='${{ toJSON(needs) }}' node scripts/ci-result.mjs
//
// NEEDS is the job's needs context: each job it waits for, with its result and outputs. A job may be skipped on purpose
// only when the job that says whether its files changed passed and said they didn't: Arch Linux (hersir-bin) after AUR
// package changed?, macOS (Homebrew formula) after Homebrew formula changed? and Windows (Scoop) after Scoop package
// changed?. Every other job must pass. The systems' build and test jobs never skip as a whole: they skip their steps one
// by one (Version only, Docs only, Tested on main), and a pull request into main has no macos-15 job at all.
// Exit code 0: all good. 1: a job failed, was cancelled or was skipped otherwise, and it says which. 2: NEEDS isn't a
// needs context.

// A job that may be skipped, by the job that says whether its files changed (its output changed).
const SKIPPED_UNLESS_CHANGED = { arch: "aur-changes", homebrew: "homebrew-changes", scoop: "scoop-changes" };
// The checks' names, as the pull request shows them.
const NAMES = {
  plan: "What to test",
  test: "ubuntu-24.04, macos-15 and windows-latest",
  "aur-changes": "AUR package changed?",
  arch: "Arch Linux (hersir-bin)",
  "homebrew-changes": "Homebrew formula changed?",
  homebrew: "macOS (Homebrew formula)",
  "scoop-changes": "Scoop package changed?",
  scoop: "Windows (Scoop)",
};

function verdicts(needs) {
  return Object.entries(needs).map(([id, job]) => {
    const result = job?.result;
    const name = NAMES[id] ?? id;
    if (result === "success") return { ok: true, line: `${name}: passed` };
    const by = SKIPPED_UNLESS_CHANGED[id];
    if (result === "skipped" && by && needs[by]?.result === "success" && needs[by]?.outputs?.changed !== "true") {
      return { ok: true, line: `${name}: skipped, as ${NAMES[by] ?? by} says its files didn't change` };
    }
    const how = { failure: "failed", cancelled: "was cancelled", skipped: "was skipped" }[result] ?? `ended ${result ?? "without a result"}`;
    return { ok: false, line: `${name}: ${how}` };
  });
}

let needs;
try {
  needs = JSON.parse(process.env.NEEDS ?? "");
} catch {
  needs = undefined;
}
if (!needs || typeof needs !== "object" || Array.isArray(needs) || Object.keys(needs).length === 0) {
  console.error("ci-result: NEEDS must be the job's needs context, as JSON, with the jobs it waits for.");
  process.exitCode = 2;
} else {
  const all = verdicts(needs);
  for (const { ok, line } of all) console.log(`${ok ? "ok  " : "NOT "} ${line}`);
  const bad = all.filter((v) => !v.ok);
  if (bad.length) {
    console.log(`CI result: red, as ${bad.length === 1 ? "one job" : `${bad.length} jobs`} didn't pass. Read ${bad.length === 1 ? "its" : "their"} logs on the run.`);
    process.exitCode = 1;
  } else {
    console.log("CI result: green. Every job passed, or was skipped as its files didn't change.");
  }
}
