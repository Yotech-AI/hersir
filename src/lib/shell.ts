// HT-57: the commands Hersir asks you to run (Run this for me, on a card and under Waiting for you) are written for bash:
// `&&`, `$(…)`, `export X=…`, heredocs. In fish or nu they fail when pasted, so there they show and copy wrapped in
// `bash -c '…'`. With bash, zsh or sh, and on Windows, they stay as the agent wrote them.
import { useEffect, useState } from "react";
import { userShell } from "../api";

/** `text` as one `bash -c '…'`: each `'` in it written as `'\''`, and each `\` as `'\\'`, outside the quotes. fish reads
 *  `\\` and `\'` inside '…' as escapes, so a backslash left inside them would change the command or break the quotes. A
 *  command of several lines stays one `bash -c`, so a `cd` or a variable carries on to the next line. */
export function bashWrap(text: string): string {
  return `bash -c '${text.replace(/['\\]/g, (c) => `'\\${c}'`)}'`;
}

/** The shells that run a bash command as it is written. */
const POSIX = new Set(["bash", "zsh", "sh"]);
/** Windows' shells: there the commands stay as they are. */
const WINDOWS = new Set(["pwsh", "powershell", "cmd"]);

/** Whether the commands are wrapped for `shell` (`userShell`'s file name): not for bash, zsh or sh, not on Windows, and not
 *  when the shell is unknown (""). */
export function needsBashWrap(shell: string): boolean {
  const name = shell.trim().toLowerCase();
  if (!name || /\.exe$/.test(name)) return false;
  return !POSIX.has(name) && !WINDOWS.has(name);
}

/** The quiet line under wrapped commands. */
export const wrapNote = (shell: string) => `Wrapped in bash -c, because your shell is ${shell.trim()}.`;

/** The commands as they show and copy for your shell, and the line under them (null when they aren't wrapped). */
export function forShell(commands: string[], shell: string): { commands: string[]; note: string | null } {
  return needsBashWrap(shell) ? { commands: commands.map(bashWrap), note: wrapNote(shell) } : { commands, note: null };
}

// Your shell doesn't change while Hersir runs: asked once.
let asked: Promise<string> | null = null;
let known: string | null = null;

function askShell(): Promise<string> {
  if (!asked) {
    try {
      asked = Promise.resolve(userShell()).then((s) => (typeof s === "string" ? s : ""), () => "");
    } catch {
      asked = Promise.resolve("");
    }
    asked.then((s) => { known = s; });
  }
  return asked;
}

/** Your shell's file name ("" until it is known, or when it is unknown). */
export function useUserShell(): string {
  const [shell, setShell] = useState(known ?? "");
  useEffect(() => {
    let live = true;
    askShell().then((s) => { if (live) setShell(s); });
    return () => { live = false; };
  }, []);
  return shell;
}
