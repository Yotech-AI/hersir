// HT-82: one block for every ask of the Chief's or a Coordinator's (a question or an approval), wherever it shows: a Chief's
// ask in the main chat (in the place of HT-7's line above its message, with the message's text inside), a Coordinator's asks
// under its answer in the main chat (HT-81: its ask_you calls, read with chatItem), the asks under Waiting for you, and the
// asks in a Coordinator's own conversation (through MessageGroup).
// - It stands out from the text around it as a card, as T3 Code draws its questions, with an icon (a question mark, or a
//   shield with a check for an approval).
// - Its head: the title, "Question" or "Approval" and who asks ("The Chief asks", "HT Coordinator asks"), the cards as chips
//   that open them (with their open pull requests, HT-70), and × (Dismiss) at the right. Under Waiting for you also Hide for
//   later (HT-62).
// - Its text keeps the room an answer's text has in the chat between paragraphs, lists and bold labels.
// - Its ready answers as rows, the full width of the block: a radio, the answer's words, "Recommended" on the asker's pick
//   and the answer's key (its number) on the right. The radio fills for the answer being sent, and for the one you gave
//   when the block is opened again to read. A click sends that answer; with the focus on a row, the keys 1 to 3 send the answer
//   with that number. While it sends, that row says "Sending…" and the other rows wait. A last row, "Type your own answer":
//   your next message answers it (#/chat?item=<id>), with the cursor in the text box.
// - Once it no longer waits it folds to one line ("You answered: …", "You dismissed it", "Closed by HT Coordinator: …"); a
//   click on the line opens it again, to read. It reads its state again when the chat changes (chatItem), so an ask
//   answered elsewhere, or closed by its asker, folds by itself.
// - The sheet (`sheet`, Claude's): the main chat's waiting ask, above the text box. It has no row to type in: as in T3 Code,
//   your own answer goes in the chat's text box (ChatThread). Ctrl+1 to Ctrl+9 (Cmd on macOS) send an answer from anywhere
//   but a terminal, also while you type: T3 Code's ⌥1, but Alt+1 to Alt+4 are the side panel's (ChatSide.tsx). Its rows show
//   those keys. 1 to 9 alone send one while you aren't typing, and a chevron folds it to its head. In the chat, that ask is
//   one line instead (AskContext's `docked`), so it shows once.
// - Chief questions (tickets/chief-questions.md): a line under an answer (its description). Several picks: tick boxes, and Send
//   sends the labels ticked, joined by commas. Several questions: one at a time, "Question 1 of 3" over its rows; a pick goes
//   on to the next (several picks: Next), Back goes back, and Send answers on the last one sends a line per question
//   (answerText). The keys pick as a click does. Previews: beside the rows (under them where it's narrow), the preview of the
//   answer pointed at or focused, named; before that the recommended one's, else the first one's.
import { createContext, memo, useContext, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Check, ChevronDown, ChevronRight, ChevronUp, CircleHelp, EyeOff, LoaderCircle, PenLine, ShieldCheck, X } from "lucide-react";
import { chatItem, dismissItem, mainChat, sendChat } from "../../api";
import { go } from "../../router";
import { askLabel } from "../../lib/chatLabels";
import { answerText, askState, FOCUS_BOX_EVENT, foldLine, isPick, pickedIn, questionsOf, TYPE_OWN } from "../../lib/asks";
import { blockAttr } from "../../lib/waiting";
import { isMac } from "../../lib/keys";
import { useData } from "../../lib/useData";
import { usePending } from "../../lib/usePending";
import type { ChatAsk, ChatItem, WaitingLink } from "../../types";
import { MarkdownView } from "../MarkdownView";
import { AskLinks, WaitingLinks } from "./WaitingLinks";

/** What the chat around a block gives it: `onAnswer` sends a ready answer as the answer to the ask (the main chat's, which
 *  follows the answer); without it the block sends it in the chat with the Chief itself. `place`: the place of an ask under
 *  the chat's last answer among the blocks the pill above the text box steps through, and whether the pill is at it. */
