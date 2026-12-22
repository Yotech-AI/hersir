// HT-179 QA: which of your messages have a device's small label over them on app.hersir.dev, where every computer in the
// list is another one and "this device" is the browser (lib/webApp's webDevice): a message from another phone or computer
// (its name), one typed on the computer itself (that computer's name), none on one sent from this browser, whatever the case
// of its id; sent (MessageGroup, the Chief's and a Coordinator's chat) and queued (ChatQueue), and none on one on its way
// (OutgoingMessage). Rendered to HTML on the server, with hosts as the web app has them (none with the state "this").
// The desktop's own labels are ComputerLabel.test.tsx's.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage, ChatNoteMeta, Host, QueuedMessage } from "../types";

const state = vi.hoisted(() => ({ ws: null as unknown }));
vi.mock("../lib/hosts", async () => {
  const real = await vi.importActual<typeof import("../lib/hosts")>("../lib/hosts");
  return { ...real, useWorkspace: () => real.workspaceOf(state.ws as Parameters<typeof real.workspaceOf>[0]) };
});

const { setWebDevice, webDevice } = await import("../lib/webApp");
const { MessageGroup, OutgoingMessage, UserBubble } = await import("../components/chat/ChatMessage");
const { ChatQueue } = await import("../components/chat/ChatQueue");
const { editedText, replyQuote } = await import("../lib/chat");

const BROWSER = "0193a5b0-7c1e-7d2a-9f00-0000000000ab";
const host = (id: string, name: string): Host => ({ id, name, state: "connected", offlineSince: null, inbox: 0, message: null, projects: [] });
const pc = host("pc", "linux pc");
const mac = host("mac", "MacBook");
const show = (selected: string) => { state.ws = { hosts: [pc, mac], selected, switching: false, epoch: 1, went: null, error: null }; };

const from = (id: string, name: string): ChatNoteMeta => ({ device: { id, name } });
/** The names of the labels over the messages in `html`, in order. */
const labels = (html: string) => [...html.matchAll(/<div class="msg-device"><span class="computer-label" title="Sent from ([^"]*)">([^<]*)<\/span><\/div>/g)].map((m) => {
  expect(m[1]).toBe(m[2]);
  return m[2];
});
const bubble = (meta?: ChatNoteMeta | null) => renderToStaticMarkup(<UserBubble text="Hello" meta={meta} />);

describe("before the browser is known (and in the desktop app)", () => {
  it("there is no web device, and without a computer of its own no message has a label", () => {
    show("pc");
    expect(webDevice()).toBeNull();
    expect(labels(bubble(from("phone-1", "iPhone")))).toEqual([]);
  });
});

describe("on app.hersir.dev, in this browser", () => {
  beforeEach(() => { setWebDevice(BROWSER); show("pc"); });

  it("a message from another phone, browser or computer shows that device's name", () => {
    expect(labels(bubble(from("phone-1", "iPhone")))).toEqual(["iPhone"]);
    expect(labels(bubble(from("mac", "MacBook")))).toEqual(["MacBook"]);
  });

  it("a message typed on the computer itself shows the name of the computer whose chat it is", () => {
    expect(labels(bubble())).toEqual(["linux pc"]);
    expect(labels(bubble({ device: null }))).toEqual(["linux pc"]);
    show("mac");
    expect(labels(bubble())).toEqual(["MacBook"]);
  });

  it("a message sent from this browser has none, whatever the case of its id, on any computer's chat", () => {
    for (const on of ["pc", "mac"]) {
      show(on);
      for (const id of [BROWSER, BROWSER.toUpperCase()]) expect(bubble(from(id, "Chrome on Linux"))).toBe('<div class="bubble">Hello</div>');
    }
    setWebDevice(BROWSER.toUpperCase());
    expect(labels(bubble(from(BROWSER, "Chrome on Linux")))).toEqual([]);
  });

  it("each message of a group has its own label, or none", () => {
    const m = (id: string, meta?: ChatNoteMeta): ChatMessage => ({ id, threadId: "c1", role: "user", bodyMd: id, createdAt: 0, meta });
    const items = [m("Here", from(BROWSER, "Chrome on Linux")), m("There"), m("Phone", from("phone-1", "iPhone"))];
    const html = renderToStaticMarkup(<MessageGroup g={{ side: "user", key: "g", at: 0, items }} />);
    expect(labels(html)).toEqual(["linux pc", "iPhone"]);
    // the new chat's row (Copy and the time) is under each bubble, and nothing is over this browser's own
    expect(html).toContain('<div class="chat-msg user"><div class="bubble">Here</div><div class="answer-foot">');
    expect(html.match(/class="answer-foot"/g)).toHaveLength(3);
  });

  it("a Reply and an Edit from another device have its label, over Edited; this browser's own have none", () => {
    const edit = editedText("Split it", "Split it in two");
    const reply = `${replyQuote("Four cards are open.")}Which ones?`;
    for (const body of [edit, reply]) {
      const other = renderToStaticMarkup(<UserBubble text={body} meta={from("phone-1", "iPhone")} />);
      expect(labels(other)).toEqual(["iPhone"]);
      const own = renderToStaticMarkup(<UserBubble text={body} meta={from(BROWSER, "Chrome on Linux")} />);
      expect(labels(own)).toEqual([]);
      expect(other).toBe(`<div class="msg-device"><span class="computer-label" title="Sent from iPhone">iPhone</span></div>${own}`);
    }
  });

  it("a queued message has the same", () => {
    const q = (id: string, meta?: ChatNoteMeta) => ({ id, threadId: "c1", bodyMd: id, files: [], held: false, createdAt: 0, meta }) as unknown as QueuedMessage;
    const html = renderToStaticMarkup(<ChatQueue queue={[q("Here", from(BROWSER, "Chrome on Linux")), q("There"), q("Phone", from("phone-1", "iPhone"))]}
      threadId="c1" working pending={{ busy: null, act: () => {} } as unknown as Parameters<typeof ChatQueue>[0]["pending"]} onError={() => {}} />);
    expect(html.match(/chat-msg user queued/g)).toHaveLength(3);
    expect(labels(html)).toEqual(["linux pc", "iPhone"]);
  });

  it("a message on its way has none", () => {
    const html = renderToStaticMarkup(<OutgoingMessage text="On its way" files={[]} state="Sending…" />);
    expect(html).toContain("Sending…");
    expect(html).not.toContain("computer-label");
  });
});
