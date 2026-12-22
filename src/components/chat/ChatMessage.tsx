// One speaker's run of messages: your text on the right (with its links to Gizai items as chips, and the files you added),
// the Chief's text and tool calls on the left, with one row of buttons under the whole answer (GA-298, AnswerRow.tsx): Open
// GA-12, Open board, Open in Editor and Open in terminal (GA-279's), each opening in the chat's side island.
// HT-39 (Figma frame 01): your message is a bubble with no line or label; the Chief's answer has no avatar, name or
// indent and runs the column's width. As in T3 Code, under each of your messages and under a written answer one quiet row,
// Copy and the time, shown while the pointer is on it (AnswerFoot).
// HT-48: a Coordinator's answer (HT-45) has a small head: its project's colour dot and "HT Coordinator"; a click opens its
// conversation beside the chat. The Chief's own answers have none.
// HT-70: a question or an approval has the same links under it as its block under Waiting for you (WaitingLinks.tsx).
// HT-73: a summary of the boards Hersir posted by itself is a group of its own: the Chief's line and a block per project.
// HT-82: what the Chief or a Coordinator asks shows as its block (AskBlock.tsx): a Chief's ask in the place of HT-7's line above
// its message, with the text inside it; under a Coordinator's answer the asks of its ask_you calls (HT-81).
// HT-84: the line of a pull request the PR check found merged (HT-83, meta.kind "merged": "HT Coordinator merged HT-61 ·
// #459") shows its identifier as a card chip, which opens the card beside the chat, and its #459 as a link to the pull request.
// HT-151: on a phone the cards an answer links are blocks under it (phone/PhoneBlocks.tsx, design/pwa-2 C4), each opening
// the card's page, with its pull request's block after it, in the place of the pull request rows and the row of buttons
// (which open beside the chat, which a phone hasn't got). Copy and the time stay.
// HT-177: a message of yours written on another computer or the phone has that device's small label over it ("linux pc").
// HT-179: on app.hersir.dev too, where "another" is any device but this browser.
import { createContext, memo, useContext, useMemo, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Bot, Check, ChevronRight, CircleAlert, CircleStop, Clock, Copy, Eye, GitMerge, Globe, Info, MessageCircle, Pencil, Reply, Search, SquarePen, Terminal, Wrench } from "lucide-react";
import { openFile } from "../../api";
import { ItemChip, LinkedText, MarkdownView } from "../MarkdownView";
import { fileExt, fileName } from "../../lib/files";
import { formatBytes } from "../../lib/format";
import { editedOf, FROM_CLAUDE_DESKTOP, fromClaudeDesktop, timeOfDay, toolCard, toolKind, type Group, type ToolKind } from "../../lib/chat";
import { askedCall, asksWho, CHIEF_ASKS, messageAsker } from "../../lib/asks";
import type { ChatAsk, ChatMessage, ChatNoteMeta, FileRow } from "../../types";
import { foldCardsMade, mergedParts, type AnswerPart } from "../../lib/chatBlocks";
import { progressOf } from "../../lib/chatProgress";
import { linkedCards } from "../../lib/chatOpen";
import { AnswerRow, FileLinksIn } from "./AnswerRow";
import { CardsMade, PullRows } from "./ChatBlocks";
import { AskBlock } from "./AskBlock";
import { ProgressBlock } from "./ProgressBlock";
import { BoardSummaryBlocks } from "./BoardSummaryBlock";
import { summaryOf } from "../../lib/boardSummary";
import { coordinatorName, useCoordinators } from "../../lib/coordinators";
import { openCoordinatorTab } from "../../lib/chatSide";
import { ProjectMark } from "../ProjectMark";
import { useProjectByKey } from "./useChatProject";
import { usePhoneLayout } from "../phone/usePhone";
import { PhoneAnswerCards } from "../phone/PhoneBlocks";
import { useWorkspace } from "../../lib/hosts";
import { messageDevice, sentFromTip } from "../../lib/remote";
import { webDevice } from "../../lib/webApp";
import { ComputerLabel } from "../ComputerLabel";

