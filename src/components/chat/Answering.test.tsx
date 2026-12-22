// HT-7 QA: answering what the Chief asked, in the chat at #/chat?item=<id>. Above the text box a bar says what your next message
// answers, with its cards and its ready answers. A ready answer goes as the Chief wrote it and leaves what you typed and the
// files you added; what you type goes as the answer too. Once the item no longer waits, the bar is gone and a message answers
// nothing. Above the Chief's message: what it asks and the cards; HT-82: its ask block, with the message's text inside.
// Rendered to HTML on the server; the clicks and Enter are the handlers the bar and the text box were given.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { isValidElement, type ReactElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatItem, ChatMessage, Member } from "../../types";

const h = vi.hoisted(() => ({ calls: [] as [string, unknown[]][], fails: null as string | null, items: null as unknown[] | null, asked: [] as boolean[],
  files: [] as string[], cleared: 0, typed: "", enter: null as null | ((md: string) => void), working: false }));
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
      if (k !== "sendChat" && k !== "dismissItem") return new Promise(() => {});
      h.calls.push([k, a]);
      return h.fails ? Promise.reject(h.fails) : Promise.resolve("c1");
    };
  }
  return out;
});
vi.mock("./useChat", () => ({
  useChat: () => ({ messages: [], draft: "", tool: null, working: h.working, queue: [], error: null, setWorking: () => {} }),
}));
// HT-12: the thread reads waiting() too (the blocks under Waiting for you), here nothing waits there; the rest of lib/waiting is real
vi.mock("../../lib/waiting", async (orig) => ({ ...(await orig<typeof import("../../lib/waiting")>()),
  useWaitingItems: (on: boolean) => { h.asked.push(on); return on ? h.items : []; }, useWaiting: () => [] }));
vi.mock("../MarkdownEditor", () => ({ MarkdownEditor: ({ onEnter }: { onEnter?: (md: string) => void }) => { h.enter = onEnter ?? null; return <div data-editor="" />; } }));

const real = await vi.importActual<typeof import("./Answering")>("./Answering");
const bar = vi.hoisted(() => ({ props: null as null | { onAnswer: (t: string) => void; disabled: boolean } }));
vi.mock("./Answering", async (orig) => {
  const { Answering } = await orig<typeof import("./Answering")>();
  return { Answering: (p: Parameters<typeof Answering>[0]) => { bar.props = p; return Answering(p); } };
});
const { ChatThread } = await import("./ChatThread");
const { onDraftCleared, readDraft, resetDrafts, saveDraft } = await import("../../lib/drafts");
// HT-85: the box of the chat c1 is told when its draft is cleared (a send that worked): it empties
let stopCleared: () => void = () => {};
const { MessageGroup } = await import("./ChatMessage");

const lead = (status = "active") => ({ actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "lead", status, isLead: false, allowedTools: [], chatEnabled: true }) as Member;
const READY = "Use *CSV*,  \"now\"";
const item = (o: Partial<ChatItem> = {}): ChatItem => ({ id: "m1", threadId: "c1", bodyMd: "Which format?", createdAt: 0, kind: "question", title: "CSV or JSON?",
  taskIds: ["t1", "t2"], tasks: ["KADE-1", "KADE-2"], answers: [READY, "Wait"], waiting: true, answer: null, closed: null, recommended: null, ...o });
// the files added to the message, which a server render can't add (HT-85: the composer holds them): the box's draft has them
// when it is drawn
function withFiles() {
  if (h.files.length) saveDraft("c1", { text: "", files: h.files, pasted: [] });
  h.files = [];
}
const thread = (at: string | undefined = "m1", status?: string) => { withFiles(); return renderToStaticMarkup(<ChatThread threadId="c1" agent={lead(status)} item={at} />); };
const settled = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  resetDrafts();
  stopCleared();
  stopCleared = onDraftCleared("c1", () => { h.cleared++; });
  Object.assign(h, { calls: [], fails: null, items: [item()], asked: [], files: [], cleared: 0, typed: "", enter: null, working: false });
  bar.props = null;
});

