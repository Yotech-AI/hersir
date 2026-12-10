// Tests for scripts/engine-deps.mjs (GA-440): Hersir's engine, crates/hersir-engine, uses no crate of Tauri's, GTK's or
// WebKit's on Linux, macOS or Windows. The check itself is checked too: it finds them in the app's own tree, and in a
// made-up one, and CI runs it on each system, before GTK and WebKitGTK are on the Linux one.
import { spawnSync } from "node:child_process";
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";
import { TARGETS, engineTree, windowCrates } from "./engine-deps.mjs";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const SCRIPT = join(ROOT, "scripts", "engine-deps.mjs");
const read = (path) => readFileSync(join(ROOT, path), "utf8").replace(/\r\n/g, "\n");
const scratch = mkdtempSync(join(tmpdir(), "engine-deps-"));
afterAll(() => rmSync(scratch, { recursive: true, force: true }));

const names = (tree) => windowCrates(tree).map((path) => path.at(-1));
const run = (env = process.env) => spawnSync(process.execPath, [SCRIPT], { cwd: ROOT, encoding: "utf8", env });

describe("Hersir's engine runs without a window (GA-440)", () => {
  it("uses no crate of Tauri's, GTK's or WebKit's on Linux, macOS and Windows", () => {
    const got = run();
    expect(got.stderr).toBe("");
    expect(got.stdout.trim().split("\n")).toEqual(
      ["Linux", "macOS", "Windows"].map((system) => `${system}: hersir-engine uses no crate of Tauri's, GTK's or WebKit's.`),
    );
    expect(got.status).toBe(0);
  }, 120_000);

  it("looks at the engine's whole tree on each system, not at an empty answer", () => {
    for (const target of Object.values(TARGETS)) {
      const tree = engineTree(target).split(/\r?\n/);
      expect(tree[0], target).toMatch(/^0hersir-engine v/);
      for (const crate of ["1gizai-core", "1gizai-agents", "1tokio"]) expect(tree.some((l) => l.startsWith(`${crate} v`)), `${target}: ${crate}`).toBe(true);
    }
  }, 120_000);

  it.each([
    ["Linux", ["tauri", "tao", "wry", "muda", "tray-icon", "gtk", "gdk", "webkit2gtk", "webkit2gtk-sys", "tauri-plugin-dialog"]],
    ["macOS", ["tauri", "tao", "wry", "muda", "tray-icon", "objc2-web-kit"]],
    ["Windows", ["tauri", "tao", "wry", "muda", "tray-icon", "webview2-com"]],
  ])("finds them in the app's own tree on %s, which has a window", (system, crates) => {
    const got = spawnSync("cargo", ["tree", "--locked", "-p", "gizai", "-e", "normal", "--prefix", "depth", "--target", TARGETS[system]],
      { cwd: ROOT, encoding: "utf8", maxBuffer: 1 << 28 });
    expect(got.status, got.stderr).toBe(0);
    expect(names(got.stdout)).toEqual(expect.arrayContaining(crates));
    // and none of them through the engine
    expect(windowCrates(got.stdout).filter((path) => path.includes("hersir-engine"))).toEqual([]);
  }, 120_000);
});

