// The conversation in one thread, the live answer, the messages queued meanwhile, and the composer. A line with the day starts
// each day (HT-9). An earlier chat is there to read: it says so above the conversation, and has no composer. The composer is
// one box, taller while empty like Claude's (HT-53): a Markdown editor without a toolbar (@ links an item) across its width,
// and under the text a row with + (add files, or link an item; a drop on the Chat page adds files too, and so does an image
// pasted into the text) on the left and Send, or Stop and Send while the Chief answers (HT-63: the message goes into that
// answer), on the right. Under the box a quiet
// row with the tips and Runs on (the coding CLI the chat's answers run on).
// HT-12: at the end of the chat you write in, everything that waits for you under "Waiting for you", and above the text box
// the pill with their count and up and down (components/chat/WaitingForYou.tsx). HT-62: a block hidden for later leaves the
// end of the chat and still counts in the pill, which shows them again; an address with its item shows that one again.
// HT-152: on a phone no pill and no Hide for later: Waiting for you is a place of its own there, with its count in the
// Places bar (components/phone/PhoneWaiting.tsx); the blocks stay at the chat's end, where they were asked.
// HT-39: while the Chief answers, under the last message Hersir's mark and a quiet line, with no pulse. HT-61: the line says what
// the Chief does and for how long ("Thinking · 12 s"), and once it had more than one step the whole answer's time (StepWords).
// HT-55: a Coordinator at work on what the Chief handed on has no line here (it made the Chief look stuck): its answer comes in
// by itself when it is done (HT-45), its own conversation shows it working, and so do the side panel and the status bar.
// HT-188: an answer that is done looks done, also while a command it started goes on in the background: that job has a row of its
// own at the end of the conversation (ChatJobs), not a working line.
// HT-85: what you type in the box, and the files you add, stay there until you send them: also on another page and after a
// restart (the box's draft, lib/drafts.ts).
// HT-71: the box (Composer.tsx) and the queue (ChatQueue.tsx) are components of their own, which a Coordinator's
// conversation (CoordinatorChat.tsx) uses too.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Square, X } from "lucide-react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { answerChatOn, sendChat, setAgentStatus, setChiefRunsOn, setCoordinatorsRunsOn, stopChat, threadRunsOn, coordinatorsRunsOn } from "../../api";
import { loadChatClis } from "../../lib/chatClis";
import { go, href } from "../../router";
import { dayLabel, editedOf, editedText, fromClaudeDesktop, groupMessages, PHONE_SUGGESTIONS, replyQuote, startsDay, SUGGESTIONS, timeOfDay, turnIn, turnsOf, type Group } from "../../lib/chat";
import { chatSideKey, setChatCards } from "../../lib/chatSide";
import { chatCards, chatHolds } from "../../lib/chatPages";
import { clearDraft } from "../../lib/drafts";
import { addPaths } from "../../lib/files";
import { CLAUDE_CODE } from "../../lib/clis";
import { useData } from "../../lib/useData";
import { heldCards, onItsHold, placeHeld, placePending } from "../../lib/pending";
import { usePending } from "../../lib/usePending";
import { useDropZone } from "../../lib/useDropZone";
import type { ChatCli, ChatMessage, ChatThread as Thread, Member, RunsOn } from "../../types";
import { MarkdownView } from "../MarkdownView";
import type { EditorHandle } from "../MarkdownEditor";
import { MessageActions, MessageGroup, OutgoingMessage, RESUME, endsStopped } from "./ChatMessage";
import { TurnMap } from "./TurnMap";
import { PendingActions } from "./PendingActions";
import { RunsOnPanel } from "./RunsOnPanel";
import { useHeldCards } from "./useHeldCards";
import { Answering } from "./Answering";
import { answeringItem, blockAttr, blockOf, cornerWidth, fromCoordinator, holdsAnswer, isChiefItem, nextStep, shownOf, useHiddenWaits, useWaitingItems, useWaitingRead, waitBlocks } from "../../lib/waiting";
import { WaitingAsk, WaitingForYou, WaitingPill, WaitingSheet } from "./WaitingForYou";
import { useWaitingTakes } from "../../lib/useTeams";
import { AskContext, type AskPlaces } from "./AskBlock";
import { FOCUS_BOX_EVENT, lastAnswerAsks } from "../../lib/asks";
import { Avatar } from "../Avatar";
import { BusyButton } from "../BusyButton";
import { useChat } from "./useChat";
import { StepWords } from "./StepWords";
import { FOLLOW_NEAR, useFollow } from "./useFollow";
import { JumpToLatest } from "./JumpToLatest";
import { SHOW_MESSAGE_EVENT } from "../../lib/palette";
import { useWorkspace } from "../../lib/hosts";
import { onNewSession } from "../../lib/session";
import { usePhoneLayout } from "../phone/usePhone";
import { isWebApp } from "../../lib/webApp";
import { answerWords, chiefWords, Composer, useFileCheck, type ChatButtons, type ComposerText } from "./Composer";
import { ChatQueue } from "./ChatQueue";
import { ChatJobs } from "./ChatJobs";
import { StatusDot } from "../../web/StatusDot";
import { addWaiting, dropWaiting, lostConnection, useKeptChat, type WaitingMessage } from "../phone/outbox";
import mark from "../../assets/hersir-mark.svg?raw";

/** GA-420: scrolled up to within this many pixels of the top, a long chat's earlier messages come, as with Show earlier
 *  messages. */
const EARLIER_AT = 300;

/** GA-420: what is in sight while a long chat's earlier messages are on their way: the chat's first message then
 *  (`first`); the group at the top of the view, by a message of its (`id`: its key, its first message; with `end`, its
 *  last); and how far the view's top is below that group's top (with `end`, its end; below 0: above it). `waited`: they
 *  were seen on their way. `trimmed`: they are in, and the line with the day went out of the first group's height (HT-9). */
type Sight = { first: string; id: string; from: number; end: boolean; waited: boolean; trimmed?: boolean };

/** HT-28: how many earlier messages a page holds while the chat looks for a search hit's message (the most it can). */
const LOOK_PAGE = 500;

/** HT-149: a message sent from the phone, which the chat shows at once, before the computer has it: its text and files;
 *  `stored` once the computer said it has it (its Sending… line goes); `queued`, sent while the Chief answered, so it shows
 *  where the queue does; `seen`, the ids of your messages and the queue's when it was sent: the first new one is the one it
 *  became, which takes its place. HT-150: `exact`, a message that waited on the phone: the one it became has its text,
 *  since what was written elsewhere meanwhile comes in at the same time. */
type Outgoing = { key: string; text: string; files: string[]; stored: boolean; queued: boolean; seen: ReadonlySet<string>; exact?: boolean };

/** HT-149: the line under a message on its way, until the computer has it. */
export const SENDING = "Sending…";

/** HT-150 (design/pwa-2/README.md, C6 and C7): what a message written now waits for on the phone: the phone's network
 *  (`connection`), or the computer, asleep or connecting (`computer`). */
export type WaitsFor = "connection" | "computer";
/** HT-150 (C6): the line under a message written while the phone is offline, before its Cancel. */
export const WAITS_FOR_CONNECTION = "Waits for the connection";
/** HT-150 (C7): the line under a message written while the computer sleeps: "Waits for PC". */
export const waitsForHost = (host: string) => `Waits for ${host}`;

/** How tall the line with the day is, with the room under it (components.css .chat-day). */
const DAY_LINE = 36;

/** About how tall a group of messages draws, before it is measured: a line per 90 characters of each message, and the
 *  room under the group; under an answer also its row with Copy and the time (HT-39: no header any more). */
function groupHeight(g: Group): number {
  if (g.side === "system") return 52;
  return g.items.reduce((h, m) => h + 30 + 22 * Math.ceil(Math.max(1, (m.bodyMd ?? "").length) / 90), g.side === "agent" ? 46 : 18);
}

/** HT-60: when following put the view at the end before a group grew, the virtualizer (@tanstack/virtual-core 3.17)
 *  keeps the scroll correction the end cut short (`_clampedAdjustment`) and makes it on its next measure. After a scroll
 *  up of yours that correction would put the view back at the end, so it goes when you scroll up. */
