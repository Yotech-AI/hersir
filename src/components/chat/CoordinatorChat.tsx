// HT-48: a project's Coordinator's conversation beside the chat, as a side panel tab named "HT Coordinator" (kind
// coordinator, by the project's key: lib/chatSide's openCoordinatorTab). It opens from the head over the Coordinator's answer
// in the main chat and from Open on its line in the Projects tab.
// - Its own thread's messages and tool rows, as the chat shows them (MessageGroup): the Chief's hand-overs ("From the
//   Chief:"), your messages, its answers with their tool rows and blocks; while it works, what it writes and under it the
//   line the Chief's answer has (HT-61): what it does and for how long ("Thinking · 12 s").
// - A text box: what you write goes to that Coordinator directly (messageCoordinator), and its answer stays in this thread,
//   not in the main chat (HT-45). HT-71: the Chief chat's text box (Composer): + for files or a link, Send and Stop in its
//   bottom row, the @ hint under it, no scroll bar, its own draft by its thread's id (HT-85: the side panel's tab and the
//   project's Coordinator tab show the same thread, so they share it), and the pill with what this Coordinator runs on
//   (setCoordinatorRunsOn; its first choice, Default, puts it back on the coordinators line), under the box on the right
//   (HT-97). While it works, your message goes into its answer, as in the Chief chat (HT-63); what it can't take waits in
//   the queue (ChatQueue).
// - Stop, while it works: it stops its turn (stopChat on its thread).
// - HT-71: the Chief chat's view: a line with the day starts each day, it follows what comes in (HT-60: your scroll up stops
//   it, and Jump to the latest shows), and it has one scroll bar, the conversation's. Waiting for you, its pill, the bar
//   for what the Chief asked and the Coordinators' pill stay the Chief chat's own.
// - HT-188: the background jobs of its own thread, as a quiet row each at the conversation's end, with Stop job (ChatJobs).
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { X } from "lucide-react";
import { messageCoordinator, runsOnDefaults, setCoordinatorRunsOn, stopChat, threadRunsOn } from "../../api";
import { loadChatClis } from "../../lib/chatClis";
import { dayLabel, groupMessages, startsDay } from "../../lib/chat";
import { coordinatorName, useCoordinators } from "../../lib/coordinators";
import { stepTab } from "../../lib/editor";
import { showSideTab, tabKey } from "../../lib/chatSide";
import { clearDraft } from "../../lib/drafts";
import { useData } from "../../lib/useData";
import { usePending } from "../../lib/usePending";
import { useDropZone } from "../../lib/useDropZone";
import type { ChatCli, RunsOn } from "../../types";
import type { EditorHandle } from "../MarkdownEditor";
import { MarkdownView } from "../MarkdownView";
import { MessageGroup, RESUME, endsStopped } from "./ChatMessage";
import { ChatQueue } from "./ChatQueue";
import { ChatJobs } from "./ChatJobs";
import { Composer, coordinatorWords, useFileCheck, type ChatButtons, type ComposerText } from "./Composer";
import { RunsOnPill } from "./RunsOnPill";
import { useChat } from "./useChat";
import { StepWords } from "./StepWords";
import { FOLLOW_NEAR, useFollow } from "./useFollow";
import { JumpToLatest } from "./JumpToLatest";
import { ProjectMark } from "../ProjectMark";
import { useProjectByKey } from "./useChatProject";
import mark from "../../assets/hersir-mark.svg?raw";

const why = (e: unknown) => String(e).replace(/^Error:\s*/, "");

/** The tab in the side panel's header: the project's website icon, 16 px (HT-156), else its colour dot, and "HT
 *  Coordinator". ← and → go to the tab beside it, middle click and × close it. */
export function CoordinatorTab({ projectKey, on, keys, close }: { projectKey: string; on: boolean; keys: string[]; close: () => void }) {
  const key = tabKey({ kind: "coordinator", id: projectKey });
  const name = coordinatorName(projectKey);
  const project = useProjectByKey(projectKey);
  return (
    <div className="ed-tab coordinator-tab" role="tab" data-tab={key} tabIndex={on ? 0 : -1} aria-selected={on} title={`${name}'s conversation`}
      onClick={() => showSideTab(key)}
      onAuxClick={(e) => { if (e.button === 1) { e.preventDefault(); close(); } }}
      onMouseDown={(e) => { if (e.button === 1) e.preventDefault(); }}
      onKeyDown={(e) => {
        if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
        e.preventDefault();
        const next = stepTab(keys, key, e.key === "ArrowRight" ? 1 : -1);
        if (!next) return;
        showSideTab(next);
        (e.currentTarget.parentElement?.querySelector(`[data-tab="${CSS.escape(next)}"], [data-term="${CSS.escape(next.slice(next.indexOf(":") + 1))}"]`) as HTMLElement | null)?.focus();
      }}
      ref={(el) => { if (el && on) el.scrollIntoView({ block: "nearest", inline: "nearest" }); }}>
      <ProjectMark icon={project?.siteIcon} color={project?.color} size={16} />
      <span className="name">{name}</span>
      <button className="x" aria-label={`Close ${name}`} title="Close (middle click)" tabIndex={-1}
        onClick={(e) => { e.stopPropagation(); close(); }}><X className="icon" /></button>
    </div>
  );
}