describe("the check itself", () => {
  const tree = [
    "0hersir-engine v0.24.0 (/hersir/crates/hersir-engine)",
    "1keepawake v0.6.0",
    "2a-dialog v1.0.0",
    "3gtk v0.18.2",
    "4gtk-sys v0.18.2",
    "2libc v0.2.190",
    "1tokio v1.52.0",
    "2gtk v0.18.2 (*)",
    "1tauri-plugin-dialog v2.8.1",
  ];

  it("names each window crate once, with what brings it in", () => {
    const want = [
      ["hersir-engine", "keepawake", "a-dialog", "gtk"],
      ["hersir-engine", "keepawake", "a-dialog", "gtk", "gtk-sys"],
      ["hersir-engine", "tauri-plugin-dialog"],
    ];
    expect(windowCrates(tree.join("\n"))).toEqual(want);
    expect(windowCrates(tree.join("\r\n")), "as cargo prints it on Windows").toEqual(want);
  });

  it("finds each of the card's names and their -sys crates, and no other crate whose name starts alike", () => {
    const all = (list) => ["0hersir-engine v1.0.0", ...list.map((name) => `1${name} v1.0.0`)].join("\n");
    const window = ["tauri", "tauri-runtime-wry", "tao", "wry", "gtk", "gtk-sys", "gtk4", "gdk-pixbuf-sys", "glib", "webkit2gtk", "webkit2gtk-sys",
      "javascriptcore-rs", "soup3", "webview2-com", "objc2-web-kit"];
    expect(names(all(window))).toEqual(window);
    expect(names(all(["taos", "wryneck", "gtkish", "glibc_version", "atkinson", "objc2-io-kit", "objc2-core-foundation", "dbus", "keepawake", "windows-sys"]))).toEqual([]);
  });

  // a stand-in for cargo, first on PATH (Windows starts no script without its .cmd)
  const cargo = (name, script) => {
    const bin = join(scratch, name);
    mkdirSync(bin);
    writeFileSync(join(bin, "cargo"), `#!/bin/sh\n${script}\n`);
    chmodSync(join(bin, "cargo"), 0o755);
    return { ...process.env, PATH: `${bin}${delimiter}${process.env.PATH}` };
  };

  it.skipIf(process.platform === "win32")("ends with 1 when one comes in, and names it for the system it is on", () => {
    writeFileSync(join(scratch, "with.txt"), `${tree.slice(0, 4).join("\n")}\n`);
    writeFileSync(join(scratch, "without.txt"), `${tree[0]}\n`);
    const got = run(cargo("one", `case "$*" in *linux*) cat "${scratch}/with.txt";; *) cat "${scratch}/without.txt";; esac`));
    expect(got.status).toBe(1);
    expect(got.stderr).toContain("Linux: hersir-engine uses gtk: hersir-engine → keepawake → a-dialog → gtk");
    expect(got.stderr).not.toMatch(/macOS|Windows/);
    expect(got.stdout).toContain("macOS: hersir-engine uses no crate");
  });

  it.skipIf(process.platform === "win32")("ends with 2 when cargo can't say, never with 0", () => {
    const got = run(cargo("broken", `echo "error: the lock file needs to be updated" >&2; exit 101`));
    expect(got.status).toBe(2);
    expect(got.stderr).toContain("the lock file needs to be updated");
    expect(got.stdout).toBe("");
  });
});

describe("CI keeps it so (.github/workflows/ci.yml)", () => {
  const steps = read(".github/workflows/ci.yml").split(/\n(?= {6}- )/);
  const at = (what) => {
    const found = steps.map((s, i) => [s, i]).filter(([s]) => s.includes(what));
    expect(found.map(([s]) => s.split("\n")[0]), what).toHaveLength(1);
    return found[0][1];
  };

  it("runs the check on each system", () => {
    const step = steps[at("run: node scripts/engine-deps.mjs")];
    expect(step).not.toContain("runner.os");
    expect(step).not.toContain("continue-on-error");
  });

  it("tests the engine on Linux while GTK and WebKitGTK aren't installed: it makes sure of that first, and they come after", () => {
    const tests = at("cargo test -p hersir-engine");
    const window = steps.findIndex((s) => s.includes("apt-get install") && s.includes("libwebkit2gtk-4.1-dev"));
    expect(steps[tests]).toContain("runner.os == 'Linux'");
    expect(steps[tests]).toMatch(/for lib in gtk\+-3\.0 webkit2gtk-4\.1; do\s+if pkg-config --exists "\$lib"; then .*exit 1; fi/);
    expect(steps[tests]).not.toContain("continue-on-error");
    expect(window).toBeGreaterThan(tests);
    // nothing before the engine's tests installs the window's packages
    expect(steps.slice(0, tests).filter((s) => /run:/.test(s) && /install[^\n]*(gtk|webkit)/i.test(s))).toEqual([]);
  });
});
