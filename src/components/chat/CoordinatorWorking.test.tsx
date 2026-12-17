// HT-55 QA (was HT-48's): while a project's Coordinator works on a request the Chief handed on, the main chat shows no
// "HT Coordinator is working…" line (it made the Chief look stuck), whatever its state and however many Coordinators work.
// Its answer still comes into the main chat by itself when it is done (HT-45), under its head "HT Coordinator". The Chief's
// own line stays while the Chief answers: since HT-61 it says what the Chief does and for how long ("Thinking · 12 s"). The Coordinator's own conversation keeps its working line
// and the Projects tab its "Coordinator working on: …" (CoordinatorsOnScreen.test.tsx); the self-test checks it live.
// Rendered to HTML on the server; lib/coordinators' useCoordinators gives what the coordinators command would, and useChat
// the main chat's messages.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage, CoordinatorState, Member } from "../../types";

const h = vi.hoisted(() => ({ list: [] as unknown[] | null, messages: [] as unknown[], working: false, step: null as unknown }));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
vi.mock("./useChat", () => ({
  useChat: () => ({ messages: h.messages, draft: "", tool: null, working: h.working, queue: [], pending: [], error: null, setWorking: () => {},
    hasEarlier: false, showEarlier: () => {}, loadingEarlier: false, linkedCards: null, held: null, loaded: true, step: h.step }),
}));
vi.mock("../../lib/waiting", async (orig) => ({ ...(await orig<typeof import("../../lib/waiting")>()),
  useWaitingItems: () => [], useWaiting: () => [] }));
vi.mock("../MarkdownEditor", () => ({ MarkdownEditor: () => <div data-editor="" /> }));
vi.mock("../../lib/coordinators", async (orig) => ({ ...(await orig<typeof import("../../lib/coordinators")>()),
  useCoordinators: (on = true) => (on ? h.list : []) }));

const { ChatThread } = await import("./ChatThread");

const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: false, allowedTools: [], chatEnabled: true } as Member;
const coord = (key: string, o: Partial<CoordinatorState> = {}): CoordinatorState =>
  ({ projectId: `p-${key.toLowerCase()}`, key, name: `${key} Coordinator`, threadId: `c-${key.toLowerCase()}`, state: "idle", working: false, handed: false, ...o });
const at = (min: number) => { const d = new Date(); d.setHours(9, min, 0, 0); return d.getTime(); };
const msg = (id: string, role: string, body: string, createdAt: number, o: Partial<ChatMessage> = {}): ChatMessage => ({
  id, threadId: "c1", role, authorId: role === "user" ? "you" : "lead", authorName: role === "user" ? "You" : "Chief", bodyMd: body, runId: role === "user" ? null : "r1",
  toolName: null, tool: null, createdAt, ...o });
const HT_META = { kind: "coordinator", project: "HT", thread: "c-ht" } as ChatMessage["meta"];
/** You ask, and the Chief hands the request on to HT's Coordinator. */
const handedOn = () => [msg("u1", "user", "Export the board to CSV", at(1)), msg("a1", "agent", "I handed the export to HT's Coordinator.", at(2))];
/** HT's Coordinator's answer, as it comes into the main chat when its turn is done. */
const answer = () => msg("ht1", "agent", "HT-7 is on the board: Export to CSV.", at(5), { authorId: "coord-ht", authorName: "HT Coordinator", runId: "r2", meta: HT_META });
const thread = (readOnly = false) => renderToStaticMarkup(<ChatThread threadId="c1" agent={lead} readOnly={readOnly} />).replace(/<!-- -->/g, "");
/** The working lines in the chat, by their words (without Hersir's mark). */
const lines = (html: string) => [...html.matchAll(/<div class="chat-working[^"]*" role="status"><span class="chat-working-mark"[^>]*>[\s\S]*?<\/span>([\s\S]*?)<\/div>/g)]
  .map((m) => m[1].replace(/<[^>]+>/g, ""));
const noCoordinatorLine = (html: string) => {
  expect(html).not.toContain("coord-working");
  expect(html).not.toContain("is working…");
  expect(lines(html).filter((l) => l.includes("Coordinator"))).toEqual([]);
};

beforeEach(() => { h.list = []; h.messages = handedOn(); h.working = false; h.step = null; });

describe("the main chat while a Coordinator works on what the Chief handed on (HT-55)", () => {
  it("shows no 'HT Coordinator is working…' line", () => {
    h.list = [coord("HT", { state: "working", working: true, handed: true, request: "Export to CSV" })];
    const html = thread();
    noCoordinatorLine(html);
    expect(lines(html)).toEqual([]);
    // the chat is there, with the Chief's hand-over, and its text box
    expect(html).toContain("I handed the export to HT&#x27;s Coordinator.");
    expect(html).toContain("data-editor");
  });

  it("none while it asks you something in that turn, nor for one at work on your own message in its conversation", () => {
    h.list = [coord("HT", { state: "waits", working: true, handed: true })];
    noCoordinatorLine(thread());
    h.list = [coord("HT", { state: "working", working: true, handed: false, request: "Mine" })];
    noCoordinatorLine(thread());
  });

  it("none for several Coordinators at work at once", () => {
    h.list = [coord("HT", { state: "working", working: true, handed: true }), coord("API"), coord("WEB", { state: "working", working: true, handed: true })];
    const html = thread();
    noCoordinatorLine(html);
    expect(html).not.toContain("WEB Coordinator");
  });

  it("none in an earlier chat either", () => {
    h.list = [coord("HT", { state: "working", working: true, handed: true })];
    noCoordinatorLine(thread(true));
  });

  it("its answer still comes into the chat when it is done, under its head 'HT Coordinator'", () => {
    // at work: no line, and no answer yet
    h.list = [coord("HT", { state: "working", working: true, handed: true, request: "Export to CSV" })];
    const before = thread();
    noCoordinatorLine(before);
    expect(before).not.toContain("coord-head");
    expect(before).not.toContain("HT-7 is on the board");
    // done: its answer is in the chat's messages (HT-45), after the Chief's, with its head
    h.list = [coord("HT")];
    h.messages = [...handedOn(), answer()];
    const after = thread();
    noCoordinatorLine(after);
    expect(after).toMatch(/<button type="button" class="coord-head"[^>]*><span class="coord-dot"[^>]*><\/span>HT Coordinator<\/button>/);
    expect(after).toContain("HT-7 is on the board: Export to CSV.");
    expect(after).toContain('class="chat-group agent coordinator"');
    expect(after.indexOf("I handed the export to HT&#x27;s Coordinator.")).toBeLessThan(after.indexOf("HT-7 is on the board"));
    expect(after.indexOf("HT-7 is on the board")).toBeLessThan(after.indexOf("data-editor"));
  });

  // HT-61: the Chief's line says what it does and for how long
  it("the Chief's own line stays: only what the Chief does while the Chief answers and HT's Coordinator works", () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    try {
      const now = at(30);
      vi.setSystemTime(now);
      h.working = true;
      h.step = { startedAt: now - 12_000, step: "thinking", stepSince: now - 12_000 };
      h.list = [coord("HT", { state: "working", working: true, handed: true })];
      const html = thread();
      expect(lines(html)).toEqual(["Thinking · 12 s"]);
      noCoordinatorLine(html);
    } finally {
      vi.useRealTimers();
    }
  });
});
