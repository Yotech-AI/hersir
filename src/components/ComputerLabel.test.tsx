// HT-177 QA: one small label with a computer's name ("linux pc"), only on things from another computer: the texts
// (lib/remote: "Runs on linux pc", "linux pc is offline · last seen 09:12", the rail's tooltip, "Sent from linux pc"), which
// device a message of yours shows (messageDevice), the label over your message in the Chief's and a Coordinator's chat
// (UserBubble, sent or queued), on the board's cards (full and compact) and at a project's top (ProjectHostTop). Rendered
// to HTML on the server; the window's workspace is set per test.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage, ChatNoteMeta, Host, Task, WorkflowState } from "../types";

const state = vi.hoisted(() => ({ ws: null as unknown }));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
vi.mock("../lib/hosts", async () => {
  const real = await vi.importActual<typeof import("../lib/hosts")>("../lib/hosts");
  return { ...real, useWorkspace: () => real.workspaceOf(state.ws as Parameters<typeof real.workspaceOf>[0]) };
});

const { messageDevice, offlineTop, projectTop, railTip, runsOnText, sentFromTip } = await import("../lib/remote");
const { ComputerLabel, ProjectHostTop } = await import("./ComputerLabel");
const { MessageGroup, UserBubble } = await import("./chat/ChatMessage");
const { Board } = await import("./Board");
const { editedText, replyQuote } = await import("../lib/chat");

const at = (hh: number, mm: number) => { const d = new Date(); d.setHours(hh, mm, 0, 0); return d.getTime(); };
const laptop: Host = { id: "laptop", name: "laptop", state: "this", offlineSince: null, inbox: 0, message: null, projects: [] };
const linux = (over: Partial<Host> = {}): Host => ({ id: "linux", name: "linux pc", state: "connected", offlineSince: null, inbox: 0, message: null,
  projects: [], ...over });
const on = (hosts: Host[], selected: string | null) => { state.ws = { hosts, selected, switching: false, epoch: 1, went: null, error: null }; };
const LABEL = (name: string, title: string) => `<span class="computer-label" title="${title}">${name}</span>`;

beforeEach(() => on([], null));

describe("the texts", () => {
  it("say where a project runs, and when its computer is offline since when it was last seen", () => {
    expect(runsOnText("linux pc")).toBe("Runs on linux pc");
    expect(offlineTop({ name: "linux pc", offlineSince: at(9, 12) }, at(10, 0))).toBe("linux pc is offline · last seen 09:12");
    expect(offlineTop({ name: "linux pc", offlineSince: null }, at(10, 0))).toBe("linux pc is offline");
    expect(projectTop({ name: "linux pc", state: "connected", offlineSince: null }, at(10, 0))).toBe("Runs on linux pc");
    expect(projectTop({ name: "linux pc", state: "offline", offlineSince: at(9, 12) }, at(10, 0))).toBe("linux pc is offline · last seen 09:12");
    expect(railTip("Giz AI", { name: "linux pc", state: "connected" })).toBe("Giz AI: runs on linux pc");
    expect(railTip("Giz AI", { name: "linux pc", state: "offline" })).toBe("Giz AI: linux pc is offline");
    expect(sentFromTip("iPhone")).toBe("Sent from iPhone");
  });
});

describe("messageDevice: which device a message of yours shows", () => {
  const own = { id: "laptop" };
  it("the device its meta names, unless that is this computer (in any case)", () => {
    expect(messageDevice({ device: { id: "phone-1", name: "iPhone" } }, own, laptop)).toEqual({ id: "phone-1", name: "iPhone" });
    expect(messageDevice({ device: { id: "LAPTOP", name: "laptop" } }, own, laptop)).toBeNull();
    // a device without a name shows its id
    expect(messageDevice({ device: { id: "phone-1", name: "  " } }, own, laptop)).toEqual({ id: "phone-1", name: "phone-1" });
  });
  it("none for this computer's own messages, and none without hosts (no Remote)", () => {
    expect(messageDevice(null, own, laptop)).toBeNull();
    expect(messageDevice({}, own, laptop)).toBeNull();
    expect(messageDevice({ device: null }, own, laptop)).toBeNull();
    expect(messageDevice({ device: { id: "phone-1", name: "iPhone" } }, null, null)).toBeNull();
  });
  it("on another computer's workspace a message typed there (no device) shows that computer, one sent from here none", () => {
    expect(messageDevice({}, own, linux())).toEqual({ id: "linux", name: "linux pc" });
    expect(messageDevice({ device: { id: "laptop", name: "laptop" } }, own, linux())).toBeNull();
    expect(messageDevice({ device: { id: "phone-1", name: "iPhone" } }, own, linux())).toEqual({ id: "phone-1", name: "iPhone" });
  });
});