describe("the bar above the text box", () => {
  it("says what your next message answers, with its cards and ready answers", () => {
    const html = thread();
    expect(html).toContain('<div class="chat-banner answering" role="group" aria-label="What you answer">');
    expect(html).toMatch(/>Question<\/span><span class="answering-what"><b>CSV or JSON\?<\/b><span class="id">KADE-1<\/span><span class="id">KADE-2<\/span><\/span>/);
    expect(html).toContain('aria-label="Dismiss CSV or JSON?"');
    expect([...html.matchAll(/title="Sends this answer">([^<]*)<\/button>/g)].map((m) => m[1])).toEqual(["Use *CSV*,  &quot;now&quot;", "Wait"]);
    expect(html.indexOf("answering")).toBeLessThan(html.indexOf("data-editor"));
    h.items = [item({ kind: "approval", answers: [] })];
    const plain = thread();
    expect(plain).toContain(">Approval</span>");
    expect(plain).not.toContain("answering-ready");
    // Chief questions: a click can't answer several picks or several questions, so those are answered on the ask itself
    const q = (multiple: boolean) => ({ question: "", answers: [{ label: READY }, { label: "Wait" }], multiple });
    h.items = [item({ questions: [q(true)] })];
    expect(thread()).not.toContain("answering-ready");
    h.items = [item({ questions: [{ ...q(false), question: "Format?" }, { ...q(false), question: "When?" }] })];
    expect(thread()).not.toContain("answering-ready");
    h.items = [item({ questions: [{ ...q(false), answers: [{ label: READY, description: "One line" }, { label: "Wait" }] }] })];
    expect(thread().match(/title="Sends this answer"/g)).toHaveLength(2);
  });

  it("isn't there without an item in the address, for one that no longer waits, or one asked in another chat", () => {
    // no item in the address. HT-45: the chat you write in still reads what the Chief asked, so a ready answer to a
    // Coordinator's question under Waiting for you isn't taken for this chat's answer starting; an earlier chat doesn't.
    const none = renderToStaticMarkup(<ChatThread threadId="c1" agent={lead()} />);
    expect(none).not.toContain("What you answer");
    expect(h.asked).toEqual([true]);
    expect(renderToStaticMarkup(<ChatThread threadId="c1" agent={lead()} readOnly />)).not.toContain("What you answer");
    expect(h.asked).toEqual([true, false]);
    expect(thread("m2")).not.toContain("What you answer");
    h.items = [item({ threadId: "c2" })];
    expect(thread()).not.toContain("What you answer");
    h.items = null;
    expect(thread()).not.toContain("What you answer");
  });

  it("has its ready answers off while the Chief is paused", () => {
    expect(thread("m1", "paused").match(/title="Sends this answer" disabled=""/g)).toHaveLength(2);
  });

  /** The bar's own buttons, by what they are called. */
  const buttons = (over: Partial<Parameters<typeof real.Answering>[0]>) => {
    let tree: ReactNode = null;
    const Probe = () => (tree = real.Answering({ item: item(), disabled: false, onAnswer: () => {}, onError: () => {}, ...over }));
    renderToStaticMarkup(<Probe />);
    const all: ReactElement<{ onClick: () => void; children?: ReactNode; "aria-label"?: string }>[] = [];
    const walk = (n: ReactNode): void => {
      if (Array.isArray(n)) n.forEach(walk);
      else if (isValidElement<{ children?: ReactNode }>(n)) { if (n.type === "button") all.push(n as never); walk(n.props.children); }
    };
    walk(tree);
    return all;
  };

  it("× dismisses it, and says so when that fails; a click on a ready answer gives it as written", async () => {
    const said: string[] = [];
    const answered: string[] = [];
    const [x, first] = buttons({ onAnswer: (t) => answered.push(t), onError: (e) => said.push(e) });
    x.props.onClick();
    await settled();
    expect(h.calls).toEqual([["dismissItem", ["m1"]]]);
    h.fails = "The computer is offline.";
    x.props.onClick();
    await settled();
    expect(said).toEqual(["The computer is offline."]);
    first.props.onClick();
    expect(answered).toEqual([READY]);
  });
});