export type AskPlaces = {
  onAnswer?: (itemId: string, text: string) => Promise<void>;
  place?: (itemId: string) => { at: number; current: boolean } | undefined;
  /** The ask the sheet above the text box holds: in the chat it is one line. */
  docked?: (itemId: string) => boolean;
};

/** Whether a key went to something you type in (the text box), where a number is only typed. */
const typing = (t: EventTarget | null): boolean => {
  const el = t as Element | null;
  return !!el && (el.nodeName === "INPUT" || el.nodeName === "TEXTAREA" || !!el.closest?.('[contenteditable="true"]'));
};
export const AskContext = createContext<AskPlaces>({});

/** A ready answer, sent in the chat with the Chief as the answer to the ask `id` (a Coordinator's goes on to its own thread). */
const sendAnswer = (id: string, text: string) => mainChat().then((c) => sendChat(c.id, text, null, [], id)).then(() => undefined);

/** What a block knows of its ask before chatItem answers: what the message, the call or the entry of Waiting for you said. */
export type AskSeed = Partial<Pick<ChatAsk, "title" | "taskIds" | "tasks" | "answers" | "recommended" | "waiting" | "answeredAt" | "dismissedAt" | "closed" | "questions">>
  & { kind: ChatAsk["kind"] };

type Read = Partial<ChatItem>;

