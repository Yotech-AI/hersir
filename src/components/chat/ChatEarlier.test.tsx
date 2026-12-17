// HT-9 QA: the conversation of the one chat and of an earlier one (components/chat/ChatThread.tsx). An earlier chat says "An
// earlier chat. Read only." with the way back, above its messages, and can't be written in: no text box, no Send, no drop, no
// editing of a queued message, no Send now for one of yours. What waits for your OK there still has Approve and Discard, a
// queued message can be removed, and in the chat Claude Desktop writes in Send now and Stop stay. The main chat has a link to
// Earlier chats above its first message while there are any. Each day starts with its line, and a message has its time of day.
// HT-39 changed this on purpose (Figma frame 01): the time is under the Chief's answer only, after its Copy; yours has none.
// Rendered to HTML on the server with the conversation handed in; scrolling, the focus and the pages are ChatVirtual.test.tsx's.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage, ChatThread as Thread, Member, PendingAction, QueuedMessage } from "../../types";

vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
const chat = vi.hoisted(() => ({ now: {} as Record<string, unknown> }));
vi.mock("./useChat", () => ({ useChat: () => chat.now }));
const drop = vi.hoisted(() => ({ on: [] as (boolean | undefined)[] }));
vi.mock("../../lib/useDropZone", () => ({ useDropZone: (_zone: unknown, _add: unknown, o?: { on?: boolean }) => { drop.on.push(o?.on); return false; } }));

const { ChatThread } = await import("./ChatThread");

const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "chief", status: "active", isLead: false, allowedTools: [],
  chatEnabled: true } as Member;
const thread = (o: Partial<Thread> = {}): Thread => ({ id: "c1", agentId: "lead", title: "An old plan", createdAt: 0, updatedAt: 0, costUsdMicros: 0,
  inputTokens: 0, outputTokens: 0, ...o });
/** `h`:`min` today, or `days` ago. */
const at = (h: number, min = 0, days = 0) => { const d = new Date(); d.setDate(d.getDate() - days); d.setHours(h, min, 0, 0); return d.getTime(); };
const msg = (id: string, role: string, body: string, createdAt: number, o: Partial<ChatMessage> = {}): ChatMessage => ({
  id, threadId: "c1", role, authorId: role === "user" ? "you" : "lead", authorName: role === "user" ? "You" : "Chief", bodyMd: body, runId: role === "user" ? null : "r1",
  toolName: null, tool: null, createdAt, ...o });
const queued = (id: string, o: Partial<QueuedMessage> = {}): QueuedMessage => ({ id, threadId: "c1", bodyMd: `QUEUED-${id}`, createdAt: 0, held: false, files: [], ...o }) as QueuedMessage;
const FROM_DESKTOP = { from: "claude-desktop" } as ChatMessage["meta"];

beforeEach(() => {
  drop.on = [];
  chat.now = { messages: [msg("u1", "user", "Plan the week", at(9, 41)), msg("a1", "agent", "Here is the plan.", at(9, 42))], draft: "", tool: null, working: false,
    queue: [], pending: [], error: null, setWorking: () => {}, hasEarlier: false, showEarlier: () => {}, loadingEarlier: false, linkedCards: null, held: null, loaded: true };
});
const draw = (o: Partial<Parameters<typeof ChatThread>[0]> = {}) =>
  renderToStaticMarkup(<ChatThread threadId="c1" thread={thread()} agent={lead} {...o} />).replace(/<!-- -->/g, "");
const buttons = (html: string) => [...html.matchAll(/<button\b([^>]*)>([^]*?)<\/button>/g)]
  .map((m) => /aria-label="([^"]*)"/.exec(m[1]!)?.[1] ?? m[2]!.replace(/<[^>]*>/g, "").trim());