/** The files added to a message you sent (or queued): each opens with the system's app. */
export function MessageFiles({ files }: { files?: FileRow[] | null }) {
  const [error, setError] = useState<string | null>(null);
  if (!files?.length) return null;
  return (
    <>
      <ul className="files compact msg-files" aria-label="Files">
        {files.map((f) => (
          <li key={f.id}>
            <button type="button" className="file" title={`Open ${f.name}`} onClick={() => openFile(f.id).catch((e) => setError(String(e)))}>
              <span className="ext">{fileExt(f.name)}</span>
              <span className="fname"><b>{f.name}</b><span>{formatBytes(f.sizeBytes)}</span></span>
            </button>
          </li>
        ))}
      </ul>
      {error && <div className="msg-files-error">{error}</div>}
    </>
  );
}

/** Your message: its text with item chips, and its files. GA-351: one that came from Claude Desktop (its ask_chief, `meta`) has a
 *  small line over it that says so, sent or queued. HT-177: one written on another computer or the phone has that device's
 *  label over it (ComputerLabel, lib/remote's messageDevice); this computer's own have none. HT-179: on app.hersir.dev, whose
 *  hosts are only other computers, this browser's own have none (webDevice). */
export function UserBubble({ text, files, meta }: { text: string; files?: FileRow[] | null; meta?: ChatNoteMeta | null }) {
  // Jeffrey's Edit: an edited message's first line, for the Chief, shows as a small "Edited"
  const edited = editedOf(text);
  const own = edited?.text ?? text;
  const ws = useWorkspace();
  const device = messageDevice(meta, ws.own ?? webDevice(), ws.shown);
  return (
    <>
      {device && <div className="msg-device"><ComputerLabel name={device.name} title={sentFromTip(device.name)} /></div>}
      {fromClaudeDesktop(meta) && <div className="msg-from">{FROM_CLAUDE_DESKTOP}</div>}
      {edited && <div className="msg-from" title={`In place of: ${edited.was}`}>Edited</div>}
      {own.trim() && <div className="bubble"><LinkedText text={own} /></div>}
      <MessageFiles files={files} />
    </>
  );
}

/** HT-149: one line under a message of yours that says where it is, in Meta text-3: "Sending…" until the computer has it.
 *  The one slot for it: HT-150's "Waits for the connection · Cancel" and "Waits for PC" go here too. */
export function MessageState({ text }: { text: React.ReactNode }) {
  return <div className="msg-state" role="status">{text}</div>;
}

/** HT-149: your message on the phone the moment you send it, before the computer has it: its text in the bubble, the files
 *  added to it by name, and `state` under it (MessageState). The chat's own message takes its place once it comes. HT-150:
 *  `waiting`, a message that waits on the phone (the phone offline, the computer asleep). */
export function OutgoingMessage({ text, files, state, waiting = false }: {
  text: string; files: readonly string[]; state: React.ReactNode; waiting?: boolean;
}) {
  return (
    <div className={`chat-group user outgoing${waiting ? " waiting" : ""}`}>
      <div className="chat-msg user">
        {text.trim() && <div className="bubble"><LinkedText text={text} /></div>}
        {files.length > 0 && (
          <ul className="files compact msg-files" aria-label="Files">
            {files.map((p) => {
              const name = fileName(p);
              return <li key={p}><span className="file" title={name}><span className="ext">{fileExt(name)}</span><span className="fname"><b>{name}</b></span></span></li>;
            })}
          </ul>
        )}
        {state && <MessageState text={state} />}
      </div>
    </div>
  );
}

function pretty(v: unknown): string {
  if (typeof v === "string") { try { return JSON.stringify(JSON.parse(v), null, 2); } catch { return v; } }
  return JSON.stringify(v, null, 2);
}

/** The icon of a call's row by its kind (T3 Code's work log). */
const KIND_ICON: Record<ToolKind, typeof Eye> = {
  read: Eye, search: Search, edit: SquarePen, agent: Bot, ask: MessageCircle, web: Globe, git: GitMerge, terminal: Terminal, other: Wrench,
};

/** Memoised on its message (GA-176): the group that holds the answer being written redraws with each streamed piece, and its
 *  tool cards needn't read their input and result again. */
