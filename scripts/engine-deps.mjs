#!/usr/bin/env node
// Says whether Hersir's engine, crates/hersir-engine, still runs without a window (GA-440): nothing it uses on Linux,
// macOS or Windows is a crate of Tauri's, GTK's or WebKit's, also not through another crate. Hersir without its window
// is built and runs on systems that have none of them. CI runs this on every system (.github/workflows/ci.yml).
//
//   node scripts/engine-deps.mjs
//
// It asks `cargo tree -p hersir-engine -e normal` for each of the three systems, on any one of them: cargo knows a
// target without having it installed. Exit code 0: none on any system. 1: it names each such crate and what brings it
// in. 2: cargo couldn't say.
import { execFileSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("..", import.meta.url));

/** The systems Hersir runs on, each with its Rust target. */
export const TARGETS = { Linux: "x86_64-unknown-linux-gnu", macOS: "aarch64-apple-darwin", Windows: "x86_64-pc-windows-msvc" };

/** A crate that belongs to a window, by the start of its name: Tauri and its plugins, with tao, wry, the menu and the
 *  tray; GTK and the libraries it is made of; and WebKit, or Windows' WebView2. */
const WINDOW = new RegExp(`^(${[
  "tauri", "tao", "wry", "muda", "tray-icon", "libappindicator",
  "gtk", "gtk3", "gtk4", "gdk", "gdk4", "gdkx11", "gdkwayland", "atk", "cairo", "gio", "glib", "gobject", "pango",
  "webkit2gtk", "webkit6", "javascriptcore", "javascriptcore6", "soup3", "objc2-web-kit", "webview2",
].join("|")})(-|$)`);

/** The window's crates in `tree`, what `cargo tree --prefix depth` prints: each crate once, as the crates from the first
 *  one in the tree to it, so ["hersir-engine", "some-crate", "gtk"] says some-crate brings gtk in. */
export function windowCrates(tree) {
  const found = new Map();
  const path = [];
  for (const line of tree.split(/\r?\n/)) {
    const [, depth, name] = /^(\d+)(\S+) v\d/.exec(line) ?? [];
    if (!name) continue;
    path.length = Number(depth);
    path.push(name);
    if (WINDOW.test(name) && !found.has(name)) found.set(name, [...path]);
  }
  return [...found.values()];
}

/** What the engine uses on `target`, as `cargo tree` prints it. */
export function engineTree(target) {
  return execFileSync("cargo", ["tree", "--locked", "-p", "hersir-engine", "-e", "normal", "--prefix", "depth", "--target", target],
    { cwd: ROOT, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
}

function main() {
  let wrong = 0;
  for (const [system, target] of Object.entries(TARGETS)) {
    let tree;
    try {
      tree = engineTree(target);
    } catch (e) {
      console.error(`engine-deps: cargo tree failed for ${system} (${target}): ${String(e.stderr || e.message).trim()}`);
      return 2;
    }
    const crates = windowCrates(tree);
    wrong += crates.length;
    if (!crates.length) console.log(`${system}: hersir-engine uses no crate of Tauri's, GTK's or WebKit's.`);
    for (const path of crates) console.error(`${system}: hersir-engine uses ${path.at(-1)}: ${path.join(" → ")}`);
  }
  if (wrong) console.error("The engine has to run without a window: what only a window needs belongs in src-tauri, behind the engine's App trait.");
  return wrong ? 1 : 0;
}

// run as a program, not when a test imports it
if (process.argv[1] && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) process.exitCode = main();
