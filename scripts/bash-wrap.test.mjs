// HT-57 QA: on Linux and macOS, a command Hersir asks you to run does the same wrapped in `bash -c '…'` (src/lib/shell.ts's
// bashWrap) as unwrapped: the wrapped line pasted in sh, and in fish when it is installed (Jefsev's shell; CI's machines
// have none), gives the output bash gives for the command itself. The card's list (', $, &&, a newline, a heredoc), a cd and
// a variable that carry on to the next line, and backslashes, which fish reads inside '…' as escapes (`\\` and `\'`).
// Each shell runs with a scratch HOME and XDG folders, so fish reads and writes no settings of your own.
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { afterAll, describe, expect, it, vi } from "vitest";

// bashWrap needs no Tauri; useUserShell's api isn't called here
vi.mock("../src/api.ts", () => ({ userShell: () => Promise.resolve("") }));
const { bashWrap } = await import("../src/lib/shell.ts");

const CASES = {
  "a quote": `echo 'it'"'"'s' && echo "it's"`,
  "a $ and &&": `X=5 && echo "$X $((X + 1)) $(echo sub)" && echo '$HOME stays'`,
  "a newline: a cd and a variable carry on to the next line": "cd /\nX=1\npwd && echo \"x is $X\"",
  "a heredoc": "cat <<'EOF'\nline $X 'q' \"d\" && no\nEOF\ncat <<EOF\nhome is set: ${HOME:+yes}\nEOF",
  "all of them at once": "cd / && export N='it'\"'\"'s'\ncat <<EOF\n$N in $(pwd)\nEOF",
  "a line that goes on after a backslash": "echo one \\\n  two",
  "a backslash before a letter": String.raw`printf 'a\nb\n'`,
  "a double backslash": String.raw`printf '%s\n' 'a\\b'`,
  "a backslash before a quote": String.raw`echo it\'s`,
  "bash's own '\\'' for a quote in quotes": String.raw`echo 'it'\''s'`,
};

const unix = process.platform !== "win32";
const onPath = (name) => (process.env.PATH ?? "").split(delimiter).some((d) => d && existsSync(join(d, name)));
const scratch = unix ? mkdtempSync(join(tmpdir(), "ht57-shell-")) : "";
afterAll(() => { if (scratch) rmSync(scratch, { recursive: true, force: true }); });
const env = () => ({ ...process.env, HOME: scratch, XDG_CONFIG_HOME: join(scratch, "config"), XDG_DATA_HOME: join(scratch, "data"),
  XDG_CACHE_HOME: join(scratch, "cache"), XDG_STATE_HOME: join(scratch, "state"), LC_ALL: "C" });
function run(file, args) {
  try {
    return execFileSync(file, args, { env: env(), cwd: scratch, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 10_000 });
  } catch (e) {
    return `exit ${e.status}: ${e.stdout ?? ""}${e.stderr ?? ""}`;
  }
}

describe.skipIf(!unix)("a wrapped command does the same as unwrapped (Linux and macOS)", () => {
  for (const [name, text] of Object.entries(CASES)) {
    it(`pasted in sh: ${name}`, () => {
      const plain = run("bash", ["-c", text]);
      expect(plain).not.toMatch(/^exit /);
      expect(run("sh", ["-c", bashWrap(text)])).toBe(plain);
    });
  }

  for (const [name, text] of Object.entries(CASES)) {
    it.skipIf(!onPath("fish"))(`pasted in fish: ${name}`, () => {
      expect(run("fish", ["--no-config", "-c", bashWrap(text)])).toBe(run("bash", ["-c", text]));
    });
  }
});
