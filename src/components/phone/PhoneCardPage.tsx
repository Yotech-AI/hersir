// HT-151, HT-153: a card's page on a phone (#/task/<id>), read-only (design/pwa-2/README.md, *The screens* → "The board is
// read-only first"; Figma Giz-AI B2). A row on the board, a card's block in the chat (C4) and a card in Review under Waiting
// for you open it. The address may name the card by its identifier (HT-131, as the chat's blocks link it) or by its
// internal id (as a link in a message opens it).
// - The top bar: Back, and the card's id in mono as its title; no Places bar (a page one level down).
// - The card's title, then Column, Agent and Priority, each a label with its value; the working line with the live dot
//   while an agent works on it ("Frontend is working · 12 min"), or On hold with the needs dot while it waits for you.
// - Description, Runs (rows like "Frontend · started 12 min ago", each with its dot) and Comments ("QA · 1 h ago" over the
//   text).
// - At its foot one text box, "Ask the Chief about HT-131": what is typed goes to the chat you write in, the card named
//   first ("About HT-131: …"), and the chat opens.
// Nothing here writes on the card: no Move to, no comment field, no Run or Stop; changes, screenshots and Open in editor stay
// on the desktop. What it shows comes from lib/boardSource (getCard).
// HT-138: `board`, a card of a Hersir Cloud workspace's shared project on app.hersir.dev (#/ws/<id>/card/<KEY-n>): Back goes
// to that board, and there is no text box, as the Chief belongs to a computer.
import { useLayoutEffect, useRef, useState } from "react";
import { ArrowUp, LoaderCircle } from "lucide-react";
import { mainChat, sendChat } from "../../api";
import { go, type Route } from "../../router";
import { getCard, type CardPage } from "../../lib/boardSource";
import { aboutCard, AGENT_LABEL, agentName, askAbout, COLUMN_LABEL, commentHead, COMMENTS_HEAD, DESCRIPTION_HEAD, NO_COMMENTS, NO_DESCRIPTION, NO_RUNS,
  ON_HOLD, PRIORITY_LABEL, priorityName, runLine, RUNS_HEAD, workingLine } from "../../lib/phoneBoard";
import { useData } from "../../lib/useData";
import { useClock } from "../../lib/windowFocus";
import { StatusDot } from "../../web/StatusDot";
import { MarkdownView } from "../MarkdownView";
import { BackButton, PhoneTopBar } from "./PhoneChat";

/** A card's identifier as written (GA-12), not its internal id. */
const IDENTIFIER = /^[A-Za-z][A-Za-z0-9]*-\d+$/;

/** The text box's most lines before it scrolls. */
const MAX_LINES = 6;

/** The text box at the foot: what is typed goes to the chat, the card named first, and the chat opens. Send is off while
 *  the box is empty and while it sends; a send that failed says why and keeps the text. */
function AskAbout({ identifier }: { identifier: string }) {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  // the box grows with its text, up to MAX_LINES
  useLayoutEffect(() => {
    const el = field.current;
    if (!el || typeof getComputedStyle !== "function") return;
    el.style.height = "auto";
    const line = parseFloat(getComputedStyle(el).lineHeight) || 24;
    el.style.height = `${Math.min(el.scrollHeight, line * MAX_LINES)}px`;
  }, [text]);
  const ready = text.trim() !== "";
  const send = async () => {
    if (!ready || busy) return;
    setBusy(true);
    setErr(null);
    try {
      const chat = await mainChat();
      await sendChat(chat.id, aboutCard(identifier, text));
      setText("");
      go({ page: "chat" });
    } catch (e) {
      setErr(String(e).replace(/^Error:\s*/, ""));
    } finally {
      setBusy(false);
    }
  };
  const hint = askAbout(identifier);
  return (
    <form className="pcp-ask" onSubmit={(e) => { e.preventDefault(); void send(); }}>
      {err && <p className="wf-error" role="alert">{err}</p>}
      <div className="composer-box phone-box pcp-box" onMouseDown={(e) => { if (e.target === e.currentTarget) { e.preventDefault(); field.current?.focus(); } }}>
        <textarea ref={field} className="pcp-field" rows={1} value={text} placeholder={hint} aria-label={hint} disabled={busy}
          onChange={(e) => setText(e.target.value)} />
        <div className="phone-composer-foot pcp-foot">
          <button type="submit" className={`btn phone-send${ready ? " ready" : ""}`} disabled={busy || !ready} aria-busy={busy || undefined}
            aria-label={busy ? "Sending…" : "Send"} title="Send to the chat">
            <span className="phone-disc">{busy ? <LoaderCircle className="icon spin" /> : <ArrowUp className="icon" />}</span>
          </button>
        </div>
      </div>
    </form>
  );
}

