import { Plus } from "lucide-react";
import { useEffect, useState } from "react";
import { findClis, listClis, saveClis } from "../api";
import { CLAUDE_CODE, cliSummary, GROK_CLAUDE_SETUP, KIND_LABEL, NOT_SIGNED_IN, OPENCODE_ALLOWS, parseEnv } from "../lib/clis";
import { cliLetter } from "../lib/statusBar";
import type { Cli, CliKind, CliStatus } from "../types";

/** HT-15 (Figma frames 05 and 06): the CLIs that have accounts, a group each, in this order. HT-103: OpenCode. HT-104: Grok Build.
 *  HT-107: Antigravity. */
const ACCOUNT_KINDS: CliKind[] = ["claude_code", "codex", "opencode", "grok", "antigravity"];
/** HT-103: a group's own line under its name: what the CLI allows. */
const KIND_LINE: Partial<Record<CliKind, string>> = { opencode: OPENCODE_ALLOWS };
/** What an account of each kind is called on screen: "Add another Claude account". */
const ACCOUNT: Record<CliKind, string> = {
  claude_code: "Claude", codex: "Codex", opencode: "OpenCode", grok: "Grok", muse: "Muse", antigravity: "Antigravity", acp: "CLI", other: "CLI",
};
/** The program each kind usually has: the built-in Claude Code's command when none is set, and the examples. */
const PROGRAM: Record<CliKind, string> = {
  claude_code: "claude", codex: "codex", opencode: "opencode", grok: "grok", muse: "muse", antigravity: "agy", acp: "", other: "",
};
/** The Program field's example (Other CLIs): a name, or a path as this system writes one. */
const programHint = () => (typeof navigator !== "undefined" && /Windows/.test(navigator.userAgent || "")
  ? "opencode or C:\\…\\npm\\opencode.cmd" : "opencode or /usr/local/bin/opencode");
const OTHER_ENV_HINT = "Optional, one NAME=value per line. Kept as plain text: don't paste a key.";

/** The hint under "Command you type" (frame 06). */
export function commandHint(kind: CliKind): string {
  return `What you type in a terminal to start ${KIND_LABEL[kind]} on that account: an alias, a function or a script. `
    + "Hersir runs it through your own shell and tries it once before saving.";
}

/** What runs on a CLI, in one quiet line: "The Chief · Backend Agent, QA Agent", "4 agents". */
export function runsOnLine(c: Pick<CliStatus, "chief" | "agents">): string {
  const agents = c.agents ?? [];
  const parts = c.chief ? ["The Chief"] : [];
  if (agents.length > 0) parts.push(agents.length <= 2 ? agents.join(", ") : `${agents.length} agents`);
  return parts.join(" · ");
}

/** The command a row shows: the command you type, or for an account from before its lines and its program, read only. */
function commandOf(c: CliStatus): string {
  if (c.id === CLAUDE_CODE) return c.command || PROGRAM.claude_code;
  if (c.shell) return c.command;
  return cliSummary(c);
}

type Account = { id: string; kind: CliKind; name: string; command: string };
type Other = { id: string; name: string; command: string; env: string; args: string };
const bare = (c: CliStatus): Cli => ({ id: c.id, name: c.name, kind: c.kind, command: c.command, env: c.env, args: c.args, shell: !!c.shell,
  ...(c.claudeSetup ? { claudeSetup: true } : {}) });

/** Settings → Coding CLIs: a group per CLI with its accounts (HT-15: an account is the command you type), the CLIs found on
 *  this computer that aren't added yet, and other programs. Each change is saved at once. */
