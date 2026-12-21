// HT-171 (HT-134's TC02 and TC05): a change of a shared card that can't go, told where it happened, on the card's page.
//
// - The card was deleted while you wrote (TC02, `409 deleted`): Hersir Cloud's sentence ("GFW-12 was deleted by Ana
//   Ruiz") with the bin, "What you wrote is kept below, to copy. An owner or admin can restore the card.", Copy my text,
//   and your text under it. Hersir Cloud has no call yet to restore a card (HT-134's open point 2), so the design's Restore
//   GFW-12 isn't offered; the change stays in Waiting to be sent, with Drop, until you drop it.
// - A comment that looks like it holds a secret (TC05, the secret check's): under the comment, "This comment looks like it
//   holds a secret, so Hersir didn't share it", "Edit it, or keep it on this computer: then only you see it.", and Keep it
//   here, which drops its change from Waiting to be sent: the comment stays here, unshared. Hersir has no way to edit a
//   comment, so the design's Edit isn't offered.
import { useState } from "react";
import { Copy, ShieldAlert, Trash2 } from "lucide-react";
import { outboxDrop } from "../../api";
import { COPY_MY_TEXT, DELETED_LINE, KEEP_IT_HERE, SECRET_LINE, SECRET_TITLE } from "../../lib/teams";
import type { OutboxEntry } from "../../types";
import { Notice } from "./Notice";

const why = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));
/** "GFW-12 was deleted by Ana Ruiz." as a notice's title: without its full stop. */
const titleOf = (s: string) => s.trim().replace(/\.$/, "");

/** TC02: the card was deleted on Hersir Cloud while your change of it waited. */
export function CardGone({ item }: { item: OutboxEntry }) {
  const [copied, setCopied] = useState(false);
  const text = item.text ?? "";
  const copy = () => { navigator.clipboard?.writeText(text).then(() => setCopied(true)).catch(() => {}); };
  return (
    <section className="card-gone" aria-label={titleOf(item.refused ?? "")}>
      <Notice icon={Trash2} fail role="alert" title={titleOf(item.refused ?? "")} text={DELETED_LINE}
        actions={text ? <button type="button" className="btn sm" onClick={copy}><Copy className="icon" />{copied ? "Copied" : COPY_MY_TEXT}</button> : undefined} />
      {text && <pre className="kept-text">{text}</pre>}
    </section>
  );
}

/** TC05: under a comment the secret check held back. */
export function SecretComment({ item }: { item: OutboxEntry }) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const keep = () => {
    setBusy(true);
    setErr(null);
    outboxDrop(item.id).catch((e) => setErr(why(e))).finally(() => setBusy(false));
  };
  return (
    <>
      <Notice icon={ShieldAlert} fail role="alert" title={SECRET_TITLE} text={SECRET_LINE}
        actions={<button type="button" className="btn sm ghost" disabled={busy} onClick={keep}>{KEEP_IT_HERE}</button>} />
      {err && <p className="error" role="alert" style={{ color: "var(--danger)", fontSize: "var(--fs-sm)" }}>{err}</p>}
    </>
  );
}
