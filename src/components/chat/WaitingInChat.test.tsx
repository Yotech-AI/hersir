// HT-12 QA: Waiting for you in the chat you write in. Jeffrey's boss (2026-12-21, changed on purpose): on a computer it floats
// in the chat's bottom right corner, over the chat and outside the conversation: the pill on top, whose count is the number
// of blocks, then a row per block and the block up and down are at open; up and down, or a click on a row, go to the block
// they step to (its data-waiting place) there. On a phone it is as before: at the end of the conversation a block per entry
// of waiting(), the pill above the text box, and up and down scroll the chat. With nothing waiting there is no section and
// no count; an earlier chat has neither, and doesn't ask for them. A ready answer on a block goes as the answer to its item,
// and leaves what you typed.
// Rendered to HTML on the server. The chat's scroll box and its page are a stand-in, given to their refs as the elements are
// made (React's JSX runtime is wrapped), so a step can be followed to the block it goes to.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Member, Waiting } from "../../types";

const h = vi.hoisted(() => ({ list: [] as Waiting[], asked: [] as boolean[], calls: [] as [string, unknown[]][], asks: [] as string[],
  scrolled: [] as [string, unknown][],
  pill: null as null | { count: number; step: number; onStep: (n: number) => void; folded?: boolean; onFold?: () => void },
  section: null as null | { list: Waiting[]; step: number; onAnswer: (item: string, text: string) => Promise<void>; onStep?: (n: number) => void; takes?: unknown[] },
  /** HT-142: the shared cards assigned to you that wait for your Take (useWaitingTakes). */
  takes: [] as { workspace: string; cards: unknown[] }[],
  /** The Teams cards each Waiting for you drawn was given, in order. */
  sectionTakes: [] as unknown[] }));
