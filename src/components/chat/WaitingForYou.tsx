// HT-12: everything that waits for you, at the end of the main chat under "Waiting for you" (Figma frames 25 and 12), each
// entry of waiting() as a block: its head line, its card, its text and a row of buttons, each calling what Hersir has today.
// - question, approval (what the Chief or a Coordinator asks, HT-7, HT-45): HT-82: its block as in the chat (AskBlock.tsx),
//   with its ready answers as numbered rows, Type your own answer (#/chat?item=<id>) and ×, which dismisses it. The asks
//   whose blocks are under the chat's last answer, right above, don't show here again (`skip`); the pill counts them;
// - approval of a call that waits (GA-102, `call:<id>`): Discard and Approve, as under the answer in the chat;
// - permission (HT-17, HT-19): the command, Deny, Always allow and Allow; HT-19 answers an agent run's question
//   (answerPermission), and its run goes on;
// - run_for_me: the commands with Copy, Open in terminal (in the card's worktree beside the chat, else the folder picker)
//   and Done, continue, which continues the run as on the card's Run panel;
// - hold: why, Open card and Clear hold, as on the card's Properties;
// - review: a card to review, Send back (a comment, then the card goes back to its builder's column and agent, as beside
//   the chat; HT-114, lib/sendBack) and Merge
//   (HT-26's mergeCard); HT-84: all of them are one block, a row per card (below). HT-93: a card in Deploy has no block
//   (deploying is your own step, on the board).
// A block that is dealt with leaves on the next read of waiting(); for a card a note line stays in the chat (waitingDone:
// "You merged API-41"). Above the text box the pill (`WaitingPill`): "3 waiting for you", "1 of 3", up and down.
// HT-62: Hide for later in each block's head takes it away from the end of the chat; it still waits, and the pill still
// counts it. While some are hidden the pill has "Show 2 hidden", and up and down step through the blocks that show.
// HT-70: under each block's text one row: on the left its links (each card it is about as a chip, which opens it beside the
// chat, and the card's open pull request, which opens on GitHub or Bitbucket; `WaitingLinks`), on the right its actions in
// one order for every kind (answers, Discard and Approve, Done, continue, Clear hold, Send back, Merge, Open in terminal),
// the main one last as the primary button. The chips take the place of Open card.
// HT-84: the cards to review (`review` entries) are one block, "Ready for review" with "3 cards", where the oldest of them
// would be: a row per card, the oldest first, in the look of HT-29's pull request row (PullRowMain): the card's title
// (it opens the card beside the chat, Ctrl+click or Cmd+click its page), #459 with GitHub's or Bitbucket's icon (it opens
// the pull request), the identifier and "branch → base", its checks or QA's verdict, "Conflicts", the lines, files and
// screenshots, and on the right Send back and Merge (on Bitbucket Open on Bitbucket in Merge's place). Merge is off, with
// why in its title, with conflicts or failed checks. A card without a pull request has Open card and Send back. The rows
// come from pullRequestsFor, asked again after each change to a card and every minute while a row's checks run. Up and
// down step to the block once; Hide for later on it hides each of its cards.
// HT-151: on a phone (usePhoneLayout) a permission question is the phone's block (phone/PhoneBlocks.tsx, design/pwa-2 C5):
// who asks, the command in mono and where it runs, Allow and Always allow side by side and Deny under them, each sending
// what the desktop's sends. The desktop's blocks stay as they are. OnPhone makes the choice: WaitingForYou and Block call
// no hook for it, so they can still be called as plain functions.
// HT-152 (design/pwa-2/README.md, *The chat* 9): on a phone Waiting for you is a place of its own (phone/PhoneWaiting.tsx,
// W1 to W3), with its count in the Places bar, so the chat there has no pill above the text box (ChatThread) and no Hide
// for later; its blocks stay in the chat where they were asked. One thing open there that has no phone block of its own (a
// call that waits for your OK, commands to run, a hold) is this one's (WaitingBlock).
import { lazy, Suspense, useEffect, useMemo, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowUpRight, Ban, Check, CheckCheck, ChevronDown, ChevronsUpDown, ChevronUp, CirclePause, Copy, Eye, EyeOff, GitMerge, GitPullRequest, KeyRound, MessageCircleQuestion, Minus, ShieldCheck,
  SquareArrowOutUpRight, StepForward, Terminal as TerminalIcon, Undo2, X, type LucideIcon } from "lucide-react";
