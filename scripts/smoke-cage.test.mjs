// GA-447 QA: the python3 and node that the app gets in scripts/smoke-cage.sh. The fake Claudes start with
// `#!/usr/bin/env python3`, and Hersir asks node for its version. On a computer where those are a version manager's shims
// (mise), the shim fails in the cage, which has XDG folders of its own, and in a card's worktree the chat start then gave
// no report. Here the script runs in a throwaway folder with such shims first on the PATH: they work in your shell and
// refuse to start where XDG_DATA_HOME is the cage's. A fake dbus-run-session stands in for the cage and the app: it asks
// env for both programs, as the app's programs do, and writes the report. Linux only, as the cage is.
import { spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

const SCRIPT = fileURLToPath(new URL("smoke-cage.sh", import.meta.url));
const linux = process.platform === "linux";
const real = linux ? spawnSync("python3", ["-c", "import sys; print(sys.executable)"], { encoding: "utf8" }).stdout.trim() : "";

describe.runIf(linux && real)("scripts/smoke-cage.sh: the cage's python3 and node (GA-447)", { timeout: 30_000 }, () => {
  let dir;
  const exe = (path, text) => { writeFileSync(path, text); chmodSync(path, 0o755); };
  /** A version manager's shim: the real program in your shell, no program in the cage. */
  const shim = (name, program) => exe(join(dir, "shims", name),
    `#!/bin/sh\nif [ -n "\${XDG_DATA_HOME:-}" ]; then echo "shim: ${name}: config not trusted" >&2; exit 1; fi\nexec "${program}" "$@"\n`);
  const run = () => {
    const r = spawnSync("bash", [join(dir, "scripts", "smoke-cage.sh"), "/no/app"], {
      encoding: "utf8", env: { HOME: dir, PATH: `${join(dir, "shims")}:/usr/bin:/bin`, TIMEOUT: "10" },
    });
    const at = r.stdout.indexOf("{");
    return { status: r.status, out: r.stdout, report: at < 0 ? null : JSON.parse(r.stdout.slice(at)) };
  };

  beforeEach(() => {
    dir = realpathSync(mkdtempSync(join(tmpdir(), "smoke-cage-")));
    for (const d of ["scripts", "shims"]) mkdirSync(join(dir, d));
    copyFileSync(SCRIPT, join(dir, "scripts", "smoke-cage.sh"));
    shim("python3", real);
    shim("node", process.execPath);
    exe(join(dir, "shims", "dbus-run-session"), `#!/bin/sh
py=$(env python3 -c 'print("python3 runs")') || exit 1
node=$(env node -p '"node runs"' 2>/dev/null) || node=none
printf '{"ready": true, "python": "%s", "node": "%s", "home": "%s"}' "$py" "$node" "$HOME" > "$GIZAI_SELFTEST"
`);
  });
  afterEach(() => rmSync(dir, { recursive: true, force: true }));

  it("are the ones your shell runs, not the shims, which refuse to start in the cage", () => {
    const r = run();
    expect(r.out).toMatch(/^SMOKE OK /);
    expect(r.report).toMatchObject({ python: "python3 runs", node: "node runs" });
    expect(r.status).toBe(0);
  });

  it("are looked up again at each start: a link left by an earlier one doesn't stay", () => {
    mkdirSync(join(dir, ".devdata", "cage-bin"), { recursive: true });
    for (const name of ["python3", "node"]) symlinkSync("/no/such/program", join(dir, ".devdata", "cage-bin", name));
    const r = run();
    expect(r.report).toMatchObject({ python: "python3 runs", node: "node runs" });
    expect(r.status).toBe(0);
  });

  it("a node that doesn't start leaves the start as it was, without a link to it", () => {
    exe(join(dir, "shims", "node"), "#!/bin/sh\nexit 127\n");
    const r = run();
    expect(r.out).toMatch(/^SMOKE OK /);
    expect(r.report).toMatchObject({ python: "python3 runs", node: "none" });
    expect(existsSync(join(dir, ".devdata", "cage-bin", "node"))).toBe(false);
  });

  it("a python3 that doesn't start fails the start at once, and says so", () => {
    exe(join(dir, "shims", "python3"), "#!/bin/sh\nexit 1\n");
    const r = run();
    expect(r.out).toBe("SMOKE FAIL: python3 doesn't start\n");
    expect(r.status).toBe(1);
  });
});
