// HT-48 QA: while a project's Coordinator works on a request the Chief handed on, the main chat shows under the Chief's
// answer, with Hersir's mark as "The Chief is answering" has it, "HT Coordinator is working…" (ChatThread.tsx). The line
// goes when its turn ends (the coordinators read says it is no longer working). Not for your own message in its
// conversation (not handed), not in an earlier chat (read only), and one line per Coordinator at work.
// Rendered to HTML on the server; lib/coordinators' useCoordinators gives what the coordinators command would.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { CoordinatorState, Member } from "../../types";

const h = vi.hoisted(() => ({ list: [] as unknown[] | null, on: [] as boolean[] }));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
vi.mock("./useChat", () => ({
  useChat: () => ({ messages: [], draft: "", tool: null, working: false, queue: [], error: null, setWorking: () => {} }),
}));
vi.mock("../../lib/waiting", async (orig) => ({ ...(await orig<typeof import("../../lib/waiting")>()),
  useWaitingItems: () => [], useWaiting: () => [] }));
vi.mock("../MarkdownEditor", () => ({ MarkdownEditor: () => <div data-editor="" /> }));
vi.mock("../../lib/coordinators", async (orig) => ({ ...(await orig<typeof import("../../lib/coordinators")>()),
  useCoordinators: (on = true) => { h.on.push(on); return on ? h.list : []; } }));

const { ChatThread } = await import("./ChatThread");

const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: false, allowedTools: [], chatEnabled: true } as Member;
const coord = (key: string, o: Partial<CoordinatorState> = {}): CoordinatorState =>
  ({ projectId: `p-${key.toLowerCase()}`, key, name: `${key} Coordinator`, threadId: `c-${key.toLowerCase()}`, state: "idle", working: false, handed: false, ...o });
const thread = (readOnly = false) => renderToStaticMarkup(<ChatThread threadId="c1" agent={lead} readOnly={readOnly} />).replace(/<!-- -->/g, "");
/** The working lines: [their text, with Hersir's mark]. */
const lines = (html: string) => [...html.matchAll(/<div class="chat-working coord-working" role="status"><span class="chat-working-mark" aria-hidden="true">(<svg[\s\S]*?<\/svg>)\s*<\/span>([^<]*)<\/div>/g)]
  .map((m) => [m[2], m[1].startsWith("<svg")]);

beforeEach(() => { h.list = []; h.on = []; });

describe("'HT Coordinator is working…' in the main chat", () => {
  it("shows with Hersir's mark while HT's Coordinator works on a request the Chief handed on", () => {
    h.list = [coord("HT", { state: "working", working: true, handed: true, request: "Export to CSV" })];
    const html = thread();
    expect(lines(html)).toEqual([["HT Coordinator is working…", true]]);
    // under the chat's messages, above the text box
    expect(html.indexOf("coord-working")).toBeGreaterThan(html.indexOf('class="chat-col"'));
    expect(html.indexOf("coord-working")).toBeLessThan(html.indexOf("data-editor"));
    expect(h.on).toContain(true);
  });

  it("goes when its turn ends", () => {
    h.list = [coord("HT", { state: "working", working: true, handed: true })];
    expect(lines(thread())).toHaveLength(1);
    h.list = [coord("HT")];
    expect(lines(thread())).toEqual([]);
    expect(thread()).not.toContain("is working…");
  });

  it("stays while it asks you something in that turn", () => {
    h.list = [coord("HT", { state: "waits", working: true, handed: true })];
    expect(lines(thread())).toEqual([["HT Coordinator is working…", true]]);
  });

  it("not for your own message in its conversation: its answer stays there", () => {
    h.list = [coord("HT", { state: "working", working: true, handed: false, request: "Mine" })];
    expect(lines(thread())).toEqual([]);
  });

  it("one line for each Coordinator at work on a handed request, in the projects' order", () => {
    h.list = [coord("HT", { state: "working", working: true, handed: true }), coord("API"), coord("WEB", { state: "working", working: true, handed: true })];
    expect(lines(thread()).map((l) => l[0])).toEqual(["HT Coordinator is working…", "WEB Coordinator is working…"]);
  });

  it("not in an earlier chat, which only shows what was", () => {
    h.list = [coord("HT", { state: "working", working: true, handed: true })];
    expect(lines(thread(true))).toEqual([]);
    expect(h.on.every((on) => on === false)).toBe(true);
  });

  it("nothing before the first read came", () => {
    h.list = null;
    expect(lines(thread())).toEqual([]);
  });
});
