// Add a device, on a host (GA-328; GA-317's sheet B, B6 and B7; research 3.13 steps 1 and 3): the host asks Hersir Cloud for
// a pairing slot (remote_pair_start) and shows its QR code (on white in both themes, for a phone's camera) and the HP- code
// to type on another computer, with how long it works. When a device joins (GA-384: the event remote-changed, whose status
// carries the pairing again, with `joined`), it asks whether to add it, says what it may do, and answers remote_pair_answer.
// A new device may do what you can do on the host (`full`): Board and chat only, a choice here before GA-381, didn't hold and
// comes back with the phone app. Cancel, Escape or a click outside ends the pairing (remote_pair_cancel). A pairing that ended
// (its `problem`: a code that didn't match, or ran out) and an expired code say so and offer a new one.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { LoaderCircle } from "lucide-react";
import { onRemoteChanged, remotePairAnswer, remotePairCancel, remotePairStart } from "../api";
import type { Pairing, RemoteStatus } from "../types";
import { ADD_DEVICE_TEXT, addDeviceTitle, EXPIRED, joinAsk, joinText, worksUntil } from "../lib/remote";
import { QrCode } from "./QrCode";

/** A dialog as BackupSettings' ask: Escape and a click outside close it; Tab stays inside. */
export function AskBox({ id, title, wide, onClose, children, actions }: {
  id: string; title: string; wide?: boolean; onClose: () => void; children: ReactNode; actions: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { box.current?.querySelector<HTMLElement>("[data-autofocus], input, button")?.focus(); }, []);
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onClose(); return; }
    if (e.key !== "Tab" || !box.current) return;
    const all = [...box.current.querySelectorAll<HTMLElement>("button:not([disabled]), input:not([disabled])")];
    const first = all[0], last = all[all.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last?.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus(); }
  };
  return (
    <div className="ask-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={box} className={`ask bk-ask remote-ask${wide ? " wide" : ""}`} role="dialog" aria-modal="true" aria-labelledby={`${id}-q`} onKeyDown={onKey}>
        <h2 id={`${id}-q`}>{title}</h2>
        {children}
        <div className="ask-actions">{actions}</div>
      </div>
    </div>
  );
}

export function PairDialog({ host, onDone }: { host: string; onDone: (s?: RemoteStatus) => void }) {
  const [pairing, setPairing] = useState<Pairing | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [now, setNow] = useState(() => Date.now());
  const [round, setRound] = useState(0);
  const alive = useRef(true);
  const current = useRef<Pairing | null>(null);
  // the pairing shown now, whose changes the dialog takes: none while it asks for a new one
  const shownId = useRef<string | null>(null);
  const answered = useRef(false);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);

  // a pairing slot, and a new one after Show a new code
  useEffect(() => {
    let live = true;
    setPairing(null);
    setErr(null);
    answered.current = false;
    shownId.current = null;
    remotePairStart().then((p) => {
      if (live) { setPairing(p); current.current = p; shownId.current = p.pairingId; } else remotePairCancel(p.pairingId).catch(() => {});
    }).catch((e) => { if (live) setErr(String(e)); });
    return () => { live = false; };
  }, [round]);
  // leaving without an answer ends the pairing
  useEffect(() => () => {
    const p = current.current;
    if (p && !answered.current) remotePairCancel(p.pairingId).catch(() => {});
  }, []);
  // the clock, for Works until and the expiry
  useEffect(() => { const t = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(t); }, []);
  // a device that joins, or a pairing that ends: the host sends its status (remote-changed) with the pairing again, `joined` or
  // `problem` set. Another pairing's, or none, changes nothing here.
  useEffect(() => {
    let live = true;
    let un: (() => void) | undefined;
    onRemoteChanged((s) => {
      const p = s?.pairing;
      if (!live || !p || !shownId.current || p.pairingId.toLowerCase() !== shownId.current.toLowerCase()) return;
      current.current = p;
      setPairing(p);
    }).then((f) => (live ? (un = f) : f())).catch(() => {});
    return () => { live = false; un?.(); };
  }, []);

  const cancel = () => onDone();
  const answer = (add: boolean) => {
    const p = pairing;
    if (!p) return;
    setBusy(true);
    setErr(null);
    remotePairAnswer(p.pairingId, add, "full")
      .then((s) => { answered.current = true; if (alive.current) onDone(s); })
      .catch((e) => { if (alive.current) setErr(String(e)); })
      .finally(() => { if (alive.current) setBusy(false); });
  };

  // a pairing that ended can't be answered (the host refuses Add once its code ran out), so its problem goes before the question
  const problem = pairing?.problem ?? null;
  const joined = problem ? null : pairing?.joined ?? null;
  if (joined && pairing) {
    return (
      <AskBox id="pair-join" title={joinAsk(joined.name, host)} onClose={() => answer(false)} actions={
        <>
          <button type="button" className="btn ghost" disabled={busy} onClick={() => answer(false)}>Cancel</button>
          <button type="button" className="btn primary" disabled={busy} onClick={() => answer(true)} data-autofocus>Add</button>
        </>
      }>
        <p>{joinText(host)}</p>
        {err && <div className="error" role="alert">{err}</div>}
      </AskBox>
    );
  }

  const ended = problem ?? (!!pairing && pairing.expiresAt <= now ? EXPIRED : null);
  return (
    <AskBox id="pair-add" title={addDeviceTitle(host)} wide onClose={cancel} actions={
      <button type="button" className="btn ghost" onClick={cancel} data-autofocus>Cancel</button>
    }>
      <p>{ADD_DEVICE_TEXT}</p>
      {!pairing ? (err ? <div className="error" role="alert">{err}</div>
        : <span className="gh-line bk-step" role="status"><LoaderCircle className="icon spin" /><span>Asking Hersir Cloud for a code…</span></span>)
        : ended ? (
          <div className="pair-expired">
            <span>{ended}</span>
            <button type="button" className="btn sm" onClick={() => setRound((n) => n + 1)}>Show a new code</button>
          </div>
        ) : (
          <div className="pair-code">
            <QrCode text={pairing.qr} label={`QR code to pair with ${host}`} />
            <div className="pair-type">
              <span className="muted">Or type this code</span>
              <span className="pair-hp mono" aria-label="Pairing code">{pairing.code}</span>
              <span className="muted small">{worksUntil(pairing.expiresAt)}</span>
            </div>
          </div>
        )}
    </AskBox>
  );
}
