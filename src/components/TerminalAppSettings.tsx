// Settings → MCP servers → Terminal app (GA-417, on GA-404's terminal key): `hersir` in a terminal (hersir-tui on Windows)
// signs in to this Hersir with the terminal key, which is in the keychain only. The row shows the key's fingerprint, when
// it was made and when a terminal client last used it (terminal_client_status), and Make a new key
// (terminal_client_new_key), which asks first: the old key is refused at once, and an open hersir-tui reconnects with the
// new one. Its texts are in lib/terminalApp.ts. It saves at once, as ClaudeDesktopSettings does: Save settings has nothing
// to do with it. Only on this computer's own workspace: both commands are this computer's own.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { CircleCheck, KeyRound } from "lucide-react";
import { terminalClientNewKey, terminalClientStatus } from "../api";
import { fullWhen } from "../lib/limits";
import { madeText, TA_ASK_TEXT, TA_ASK_TITLE, TA_KEY, TA_MADE, TA_NEW, TA_NO_KEY, TA_WHAT, usedText } from "../lib/terminalApp";
import type { TerminalClientStatus } from "../types";

/** Make a new key's question, the app's confirm dialog. Escape and a click beside it cancel; focus starts on Cancel and
 *  stays in the dialog. */
function NewKeyConfirm({ onMake, onCancel }: { onMake: () => void; onCancel: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  useEffect(() => { cancel.current?.focus(); }, []);
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onCancel(); return; }
    if (e.key !== "Tab" || !box.current) return;
    const all = [...box.current.querySelectorAll<HTMLElement>("button")];
    const first = all[0], last = all[all.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last?.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus(); }
  };
  return (
    <div className="ask-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onCancel(); }}>
      <div ref={box} className="ask" role="alertdialog" aria-modal="true" aria-labelledby="ta-ask-q" aria-describedby="ta-ask-why" onKeyDown={onKey}>
        <h2 id="ta-ask-q">{TA_ASK_TITLE}</h2>
        <p id="ta-ask-why">{TA_ASK_TEXT}</p>
        <div className="ask-actions">
          <button ref={cancel} type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
          <button type="button" className="btn danger" onClick={onMake}>{TA_NEW}</button>
        </div>
      </div>
    </div>
  );
}

export function TerminalAppSettings() {
  const [st, setSt] = useState<TerminalClientStatus | null>(null);
  const [busy, setBusy] = useState<"" | "load" | "new">("load");
  const [err, setErr] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  // a new key was made here: said until you leave Settings (the panel is only hidden between tabs)
  const [made, setMade] = useState(false);
  // counts Make a new key: a status asked for before it answered is older than its answer, so it is dropped
  const seq = useRef(0);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);

  const refresh = async () => {
    const mine = seq.current;
    try {
      const s = await terminalClientStatus();
      if (!alive.current || mine !== seq.current) return;
      setSt(s);
      setErr(null);
    } catch (e) { if (alive.current && mine === seq.current) setErr(String(e)); }
  };
  const load = async () => {
    setBusy("load");
    setErr(null);
    await refresh();
    if (alive.current) setBusy("");
  };
  useEffect(() => { void load(); }, []);
  // back from a terminal: when hersir-tui last used the key
  useEffect(() => {
    const onFocus = () => { if (!busy) void refresh(); };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [busy]);

  const makeKey = async () => {
    setAsking(false);
    ++seq.current;
    setBusy("new");
    setErr(null);
    setMade(false);
    try {
      const s = await terminalClientNewKey();
      if (!alive.current) return;
      setSt(s);
      setMade(true);
    } catch (e) {
      if (!alive.current) return;
      setErr(String(e));
      await refresh();
    }
    if (alive.current) setBusy("");
  };

  if (!st) {
    return (
      <div className="field wide cd" role="group" aria-label="Terminal app">
        {err ? <>
          <span className="warn" role="alert">{err}</span>
          <div><button type="button" className="btn sm" disabled={busy === "load"} onClick={() => void load()}>{busy === "load" ? "Trying…" : "Try again"}</button></div>
        </> : <span className="faint">Checking the terminal key…</span>}
      </div>
    );
  }

  return (
    <div className="field wide cd" role="group" aria-label="Terminal app">
      <span>{TA_WHAT}</span>
      {st.fingerprint ? <>
        <span className="cd-line"><KeyRound className="icon" /><span>Key <span className="mono">{st.fingerprint}</span></span></span>
        <span className="faint">
          <span title={st.madeAt != null ? fullWhen(st.madeAt) : undefined}>{madeText(st)}</span>
          {" · "}
          <span title={st.lastUsedAt != null ? fullWhen(st.lastUsedAt) : undefined}>{usedText(st)}</span>
        </span>
        <span className="hint">{TA_KEY}</span>
      </> : <span className="hint">{TA_NO_KEY}</span>}
      <div className="cd-actions">
        <button type="button" className="btn" disabled={!!busy} onClick={() => setAsking(true)}>
          {busy === "new" ? "Making a new key…" : TA_NEW}</button>
      </div>
      {made && <span className="cd-line ok" role="status"><CircleCheck className="icon" /><span>{TA_MADE}</span></span>}
      {err && <span className="warn" role="alert">{err}</span>}
      {asking && <NewKeyConfirm onMake={() => void makeKey()} onCancel={() => setAsking(false)} />}
    </div>
  );
}
