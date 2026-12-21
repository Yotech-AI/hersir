// HT-45 QA: answering a project's Coordinator from the main chat. Answer on "HT's Coordinator asks" under Waiting for you opens
// the main chat at #/chat?item=<id> (its question isn't among what the Chief asked, so useItemChat gives the main chat). There
// the bar above the text box says what the next message answers, and what you type goes, with the files you added, as the
// answer to that item: the app sends it to the Coordinator's thread, where its next turn starts. The main chat doesn't show
// itself answering for it (no working state of its own), nor for a ready answer on the Coordinator's block; for what the Chief
// asked it does, as before. A held call, an item that no longer waits and an earlier chat answer nothing.
// Rendered to HTML on the server; Enter and the ready answers are the handlers the text box, the bar and the block were given.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatItem, Member, Waiting } from "../../types";

const h = vi.hoisted(() => ({ calls: [] as [string, unknown[]][], items: [] as unknown[] | null, waits: [] as unknown[], set: [] as boolean[],
  files: [] as string[], cleared: 0, typed: "", enter: null as null | ((md: string) => void), working: false,
  bar: null as null | { onAnswer: (t: string) => void }, section: null as null | { onAnswer: (item: string, text: string) => Promise<void> } }));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  // the composer's text, as the thread reaches it; its files are the composer's own (HT-85: from its draft, see `thread`).
  // HT-85: a send that worked empties the box by clearing its draft, which tells the box (`h.cleared`, see beforeEach)
  const useImperativeHandle = ((ref: { current: unknown } | null, make: () => object) => {
    const box = make();
    if (ref && "clear" in box) ref.current = { ...box, text: () => h.typed, set: () => {} };
  }) as typeof R.useImperativeHandle;
  return { ...R, useImperativeHandle, default: { ...R, useImperativeHandle } };
});
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => {
      if (k !== "sendChat") return new Promise(() => {});
      h.calls.push([k, a]);
      return Promise.resolve("c1");
    };
  }
  return out;
});
// whether the main chat shows itself answering (Stop, the working state): what it is told by setWorking
vi.mock("./useChat", () => ({
  useChat: () => ({ messages: [], draft: "", tool: null, working: h.working, queue: [], error: null, setWorking: (w: boolean) => { h.set.push(w); } }),
}));
// what the Chief asked (waitingItems) and everything that waits (waiting()); the rest of lib/waiting is real
vi.mock("../../lib/waiting", async (orig) => ({ ...(await orig<typeof import("../../lib/waiting")>()),
  useWaitingItems: (on: boolean) => (on ? h.items : []), useWaiting: (on: boolean) => (on ? h.waits : []),
  // HT-62: the thread reads the list with useWaitingRead (its last read apart from a failed one)
  useWaitingRead: (on: boolean) => { const list = on ? h.waits : []; return { list, read: list }; } }));
vi.mock("../MarkdownEditor", () => ({ MarkdownEditor: ({ onEnter }: { onEnter?: (md: string) => void }) => { h.enter = onEnter ?? null; return <div data-editor="" />; } }));
vi.mock("./Answering", async (orig) => {
  const { Answering } = await orig<typeof import("./Answering")>();
  return { Answering: (p: Parameters<typeof Answering>[0]) => { h.bar = p; return Answering(p); } };
});
vi.mock("./WaitingForYou", async (orig) => {
  const real = await orig<typeof import("./WaitingForYou")>();
  return { ...real, WaitingForYou: (p: Parameters<typeof real.WaitingForYou>[0]) => { h.section = p; return real.WaitingForYou(p); } };
});

const { ChatThread } = await import("./ChatThread");
const { onDraftCleared, readDraft, resetDrafts, saveDraft } = await import("../../lib/drafts");
// HT-85: the box of the chat c1 is told when its draft is cleared (a send that worked): it empties
let stopCleared: () => void = () => {};

const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: false, allowedTools: [], chatEnabled: true } as Member;
/** HT's Coordinator's question, as Waiting for you lists it (waiting()). */
const asks = (o: Partial<Waiting> = {}): Waiting => ({ id: "q1", kind: "question", project: { id: "p-ht", name: "Hersir trimmed" },
  card: { id: "HT-1", title: "Export" }, title: "HT's Coordinator asks", text: "Which columns should the export have?", since: 42,
  links: [{ card: { id: "HT-1", title: "Export" }, pullRequest: null }], ...o });
/** What the Chief asked in the main chat (waitingItems). */
const chiefAsks = (o: Partial<ChatItem> = {}): ChatItem => ({ id: "m1", threadId: "c1", bodyMd: "Which format?", createdAt: 0, kind: "question", title: "CSV or JSON?",
  taskIds: [], tasks: [], answers: ["CSV"], waiting: true, answer: null, closed: null, recommended: null, ...o });
// the files added to the message, which a server render can't add (HT-85: the composer holds them): the box's draft has them
// when it is drawn
function withFiles() {
  if (h.files.length) saveDraft("c1", { text: "", files: h.files, pasted: [] });
  h.files = [];
}
const thread = (item?: string, readOnly = false) => { withFiles(); return renderToStaticMarkup(<ChatThread threadId="c1" agent={lead} item={item} readOnly={readOnly} />).replace(/<!-- -->/g, ""); };
const settled = () => new Promise((r) => setTimeout(r, 0));
const BAR = 'aria-label="What you answer"';