describe("an earlier chat", () => {
  it("says so above its messages, with the way back to the chat", () => {
    const html = draw({ readOnly: true });
    expect(html).toContain('<div class="chat-read-only"><div class="chat-col"><span>An earlier chat. Read only.</span><a href="#/chat">Back to the chat</a></div></div>');
    expect(html.indexOf("chat-read-only")).toBeLessThan(html.indexOf('class="chat-scroll"'));
    expect(html).toContain("Plan the week");
    expect(html).toContain("Here is the plan.");
  });

  it("can't be written in: no text box, no Send, and a file dropped on it goes nowhere", () => {
    const html = draw({ readOnly: true });
    expect(html).not.toMatch(/class="[^"]*composer|<textarea|contenteditable|md-editor/i);
    expect(html).not.toContain("Runs on");
    expect(buttons(html)).not.toContain("Send");
    expect(drop.on.length).toBeGreaterThan(0);
    expect(drop.on.every((on) => on === false), "the drop zone is off").toBe(true);
    // the chat you write in has them
    drop.on = [];
    const mine = draw();
    expect(mine).toContain("composer-box");
    expect(mine).not.toContain("chat-read-only");
    expect(drop.on.every((on) => on === true)).toBe(true);
  });

  it("has no line about a tool from outside, read-only or not (HT-18: it counts per answer, and the banner went)", () => {
    // a thread as a host from before HT-18 may still send it, with outsideTool
    const outside = { ...thread(), outsideTool: "mcp__otus__search" } as unknown as Thread;
    for (const readOnly of [false, true]) {
      expect(draw({ thread: outside, readOnly })).not.toContain("chat-banner outside");
      expect(draw({ thread: outside, readOnly })).not.toContain("a tool from outside Hersir");
    }
  });

  it("without messages it says so, with nothing to ask", () => {
    chat.now = { ...chat.now, messages: [] };
    const html = draw({ readOnly: true });
    expect(html).toContain("<b>No messages in this chat.</b>");
    expect(html).not.toContain("chat-start");
    expect(draw()).toContain("<h2>Ask Chief</h2>");
  });

  it("keeps Approve and Discard on a call that waits for your OK there", () => {
    const call: PendingAction = { id: "p1", threadId: "c1", runId: "r1", actorId: "lead", tool: "memory_append", args: {}, outsideTool: "WebFetch", status: "pending",
      createdAt: 0, preview: { line: "Add to the note Chief/Notes", fields: [] } } as unknown as PendingAction;
    chat.now = { ...chat.now, pending: [call] };
    const html = draw({ readOnly: true });
    expect(html).toContain("Add to the note Chief/Notes");
    expect(buttons(html)).toEqual(expect.arrayContaining(["Approve", "Discard"]));
  });

  it("lets a message of yours that still waits there only be removed", () => {
    chat.now = { ...chat.now, queue: [queued("q1")] };
    const html = draw({ readOnly: true });
    expect(html).toContain("QUEUED-q1");
    // HT-39: Copy under the Chief's answer comes first
    expect(buttons(html)).toEqual(["Copy", "Remove", "Remove"]);
    // in the chat you write in it can be changed and sent too
    expect(buttons(draw())).toEqual(expect.arrayContaining(["Edit", "Remove", "Send now"]));
  });

  it("keeps Send now for what Claude Desktop wrote, but not once a message of yours waits with it", () => {
    chat.now = { ...chat.now, queue: [queued("q1", { meta: FROM_DESKTOP })] };
    expect(buttons(draw({ readOnly: true }))).toEqual(["Copy", "Remove", "Send now", "Remove"]);
    chat.now = { ...chat.now, queue: [queued("q1", { meta: FROM_DESKTOP }), queued("q2")] };
    expect(buttons(draw({ readOnly: true }))).not.toContain("Send now");
  });

  it("has Stop in its line while the Chief answers there", () => {
    expect(buttons(draw({ readOnly: true }))).not.toContain("Stop");
    chat.now = { ...chat.now, working: true };
    const html = draw({ readOnly: true });
    const line = html.slice(html.indexOf('class="chat-read-only"'), html.indexOf('class="chat-scroll"'));
    expect(buttons(line)).toEqual(["Stop"]);
  });
});

describe("the link to Earlier chats", () => {
  const LINK = '<div class="chat-older"><a href="#/chats">Earlier chats</a></div>';
  it("is above the chat's first message while there are earlier chats", () => {
    const html = draw({ earlier: true });
    expect(html).toContain(LINK);
    expect(html.indexOf(LINK)).toBeLessThan(html.indexOf("Plan the week"));
    expect(draw()).not.toContain("chat-older");
    expect(draw({ readOnly: true }), "an earlier chat has its own way back").not.toContain("chat-older");
  });

  it("is there too in a long chat, above Show earlier messages, and in a chat without messages yet", () => {
    chat.now = { ...chat.now, hasEarlier: true };
    const long = draw({ earlier: true });
    expect(long.indexOf(LINK)).toBeGreaterThan(0);
    expect(long.indexOf(LINK)).toBeLessThan(long.indexOf("Show earlier messages"));
    chat.now = { ...chat.now, hasEarlier: false, messages: [] };
    expect(draw({ earlier: true })).toContain(LINK);
  });
});

describe("the days in the chat", () => {
  const days = (html: string) => [...html.matchAll(/<div class="chat-day">([^<]*)<\/div>/g)].map((m) => m[1]);

  it("starts each day with its line, above its first message, and gives the Chief's answer its time of day, not yours (HT-39)", () => {
    chat.now = { ...chat.now, messages: [msg("u0", "user", "OLDEST", at(8, 5, 400)), msg("u1", "user", "BEFORE", at(22, 30, 1)), msg("a1", "agent", "BEFORE-TOO", at(22, 31, 1)),
      msg("u2", "user", "NOW", at(0, 7)), msg("a2", "agent", "NOW-TOO", at(0, 8))] };
    const html = draw();
    const shown = days(html);
    expect(shown).toHaveLength(3);
    expect(shown[0]).toMatch(/^\d{1,2} [A-Z][a-z]{2,3} 20\d\d$/);
    expect(shown.slice(1)).toEqual(["Yesterday", "Today"]);
    const place = (s: string) => html.indexOf(s);
    expect(place(">Yesterday<")).toBeGreaterThan(place("OLDEST"));
    expect(place(">Yesterday<")).toBeLessThan(place("BEFORE"));
    expect(place(">Today<")).toBeGreaterThan(place("BEFORE-TOO"));
    expect(place(">Today<")).toBeLessThan(place(">NOW"));
    for (const time of ["22:31", "00:08"]) expect(html, time).toContain(`<span class="answer-time">${time}</span>`);
    for (const time of ["08:05", "22:30", "00:07"]) expect(html, `yours, ${time}: no time`).not.toContain(time);
    expect(html).not.toMatch(/\d+[mhd] ago|just now/);
  });
});
