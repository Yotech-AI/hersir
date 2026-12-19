// HT-82: one block for every ask of the Chief's or a Coordinator's (a question or an approval), wherever it shows: a Chief's
// ask in the main chat (in the place of HT-7's line above its message, with the message's text inside), a Coordinator's asks
// under its answer in the main chat (HT-81: its ask_you calls, read with chatItem), the asks under Waiting for you, and the
// asks in a Coordinator's own conversation (through MessageGroup).
// - It stands out from the text around it: a 3px accent line on its left, the accent's soft background, and an icon (a
//   question mark, or a shield with a check for an approval).
// - Its head: the title, "Question" or "Approval" and who asks ("The Chief asks", "HT Coordinator asks"), the cards as chips
//   that open them (with their open pull requests, HT-70), and × (Dismiss) at the right. Under Waiting for you also Hide for
//   later (HT-62).
// - Its text keeps the room an answer's text has in the chat between paragraphs, lists and bold labels.
// - Its ready answers as numbered rows, the full width of the block: the number in a small square, the answer's words, and
//   "Recommended" on the asker's pick. A click sends that answer; with the focus on a row, the keys 1 to 3 send the answer
//   with that number. While it sends, that row says "Sending…" and the other rows wait. A last row, "Type your own answer":
//   your next message answers it (#/chat?item=<id>), with the cursor in the text box.
// - Once it no longer waits it folds to one line ("You answered: …", "You dismissed it", "Closed by HT Coordinator: …"); a
//   click on the line opens it again, to read. It reads its state again when the chat changes (chatItem), so an ask
//   answered elsewhere, or closed by its asker, folds by itself.
// - HT-151: on a phone (usePhoneLayout) the phone's own block instead (phone/PhoneBlocks.tsx, design/pwa-2 C5): its answers as
//   buttons without numbers, and once answered the answer given. What each sends is the same (useAsk.ts).
import { memo, useState, type KeyboardEvent } from "react";
import { ChevronDown, ChevronRight, CircleHelp, EyeOff, LoaderCircle, PenLine, ShieldCheck, X } from "lucide-react";
import { askLabel } from "../../lib/chatLabels";
import { foldLine, isPick, TYPE_OWN } from "../../lib/asks";
import type { WaitingLink } from "../../types";
import { MarkdownView } from "../MarkdownView";
import { PhoneAsk } from "../phone/PhoneBlocks";
import { usePhoneLayout } from "../phone/usePhone";
import { useAsk, type AskSeed } from "./useAsk";
import { AskLinks, WaitingLinks } from "./WaitingLinks";

export { AskContext, type AskPlaces, type AskSeed } from "./useAsk";

type AskProps = {
  /** The ask's id (its message's). */
  id: string;
  /** "The Chief asks", "HT Coordinator asks". */
  who: string;
  seed: AskSeed;
  /** Its text (Markdown); without it, the ask's own (chatItem). */
  text?: string;
  /** Under Waiting for you: its cards with their pull requests as waiting() gave them; without, read from its cards. */
  links?: readonly WaitingLink[];
  /** Under Waiting for you: its place (blockAttr) and whether the pill is at it. */
  at?: number;
  current?: boolean;
  onHide?: () => void;
};

export const AskBlock = memo(function AskBlock(props: AskProps) {
  // HT-151: the phone's look is the phone's block; the desktop's stays as it is
  return usePhoneLayout() ? <PhoneAsk {...props} /> : <DesktopAsk {...props} />;
});

function DesktopAsk({ id, who, seed, text, links, at, current, onHide }: AskProps) {
  const { a, state, waits, err, pending, answers, body, send, own, dismiss, placed, attr } = useAsk({ id, seed, text, at, current });
  const [open, setOpen] = useState(false);
  // with the focus on a row, 1 to 3 send the answer with that number
  const keys = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.altKey || e.ctrlKey || e.metaKey || !/^[1-9]$/.test(e.key)) return;
    const n = Number(e.key) - 1;
    if (n >= answers.length) return;
    e.preventDefault();
    send(n);
  };

  const Icon = a.kind === "approval" ? ShieldCheck : CircleHelp;
  const label = askLabel(a);
  const title = a.title?.trim();
  const cards = links ? <WaitingLinks links={links} /> : <AskLinks ask={{ taskIds: a.taskIds ?? [], tasks: a.tasks ?? [] }} />;

  if (!waits && !open) {
    return (
      <section className="ask-block folded" aria-label={title || label} {...attr}>
        <button type="button" className="ask-fold" aria-expanded={false} title="Show what was asked" onClick={() => setOpen(true)}>
          <Icon className="icon sm" aria-hidden /><span className="ask-fold-line">{foldLine(state)}</span><ChevronRight className="icon sm" aria-hidden />
        </button>
      </section>
    );
  }

  return (
    <section className={`ask-block${placed?.current ? " current" : ""}${waits ? "" : " read"}`} aria-label={title || label} aria-current={placed?.current || undefined} {...attr}>
      {!waits && (
        <button type="button" className="ask-fold" aria-expanded title="Fold it again" onClick={() => setOpen(false)}>
          <Icon className="icon sm" aria-hidden /><span className="ask-fold-line">{foldLine(state)}</span><ChevronDown className="icon sm" aria-hidden />
        </button>
      )}
      <div className="ask-head">
        <span className="ask-icon" aria-hidden><Icon className="icon" /></span>
        <div className="ask-what">
          <b className="ask-title">{title || who}</b>
          <span className="ask-who">{title ? `${label} · ${who}` : label}</span>
          {cards}
        </div>
        {waits && onHide && (
          <button type="button" className="btn ghost sm" title="Hide for later" aria-label="Hide for later" onClick={onHide}>
            <EyeOff className="icon sm" />Hide for later</button>
        )}
        {waits && (
          <button type="button" className="btn ghost sm icon-only" aria-label={`Dismiss ${title || who}`} title="Dismiss: it no longer waits for you"
            disabled={pending.busy !== null} aria-busy={pending.busy === "dismiss" || undefined} onClick={dismiss}>
            {pending.busy === "dismiss" ? <LoaderCircle className="icon sm spin" /> : <X className="icon sm" />}</button>
        )}
      </div>
      {body.trim() && <div className="ask-text"><MarkdownView md={body} /></div>}
      {(answers.length > 0 || waits) && (
        <div className="ask-rows" role="group" aria-label="Answers" onKeyDown={keys}>
          {answers.map((ans, n) => {
            const busy = pending.busy === `row:${n}`;
            return (
              <button key={n} type="button" className={`ask-row${busy ? " sending" : ""}`} disabled={!waits || (pending.busy !== null && !busy)}
                aria-busy={busy || undefined} aria-keyshortcuts={n < 9 ? String(n + 1) : undefined} title={waits ? "Sends this answer" : undefined}
                onClick={() => send(n)}>
                <span className="ask-n" aria-hidden>{n + 1}</span>
                <span className="ask-words">{busy ? "Sending…" : ans}</span>
                {isPick(a.recommended, n) && <span className="badge outline ask-pick">Recommended</span>}
              </button>
            );
          })}
          {waits && (
            <button type="button" className="ask-row ask-own" disabled={pending.busy !== null} title="Your next message answers this" onClick={own}>
              <span className="ask-n" aria-hidden><PenLine className="icon sm" /></span>
              <span className="ask-words">{TYPE_OWN}</span>
            </button>
          )}
        </div>
      )}
      {err && <p className="wf-error" role="alert">{err}</p>}
    </section>
  );
}
