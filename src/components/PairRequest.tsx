// HT-148 (design/pwa-2/README.md, *Sign-in and pairing, as one flow*): a signed-in phone picked this computer and asks to be
// added, without a code. The window asks by itself, over whatever page shows (App.tsx), while Use from other devices is
// on: "Add iPhone to PC?" with the two numbers the phone shows too, Add and Not this phone (remote_pair_request_answer).
// The numbers come from both sides' public keys, so a look-alike request shows other ones. The status's `request` comes
// with `remote-changed`, and goes when it is answered or its 2 minutes end. Escape or a click outside is Not this phone,
// as on a device that joined a pairing (B7).
import { useEffect, useState } from "react";
import { onRemoteChanged, remotePairRequestAnswer } from "../api";
import type { PairRequest } from "../types";
import { CHECK_NUMBERS, joinAsk, joinText, NOT_THIS_PHONE } from "../lib/remote";
import { AskBox } from "./AskBox";

/** The question about one phone's request. `onDone`: it was answered. */
export function PairRequestAsk({ request, host, onDone }: { request: PairRequest; host: string; onDone: () => void }) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const answer = (add: boolean) => {
    if (busy) return;
    setBusy(true);
    setErr(null);
    remotePairRequestAnswer(request.id, add)
      .then(() => onDone())
      .catch((e) => { setErr(String(e)); setBusy(false); });
  };
  return (
    <AskBox id="pair-request" title={joinAsk(request.name, host)} onClose={() => answer(false)} actions={
      <>
        <button type="button" className="btn ghost" disabled={busy} onClick={() => answer(false)}>{NOT_THIS_PHONE}</button>
        <button type="button" className="btn primary" disabled={busy} onClick={() => answer(true)} data-autofocus>Add</button>
      </>
    }>
      <div className="pair-numbers" role="group" aria-label="The two numbers">
        {request.numbers.map((n, i) => <span key={i} className="pair-number">{n}</span>)}
      </div>
      <p>{CHECK_NUMBERS}</p>
      <p className="small muted">{joinText(host)}</p>
      {err && <div className="error" role="alert">{err}</div>}
    </AskBox>
  );
}

/** Listens for a phone's request (`remote-changed`) and asks about it, the first that came first. `host`: this computer's
 *  name. */
export function PairRequests({ host }: { host: string }) {
  const [request, setRequest] = useState<PairRequest | null>(null);
  const [answered, setAnswered] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    let un: (() => void) | undefined;
    onRemoteChanged((s) => { if (live) setRequest(s?.request ?? null); }).then((f) => (live ? (un = f) : f())).catch(() => {});
    return () => { live = false; un?.(); };
  }, []);
  if (!request || request.id === answered) return null;
  return <PairRequestAsk key={request.id} request={request} host={host} onDone={() => setAnswered(request.id)} />;
}