function forgetCorrection(v: object) {
  if ("_clampedAdjustment" in v) (v as { _clampedAdjustment: unknown })._clampedAdjustment = null;
}

/** `youId`: you, for the folder picker of Open in terminal under the Chief's messages (GA-279). `threadId` null and
 *  `onCreated`: the phone's New chat, and where it goes once its first message is sent (GA-398). `item`: what the Chief asked
 *  that the address names (#/chat?item=<id>, HT-7): while it waits, the next message answers it. HT-9: `readOnly`, an earlier
 *  chat: it says so, with the way back, and has no text box; what waits for your OK there still can be approved. `earlier`:
 *  there are earlier chats, so a link to them is above the first message. HT-28: `at`, a message the address names (a search
 *  hit, #/chat?at=<id>): the chat opens at it, loading the messages before the ones shown until it is among them, and marks
 *  it while the address names it. */
export function ChatThread({ threadId, agent, youId, onCreated, item, at: shownAt, readOnly = false, earlier: older = false, waitsFor = null }: {
  threadId: string | null; thread?: Thread; agent: Member; youId?: string; onCreated?: (id: string) => void; item?: string; at?: string;
  readOnly?: boolean; earlier?: boolean; waitsFor?: WaitsFor | null;
}) {
  const { messages, draft, tool, working, queue, error, setWorking, pending: calls, hasEarlier, showEarlier, loadingEarlier, linkedCards: linked,
    held: holds, loaded, step } = useChat(threadId);
  // GA-102: the Team Lead's calls that wait for your approval in this chat, each under the answer that tried it.
  const waitingCalls = useMemo(() => (calls ?? []).filter((a) => a.threadId === threadId), [calls, threadId]);
  // GA-312: the cards this chat's answers put on the waiting-for-OK hold, and of those, the ones on it now (kept live).
  // GA-420: of the whole chat, also before the messages shown (useChat's `held`), and those held since.
  const held = useMemo(() => heldCards(chatHolds(holds ?? null, messages)), [holds, messages]);
  const heldNow = useHeldCards(useMemo(() => held.map((c) => c.id), [held]));
  // HT-12: everything that waits for you, at the end of the chat you write in (not an earlier one)
  const { list: waitingList, read: waitingRead } = useWaitingRead(!readOnly && !!threadId);
  const waits = readOnly || !threadId ? [] : waitingList ?? [];
  // HT-62: the blocks hidden for later still wait and count in the pill; the others show, and up and down go through those.
  // Hidden ones are dropped only after a read that succeeded, and per workspace (another computer's has its own items).
  const ws = useWorkspace();
  const hiding = useHiddenWaits(readOnly || !threadId ? null : waitingRead, ws.remote ? ws.shown?.id ?? null : null);
  // HT-84: the cards to review are one block, which shows while any of them isn't hidden; up and down step to it once.
  // HT-152: on a phone nothing is hidden: it has no pill to show them again, and Waiting for you is a place of its own there.
  const phone = usePhoneLayout();
  const shownWaits = useMemo(() => (phone ? waits : shownOf(waits, hiding.hidden)), [phone, waits, hiding.hidden]);
  // HT-142: with Teams on, the shared cards assigned to you that wait for your Take, at the top of Waiting for you
  const takes = useWaitingTakes();
  // The sheet above the text box (Claude's) holds the oldest ask of the Chief's or a Coordinator's that waits; in the chat
  // and under Waiting for you it is one line, or nothing. Not while the bar above the text box says what the next message
  // answers (`answering`, HT-7): that ask is answered there. Not on a phone, whose asks are its own blocks (HT-151).
  const sheetAsks = useMemo(() => (phone ? [] : shownWaits.filter(isChiefItem)), [phone, shownWaits]);
  // HT-7: what the next message answers. Once it has its answer (from here or another device) or is dismissed, it is gone.
  // HT-45: or what a project's Coordinator asked in its own thread, which Waiting for you lists here: the answer goes there.
  // What the Chief asked is known in the chat you write in too, so a ready answer to a Coordinator's question below isn't
  // taken for this chat's answer starting.
  const asked = useWaitingItems(!!item || (!readOnly && !!threadId));
  const answering = answeringItem(item, threadId, asked, readOnly ? null : waitingList);
  // HT-17: before any ask, what an answer asks before a tool runs: the answer waits on it ("Waiting for your OK below")
  const sheetTool = useMemo(() => (phone ? undefined : shownWaits.find(holdsAnswer)), [phone, shownWaits]);
  const sheetAsk = answering || sheetTool ? undefined : sheetAsks[0];
  const sheetItem = sheetTool ?? sheetAsk;
  // what the pill counts and steps through, and Waiting for you lists: what waits and shows, but the sheet's
  const listedWaits = useMemo(() => (sheetItem ? shownWaits.filter((w) => w.id !== sheetItem.id) : shownWaits), [shownWaits, sheetItem]);
  // what the next message answers: the address's ask, else the sheet's (T3 Code's: your own answer goes in the text box)
  const replyTo = answering ? { id: answering.id, coordinator: !!answering.coordinator }
    : sheetAsk ? { id: sheetAsk.id, coordinator: fromCoordinator(sheetAsk.id, asked) } : null;
  const chief = chiefWords(ws.remote && ws.shown ? ` on ${ws.shown.name}` : "");
  const boxWords = sheetAsk ? answerWords(chief) : chief;
  const waitBlockList = useMemo(() => waitBlocks(listedWaits), [listedWaits]);
  // what the pill counts: all that waits, hidden or not, but the sheet's
  const pillCount = waits.length - (sheetItem ? 1 : 0);
  // the message the chat opens at: a search hit's (HT-28), else what the Chief asked (HT-7); a Coordinator's question was
  // asked in its own thread, so the chat opens at its end, where Waiting for you is
  const target = shownAt ?? (answering && !answering.coordinator ? answering.id : null);
  const box = useRef<ComposerText>(null);
  // HT-85: the box's draft: this chat's, or before its first message the workspace's (another computer's keeps its own)
  const draftKey = threadId ?? `new:${ws.shown?.id ?? ""}`;
  // HT-149: the box on screen now, so a send that failed puts its text back only in the box it came from
  const boxKey = useRef(draftKey);
  boxKey.current = draftKey;
  const [fileNote, setFileNote] = useState<string | null>(null);
  const editor = useRef<EditorHandle | null>(null);
  const zone = useRef<HTMLElement>(null);
  const [busy, setBusy] = useState(false);
  const [sendError, setSendError] = useState<string | null>(null);
  const [clis, setClis] = useState<ChatCli[] | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  // HT-60: whether the chat follows its end, and your own scroll told apart from Hersir's. When you scroll up, the list
  // forgets a correction it still waits to make (below: `virt`, declared further down, is there by the time you scroll).
  const follow = useFollow(scroller, () => forgetCorrection(virt));
  const pinned = follow.pinned;
  // HT-82: the chat's last message, asked in, that an address names (#/chat?item=<id>): it stays in view while what is under
  // it (Waiting for you, the bar above the box) grows, until you scroll, send or go to a block. Null: none.
  const keptAt = useRef<string | null>(null);
  // HT-157: on the phone, a follow that stopped short of the scroll's end so the newest message stayed on screen. Waiting for
  // you sits under the messages; once the keyboard shortens the conversation, that block can fill the view. The message's
  // own answer is not such a block: Approve and Discard are in it, and the view must not scroll up over them.
  const stickMessage = useRef(false);
  const phoneOn = useRef(false);
  phoneOn.current = phone;
  // HT-39: the conversation's height at the last scroll, follow or resize seen (-1: none yet). A scroll that comes with
  // another height is the page's (a group measured, the box clamping), not yours: at the end, the chat stays there.
  const seen = useRef(-1);
  const paused = agent.status !== "active";
  // Jeffrey's boss (2026-12-21): on a computer what waits floats in the chat's bottom right corner instead of at its end, so
  // the chat stays in sight: the pill on top, a row per block, the block up and down are at open. It is as wide as the room
  // beside the chat's column, and starts folded to the pill when that is too little (cornerWidth), and while the sheet holds
  // what an answer asks before a tool runs, so one thing with buttons is in front; the pill's last button folds and unfolds it.
  const corner = !phone;
  const [fold, setFold] = useState<boolean | null>(null);
  // its width (null: too little room) and the height the conversation leaves it, so its top stays in the window; null: not measured
  const [room, setRoom] = useState<{ width: number | null; max: number } | null>(null);
  // HT-142: with only shared cards to take it doesn't fold: the pill, which unfolds it, shows nothing then
  const folded = pillCount > 0 && (fold ?? (room?.width === null || !!sheetTool));
  // a new one in the sheet folds it again, and once it is gone it is as before
  useEffect(() => { setFold(null); }, [sheetTool?.id]);
  // HT-12: the block of Waiting for you that up and down above the text box are at
  const [waitStep, setWaitStep] = useState(0);
  const waitAt = Math.min(waitStep, Math.max(0, waitBlockList.length - 1));
  // HT-152: the block the pill is at has the accent's line; a phone has no pill, so none has it there
  const pillAt = phone ? -1 : waitAt;
  const toWaiting = (to: number) => {
    const at = nextStep(to, 0, waitBlockList.length);
    setWaitStep(at);
    setFold(false);
    const find = () => zone.current?.querySelector<HTMLElement>(`[${blockAttr}="${at}"]`);
    const scroll = (b: HTMLElement | null | undefined) => { if (b && typeof b.scrollIntoView === "function") b.scrollIntoView({ block: "nearest", behavior: "smooth" }); };
    keptAt.current = null;
    stickMessage.current = false;
    // in the corner the block opens in its row's place (or once the corner unfolds) at the next render, and only the corner
    // scrolls, to the whole of it: the chat goes on following its end
    if (corner && !skipAsks.has(waitBlockList[at]?.id ?? "")) { requestAnimationFrame(() => scroll(find())); return; }
    const block = find();
    if (!block) {
      // HT-82: an ask under the chat's last answer, which isn't drawn while the view is far above it: there first
      if (!skipAsks.has(waitBlockList[at]?.id ?? "") || groups.length === 0) return;
      follow.unpin();
      virt.scrollToIndex(groups.length - 1, { align: "start" });
      requestAnimationFrame(() => { const b = find(); if (b && typeof b.scrollIntoView === "function") b.scrollIntoView({ block: "nearest" }); });
      return;
    }
    follow.unpin();
    scroll(block);
  };
  // HT-62: the block to scroll to once it shows again (Show 2 hidden: the first of them; an address naming a hidden item)
  const [reveal, setReveal] = useState<string | null>(null);
  const showHidden = () => {
    const ids = hiding.show();
    const first = waits.find((w) => ids.includes(w.id));
    if (first) setReveal(first.id);
  };

  // HT-149: on the phone, the messages sent that the chat shows before the computer has them (Outgoing)
  const [outbox, setOutbox] = useState<Outgoing[]>([]);
  const outSeq = useRef(0);
  useEffect(() => { setOutbox([]); }, [threadId]);
  // the message one became is in the chat (or its queue): it takes the place of the one on its way, in the same render
  useLayoutEffect(() => {
    if (outbox.length === 0) return;
    const now = [...messages.filter((m) => m.role === "user").map((m) => ({ id: m.id, text: m.bodyMd ?? "" })),
      ...queue.map((q) => ({ id: q.id, text: q.bodyMd }))];
    const taken = new Set<string>();
    const left = outbox.filter((o) => {
      const it = now.find((x) => !o.seen.has(x.id) && !taken.has(x.id) && (!o.exact || x.text.trim() === o.text.trim()))?.id;
      if (it) taken.add(it);
      return !it;
    });
    if (left.length !== outbox.length) setOutbox(left);
  }, [messages, queue, outbox]);

  // HT-150 (C6, C7): on the phone, the messages written while the phone was offline or the computer slept wait on the phone
  // (components/phone/outbox.ts, so a reload keeps them), after the conversation, in the order written
  const host = ws.shown?.id ?? ws.selected ?? "";
  const kept = useKeptChat(phone && threadId && !readOnly ? host : null);
  const waitingHere = useMemo(() => (kept?.waiting ?? []).filter((w) => w.thread === threadId), [kept, threadId]);
  // those on their way now show as HT-149's, with Sending…
  const shownWaiting = useMemo(() => waitingHere.filter((w) => !outbox.some((o) => o.key === w.key)), [waitingHere, outbox]);
  // Each time the phone and the computer are back: the messages that waited go, one at a time in the order written, once
  // the chat's newest messages are in (the one each became then takes its place). One that couldn't go stops the others
  // until the next time they are back.
  const back = useRef(0);
  const wasWaiting = useRef(waitsFor);
  if (wasWaiting.current !== waitsFor) {
    if (wasWaiting.current && !waitsFor) back.current++;
    wasWaiting.current = waitsFor;
  }
  const failedAt = useRef(-1);
  const flushing = useRef(false);
  // counts the messages that went or couldn't, so the next one is looked at once the last is done
  const [flushed, setFlushed] = useState(0);
  useEffect(() => {
    if (!phone || waitsFor || !threadId || !loaded || flushing.current || failedAt.current === back.current) return;
    const w = waitingHere[0];
    if (!w) return;
    flushing.current = true;
    void goWaiting(w).finally(() => { flushing.current = false; setFlushed((n) => n + 1); });
  }, [phone, waitsFor, threadId, loaded, waitingHere, flushed]); // eslint-disable-line react-hooks/exhaustive-deps

  // The CLIs are asked once per chat page: finding their programs asks your login shell. HT-150: in the web app again at a
  // new session with the computer, for the chat stays drawn then; one asked while it connected was refused.
  useEffect(() => {
    let alive = true;
    const ask = () => { loadChatClis().then((c) => alive && setClis(c)).catch(() => alive && setClis((was) => was ?? [])); };
    ask();
    const stop = isWebApp() ? onNewSession(ask) : null;
    return () => { alive = false; stop?.(); };
  }, []);
  useEffect(() => { setSendError(null); setEditing(null); }, [threadId]);
  // another chat opens at its end: before the layout effect below that opens it at a message instead (HT-7, HT-28), so
  // that one decides (HT-39: at the end, a resize keeps the chat there)
  useLayoutEffect(() => { follow.pin(); }, [threadId]); // eslint-disable-line react-hooks/exhaustive-deps
  // Follow the answer while you are at the bottom; leave the view alone when you scrolled up to read.
  useLayoutEffect(() => {
    const s = scroller.current;
    if (!s) return;
    followEnd();
    keepInView();
    seen.current = s.scrollHeight;
    follow.sync();
  }, [messages, draft, working, tool, queue, waitingCalls.length, heldNow.size, shownWaits.length, outbox, shownWaiting.length, takes.length]);
  // HT-82: the message an address names (`keptAt`) stays in view: when its top went above the view or below it, the view
  // puts it at the top, with the room the column has above its first message, and stops following the end.
  // (the resize watcher below keeps the first render's function: what it reads is in refs)
  function keepInView() {
    const s = scroller.current, id = keptAt.current;
    if (!s || !id || typeof s.getBoundingClientRect !== "function") return;
    const at = groupsNow.current.findIndex((g) => g.items.some((m) => m.id === id));
    if (at < 0) return;
    const v = s.getBoundingClientRect();
    if (v.height <= 0) return; // not laid out (hidden, or a test's DOM)
    const row = s.querySelector<HTMLElement>(`.chat-row[data-index="${at}"]`);
    follow.unpin();
    if (!row) { virtNow.current?.scrollToIndex(at, { align: "start" }); return; }
    const r = row.getBoundingClientRect();
    // its top in view: at the end the chat still follows it
    if (r.top >= v.top && r.top < v.bottom - 40) { if (s.scrollHeight - s.scrollTop - s.clientHeight < FOLLOW_NEAR) follow.pin(); return; }
    s.scrollTop = Math.max(0, s.scrollTop + r.top - v.top - 24);
  }
  // GA-398, HT-157: at the end while following. On the phone, Waiting for you sits under the newest message. Once the keyboard
  // shortens the conversation, that block can fill the view and the message sits above it: the view then stops with the
  // message's bottom on the view's bottom, so the message stays on screen. Approve and Discard are in that message, so this
  // does not scroll up to an earlier line over them, and it does not move the view at all when nothing under the message is
  // a block (the column's padding and the message's own margin, about 28px). The scroll is marked (`stickMessage`) so the
  // scroll handler doesn't take it for you leaving the end, and it is set in one go: jumping to the end first would cover
  // the buttons while a tap is landing. What it reads is in refs, so a watcher from the first render still sees the phone.
  function followEnd() {
    const s = scroller.current;
    if (!s || !follow.pinned.current || follow.yours()) return;
    const viewOk = phoneOn.current && typeof s.getBoundingClientRect === "function";
    const atEnd = () => {
      stickMessage.current = false;
      if (Math.abs(s.scrollHeight - s.scrollTop - s.clientHeight) >= 1) s.scrollTop = s.scrollHeight;
    };
    if (!viewOk) { atEnd(); return; }
    const view = s.getBoundingClientRect();
    const last = s.querySelectorAll<HTMLElement>(".chat-group");
    // HT-188: the background jobs' rows, right under it, stay in sight with it
    const group = s.querySelectorAll<HTMLElement>(".chat-jobs")[0] ?? last[last.length - 1];
    if (view.height <= 0 || !group || typeof group.getBoundingClientRect !== "function") { atEnd(); return; }
    const box = group.getBoundingClientRect();
    if (box.height <= 0) { atEnd(); return; }
    // Content under the newest message's border: its margin, the column's padding, and any Waiting for you.
    const under = s.scrollHeight - (s.scrollTop + (box.bottom - view.top));
    const trail = under > 40;
    const target = trail ? Math.max(0, Math.min(s.scrollHeight, s.scrollTop + (box.bottom - view.bottom))) : s.scrollHeight;
    const stick = trail && s.scrollHeight - target > 1;
    if (Math.abs(s.scrollTop - target) < 1 && stickMessage.current === stick) return;
    stickMessage.current = stick;
    s.scrollTop = target;
  }
  // HT-39: at the end, it stays there while what is in the chat changes height after the render, as groups are measured
  // (the answer's row with Copy and the time, the cards and blocks that load).
  const content = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const s = scroller.current, c = content.current;
    if (!s || !c || typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(() => {
      followEnd();
      keepInView();
      seen.current = s.scrollHeight;
      follow.sync();
    });
    watch.observe(c);
    return () => watch.disconnect();
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  // whether the corner has room beside the chat's column, and how tall it may be: as the window and the box's part change
  useEffect(() => {
    const z = zone.current, c = content.current, s = scroller.current;
    if (!corner || !z || !c || !s || typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(() => setRoom({ width: cornerWidth(z.clientWidth, c.offsetWidth), max: s.clientHeight - 16 }));
    watch.observe(z);
    watch.observe(s);
    return () => watch.disconnect();
  }, [corner]);
  // GA-398: on the phone the conversation gets shorter when the keyboard comes up. The newest message stays on screen
  // (followEnd) when Waiting for you would otherwise fill the view. Approve and Discard, in the message, stay reachable.
  useEffect(() => {
    const s = scroller.current;
    if (!phone || !s || typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(() => followEnd());
    watch.observe(s);
    return () => watch.disconnect();
  }, [phone]);
  // The queue goes by itself when the answer is done; after a stopped or failed answer (or a restart) it waits.
  const waiting = queue.filter((q) => !working || q.held);
  // Stop spins until the answer has stopped, Send now until its messages have gone, Answer on until the answer starts.
  const pending: ChatButtons = usePending((k) => k === "stop" ? !working : k === "send" ? waiting.length === 0 : working, threadId);
  const fail = (e: unknown) => setSendError(String(e));

  // HT-65: what the next answer runs on (HT-123: the trigger under the text box, on the right, HT-97, and the Chief's row
  // of its panel): the chat's line; before the first message, the Chief's (`agent` comes on its line). A pick sets the
  // Chief's line and clears the chat's own Runs on (`setChiefRunsOn`).
  const threadLine = useData(() => (threadId ? threadRunsOn(threadId) : Promise.resolve(null)), [threadId], { counts: false });
  const chiefLine: RunsOn = useMemo(() => ({ cli: agent.adapter || CLAUDE_CODE, model: agent.model ?? null, effort: agent.effort ?? null }),
    [agent.adapter, agent.model, agent.effort]);
  const runsOn = threadId ? threadLine.data ?? chiefLine : chiefLine;
  const pickLine = async (r: RunsOn) => {
    await setChiefRunsOn(r);
    if (threadId) threadLine.setData(r);
  };
  // HT-59: what the Coordinators' next turns run on ("mixed" when they differ; HT-123: the Coordinators' row of the panel),
  // on this computer only (not in the phone app) and once there is a Coordinator. A pick puts every Coordinator on that
  // line from its next turn.
  const web = isWebApp();
  const coordLine = useData(() => (web ? Promise.resolve(null) : coordinatorsRunsOn()), [web], { counts: false });
  const coordCount = (coordLine.data?.counts ?? []).reduce((n, c) => n + c.n, 0);
  const pickCoordinators = async (r: RunsOn) => {
    await setCoordinatorsRunsOn(r);
    coordLine.setData({ line: r, counts: [{ line: r, n: coordCount }] });
  };

  // A folder or a file over 1 GB is refused with why; the other files of the same pick or drop are added (Composer's
  // useFileCheck).
  const checkAdd = useFileCheck(setFileNote);
  // Files dropped anywhere on the Chat page go to the message (a drawer's Files box, open over it, takes them first).
  const dropping = useDropZone(zone, (paths) => { void box.current?.add(paths); }, { on: !paused && !readOnly });

  // Jeffrey's Reply and Edit (T3 Code's, under a message): Reply puts the answer's start at the top of the box as a quote;
  // Edit puts your message after what the box holds, and the next message sent from the box goes as that message edited
  // (lib/chat.ts editedText), at the end of the chat. Then the caret is at the end of the box.
  const [editing, setEditing] = useState<ChatMessage | null>(null);
  const put = (text: string) => {
    box.current?.set(text);
    requestAnimationFrame(() => { editor.current?.focus(); editor.current?.goto(text.length); });
  };
  const actionsNow = useRef<{ reply: (text: string) => void; edit: (m: ChatMessage) => void }>(null!);
  actionsNow.current = {
    reply: (text) => put(`${replyQuote(text)}${box.current?.text() ?? ""}`),
    edit: (m) => {
      const now = (box.current?.text() ?? "").trim(), old = m.bodyMd ?? "";
      setEditing(m);
      put(now ? `${now}\n\n${editedOf(old)?.text ?? old}` : editedOf(old)?.text ?? old);
    },
  };
  // the same until the chat changes, so the messages don't draw again (GA-176)
  const actions = useMemo(() => ({ reply: (t: string) => actionsNow.current.reply(t), edit: (m: ChatMessage) => actionsNow.current.edit(m) }), []);

  // `typed`: the text as Enter saw it. `ready` (HT-7): a ready answer, which goes as written and on its own: what is in the
  // box, and the files added there, stay for a next message.
  const send = async (typed?: string, ready?: string) => {
    const written = (typed ?? box.current?.text() ?? "").trim();
    const text = ready ?? (editing && written ? editedText(editing.bodyMd ?? "", written) : written);
    const added = ready === undefined ? box.current?.files() ?? [] : [];
    // HT-23: the picks of the pills for the projects it names; a ready answer goes as written, without them
    const picks = ready === undefined ? box.current?.picks() ?? [] : [];
    if ((!text && added.length === 0) || busy) return;
    // HT-85: the box it was sent from; the chat may have left the page before the send is done (a big file being copied)
    const from = draftKey;
    // HT-150 (C6, C7): the phone offline or the computer asleep: the message waits on the phone, and the box empties. An
    // answer to a Coordinator's question goes to its own thread, so it can't wait here.
    if (phone && waitsFor && threadId && !answering?.coordinator) {
      addWaiting(host, { thread: threadId, text, files: added, ...(answering ? { answers: answering.id } : {}) });
      if (ready === undefined) { clearDraft(from); setFileNote(null); }
      setSendError(null);
      keptAt.current = null;
      stickMessage.current = false;
      follow.pin();
      return;
    }
    // HT-149: on the phone the message shows at once, with Sending… under it, and the box empties; over the relay the
    // computer has it a round trip later. An answer to a Coordinator's question goes to its own thread, not this chat.
    const out: Outgoing | null = phone && !answering?.coordinator ? {
      key: `out-${++outSeq.current}`, text, files: added, stored: false, queued: working,
      seen: new Set([...messages.filter((m) => m.role === "user").map((m) => m.id), ...queue.map((q) => q.id)]),
    } : null;
    if (out) {
      setOutbox((o) => [...o, out]);
      if (ready === undefined) clearDraft(from);
      keptAt.current = null;
      stickMessage.current = false;
      follow.pin();
    }
    setBusy(true);
    setSendError(null);
    try {
      const id = picks.length ? await sendChat(threadId, text, null, added, replyTo?.id, picks)
        : await sendChat(threadId, text, null, added, ...(replyTo ? [replyTo.id] : []));
      // HT-149: the computer has it: Sending… goes, and the message stays until the chat's own takes its place
      if (out) setOutbox((o) => o.map((x) => (x.key === out.key ? { ...x, stored: true } : x)));
      if (ready === undefined) {
        // HT-85: and its draft, also when the box went meanwhile (and the box if it is there again); a send that failed
        // keeps both. HT-149: on the phone the box emptied at Send, and what you typed since stays.
        if (!out) clearDraft(from);
        setFileNote(null);
        setEditing(null);
      }
      // HT-45: an answer to a Coordinator's question starts its turn in its own thread, not an answer here
      if (!working && !replyTo?.coordinator) setWorking(true);
      keptAt.current = null;
      follow.pin();
      if (id !== threadId) (onCreated ?? ((made: string) => go({ page: "chat", id: made })))(id);
    } catch (e) {
      // HT-149: it didn't go: the message on its way goes, and what was in the box comes back to it
      if (out) {
        setOutbox((o) => o.filter((x) => x.key !== out.key));
        const b = box.current;
        if (ready === undefined && b && boxKey.current === from) {
          // above what you typed since, if anything
          const typedSince = b.text().trim();
          b.restore(typedSince ? `${text}\n${typedSince}` : text, addPaths(added, b.files()));
        }
      }
      setSendError(String(e));
    } finally {
      setBusy(false);
    }
  };

  /** HT-150: a message that waited on the phone goes now, as HT-149's do, with Sending… until the computer has it. */
  const goWaiting = async (w: WaitingMessage) => {
    if (!threadId) return;
    const out: Outgoing = {
      key: w.key, text: w.text, files: w.files, stored: false, queued: working, exact: true,
      seen: new Set([...messages.filter((m) => m.role === "user").map((m) => m.id), ...queue.map((q) => q.id)]),
    };
    setOutbox((o) => [...o, out]);
    try {
      await sendChat(threadId, w.text, null, w.files, ...(w.answers ? [w.answers] : []));
      dropWaiting(host, w.key);
      setOutbox((o) => o.map((x) => (x.key === out.key ? { ...x, stored: true } : x)));
      if (!working) setWorking(true);
    } catch (e) {
      setOutbox((o) => o.filter((x) => x.key !== out.key));
      if (lostConnection(e, ws.shown?.name ?? "")) {
        // the phone or the computer went again: it waits again, and so do those after it, until they are back
        failedAt.current = back.current;
        return;
      }
      // the computer refused it: it waits no more, and its text goes back to the box, above what is typed there
      dropWaiting(host, w.key);
      const b = box.current;
      if (b) {
        const typed = b.text().trim();
        b.restore(typed ? `${w.text}\n${typed}` : w.text, addPaths(w.files, b.files()));
      }
      setSendError(String(e));
    }
  };

  // HT-12: a ready answer on a block under Waiting for you: it goes as written, as the answer to that item; what is in the
  // box stays for a next message. Throws when it can't go, so the block says why. HT-45: one to a Coordinator's question
  // goes to its own thread and starts its turn there, not an answer here.
  const answerItem = async (itemId: string, text: string) => {
    if (!threadId) return;
    await sendChat(threadId, text, null, [], itemId);
    if (!working && !fromCoordinator(itemId, asked)) setWorking(true);
    keptAt.current = null;
    follow.pin();
  };

  // In an earlier chat only Claude Desktop's messages can still go: it writes in a chat of its own.
  const canSend = !readOnly || waiting.every((q) => fromClaudeDesktop(q.meta));
  const queueBits = threadId ? (
    <ChatQueue queue={queue} threadId={threadId} working={working} readOnly={readOnly} canSend={canSend} pending={pending} onError={setSendError} />
  ) : null;

  // Under a usage-limit note that is the chat's last word: answer on another Claude Code entry instead. The same function
  // until what it reads changes (GA-176), so a streamed piece doesn't redraw every group: `pending.act` and `fail` do the
  // same on each render of a thread, so of `pending` only which button is busy counts.
  const lastId = messages[messages.length - 1]?.id;
  const canAnswerOn = useMemo(() => !readOnly || fromClaudeDesktop([...messages].reverse().find((m) => m.role === "user")?.meta), [readOnly, messages]);
  const noteActions = useCallback((m: ChatMessage) => {
    if (m.meta?.kind !== "limit" || m.id !== lastId || working || !threadId || !canAnswerOn) return null;
    const others = (clis ?? []).filter((c) => c.kind === "claude_code" && !c.problem && c.id !== m.meta?.cli);
    if (!clis) return null;
    if (others.length === 0) return <span className="faint small">Add another Claude Code account in Settings → Coding CLIs to answer on it.</span>;
    return others.map((c) => (
      <BusyButton key={c.id} className="btn sm" pending={pending} name={`answer:${c.id}`} busyLabel="Starting…"
        onClick={() => { follow.pin(); pending.act(`answer:${c.id}`, () => answerChatOn(threadId, c.id, m.id), fail); }}>
        Answer on {c.name}</BusyButton>
    ));
  }, [lastId, working, threadId, clis, pending.busy, canAnswerOn]); // eslint-disable-line react-hooks/exhaustive-deps

  // Worked out again only when the messages or the waiting calls change, not for each streamed piece (GA-176).
  const groups = useMemo(() => groupMessages(messages), [messages]);
  const groupsNow = useRef(groups);
  groupsNow.current = groups;
  const turns = useMemo(() => turnsOf(groups), [groups]);
  // HT-82: the asks whose blocks are under the chat's last answer, right above Waiting for you, which leaves them out; the
  // pill still counts them, and its up and down go to their blocks there (AskContext's `place`)
  const lastAsks = useMemo(() => (readOnly ? [] : lastAnswerAsks(groups)), [groups, readOnly]);
  const skipAsks = useMemo(() => new Set(lastAsks.filter((id) => waitBlockList.some((b) => b.id === id))), [lastAsks, waitBlockList]);
  const answerNow = useRef(answerItem);
  answerNow.current = answerItem;
  // a ready answer on a block in this chat goes as answerItem sends it; in an earlier chat the block sends it in the chat
  // with the Chief itself
  const askPlaces = useMemo<AskPlaces>(() => ({
    ...(readOnly ? {} : { onAnswer: (id: string, text: string) => answerNow.current(id, text) }),
    place: (id: string) => {
      if (!skipAsks.has(id)) return undefined;
      const at = blockOf(waitBlockList, id);
      return at < 0 ? undefined : { at, current: at === pillAt };
    },
    docked: (id: string) => id === sheetAsk?.id,
  }), [readOnly, skipAsks, waitBlockList, pillAt, sheetAsk?.id]);
  // The cards the Chief's answers link are the chat's too (GA-298): the Board tab marks them, and their project is the
  // chat's when the chat isn't about cards. GA-420: of the whole chat, also before the messages shown (useChat's
  // `linkedCards`), and those linked since.
  const named = useMemo(() => chatCards(linked ?? null, messages).join(" "), [linked, messages]);
  useEffect(() => { setChatCards(chatSideKey(threadId ?? undefined, false), "named", named ? named.split(" ") : []); }, [threadId, named]);
  // Only the groups in sight, and a margin around them, are in the page (GA-190): a long chat opens and scrolls like a
  // short one. Each group's height is measured as it shows; the others are space of the height they had, or are thought
  // to have. The list starts below what comes before it in the column (its padding, an error).
  const list = useRef<HTMLDivElement>(null);
  const [above, setAbove] = useState(0);
  // the same functions until the groups change, so a streamed piece doesn't make the list work out every group's place
  const keyOf = useCallback((i: number) => groups[i]!.key, [groups]);
  const sizeOf = useCallback((i: number) => groupHeight(groups[i]!) + (startsDay(groups, i) ? DAY_LINE : 0), [groups]);
  const virt = useVirtualizer({
    count: groups.length, getScrollElement: () => scroller.current, getItemKey: keyOf, estimateSize: sizeOf,
    overscan: 6, scrollMargin: above,
    // only scrollToIndex uses it (HT-7): the room .chat-col has above its first message
    scrollPaddingStart: 24,
    // it opens at its end (the virtualizer scrolls there as the chat shows); before the chat is measured, about a screen
    // and a half of groups
    initialOffset: Number.MAX_SAFE_INTEGER, initialRect: { width: 0, height: 1200 },
  });
  const virtNow = useRef<typeof virt | null>(null);
  virtNow.current = virt;
  useLayoutEffect(() => {
    const s = scroller.current, l = list.current;
    if (!s || !l || typeof l.getBoundingClientRect !== "function") return;
    const at = Math.round(l.getBoundingClientRect().top - s.getBoundingClientRect().top + s.scrollTop);
    if (at !== above) setAbove(at);
  });
  // HT-7: the chat opens at what the Chief asked that the address names, when that is among the messages shown: once, so
  // scrolling on from there stays yours. HT-28: and at a search hit's message, the same way; a search hit isn't left at the
  // chat's end, so it shows at the top with what came after it under it.
  const openedAt = useRef<string | null>(null);
  // HT-28: Enter on the search hit the address names already: the address doesn't change, so the chat goes to it again
  const [again, setAgain] = useState(0);
  useEffect(() => {
    if (!shownAt) return;
    const on = (e: Event) => {
      if ((e as CustomEvent<unknown>).detail !== shownAt) return;
      openedAt.current = null;
      setAgain((n) => n + 1);
    };
    window.addEventListener(SHOW_MESSAGE_EVENT, on);
    return () => window.removeEventListener(SHOW_MESSAGE_EVENT, on);
  }, [shownAt]);
  useLayoutEffect(() => {
    if (!target) keptAt.current = null;
    if (!target || openedAt.current === target) return;
    const at = groups.findIndex((g) => g.items.some((m) => m.id === target));
    if (at < 0) return;
    openedAt.current = target;
    if (at === groups.length - 1 && !shownAt) {
      // the chat opens at its end while the message is in view there; HT-82: once what is under it (Waiting for you, the
      // bar above the box) would push it out of view, it shows at the top instead (keepInView)
      keptAt.current = target;
      keepInView();
      return;
    }
    keptAt.current = null;
    anchor.current = null;
    follow.unpin();
    virt.scrollToIndex(at, { align: "start" });
  }, [target, groups, again]); // eslint-disable-line react-hooks/exhaustive-deps
  // HT-62: an address naming an item hidden for later (its notification, #/chat?item=<id>) shows it again and goes to its
  // block, not to the message it was asked in: once for each address, so hiding it again keeps it hidden. An agent run's
  // question has no message in the chat: its address goes to its block, hidden or not.
  const revealedFor = useRef<string | null>(null);
  useEffect(() => {
    if (!item || revealedFor.current === item || !waitingList) return;
    revealedFor.current = item;
    if (hiding.hidden.some((h) => h.id === item)) {
      hiding.show([item]);
      if (target) openedAt.current = target;
      setReveal(item);
      return;
    }
    const w = waits.find((x) => x.id === item);
    if (w && !isChiefItem(w)) setReveal(item);
  }, [item, waitingList]); // eslint-disable-line react-hooks/exhaustive-deps
  // the block shows once the render after showing it is done (and the chat's messages are there, so it stays in its place)
  useEffect(() => {
    if (!reveal || !loaded) return;
    const at = blockOf(waitBlockList, reveal);
    if (at < 0) {
      if (!waits.some((w) => w.id === reveal)) setReveal(null); // it waits no longer
      return;
    }
    if (corner && folded) { setFold(false); return; }
    if (!zone.current?.querySelector(`[${blockAttr}="${at}"]`)) return;
    // at the next frame: a scroll in the render that brought the blocks back is undone as the chat settles
    const frame = requestAnimationFrame(() => { setReveal(null); toWaiting(at); });
    return () => cancelAnimationFrame(frame);
  }, [reveal, loaded, waitBlockList, folded]); // eslint-disable-line react-hooks/exhaustive-deps
  // HT-9: asked before the messages shown, in a long chat: the ones before them come, a page at a time, until it is among
  // them. Once for each first message shown, so a page that couldn't come isn't asked for over and over. HT-28: a search
  // hit can be months back, so it asks for the most a page holds (500) at a time.
  const lookedFrom = useRef<string | null>(null);
  const firstId = messages[0]?.id;
  useEffect(() => {
    if (!target || openedAt.current === target || !firstId || !hasEarlier || loadingEarlier || !showEarlier || lookedFrom.current === firstId) return;
    if (messages.some((m) => m.id === target)) return;
    lookedFrom.current = firstId;
    showEarlier(shownAt ? LOOK_PAGE : undefined);
  }, [target, firstId, hasEarlier, loadingEarlier]); // eslint-disable-line react-hooks/exhaustive-deps
  // HT-82: Type your own answer on an ask's block puts the cursor in the text box
  useEffect(() => {
    const on = () => editor.current?.focus();
    window.addEventListener(FOCUS_BOX_EVENT, on);
    return () => window.removeEventListener(FOCUS_BOX_EVENT, on);
  }, []);
  // HT-9: an earlier chat has no text box to take the focus: its conversation does, so the keys scroll it
  useEffect(() => { if (readOnly && !phone) scroller.current?.focus({ preventScroll: true }); }, [readOnly, phone, threadId]);
  // GA-420: a long chat shows its newest messages; Show earlier messages, or scrolling up to the top, puts the ones before
  // them above, and what is in sight when they come stays where it was. What is in sight is taken again at each scroll,
  // and each change of the page (a group above the view measured, the button above the list), while they are on their way.
  const anchor = useRef<Sight | null>(null);
  /** How far the list is below where the virtualizer has it (its scrollMargin, `above`): the button above the list came,
   *  went or changed since `above` was measured. */
  const drift = () => {
    const s = scroller.current, l = list.current;
    if (!s || !l || typeof l.getBoundingClientRect !== "function") return 0;
    return l.getBoundingClientRect().top - s.getBoundingClientRect().top + s.scrollTop - virt.options.scrollMargin;
  };
  /** Group `i`'s place now. The virtualizer works its places out again only when asked: a group it measured since leaves
   *  measurementsCache with the places from before until then, and getTotalSize asks. */
  const placeOf = (i: number) => {
    virt.getTotalSize();
    return virt.measurementsCache[i];
  };
  /** What is in sight now (Sight). Not the first group, which can take in the earlier messages' last ones and so get
   *  another key (lib/chat's groupMessages): the next one; with none, the first group's end (its last message stays its
   *  last). */
  const sight = (): Omit<Sight, "first" | "waited"> | null => {
    const s = scroller.current;
    if (!s) return null;
    const top = s.scrollTop - drift();
    const at = virt.getVirtualItemForOffset(top);
    if (!at) return null;
    const group = at.index === 0 ? virt.measurementsCache[1] : at;
    if (group) return { id: String(group.key), from: top - group.start, end: false };
    const lastOne = groups[0]?.items[groups[0].items.length - 1];
    return lastOne ? { id: lastOne.id, from: top - at.end, end: true } : null;
  };
  /** Where the view's top goes once they are in, in the virtualizer's places: as far below the group that was in sight as
   *  it was. Null: that group is gone (another chat opened). */
  const sightTop = (a: Sight) => {
    const i = a.end ? groups.findIndex((g) => g.items.some((m) => m.id === a.id)) : groups.findIndex((g) => g.key === a.id);
    const item = i < 0 ? undefined : placeOf(i);
    return item ? (a.end ? item.end : item.start) + a.from : null;
  };
  /** While they are on their way: what is in sight now. */
  const keepAnchor = () => {
    const a = anchor.current, now = a && messages[0]?.id === a.first ? sight() : null;
    if (a && now) Object.assign(a, now);
  };
  const earlier = () => {
    const first = messages[0];
    if (!hasEarlier || loadingEarlier || !showEarlier || !first) return;
    const now = sight();
    anchor.current = now ? { first: first.id, ...now, waited: false } : null;
    showEarlier();
  };
  useLayoutEffect(() => {
    const a = anchor.current, s = scroller.current;
    if (!a || !s) return;
    if (messages[0]?.id === a.first) {
      // on their way; done without any, nothing to keep (only once they were seen on their way: a render before that, as
      // the virtualizer's own on a scroll, may not know yet that they were asked for)
      if (loadingEarlier) a.waited = true;
      else if (a.waited) { anchor.current = null; return; }
      keepAnchor();
      return;
    }
    // In: the view goes where the render had the virtualizer put it (below), now with the groups it measured since and
    // the button gone from above the list.
    anchor.current = null;
    const top = sightTop(a);
    if (top === null) return;
    s.scrollTop = Math.max(0, top + drift());
    // The virtualizer goes on from there: a group it measures before this scroll's event comes moves the view from there,
    // not from where it was.
    virt.scrollOffset = s.scrollTop;
  });
  // the last scroll's place: scrolling up to the top asks for the earlier messages, scrolling down never does
  const lastTop = useRef(0);
  const last = groups[groups.length - 1];
  const placed = useMemo(() => placePending(groups, waitingCalls), [groups, waitingCalls]);
  // a card shows while it is on the hold its answer put on, not on one another chat put on after that came off
  const placedCards = useMemo(() => placeHeld(groups, held.filter((c) => { const t = heldNow.get(c.id); return !!t && onItsHold(c, t); })),
    [groups, held, heldNow]);
  // under each answer, its calls and its cards that wait for your OK, in one section
  const under = useMemo(() => new Map([...new Set([...placed.keys(), ...placedCards.keys()])].map((key) => [key,
    <PendingActions actions={placed.get(key) ?? []} cards={(placedCards.get(key) ?? []).map((c) => heldNow.get(c.id)!)}
      threadId={threadId} onError={setSendError} />])), [placed, placedCards, heldNow, threadId]);
  const callsUnder = (key: string) => under.get(key);
  const liveBits = working ? (
    <>
      {draft && <div className="chat-msg agent draft"><MarkdownView md={draft} /><span className="caret" aria-hidden /></div>}
      {!phone ? <div className="chat-working" role="status"><span className="chat-working-mark" aria-hidden="true" dangerouslySetInnerHTML={{ __html: mark }} /><StepWords live={step} /></div>
        // HT-149 (C3): on the phone the status line has the live dot (an agent at work now) in the mark's place
        : <div className="chat-working phone-working" role="status"><StatusDot status="live" /><StepWords live={step} /></div>}
    </>
  ) : null;

  // HT-149: the messages on their way, after the conversation (the answer that comes to them goes under them), and those sent
  // while it answered, where the queue is
  const sent = outbox.filter((o) => !o.queued);
  const sentQueued = outbox.filter((o) => o.queued);
  const sentLast = sent.length > 0;

  const stop = () => { if (threadId) pending.act("stop", () => stopChat(threadId), fail); };
  // the Chief can still answer in an earlier chat: in the one Claude Desktop writes in
  const stopButton = <BusyButton className="btn sm stop-btn" pending={pending} name="stop" busyLabel="Stopping…" icon={<Square className="icon sm" />} onClick={stop}
    title="Stop the answer">Stop</BusyButton>;

  // GA-420: the earlier messages are in. Before it works out the groups in sight, the virtualizer has the view where the
  // group that was in sight is now (the layout effect above then puts the view there), so it draws those groups: not the
  // earlier messages at the place the view had, which it would measure and so move the view from that old place.
  const landed = anchor.current && messages[0]?.id !== anchor.current.first ? anchor.current : null;
  // HT-9: the group that was first had the line with the day; when the messages before it are of that day too, the line is
  // above them now. Its measured height goes down with it before its place is worked out, so what is in sight doesn't move.
  if (landed && !landed.trimmed) {
    landed.trimmed = true;
    const was = groups.findIndex((g) => g.key === landed.first), size = virt.itemSizeCache.get(landed.first);
    if (was > 0 && size !== undefined && !startsDay(groups, was)) virt.itemSizeCache.set(landed.first, size - DAY_LINE);
  }
  const landedTop = landed ? sightTop(landed) : null;
  if (landedTop !== null) virt.scrollOffset = Math.max(0, landedTop);
  const rows = virt.getVirtualItems();
  // T3 Code's turn map: the turn of the group at the middle of the view (the last one when the chat ends above it); a dash
  // goes to its turn, at the top of the view
  const middle = (virt.scrollOffset ?? 0) + (virt.scrollRect?.height ?? 0) / 2;
  const inView = rows.find((r) => r.end > middle)?.index ?? rows[rows.length - 1]?.index ?? 0;
  const toTurn = (at: number) => { keptAt.current = null; anchor.current = null; follow.unpin(); virt.scrollToIndex(at, { align: "start" }); };
  const below = rows.length ? virt.getTotalSize() - (rows[rows.length - 1]!.end - above) : 0;

  return (
    <section className={`chat-main${dropping ? " dropping" : ""}`} ref={zone}>
      {dropping && <div className="chat-drop" role="status"><span>Drop to add to this message</span></div>}
      {readOnly && (
        <div className="chat-read-only">
          <div className="chat-col">
            <span>An earlier chat. Read only.</span>
            <a href={href({ page: "chat" })}>Back to the chat</a>
            {working && stopButton}
          </div>
        </div>
      )}
      <MessageActions.Provider value={readOnly ? null : actions}>
      <div className="chat-scroll" ref={scroller} tabIndex={readOnly ? 0 : undefined} aria-label={readOnly ? "An earlier chat" : undefined}
        role={readOnly ? "region" : undefined} onScroll={(e) => {
        const s = e.currentTarget;
        const tall = s.scrollHeight, moved = seen.current >= 0 && tall !== seen.current;
        seen.current = tall;
        const near = tall - s.scrollTop - s.clientHeight < FOLLOW_NEAR;
        // HT-60: your own scroll (wheel, keys, the scroll bar) decides by itself: up stops following at once
        if (!follow.onYourScroll(s)) {
          // HT-157: the phone just stopped short of the end so the newest message stayed on screen. That is still following,
          // and it is not a reason to jump back to a Waiting for you block under the message.
          if (!stickMessage.current) {
            // HT-39: the chat's height changed under the view (a group measured): not your scroll, so at the end it stays there
            if (pinned.current && moved && !near && !keptAt.current) s.scrollTop = tall;
            // HT-82: while a message an address names is held in view, a scroll of the page's doesn't make the chat follow
            else if (!keptAt.current || !near) pinned.current = near;
            keepInView();
          }
        } else { stickMessage.current = false; keptAt.current = null; }
        follow.sync();
        const up = s.scrollTop < lastTop.current;
        lastTop.current = s.scrollTop;
        keepAnchor();
        if (up && s.scrollTop < EARLIER_AT) earlier();
      }}>
        <div className="chat-col" ref={content}>
          {/* HT-150: while the phone is offline or the computer asleep, the band says so: a read that couldn't go doesn't */}
          {error && !waitsFor && <div className="error-banner" role="alert">{error}</div>}
          {older && <div className="chat-older"><a href={href({ page: "chats" })}>Earlier chats</a></div>}
          {/* GA-420: until its newest messages come, a chat that has some isn't shown as a new one */}
          {messages.length === 0 && !working && loaded !== false && outbox.length === 0 && shownWaiting.length === 0 && (readOnly ? <div className="empty"><b>No messages in this chat.</b></div> : phone ? (
            // HT-149 (C1): the empty chat on a phone: what the Chief is and where it works, and three questions a phone is for,
            // low, above the text box
            <div className="chat-start phone-start">
              <div className="phone-start-words">
                <h2>Ask the Chief</h2>
                <p>It works on {ws.shown?.name ?? "your computer"} and answers here.</p>
              </div>
              <div className="suggestions">
                {PHONE_SUGGESTIONS.map((s) => <button key={s.label} type="button" className="btn suggestion" onClick={() => box.current?.set(s.text)}>{s.label}</button>)}
              </div>
            </div>
          ) : (
            <div className="chat-start">
              <Avatar name={agent.name} kind="agent" size="xl" role={agent.roleKey} />
              <h2>Ask {agent.name}</h2>
              <p className="muted">It can add clients, projects and tasks, set up agents, write docs and tell you what waits for you. It looks things up before it changes them, and links what it made.</p>
              <div className="suggestions">
                {SUGGESTIONS.map((s) => <button key={s.label} className="btn" onClick={() => box.current?.set(s.text)}>{s.label}</button>)}
              </div>
            </div>
          ))}
          {hasEarlier && messages.length > 0 && (
            <div className="chat-earlier">
              <button type="button" className="btn sm" onClick={earlier} disabled={loadingEarlier} aria-busy={loadingEarlier || undefined}>
                {loadingEarlier ? "Loading earlier messages…" : "Show earlier messages"}</button>
            </div>
          )}
          <AskContext.Provider value={askPlaces}>
          <div ref={list}>
            {rows.length > 0 && rows[0]!.start > above && <div aria-hidden style={{ height: rows[0]!.start - above }} />}
            {rows.map((r) => {
              const g = groups[r.index]!;
              // HT-28: the group with the search hit's message, marked while the address names it
              const marked = !!shownAt && g.items.some((m) => m.id === shownAt);
              return (
                <div key={r.key} className={`chat-row${marked ? " marked" : ""}`} data-index={r.index} ref={virt.measureElement}>
                  {startsDay(groups, r.index) && <div className="chat-day">{dayLabel(g.at)}</div>}
                  <MessageGroup g={g} agentRole={agent.roleKey} noteActions={noteActions} youId={youId}
                    live={r.index === groups.length - 1 && g.side === "agent" && !sentLast ? liveBits : undefined} after={g.side === "agent" ? callsUnder(g.key) : undefined} />
                </div>
              );
            })}
            {below > 0 && <div aria-hidden style={{ height: below }} />}
          </div>
          {sent.map((o) => <OutgoingMessage key={o.key} text={o.text} files={o.files} state={o.stored ? null : SENDING} />)}
          {working && (last?.side !== "agent" || sentLast) && (
            <MessageGroup g={{ side: "agent", key: "live", at: Date.now(), author: agent.name, items: [] }} agentRole={agent.roleKey} live={liveBits} />
          )}
          </AskContext.Provider>
          {callsUnder("")}
          {queueBits}
          {sentQueued.map((o) => <OutgoingMessage key={o.key} text={o.text} files={o.files} state={o.stored ? null : SENDING} />)}
          {/* HT-150 (C6, C7): the messages that wait on the phone, last, with what each waits for */}
          {shownWaiting.map((w) => (
            <OutgoingMessage key={w.key} text={w.text} files={w.files} waiting
              state={waitsFor === "connection" ? (
                <>{WAITS_FOR_CONNECTION} · <button type="button" className="msg-state-cancel" onClick={() => dropWaiting(host, w.key)}>Cancel</button></>
              ) : waitsForHost(ws.shown?.name ?? "your computer")} />
          ))}
          <ChatJobs threadId={threadId} onError={fail} />
          {/* on a phone; a computer has it in the corner */}
          {!corner && <WaitingForYou list={listedWaits} step={pillAt} you={youId} onAnswer={answerItem} onHide={phone ? undefined : hiding.hide} skip={skipAsks}
            takes={takes} />}
        </div>
      </div>
      </MessageActions.Provider>
      <TurnMap turns={turns} current={turnIn(turns, inView)} onGo={toTurn} />
      {readOnly && sendError && (
        <div className="chat-composer"><div className="chat-col"><div className="chat-banner bad" role="alert">{sendError}</div></div></div>
      )}
      {!readOnly && (
        <div className="chat-composer">
          {corner && (pillCount > 0 || takes.length > 0) && (
            <div className={`waiting-corner${folded ? " folded" : ""}`}
              style={room === null ? undefined : { "--corner-max": `${room.max}px`, "--corner-w": room.width === null ? undefined : `${room.width}px` } as React.CSSProperties}>
              <WaitingPill count={pillCount} shown={waitBlockList.length} hidden={waits.length - shownWaits.length} step={waitAt} onStep={toWaiting}
                onShowHidden={showHidden} folded={folded} onFold={() => setFold(!folded)} />
              {!folded && <WaitingForYou list={listedWaits} step={waitAt} you={youId} onAnswer={answerItem} onHide={hiding.hide} skip={skipAsks} onStep={toWaiting}
                takes={takes} />}
            </div>
          )}
          <div className="chat-col">
            {paused && (
              <div className="chat-banner"><span>{agent.name} is paused, so it can't answer.</span>
                <button className="btn sm" onClick={() => setAgentStatus(agent.actorId, "active").catch((e) => setSendError(String(e)))}>Resume</button></div>
            )}
            {sendError && <div className="chat-banner bad" role="alert">{sendError}</div>}
            {fileNote && (
              <div className="chat-banner warn" role="alert"><span>{fileNote}</span>
                <button className="btn ghost sm icon-only" aria-label="Close" title="Close" onClick={() => setFileNote(null)}><X className="icon sm" /></button></div>
            )}
            {editing && (
              <div className="chat-banner" role="status"><span>{`Editing your message from ${timeOfDay(editing.createdAt)}: it goes again at the end of the chat, marked Edited.`}</span>
                <button className="btn ghost sm icon-only" aria-label="Stop editing" title="Stop editing" onClick={() => setEditing(null)}><X className="icon sm" /></button></div>
            )}
            {answering && <Answering item={answering} disabled={paused || busy} onAnswer={(a) => { void send(undefined, a); }} onError={setSendError} />}
            {follow.away && <JumpToLatest onJump={follow.jump} />}
            {/* the pill is the corner's on a computer; HT-152: on a phone, Waiting's count is in the Places bar and Waiting for you
                a place of its own: no pill here */}
            {sheetTool && <WaitingSheet key={sheetTool.id} w={sheetTool} you={youId} onHide={hiding.hide} />}
            {sheetAsk && <WaitingAsk key={sheetAsk.id} w={sheetAsk} onAnswer={answerItem} onHide={hiding.hide} more={sheetAsks.length - 1} />}
            <Composer key={draftKey} box={box} draftKey={draftKey} words={boxWords} takesAsked picks
              onCheck={checkAdd} onNote={setFileNote} onSend={send} onStop={stop}
              onResume={replyTo || !endsStopped(messages) ? undefined : () => { void send(undefined, RESUME); }}
              working={working} disabled={paused} busy={busy} pending={pending} editor={editor}
              runsOn={(projects) => (
                <RunsOnPanel chief={{ value: runsOn, onPick: pickLine }} clis={clis ?? []} projects={projects} web={web}
                  coordinators={!web && coordCount > 0 && coordLine.data
                    ? { value: coordLine.data.line, counts: coordLine.data.counts, onPick: pickCoordinators } : null} />
              )} />
          </div>
        </div>
      )}
    </section>
  );
}
