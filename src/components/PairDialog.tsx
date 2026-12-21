// Connect a phone, on a host (HT-174; Add a device before it: GA-328, GA-317's sheet B, B6 and B7; research 3.13 steps 1
// and 3): the host asks Hersir Cloud for a pairing slot (remote_pair_start) and shows its QR code (on white in both themes,
// for a phone's camera), the line under it, and the HP- code to type on another computer as a smaller line. Shortly before
// the slot runs out (its renewAt), the dialog asks for a new one (remote_pair_renew), which the host shows in its place and
// whose old slot it cancels, so the QR code never shows as expired while the dialog is open. A phone that joins with a
// matching code is kept at once (the pairing's `connected`): Phone connected, with its name, and the dialog closes by itself
// after a few seconds. Any other device that joins (GA-384: the event remote-changed, whose status carries the pairing
// again, with `joined`) is asked about, Add MacBook to PC?, says what it may do, and answers remote_pair_answer. A new
// device may do what you can do on the host (`full`). Cancel, Escape or a click outside ends the pairing
// (remote_pair_cancel; one that kept a phone is only let go). A pairing that ended (its `problem`: a code that didn't
// match) says so and offers a new one, as does a slot that ran out when no new one could be had.
import { useEffect, useRef, useState } from "react";
import { LoaderCircle } from "lucide-react";
import { onRemoteChanged, remotePairAnswer, remotePairCancel, remotePairRenew, remotePairStart } from "../api";
import type { Pairing, RemoteStatus } from "../types";
import {
  ANOTHER_COMPUTER, ASKING_CODE, CONNECT_PHONE, CONNECT_PHONE_TEXT, CONNECTED_CLOSE_MS, EXPIRED, joinAsk, joinText,
  PHONE_CONNECTED, phoneConnectedText,
} from "../lib/remote";
import { QrCode } from "./QrCode";
import { AskBox } from "./AskBox";

// HT-148: AskBox has a file of its own, so the phone's request (PairRequest) asks without loading this one
export { AskBox };

/** How long after a new slot couldn't be had the dialog asks again. */
const RENEW_RETRY_MS = 5000;

