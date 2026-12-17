// HT-127: Hersir keeps its secrets in one keychain item and reads it once per start. Once the keychain said no (Deny,
// Cancel), Hersir asks it no more until you press Try again: this line shows where Hersir Cloud's and Bitbucket's statuses
// show, with Try again, which asks the keychain once more. Until then it shows `children` (the status as it was), or nothing.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { CircleX } from "lucide-react";
import { keychainStatus, keychainTryAgain } from "../api";
import type { KeychainStatus } from "../types";

/** `seen`: the section's own status; when it changes, whether the keychain said no is read again. `onAgain`: after Try
 *  again, for the section to read its status again. */
export function KeychainSaidNo({ seen, onAgain, children }: { seen?: unknown; onAgain?: () => void; children?: ReactNode }) {
  const [status, setStatus] = useState<KeychainStatus | null>(null);
  const [asking, setAsking] = useState(false);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  useEffect(() => {
    let live = true;
    keychainStatus().then((s) => { if (live) setStatus(s ?? null); }).catch(() => { if (live) setStatus(null); });
    return () => { live = false; };
  }, [seen]);
  if (!status?.saidNo) return <>{children}</>;
  const again = async () => {
    setAsking(true);
    try {
      const s = await keychainTryAgain();
      if (!alive.current) return;
      setStatus(s ?? null);
      onAgain?.();
    } catch {
      // the line stays as it was
    } finally {
      if (alive.current) setAsking(false);
    }
  };
  return (
    <div className="gh-line failed keychain-said-no" role="alert">
      <CircleX className="icon" /><span>{status.message}</span>
      <button type="button" className="btn sm" onClick={again} disabled={asking}>{asking ? "Asking…" : "Try again"}</button>
    </div>
  );
}
