// HT-151: the chat's blocks on a phone (design/pwa-2/README.md, *The chat* 8, *Blocks in the chat*; Figma Giz-AI C4 and C5).
// The desktop's blocks stay as they are: each of them hands the phone to these (usePhoneLayout), and what each button sends
// is the same as on the desktop. Every block is raised with radius 16, 16 from its sides; what it says is in lib/phoneBlocks.
// - The Chief asks (C5): the needs dot and who asks, the question, and its ready answers as buttons without numbers (no
//   keys on a phone): two side by side, one or three and more one under the other. Type your own answer under them. Once
//   it no longer waits: the question and the answer given, without buttons or dot. Not in the accent's box.
// - A permission question (C5): the needs dot and who asks ("Frontend asks to run a command"), the command in mono on
//   raised-2, cut at three lines with Show all, and where it runs ("In HT-131's worktree on PC"). Allow and Always allow side
//   by side, Deny under them. Hersir's Allow is already once.
// - A card (C4), under an answer that links it: its id in mono and its column, its title, and its state with a dot (live
//   while an agent works on it). It opens the card's page (#/task/<id>).
// - A pull request (C4), after its card: its number, GitHub or Bitbucket, its title and its state with a dot (merged, closed,
//   checks, QA). It opens the pull request there.
// HT-152: Waiting for you opens one thing as its block (phone/PhoneWaiting.tsx): its first line is then the card and when it
// was asked (`head`), as who asks is the top bar's title, and a permission question's answer tells it (`onAnswered`).
import { memo, useLayoutEffect, useRef, useState } from "react";
import { ExternalLink, GitPullRequest } from "lucide-react";
import { answerPermission, getTask, itemId, pullRequestsFor } from "../../api";
import { href } from "../../router";
import { foldLine, oneClick, TYPE_OWN } from "../../lib/asks";
import { andMore, CARDS_SHOWN } from "../../lib/chatOpen";
import { useWorkspace } from "../../lib/hosts";
import { answersSideBySide, cardState, permissionWhat, permissionWhere, pullHost, pullState, SHOW_ALL, SHOW_LESS, type BlockState } from "../../lib/phoneBlocks";
import { usePending } from "../../lib/usePending";
import { useLiveRuns } from "../../lib/useLiveRuns";
import { blockAttr, permissionOf } from "../../lib/waiting";
import type { PermissionAnswer, PullRow, Task, Waiting } from "../../types";
import { Icon } from "../../web/Icon";
import { StatusDot } from "../../web/StatusDot";
import { BusyButton } from "../BusyButton";
import { MarkdownView } from "../MarkdownView";
import { useAgentNames, useOnCards } from "../chat/ChatBlocks";
import { useAsk, type AskSeed } from "../chat/useAsk";

/** A block's first line: the needs dot while it waits for you, and who asks. */
function Head({ who, waits }: { who: string; waits: boolean }) {
  return <p className="pb-head">{waits && <StatusDot status="needs" />}<span>{who}</span></p>;
}

/** A state's line: its dot, then its words. */
function StateLine({ s }: { s: BlockState }) {
  return <span className="pb-state"><StatusDot status={s.status} /><span>{s.text}</span></span>;
}

// ---------- the Chief asks ----------

/** What the Chief or a Coordinator asks, on a phone. The same props as AskBlock; the links and Hide for later aren't
 *  drawn here (the question names its cards; Waiting for you is a place of its own on the phone). HT-152: `head`, its first
 *  line in place of who asks (Waiting for you: "HT-129 · asked 5 min ago"). */
