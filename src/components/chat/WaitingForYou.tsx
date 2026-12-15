// HT-12: everything that waits for you, at the end of the main chat under "Waiting for you" (Figma frames 25 and 12), each
// entry of waiting() as a block: its head line, its card, its text and a row of buttons, each calling what Hersir has today.
// - question, approval (what the Chief asks, HT-7): the ready answers (each sends that answer), Answer (the next message
//   answers it, #/chat?item=<id>) and ×, which dismisses it;
// - approval of a call that waits (GA-102, `call:<id>`): Discard and Approve, as under the answer in the chat;
// - permission (HT-17, HT-19): the command, Deny, Always allow and Allow; HT-19 answers an agent run's question
//   (answerPermission), and its run goes on;
// - run_for_me: the commands with Copy, Open in terminal (in the card's worktree beside the chat, else the folder picker)
//   and Done, continue, which continues the run as on the card's Run panel;
// - hold: why, Open card and Clear hold, as on the card's Properties;
// - review: the pull request, Open card, Send back (a comment, then the card goes back to In progress, as beside the chat)
//   and Merge (HT-26's mergeCard); deploy: Open card.
// A block that is dealt with leaves on the next read of waiting(); for a card a note line stays in the chat (waitingDone:
// "You merged API-41"). Above the text box the pill (`WaitingPill`): "3 waiting for you", "1 of 3", up and down.
// HT-62: Hide for later in each block's head takes it away from the end of the chat; it still waits, and the pill still
// counts it. While some are hidden the pill has "Show 2 hidden", and up and down step through the blocks that show.
import { useState, type ReactNode } from "react";
import { Ban, Check, CheckCheck, ChevronDown, ChevronUp, Copy, Eye, EyeOff, GitMerge, MessageSquare, SquareKanban, StepForward, Terminal as TerminalIcon, Undo2, X } from "lucide-react";
import {
  addComment, answerPermission, approvePendingAction, continueAfterRunForMe, discardPendingAction, dismissItem, getProject, getTask, getTeam, listTasks, mergeCard,
  moveTask, updateTask, waitingDone,
} from "../../api";
import { go } from "../../router";
import { useBesideChat } from "../../lib/besideChat";
import { openChatTerminal } from "../../lib/chatTerminal";
import { keyBetween } from "../../lib/sortKey";
import { usePending } from "../../lib/usePending";
import {
  blockAttr, callIdOf, cardIdOf, isChiefItem, permissionOf, pullLine, reviewLine, runForMeNote, showHidden, waitingCount, waitingStep,
} from "../../lib/waiting";
import { shotCount } from "../../lib/screenshots";
import { forShell, useUserShell } from "../../lib/shell";
import type { EditorFolder, PermissionAnswer, Waiting } from "../../types";
import { BusyButton } from "../BusyButton";
import { MarkdownView } from "../MarkdownView";
import { FolderPicker } from "../editor/FolderPicker";
import { useEditorFolders } from "./OpenInTerminal";

type Act = "answer" | "approve" | "discard" | "continue" | "clear" | "merge" | "back" | "dismiss" | PermissionAnswer;

/** Send back: your comment on the card, then the card to the bottom of its team's In progress column, as Send back beside
 *  the chat does (HT-26). */
async function sendBack(cardId: string, comment: string): Promise<void> {
  const task = await getTask(cardId);
  const project = task.projectId ? await getProject(task.projectId) : null;
  const team = await getTeam(project?.teamId ?? null);
  const back = team.states.find((s) => s.category === "in_progress");
  if (!back) throw new Error("This card's team has no In progress column to send it back to");
  await addComment(cardId, comment);
  const others = (await listTasks({ projectId: task.projectId ?? undefined })).filter((t) => t.stateId === back.id && t.id !== cardId);
  await moveTask(cardId, back.id, keyBetween(others.map((t) => t.sortKey).sort().pop() ?? null, null));
}

/** The commands of Run this for me (or a permission's), each in a monospace box with Copy. `forYou`: commands you run
 *  yourself, wrapped in `bash -c` when your shell isn't bash, zsh or sh (HT-57), with a quiet line under them. */