import {
  answerPermission, approvePendingAction, continueAfterRunForMe, discardPendingAction, mergeCard, pullRequestsFor, updateTask, waitingDone,
} from "../../api";
import { openChatTerminal } from "../../lib/chatTerminal";
import { loadSendBack, NO_BUILDER_RUN, sendBack, sendBackPlaceholder, sendBackTitle, type SendBackTo } from "../../lib/sendBack";
import { usePending } from "../../lib/usePending";
import {
  blockAttr, callIdOf, cardCount, cardIdOf, isChiefItem, mergeOff, NO_PULL_REQUEST, OPEN_ON_BITBUCKET, permissionOf, READY_FOR_REVIEW,
  runForMeNote, showHidden, waitBlocks, waitingCount, waitingStep, type WaitBlock,
} from "../../lib/waiting";
import { snippet } from "../../lib/chat";
import { andMore } from "../../lib/chatOpen";
import { PULLS_SHOWN } from "../../lib/chatBlocks";
import { openCardTab } from "../../lib/chatSide";
import { modClick } from "../../lib/keys";
import { openItem } from "../../lib/openItem";
import { shotCount } from "../../lib/screenshots";
import { forShell, useUserShell } from "../../lib/shell";
import type { EditorFolder, PermissionAnswer, PullRow, Waiting } from "../../types";
import type { WaitingTakes } from "../../lib/useTeams";
import { BusyButton } from "../BusyButton";
import { FolderPicker } from "../editor/FolderPicker";
import { useEditorFolders } from "./OpenInTerminal";
import { ICONS, PullRowMain, useOnCards } from "./ChatBlocks";
import { WaitingLinks } from "./WaitingLinks";
import { AskBlock, AskContext } from "./AskBlock";
import { waitingAsker } from "../../lib/asks";
import { PhonePermission } from "../phone/PhoneBlocks";
import { usePhoneLayout } from "../phone/usePhone";

type Act = "answer" | "approve" | "discard" | "continue" | "clear" | "merge" | "back" | "dismiss" | PermissionAnswer;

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

/** HT-82: a question or an approval of the Chief's or a Coordinator's under Waiting for you, as its block (AskBlock): the same
 *  look and the same rows as in the chat. A ready answer goes as the answer to it (`onAnswer`). With `more` it is the sheet
 *  above the text box instead (Claude's), saying how many other asks wait after it; it has no place among the blocks. */
export function WaitingAsk({ w, at, current = false, onAnswer, onHide, more }: {
  w: Waiting; at?: number; current?: boolean; onAnswer: (itemId: string, text: string) => Promise<void>; onHide?: (w: Waiting) => void; more?: number;
}) {
  const places = useMemo(() => ({ onAnswer }), [onAnswer]);
  return (
    <AskContext.Provider value={places}>
      <AskBlock id={w.id} who={waitingAsker(w.title)} seed={{ kind: w.kind === "approval" ? "approval" : "question", answers: w.answers ?? [], recommended: w.recommended ?? null, questions: w.questions,
        tasks: w.card ? [w.card.id] : [], waiting: true }} text={w.text} links={w.links ?? []} at={at} current={current} onHide={onHide && (() => onHide(w))}
        sheet={more !== undefined} more={more} />
    </AskContext.Provider>
  );
}

/** HT-17: what an answer of the Chief's or a Coordinator's asks before a tool runs (holdsAnswer): its block as the sheet above
 *  the text box, as the answer waits on it; it has no place among the blocks. */
export const WaitingSheet = ({ w, you, onHide }: { w: Waiting; you?: string; onHide?: (w: Waiting) => void }) =>
  <Block w={w} current={false} you={you} onHide={onHide} sheet />;

/** One block. `current`: the one up and down are at. `onHide`: Hide for later (HT-62). HT-82: not for what the Chief or a
 *  Coordinator asks (WaitingAsk). HT-152: also one thing open under Waiting for you on a phone (WaitingBlock). `sheet`: the
 *  sheet above the text box (WaitingSheet), without a place (`at`). */