export function PhoneAsk({ id, who, seed, text, at, current, head }: {
  id: string; who: string; seed: AskSeed; text?: string; at?: number; current?: boolean; head?: string;
}) {
  const { a, state, waits, err, pending, answers, body, send, own, placed, attr } = useAsk({ id, seed, text, at, current });
  const question = body.trim() ? body : a.title?.trim() ?? "";
  // Chief questions: several picks or several questions get no buttons, as a tap would send one label: you type the answer
  const ready = oneClick(a) ? answers : [];
  return (
    <section className={`phone-block pb-ask${placed?.current ? " current" : ""}${waits ? "" : " answered"}`} aria-label={a.title?.trim() || who}
      aria-current={placed?.current || undefined} {...attr}>
      <Head who={head ?? who} waits={waits} />
      {question && <div className="pb-text"><MarkdownView md={question} /></div>}
      {waits ? (
        <>
          {ready.length > 0 && (
            <div className={`pb-buttons${answersSideBySide(ready.length) ? " pair" : ""}`} role="group" aria-label="Answers">
              {ready.map((ans, n) => {
                const busy = pending.busy === `row:${n}`;
                return (
                  <button key={n} type="button" className="btn pb-btn" disabled={pending.busy !== null && !busy} aria-busy={busy || undefined}
                    onClick={() => send(n)}>{busy ? "Sending…" : ans}</button>
                );
              })}
            </div>
          )}
          <button type="button" className="pb-own" disabled={pending.busy !== null} onClick={own}>{TYPE_OWN}</button>
        </>
      ) : (
        <p className="pb-answered">{foldLine(state)}</p>
      )}
      {err && <p className="wf-error" role="alert">{err}</p>}
    </section>
  );
}

// ---------- a permission question ----------

/** A command in mono, cut at three lines; Show all opens it, Show less folds it again. Show all shows only when it is cut. */
function Command({ text }: { text: string }) {
  const box = useRef<HTMLPreElement>(null);
  const [open, setOpen] = useState(false);
  const [cut, setCut] = useState(false);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el || open) return;
    const measure = () => setCut(el.scrollHeight > el.clientHeight + 1);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(measure);
    watch.observe(el);
    return () => watch.disconnect();
  }, [text, open]);
  return (
    <>
      <pre ref={box} className={`pb-code${open ? " open" : ""}`}>{text}</pre>
      {(cut || open) && (
        <button type="button" className="pb-more" aria-expanded={open} onClick={() => setOpen((o) => !o)}>{open ? SHOW_LESS : SHOW_ALL}</button>
      )}
    </>
  );
}

/** A question whether a tool may run, on a phone: who asks, what, where, and Allow, Always allow and Deny, each answering
 *  as the desktop's block does (answerPermission). `at`, `current`: its place among the blocks of Waiting for you at the
 *  chat's end. HT-152: `head`, its first line in place of who asks; `onAnswered`, once the answer went. */
export function PhonePermission({ w, at, current = false, head, onAnswered }: {
  w: Waiting; at?: number; current?: boolean; head?: string; onAnswered?: (a: PermissionAnswer) => void;
}) {
  const host = useWorkspace().shown?.name ?? null;
  const [err, setErr] = useState<string | null>(null);
  // busy from the tap until the call returned, and a little longer: the block leaves on the next read of waiting()
  const pending = usePending<PermissionAnswer>((_, v) => v !== undefined, w.id);
  const ask = permissionOf(w);
  const answer = (a: PermissionAnswer) => {
    setErr(null);
    pending.act(a, () => (ask ? answerPermission(ask.runId, ask.requestId, a).then(() => { onAnswered?.(a); }) : Promise.reject(new Error("This question can't be answered here"))),
      (e) => setErr(String(e).replace(/^Error:\s*/, "")));
  };
  const what = permissionWhat(w);
  return (
    <section className={`phone-block pb-permission${current ? " current" : ""}`} {...(at === undefined ? {} : { [blockAttr]: at })} aria-label={w.title}
      aria-current={current || undefined}>
      <Head who={head ?? w.title} waits />
      <div className="pb-command">
        {what && <Command text={what} />}
        <p className="pb-where">{permissionWhere(w.card?.id, host)}</p>
      </div>
      <div className="pb-buttons pair">
        <BusyButton className="btn primary pb-btn" pending={pending} name="allow" busyLabel="Allowing…" disabled={!ask}
          title="It runs this once, and the agent goes on" onClick={() => answer("allow")}>Allow</BusyButton>
        <BusyButton className="btn pb-btn" pending={pending} name="always" busyLabel="Allowing…" disabled={!ask}
          title="It runs, and your CLI asks no more for this" onClick={() => answer("always")}>Always allow</BusyButton>
      </div>
      <BusyButton className="btn pb-btn pb-deny" pending={pending} name="deny" busyLabel="Denying…" disabled={!ask}
        title="It doesn't run: the agent goes on without it" onClick={() => answer("deny")}>Deny</BusyButton>
      {err && <p className="wf-error" role="alert">{err}</p>}
    </section>
  );
}