function Commands({ commands: asked, forYou }: { commands: string[]; forYou?: boolean }) {
  const shell = useUserShell();
  const { commands, note } = forYou ? forShell(asked, shell) : { commands: asked, note: null };
  const [copied, setCopied] = useState<number | null>(null);
  const copy = (i: number) => navigator.clipboard.writeText(commands[i]!).then(() => {
    setCopied(i);
    setTimeout(() => setCopied((c) => (c === i ? null : c)), 2000);
  }, () => {});
  return (
    <>
      <ul className="wf-commands">
        {commands.map((c, i) => (
          <li key={i}>
            <code className="mono">{c}</code>
            <button type="button" className="btn ghost sm" aria-label={`Copy ${c}`} title="Copy" onClick={() => copy(i)}>
              {copied === i ? <><Check className="icon" />Copied</> : <><Copy className="icon" />Copy</>}</button>
          </li>
        ))}
      </ul>
      {note && <p className="wf-quiet wf-wrapped">{note}</p>}
    </>
  );
}

/** Open in terminal for a card's commands: a terminal beside the chat in the card's worktree, or the folder picker when
 *  that isn't one of the Editor's folders. */
function OpenTerminal({ cardId, you, onError }: { cardId: string; you?: string; onError: (e: string) => void }) {
  const folders = useEditorFolders(true);
  const [at, setAt] = useState<{ x: number; y: number }>();
  const worktree = folders?.find((f) => f.kind === "card" && f.taskId === cardId);
  const open = (e: React.MouseEvent<HTMLButtonElement>) => {
    if (worktree) { openChatTerminal(worktree.id, true).then((why) => { if (why) onError(why); }); return; }
    const r = e.currentTarget.getBoundingClientRect();
    setAt({ x: r.left, y: r.bottom + 6 });
  };
  return (
    <>
      <button type="button" className="btn sm" title={worktree ? `Open a terminal in ${worktree.path} beside the chat` : "Open a terminal beside the chat, in a folder you pick"}
        aria-haspopup={worktree ? undefined : "dialog"} onClick={open}><TerminalIcon className="icon" />Open in terminal</button>
      {at && <FolderPicker at={at} title="Open terminal in" you={you} onClose={() => setAt(undefined)}
        onPick={(f: EditorFolder) => openChatTerminal(f.id, true)} />}
    </>
  );
}

/** One block. `current`: the one up and down are at. `onAnswer`: a ready answer, sent as the answer to this item. `onHide`:
 *  Hide for later (HT-62). */
