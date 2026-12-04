#!/usr/bin/env node
// The PWA's files in a release (GA-401; docs/research/hersir-cloud-personal.md 3.13, "The PWA's code"). Release builds
// (.github/workflows/release-builds.yml) builds the PWA with npm run build:web, writes its list into the build and packs
// both as hersir-web-X.Y.Z.zip, which SHA256SUMS lists and so the release's signature covers. Deploy app.hersir.dev
// (.github/workflows/deploy-web.yml) checks the unpacked zip with this before it deploys it, and every computer with Use
// from other devices on checks what app.hersir.dev serves against the same list once a day
// (src-tauri/src/remote/check_web.rs, crates/gizai-agents/src/web_check.rs).
//
//   node scripts/web-release.mjs list <folder> <version> <commit>   writes the list, <folder>/hersir-web.json
//   node scripts/web-release.mjs check <folder> <version> <commit>  the folder holds exactly the files its list names
//   node scripts/web-release.mjs csp <index.html> <R2 endpoint>     the page connects only to Hersir Cloud and that R2
//
// The list, hersir-web.json at the folder's root, is JSON, written as JSON.stringify(list, null, 2) and a newline:
//   { "app": "hersir-web", "version": "X.Y.Z", "commit": "<the 40-character id of the release's commit>",
//     "files": { "<path>": "<sha256>", ... } }
// A path is the file's place in the folder with / between its folders, which is its address on app.hersir.dev
// (https://app.hersir.dev/<path>); the paths are sorted, and every file is there but the list itself. A path is made of
// letters, digits, ".", "_" and "-", in parts that don't start with "." or "_" (Cloudflare may not serve those, and treats
// _headers and _redirects as its own), at most 20,000 files of at most 25 MiB each, as Workers static assets take them.
// The release's commit and version are in it, so a computer can check the release's signature (the line
// "hersir vX.Y.Z <commit>", then SHA256SUMS) with this list alone.
//
// Exit code 0: written, or it checks. 1: it doesn't, and one line says why. 2: wrong arguments.
import { createHash } from "node:crypto";
import { lstatSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const LIST = "hersir-web.json";
const MAX_FILES = 20000;
const MAX_SIZE = 25 * 1024 * 1024;
const PART = /^[A-Za-z0-9][A-Za-z0-9._-]*$/;
const VERSION = /^[0-9]+\.[0-9]+\.[0-9]+$/;
const COMMIT = /^[0-9a-f]{40}$/;
const SHA256 = /^[0-9a-f]{64}$/;

class Answer extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}
const fail = (message) => { throw new Answer(1, message); };

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

/** Whether `path` may be in the list: plain parts, joined by /. */
export function plainPath(path) {
  return typeof path === "string" && path.length > 0 && path.length <= 512 && path.split("/").every((p) => PART.test(p));
}

/** Every file under `dir`, as its path with / (sorted), without the list. A link or anything but a file or a folder fails. */
function files(dir) {
  const out = [];
  const walk = (rel) => {
    const abs = rel ? join(dir, ...rel.split("/")) : dir;
    for (const name of readdirSync(abs).sort()) {
      const path = rel ? `${rel}/${name}` : name;
      const st = lstatSync(join(abs, name));
      if (st.isDirectory()) walk(path);
      else if (st.isFile()) { if (path !== LIST) out.push(path); }
      else fail(`${path} in ${dir} is neither a file nor a folder (a link?), so it isn't served.`);
    }
  };
  walk("");
  return out.sort();
}

/** The list for the files in `dir`. */
export function makeList(dir, version, commit) {
  const paths = files(dir);
  if (paths.length === 0) fail(`${dir} has no files to serve: run npm run build:web first.`);
  if (paths.length > MAX_FILES) fail(`${dir} has ${paths.length} files; app.hersir.dev serves at most ${MAX_FILES}.`);
  const list = { app: "hersir-web", version, commit, files: {} };
  for (const path of paths) {
    if (!plainPath(path)) fail(`${path} isn't a plain path (letters, digits, ".", "_" and "-", no part starting with "." or "_"), so app.hersir.dev may not serve it at that address.`);
    const bytes = readFileSync(join(dir, ...path.split("/")));
    if (bytes.length > MAX_SIZE) fail(`${path} is ${bytes.length} bytes; app.hersir.dev serves files of at most 25 MiB.`);
    list.files[path] = sha256(bytes);
  }
  if (!list.files["index.html"]) fail(`${dir} has no index.html, the page app.hersir.dev opens with.`);
  return list;
}

/** The list as its file holds it. */
export const listText = (list) => `${JSON.stringify(list, null, 2)}\n`;

