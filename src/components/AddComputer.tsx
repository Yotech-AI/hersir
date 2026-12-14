// Add a computer, on a device (GA-328; GA-317's sheet C, C5; research 3.11 and 3.13 step 2): the button under Settings →
// Hersir Cloud → Computers (HT-43; the rail's + before). It lists the account's computers on Hersir Cloud that this one
// doesn't use yet (cloud_computers, less this computer and the hosts it is paired with), each with Pair (disabled while
// that computer is offline); Pair asks for the HP- code the host shows and answers host_pair, whose hosts Computers takes.
// Phones join from app.hersir.dev.
import { useEffect, useRef, useState } from "react";
import { Laptop, LoaderCircle } from "lucide-react";
import { cloudComputers, hostPair } from "../api";
import type { CloudComputer } from "../types";
import { putHosts, select, useWorkspace } from "../lib/hosts";
import { ADD_COMPUTER, addComputerText, PHONE_LINE, pairText, pairTitle, unpairedLine } from "../lib/remote";
import { AskBox } from "./PairDialog";

export function AddComputer({ onClose }: { onClose: () => void }) {
  const ws = useWorkspace();
  const [list, setList] = useState<CloudComputer[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [pairing, setPairing] = useState<CloudComputer | null>(null);
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  useEffect(() => {
    let live = true;
    cloudComputers().then((l) => { if (live) setList(l ?? []); }).catch((e) => { if (live) setErr(String(e)); });
    return () => { live = false; };
  }, []);
  const paired = new Set(ws.hosts.map((h) => h.id));
  const unpaired = (list ?? []).filter((c) => !c.this && !paired.has(c.id));
  const now = Date.now();

  const pair = () => {
    if (!pairing || !code.trim()) return;
    setBusy(true);
    setErr(null);
    hostPair(code.trim()).then((hosts) => {
      if (!alive.current) return;
      putHosts(hosts);
      const host = hosts.find((h) => h.id === pairing.id) ?? hosts.find((h) => h.name === pairing.name && h.state !== "this");
      if (host) void select(host.id);
      onClose();
    }).catch((e) => { if (alive.current) setErr(String(e)); })
      .finally(() => { if (alive.current) setBusy(false); });
  };

  if (pairing) {
    return (
      <AskBox id="add-computer-code" title={pairTitle(pairing.name)} onClose={onClose} actions={
        <>
          <button type="button" className="btn ghost" onClick={() => { setPairing(null); setCode(""); setErr(null); }}>Back</button>
          <button type="button" className="btn primary" disabled={busy || !code.trim()} onClick={pair}>
            {busy && <LoaderCircle className="icon spin" />}Pair</button>
        </>
      }>
        <p>{pairText(pairing.name)}</p>
        <input className="input mono pair-input" aria-label="Pairing code" placeholder="HP-" value={code} spellCheck={false} autoComplete="off" data-autofocus
          aria-invalid={err ? true : undefined} onChange={(e) => { setCode(e.target.value); if (err) setErr(null); }}
          onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); pair(); } }} />
        {err && <div className="error" role="alert">{err}</div>}
      </AskBox>
    );
  }

  return (
    <AskBox id="add-computer" title={ADD_COMPUTER} onClose={onClose} actions={
      <button type="button" className="btn ghost" onClick={onClose}>Close</button>
    }>
      <p>{addComputerText()}</p>
      {err ? <div className="error" role="alert">{err}</div>
        : !list ? <span className="gh-line bk-step" role="status"><LoaderCircle className="icon spin" /><span>Looking for your computers…</span></span>
        : unpaired.length === 0 ? <span className="faint">Every computer on your account is paired already.</span>
        : (
          <ul className="backup-list remote-list" aria-label="Your computers on Hersir Cloud">
            {unpaired.map((c) => (
              <li key={c.id}><div className="bk-row">
                <span className="bk-when"><Laptop className="icon" />{c.name}<span className="muted">{unpairedLine(c.online, c.lastSeenAt, now)}</span></span>
                <span className="bk-do">
                  <button type="button" className="btn sm" disabled={!c.online} title={c.online ? undefined : `${c.name} is offline`}
                    onClick={() => { setPairing(c); setCode(""); setErr(null); }}>Pair</button>
                </span>
              </div></li>
            ))}
          </ul>
        )}
      <p className="muted small">{PHONE_LINE}</p>
    </AskBox>
  );
}