export const ToolCard = memo(function ToolCard({ m }: { m: ChatMessage }) {
  const [open, setOpen] = useState(false);
  const c = toolCard(m);
  const t = (m.tool ?? {}) as Record<string, unknown>;
  const Kind = KIND_ICON[toolKind(m.toolName ?? "")];
  return (
    <div className={`tool-card ${c.state}`}>
      <div className="tc-row">
        <span className="tc-state" aria-hidden>{c.state === "running" ? <span className="pulse" /> : c.state === "error" ? <CircleAlert className="icon sm" />
          : c.state === "waiting" ? <Clock className="icon sm" /> : <Kind className="icon sm" />}</span>
        <span className="tc-verb">{c.verb}</span>
        {c.label && (c.href ? <a className="tc-label" href={c.href}>{c.label}</a> : <span className="tc-label">{c.label}</span>)}
        <button className="tc-more" aria-expanded={open} aria-label={open ? "Hide details" : "Show details"} title="Details" onClick={() => setOpen((o) => !o)}>
          <ChevronRight className="icon sm" /></button>
      </div>
      {c.state === "error" && c.detail && <div className="tc-error">{c.detail}</div>}
      {open && (
        <div className="tc-detail">
          <div className="tc-h">Input</div><pre>{pretty(t.input ?? {})}</pre>
          {t.result !== undefined && <><div className="tc-h">Result</div><pre>{pretty(t.result)}</pre></>}
        </div>
      )}
    </div>
  );
});

/** The Chief's text. HT-7: with what it asks you, when it does (`item`). HT-82: then the text is inside the ask's block
 *  (AskBlock: its head with the cards it is about, the text, the ready answers as numbered rows); `id` is the message's, the
 *  ask's id, and `who` says who asks ("The Chief asks", or in a Coordinator's own conversation "HT Coordinator asks"). */
function AgentText({ md, item, id, who }: { md: string; item?: ChatAsk | null; id?: string; who?: string }) {
  return (
    <div className="chat-msg agent">
      {item && id ? <AskBlock id={id} who={who ?? CHIEF_ASKS} seed={item} text={md} /> : <MarkdownView md={md} />}
    </div>
  );
}

/** `noteActions`: what a note of Gizai's offers under it (Answer on another CLI after a usage limit). `after`: what shows under
 *  the Team Lead's messages (the calls of its answer that wait for your approval, GA-102). `youId`: you, for the folder
 *  picker of Open in terminal in the answer's row. Memoised (GA-176): while the Team Lead writes, only the group with `live`
 *  (the text being written, which has no Open in terminal) redraws, not every group above it. */
export const MessageGroup = memo(function MessageGroup({ g, live, noteActions, after, youId }: { g: Group; /** unused since HT-39 (no avatar) */ agentRole?: string | null; live?: React.ReactNode;
  noteActions?: (m: ChatMessage) => React.ReactNode; after?: React.ReactNode; youId?: string }) {
  if (g.side === "system") {
    const m = g.items[0];
    const bad = m.meta?.kind === "limit" || (m.meta?.kind === "pending" && m.meta.status === "failed")
      // "The Chief couldn't" since GA-255 and "Hersir's tools didn't connect" since the rename (GA-232); a chat from before
      // them keeps "The Team Lead couldn't" and "Gizai's"
      || /^The (Chief|Team Lead) couldn't/.test(m.bodyMd ?? "") || /^(Hersir|Gizai)'s tools didn't/.test(m.bodyMd ?? "");
    const actions = noteActions?.(m);
    const stopped = isStop(m);
    const text = m.meta?.kind === "merged" ? <MergedText m={m} /> : m.bodyMd === STOPPED ? <>Stopped <span className="note-by">by you</span></> : m.bodyMd;
    const icon = bad ? <CircleAlert className="icon sm" /> : stopped ? <CircleStop className="icon sm" /> : <Info className="icon sm" />;
    const note = <div className={`chat-note${bad ? " bad" : ""}${stopped ? " stopped" : ""}${actions ? " has-actions" : ""}`} role={bad ? "alert" : undefined}>{icon}<span>{text}</span></div>;
    return actions ? <>{note}<div className="chat-note-actions">{actions}</div></> : note;
  }
  if (g.side === "user") {
    return (
      <div className="chat-group user">
        {g.items.map((m) => <div key={m.id} className="chat-msg user"><UserBubble text={m.bodyMd ?? ""} files={m.files} meta={m.meta} /><AnswerFoot items={[m]} /></div>)}
      </div>
    );
  }
  if (g.summary) return <SummaryGroup g={g} live={live} />;
  return <AgentGroup g={g} live={live} after={after} youId={youId} />;
});