// ---------- a card and a pull request ----------

/** A card's block: its id and column, its title and its state; it opens the card's page. `working`: the agent at work on it
 *  (its name, "" while not known), null when none is. */
export function PhoneCard({ t, working, pull }: { t: Task; working: string | null; pull?: PullRow | null }) {
  return (
    <a className="phone-block pb-link pb-card" href={href({ page: "task", id: t.identifier })}>
      <span className="pb-top"><span className="id">{t.identifier}</span><span className="pb-column">{t.stateName}</span></span>
      <span className="pb-title">{t.title}</span>
      <StateLine s={cardState(t, working, pull)} />
    </a>
  );
}

/** A pull request's block: its number, where it is, its title and its state; it opens the pull request there. */
export function PhonePull({ r }: { r: PullRow }) {
  const where = pullHost(r.provider);
  return (
    <a className="phone-block pb-link pb-pull" href={r.url} target="_blank" rel="noopener noreferrer" title={`Open pull request #${r.number} on ${where}`}>
      <span className="pb-top">
        <span className="pb-number"><Icon icon={GitPullRequest} size={16} /><span className="id">#{r.number}</span></span>
        <span className="pb-host">{where}<Icon icon={ExternalLink} size={16} /></span>
      </span>
      <span className="pb-title">{r.title}</span>
      <StateLine s={pullState(r)} />
    </a>
  );
}

const NO_PULLS: PullRow[] = [];

/** The cards an answer links (`cards`, identifiers in order), each as its block with its pull request's after it: the first
 *  three, then "and 2 more", which shows the rest. Asked again after each change to a card; a card that is gone is left
 *  out, and nothing shows until they are read. */
export const PhoneAnswerCards = memo(function PhoneAnswerCards({ cards }: { cards: readonly string[] }) {
  const key = cards.join(" ");
  const found = useOnCards<(Task | null)[] | null>(key, () => Promise.all(key.split(" ").map((c) => itemId("task", c).then(getTask).catch(() => null))), null);
  const pulls = useOnCards<PullRow[]>(key, () => pullRequestsFor(key.split(" ")).catch(() => NO_PULLS), NO_PULLS);
  const runs = useLiveRuns();
  const [all, setAll] = useState(false);
  const tasks = (found ?? []).filter((t): t is Task => !!t);
  const agentOf = new Map(runs.filter((r) => tasks.some((t) => t.id === r.taskId)).map((r) => [r.taskId, r.agentId]));
  const names = useAgentNames([...agentOf.values()]);
  if (!tasks.length) return null;
  const shown = all ? tasks : tasks.slice(0, CARDS_SHOWN);
  return (
    <div className="pb-cards">
      {shown.map((t) => {
        const agent = agentOf.get(t.id);
        const pull = pulls.find((r) => r.taskId === t.id || r.identifier === t.identifier) ?? null;
        return (
          <div key={t.id} className="pb-card-group">
            <PhoneCard t={t} working={agent ? names.get(agent) ?? "" : null} pull={pull} />
            {pull && pull.number != null && pull.url && <PhonePull r={pull} />}
          </div>
        );
      })}
      {tasks.length > shown.length && (
        <button type="button" className="pb-own" onClick={() => setAll(true)}>{andMore(tasks.length - shown.length)}</button>
      )}
    </div>
  );
});