export const AskBlock = memo(function AskBlock({ id, who, seed, text, links, at, current, onHide, sheet = false, more = 0 }: {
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
  /** The sheet above the text box (Claude's), and how many other asks wait after it. */
  sheet?: boolean;
  more?: number;
}) {
  const ctx = useContext(AskContext);
  const placed = at === undefined ? ctx.place?.(id) : { at, current: !!current };
  // its state as it is now; until it is read (or from a Hersir older than HT-81), what the block was given
  const { data } = useData<Read | null>(() => chatItem(id).catch(() => null), [id]);
  const a: Read & AskSeed = { ...seed, ...(data ?? {}) };
  const state = data ? { waiting: !!data.waiting, answeredAt: data.answeredAt, dismissedAt: data.dismissedAt, closed: data.closed, answer: data.answer }
    : { waiting: seed.waiting !== false, answeredAt: seed.answeredAt, dismissedAt: seed.dismissedAt, closed: seed.closed };
  const waits = askState(state) === "waits";
  const [open, setOpen] = useState(false);
  // the sheet folded to its head
  const [shut, setShut] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  // a row spins from its click until the ask no longer waits (or the send failed, or 30 s after it returned)
  const pending = usePending<string>((_, v) => v !== undefined && !waits, id);
  const fail = (e: unknown) => setErr(String(e).replace(/^Error:\s*/, ""));
  // Chief questions: the question shown (`qi`) and, per question, the answers picked
  const [step, setStep] = useState(0);
  const [picks, setPicks] = useState<number[][]>([]);
  // the answer pointed at or focused, whose preview shows
  const [look, setLook] = useState<number | null>(null);
  const qs = questionsOf({ answers: a.answers ?? [], recommended: a.recommended, questions: a.questions });
  const qi = Math.min(step, qs.length - 1);
  const q = qs[qi]!;
  const several = qs.length > 1;
  const multi = !!q.multiple;
  const mine = picks[qi] ?? [];
  const answers = q.answers.map((x) => x.label);
  const shown = q.answers.some((x) => x.preview)
    ? q.answers[look ?? (q.recommended && q.answers[q.recommended - 1]?.preview ? q.recommended - 1 : q.answers.findIndex((x) => x.preview))]
    : undefined;
  const goTo = (i: number) => { setStep(i); setLook(null); };
  const given = data?.answer ?? null;
  const body = text ?? a.bodyMd ?? "";

  const answerWith = (key: string, answer: string) => {
    setErr(null);
    pending.act(key, () => (ctx.onAnswer ?? sendAnswer)(id, answer).then(() => true), fail);
  };
  const send = (n: number) => {
    const answer = answers[n];
    if (answer === undefined || !waits || pending.busy) return;
    answerWith(`row:${n}`, answer);
  };
  // a click or a key on answer n: a plain ask sends it; else it is picked (several picks: ticked, or no longer), and with several
  // questions one pick goes on to the next question
  const choose = (n: number) => {
    if (!several && !multi) return send(n);
    if (n >= answers.length || !waits || pending.busy) return;
    const now = multi ? (mine.includes(n) ? mine.filter((x) => x !== n) : [...mine, n]) : [n];
    setPicks(qs.map((_, i) => (i === qi ? now : picks[i] ?? [])));
    if (several && !multi && qi < qs.length - 1) goTo(qi + 1);
  };
  const ready = qs.every((_, i) => (picks[i] ?? []).length > 0);
  const last = qi === qs.length - 1;
  const own = () => {
    go({ page: "chat", item: id });
    window.dispatchEvent(new CustomEvent(FOCUS_BOX_EVENT, { detail: id }));
  };
  const dismiss = () => { setErr(null); pending.act("dismiss", () => dismissItem(id).then(() => true), fail); };
  // with the focus on a row, 1 to 3 send the answer with that number
  const keys = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.altKey || e.ctrlKey || e.metaKey || !/^[1-9]$/.test(e.key) || typing(e.target)) return;
    const n = Number(e.key) - 1;
    if (n >= answers.length) return;
    e.preventDefault();
    choose(n);
  };
  // the sheet: Ctrl+1 to Ctrl+9 (Cmd on macOS) anywhere but a terminal, read by where the key is (Digit1…); 1 to 9 alone
  // anywhere but where you type (a row's own key handler has already taken one pressed on it)
  const sendNow = useRef(choose);
  sendNow.current = choose;
  const keysOn = sheet && waits && !shut;
  useEffect(() => {
    if (!keysOn) return;
    const on = (e: globalThis.KeyboardEvent) => {
      if (e.defaultPrevented || e.altKey || e.shiftKey || (e.target as Element | null)?.closest?.(".xterm")) return;
      const mod = isMac() ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      const digit = mod ? /^(?:Digit|Numpad)([1-9])$/.exec(e.code)?.[1]
        : !e.ctrlKey && !e.metaKey && !typing(e.target) && /^[1-9]$/.test(e.key) ? e.key : undefined;
      if (!digit) return;
      e.preventDefault();
      sendNow.current(Number(digit) - 1);
    };
    document.addEventListener("keydown", on);
    return () => document.removeEventListener("keydown", on);
  }, [keysOn]);

  const Icon = a.kind === "approval" ? ShieldCheck : CircleHelp;
  // a row's key: the sheet's works while you type (Ctrl+1, ⌘1 on macOS), a block's in the chat with the focus on a row (1)
  const keyOf = (n: number) => (sheet ? `${isMac() ? "⌘" : "Ctrl+"}${n + 1}` : String(n + 1));
  const shortcut = (n: number) => (sheet ? `${isMac() ? "Meta" : "Control"}+${n + 1} ${n + 1}` : String(n + 1));
  const label = askLabel(a);
  const attr = placed ? { [blockAttr]: placed.at } : {};
  const title = a.title?.trim();
  const cards = links ? <WaitingLinks links={links} /> : <AskLinks ask={{ taskIds: a.taskIds ?? [], tasks: a.tasks ?? [] }} />;

  if (!sheet && waits && ctx.docked?.(id)) {
    return (
      <section className="ask-block docked" aria-label={title || label} {...attr}>
        <Icon className="icon sm" aria-hidden /><span className="ask-fold-line">{`${title || who} · Waiting for your answer below`}</span>
      </section>
    );
  }

  if (!waits && !open) {
    return (
      <section className="ask-block folded" aria-label={title || label} {...attr}>
        <button type="button" className="ask-fold" aria-expanded={false} title="Show what was asked" onClick={() => setOpen(true)}>
          <Icon className="icon sm" aria-hidden /><span className="ask-fold-line">{foldLine(state)}</span><ChevronRight className="icon sm" aria-hidden />
        </button>
      </section>
    );
  }

  const rows = (
    <div className={`ask-rows${multi ? " several-picks" : ""}`} role="group" aria-label="Answers" onKeyDown={keys}>
      {q.answers.map((ans, n) => {
        const busy = pending.busy === `row:${n}`;
        const ticked = (several || multi) && waits && mine.includes(n);
        const picked = !busy && (ticked || (!waits && !several && pickedIn(given, q, n)));
        return (
          <button key={n} type="button" className={`ask-row${busy ? " sending" : picked ? " picked" : ""}`} disabled={!waits || (pending.busy !== null && !busy)}
            aria-busy={busy || undefined} aria-pressed={several || multi ? ticked : undefined} aria-keyshortcuts={n < 9 ? shortcut(n) : undefined}
            title={!waits ? undefined : multi ? "Picks this answer, or takes the pick back" : several ? "Picks this answer" : "Sends this answer"}
            onClick={() => choose(n)} onMouseOver={() => setLook(n)} onFocus={() => setLook(n)}>
            <span className={`ask-radio${multi ? " ask-box" : ""}`} aria-hidden>{multi && picked && <Check className="icon" />}</span>
            <span className="ask-n" aria-hidden>{n < 9 ? keyOf(n) : n + 1}</span>
            <span className="ask-words">{busy ? "Sending…" : ans.label}{!busy && ans.description && <span className="ask-desc">{ans.description}</span>}</span>
            {isPick(q.recommended, n) && <span className="badge outline ask-pick">Recommended</span>}
          </button>
        );
      })}
      {waits && !sheet && (
        <button type="button" className="ask-row ask-own" disabled={pending.busy !== null} title="Your next message answers this" onClick={own}>
          <span className="ask-n" aria-hidden><PenLine className="icon sm" /></span>
          <span className="ask-words">{TYPE_OWN}</span>
        </button>
      )}
    </div>
  );

  return (
    <section className={`ask-block${sheet ? " ask-sheet" : ""}${placed?.current ? " current" : ""}${waits ? "" : " read"}`} aria-label={title || label} aria-current={placed?.current || undefined} {...attr}>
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
        {sheet && waits && more > 0 && <span className="ask-more">{`${more} more waiting`}</span>}
        {sheet && waits && (
          <button type="button" className="btn ghost sm icon-only ask-sheet-fold" aria-expanded={!shut} aria-label={shut ? "Show the question" : "Fold the question"}
            title={shut ? "Show the question" : "Fold the question"} onClick={() => setShut((x) => !x)}>
            {shut ? <ChevronUp className="icon sm" /> : <ChevronDown className="icon sm" />}</button>
        )}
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
      {!shut && body.trim() && <div className="ask-text"><MarkdownView md={body} /></div>}
      {!shut && (several || q.question) && (
        <p className="ask-question">
          {several && <span className="ask-step">{`Question ${qi + 1} of ${qs.length}`}</span>}
          <b>{q.question}</b>
        </p>
      )}
      {!shut && (answers.length > 0 || (waits && !sheet)) && (!shown ? rows : (
        <div className="ask-choose">
          {rows}
          <div className="ask-preview" role="group" aria-label={`Preview: ${shown.label}`}>
            <span className="ask-preview-of">{shown.label}</span>
            {shown.preview ? <MarkdownView md={shown.preview} /> : <span className="ask-preview-none">No preview</span>}
          </div>
        </div>
      ))}
      {!shut && (several || (multi && waits)) && (
        <div className="ask-foot">
          {several && qi > 0 && <button type="button" className="btn ghost sm" disabled={pending.busy !== null} onClick={() => goTo(qi - 1)}>Back</button>}
          {several && !last && (
            <button type="button" className={`btn sm${waits ? " primary" : ""}`} disabled={waits && (mine.length === 0 || pending.busy !== null)}
              onClick={() => goTo(qi + 1)}>Next</button>
          )}
          {waits && last && (
            <button type="button" className="btn sm primary" disabled={!ready || pending.busy !== null} aria-busy={pending.busy === "send" || undefined}
              onClick={() => answerWith("send", answerText(qs, picks))}>
              {pending.busy === "send" ? "Sending…" : several ? "Send answers" : `Send ${mine.length} ${mine.length === 1 ? "answer" : "answers"}`}</button>
          )}
        </div>
      )}
      {err && <p className="wf-error" role="alert">{err}</p>}
    </section>
  );
});