/** The notes the backend leaves when an answer stopped (src-tauri/src/chat.rs): by your Stop, or because Hersir quit. Like
 *  T3 Code's "Run interrupted", they show with a stop sign, and Stop's own says "Stopped by you". */
const STOPPED = "Stopped.";
const isStop = (m?: ChatMessage) => m?.role === "system" && (m.bodyMd === STOPPED || m.bodyMd === "Stopped because Hersir quit.");
/** T3 Code's Resume thread: while a stop note is the chat's last word, Send in an empty box says Resume and sends RESUME
 *  as your message. */
export const endsStopped = (messages: ChatMessage[]) => isStop(messages[messages.length - 1]);
export const RESUME = "Continue where you stopped.";

/** HT-84: the merged line's text: its identifier as a card chip (a click opens the card beside the chat, Ctrl+click or
 *  Cmd+click its page) and its #459 as a link that opens the pull request in the browser. */
function MergedText({ m }: { m: ChatMessage }) {
  const meta = m.meta!;
  const parts = mergedParts(m.bodyMd ?? "", meta.identifier, meta.number);
  const host = meta.provider === "bitbucket" ? "Bitbucket" : "GitHub";
  return (
    <>
      {parts.map((p, i) => p.kind === "card" ? <ItemChip key={i} kind="task" itemKey={p.text}>{p.text}</ItemChip>
        : p.kind === "pull" && meta.url ? (
          <a key={i} className="note-pull" href={meta.url} title={`Open pull request ${p.text} on ${host}`}
            onClick={(e) => { e.preventDefault(); e.stopPropagation(); openUrl(meta.url!).catch(() => {}); }}>{p.text}</a>
        ) : <span key={i}>{p.text}</span>)}
    </>
  );
}

/** HT-73: a summary of the boards Hersir posted by itself in a quiet chat: the Chief's line ("What moved on the boards since
 *  14:05.") and under it a block per project (BoardSummaryBlock.tsx), as the boards were then. No buttons or foot of an answer:
 *  each block has its own. */
function SummaryGroup({ g, live }: { g: Group; live?: React.ReactNode }) {
  const m = g.items[0]!;
  const s = useMemo(() => summaryOf(m), [m]);
  return (
    <div className="chat-group agent summary">
      <div className="chat-body">
        <AgentText md={m.bodyMd ?? ""} />
        {s && <BoardSummaryBlocks s={s} at={m.createdAt} />}
        {live}
      </div>
    </div>
  );
}

/** The Chief's answer: its text and tool calls, with create_task calls that follow each other folded into one block (HT-29),
 *  the pull requests of the cards it links under it, then its row of buttons. HT-30: a show_progress call shows as the progress block.
 *  HT-39: no head; once it is written, Copy and the time under it (AnswerFoot). */
/** A step of an answer: a tool call that ran or is running. A refused one, one kept for your OK, a progress block and a
 *  Coordinator's question stay rows of their own. */
const isStep = (m: ChatMessage, coordinator?: string) =>
  m.role === "tool" && !progressOf(m) && !(coordinator && askedCall(m)) && ["ok", "running"].includes(toolCard(m).state);

/** T3 Code's work log: an answer's steps fold into one line, "3 steps", where the first was. Open while the answer is
 *  written and closed once it is, unless you clicked it. */
function StepsFold({ steps, live }: { steps: ChatMessage[]; live: boolean }) {
  const [shown, setShown] = useState<boolean | null>(null);
  const open = shown ?? live;
  return (
    <div className="steps-fold">
      <button type="button" className="steps-head" aria-expanded={open} onClick={() => setShown(!open)}>
        {`${steps.length} ${steps.length === 1 ? "step" : "steps"}`}<ChevronRight className="icon sm" />
      </button>
      {open && steps.map((m) => <ToolCard key={m.id} m={m} />)}
    </div>
  );
}