/** A label with its value. `cls`: the value's own class. */
function Prop({ label, value, cls }: { label: string; value: string; cls?: string }) {
  return <div className="pcp-prop"><dt>{label}</dt><dd className={cls}>{value}</dd></div>;
}

/** The card, read: its title, its properties, its working line, Description, Runs and Comments. */
function Card({ c, now }: { c: CardPage; now: number }) {
  return (
    <>
      <h2 className="pcp-title">{c.title}</h2>
      <dl className="pcp-props">
        <Prop label={COLUMN_LABEL} value={c.column} cls="pcp-column" />
        <Prop label={AGENT_LABEL} value={agentName(c.agent)} />
        <Prop label={PRIORITY_LABEL} value={priorityName(c.priority)} />
      </dl>
      {c.working ? <p className="pcp-state"><StatusDot status="live" /><span>{workingLine(c.working, now)}</span></p>
        : c.onHold ? <p className="pcp-state"><StatusDot status="needs" /><span>{ON_HOLD}</span></p> : null}
      <section className="pcp-section" aria-labelledby="pcp-description">
        <h3 id="pcp-description" className="pcp-head">{DESCRIPTION_HEAD}</h3>
        {c.descriptionMd.trim() ? <div className="pcp-text pcp-description"><MarkdownView md={c.descriptionMd} /></div> : <p className="pcp-none">{NO_DESCRIPTION}</p>}
      </section>
      <section className="pcp-section" aria-labelledby="pcp-runs">
        <h3 id="pcp-runs" className="pcp-head">{RUNS_HEAD}</h3>
        {c.runs.length === 0 ? <p className="pcp-none">{NO_RUNS}</p> : (
          <ul className="pcp-runs">
            {c.runs.map((r) => <li key={r.id} className="pcp-run"><StatusDot status={r.result} /><span>{runLine(r, now)}</span></li>)}
          </ul>
        )}
      </section>
      <section className="pcp-section" aria-labelledby="pcp-comments">
        <h3 id="pcp-comments" className="pcp-head">{COMMENTS_HEAD}</h3>
        {c.comments.length === 0 ? <p className="pcp-none">{NO_COMMENTS}</p> : (
          <ul className="pcp-comments">
            {c.comments.map((m) => (
              <li key={m.id} className="pcp-comment">
                <p className="pcp-comment-head">{commentHead(m.author, m.at, now)}</p>
                <div className="pcp-text"><MarkdownView md={m.bodyMd} /></div>
              </li>
            ))}
          </ul>
        )}
      </section>
    </>
  );
}

/** `id`: the card's identifier or its internal id. `board` (HT-138): a shared card's project's board on app.hersir.dev. */
export function PhoneCardPage({ id, board }: { id: string; board?: (projectId: string | null) => string }) {
  const card = useData(() => getCard(id), [id]);
  const c = card.data;
  // how long ago, again each minute while the phone shows it
  const now = useClock(60_000);
  // Back without a step of the web app's behind it (a link from a notification): the card's project's board
  const back: Route | string = board ? board(c?.projectId ?? null) : c?.projectId ? { page: "board", project: c.projectId } : { page: "board" };
  const title = c?.identifier ?? (IDENTIFIER.test(id) ? id.toUpperCase() : "");
  return (
    <>
      <PhoneTopBar left={<BackButton to={back} />} title={title && <span className="id pcp-id">{title}</span>} />
      <div className="phone-island">
        <div className="phone-card-page">
          <div className="pcp-scroll">
            {card.error ? <p className="pcp-note" role="alert">{card.error}</p> : c && <Card c={c} now={now} />}
          </div>
          {c && !board && <AskAbout key={c.identifier} identifier={c.identifier} />}
        </div>
      </div>
    </>
  );
}
