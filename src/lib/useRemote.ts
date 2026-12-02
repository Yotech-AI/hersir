import { useEffect, useState } from "react";
import { onRemoteChanged, remoteStatus } from "../api";
import type { RemoteStatus } from "../types";

/** Use from other devices on this computer (GA-328): read once, then as `remote-changed` says it. Null until read, and on a
 *  Hersir without Remote (the command is missing); `error` says why it couldn't be read. */
export function useRemote(enabled = true): { status: RemoteStatus | null; error: string | null; take: (s: RemoteStatus | null | undefined) => void } {
  const [status, setStatus] = useState<RemoteStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let live = true;
    let heard = false;
    let un: (() => void) | undefined;
    try {
      onRemoteChanged((s) => { if (live && s) { heard = true; setStatus(s); setError(null); } }).then((f) => (live ? (un = f) : f())).catch(() => {});
      remoteStatus().then((s) => { if (live && s && !heard) { setStatus(s); setError(null); } }).catch((e) => { if (live) setError(String(e)); });
    } catch (e) { setError(String(e)); }
    return () => { live = false; un?.(); };
  }, [enabled]);
  const take = (s: RemoteStatus | null | undefined) => { if (s) setStatus(s); };
  return { status, error, take };
}