function AgentGroup({ g, live, after, youId }: { g: Group; live?: React.ReactNode; after?: React.ReactNode; youId?: string }) {
  const parts = useMemo(() => foldCardsMade(g.items), [g.items]);
  // the calls drawn as rows: a card made is in its block
  const steps = useMemo(() => parts.flatMap((p) => (p.kind === "message" && isStep(p.m, g.coordinator) ? [p.m] : [])), [parts, g.coordinator]);
  const linked = useMemo(() => linkedCards(g.items.filter((m) => m.role !== "tool").map((m) => m.bodyMd ?? "").join("\n")), [g.items]);
  // HT-149: on the phone the steps that follow each other fold into one line you can open; the blocks stay as they are
  const phone = usePhoneLayout();
  const shown = useMemo(() => (phone ? foldSteps(parts, g.coordinator) : parts), [phone, parts, g.coordinator]);
  return (
    <div className={`chat-group agent${g.coordinator ? " coordinator" : ""}`}>
      <div className="chat-body">
        <FileLinksIn items={g.items}>
          {g.coordinator && <CoordinatorHead projectKey={g.coordinator} />}
          {/* the steps fold: on a phone each run of them (StepsLine, HT-149), else all of an answer's in one (StepsFold) */}
          {shown.map((p) => p.kind === "made" ? <CardsMade key={p.key} cards={p.cards} />
            : p.kind === "steps" ? <StepsLine key={p.key} steps={p.steps} />
            : !phone && p.m.id === steps[0]?.id ? <StepsFold key="steps" steps={steps} live={!!live} />
            : !phone && steps.some((s) => s.id === p.m.id) ? null
            : p.m.role === "tool" ? <ToolOrBlock key={p.m.id} m={p.m} coordinator={g.coordinator} />
            : <AgentText key={p.m.id} md={p.m.bodyMd ?? ""} item={p.m.item} id={p.m.id} who={p.m.item ? messageAsker(p.m) : undefined} />)}
          {live}
          {phone ? linked.length > 0 && <PhoneAnswerCards cards={linked} /> : <>
            {linked.length > 0 && <PullRows cards={linked} />}
            <AnswerRow items={g.items} you={youId} />
          </>}
          {!live && g.items.length > 0 && <AnswerFoot items={g.items} />}
          {after}
        </FileLinksIn>
      </div>
    </div>
  );
}

/** HT-149: an answer's part on the phone: as on the desktop, or the steps that follow each other, folded into one line. */
type ShownPart = AnswerPart | { kind: "steps"; key: string; steps: ChatMessage[] };

/** Whether a tool call shows as a block of its own (ToolOrBlock: a progress block, or under a Coordinator's answer the ask
 *  it made), not as a step. */
const isBlock = (m: ChatMessage, coordinator?: string) => !!progressOf(m) || (!!coordinator && !!askedCall(m));

/** HT-149: the tool calls that follow each other, and aren't blocks, as one part of steps. */
function foldSteps(parts: readonly AnswerPart[], coordinator?: string): ShownPart[] {
  const out: ShownPart[] = [];
  for (const p of parts) {
    if (p.kind !== "message" || p.m.role !== "tool" || isBlock(p.m, coordinator)) { out.push(p); continue; }
    const last = out[out.length - 1];
    if (last?.kind === "steps") last.steps.push(p.m);
    else out.push({ kind: "steps", key: p.m.id, steps: [p.m] });
  }
  return out;
}

/** HT-149: what a run of steps says while folded: its newest step ("Opened task HT-129"), and how many came before it
 *  ("… and 2 more"). */
export function stepsWords(steps: readonly ChatMessage[]): string {
  const c = toolCard(steps[steps.length - 1]!);
  const one = c.label ? `${c.verb} ${c.label}` : c.verb;
  return steps.length > 1 ? `${one} and ${steps.length - 1} more` : one;
}

/** HT-149 (design/pwa-2/README.md, C3): the Chief's steps on the phone, folded into one line in Meta text-3 with a chevron,
 *  like Claude's Thinking and ChatGPT's Thought for 5s; a tap opens them as their tool cards, and closes them again. */