describe("sending the answer", () => {
  it("a ready answer goes as written, for the item, without the files you added, and keeps what you typed", async () => {
    h.files = ["/tmp/plan.pdf"];
    h.typed = "half a sentence";
    expect(thread()).toContain("plan.pdf");
    bar.props!.onAnswer(READY);
    await settled();
    expect(h.calls).toEqual([["sendChat", ["c1", READY, null, [], "m1"]]]);
    expect(h.cleared).toBe(0);
    // HT-85: the box's draft, with the file you added, stays for a next message
    expect(readDraft("c1")?.files).toEqual(["/tmp/plan.pdf"]);
  });

  it("also while the Chief answers: it waits in the queue as your message", async () => {
    h.working = true;
    thread();
    expect(bar.props!.disabled).toBe(false);
    bar.props!.onAnswer("Wait");
    await settled();
    expect(h.calls).toEqual([["sendChat", ["c1", "Wait", null, [], "m1"]]]);
  });

  it("what you type answers it too, with your files, and empties the box", async () => {
    h.files = ["/tmp/plan.pdf"];
    thread();
    h.enter!("JSON, see the plan");
    await settled();
    expect(h.calls).toEqual([["sendChat", ["c1", "JSON, see the plan", null, ["/tmp/plan.pdf"], "m1"]]]);
    expect(h.cleared).toBe(1);
    // HT-85: and its draft
    expect(readDraft("c1")).toBeNull();
  });

  it("a message answers nothing once the item no longer waits, and a send that fails keeps what you typed", async () => {
    h.items = [];
    thread();
    h.enter!("Thanks");
    await settled();
    expect(h.calls).toEqual([["sendChat", ["c1", "Thanks", null, []]]]);
    h.cleared = 0;
    h.fails = "You answered this already.";
    h.enter!("JSON");
    await settled();
    expect(h.cleared).toBe(0);
  });
});

describe("the Chief's message in the chat", () => {
  const message = (o: Partial<ChatMessage>): ChatMessage => ({ id: "m1", threadId: "c1", role: "agent", authorId: "lead", authorName: "Chief", bodyMd: "I recommend CSV.", createdAt: 0, ...o });
  const render = (m: ChatMessage) => renderToStaticMarkup(<MessageGroup g={{ side: "agent", key: "g", at: 0, author: "Chief", items: [m] }} agentRole="lead" />);
  // HT-82 changed this on purpose: what it asks is its ask block (AskBlock) in place of the line above its text: its head with
  // the title, "Approval · The Chief asks" and the cards, then its text inside the block. Once answered it folds to one line.
  it("is its ask block: the title, what it asks, the cards, then its text; after your answer one folded line; any other message has none", () => {
    const { id: _id, threadId: _thread, bodyMd: _body, createdAt: _at, ...ask } = item({ kind: "approval" });
    const html = render(message({ item: ask }));
    expect(html).not.toContain("msg-ask");
    expect(html).toContain('<section class="ask-block" aria-label="CSV or JSON?">');
    expect(html).toContain('<b class="ask-title">CSV or JSON?</b><span class="ask-who">Approval · The Chief asks</span>');
    expect(html).toContain("lucide-shield-check");
    // its cards are chips in its head once they are read (HT-70's links, WaitingLinks.test.tsx)
    expect(html.indexOf("ask-head")).toBeLessThan(html.indexOf("I recommend CSV."));
    expect(html).toMatch(/<div class="ask-text"><div class="prose"><p>I recommend CSV.<\/p><\/div><\/div>/);
    // answered (until chatItem says with what): one line that opens it again
    const done = render(message({ item: { ...ask, waiting: false, answeredAt: 5 } }));
    expect(done).toContain('<section class="ask-block folded" aria-label="CSV or JSON?"><button type="button" class="ask-fold" aria-expanded="false" title="Show what was asked">');
    expect(done).toContain('<span class="ask-fold-line">You answered it</span>');
    expect(done).not.toContain("I recommend CSV.");
    for (const none of [null, undefined]) expect(render(message({ item: none }))).not.toContain("ask-block");
  });
});