export function PairDialog({ host, onDone }: { host: string; onDone: (s?: RemoteStatus) => void }) {
  const [pairing, setPairing] = useState<Pairing | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [now, setNow] = useState(() => Date.now());
  const [round, setRound] = useState(0);
  // HT-174: why the last new slot couldn't be had, shown once the one on screen ran out
  const [renewErr, setRenewErr] = useState<string | null>(null);
  const alive = useRef(true);
  const current = useRef<Pairing | null>(null);
  // the pairing shown now, whose changes the dialog takes: none while it asks for a new one
  const shownId = useRef<string | null>(null);
  const answered = useRef(false);
  // HT-174: a new slot is asked for now; not again before this time
  const renewing = useRef(false);
  const renewAfter = useRef(0);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);

  const show = (p: Pairing) => { current.current = p; shownId.current = p.pairingId; setPairing(p); };
  const same = (a: string | null, b: string) => !!a && a.toLowerCase() === b.toLowerCase();

  // a pairing slot, and a new one after Show a new code
  useEffect(() => {
    let live = true;
    setPairing(null);
    setErr(null);
    setRenewErr(null);
    answered.current = false;
    shownId.current = null;
    renewAfter.current = 0;
    remotePairStart().then((p) => {
      if (live) show(p); else remotePairCancel(p.pairingId).catch(() => {});
    }).catch((e) => { if (live) setErr(String(e)); });
    return () => { live = false; };
  }, [round]);
  // leaving without an answer ends the pairing (one that kept a phone is only let go)
  useEffect(() => () => {
    const p = current.current;
    if (p && !answered.current) remotePairCancel(p.pairingId).catch(() => {});
  }, []);
  // the clock, for the new slot and the expiry
  useEffect(() => { const t = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(t); }, []);
  // a device that joins, or a pairing that ends: the host sends its status (remote-changed) with the pairing again, `joined`
  // or `problem` set (`connected` too for a phone it kept). Another pairing's, or none, changes nothing here.
  useEffect(() => {
    let live = true;
    let un: (() => void) | undefined;
    onRemoteChanged((s) => {
      const p = s?.pairing;
      if (!live || !p || !same(shownId.current, p.pairingId)) return;
      current.current = p;
      setPairing(p);
    }).then((f) => (live ? (un = f) : f())).catch(() => {});
    return () => { live = false; un?.(); };
  }, []);

  // HT-174: shortly before the slot runs out (or once it ran out, after sleep), a new one in its place, while nobody joined
  // it. The host answers the pairing as it is when a device joined it meanwhile.
  useEffect(() => {
    const p = pairing;
    if (!p || renewing.current || p.joined || p.connected || (p.problem && p.problem !== EXPIRED)) return;
    if (now < p.renewAt || now < renewAfter.current) return;
    renewing.current = true;
    const id = p.pairingId;
    remotePairRenew(id).then((next) => {
      if (!alive.current || !same(shownId.current, id)) return;
      setRenewErr(null);
      // the same pairing: it can't be renewed now (a device is joining it); ask again in a moment
      if (same(next.pairingId, id)) renewAfter.current = Date.now() + RENEW_RETRY_MS;
      show(next);
    }).catch((e) => {
      if (!alive.current || !same(shownId.current, id)) return;
      setRenewErr(String(e));
      renewAfter.current = Date.now() + RENEW_RETRY_MS;
    }).finally(() => { renewing.current = false; });
  }, [now, pairing]);

  const connected = !!pairing?.connected && !!pairing.joined;
  // HT-174: Phone connected closes by itself after a few seconds
  useEffect(() => {
    if (!connected) return;
    const t = setTimeout(() => { if (alive.current) onDone(); }, CONNECTED_CLOSE_MS);
    return () => clearTimeout(t);
  }, [connected]); // eslint-disable-line react-hooks/exhaustive-deps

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

  if (connected && pairing?.joined) {
    return (
      <AskBox id="pair-connected" title={PHONE_CONNECTED} onClose={cancel} actions={
        <button type="button" className="btn primary" onClick={cancel} data-autofocus>Close</button>
      }>
        <p role="status">{phoneConnectedText(pairing.joined.name, host)}</p>
      </AskBox>
    );
  }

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

  // the slot ran out: a new one is on its way, unless none could be had, or a device joined it and wasn't added in time
  // (a slot someone joined isn't renewed); any other problem ended the pairing
  const ranOut = !!pairing && (problem === EXPIRED || pairing.expiresAt <= now);
  const renews = !!pairing && !pairing.joined && !pairing.connected;
  const ended = problem && problem !== EXPIRED ? problem : ranOut && (renewErr || !renews) ? renewErr ?? EXPIRED : null;
  const asking = (
    <span className="gh-line bk-step" role="status"><LoaderCircle className="icon spin" /><span>{ASKING_CODE}</span></span>
  );
  return (
    <AskBox id="pair-add" title={CONNECT_PHONE} wide onClose={cancel} actions={
      <button type="button" className="btn ghost" onClick={cancel} data-autofocus>Cancel</button>
    }>
      {!pairing ? (err ? <div className="error" role="alert">{err}</div> : asking)
        : ended ? (
          <div className="pair-expired">
            <span>{ended}</span>
            <button type="button" className="btn sm" onClick={() => setRound((n) => n + 1)}>Show a new code</button>
          </div>
        ) : ranOut ? asking : (
          <div className="pair-code">
            <QrCode text={pairing.qr} label={`QR code to connect a phone to ${host}`} />
            <p className="pair-line">{CONNECT_PHONE_TEXT}</p>
            <span className="pair-other muted small">{ANOTHER_COMPUTER} <span className="pair-hp mono" aria-label="Pairing code">{pairing.code}</span></span>
            {renewErr && <div className="error small" role="alert">{renewErr}</div>}
          </div>
        )}
    </AskBox>
  );
}