export function CliSettings() {
  const [list, setList] = useState<CliStatus[] | null>(null);
  const [found, setFound] = useState<Cli[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [account, setAccount] = useState<Account | null>(null);
  const [other, setOther] = useState<Other | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    listClis().then(setList).catch((e) => setErr(String(e)));
    findClis().then((f) => setFound(Array.isArray(f) ? f : [])).catch(() => setFound([]));
  }, []);
  if (err && !list) return <span className="warn">{err}</span>;
  if (!list) return <span className="faint">Looking for your CLIs…</span>;
  const added = list.filter((c) => c.id !== CLAUDE_CODE);
  const store = async (next: Cli[], done: string) => {
    setBusy(true);
    try {
      const saved = await saveClis(next);
      setList(saved); setMsg(done); setErr(null); setAccount(null); setOther(null);
      setFound((f) => f.filter((x) => !saved.some((s) => s.name.toLowerCase() === x.name.toLowerCase())));
    } catch (e) { setErr(String(e)); }
    setBusy(false);
  };
  const replace = (c: Cli, id: string) => (id ? added.map((o) => (o.id === id ? c : bare(o))) : [...added.map(bare), c]);
  const saveAccount = () => {
    if (!account) return;
    const was = added.find((o) => o.id === account.id);
    const c: Cli = { id: account.id, name: account.name.trim(), kind: account.kind, command: account.command.trim(), env: was?.env ?? [], args: "", shell: true,
      ...(was?.claudeSetup ? { claudeSetup: true } : {}) };
    store(replace(c, account.id), account.id ? `Saved ${c.name}.` : `Added ${c.name}.`);
  };
  const saveOther = () => {
    if (!other) return;
    // HT-99: an Other that is the command you type (an entry saved as Gemini that was one) stays one
    const shell = !!added.find((o) => o.id === other.id && other.id)?.shell;
    const c: Cli = { id: other.id, name: other.name.trim(), kind: "other", command: other.command.trim(), env: parseEnv(other.env), args: other.args.trim(), ...(shell ? { shell } : {}) };
    store(replace(c, other.id), other.id ? `Saved ${c.name}.` : `Added ${c.name}.`);
  };
  const remove = (c: CliStatus) => store(added.filter((o) => o.id !== c.id).map(bare), `Removed ${c.name}.`);
  // HT-104: a Grok Build account's switch for your Claude Code setup, saved at once
  const claudeSetup = (c: CliStatus, on: boolean) => store(added.map((o) => (o.id === c.id ? { ...bare(o), claudeSetup: on } : bare(o))),
    `Saved ${c.name}.`);
  const connect = (c: Cli) => store([...added.map(bare), c], `Added ${c.name}.`);
  const editAccount = (a: Account) => { setAccount(a); setOther(null); setMsg(null); setErr(null); };
  const editOther = (o: Other) => { setOther(o); setAccount(null); setMsg(null); setErr(null); };

  const accountForm = (kind: CliKind) => account && account.kind === kind && (
    <div className="cli-edit cli-account" role="group" aria-label={account.id ? `Edit ${account.name}` : `Add a ${ACCOUNT[kind]} account`}>
      <b className="wide">{account.id ? `Edit ${account.name}` : `Add a ${ACCOUNT[kind]} account`}</b>
      <label>Name<input className="input" value={account.name} onChange={(e) => setAccount({ ...account, name: e.target.value })}
        placeholder={`${ACCOUNT[kind]} Work`} autoFocus /></label>
      <label className="cl-typed">Command you type<input className="input mono" value={account.command}
        onChange={(e) => setAccount({ ...account, command: e.target.value })} placeholder={`${PROGRAM[kind]}-work`} /></label>
      <span className="hint wide">{commandHint(kind)}</span>
      <span className="cl-actions"><button className="btn ghost sm" disabled={busy} onClick={() => setAccount(null)}>Cancel</button>
        <button className="btn primary sm" disabled={busy || !account.name.trim() || !account.command.trim()} onClick={saveAccount}>
          {busy ? "Trying…" : account.id ? "Save account" : "Add account"}</button></span>
    </div>
  );

  const row = (c: CliStatus, isDefault: boolean) => {
    const before = !c.shell && c.id !== CLAUDE_CODE;
    return (
      <li key={c.id}>
        <span className="cl-name"><span className="cl-title"><b>{c.name}</b>{isDefault && <span className="badge">default</span>}
          <span className="mono faint cl-cmd" title={commandOf(c)}>{commandOf(c)}</span></span>
          {before && c.env.length > 0 && <span className="hint">Its lines from before stay as they are.</span>}
          {c.kind === "grok" && <label className="check"><input type="checkbox" checked={!!c.claudeSetup} disabled={busy}
            onChange={(e) => claudeSetup(c, e.target.checked)} />{GROK_CLAUDE_SETUP}</label>}
          {c.problem && <span className="warn">{c.problem}</span>}
          {!c.problem && c.login === "no" && c.loginHint && <span className="warn">{NOT_SIGNED_IN[0]} <span className="mono">{c.loginHint}</span> {NOT_SIGNED_IN[1]}</span>}</span>
        {runsOnLine(c) && <span className="faint cl-on">{runsOnLine(c)}</span>}
        {c.shell && <button className="btn ghost sm" disabled={busy}
          onClick={() => editAccount({ id: c.id, kind: c.kind, name: c.name, command: c.command })}>Edit</button>}
        {c.id !== CLAUDE_CODE && <button className="btn ghost sm" disabled={busy} onClick={() => remove(c)}>Remove</button>}
      </li>
    );
  };

  const groups = ACCOUNT_KINDS.map((kind) => ({ kind, rows: list.filter((c) => c.kind === kind), found: found.filter((c) => c.kind === kind) }))
    .filter((g) => g.kind === "claude_code" || g.rows.length > 0 || g.found.length > 0);
  const others = added.filter((c) => c.kind === "other");
  const foundOthers = found.filter((c) => c.kind === "other");
  return (
    <div className="cli-list">
      {groups.map(({ kind, rows, found: here }) => {
        const version = rows.find((c) => c.version)?.version;
        return (
          <section key={kind} className="cli-group" aria-label={KIND_LABEL[kind]}>
            <div className="cli-head"><span className="sb-cli" aria-hidden>{cliLetter(kind, KIND_LABEL[kind])}</span>
              <b>{KIND_LABEL[kind]}</b>{version && <span className="mono faint">{version}</span>}
              {rows.length === 0 ? <span className="faint">Found on this computer</span>
                : rows.some((c) => !c.problem) && <span className="badge ok">Connected</span>}
              {rows.length === 0 && here.map((f) => (
                <button key={f.command} className="btn sm cl-connect" disabled={busy} onClick={() => connect(f)}>Connect</button>))}
            </div>
            {KIND_LINE[kind] && <span className="hint cl-line">{KIND_LINE[kind]}</span>}
            {rows.length > 0 && <ul>{rows.map((c, i) => row(c, i === 0))}</ul>}
            {rows.length > 0 && (accountForm(kind) || (
              <button className="btn ghost sm cl-add" disabled={busy}
                onClick={() => editAccount({ id: "", kind, name: "", command: "" })}><Plus className="icon" />{`Add another ${ACCOUNT[kind]} account`}</button>))}
          </section>
        );
      })}
      {(others.length > 0 || foundOthers.length > 0 || other) && (
        <section className="cli-group" aria-label="Other CLIs">
          <div className="cli-head"><b>Other CLIs</b></div>
          <ul>
            {others.map((c) => (
              <li key={c.id}>
                <span className="cl-name"><span className="cl-title"><b>{c.name}</b>
                  <span className="mono faint cl-cmd" title={cliSummary(c)}>{cliSummary(c)}</span></span>
                  {c.problem && <span className="warn">{c.problem}</span>}</span>
                {runsOnLine(c) && <span className="faint cl-on">{runsOnLine(c)}</span>}
                <button className="btn ghost sm" disabled={busy}
                  onClick={() => editOther({ id: c.id, name: c.name, command: c.command, env: c.env.join("\n"), args: c.args })}>Edit</button>
                <button className="btn ghost sm" disabled={busy} onClick={() => remove(c)}>Remove</button>
              </li>
            ))}
            {foundOthers.map((f) => (
              <li key={f.command} className="cli-found"><span className="cl-name"><span className="cl-title"><span className="sb-cli" aria-hidden>{cliLetter(f.kind, f.name)}</span>
                <b>{f.name}</b><span className="faint">Found on this computer</span></span></span>
                <button className="btn sm cl-connect" disabled={busy} onClick={() => connect(f)}>Connect</button></li>
            ))}
          </ul>
        </section>
      )}
      {other ? (
        <div className="cli-edit" role="group" aria-label={other.id ? `Edit ${other.name}` : "Add another CLI"}>
          <label>Name<input className="input" value={other.name} onChange={(e) => setOther({ ...other, name: e.target.value })} placeholder="OpenCode" autoFocus /></label>
          <label>Program<input className="input mono" value={other.command} onChange={(e) => setOther({ ...other, command: e.target.value })} placeholder={programHint()} /></label>
          <label className="wide">Environment<textarea className="textarea mono" rows={2} value={other.env} onChange={(e) => setOther({ ...other, env: e.target.value })} placeholder="NAME=value" />
            <span className="hint">{OTHER_ENV_HINT}</span></label>
          <label className="wide">Arguments<input className="input mono" value={other.args} onChange={(e) => setOther({ ...other, args: e.target.value })} placeholder="run -m {model} {prompt}" />
            <span className="hint">{"{prompt} is the task's prompt; without it the prompt goes in on stdin. {model} is the agent's model. Hersir reads its output as plain text and looks for the HERSIR_RESULT line at the end."}</span></label>
          <span className="cl-actions"><button className="btn ghost sm" disabled={busy} onClick={() => setOther(null)}>Cancel</button>
            <button className="btn primary sm" disabled={busy || !other.name.trim() || !other.command.trim()} onClick={saveOther}>{busy ? "Saving…" : other.id ? "Save CLI" : "Add CLI"}</button></span>
        </div>
      ) : (
        <div className="cl-actions">
          <button className="btn ghost sm" disabled={busy} onClick={() => editOther({ id: "", name: "", command: "", env: "", args: "" })}>Add another CLI</button>
        </div>
      )}
      {err && <span className="warn" role="alert">{err}</span>}
      {msg && !err && <span className="hint" role="status">{msg}</span>}
    </div>
  );
}