function Block({ w, at, current, you, onHide, sheet = false }: {
  w: Waiting; at?: number; current: boolean; you?: string; onHide?: (w: Waiting) => void; sheet?: boolean;
}) {
  const [err, setErr] = useState<string | null>(null);
  // busy from the click until the call returned, and a little longer: the block leaves on the next read of waiting()
  const pending = usePending<Act>((_, v) => v !== undefined, w.id);
  const fail = (e: unknown) => setErr(String(e).replace(/^Error:\s*/, ""));
  const card = cardIdOf(w);
  const call = callIdOf(w);
  const did = (done: "continued" | "cleared") => (card ? waitingDone(card, done).catch(() => {}) : Promise.resolve());
  const act = (name: Act, run: () => Promise<unknown>) => { setErr(null); pending.act(name, run, fail); };

  let body: ReactNode = null;
  let buttons: ReactNode = null;
  switch (w.kind) {
    case "question":
    case "approval":
      if (call) {
        body = w.text ? <p className="wf-text">{w.text}</p> : null;
        buttons = (
          <>
            <BusyButton className="btn sm" pending={pending} name="discard" busyLabel="Discarding…" icon={<X className="icon" />} title="Runs nothing"
              onClick={() => act("discard", () => discardPendingAction(call))}>Discard</BusyButton>
            <BusyButton className="btn sm primary" pending={pending} name="approve" busyLabel="Approving…" icon={<Check className="icon" />} title="Runs exactly this call, once"
              onClick={() => act("approve", () => approvePendingAction(call))}>Approve</BusyButton>
          </>
        );
      }
      // HT-82: what the Chief or a Coordinator asks is an AskBlock (WaitingAsk)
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
          {card && <OpenTerminal cardId={card} you={you} onError={setErr} />}
          {card && <BusyButton className="btn sm primary" pending={pending} name="continue" busyLabel="Continuing…" icon={<StepForward className="icon" />}
            title="You ran it: the run continues, and the agent checks that it worked" onClick={() => act("continue", () => continueAfterRunForMe(card).then(() => did("continued")))}>
            Done, continue</BusyButton>}
        </>
      );
      break;
    case "hold":
      body = w.text ? <p className="wf-text">{w.text}</p> : null;
      buttons = card ? (
        <BusyButton className="btn sm primary" pending={pending} name="clear" busyLabel="Clearing…" title="Takes the hold off, so an agent can run it"
          onClick={() => act("clear", () => updateTask(card, { hold: "" }).then(() => did("cleared")))}>Clear hold</BusyButton>
      ) : null;
      break;
    // HT-84: a card to review is a row of ReviewBlock
  }

  const links = w.links ?? [];
  return (
    <section className={`waiting-block${current ? " current" : ""}${sheet ? " waiting-sheet" : ""}`} {...{ [blockAttr]: at }} aria-label={w.title}
      aria-current={current || undefined}>
      <div className="wf-head">
        <b>{w.title}</b>
        {onHide && (
          <button type="button" className="btn ghost sm" title="Hide for later" aria-label="Hide for later" onClick={() => onHide(w)}>
            <EyeOff className="icon sm" />Hide for later</button>
        )}
      </div>
      {body}
      {(links.length > 0 || buttons) && (
        <div className="wf-foot">
          <WaitingLinks links={links} />
          {buttons && <div className="wf-buttons">{buttons}</div>}
        </div>
      )}
      {err && <p className="wf-error" role="alert">{err}</p>}
    </section>
  );
}

/** HT-152: one entry's block, for one thing open under Waiting for you on a phone: a call that waits for your OK, commands
 *  to run, or a hold, with the same buttons as at the chat's end. */
export function WaitingBlock({ w, you }: { w: Waiting; you?: string }) {
  return <Block w={w} at={0} current={false} you={you} />;
}

// ---------- HT-84: the cards to review ----------

/** How often the rows are asked again while a row's checks run. */
const CHECKS_EVERY_MS = 60_000;

/** A card opens beside the chat; Ctrl+click (Cmd+click on macOS) opens its page. */
function openCard(e: { ctrlKey: boolean; metaKey: boolean }, identifier: string) {
  if (modClick(e)) openItem("task", identifier).catch(() => {});
  else openCardTab(identifier);
}

/** The row of a card to review as a pull request row: its pull request as `pullRequestsFor` gave it, else (not read yet)
 *  as waiting() gave it, else one without a pull request (no number). The card's own title. */
