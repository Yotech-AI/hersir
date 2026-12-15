// HT-57 QA: the commands Hersir asks you to run show and copy as `bash -c '…'` when your shell isn't bash, zsh or sh
// (fish, nu, …), with "Wrapped in bash -c, because your shell is fish." under them; with bash, zsh or sh, on Windows and
// when the shell is unknown they stay as the agent wrote them.
// - bashWrap: `'` written as `'\''`, `$`, `&&`, newlines and heredocs left alone, several lines in one `bash -c`.
// - The wrapped text gives bash the same command in a POSIX shell and in fish, read here by each one's quoting rules: fish
//   reads `\\` and `\'` inside '…' as escapes, so a command with a backslash is in the list too. On Linux and macOS
//   scripts/bash-wrap.test.mjs runs them for real (sh, and fish when it is installed).
// - useUserShell asks Hersir once (user_shell), gives "" until the answer and when the call fails.
import { beforeEach, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({
  asks: 0,
  answer: (): Promise<unknown> => Promise.resolve(""),
  set: [] as unknown[],
  cleanups: [] as (() => void)[],
}));
// the api's userShell, counted
vi.mock("../api", () => ({ userShell: () => { h.asks++; return h.answer(); } }));
// useUserShell called as a function: useState gives its initial value and records what is set, useEffect runs at once
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => [typeof init === "function" ? (init as () => unknown)() : init,
    (v: unknown) => { h.set.push(v); }]) as typeof R.useState;
  const useEffect = ((effect: () => void | (() => void)) => { h.cleanups.push(effect() ?? (() => {})); }) as typeof R.useEffect;
  return { ...R, useState, useEffect, default: { ...R, useState, useEffect } };
});

const { bashWrap, needsBashWrap, wrapNote, forShell } = await import("./shell");

// ---- how a shell reads one word made of '…' parts and \ escapes ----