function StepsLine({ steps }: { steps: ChatMessage[] }) {
  const [open, setOpen] = useState(false);
  return (
    <div className={`steps-fold${open ? " open" : ""}`}>
      <button type="button" className="steps-line" aria-expanded={open} onClick={() => setOpen((o) => !o)}
        title={open ? "Hide the steps" : "Show the steps"}>
        <span className="steps-words">{stepsWords(steps)}</span><ChevronRight className="icon sm" aria-hidden="true" />
      </button>
      {open && <div className="steps-list">{steps.map((m) => <ToolCard key={m.id} m={m} />)}</div>}
    </div>
  );
}

/** HT-48: the head over a Coordinator's answer in the main chat: its project's colour dot and "HT Coordinator". A click opens
 *  its conversation in a side panel tab. HT-156: the project's website icon, 16 px, in the dot's place when it has one. */
function CoordinatorHead({ projectKey }: { projectKey: string }) {
  const color = useCoordinators()?.find((c) => c.key === projectKey)?.color;
  const icon = useProjectByKey(projectKey)?.siteIcon;
  const name = coordinatorName(projectKey);
  return (
    <button type="button" className="coord-head" onClick={() => openCoordinatorTab(projectKey)} title={`Open ${name}'s conversation beside the chat`}>
      <ProjectMark icon={icon} color={color} size={16} dot="coord-dot" />{name}
    </button>
  );
}

/** Jeffrey's Reply and Edit (T3 Code's): what the chat you write in does with an answer's text (Reply quotes it in the box)
 *  and with your message (Edit puts it in the box, to send again). None elsewhere: no Reply or Edit under its messages. */
export const MessageActions = createContext<{ reply: (text: string) => void; edit: (m: ChatMessage) => void } | null>(null);

/** HT-39: under a written answer, or one of your messages, one quiet row: Copy, which puts the text (its messages, not its
 *  tool calls) on the clipboard and shows a tick for two seconds, Reply under an answer or Edit under yours, then the
 *  time of its last message. */
const AnswerFoot = memo(function AnswerFoot({ items }: { items: ChatMessage[] }) {
  const [copied, setCopied] = useState(false);
  const act = useContext(MessageActions);
  const mine = items.length === 1 && items[0]!.role === "user";
  const text = useMemo(() => items.filter((m) => m.role !== "tool").map((m) => { const b = m.bodyMd ?? ""; return (editedOf(b)?.text ?? b).trim(); })
    .filter(Boolean).join("\n\n"), [items]);
  const copy = () => navigator.clipboard.writeText(text).then(() => {
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  }, () => {});
  return (
    <div className="answer-foot">
      {text && (
        <button type="button" className="answer-copy" aria-label={copied ? "Copied" : "Copy"} title={copied ? "Copied" : "Copy"} onClick={copy}>
          {copied ? <Check className="icon" /> : <Copy className="icon" />}
        </button>
      )}
      {act && text && !mine && (
        <button type="button" className="answer-copy" aria-label="Reply" title="Reply: quote it in the text box" onClick={() => act.reply(text)}>
          <Reply className="icon" /></button>
      )}
      {act && mine && (
        <button type="button" className="answer-copy" aria-label="Edit" title="Edit: change it and send it again" onClick={() => act.edit(items[0]!)}>
          <Pencil className="icon" /></button>
      )}
      <span className="answer-time">{timeOfDay(items[items.length - 1]!.createdAt)}</span>
    </div>
  );
});

/** HT-30: a show_progress call that ended well shows as the project's progress block, with the numbers it returned then;
 *  any other call (and one still running or refused) as its tool card. HT-82: under a Coordinator's answer in the main chat
 *  (`coordinator`, its project's key), an ask_you call that ended well (HT-81) shows as the block of the ask it made. */
const ToolOrBlock = memo(function ToolOrBlock({ m, coordinator }: { m: ChatMessage; coordinator?: string }) {
  const p = useMemo(() => progressOf(m), [m]);
  const asked = useMemo(() => (coordinator ? askedCall(m) : null), [m, coordinator]);
  if (asked) return <AskBlock id={asked.id} who={asksWho(coordinator)} seed={asked} />;
  return p ? <ProgressBlock p={p} /> : <ToolCard m={m} />;
});
