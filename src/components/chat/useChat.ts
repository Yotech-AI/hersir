// A thread's messages plus what the Team Lead is writing right now, kept live from the backend's events, the messages
// queued while it answers, and the Team Lead's calls that wait for your approval (GA-102).
// GA-420: the messages come in pages (lib/chatPages): a chat opens with its newest 100, showEarlier adds the 100 written
// before the first one it holds, and a change of the chat asks only for the messages after the oldest one that can still
// change. The last 5 chats opened keep theirs outside the page, so going back to one shows them before any answer comes.
// HT-150: in the web app a new session with the same computer keeps what the chat holds, and asks only for what changed
// since (the list and the place you scrolled to stay).
import { useCallback, useEffect, useRef, useState } from "react";
import { chatLive, chatMessagesPage, chatQueue, onChatChanged, onChatEvent, onRowsChanged, pendingActions } from "../../api";
import { whenShown } from "../../lib/windowFocus";
import { applyDraft, withSnapshot, type DraftChange, type LiveDraft } from "../../lib/chat";
import { fromStatus, withStep, type LiveStep } from "../../lib/chatSteps";
import { changesAfter, keepChat, keptChat, mergeAfter, openKept, pageOf, ROUNDS, same, upsert, withEarlier, withNewest, type ChatPages } from "../../lib/chatPages";
import { useWorkspace } from "../../lib/hosts";
import { isWebApp } from "../../lib/webApp";
import type { ChatPage, ChatStatus, PendingAction, QueuedMessage } from "../../types";

/** Every chat turn running right now (any thread), refreshed when one starts or ends. */
export function useChatLive(): ChatStatus[] {
  const [live, setLive] = useState<ChatStatus[]>([]);
  useEffect(() => {
    let alive = true;
    let un: (() => void) | undefined;
    const load = () => { chatLive().then((l) => { if (alive) setLive(l); }).catch(() => {}); };
    load();
    // while the window is hidden, once when it shows again (GA-190)
    const later = whenShown(load);
    onChatChanged(later.run).then((f) => (alive ? (un = f) : f())).catch(() => {});
    return () => { alive = false; un?.(); later.stop(); };
  }, []);
  return live;
}

const EMPTY: LiveDraft = { text: "", seq: 0 };

/** The chat the page shows (`id`, on the window's `workspace`: lib/chatPages) and what it holds of its messages. `loaded`:
 *  its newest page came, or it kept its messages, so no messages is a chat without any (its start shows). */
type View = ChatPages & { id: string | null; workspace: string; loaded: boolean };

/** A chat as it opens: its messages when it kept them, else none until its newest page comes. A new chat (no id) waits for
 *  nothing. */
function opening(id: string | null, workspace: string): View {
  const kept = id === null ? undefined : keptChat(workspace, id);
  return kept ? { ...kept, id, workspace, loaded: true }
    : { messages: [], hasEarlier: false, linkedCards: null, held: null, id, workspace, loaded: id === null };
}