/** A POSIX shell (sh, bash, zsh): inside '…' every character is itself; outside, \x is x. */
function posixWord(s: string): string {
  let out = "";
  for (let i = 0; i < s.length;) {
    const c = s[i]!;
    if (c === "'") {
      const end = s.indexOf("'", i + 1);
      if (end < 0) throw new Error(`sh: quotes are not balanced: ${s}`);
      out += s.slice(i + 1, end);
      i = end + 1;
    } else if (c === '"') {
      const end = s.indexOf('"', i + 1);
      const part = s.slice(i + 1, end);
      if (end < 0 || /[$`\\]/.test(part)) throw new Error(`a "…" part this check doesn't read: ${s}`);
      out += part;
      i = end + 1;
    } else if (c === "\\") { out += s[i + 1] ?? ""; i += 2; } else { out += c; i++; }
  }
  return out;
}

/** fish: inside '…' \' is a quote and \\ one backslash (any other \ stays); outside, \' and \\ are the same. */
function fishWord(s: string): string {
  let out = "";
  for (let i = 0; i < s.length;) {
    const c = s[i]!;
    if (c === "'") {
      i++;
      for (;;) {
        if (i >= s.length) throw new Error(`fish: Unexpected end of string, quotes are not balanced: ${s}`);
        const d = s[i]!;
        if (d === "'") { i++; break; }
        if (d === "\\" && (s[i + 1] === "'" || s[i + 1] === "\\")) { out += s[i + 1]; i += 2; } else { out += d; i++; }
      }
    } else if (c === '"') {
      const end = s.indexOf('"', i + 1);
      const part = s.slice(i + 1, end);
      if (end < 0 || /[$`\\]/.test(part)) throw new Error(`a "…" part this check doesn't read: ${s}`);
      out += part;
      i = end + 1;
    } else if (c === "\\") {
      if (s[i + 1] !== "'" && s[i + 1] !== "\\") throw new Error(`fish reads \\${s[i + 1]} outside quotes its own way: ${s}`);
      out += s[i + 1];
      i += 2;
    } else { out += c; i++; }
  }
  return out;
}

/** What `bash -c` gets as its command when the wrapped line is pasted into `read`'s shell. */
function commandOf(wrapped: string, read: (word: string) => string): string {
  expect(wrapped.startsWith("bash -c ")).toBe(true);
  return read(wrapped.slice("bash -c ".length));
}

// The card's list (', $, &&, a newline, a heredoc), and backslashes, which fish reads inside '…' too.
const CASES: Record<string, string> = {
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
const LISTED = ["a quote", "a $ and &&", "a newline: a cd and a variable carry on to the next line", "a heredoc", "all of them at once"];

describe("bashWrap", () => {
  it("gives bash -c '<text>' with each ' written as '\\''", () => {
    expect(bashWrap("sudo pacman -S libayatana-appindicator")).toBe("bash -c 'sudo pacman -S libayatana-appindicator'");
    expect(bashWrap("echo 'a b'")).toBe(String.raw`bash -c 'echo '\''a b'\'''`);
    expect(bashWrap("'")).toBe(String.raw`bash -c ''\'''`);
  });

  it("writes each \\ as '\\\\' outside the quotes, so fish reads no escape in them; a command without one wraps as before", () => {
    expect(bashWrap(String.raw`printf 'a\\b'`)).toBe(String.raw`bash -c 'printf '\''a'\\''\\'b'\'''`);
    expect(bashWrap(String.raw`echo it\'s`)).toBe(String.raw`bash -c 'echo it'\\''\''s'`);
    expect(bashWrap("\\")).toBe(String.raw`bash -c ''\\''`);
    const plain = "cd /srv && echo 'done' $HOME";
    expect(bashWrap(plain)).toBe(`bash -c '${plain.replace(/'/g, String.raw`'\''`)}'`);
  });

  it("leaves $, $(…), &&, export and a heredoc as they are", () => {
    const text = "export X=1 && echo \"$X $(pwd)\"";
    expect(bashWrap(text)).toBe(`bash -c '${text}'`);
    const heredoc = "cat <<EOF > /etc/x.conf\nkey=$HOME\nEOF";
    expect(bashWrap(heredoc)).toBe(`bash -c '${heredoc}'`);
  });

  it("keeps a command of several lines in one bash -c, so a cd or a variable carries on", () => {
    const w = bashWrap("cd /srv/app\nX=1\nmake install");
    expect(w.match(/bash -c/g)).toHaveLength(1);
    expect(w).toBe("bash -c 'cd /srv/app\nX=1\nmake install'");
  });

  for (const name of LISTED) {
    it(`a POSIX shell and fish give bash the command unchanged: ${name}`, () => {
      expect(commandOf(bashWrap(CASES[name]!), posixWord)).toBe(CASES[name]);
      expect(commandOf(bashWrap(CASES[name]!), fishWord)).toBe(CASES[name]);
    });
  }

  for (const name of Object.keys(CASES).filter((n) => !LISTED.includes(n))) {
    it(`a POSIX shell and fish give bash the command unchanged, also with a backslash: ${name}`, () => {
      expect(commandOf(bashWrap(CASES[name]!), posixWord)).toBe(CASES[name]);
      expect(commandOf(bashWrap(CASES[name]!), fishWord)).toBe(CASES[name]);
    });
  }
});

describe("which shell gets them wrapped", () => {
  it("fish, nu and any other shell that isn't bash, zsh or sh", () => {
    for (const s of ["fish", "nu", "xonsh", "elvish", " fish\n"]) expect(needsBashWrap(s), s).toBe(true);
  });

  it("not bash, zsh or sh, not Windows' shells, and not an unknown shell", () => {
    for (const s of ["bash", "zsh", "sh", "Bash", "ZSH", "", "  ", "pwsh.exe", "powershell.exe", "cmd.exe", "PWSH.EXE", "pwsh", "powershell", "cmd"]) {
      expect(needsBashWrap(s), JSON.stringify(s)).toBe(false);
    }
  });

  it("the line under them names your shell", () => {
    expect(wrapNote("fish")).toBe("Wrapped in bash -c, because your shell is fish.");
    expect(wrapNote("nu")).toBe("Wrapped in bash -c, because your shell is nu.");
  });

  it("forShell: wrapped with the line for fish, as they are and no line for bash, zsh, sh, Windows and an unknown shell", () => {
    const cmds = ["sudo pacman -S fish", "cd /srv && echo 'done'"];
    expect(forShell(cmds, "fish")).toEqual({ commands: cmds.map(bashWrap), note: "Wrapped in bash -c, because your shell is fish." });
    for (const s of ["bash", "zsh", "sh", "pwsh.exe", "cmd.exe", ""]) expect(forShell(cmds, s)).toEqual({ commands: cmds, note: null });
  });
});

describe("useUserShell", () => {
  const settle = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };
  beforeEach(() => {
    vi.resetModules();
    h.asks = 0; h.set = []; h.cleanups = [];
  });

  it("is \"\" until Hersir answers, then your shell's name; asked once for every place that shows commands", async () => {
    h.answer = () => Promise.resolve("fish");
    const { useUserShell } = await import("./shell");
    expect(useUserShell()).toBe("");
    expect(useUserShell()).toBe("");
    await settle();
    expect(h.set).toEqual(["fish", "fish"]);
    // a place drawn after the answer has it at once
    expect(useUserShell()).toBe("fish");
    expect(h.asks).toBe(1);
  });

  it("gives \"\" when the call fails or answers no text, so the commands stay as they are", async () => {
    for (const answer of [() => Promise.reject(new Error("unknown command user_shell")), () => Promise.resolve(null)]) {
      await settle();
      vi.resetModules(); h.set = []; h.answer = answer;
      const { useUserShell } = await import("./shell");
      expect(useUserShell()).toBe("");
      await settle();
      expect(h.set).toEqual([""]);
      expect(useUserShell()).toBe("");
    }
  });

  it("sets nothing when the place is gone before the answer", async () => {
    let answer: (s: string) => void = () => {};
    h.answer = () => new Promise((r) => { answer = r; });
    const { useUserShell } = await import("./shell");
    useUserShell();
    h.cleanups.forEach((c) => c());
    answer("fish");
    await settle();
    expect(h.set).toEqual([]);
  });
});
