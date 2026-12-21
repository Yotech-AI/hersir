// HT-150 QA (design/pwa-2/README.md, C6 and C7): the messages that wait on the phone, in the chat. Rendered to HTML on the
// server as PhoneSend.test.tsx (HT-149), with usePhoneLayout's answer as `layout.phone` and PC as the computer; what the
// phone keeps (components/phone/outbox.ts) is in a stand-in localStorage. What needs a browser (Cancel taking one out,
// sending them once back, a reload) is e2e/web/chat-offline.spec.ts.
// - A message written offline shows after the conversation in its bubble, with HT-149's one line under it: "Waits for the
//   connection · Cancel", Cancel a button; with the computer asleep or connecting, "Waits for PC", no Cancel.
// - Only the chat's own: another chat's waiting messages don't show; nor in an earlier chat (read only), nor on the desktop.
// - A chat with only waiting messages isn't drawn as an empty chat; a read that failed while it waits shows no error.
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage, ChatThread as Thread, Member } from "../../types";

const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v); },
  removeItem: (k: string) => { store.delete(k); },
});

vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
const layout = vi.hoisted(() => ({ phone: true }));
vi.mock("../phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => layout.phone, useVisualViewport: () => {} }));
vi.mock("../../lib/hosts", async (orig) => {
  const real = await orig<typeof import("../../lib/hosts")>();
  return { ...real, useWorkspace: () => { const w = real.useWorkspace(); return { ...w, shown: { ...(w.shown ?? {}), id: "pc", name: "PC" } } as typeof w; } };
});
const chat = vi.hoisted(() => ({ now: {} as Record<string, unknown> }));
vi.mock("./useChat", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useChat: () => chat.now }));
vi.mock("../../lib/useDropZone", () => ({ useDropZone: () => false }));

const { ChatThread, WAITS_FOR_CONNECTION, waitsForHost } = await import("./ChatThread");
const outbox = await import("../phone/outbox");

const strip = (html: string) => html.replace(/<!-- -->/g, "");
const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "chief", status: "active", isLead: true, allowedTools: [],
  chatEnabled: true } as unknown as Member;
const thread = (o: Partial<Thread> = {}): Thread => ({ id: "c1", agentId: "lead", title: "The chat", createdAt: 0, updatedAt: 0, costUsdMicros: 0,
  inputTokens: 0, outputTokens: 0, ...o });
const base: ChatMessage = { id: "m", threadId: "c1", role: "agent", authorId: "lead", authorName: "Chief", bodyMd: null, runId: "r", toolName: null, tool: null, createdAt: 1_000_000 };
const said = (id: string, body: string): ChatMessage => ({ ...base, id, bodyMd: body });
const chatNow = (o: Record<string, unknown> = {}) => ({ messages: [], draft: "", tool: null, working: false, queue: [], pending: [], error: null, setWorking: () => {},
  hasEarlier: false, showEarlier: () => {}, loadingEarlier: false, linkedCards: null, held: null, loaded: true, ...o });
const draw = (waitsFor: "connection" | "computer" | null, o: { readOnly?: boolean; id?: string } = {}) =>
  strip(renderToStaticMarkup(<ChatThread threadId={o.id ?? "c1"} thread={thread({ id: o.id ?? "c1" })} agent={lead} waitsFor={waitsFor} readOnly={o.readOnly} />));
/** The waiting messages drawn: each one's bubble text and its line. */
const waiting = (html: string) => [...html.matchAll(/<div class="chat-group user outgoing waiting">[\s\S]*?<div class="bubble">([\s\S]*?)<\/div>[\s\S]*?<div class="msg-state" role="status">([\s\S]*?)<\/div><\/div><\/div>/g)]
  .map((m) => ({ text: m[1]!.replace(/<[^>]+>/g, ""), line: m[2]! }));

afterEach(() => { layout.phone = true; store.clear(); outbox.resetOutbox(); });

describe("the messages that wait on the phone (HT-150, C6 and C7)", () => {
  it("the words are the card's", () => {
    expect(WAITS_FOR_CONNECTION).toBe("Waits for the connection");
    expect(waitsForHost("PC")).toBe("Waits for PC");
  });

  it("offline: each shows after the conversation, in the order written, with Waits for the connection · Cancel under it", () => {
    chat.now = chatNow({ messages: [said("a1", "The answer before.")] });
    outbox.addWaiting("pc", { thread: "c1", text: "First while offline", files: [] });
    outbox.addWaiting("pc", { thread: "c1", text: "Second while offline", files: [] });
    const html = draw("connection");
    const got = waiting(html);
    expect(got.map((w) => w.text)).toEqual(["First while offline", "Second while offline"]);
    for (const w of got) expect(w.line).toBe('Waits for the connection · <button type="button" class="msg-state-cancel">Cancel</button>');
    // after the conversation
    expect(html.indexOf("The answer before.")).toBeLessThan(html.indexOf("First while offline"));
  });

  it("with the computer asleep: Waits for PC, and no Cancel", () => {
    chat.now = chatNow({ messages: [said("a1", "The answer before.")] });
    outbox.addWaiting("pc", { thread: "c1", text: "While PC sleeps", files: [] });
    const html = draw("computer");
    expect(waiting(html)).toEqual([{ text: "While PC sleeps", line: "Waits for PC" }]);
    expect(html).not.toContain("msg-state-cancel");
  });

  it("only the chat's own: another chat's don't show, nor in an earlier chat (read only), nor on the desktop", () => {
    chat.now = chatNow({ messages: [said("a1", "Hello.")] });
    outbox.addWaiting("pc", { thread: "other", text: "For another chat", files: [] });
    outbox.addWaiting("pc", { thread: "c1", text: "For this chat", files: [] });
    expect(waiting(draw("connection")).map((w) => w.text)).toEqual(["For this chat"]);
    expect(waiting(draw("connection", { readOnly: true }))).toEqual([]);
    layout.phone = false;
    expect(waiting(draw("connection"))).toEqual([]);
  });

  it("once connected, those still kept show as they will go (the line names what they wait for only while it waits)", () => {
    chat.now = chatNow({ messages: [said("a1", "Hello.")] });
    outbox.addWaiting("pc", { thread: "c1", text: "Kept", files: [] });
    // connected: drawn with PC's line until ChatThread sends it (in an effect, which a server render doesn't run)
    expect(waiting(draw(null)).map((w) => w.text)).toEqual(["Kept"]);
  });

  it("a chat with only waiting messages isn't the empty chat; a read that failed while it waits shows no error", () => {
    chat.now = chatNow({ error: "PC is offline." });
    outbox.addWaiting("pc", { thread: "c1", text: "The very first", files: [] });
    const html = draw("connection");
    expect(html).not.toContain("phone-start");
    expect(html).not.toContain("Ask the Chief");
    expect(html).not.toContain('class="error-banner"');
    expect(waiting(html).map((w) => w.text)).toEqual(["The very first"]);
    // connected again, the error shows as before
    expect(draw(null)).toContain('<div class="error-banner" role="alert">PC is offline.</div>');
  });
});
