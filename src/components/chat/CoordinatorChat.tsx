// HT-48: a project's Coordinator's conversation beside the chat, as a side panel tab named "HT Coordinator" (kind
// coordinator, by the project's key: lib/chatSide's openCoordinatorTab). It opens from the head over the Coordinator's answer
// in the main chat and from Open on its line in the Projects tab.
// - Its own thread's messages and tool rows, as the chat shows them (MessageGroup): the Chief's hand-overs ("From the
//   Chief:"), your messages, its answers with their tool rows and blocks; while it works, what it writes and under it the
//   line the Chief's answer has (HT-61): what it does and for how long ("Thinking · 12 s").
// - A text box: what you write goes to that Coordinator directly (messageCoordinator), and its answer stays in this thread,
//   not in the main chat (HT-45). While it works, your message waits in its queue and goes when that turn is done.
// - Stop, while it works: it stops its turn (stopChat on its thread).
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ArrowUp, MessagesSquare, Square, X } from "lucide-react";
import { messageCoordinator, stopChat } from "../../api";
import { groupMessages } from "../../lib/chat";
import { coordinatorName, useCoordinators } from "../../lib/coordinators";
import { stepTab } from "../../lib/editor";
import { showSideTab, tabKey } from "../../lib/chatSide";
import { MarkdownEditor, type EditorHandle } from "../MarkdownEditor";
import { MarkdownView } from "../MarkdownView";
import { MessageGroup, UserBubble } from "./ChatMessage";
import { useChat } from "./useChat";
import { StepWords } from "./StepWords";
import { FOLLOW_NEAR, useFollow } from "./useFollow";
import { JumpToLatest } from "./JumpToLatest";
import mark from "../../assets/hersir-mark.svg?raw";

const why = (e: unknown) => String(e).replace(/^Error:\s*/, "");

/** The tab in the side panel's header: the project's colour dot and "HT Coordinator". ← and → go to the tab beside it,
 *  middle click and × close it. */
export function CoordinatorTab({ projectKey, on, keys, close }: { projectKey: string; on: boolean; keys: string[]; close: () => void }) {
  const key = tabKey({ kind: "coordinator", id: projectKey });
  const name = coordinatorName(projectKey);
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
      <MessagesSquare className="icon" />
      <span className="name">{name}</span>
      <button className="x" aria-label={`Close ${name}`} title="Close (middle click)" tabIndex={-1}
        onClick={(e) => { e.stopPropagation(); close(); }}><X className="icon" /></button>
    </div>
  );
}

/** The shown Coordinator tab's body: the conversation of the Coordinator of the project with the key `projectKey`. */
export function CoordinatorChatBody({ projectKey }: { projectKey: string }) {
  const list = useCoordinators();
  const c = list?.find((x) => x.key === projectKey) ?? null;
  const threadId = c?.threadId ?? null;
  const { messages, draft, working, queue, error, setWorking, hasEarlier, showEarlier, loadingEarlier, loaded, step } = useChat(threadId);
  const groups = useMemo(() => groupMessages(messages), [messages]);
  const name = coordinatorName(projectKey);
  const [text, setText] = useState("");
  const editor = useRef<EditorHandle | null>(null);
  const [busy, setBusy] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [sendError, setSendError] = useState<string | null>(null);
  useEffect(() => { if (!working) setStopping(false); }, [working]);
  useEffect(() => { setSendError(null); setText(""); }, [projectKey]);

  // at the end it follows what comes in; scrolled up to read, it stays where you are (HT-60: your own scroll up stops it at
  // once, also while the answer streams, and Jump to the latest shows)
  const scroller = useRef<HTMLDivElement>(null);
  const follow = useFollow(scroller);
  useLayoutEffect(() => {
    follow.follow();
    follow.sync();
  }, [messages, draft, working, queue]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { follow.pin(); }, [projectKey]); // eslint-disable-line react-hooks/exhaustive-deps

  const send = async (typed?: string) => {
    const body = (typed ?? text).trim();
    if (!body || busy || !c) return;
    setBusy(true);
    setSendError(null);
    try {
      await messageCoordinator(c.projectId, body);
      setText("");
      editor.current?.clear();
      if (!working && threadId) setWorking(true);
      follow.pin();
    } catch (e) {
      setSendError(why(e));
    } finally {
      setBusy(false);
    }
  };
  const stop = () => {
    if (!threadId) return;
    setStopping(true);
    setSendError(null);
    stopChat(threadId).catch((e) => { setStopping(false); setSendError(why(e)); });
  };

  const last = groups[groups.length - 1];
  const liveBits = working ? (
    <>
      {draft && <div className="chat-msg agent draft"><MarkdownView md={draft} /><span className="caret" aria-hidden /></div>}
      <div className="chat-working" role="status"><span className="chat-working-mark" aria-hidden="true" dangerouslySetInnerHTML={{ __html: mark }} /><StepWords live={step} /></div>
    </>
  ) : null;
  // a project that is archived (or gone) has no Coordinator that takes work: its conversation can't be written in
  const gone = !!list && !c;

  return (
    <div className="coord-chat" aria-label={`${name}'s conversation`}>
      <div className="coord-scroll" ref={scroller}
        onScroll={(e) => {
          const s = e.currentTarget;
          if (!follow.onYourScroll(s)) follow.pinned.current = s.scrollHeight - s.scrollTop - s.clientHeight < FOLLOW_NEAR;
          follow.sync();
        }}>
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
            <MessageGroup g={g} live={i === groups.length - 1 && g.side === "agent" ? liveBits : undefined} />
          </div>
        ))}
        {working && last?.side !== "agent" && (
          <MessageGroup g={{ side: "agent", key: "live", at: Date.now(), author: name, items: [] }} live={liveBits} />
        )}
        {queue.length > 0 && (
          <div className="chat-queue" aria-label="Queued messages">
            {queue.map((q) => (
              <div key={q.id} className="chat-msg user queued">
                <UserBubble text={q.bodyMd} files={q.files} meta={q.meta} />
                <div className="q-meta"><span>{working && !q.held ? "Queued: goes when this answer is done" : "Waiting: goes with your next message"}</span></div>
              </div>
            ))}
          </div>
        )}
      </div>
      <div className="coord-composer">
        {follow.away && <JumpToLatest onJump={follow.jump} />}
        {sendError && <div className="chat-banner bad" role="alert">{sendError}</div>}
        <div className={`composer-box${gone ? " disabled" : ""}`}>
          <div className="composer-input">
            <MarkdownEditor className="composer-editor" toolbar={false} value={text} onChange={setText} onEnter={(md) => { void send(md); }} disabled={gone}
              pickerUp handle={editor} ariaLabel={`Message ${name}`}
              placeholder={working ? "Queue a message for when this answer is done…" : `Write to ${name}`} />
            {working && (
              <button type="button" className="btn stop-btn" onClick={stop} disabled={stopping} title={`Stop ${name}'s answer`}>
                <Square className="icon sm" />{stopping ? "Stopping…" : "Stop"}</button>
            )}
            {(!working || !!text.trim()) && (
              <button type="button" className="btn primary icon-only composer-send" onClick={() => { void send(); }} disabled={gone || busy || !text.trim() || !c}
                aria-label={working ? "Queue" : "Send"} title={working ? "Queue: it goes when this answer is done (Enter)" : "Send (Enter)"}><ArrowUp className="icon" /></button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
