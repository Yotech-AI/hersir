#!/usr/bin/env node
// Bumps Hersir's version in the five files a release bumps (docs/RELEASING.md, Making a release), in the repository it
// runs in, as `cargo update --workspace --offline` and `npm install --package-lock-only` would, without either, so
// scripts/release.sh needs no Rust or npm (HT-124):
//
//   node scripts/bump-version.mjs X.Y.Z
//
// It changes exactly what scripts/version-only.mjs accepts as a version bump, and nothing else:
//   - Cargo.toml: version under [workspace.package];
//   - Cargo.lock: the version of each of the workspace's own crates (the packages without a source at the old version);
//   - package.json: version;
//   - package-lock.json: version, and the version of packages[""] (the package itself);
//   - src-tauri/tauri.conf.json: version.
// Each of those lines changes its "old" version to "X.Y.Z" and keeps the rest of the line; no line is added or removed.
// Exit code 0: bumped (it says from what), or at X.Y.Z already. 1: it can't (a version that isn't newer, a file it
// can't read or that has the version elsewhere), and it says why, having written nothing.
import { readFileSync, writeFileSync } from "node:fs";

const FILES = ["Cargo.toml", "Cargo.lock", "package.json", "package-lock.json", "src-tauri/tauri.conf.json"];
// Where the JSON files keep the package's own version, in the order the files have them.
const JSON_VERSIONS = {
  "package.json": [["version"]],
  "package-lock.json": [["version"], ["packages", "", "version"]],
  "src-tauri/tauri.conf.json": [["version"]],
};

function fail(why) {
  console.error(`bump-version: ${why}`);
  process.exit(1);
}

const next = process.argv[2];
if (process.argv.length !== 3 || !/^\d+\.\d+\.\d+$/.test(next ?? "")) fail("Usage: node scripts/bump-version.mjs X.Y.Z");

const text = {};
for (const path of FILES) {
  try {
    text[path] = readFileSync(path, "utf8");
  } catch {
    fail(`There is no ${path} here: run it at the repository's root.`);
  }
}

// Cargo.toml: version under [workspace.package] is Hersir's version.
const toml = text["Cargo.toml"].split("\n");
let table = "";
const at = toml.flatMap((line, i) => {
  if (/^\s*\[/.test(line)) table = line.replace(/#.*/, "").replace(/\s/g, "");
  return table === "[workspace.package]" && /^\s*version\s*=/.test(line) ? [i] : [];
});
if (at.length !== 1) fail(`Cargo.toml has ${at.length ? "more than one" : "no"} version under [workspace.package].`);
const old = toml[at[0]].match(/^\s*version\s*=\s*"(\d+\.\d+\.\d+)"\s*$/)?.[1];
if (!old) fail(`Cargo.toml's version under [workspace.package] isn't MAJOR.MINOR.PATCH (line ${at[0] + 1}).`);
if (old === next) {
  console.log(`Hersir is at ${next} already.`);
  process.exit(0);
}
const [a, b] = [next, old].map((v) => v.split(".").map(Number));
const differs = a.findIndex((n, i) => n !== b[i]);
if (differs < 0 || a[differs] < b[differs]) fail(`${next} isn't newer than ${old}, Hersir's version now.`);

const swap = (line) => line.replaceAll(`"${old}"`, `"${next}"`);
toml[at[0]] = swap(toml[at[0]]);

// Cargo.lock: the workspace's own crates are the packages without a source; each at the old version goes to the new.
const lock = text["Cargo.lock"].split("\n");
let crate = null;
const own = [];
lock.forEach((line, i) => {
  if (/^\s*\[/.test(line)) {
    crate = /^\s*\[\[\s*package\s*\]\]\s*$/.test(line) ? { source: false } : null;
    if (crate) own.push(crate);
    return;
  }
  const [, key, value] = line.match(/^\s*([\w-]+)\s*=\s*(.*?)\s*$/) ?? [];
  if (!crate || !key) return;
  if (key === "name") crate.name = value.match(/^"(.*)"$/)?.[1] ?? value;
  if (key === "version") [crate.version, crate.line] = [value.match(/^"(.*)"$/)?.[1], i];
  if (key === "source") crate.source = true;
});
const crates = own.filter((c) => !c.source && c.version === old);
if (!crates.length) fail(`Cargo.lock has none of the workspace's crates at ${old}.`);
for (const c of crates) lock[c.line] = swap(lock[c.line]);

// The JSON files: for each place in order, the next line that says "version": "<old>"; then the document must differ
// from the old one at those places alone.
const holder = (doc, place) => place.slice(0, -1).reduce((o, key) => (o && typeof o === "object" ? o[key] : undefined), doc);
function bumpJson(path) {
  const lines = text[path].split("\n");
  const versionLine = new RegExp(`^\\s*"version"\\s*:\\s*"${old.replaceAll(".", "\\.")}"\\s*,?\\s*$`);
  let from = 0;
  for (const place of JSON_VERSIONS[path]) {
    const i = lines.findIndex((line, j) => j >= from && versionLine.test(line));
    if (i < 0) fail(`${path} has no line "version": "${old}" for ${place.join(".") || "its version"}.`);
    lines[i] = swap(lines[i]);
    from = i + 1;
  }
  let before, after;
  try {
    [before, after] = [text[path], lines.join("\n")].map((t) => JSON.parse(t));
  } catch {
    fail(`${path} isn't valid JSON.`);
  }
  for (const place of JSON_VERSIONS[path]) {
    const h = holder(after, place);
    if (h?.[place.at(-1)] !== next) fail(`${path}'s ${place.join(".")} isn't where bump-version looked: bump it by hand (docs/RELEASING.md).`);
    h[place.at(-1)] = old;
  }
  if (JSON.stringify(after) !== JSON.stringify(before)) fail(`${path} has ${old} elsewhere than its version: bump it by hand (docs/RELEASING.md).`);
  return lines.join("\n");
}
const json = Object.fromEntries(Object.keys(JSON_VERSIONS).map((path) => [path, bumpJson(path)]));

writeFileSync("Cargo.toml", toml.join("\n"));
writeFileSync("Cargo.lock", lock.join("\n"));
for (const [path, body] of Object.entries(json)) writeFileSync(path, body);
console.log(`Bumped Hersir from ${old} to ${next} in ${FILES.join(", ")} (Cargo.lock: ${crates.map((c) => c.name).join(", ")}).`);