function rowOf(w: Waiting, read: PullRow | undefined): { r: PullRow; pull: boolean } {
  const card = cardIdOf(w) ?? "";
  const identifier = w.card?.id ?? read?.identifier ?? card;
  const title = w.card?.title?.trim() || read?.title || identifier;
  if (read) return { r: { ...read, identifier, title }, pull: read.number != null };
  const p = w.pullRequest;
  if (p) {
    return { pull: true, r: { taskId: card, identifier, title, url: p.url, number: p.number, provider: p.provider, branch: "", base: "", state: "open",
      checks: null, conflicts: null, qa: p.qa === "passed" || p.qa === "failed" ? p.qa : null, additions: p.added, deletions: p.removed, files: p.files } };
  }
  return { pull: false, r: { taskId: card, identifier, title, url: "", number: null, provider: "github", branch: "", base: "", state: "open", checks: null, conflicts: null } };
}

/** One card's row: what its pull request says, and on the right Send back and Merge (on Bitbucket Open on Bitbucket; without
 *  a pull request Open card). Send back's comment, and a refusal, show under the row. HT-114: Send back's title and the
 *  comment's placeholder name the column and the agent the card goes back to (lib/sendBack, read again after each change
 *  to a card); a card without a builder's run says so under the row instead of asking what should change. */
function ReviewRow({ w, read }: { w: Waiting; read: PullRow | undefined }) {
  const [err, setErr] = useState<string | null>(null);
  const [back, setBack] = useState<string | null>(null);
  const pending = usePending<Act>((_, v) => v !== undefined, w.id);
  const fail = (e: unknown) => setErr(String(e).replace(/^Error:\s*/, ""));
  const act = (name: Act, run: () => Promise<unknown>) => { setErr(null); pending.act(name, run, fail); };
  const card = cardIdOf(w);
  // undefined until read; null: no building run
  const to = useOnCards<SendBackTo | null | undefined>(card ?? "", () => loadSendBack(card!), undefined);
  const pressBack = () => {
    if (to === null) { setErr(NO_BUILDER_RUN); return; }
    setErr(null);
    setBack("");
  };
  const { r, pull } = rowOf(w, read);
  const Icon = pull ? ICONS[r.state] ?? GitPullRequest : GitPullRequest;
  const off = pull ? mergeOff(r) : null;
  const bitbucket = r.provider === "bitbucket";
  const did = (done: "merged" | "sent_back") => (card ? waitingDone(card, done).catch(() => {}) : Promise.resolve());
  const shots = w.screenshots ? <span className="pr-shots">{shotCount(w.screenshots)}</span> : null;
  return (
    <li className={`pr-row wf-review-row ${pull ? r.state : "none"}`} aria-label={`${r.identifier} ${r.title}`}>
      <span className="pr-icon" aria-hidden><Icon className="icon sm" /></span>
      <PullRowMain r={r} provider onOpen={(e) => openCard(e, r.identifier)}
        extra={<>{!pull && <span className="pr-none">{NO_PULL_REQUEST}</span>}{shots}</>} />
      {back === null && card && (
        <div className="pr-end wf-buttons">
          {!pull && (
            <button type="button" className="btn sm" title="Opens the card beside the chat" onClick={(e) => openCard(e, r.identifier)}>
              <ArrowUpRight className="icon" />Open card</button>
          )}
          <button type="button" className={`btn sm${pull ? "" : " primary"}`} title={sendBackTitle(to)} disabled={!!pending.busy}
            onClick={pressBack}><Undo2 className="icon" />Send back</button>
          {pull && bitbucket && (
            <button type="button" className="btn sm primary" title="Hersir merges on GitHub only: merge it on Bitbucket"
              onClick={() => openUrl(r.url).catch(fail)}><SquareArrowOutUpRight className="icon" />{OPEN_ON_BITBUCKET}</button>
          )}
          {pull && !bitbucket && (
            <span className="wf-merge" title={off ?? undefined}>
              <BusyButton className="btn sm primary" pending={pending} name="merge" busyLabel="Merging…" icon={<GitMerge className="icon" />} disabled={!!off}
                title={off ?? "Merges its pull request on GitHub; the card moves on"} onClick={() => act("merge", () => mergeCard(card).then(() => did("merged")))}>Merge</BusyButton>
            </span>
          )}
        </div>
      )}
      {back !== null && card && (
        <div className="wf-back wf-row-back">
          <textarea className="input" aria-label={`What should change in ${r.identifier}`} rows={2} autoFocus value={back}
            placeholder={sendBackPlaceholder(to)}
            onChange={(e) => setBack(e.target.value)} onKeyDown={(e) => { if (e.key === "Escape") setBack(null); }} />
          <div className="wf-buttons">
            <span className="grow" />
            <button type="button" className="btn sm ghost" onClick={() => setBack(null)}>Cancel</button>
            <BusyButton className="btn sm primary" pending={pending} name="back" busyLabel="Sending back…" icon={<Undo2 className="icon" />} disabled={!back.trim()}
              onClick={() => act("back", () => sendBack(card, back.trim()).then(() => did("sent_back")))}>Send back</BusyButton>
          </div>
        </div>
      )}
      {err && <p className="wf-error wf-row-error" role="alert">{err}</p>}
    </li>
  );
}

