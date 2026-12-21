// HT-12 QA: Waiting for you in the chat you write in. At the end of the conversation the section with a block per entry of
// waiting(); above the text box the pill, whose count is the number of blocks; up and down scroll the chat to the block they
// step to (its data-waiting place). With nothing waiting there is no section and no count; an earlier chat has neither, and
// doesn't ask for them. A ready answer on a block goes as the answer to its item, and leaves what you typed.
// Rendered to HTML on the server. The chat's scroll box is a stand-in, given to its ref as the element is made (React's JSX
// runtime is wrapped), so a step can be followed to the block it scrolls to.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Member, Waiting } from "../../types";

const h = vi.hoisted(() => ({ list: [] as Waiting[], asked: [] as boolean[], calls: [] as [string, unknown[]][], asks: [] as string[],
  scrolled: [] as [string, unknown][], pill: null as null | { count: number; step: number; onStep: (n: number) => void },
  section: null as null | { list: Waiting[]; step: number; onAnswer: (item: string, text: string) => Promise<void> } }));
// the chat's scroll box: what it is asked for, and the blocks it scrolls into view
const box = vi.hoisted(() => ({
  querySelector: (sel: string) => { h.asks.push(sel); return { scrollIntoView: (o: unknown) => { h.scrolled.push([sel, o]); } }; },
  scrollTop: 0, scrollHeight: 0, clientHeight: 0, addEventListener: () => {}, removeEventListener: () => {},
}));
const giveBox = vi.hoisted(() => (props: unknown) => {
  const p = props as { className?: string; ref?: { current: unknown } } | null;
  if (p?.className === "chat-scroll" && p.ref && typeof p.ref === "object") p.ref.current = box;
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
// HT-152 QA: usePhoneLayout's answer; the desktop's unless a test says phone
const layout = vi.hoisted(() => ({ phone: false }));
vi.mock("../phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => layout.phone, useVisualViewport: () => {} }));
vi.mock("./WaitingForYou", async (orig) => {
  const real = await orig<typeof import("./WaitingForYou")>();
  return {
    WaitingForYou: (p: Parameters<typeof real.WaitingForYou>[0]) => { h.section = p; return real.WaitingForYou(p); },
    WaitingPill: (p: Parameters<typeof real.WaitingPill>[0]) => { h.pill = p; return real.WaitingPill(p); },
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

beforeEach(() => {
  Object.assign(h, { list: [entry(1), entry(2), entry(3)], asked: [], calls: [], asks: [], scrolled: [], pill: null, section: null });
  layout.phone = false;
});

describe("Waiting for you in the chat you write in", () => {
  it("is at the end of the conversation, and the pill with the count of its blocks is above the text box", () => {
    const html = thread();
    expect(h.asked).toEqual([true]);
    expect(blocks(html)).toBe(3);
    expect(html).toContain('<button type="button" class="wf-count" title="Go to it in the chat">3 waiting for you</button>');
    expect(html).toContain('<span class="wf-step" aria-live="polite">1 of 3</span>');
    // in the scrolling conversation, after the messages; the pill above the text box, outside it
    const scroll = html.indexOf('class="chat-scroll"'), section = html.indexOf('<section class="waiting-for-you"'), pill = html.indexOf('class="waiting-pill"');
    const editor = html.indexOf("data-editor");
    expect(scroll).toBeGreaterThanOrEqual(0);
    expect(section).toBeGreaterThan(scroll);
    expect(pill).toBeGreaterThan(section);
    expect(pill).toBeLessThan(editor);
    expect(html.slice(section, pill)).toContain('class="chat-composer');
    // the first block is the one the pill is at
    expect(html).toContain('<section class="waiting-block current" data-waiting="0"');
    expect(h.pill!.count).toBe(h.section!.list.length);
  });

  it("the count is always the number of blocks", () => {
    for (const n of [1, 2, 5, 12]) {
      h.list = Array.from({ length: n }, (_, i) => entry(i + 1));
      const html = thread();
      expect(blocks(html)).toBe(n);
      expect(html).toContain(`>${n} waiting for you</button>`);
      expect(html).toContain(`>1 of ${n}</span>`);
    }
  });

  it("up and down scroll the chat to the block they step to, and stop at the ends", () => {
    thread();
    const pill = h.pill!;
    pill.onStep(1);
    pill.onStep(2);
    pill.onStep(5);
    pill.onStep(-1);
    expect(h.asks).toEqual(['[data-waiting="1"]', '[data-waiting="2"]', '[data-waiting="2"]', '[data-waiting="0"]']);
    expect(h.scrolled.map(([, o]) => o)).toEqual(Array(4).fill({ block: "nearest", behavior: "smooth" }));
    // each place asked for is a block's
    const html = thread();
    for (const sel of new Set(h.asks)) expect(html).toContain(sel.slice(1, -1).replace(/"/g, '"'));
  });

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
