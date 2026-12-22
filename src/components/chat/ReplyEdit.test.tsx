// Jeffrey's Reply and Edit (T3 Code's hover buttons), QA: in the chat you write in (MessageActions given), the row under an
// answer has Reply and the row under your message has Edit, beside Copy; elsewhere (an earlier chat, a Coordinator's
// conversation) neither. A click hands the thread the answer's text or your message. An edited message shows "Edited" over
// its bubble, its first line left out, and Copy copies its own text. Rendered to HTML on the server; the buttons' props are
// kept from the JSX runtime to click them (ChatFigmaLook.test.tsx's way).
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage } from "../../types";

vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
type Kept = { onClick?: () => void; "aria-label"?: string };
const h = vi.hoisted(() => ({ kept: [] as Kept[] }));
const keep = (props: unknown) => {
  const p = props as Kept | null;
  if (p?.["aria-label"] === "Reply" || p?.["aria-label"] === "Edit") h.kept.push(p);
};
vi.mock("react/jsx-dev-runtime", async (orig) => {
  const R = await orig<typeof import("react/jsx-dev-runtime")>();
  return { ...R, jsxDEV: (type: never, props: unknown, ...rest: never[]) => { keep(props); return (R.jsxDEV as (...a: unknown[]) => unknown)(type, props, ...rest); } };
});
vi.mock("react/jsx-runtime", async (orig) => {
  const R = await orig<typeof import("react/jsx-runtime")>();
  const wrap = (f: (...a: unknown[]) => unknown) => (type: unknown, props: unknown, ...rest: unknown[]) => { keep(props); return f(type, props, ...rest); };
  return { ...R, jsx: wrap(R.jsx as never), jsxs: wrap(R.jsxs as never) };
});

const { MessageActions, MessageGroup } = await import("./ChatMessage");
const { editedText } = await import("../../lib/chat");

const msg = (id: string, role: string, bodyMd: string): ChatMessage =>
  ({ id, threadId: "c1", role, bodyMd, createdAt: 1_700_000_000_000, authorName: role === "user" ? "You" : "Chief", runId: role === "user" ? null : "r1" });
const said: { reply: string[]; edit: string[] } = { reply: [], edit: [] };
const actions = { reply: (text: string) => { said.reply.push(text); }, edit: (m: ChatMessage) => { said.edit.push(m.id); } };
const draw = (side: "user" | "agent", items: ChatMessage[], given = true) => {
  const g = <MessageGroup g={{ side, key: items[0]!.id, at: items[0]!.createdAt, items }} />;
  return renderToStaticMarkup(given ? <MessageActions.Provider value={actions}>{g}</MessageActions.Provider> : g);
};
const labels = (html: string) => [...(/<div class="answer-foot">([\s\S]*?)<\/div>/.exec(html)?.[1] ?? "").matchAll(/aria-label="([^"]+)"/g)].map((m) => m[1]);

beforeEach(() => { h.kept = []; said.reply = []; said.edit = []; });

describe("Reply and Edit under a message", () => {
  it("an answer has Copy then Reply; a click hands its text over", () => {
    expect(labels(draw("agent", [msg("a1", "agent", "Four cards are open."), msg("a2", "agent", "KADE-4 isn't.")]))).toEqual(["Copy", "Reply"]);
    h.kept.find((p) => p["aria-label"] === "Reply")!.onClick!();
    expect(said.reply).toEqual(["Four cards are open.\n\nKADE-4 isn't."]);
  });

  it("your message has Copy then Edit; a click hands the message over", () => {
    expect(labels(draw("user", [msg("u1", "user", "Split it")]))).toEqual(["Copy", "Edit"]);
    h.kept.find((p) => p["aria-label"] === "Edit")!.onClick!();
    expect(said.edit).toEqual(["u1"]);
  });

  it("neither where the chat isn't the one you write in", () => {
    expect(labels(draw("agent", [msg("a1", "agent", "Four cards are open.")], false))).toEqual(["Copy"]);
    expect(labels(draw("user", [msg("u1", "user", "Split it")], false))).toEqual(["Copy"]);
  });

  it("an edited message shows Edited over its bubble, with what it replaces as its title, and its own text", () => {
    const html = draw("user", [msg("u2", "user", editedText("Split it", "Split it, and move it to next week"))]);
    expect(html).toContain('<div class="msg-from" title="In place of: Split it">Edited</div><div class="bubble">Split it, and move it to next week</div>');
    expect(html).not.toContain("[Edited:");
  });
});