/** Whether two lines are the same: the same CLI, model and effort. */
const sameLine = (a: RunsOn, b: RunsOn) => a.cli === b.cli && (a.model ?? null) === (b.model ?? null) && (a.effort ?? null) === (b.effort ?? null);

/** The shown Coordinator tab's body: the conversation of the Coordinator of the project with the key `projectKey`. */
export function CoordinatorChatBody({ projectKey }: { projectKey: string }) {
  const list = useCoordinators();
  const c = list?.find((x) => x.key === projectKey) ?? null;
  const threadId = c?.threadId ?? null;
  const { messages, draft, working, queue, error, setWorking, hasEarlier, showEarlier, loadingEarlier, loaded, step } = useChat(threadId);
  const groups = useMemo(() => groupMessages(messages), [messages]);
  const name = coordinatorName(projectKey);
  const box = useRef<ComposerText>(null);
  const editor = useRef<EditorHandle | null>(null);
  // HT-85: the box's draft: its thread's; before its first message (no thread yet) the project's
  const draftKey = threadId ?? `coordinator:${projectKey}`;
  const [busy, setBusy] = useState(false);
  const [sendError, setSendError] = useState<string | null>(null);
  const [fileNote, setFileNote] = useState<string | null>(null);
  const checkAdd = useFileCheck(setFileNote);
  useEffect(() => { setSendError(null); setFileNote(null); }, [projectKey]);
  // The queue goes by itself when the answer is done; after a stopped or failed answer (or a restart) it waits.
  const waiting = queue.filter((q) => !working || q.held);
  // Stop spins until the answer has stopped, Send now until its messages have gone
  const pending: ChatButtons = usePending((k) => k === "stop" ? !working : k === "send" ? waiting.length === 0 : working, threadId);
  const fail = (e: unknown) => setSendError(why(e));

  // at the end it follows what comes in; scrolled up to read, it stays where you are (HT-60: your own scroll up stops it at
  // once, also while the answer streams, and Jump to the latest shows)
  const scroller = useRef<HTMLDivElement>(null);
  const follow = useFollow(scroller);
  useLayoutEffect(() => {
    follow.follow();
    follow.sync();
  }, [messages, draft, working, queue]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { follow.pin(); }, [projectKey]); // eslint-disable-line react-hooks/exhaustive-deps
  // at the end, it stays there while what is in the conversation changes height after the render (cards and blocks that load)
  const content = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = content.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(() => { follow.follow(); follow.sync(); });
    watch.observe(el);
    return () => watch.disconnect();
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // HT-71: the pill under the text box, on the right (HT-97): what this Coordinator's next turn runs on (its
  // conversation's line; before its first message, the coordinators line). A pick gives it its own line; Default puts it
  // back on the coordinators line.
  const [clis, setClis] = useState<ChatCli[] | null>(null);
  useEffect(() => { let alive = true; loadChatClis().then((x) => alive && setClis(x)).catch(() => alive && setClis([])); return () => { alive = false; }; }, []);
  const threadLine = useData(() => (threadId ? threadRunsOn(threadId) : Promise.resolve(null)), [threadId], { counts: false });
  const defaults = useData(() => runsOnDefaults(), [], { counts: false });
  const coordinatorsLine = defaults.data?.coordinators ?? null;
  const runsOn = threadLine.data ?? coordinatorsLine;
  const pickLine = async (r: RunsOn) => {
    if (!c) return;
    await setCoordinatorRunsOn(c.projectId, r);
    threadLine.setData(r);
  };
  const pickDefault = async () => {
    if (!c) return;
    await setCoordinatorRunsOn(c.projectId, null);
    if (coordinatorsLine) threadLine.setData(coordinatorsLine);
  };

  // a project that is archived (or gone) has no Coordinator that takes work: its conversation can't be written in
  const gone = !!list && !c;
  // Files dropped on the conversation go to the message.
  const zone = useRef<HTMLDivElement>(null);
  const dropping = useDropZone(zone, (paths) => { void box.current?.add(paths); }, { on: !!c });

  // `typed`: the text as Enter saw it
  const send = async (typed?: string) => {
    const body = (typed ?? box.current?.text() ?? "").trim();
    const files = box.current?.files() ?? [];
    // HT-23: the picks of the pills for the projects it names
    const picks = box.current?.picks() ?? [];
    if ((!body && files.length === 0) || busy || !c) return;
    // HT-85: the box it was sent from; the conversation may have left the page before the send is done
    const from = draftKey;
    setBusy(true);
    setSendError(null);
    try {
      await messageCoordinator(c.projectId, body, files, ...(picks.length ? [picks] : []));
      // its draft goes, also when the box went meanwhile (and the box empties if it is there again); a send that failed
      // keeps both
      clearDraft(from);
      setFileNote(null);
      if (!working && threadId) setWorking(true);
      follow.pin();
    } catch (e) {
      setSendError(why(e));
    } finally {
      setBusy(false);
    }
  };
  const stop = () => { if (threadId) pending.act("stop", () => stopChat(threadId), fail); };

  const last = groups[groups.length - 1];
  const liveBits = working ? (
    <>
      {draft && <div className="chat-msg agent draft"><MarkdownView md={draft} /><span className="caret" aria-hidden /></div>}
      <div className="chat-working" role="status"><span className="chat-working-mark" aria-hidden="true" dangerouslySetInnerHTML={{ __html: mark }} /><StepWords live={step} /></div>
    </>
  ) : null;

  return (
    <div className={`coord-chat${dropping ? " dropping" : ""}`} aria-label={`${name}'s conversation`} ref={zone}>
      {dropping && <div className="chat-drop" role="status"><span>Drop to add to this message</span></div>}
      <div className="coord-scroll" ref={scroller}
        onScroll={(e) => {
          const s = e.currentTarget;
          if (!follow.onYourScroll(s)) follow.pinned.current = s.scrollHeight - s.scrollTop - s.clientHeight < FOLLOW_NEAR;
          follow.sync();
        }}>
        <div className="coord-col" ref={content}>
          {error && <div className="error-banner" role="alert">{error}</div>}
          {hasEarlier && messages.length > 0 && (
            <div className="chat-earlier">
              <button type="button" className="btn sm" onClick={() => showEarlier()} disabled={loadingEarlier} aria-busy={loadingEarlier || undefined}>
                {loadingEarlier ? "Loading earlier messages…" : "Show earlier messages"}</button>
            </div>
          )}
          {list && (!threadId || (loaded && messages.length === 0)) && !working && (
            <p className="coord-empty t-body">{gone ? `${projectKey} has no Coordinator that takes work now.` : `No messages with ${name} yet.`}</p>
          )}
          {groups.map((g, i) => (
            <div key={g.key} className="chat-row">
              {startsDay(groups, i) && <div className="chat-day">{dayLabel(g.at)}</div>}
              <MessageGroup g={g} live={i === groups.length - 1 && g.side === "agent" ? liveBits : undefined} />
            </div>
          ))}
          {working && last?.side !== "agent" && (
            <MessageGroup g={{ side: "agent", key: "live", at: Date.now(), author: name, items: [] }} live={liveBits} />
          )}
          {threadId && <ChatQueue queue={queue} threadId={threadId} working={working} pending={pending} onError={setSendError} />}
          <ChatJobs threadId={threadId} onError={fail} />
        </div>
      </div>
      {list && (
        <div className="coord-composer">
          {follow.away && <JumpToLatest onJump={follow.jump} />}
          {sendError && <div className="chat-banner bad" role="alert">{sendError}</div>}
          {fileNote && (
            <div className="chat-banner warn" role="alert"><span>{fileNote}</span>
              <button className="btn ghost sm icon-only" aria-label="Close" title="Close" onClick={() => setFileNote(null)}><X className="icon sm" /></button></div>
          )}
          <Composer key={draftKey} box={box} draftKey={draftKey} words={coordinatorWords(name)} autoFocus={false} picks
            onCheck={checkAdd} onNote={setFileNote} onSend={send} onStop={stop}
            onResume={endsStopped(messages) ? () => { void send(RESUME); } : undefined}
            working={working} disabled={gone} busy={busy} pending={pending} editor={editor}
            picker={c && runsOn ? (
              <RunsOnPill who="" name={name} value={runsOn} clis={clis ?? []} onPick={pickLine}
                byDefault={coordinatorsLine ? { line: coordinatorsLine, on: sameLine(runsOn, coordinatorsLine), pick: pickDefault } : undefined} />
            ) : null} />
        </div>
      )}
    </div>
  );
}