beforeEach(() => {
  resetDrafts();
  stopCleared();
  stopCleared = onDraftCleared("c1", () => { h.cleared++; });
  Object.assign(h, { calls: [], items: [], waits: [asks()], set: [], files: [], cleared: 0, typed: "", enter: null, working: false, bar: null, section: null });
});

describe("Answer on HT's Coordinator's question, in the main chat", () => {
  it("the bar above the text box says the next message answers it, with its card; it has no ready answers", () => {
    const html = thread("q1");
    expect(html).toContain(BAR);
    expect(html).toMatch(/>Question<\/span><span class="answering-what"><b>HT&#x27;s Coordinator asks<\/b><span class="id">HT-1<\/span><\/span>/);
    expect(html).not.toContain('title="Sends this answer"');
    expect(html.indexOf(BAR)).toBeLessThan(html.indexOf("data-editor"));
  });

  it("what you type goes as its answer, with your files, and empties the box; the main chat doesn't show itself answering", async () => {
    h.files = ["/tmp/columns.txt"];
    thread("q1");
    h.enter!("These three, see the file");
    await settled();
    expect(h.calls).toEqual([["sendChat", ["c1", "These three, see the file", null, ["/tmp/columns.txt"], "q1"]]]);
    expect(h.cleared).toBe(1);
    // HT-85: and its draft
    expect(readDraft("c1")).toBeNull();
    expect(h.set).toEqual([]);
  });

  it("a ready answer in the bar goes as written, as its answer, and the main chat doesn't show itself answering", async () => {
    h.waits = [asks({ answers: ["CSV", "JSON"] })];
    h.typed = "half a sentence";
    // the bar's (the block under Waiting for you, above it in the chat, has them too)
    const html = thread("q1");
    expect(html.slice(html.indexOf(BAR)).match(/title="Sends this answer">([^<]*)</g)).toEqual(['title="Sends this answer">CSV<', 'title="Sends this answer">JSON<']);
    h.bar!.onAnswer("JSON");
    await settled();
    expect(h.calls).toEqual([["sendChat", ["c1", "JSON", null, [], "q1"]]]);
    expect(h.cleared).toBe(0);
    expect(h.set).toEqual([]);
  });

  it("what the Chief asked in this chat is answered as before: the main chat shows itself answering", async () => {
    h.items = [chiefAsks()];
    h.waits = [asks(), asks({ id: "m1", title: "The Chief asks" })];
    const html = thread("m1");
    expect(html).toContain("<b>CSV or JSON?</b>");
    h.enter!("JSON");
    await settled();
    expect(h.calls).toEqual([["sendChat", ["c1", "JSON", null, [], "m1"]]]);
    expect(h.set).toEqual([true]);
  });
});

// the ask waits in the sheet above the text box; a card on hold beside it keeps Waiting for you, with its blocks' answers, on
// the page (on a computer it is drawn in the corner only when something is in it)
const HELD: Waiting = { id: "hold:t9", kind: "hold", title: "Hersir trimmed has a card on hold", text: "Why", since: 1, links: [] };

describe("a ready answer on a block under Waiting for you", () => {
  it("for HT's Coordinator's question goes as its answer, and the main chat doesn't show itself answering", async () => {
    h.waits = [HELD, asks({ answers: ["CSV", "JSON"] })];
    thread();
    await h.section!.onAnswer("q1", "CSV");
    expect(h.calls).toEqual([["sendChat", ["c1", "CSV", null, [], "q1"]]]);
    expect(h.set).toEqual([]);
  });

  it("for what the Chief asked, the main chat shows itself answering, as before", async () => {
    h.items = [chiefAsks()];
    h.waits = [HELD, asks({ id: "m1", title: "The Chief asks", answers: ["CSV"] })];
    thread();
    await h.section!.onAnswer("m1", "CSV");
    expect(h.calls).toEqual([["sendChat", ["c1", "CSV", null, [], "m1"]]]);
    expect(h.set).toEqual([true]);
  });
});

describe("no message answers", () => {
  it("a call HT's Coordinator keeps for your OK: Approve does that, not a message", async () => {
    h.waits = [asks({ id: "call:p1", kind: "approval", title: "HT's Coordinator waits for your OK" })];
    expect(thread("call:p1")).not.toContain(BAR);
    h.enter!("Go ahead");
    await settled();
    expect(h.calls).toEqual([["sendChat", ["c1", "Go ahead", null, []]]]);
    expect(h.set).toEqual([true]);
  });

  it("its question once it waits no longer (answered or dismissed, here or on another device)", async () => {
    h.waits = [];
    expect(thread("q1")).not.toContain(BAR);
    h.enter!("Thanks");
    await settled();
    expect(h.calls).toEqual([["sendChat", ["c1", "Thanks", null, []]]]);
  });

  it("its question in an earlier chat, which has no text box", () => {
    const html = thread("q1", true);
    expect(html).not.toContain(BAR);
    expect(h.bar).toBeNull();
  });
});
