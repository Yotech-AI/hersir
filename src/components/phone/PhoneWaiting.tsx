// HT-152: Waiting for you on a phone, a place of its own (design/pwa-2/README.md, *The chat* 9; Figma Giz-AI W1 to W3). It
// reads what the computer's Waiting for you has (waiting()): the Chief's and the Coordinators' questions, the questions
// whether a tool may run, calls that wait for your OK, commands to run, holds and the cards in Review. What it says is in
// lib/phoneWaiting.
// - W1, the list (#/waiting): ☰ and the title (WebApp's top bar), "3 things on PC", and a row per thing in the desktop's
//   order, the newest at the bottom: the needs dot, who and which card, how long ago on the right, and two lines of what it
//   is. A row opens the thing. Its count is Waiting's in the Places bar (PhoneShell).
// - W2, one thing open (#/waiting/<id>): Back and who asks in the top bar, no Places bar, and the thing as the chat's block
//   (PhoneBlocks, HT-151): the Chief's answers as buttons, or Allow, Always allow and Deny; a card in Review as the card's
//   block, which opens its page; a call that waits, commands to run or a hold as at the chat's end (WaitingBlock). An answer
//   sends what the chat sends.
// - W3, answered: back on the list, which drops it at once, with a line that says what was sent (phone/answered.ts). A
//   question answered elsewhere while it is open shows the answer given; something else that no longer waits says so.
import { useMemo, useRef } from "react";
import { href } from "../../router";
import { askedLine, listOrder, NO_LONGER_WAITS, permissionNote, rowAgo, rowHead, rowText, sentNote, thingsOn, whoOf } from "../../lib/phoneWaiting";
import { isChiefItem, useWaiting } from "../../lib/waiting";
import { useClock } from "../../lib/windowFocus";
import type { Waiting } from "../../types";
import { StatusDot } from "../../web/StatusDot";
import { WaitingBlock } from "../chat/WaitingForYou";
import { AskContext, sendAnswer, type AskPlaces } from "../chat/useAsk";
import { goBack } from "./back";
import { answered, useAnswered } from "./answered";
import { PhoneAnswerCards, PhoneAsk, PhonePermission } from "./PhoneBlocks";
import { BackButton, PhoneTopBar } from "./PhoneChat";

/** Where Back and an answer go from one thing open. */
const LIST = { page: "waiting" } as const;

/** One row of the list: it opens the thing. */
function Row({ w, now }: { w: Waiting; now: number }) {
  return (
    <li>
      <a className="pw-row" href={href({ page: "waiting", item: w.id })}>
        <StatusDot status="needs" className="pw-dot" />
        <span className="pw-head"><span className="pw-who">{rowHead(w)}</span><span className="pw-ago">{rowAgo(w.since, now)}</span></span>
        <span className="pw-text">{rowText(w)}</span>
      </a>
    </li>
  );
}

/** W1, the list, under WebApp's top bar and over the Places bar. `ask`: whether the computer can be asked; `host`: its
 *  name. Nothing shows until what waits is known. */
export function WaitingList({ ask, host }: { ask: boolean; host: string | null }) {
  const waits = useWaiting(ask);
  const { note, gone } = useAnswered();
  const list = useMemo(() => (ask && waits ? listOrder(waits.filter((w) => !gone.has(w.id))) : null), [ask, waits, gone]);
  // how long ago, again each minute while the phone shows it
  const now = useClock(60_000);
  return (
    <div className="phone-waiting">
      <div className="pw-scroll">
        {list && <p className="pw-count">{thingsOn(list.length, host)}</p>}
        {list && list.length > 0 && (
          <ul className="pw-list" aria-label="Waiting for you">
            {list.map((w) => <Row key={w.id} w={w} now={now} />)}
          </ul>
        )}
      </div>
      <p className="pw-note" role="status" hidden={!note}>{note}</p>
    </div>
  );
}

/** W2's page: the thing `w` as its block. `waits`: whether it is still on the list. */
function Open({ w, waits }: { w: Waiting; waits: boolean }) {
  const who = whoOf(w);
  const head = askedLine(w.card?.id, w.since);
  // a ready answer goes as the chat sends it; once it went, back to the list, which says so (W3)
  const places = useMemo<AskPlaces>(() => ({
    onAnswer: (id, text) => sendAnswer(id, text).then(() => { answered(id, sentNote(who, text)); goBack(LIST); }),
  }), [who]);
  if (isChiefItem(w)) {
    // it shows the answer given once it no longer waits, also one given on the computer
    return (
      <AskContext.Provider value={places}>
        <PhoneAsk id={w.id} who={who} head={head} text={w.text} seed={{ kind: w.kind === "approval" ? "approval" : "question", answers: w.answers ?? [],
          recommended: w.recommended ?? null, tasks: w.card ? [w.card.id] : [], waiting: true }} />
      </AskContext.Provider>
    );
  }
  if (w.kind === "review") {
    return (
      <>
        {!waits && <p className="pw-gone" role="status">{NO_LONGER_WAITS}</p>}
        {w.card && <PhoneAnswerCards cards={[w.card.id]} />}
      </>
    );
  }
  if (!waits) return <p className="pw-gone" role="status">{NO_LONGER_WAITS}</p>;
  if (w.kind === "permission") {
    return <PhonePermission w={w} head={head} onAnswered={(a) => { answered(w.id, permissionNote(who, a)); goBack(LIST); }} />;
  }
  return <WaitingBlock w={w} />;
}

/** W2, one thing open (#/waiting/<id>): Back and who asks in the top bar, and the thing as its block. `ask`: whether the
 *  computer can be asked. A thing that no longer waits stays as it was last read; one never read says it no longer
 *  waits. */
export function WaitingItem({ id, ask }: { id: string; ask: boolean }) {
  const waits = useWaiting(ask);
  const now = waits?.find((w) => w.id === id) ?? null;
  // what it was when it was last on the list, so an answer given meanwhile shows on it
  const seen = useRef<Waiting | null>(null);
  if (now) seen.current = now;
  const w = now ?? (seen.current?.id === id ? seen.current : null);
  const known = !!waits;
  return (
    <>
      <PhoneTopBar left={<BackButton to={LIST} />} title={w ? whoOf(w) : ""} />
      <div className="phone-island">
        <div className="phone-waiting pw-open">
          <div className="pw-scroll">
            {w ? <Open w={w} waits={!!now} /> : known && <p className="pw-gone" role="status">{NO_LONGER_WAITS}</p>}
          </div>
        </div>
      </div>
    </>
  );
}