const NO_ROWS: PullRow[] | null = null;

/** The block of the cards to review (`items`, the oldest first): "Ready for review" and "3 cards", Hide for later, and a
 *  row per card, the first five, then "and N more". */
function ReviewBlock({ items, at, current, onHide }: { items: Waiting[]; at: number; current: boolean; onHide?: () => void }) {
  const [all, setAll] = useState(false);
  // asked again after each change to a card (useOnCards), and every minute while a row's checks run (`tick`)
  const [tick, setTick] = useState(0);
  const ids = items.map((w) => cardIdOf(w) ?? w.card?.id ?? "").filter(Boolean);
  const key = ids.length ? `${ids.join(" ")}|${tick}` : "";
  const rows = useOnCards<PullRow[] | null>(key, () => pullRequestsFor(key.slice(0, key.lastIndexOf("|")).split(" ")), NO_ROWS);
  const running = !!rows?.some((r) => r.checks === "running" && (r.state === "open" || r.state === "draft"));
  useEffect(() => {
    if (!running) return;
    const t = setInterval(() => setTick((n) => n + 1), CHECKS_EVERY_MS);
    return () => clearInterval(t);
  }, [running]);
  const shown = all ? items : items.slice(0, PULLS_SHOWN);
  const readOf = (w: Waiting) => rows?.find((r) => r.taskId === cardIdOf(w) || (!!w.card && r.identifier === w.card.id));
  return (
    <section className={`waiting-block wf-reviews${current ? " current" : ""}`} {...{ [blockAttr]: at }} aria-label={READY_FOR_REVIEW} aria-current={current || undefined}>
      <div className="wf-head">
        <b>{READY_FOR_REVIEW}<span className="wf-head-count">{cardCount(items.length)}</span></b>
        {onHide && (
          <button type="button" className="btn ghost sm" title="Hide for later" aria-label="Hide for later" onClick={onHide}>
            <EyeOff className="icon sm" />Hide for later</button>
        )}
      </div>
      <ul className="wf-review-rows" aria-label="Cards to review">
        {shown.map((w) => <ReviewRow key={w.id} w={w} read={readOf(w)} />)}
      </ul>
      {items.length > PULLS_SHOWN && !all && (
        <button type="button" className="btn ghost sm pr-more" onClick={() => setAll(true)}>{andMore(items.length - PULLS_SHOWN)}</button>
      )}
    </section>
  );
}

const KIND_ICONS: Record<Waiting["kind"], LucideIcon> = {
  question: MessageCircleQuestion, approval: ShieldCheck, permission: KeyRound, run_for_me: TerminalIcon, hold: CirclePause, review: GitPullRequest,
};

/** Jeffrey's boss: in the corner, a block you aren't at is one row: its kind's icon, its title (an ask's says who asks, as its
 *  block does), and on a quiet line its card and the first words of its text, or the cards to review. A click steps to it. */
function WaitingRow({ b, at, onStep }: { b: WaitBlock; at: number; onStep: (at: number) => void }) {
  const w = b.items[0]!;
  const Icon = KIND_ICONS[w.kind];
  const title = b.reviews ? `${READY_FOR_REVIEW} · ${cardCount(b.items.length)}` : isChiefItem(w) ? waitingAsker(w.title) : w.title;
  const line = b.reviews ? b.items.map((x) => x.card?.id).filter(Boolean).join(", ")
    : [w.card?.id, w.text && snippet(w.text, "", 120)].filter(Boolean).join(" · ");
  return (
    <button type="button" className="wf-row" {...{ [blockAttr]: at }} onClick={() => onStep(at)}>
      <Icon className="icon sm" aria-hidden />
      <span className="wf-row-text"><b>{title}</b>{line && <span className="wf-row-line">{line}</span>}</span>
    </button>
  );
}

