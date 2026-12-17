#!/usr/bin/env node
// Says whether a pull request changes only files no Rust code reads. CI then runs npm run build and npm test, and skips
// cargo build and cargo test (HT-122). Those files are:
//   - docs/, design/ and site/;
//   - Markdown (*.md) outside crates/ and src-tauri/: a crate's own Markdown can be built in, as gizai-core's roles are;
//   - the scripts' tests, scripts/*.test.mjs, which npm test runs and which pin the docs word for word.
//
//   node scripts/docs-only.mjs <base> <head>
//
// It looks at what <head> changes since it branched off <base>, as a pull request's Files changed does, in the git
// repository it runs in (as scripts/version-only.mjs does). A file of those kinds that a Rust file in crates/ or
// src-tauri/ names at <head> counts as Rust's, and a change to it runs Rust too: a test that reads a doc names it, like
// include_str!("../../../../docs/features/chief.md") or "/../docs/agent-tools.md". A Rust file names a file in a folder
// by its path from the repository (docs/x.md), and a file at the repository's root by its path from its crate
// (../../AGENTS.md). A path the Rust code puts together from parts isn't found: a test that reads such a file names its
// whole path.
// The frontend (src/) never counts: Rust tests read src/api.ts, src/lib/agents.ts and src/web's vectors, and the app
// builds in dist/, which npm run build makes from src/.
// Exit code 0: docs only. 1: anything else, and it says what. 2: it can't tell (wrong arguments, no such commit, git
// failed).
import { execFileSync } from "node:child_process";

const RUST = ["crates/", "src-tauri/"];

class Answer extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

function no(why) {
  throw new Answer(1, `Not docs only: ${why}`);
}

function cant(why) {
  throw new Answer(2, `docs-only: ${why}`);
}

function git(args, problem, { none } = {}) {
  try {
    return execFileSync("git", args, { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
  } catch (e) {
    // git grep says 1 when it finds nothing.
    if (none !== undefined && e.status === 1 && !String(e.stderr ?? "").trim()) return none;
    return cant(problem ?? `git ${args.slice(0, 3).join(" ")} failed: ${String(e.stderr || e.message).trim()}`);
  }
}

// Whether a file is of the kinds above, by its path from the repository.
function docsKind(path) {
  return (
    ["docs/", "design/", "site/"].some((dir) => path.startsWith(dir)) ||
    (path.endsWith(".md") && !RUST.some((dir) => path.startsWith(dir))) ||
    /^scripts\/[^/]+\.test\.mjs$/.test(path)
  );
}

// The strings by which a Rust file names a file: from the repository, or from its crate for a file at the root.
function namesOf(path) {
  return path.includes("/") ? [`/${path}`, `"${path}`] : [`../${path}`];
}

// Each of these files that a Rust file in crates/ or src-tauri/ names at head, with the first Rust file that does.
function readByRust(head, paths) {
  const byName = new Map(paths.flatMap((path) => namesOf(path).map((name) => [name, path])));
  const args = ["grep", "-o", "-F", "--no-color", ...[...byName.keys()].flatMap((name) => ["-e", name]), head, "--", ...RUST.map((dir) => `${dir}*.rs`)];
  const read = new Map();
  for (const line of git(args, undefined, { none: "" }).split("\n")) {
    // <head>:<file>:<the name it found>
    const rest = line.startsWith(`${head}:`) ? line.slice(head.length + 1) : line;
    const at = rest.indexOf(".rs:");
    if (at < 0) continue;
    const path = byName.get(rest.slice(at + 4));
    if (path && !read.has(path)) read.set(path, rest.slice(0, at + 3));
  }
  return read;
}

// A few names of a list, and how many more.
function some(list) {
  const shown = list.slice(0, 3).join(", ");
  return list.length > 3 ? `${shown} and ${list.length - 3} more` : shown;
}

function docsOnly(baseRev, headRev) {
  const commit = (rev) => git(["rev-parse", "--verify", "--quiet", `${rev}^{commit}`], `${rev} is not a commit`).trim();
  const base = commit(baseRev);
  const head = commit(headRev);
  const from = git(["merge-base", base, head], `${baseRev} and ${headRev} have no commit in common`).trim();

  // A renamed file counts by both its names.
  const changed = git(["diff", "--name-only", "-z", "--no-renames", from, head]).split("\0").filter(Boolean);
  if (changed.length === 0) no("it changes no file.");
  const other = changed.filter((path) => !docsKind(path));
  if (other.length) no(`${some(other)} ${other.length === 1 ? "changes" : "change"} too.`);
  const read = [...readByRust(head, changed)];
  if (read.length) no(`Rust reads ${some(read.map(([path, by]) => `${path} (${by})`))}.`);
  return `Docs only: ${changed.length === 1 ? "1 file changes" : `${changed.length} files change`}, and no Rust code reads ${changed.length === 1 ? "it" : "them"}.`;
}

try {
  const args = process.argv.slice(2);
  if (args.length !== 2 || args.some((arg) => !arg || arg.startsWith("-"))) {
    throw new Answer(2, "Usage: node scripts/docs-only.mjs <base> <head>");
  }
  console.log(docsOnly(...args));
} catch (e) {
  const answer = e instanceof Answer ? e : new Answer(2, `docs-only: ${e?.stack ?? e}`);
  (answer.code === 1 ? console.log : console.error)(answer.message);
  process.exitCode = answer.code;
}