function Block({ w, at, current, you, onAnswer, onHide }: {
  w: Waiting; at: number; current: boolean; you?: string; onAnswer: (itemId: string, text: string) => Promise<void>; onHide?: (w: Waiting) => void;
}) {
  const [err, setErr] = useState<string | null>(null);
  const [back, setBack] = useState<string | null>(null);
  // busy from the click until the call returned, and a little longer: the block leaves on the next read of waiting()
  const pending = usePending<Act>((_, v) => v !== undefined, w.id);
  const fail = (e: unknown) => setErr(String(e).replace(/^Error:\s*/, ""));
  const beside = useBesideChat();
  const card = cardIdOf(w);
  const call = callIdOf(w);
  const chief = isChiefItem(w);
  const openCard = () => {
    const id = w.card?.id;
    if (!id) return;
    if (beside) beside(id); else go({ page: "task", id });
  };
  const did = (done: "merged" | "sent_back" | "continued" | "cleared") => (card ? waitingDone(card, done).catch(() => {}) : Promise.resolve());
  const act = (name: Act, run: () => Promise<unknown>) => { setErr(null); pending.act(name, run, fail); };
  const openButton = w.card ? <button type="button" className="btn sm" onClick={openCard}><SquareKanban className="icon" />Open card</button> : null;

  let body: ReactNode = null;
  let buttons: ReactNode = null;
  switch (w.kind) {
    case "question":
    case "approval":
      if (call) {
        body = w.text ? <p className="wf-text">{w.text}</p> : null;
        buttons = (
          <>
            <span className="grow" />
            <BusyButton className="btn sm" pending={pending} name="discard" busyLabel="Discarding…" icon={<X className="icon" />} title="Runs nothing"
              onClick={() => act("discard", () => discardPendingAction(call))}>Discard</BusyButton>
            <BusyButton className="btn sm primary" pending={pending} name="approve" busyLabel="Approving…" icon={<Check className="icon" />} title="Runs exactly this call, once"
              onClick={() => act("approve", () => approvePendingAction(call))}>Approve</BusyButton>
          </>
        );
      } else {
        body = w.text ? <div className="wf-text"><MarkdownView md={w.text} /></div> : null;
        buttons = (
          <>
            {(w.answers ?? []).map((a) => (
              <BusyButton key={a} className="btn sm" pending={pending} name="answer" busyLabel="Sending…" title="Sends this answer"
                onClick={() => act("answer", () => onAnswer(w.id, a))}>{a}</BusyButton>
            ))}
            <button type="button" className="btn sm ghost" title="Your next message answers this" onClick={() => go({ page: "chat", item: w.id })}>
              <MessageSquare className="icon" />Answer</button>
            <span className="wf-quiet">or type your own answer below</span>
          </>
        );
      }
      break;
    case "permission": {
      const ask = permissionOf(w);
      const answer = (a: PermissionAnswer) => act(a, () => (ask ? answerPermission(ask.runId, ask.requestId, a) : Promise.reject(new Error("This question can't be answered here"))));
      body = (
        <>
          {w.commands?.length ? <Commands commands={w.commands} /> : w.text ? <pre className="wf-command mono">{w.text}</pre> : null}
          <p className="wf-quiet">Asked by your CLI's own rules. Hersir adds none.</p>
        </>
      );
      buttons = (
        <>
          <span className="grow" />
          <BusyButton className="btn sm" pending={pending} name="deny" busyLabel="Denying…" icon={<Ban className="icon" />} disabled={!ask}
            title="It doesn't run: the agent goes on without it" onClick={() => answer("deny")}>Deny</BusyButton>
          <BusyButton className="btn sm" pending={pending} name="always" busyLabel="Allowing…" icon={<CheckCheck className="icon" />} disabled={!ask}
            title="It runs, and your CLI asks no more for this" onClick={() => answer("always")}>Always allow</BusyButton>
          <BusyButton className="btn sm primary" pending={pending} name="allow" busyLabel="Allowing…" icon={<Check className="icon" />} disabled={!ask}
            title="It runs this once, and the agent goes on" onClick={() => answer("allow")}>Allow</BusyButton>
        </>
      );
      break;
    }
    case "run_for_me":
      body = (
        <>
          {w.text && <p className="wf-text">{w.text}</p>}
          <Commands commands={w.commands ?? []} forYou />
          <p className="wf-quiet">{runForMeNote(w.commands ?? [])}</p>
        </>
      );
      buttons = (
        <>
          <span className="grow" />
          {card && <OpenTerminal cardId={card} you={you} onError={setErr} />}
          {card && <BusyButton className="btn sm primary" pending={pending} name="continue" busyLabel="Continuing…" icon={<StepForward className="icon" />}
            title="You ran it: the run continues, and the agent checks that it worked" onClick={() => act("continue", () => continueAfterRunForMe(card).then(() => did("continued")))}>
            Done, continue</BusyButton>}
        </>
      );
      break;
    case "hold":
      body = w.text ? <p className="wf-text">{w.text}</p> : null;
      buttons = (
        <>
          <span className="grow" />
          {openButton}
          {card && <BusyButton className="btn sm primary" pending={pending} name="clear" busyLabel="Clearing…" title="Takes the hold off, so an agent can run it"
            onClick={() => act("clear", () => updateTask(card, { hold: "" }).then(() => did("cleared")))}>Clear hold</BusyButton>}
        </>
      );
      break;
    case "review":
    case "deploy":
      body = (
        <>
          <p className="wf-line">{reviewLine(w)}</p>
          {w.card && <p className="wf-card-title">{w.card.title}</p>}
          {w.pullRequest && <p className="wf-line wf-pull">{pullLine(w.pullRequest)}</p>}
          {w.text && <p className="wf-text">{w.text}</p>}
          {!!w.screenshots && <p className="wf-quiet">{shotCount(w.screenshots)}</p>}
        </>
      );
      buttons = back !== null && card ? (
        <div className="wf-back">
          <textarea className="input" aria-label="What should change" rows={2} autoFocus value={back} placeholder="What should change? The card goes back to In progress with your comment."
            onChange={(e) => setBack(e.target.value)} onKeyDown={(e) => { if (e.key === "Escape") setBack(null); }} />
          <div className="wf-buttons">
            <span className="grow" />
            <button type="button" className="btn sm ghost" onClick={() => setBack(null)}>Cancel</button>
            <BusyButton className="btn sm primary" pending={pending} name="back" busyLabel="Sending back…" icon={<Undo2 className="icon" />} disabled={!back.trim()}
              onClick={() => act("back", () => sendBack(card, back.trim()).then(() => did("sent_back")))}>Send back</BusyButton>
          </div>
        </div>
      ) : (
        <>
          <span className="grow" />
          {openButton}
          {w.kind === "review" && card && (
            <>
              <button type="button" className="btn sm" title="Back to In progress with your comment" disabled={!!pending.busy} onClick={() => { setErr(null); setBack(""); }}>
                <Undo2 className="icon" />Send back</button>
              <BusyButton className="btn sm primary" pending={pending} name="merge" busyLabel="Merging…" icon={<GitMerge className="icon" />}
                title="Merges its pull request on GitHub; the card moves on" onClick={() => act("merge", () => mergeCard(card).then(() => did("merged")))}>Merge</BusyButton>
            </>
          )}
        </>
      );
      break;
  }

  // the card line: "SITE-44 · Tidy the footer links"; a card to review says it in its own lines
  const cardLine = w.card && w.kind !== "review" && w.kind !== "deploy" ? (
    <button type="button" className="link wf-card" title="Open the card beside the chat" onClick={openCard}>{w.card.id} · {w.card.title}</button>
  ) : null;
  return (
    <section className={`waiting-block${current ? " current" : ""}`} {...{ [blockAttr]: at }} aria-label={w.title} aria-current={current || undefined}>
      <div className="wf-head">
        <b>{w.title}</b>
        {onHide && (
          <button type="button" className="btn ghost sm" title="Hide for later" aria-label="Hide for later" onClick={() => onHide(w)}>
            <EyeOff className="icon sm" />Hide for later</button>
        )}
        {chief && (
          <BusyButton className="btn ghost sm icon-only" pending={pending} name="dismiss" busyLabel="" aria-label={`Dismiss ${w.title}`} title="Dismiss: it no longer waits for you"
            icon={<X className="icon sm" />} onClick={() => act("dismiss", () => dismissItem(w.id))} />
        )}
      </div>
      {cardLine}
      {body}
      {buttons && (back !== null && card ? buttons : <div className="wf-buttons">{buttons}</div>)}
      {err && <p className="wf-error" role="alert">{err}</p>}
    </section>
  );
}