/** HT-142: Waiting for you's Teams blocks, in a file of their own (outside the start files). */
const AssignedToYou = lazy(() => import("../teams/AssignedToYou").then((m) => ({ default: m.AssignedToYou })));

/** HT-151: on a phone, what `phone` draws; else `children`, the desktop's block. */
function OnPhone({ phone, children }: { phone: () => ReactNode; children: ReactNode }) {
  return <>{usePhoneLayout() ? phone() : children}</>;
}

/** The section at the end of the main chat; nothing when nothing waits. `step`: the block up and down are at. `list`: the
 *  entries that show (HT-62: not the ones hidden for later), the oldest first; HT-84: the cards to review in it are one
 *  block (waitBlocks). HT-82: `skip`, the asks whose blocks are under the chat's last answer, right above: they keep their
 *  place among the blocks (up and down go to them there) but don't show here again. */
export function WaitingForYou({ list, step, you, onAnswer, onHide, skip, onStep, takes }: {
  list: Waiting[]; step: number; you?: string; onAnswer: (itemId: string, text: string) => Promise<void>; onHide?: (w: Waiting) => void;
  skip?: ReadonlySet<string>; onStep?: (at: number) => void; takes?: WaitingTakes;
}) {
  const blocks = waitBlocks(list).map((b, i) => ({ b, i })).filter(({ b }) => !skip?.has(b.id));
  // HT-142: with Teams on, `takes` are the shared cards assigned to you that wait for your Take (TD30, the chat reads them
  // with useWaitingTakes), first; their blocks load with import(). Nothing waits and none of them: nothing.
  if (blocks.length === 0 && !takes?.length) return null;
  return (
    <section className="waiting-for-you" aria-label="Waiting for you">
      <h3 className="wf-title">Waiting for you</h3>
      {!!takes?.length && <Suspense fallback={null}><AssignedToYou groups={takes} /></Suspense>}
      {blocks.map(({ b, i }) => (onStep && i !== step ? <WaitingRow key={b.id} b={b} at={i} onStep={onStep} />
        : b.reviews
        ? <ReviewBlock key={b.id} items={b.items} at={i} current={i === step} onHide={onHide && (() => b.items.forEach(onHide))} />
        : isChiefItem(b.items[0]!) ? <WaitingAsk key={b.id} w={b.items[0]!} at={i} current={i === step} onAnswer={onAnswer} onHide={onHide} />
        : b.items[0]!.kind === "permission" ? (
          <OnPhone key={b.id} phone={() => <PhonePermission w={b.items[0]!} at={i} current={i === step} />}>
            <Block w={b.items[0]!} at={i} current={i === step} you={you} onHide={onHide} />
          </OnPhone>
        )
        : <Block key={b.id} w={b.items[0]!} at={i} current={i === step} you={you} onHide={onHide} />))}
    </section>
  );
}

/** Above the text box: "3 waiting for you · 1 of 3", up and down; a click on the count goes to the block it is at.
 *  Nothing when nothing waits. HT-62: `count` is all that waits, hidden or not; `shown` the blocks that show, which up and
 *  down step through and "1 of 2" counts; while `hidden` is more than 0, "Show 2 hidden" (`onShowHidden`). */
export function WaitingPill({ count, shown = count, hidden = 0, step, onStep, onShowHidden, folded, onFold }: {
  count: number; shown?: number; hidden?: number; step: number; onStep: (to: number) => void; onShowHidden?: () => void;
  folded?: boolean; onFold?: () => void;
}) {
  if (count === 0) return null;
  return (
    <div className="waiting-pill" role="group" aria-label="Waiting for you">
      <button type="button" className="wf-count" title={!onFold && shown > 0 ? "Go to it in the chat" : undefined} onClick={() => onStep(step)}>{waitingCount(count)}</button>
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
      {onFold && (
        <button type="button" className="btn ghost sm icon-only wf-fold" aria-label={folded ? "Show what waits" : "Fold"} title={folded ? "Show what waits" : "Fold"}
          aria-expanded={!folded} onClick={onFold}>{folded ? <ChevronsUpDown className="icon sm" /> : <Minus className="icon sm" />}</button>
      )}
    </div>
  );
}