/** Checks that `dir` holds exactly the files its list names, each with its sha256, and that the list is this release's. */
export function checkFolder(dir, version, commit) {
  let text;
  try {
    text = readFileSync(join(dir, LIST), "utf8");
  } catch {
    fail(`${dir} has no ${LIST}, the list of the files it serves.`);
  }
  let list;
  try {
    list = JSON.parse(text);
  } catch (e) {
    fail(`${LIST} isn't JSON: ${e.message}`);
  }
  if (list?.app !== "hersir-web") fail(`${LIST} isn't the PWA's list: its app is ${JSON.stringify(list?.app)}, not "hersir-web".`);
  if (list.version !== version) fail(`${LIST} is version ${list.version}, not ${version}.`);
  if (list.commit !== commit) fail(`${LIST} is commit ${list.commit}, not ${commit}.`);
  if (!list.files || typeof list.files !== "object" || Array.isArray(list.files)) fail(`${LIST} has no files.`);
  const listed = Object.keys(list.files);
  if (listed.join("\n") !== [...listed].sort().join("\n")) fail(`${LIST}'s files aren't in order, as Release builds writes them.`);
  if (text !== listText(list)) fail(`${LIST} isn't written as Release builds writes it.`);
  const found = files(dir);
  const extra = found.filter((p) => !(p in list.files));
  if (extra.length) fail(`${dir} has ${extra[0]}${extra.length > 1 ? ` and ${extra.length - 1} more files` : ""}, which ${LIST} doesn't name.`);
  for (const path of listed) {
    const want = list.files[path];
    if (!plainPath(path)) fail(`${LIST} names ${JSON.stringify(path)}, which isn't a plain path.`);
    if (typeof want !== "string" || !SHA256.test(want)) fail(`${LIST} gives ${path} no sha256.`);
    let bytes;
    try {
      bytes = readFileSync(join(dir, ...path.split("/")));
    } catch {
      fail(`${dir} has no ${path}, which ${LIST} names.`);
    }
    if (sha256(bytes) !== want) fail(`${path} doesn't match its sha256 in ${LIST}.`);
  }
  if (!list.files["index.html"]) fail(`${LIST} names no index.html, the page app.hersir.dev opens with.`);
  return listed.length;
}

/** The connect-src of `html`'s Content-Security-Policy, as a list of sources. */
export function connectSrc(html) {
  const meta = html.match(/<meta\s+http-equiv="Content-Security-Policy"\s+content="([^"]*)"/i);
  if (!meta) fail("index.html has no Content-Security-Policy.");
  const directive = meta[1].split(";").map((d) => d.trim()).find((d) => d.startsWith("connect-src "));
  if (!directive) fail("index.html's Content-Security-Policy has no connect-src.");
  return directive.split(/\s+/).slice(1);
}

/** Checks that `html` (the built index.html) connects only to Hersir Cloud, its Reverb and the one R2 endpoint `r2`. */
export function checkCsp(html, r2) {
  const want = ["https://cloud.hersir.dev", "wss://cloud.hersir.dev", r2];
  const got = connectSrc(html);
  if (got.join(" ") !== want.join(" ")) {
    fail(`index.html's connect-src is "${got.join(" ")}", not "${want.join(" ")}".`);
  }
}

function main(argv) {
  const [what, ...args] = argv;
  const usage = "Usage: node scripts/web-release.mjs list|check <folder> <version> <commit>, or csp <index.html> <R2 endpoint>";
  if ((what === "list" || what === "check") && args.length === 3) {
    const [dir, version, commit] = args;
    if (!VERSION.test(version)) throw new Answer(2, `${version} isn't a version like 1.2.3.`);
    if (!COMMIT.test(commit)) throw new Answer(2, `${commit} isn't a 40-character commit id.`);
    if (what === "list") {
      const list = makeList(dir, version, commit);
      writeFileSync(join(dir, LIST), listText(list));
      return `${join(dir, LIST)}: ${Object.keys(list.files).length} files of Hersir ${version} (${commit}).`;
    }
    const n = checkFolder(dir, version, commit);
    return `${dir} holds exactly the ${n} files its ${LIST} names, of Hersir ${version} (${commit}), each with its sha256.`;
  }
  if (what === "csp" && args.length === 2) {
    const [page, r2] = args;
    checkCsp(readFileSync(page, "utf8"), r2);
    return `${page} connects only to https://cloud.hersir.dev, wss://cloud.hersir.dev and ${r2}.`;
  }
  throw new Answer(2, usage);
}

// run as a program, not when a test imports it
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    console.log(main(process.argv.slice(2)));
  } catch (e) {
    console.error(e instanceof Answer ? e.message : String(e?.stack ?? e));
    process.exit(e instanceof Answer ? e.code : 1);
  }
}