// the chat's scroll box: what it is asked for, and the blocks it scrolls into view
const box = vi.hoisted(() => ({
  querySelector: (sel: string) => { h.asks.push(sel); return { scrollIntoView: (o: unknown) => { h.scrolled.push([sel, o]); } }; },
  scrollTop: 0, scrollHeight: 0, clientHeight: 0, addEventListener: () => {}, removeEventListener: () => {},
}));
const giveBox = vi.hoisted(() => (props: unknown) => {
  const p = props as { className?: string; ref?: { current: unknown } } | null;
  if ((p?.className === "chat-scroll" || p?.className?.startsWith("chat-main")) && p.ref && typeof p.ref === "object") p.ref.current = box;
});
vi.mock("react/jsx-dev-runtime", async (orig) => {
  const R = await orig<typeof import("react/jsx-dev-runtime")>();
  return { ...R, jsxDEV: (type: never, props: unknown, ...rest: never[]) => { giveBox(props); return (R.jsxDEV as (...a: unknown[]) => unknown)(type, props, ...rest); } };
});
vi.mock("react/jsx-runtime", async (orig) => {
  const R = await orig<typeof import("react/jsx-runtime")>();
  const wrap = (f: (...a: unknown[]) => unknown) => (type: unknown, props: unknown, ...rest: unknown[]) => { giveBox(props); return f(type, props, ...rest); };
  return { ...R, jsx: wrap(R.jsx as never), jsxs: wrap(R.jsxs as never) };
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
vi.mock("./useChat", () => ({
  useChat: () => ({ messages: [], draft: "", tool: null, working: false, queue: [], error: null, setWorking: () => {} }),
}));
vi.mock("../../lib/waiting", async (orig) => ({ ...(await orig<typeof import("../../lib/waiting")>()),
  useWaitingItems: () => [], useWaiting: (on: boolean) => { h.asked.push(on); return on ? h.list : []; },
  // HT-62: the thread reads the list with useWaitingRead (its last read apart from a failed one)
  useWaitingRead: (on: boolean) => { h.asked.push(on); const list = on ? h.list : []; return { list, read: list }; } }));
vi.mock("../MarkdownEditor", () => ({ MarkdownEditor: () => <div data-editor="" /> }));
// the next frame: at once (in the corner a step scrolls to its block once it is drawn)
vi.stubGlobal("requestAnimationFrame", (f: (t: number) => void) => { f(0); return 0; });
// HT-152 QA: usePhoneLayout's answer; the desktop's unless a test says phone
const layout = vi.hoisted(() => ({ phone: false }));
vi.mock("../phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => layout.phone, useVisualViewport: () => {} }));
vi.mock("../../lib/useTeams", async (orig) => ({ ...(await orig<object>()), useWaitingTakes: () => h.takes }));
vi.mock("./WaitingForYou", async (orig) => {
  const real = await orig<typeof import("./WaitingForYou")>();
  return {
    WaitingForYou: (p: Parameters<typeof real.WaitingForYou>[0]) => { h.section = p; h.sectionTakes.push(p.takes); return real.WaitingForYou(p); },
    WaitingPill: (p: Parameters<typeof real.WaitingPill>[0]) => { h.pill = p; return real.WaitingPill(p); },
    WaitingAsk: real.WaitingAsk, WaitingSheet: real.WaitingSheet,
  };
});

const { ChatThread } = await import("./ChatThread");

const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: false, allowedTools: [], chatEnabled: true } as Member;
const entry = (n: number, o: Partial<Waiting> = {}): Waiting => ({ id: `hold:t${n}`, kind: "hold", project: { id: "p1", name: "billing" },
  card: { id: `BILL-${n}`, title: `Card ${n}` }, title: "billing has a card on hold", text: `Why ${n}`, since: n,
  links: [{ card: { id: `BILL-${n}`, title: `Card ${n}` }, pullRequest: null }], ...o });
const thread = (o: { readOnly?: boolean; threadId?: string | null } = {}) =>
  renderToStaticMarkup(<ChatThread threadId={o.threadId === undefined ? "c1" : o.threadId} agent={lead} readOnly={o.readOnly} />).replace(/<!-- -->/g, "");
const blocks = (html: string) => html.split('<section class="waiting-block').length - 1;
const rows = (html: string) => html.split('<button type="button" class="wf-row"').length - 1;

beforeEach(() => {
  Object.assign(h, { list: [entry(1), entry(2), entry(3)], asked: [], calls: [], asks: [], scrolled: [], pill: null, section: null, takes: [], sectionTakes: [] });
  layout.phone = false;
});

describe("Waiting for you in the chat you write in, on a computer: in the bottom right corner", () => {
  it("floats over the chat, outside the conversation: the pill with the count on top, then a row per block and the one it is at open", () => {
    const html = thread();
    expect(h.asked).toEqual([true]);
    expect(blocks(html)).toBe(1);
    expect(rows(html)).toBe(2);
    expect(html).toContain('<button type="button" class="wf-count">3 waiting for you</button>');
    expect(html).toContain('<span class="wf-step" aria-live="polite">1 of 3</span>');
    // after the conversation, at the top of the box's part of the page; the pill, then the section, then the box
    const composer = html.indexOf('<div class="chat-composer">'), corner = html.indexOf('<div class="waiting-corner">');
    const pill = html.indexOf('class="waiting-pill"'), section = html.indexOf('<section class="waiting-for-you"'), editor = html.indexOf("data-editor");
    expect(composer).toBeGreaterThan(html.indexOf('class="chat-scroll"'));
    expect(corner).toBe(composer + '<div class="chat-composer">'.length);
    expect(pill).toBeGreaterThan(corner);
    expect(section).toBeGreaterThan(pill);
    expect(editor).toBeGreaterThan(section);
    // the first block is the one the pill is at, open; it starts open without a measured window (a test's)
    expect(html).toContain('<section class="waiting-block current" data-waiting="0"');
    expect(h.pill!.count).toBe(h.section!.list.length);
    expect(h.pill!.folded).toBe(false);
    expect(typeof h.pill!.onFold).toBe("function");
  });

  it("the count is always the number of blocks: the one open and the rows", () => {
    for (const n of [1, 2, 5, 12]) {
      h.list = Array.from({ length: n }, (_, i) => entry(i + 1));
      const html = thread();
      expect(blocks(html)).toBe(1);
      expect(rows(html)).toBe(n - 1);
      expect(html).toContain(`>${n} waiting for you</button>`);
      expect(html).toContain(`>1 of ${n}</span>`);
    }
  });

  it("up and down, and a click on a row, go to the block they step to, and stop at the ends", () => {
    thread();
    const pill = h.pill!;
    expect(h.section!.onStep).toBe(pill.onStep);
    pill.onStep(1);
    pill.onStep(2);
    pill.onStep(5);
    pill.onStep(-1);
    expect(h.asks).toEqual(['[data-waiting="1"]', '[data-waiting="2"]', '[data-waiting="2"]', '[data-waiting="0"]']);
    expect(h.scrolled.map(([, o]) => o)).toEqual(Array(4).fill({ block: "nearest", behavior: "smooth" }));
    // each place asked for is a block's or a row's
    const html = thread();
    for (const sel of new Set(h.asks)) expect(html).toContain(sel.slice(1, -1));
  });
});

// On a phone the corner isn't there: Waiting for you is at the end of the chat, every block open (HT-152 below has the rest:
// no pill, no Hide for later).
// HT-142 in the corner: with Teams on, the shared cards assigned to you are at the top of Waiting for you, also when nothing
// else waits; then the corner holds them alone, open, as the pill (which unfolds it) shows nothing
describe("Teams' cards to take, in the corner", () => {
  it("is there with them alone, open; with other things too, they go to Waiting for you", () => {
    h.takes = [{ workspace: "Acme", cards: [] }];
    h.list = [];
    let html = thread();
    expect(html).toContain('<div class="waiting-corner"');
    expect(html).not.toContain("waiting-corner folded");
    h.list = [entry(1)];
    html = thread();
    expect(h.sectionTakes).toEqual([h.takes, h.takes]);
    // what an answer asks before a tool runs is in the sheet, which folds the corner, but not one holding only these
    h.list = [entry(1, { id: "permission:chat-run-1:req-1", kind: "permission", card: undefined, title: "The Chief asks to use Read" })];
    html = thread();
    expect(html).toContain("waiting-sheet");
    expect(html).toContain('<div class="waiting-corner"');
    expect(html).not.toContain("waiting-corner folded");
    h.takes = [];
    h.list = [];
    expect(thread()).not.toContain("waiting-corner");
  });
});

describe("Waiting for you in the chat you write in, on a phone: at the end of the chat", () => {
  beforeEach(() => { layout.phone = true; });

  it("has no corner, no rows and no fold: every block is open", () => {
    const html = thread();
    expect(html).not.toContain("waiting-corner");
    expect(rows(html)).toBe(0);
    expect(blocks(html)).toBe(3);
    expect(h.pill).toBeNull();
    expect(h.section!.onStep).toBeUndefined();
  });
});

describe("Waiting for you, wherever it is", () => {
  it("with nothing waiting there is no section and no count", () => {
    h.list = [];
    const html = thread();
    expect(html).not.toContain("waiting-for-you");
    expect(html).not.toContain("waiting-pill");
    expect(html).not.toContain("waiting for you");
    expect(html).not.toContain("Waiting for you");
  });

  it("an earlier chat, or one not made yet, shows neither and doesn't ask for them", () => {
    const earlier = thread({ readOnly: true });
    expect(earlier).not.toContain("waiting-for-you");
    expect(earlier).not.toContain("waiting-pill");
    const none = thread({ threadId: null });
    expect(none).not.toContain("waiting-for-you");
    expect(none).not.toContain("waiting-pill");
    expect(h.asked).toEqual([false, false]);
  });

  it("a ready answer on a block goes as the answer to its item, in this chat", async () => {
    thread();
    await h.section!.onAnswer("m1", "Keep them, take the links out");
    expect(h.calls).toEqual([["sendChat", ["c1", "Keep them, take the links out", null, [], "m1"]]]);
  });
});

describe("HT-152: on a phone, no pill above the text box", () => {
  it("the pill (\"3 waiting for you · 1 of 3\") is gone; the blocks stay at the chat's end, where they were asked", () => {
    layout.phone = true;
    const html = thread();
    expect(html).not.toContain("waiting-pill");
    expect(html).not.toContain("wf-count");
    expect(html).not.toContain("wf-step");
    expect(html).not.toContain("3 waiting for you");
    expect(h.pill).toBeNull();
    // the blocks are still at the end of the conversation, before the text box
    expect(blocks(html)).toBe(3);
    const section = html.indexOf('<section class="waiting-for-you"'), editor = html.indexOf("data-editor");
    expect(section).toBeGreaterThan(html.indexOf('class="chat-scroll"'));
    expect(section).toBeLessThan(editor);
    // no Hide for later (nothing on a phone could show them again), and no block is marked as the pill's
    expect(html).not.toContain("Hide for later");
    expect(html).not.toContain("waiting-block current");
  });

  it("on the desktop the pill and Hide for later stay", () => {
    const html = thread();
    expect(html).toContain('class="waiting-pill"');
    expect(html).toContain("Hide for later");
  });
});