export function useChat(threadId: string | null) {
  // GA-420: the window's workspace (lib/hosts): the kept chats are its own
  const ws = useWorkspace();
  // HT-150: in the web app a new session with the same computer (the phone back online, the computer awake again) keeps
  // what the chat holds; on the desktop a host that is back starts its workspace afresh (App.tsx)
  const web = isWebApp();
  const workspace = web ? `${ws.selected ?? ""}` : `${ws.selected ?? ""}#${ws.epoch}`;
  const [view, setView] = useState<View>(() => opening(threadId, workspace));
  // Another chat: what it kept shows at once, in place of the last chat's messages before this render reaches the screen.
  let shown = view;
  if (view.id !== threadId || view.workspace !== workspace) {
    shown = opening(threadId, workspace);
    setView(shown);
  }
  const [live, setLive] = useState<LiveDraft>(EMPTY);
  const [tool, setTool] = useState<string | null>(null);
  // HT-61: what the answer does now and since when, for the working line (null: not known yet, or no answer)
  const [step, setStep] = useState<LiveStep | null>(null);
  const [working, setWorking] = useState(false);
  const [queue, setQueue] = useState<QueuedMessage[]>([]);
  // GA-102: the calls of the Team Lead's in this chat that wait for your approval, with what each would do.
  const [pending, setPending] = useState<PendingAction[]>([]);
  const [error, setError] = useState<string | null>(null);
  // the chat whose earlier messages are on their way (Show earlier messages)
  const [earlier, setEarlier] = useState<string | null>(null);
  const current = useRef(threadId);
  current.current = threadId;
  const here = useRef(workspace);
  here.current = workspace;
  const latest = useRef(shown);
  latest.current = shown;
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  // The changes to the text being written heard since its last block: a snapshot gets those after it added.
  const heard = useRef<DraftChange[]>([]);

  // What the chat holds now is what it keeps (lib/chatPages), once its newest page came.
  useEffect(() => {
    if (view.id !== null && view.loaded && view.workspace === here.current) {
      keepChat(view.workspace, view.id, { messages: view.messages, hasEarlier: view.hasEarlier, linkedCards: view.linkedCards, held: view.held });
    }
  }, [view]);

  /** Changes what chat `id` holds, while the page still shows it on the same workspace. */
  const update = useCallback((id: string, at: string, change: (v: View) => View) => {
    setView((v) => (v.id === id && v.workspace === at ? change(v) : v));
  }, []);

  const reloadPending = useCallback(() => {
    const id = current.current;
    if (!id) { setPending([]); return; }
    pendingActions(id).then((p) => { if (current.current === id) setPending(p); }).catch(() => {});
  }, []);

  // One change of a chat is asked at a time; a change heard meanwhile asks again once it is done.
  const asking = useRef<{ id: string; again: boolean } | null>(null);
  /** The chat's messages: its newest page when it holds none yet (or its first one held can still change), else those
   *  after the oldest one that can still change (lib/chatPages' changesAfter), each in place of the one with its id or
   *  added at the end, from the last one again while there are more. The cards it links and its holds come with them. */
  const refresh = useCallback((id: string) => {
    const busy = asking.current;
    if (busy && busy.id === id) { busy.again = true; return; }
    const job = { id, again: false };
    asking.current = job;
    const at = here.current;
    const still = () => alive.current && current.current === id && here.current === at;
    const ask = async () => {
      const held = latest.current;
      let after = held.id === id && held.loaded ? changesAfter(held.messages) : null;
      for (let round = 1; ; round++) {
        let page: ChatPage;
        try {
          page = pageOf(await chatMessagesPage(id, after ? { after } : {}));
        } catch (e) {
          // the message it was asked from is gone: the newest page, as on opening
          if (!after || !still()) throw e;
          after = null;
          continue;
        }
        if (!still()) return;
        const from = after;
        update(id, at, (v) => {
          const whole = { linkedCards: same(v.linkedCards, page.linkedCards), held: same(v.held, page.held) };
          if (!from) return { ...v, messages: withNewest(v.messages, page), hasEarlier: page.hasEarlier, ...whole, loaded: true };
          const messages = mergeAfter(v.messages, from, page.messages);
          // nothing changed: the chat doesn't draw again
          return messages === v.messages && whole.linkedCards === v.linkedCards && whole.held === v.held ? v : { ...v, messages, ...whole };
        });
        setError(null);
        const last = page.messages[page.messages.length - 1];
        if (!from || !page.hasLater || !last) return;
        // more were written since than one answer holds: on from the last one, or after ROUNDS of them the newest page
        after = round < ROUNDS ? last.id : null;
      }
    };
    ask().catch((e) => { if (still()) setError(String(e)); }).finally(() => {
      if (asking.current !== job) return;
      asking.current = null;
      if (job.again && still()) refresh(id);
    });
  }, [update]);

  /** Show earlier messages: the page written just before the first message the chat holds goes above it. `limit`: how many
   *  (100 when not given, at most 500), more when the chat looks for a message further up (HT-28, a search hit). */
  const asked = useRef<string | null>(null);
  const showEarlier = useCallback((limit?: number) => {
    const v = latest.current, id = v.id, at = v.workspace, first = v.messages[0];
    if (!id || !v.loaded || !v.hasEarlier || !first || asked.current === id) return;
    asked.current = id;
    setEarlier(id);
    chatMessagesPage(id, limit ? { before: first.id, limit } : { before: first.id }).then((answer) => {
      const page = pageOf(answer);
      // the chat opened anew meanwhile (its newest page in place of what it held): this page may not fit above it
      update(id, at, (now) => (now.messages[0]?.id === first.id ? { ...now, messages: withEarlier(now.messages, page), hasEarlier: page.hasEarlier } : now));
    }).catch((e) => { if (alive.current && current.current === id) setError(String(e)); }).finally(() => {
      if (asked.current !== id) return;
      asked.current = null;
      setEarlier(null);
    });
  }, [update]);

  const reload = useCallback(() => {
    const id = current.current;
    if (!id) { setWorking(false); setLive(EMPTY); setTool(null); setStep(null); setQueue([]); setPending([]); return; }
    reloadPending();
    refresh(id);
    chatQueue(id).then((q) => { if (current.current === id) setQueue(q); }).catch(() => {});
    chatLive().then((l) => {
      if (current.current !== id) return;
      const mine = l.find((x) => x.threadId === id);
      setWorking(!!mine);
      setTool(mine?.tool ?? null);
      setStep((cur) => fromStatus(cur, mine));
      setLive((d) => {
        if (!mine) return { text: "", seq: d.seq };
        // Words that arrived while this was asked for are in `heard`, not in the snapshot: keep them.
        const joined = withSnapshot({ text: mine.draft, seq: mine.seq }, heard.current);
        return joined.seq >= d.seq ? joined : d;
      });
    }).catch(() => {});
  }, [reloadPending, refresh]);

  // A chat opened: the last one opened of those that keep their messages (the others' of another workspace go), and what
  // changed in it since asked.
  useEffect(() => { heard.current = []; setLive(EMPTY); setStep(null); openKept(workspace, threadId); reload(); }, [threadId, workspace, reload]);
  // HT-150: the web app's new session with the same computer: what changed since, by message id (the list stays)
  const epoch = useRef(ws.epoch);
  useEffect(() => {
    if (epoch.current === ws.epoch) return;
    epoch.current = ws.epoch;
    if (web) reload();
  }, [ws.epoch, web, reload]);

  useEffect(() => {
    let alive = true;
    const uns: (() => void)[] = [];
    onChatEvent((e) => {
      if (e.threadId !== current.current) return;
      if (e.kind === "delta" || e.kind === "block") {
        const c: DraftChange = e.kind === "delta" ? { kind: "delta", text: e.text, seq: e.seq } : { kind: "block", seq: e.seq };
        if (c.kind === "block") heard.current = [c];
        else heard.current.push(c);
        setLive((d) => applyDraft(d, c));
      }
      else if (e.kind === "tool") setTool(e.name);
      else if (e.kind === "step") setStep((cur) => withStep(cur, e));
      else if (e.kind === "message") {
        setView((v) => (v.id === e.threadId ? { ...v, messages: upsert(v.messages, e.message) } : v));
        if (e.message.role === "tool" && e.message.tool && "result" in e.message.tool) setTool(null);
        if (e.message.role === "user") setWorking(true);
      }
      // HT-63: back in the queue, which the reload after it shows
      else if (e.kind === "removed") setView((v) => (v.id === e.threadId ? { ...v, messages: v.messages.filter((m) => m.id !== e.id) } : v));
    }).then((f) => (alive ? uns.push(f) : f())).catch(() => {});
    // while the window is hidden, these reloads wait until it shows again (GA-190)
    const again = whenShown(reload), pendingAgain = whenShown(reloadPending);
    onChatChanged(again.run).then((f) => (alive ? uns.push(f) : f())).catch(() => {});
    // A call was kept for you, approved or discarded (in this chat or another).
    onRowsChanged((table) => { if (table === "pending_actions") pendingAgain.run(); }).then((f) => (alive ? uns.push(f) : f())).catch(() => {});
    return () => { alive = false; uns.forEach((u) => u()); again.stop(); pendingAgain.stop(); };
  }, [reload, reloadPending]);

  return {
    messages: shown.messages, draft: live.text, tool, working, queue, pending, error, setWorking, reload,
    // HT-61: what the answer does now, for the working line
    step,
    // GA-420: the chat has messages before the first one shown; Show earlier messages; while they are on their way
    hasEarlier: shown.hasEarlier, showEarlier, loadingEarlier: earlier !== null && earlier === threadId,
    // GA-420: from the last answer, for the whole chat (null until it came): the cards the Chief's messages link, and the
    // calls that put cards on hold
    linkedCards: shown.linkedCards, held: shown.held,
    // GA-420: its newest messages came (or it kept them): before that, no messages isn't an empty chat
    loaded: shown.loaded,
  };
}