describe("the label over a message of yours (the Chief's and a Coordinator's chat, and the queue)", () => {
  const yours = (id: string, bodyMd: string, meta?: ChatNoteMeta | null): ChatMessage => ({ id, threadId: "c1", role: "user", bodyMd, createdAt: 0, meta });
  const group = (items: ChatMessage[]) => renderToStaticMarkup(<MessageGroup g={{ side: "user", key: items[0]!.id, at: 0, items }} />);
  const DEVICE = (name: string) => `<div class="msg-device">${LABEL(name, `Sent from ${name}`)}</div>`;

  it("a message sent from the phone or another computer shows that device's label over its bubble", () => {
    on([laptop, linux()], "laptop");
    expect(renderToStaticMarkup(<UserBubble text="From the phone" meta={{ device: { id: "phone-1", name: "iPhone" } }} />))
      .toBe(`${DEVICE("iPhone")}<div class="bubble">From the phone</div>`);
    const html = group([yours("m1", "Typed on linux", { device: { id: "linux", name: "linux pc" } }), yours("m2", "Typed here")]);
    expect(html.split('class="msg-device"').length - 1).toBe(1);
    expect(html).toContain(`${DEVICE("linux pc")}<div class="bubble">Typed on linux</div>`);
  });

  it("this computer's own messages have none", () => {
    on([laptop, linux()], "laptop");
    expect(renderToStaticMarkup(<UserBubble text="Mine" />)).toBe('<div class="bubble">Mine</div>');
    expect(renderToStaticMarkup(<UserBubble text="Mine" meta={{ device: { id: "laptop", name: "laptop" } }} />)).toBe('<div class="bubble">Mine</div>');
  });

  it("a Reply and an Edit from another device have the label in the new message row, over Edited; this computer's own have none", () => {
    on([laptop, linux()], "laptop");
    const meta = { device: { id: "linux", name: "linux pc" } };
    const edit = editedText("Split it", "Split it in two");
    const EDITED = '<div class="msg-from" title="In place of: Split it">Edited</div><div class="bubble">Split it in two</div>';
    const reply = `${replyQuote("Four cards are open.")}Which ones?`;
    const edited = group([yours("m1", edit, meta)]);
    // the label, "Edited", the bubble, then the row with Copy and the time; not the line the Chief reads
    expect(edited).toContain(`<div class="chat-msg user">${DEVICE("linux pc")}${EDITED}<div class="answer-foot">`);
    expect(edited).not.toContain("[Edited:");
    const replied = group([yours("m2", reply, meta)]);
    expect(replied).toContain(`<div class="chat-msg user">${DEVICE("linux pc")}<div class="bubble">`);
    expect(replied).toContain("Which ones?");
    expect(replied).toMatch(/<\/div><div class="answer-foot"><button type="button" class="answer-copy" aria-label="Copy"/);
    const own = group([yours("m3", edit), yours("m4", reply), yours("m5", edit, { device: { id: "laptop", name: "laptop" } })]);
    expect(own).not.toContain("msg-device");
    expect(own.split(EDITED).length - 1).toBe(2);
    expect(own.split('class="answer-foot"').length - 1).toBe(3);
  });

  it("without Remote (no hosts) no message has a label, also with a device in its meta", () => {
    expect(renderToStaticMarkup(<UserBubble text="Old" meta={{ device: { id: "phone-1", name: "iPhone" } }} />)).toBe('<div class="bubble">Old</div>');
  });

  it("on another computer's workspace: one typed there shows its label, one sent from this computer none", () => {
    on([laptop, linux()], "linux");
    expect(renderToStaticMarkup(<UserBubble text="Typed on linux" />)).toBe(`${DEVICE("linux pc")}<div class="bubble">Typed on linux</div>`);
    expect(renderToStaticMarkup(<UserBubble text="Sent from here" meta={{ device: { id: "laptop", name: "laptop" } }} />))
      .toBe('<div class="bubble">Sent from here</div>');
  });
});

describe("the label at a project's top", () => {
  it("Runs on linux pc for another computer, offline since when, nothing for this computer", () => {
    expect(renderToStaticMarkup(<ComputerLabel name="linux pc" />)).toBe(LABEL("linux pc", "linux pc"));
    expect(renderToStaticMarkup(<ProjectHostTop host={linux()} />))
      .toBe(`<span role="note">${LABEL("Runs on linux pc", "Runs on linux pc").replace('"computer-label"', '"computer-label project-top"')}</span>`);
    const off = renderToStaticMarkup(<ProjectHostTop host={linux({ state: "offline", offlineSince: at(9, 12) })} />);
    expect(off).toContain('class="computer-label project-top offline"');
    expect(off).toMatch(/>linux pc is offline · last seen [^<]+<\/span><\/span>$/);
    expect(renderToStaticMarkup(<ProjectHostTop host={laptop} />)).toBe("");
    expect(renderToStaticMarkup(<ProjectHostTop host={null} />)).toBe("");
  });
});

describe("the label on the board's cards", () => {
  const states: WorkflowState[] = [{ id: "s-todo", name: "To do", category: "ready", sortKey: "a1" }];
  const task = (n: number): Task => ({
    id: `t${n}`, identifier: `GA-${n}`, projectId: "p1", title: `Card ${n}`, descriptionMd: "", stateId: "s-todo", stateName: "To do", stateCategory: "ready",
    priority: 2, labels: [], bounceCount: 0, failCount: 0, sortKey: `a${n}`, testing: true, createdAt: 0, updatedAt: 0, byHand: false, screenshots: null,
    assigneeName: "Frontend Agent", assigneeKind: "agent",
  } as Task);
  const draw = (compact: boolean, computer?: string) => renderToStaticMarkup(
    <Board tasks={[task(1), task(2)]} states={states} onMove={() => {}} onOpen={() => {}} compact={compact} computer={computer} />);
  const TAG = LABEL("linux pc", "Runs on linux pc");

  it("each card of another computer's board has its label, full and compact", () => {
    expect(draw(false, "linux pc").split(TAG).length - 1).toBe(2);
    const compact = draw(true, "linux pc");
    expect(compact.split(TAG).length - 1).toBe(2);
    // on a compact card, before the assignee
    expect(compact.indexOf(TAG)).toBeLessThan(compact.indexOf("Frontend Agent"));
  });

  it("this computer's own board has none", () => {
    expect(draw(false)).not.toContain("computer-label");
    expect(draw(true)).not.toContain("computer-label");
  });
});