/** The section at the end of the main chat; nothing when nothing waits. `step`: the block up and down are at. `list`: the
 *  blocks that show (HT-62: not the ones hidden for later). */
export function WaitingForYou({ list, step, you, onAnswer, onHide }: {
  list: Waiting[]; step: number; you?: string; onAnswer: (itemId: string, text: string) => Promise<void>; onHide?: (w: Waiting) => void;
}) {
  if (list.length === 0) return null;
  return (
    <section className="waiting-for-you" aria-label="Waiting for you">
      <h3 className="wf-title">Waiting for you</h3>
      {list.map((w, i) => <Block key={w.id} w={w} at={i} current={i === step} you={you} onAnswer={onAnswer} onHide={onHide} />)}
    </section>
  );
}

/** Above the text box: "3 waiting for you · 1 of 3", up and down; a click on the count goes to the block it is at.
 *  Nothing when nothing waits. HT-62: `count` is all that waits, hidden or not; `shown` the blocks that show, which up and
 *  down step through and "1 of 2" counts; while `hidden` is more than 0, "Show 2 hidden" (`onShowHidden`). */
export function WaitingPill({ count, shown = count, hidden = 0, step, onStep, onShowHidden }: {
  count: number; shown?: number; hidden?: number; step: number; onStep: (to: number) => void; onShowHidden?: () => void;
}) {
  if (count === 0) return null;
  return (
    <div className="waiting-pill" role="group" aria-label="Waiting for you">
      <button type="button" className="wf-count" title={shown > 0 ? "Go to it in the chat" : undefined} onClick={() => onStep(step)}>{waitingCount(count)}</button>
      {shown > 0 && (
        <>
          <span className="wf-step" aria-live="polite">{waitingStep(step, shown)}</span>
          <button type="button" className="btn ghost sm icon-only" aria-label="Previous" title="Previous" disabled={step <= 0} onClick={() => onStep(step - 1)}>
            <ChevronUp className="icon sm" /></button>
          <button type="button" className="btn ghost sm icon-only" aria-label="Next" title="Next" disabled={step >= shown - 1} onClick={() => onStep(step + 1)}>
            <ChevronDown className="icon sm" /></button>
        </>
      )}
      {hidden > 0 && onShowHidden && (
        <button type="button" className="btn ghost sm wf-show" title={showHidden(hidden)} aria-label={showHidden(hidden)} onClick={onShowHidden}>
          <Eye className="icon sm" />{showHidden(hidden)}</button>
      )}
    </div>
  );
}
