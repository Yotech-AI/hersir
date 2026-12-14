// "Run this for me" (GA-31): the commands an agent asks you to run because it may not run them itself (sudo, an install,
// a command its list refuses), each exactly as it wrote it with a copy button, and `action`: Done, continue, which
// continues its run. On the card's Run panel and in the chat's Waiting for you. GA-369: Settings → Runs shows a command Hersir asks you to
// run the same way, with its own `head` and `foot` and no action. HT-57: `wrap` (an agent's commands) shows and copies them
// in `bash -c` when your shell isn't bash, zsh or sh, with a quiet line under them.
import { useState, type ReactNode } from "react";
import { Check, Copy } from "lucide-react";
import { forShell, useUserShell } from "../lib/shell";

export function RunForMe({ commands: asked, agent, action, head, foot, wrap }: {
  commands: string[]; agent?: string | null; action?: ReactNode; head?: ReactNode; foot?: ReactNode; wrap?: boolean;
}) {
  const shell = useUserShell();
  const { commands, note } = wrap ? forShell(asked, shell) : { commands: asked, note: null };
  const [copied, setCopied] = useState<number | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const copy = async (i: number) => {
    try {
      await navigator.clipboard.writeText(commands[i]);
      setErr(null);
      setCopied(i);
      setTimeout(() => setCopied((c) => (c === i ? null : c)), 2000);
    } catch { setErr("Couldn't copy to the clipboard"); }
  };
  const one = commands.length === 1;
  const who = agent || "The agent";
  return (
    <div className="run-for-me" role="group" aria-label="Run this for me">
      <div className="rfm-head">{head ?? <>{who} asks you to run {one ? "this command" : "these commands"}:</>}</div>
      <ul>
        {commands.map((c, i) => (
          <li key={i}>
            <code className="mono">{c}</code>
            <button className="btn sm ghost" aria-label={`Copy ${c}`} title="Copy" onClick={() => copy(i)}>
              {copied === i ? <><Check className="icon" />Copied</> : <><Copy className="icon" />Copy</>}</button>
          </li>
        ))}
      </ul>
      {note && <div className="rfm-wrapped">{note}</div>}
      <div className="rfm-foot">
        <span className="grow">{foot ?? <>Run {one ? "it" : "them"} in a terminal, then press Done, continue: {agent || "the agent"} checks that {one ? "it" : "they"} worked
          and carries on.</>}</span>
        {action}
      </div>
      {err && <div role="alert" style={{ color: "var(--danger)", marginTop: 6 }}>{err}</div>}
    </div>
  );
}
