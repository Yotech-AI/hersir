// GA-420 QA: the pure part of a chat's pages (lib/chatPages). Where a change of the chat is asked from (the oldest message
// that can still change), how an answer to `after` goes in place, the earlier page above and the newest one, the Board
// tab's cards and the held cards of the whole chat, and the last 5 chats kept per workspace. And the Rust side's
// `linked_cards_in` (gizai-core's chat.rs) finds exactly what `linkedCards()` finds: the same fixture is checked there.
import { beforeEach, describe, expect, it } from "vitest";
import cases from "../../crates/gizai-core/tests/fixtures/linked_cards.json";
import { linkedCards } from "./chatOpen";
import { heldCards } from "./pending";
import {
  KEPT, changesAfter, chatCards, chatHolds, forgetKept, keepChat, keptChat, keptChats, mergeAfter, openKept, pageOf, same, upsert, waitsForResult,
  withEarlier, withNewest, type ChatPages,
} from "./chatPages";
import type { ChatMessage, ChatPage } from "../types";

const msg = (id: string, role = "agent", extra: Partial<ChatMessage> = {}): ChatMessage => ({
  id, threadId: "c1", role, authorId: role === "user" ? "you" : "lead", bodyMd: id, runId: role === "user" ? null : "r1", toolName: null, tool: null,
  createdAt: Number(id.replace(/\D/g, "")) || 0, ...extra,
});
const call = (id: string, runId: string | null, result?: string, name = "mcp__hersir__get_task"): ChatMessage =>
  msg(id, "tool", { runId, toolName: name, tool: result === undefined ? { id: `call-${id}`, input: {} } : { id: `call-${id}`, input: {}, result, isError: false } });
const ids = (ms: readonly ChatMessage[]) => ms.map((m) => m.id);
const page = (messages: ChatMessage[], extra: Partial<ChatPage> = {}): ChatPage =>
  ({ messages, hasEarlier: false, hasLater: false, linkedCards: [], held: [], ...extra });

describe("linkedCards and gizai-core's linked_cards_in", () => {
  it("find the same cards for every case of the shared fixture", () => {
    expect(cases.length).toBeGreaterThan(20);
    for (const c of cases) expect([c.md, linkedCards(c.md)]).toEqual([c.md, c.cards]);
  });
});

describe("pageOf", () => {
  it("reads a missing or partial answer as an empty page", () => {
    expect(pageOf(undefined)).toEqual(page([]));
    expect(pageOf(null)).toEqual(page([]));
    expect(pageOf([msg("m1")])).toEqual(page([]));
    expect(pageOf({ messages: [msg("m1")], hasEarlier: "yes" })).toEqual(page([msg("m1")]));
    const full = page([msg("m1")], { hasEarlier: true, hasLater: true, linkedCards: ["GA-1"], held: [call("t1", "r1", "{}")] });
    expect(pageOf(full)).toEqual(full);
  });
});

describe("changesAfter", () => {
  it("asks for the newest page when nothing is held or the first message held can still change", () => {
    expect(changesAfter([])).toBeNull();
    expect(changesAfter([call("t1", "r1"), msg("a2")])).toBeNull();
  });

  it("asks after the last message when none can still change", () => {
    expect(changesAfter([msg("u1", "user"), call("t2", "r1", "ok"), msg("a3")])).toBe("a3");
  });

  it("asks after the message before the oldest call of the last answer that has no result yet", () => {
    const held = [msg("u1", "user"), msg("a2"), call("t3", "r1"), msg("a4"), call("t5", "r1"), msg("a6")];
    expect(changesAfter(held)).toBe("a2");
  });

  it("leaves out a call without a result of an earlier answer (stopped: it never gets one), but not one without a run", () => {
    const stopped = [msg("u1", "user"), call("t2", "r0"), msg("a3", "agent", { runId: "r0" }), msg("u4", "user"), msg("a5"), call("t6", "r1"), msg("a7")];
    expect(changesAfter(stopped)).toBe("a5");
    const noRun = [msg("u1", "user"), call("t2", null), msg("a3"), msg("a4")];
    expect(changesAfter(noRun)).toBe("u1");
  });

  it("knows a call without its result", () => {
    expect(waitsForResult(call("t1", "r1"))).toBe(true);
    expect(waitsForResult(call("t1", "r1", "done"))).toBe(false);
    expect(waitsForResult(msg("a1"))).toBe(false);
  });
});

describe("mergeAfter", () => {
  const held = [msg("u1", "user"), msg("a2"), call("t3", "r1"), msg("a4")];

  it("puts each answered message in place of the one with its id and adds the new ones at the end", () => {
    const got = [call("t3", "r1", "done"), msg("a4", "agent", { bodyMd: "edited" }), msg("a5")];
    const out = mergeAfter(held, "a2", got);
    expect(ids(out)).toEqual(["u1", "a2", "t3", "a4", "a5"]);
    expect(out[2]!.tool).toMatchObject({ result: "done" });
    expect(out[3]!.bodyMd).toBe("edited");
    // what was before `after` is the same message, not a copy
    expect(out[0]).toBe(held[0]);
  });

  it("drops a message held between two answered ones that the answer doesn't have (deleted), and keeps one after the last", () => {
    const more = [...held, msg("a5"), msg("a6")];
    const out = mergeAfter(more, "a2", [call("t3", "r1", "x"), msg("a5")]);
    // a4 was deleted; a6 came as an event after the answer was read
    expect(ids(out)).toEqual(["u1", "a2", "t3", "a5", "a6"]);
  });

  it("gives the same list when nothing came or the message it asked from isn't held any more", () => {
    expect(mergeAfter(held, "a4", [])).toBe(held);
    expect(mergeAfter(held, "gone", [msg("a9")])).toBe(held);
  });

  it("keeps the result a call held got as an event when the answer was read before it", () => {
    const withResult = [msg("u1", "user"), call("t2", "r1", "from the event")];
    const out = mergeAfter(withResult, "u1", [call("t2", "r1"), msg("a3")]);
    expect(out[1]!.tool).toMatchObject({ result: "from the event" });
    expect(ids(out)).toEqual(["u1", "t2", "a3"]);
  });
});

describe("withNewest and withEarlier", () => {
  it("puts the newest page in place of what was held, keeping messages that came after it was read", () => {
    const held = [msg("m100"), msg("m101"), msg("m300")];
    const out = withNewest(held, page([msg("m200"), msg("m201")]));
    expect(ids(out)).toEqual(["m200", "m201", "m300"]);
    expect(ids(withNewest([], page([msg("m1")])))).toEqual(["m1"]);
  });

  it("puts the page before the first message above it, without one held twice", () => {
    const held = [msg("m5"), msg("m6")];
    expect(ids(withEarlier(held, page([msg("m3"), msg("m4"), msg("m5")])))).toEqual(["m3", "m4", "m5", "m6"]);
  });

  it("same keeps the list held when the answer says the same", () => {
    const had = ["GA-1", "GA-2"];
    expect(same(had, ["GA-1", "GA-2"])).toBe(had);
    expect(same(had, ["GA-1"])).toEqual(["GA-1"]);
    expect(same(null, ["GA-1"])).toEqual(["GA-1"]);
  });

  it("upsert replaces a message by id or adds it at the end", () => {
    const list = [msg("a1"), msg("a2")];
    expect(ids(upsert(list, msg("a3")))).toEqual(["a1", "a2", "a3"]);
    expect(upsert(list, msg("a1", "agent", { bodyMd: "x" }))[0]!.bodyMd).toBe("x");
  });
});

describe("chatCards and chatHolds: the whole chat's", () => {
  it("marks the cards the chat links before the messages held, then those linked since, each once", () => {
    const since = [msg("u9", "user", { bodyMd: "[GA-99](gizai:task/GA-99)" }), msg("a10", "agent", { bodyMd: "[GA-3](gizai:task/GA-3) [GA-1](gizai:task/GA-1)" }),
      msg("t11", "tool", { bodyMd: "[GA-98](gizai:task/GA-98)" })];
    expect(chatCards(["GA-1", "GA-2"], since)).toEqual(["GA-1", "GA-2", "GA-3"]);
    // without an answer yet: those the messages held link, as before GA-420
    expect(chatCards(null, since)).toEqual(["GA-3", "GA-1"]);
  });

  const holdResult = (id: string, identifier: string) => JSON.stringify({ on_hold: "approval", task: { id, identifier, hold_at: 5 } });
  // a hold from before the messages held, as gizai-core's chat_holds keeps it: only what heldCards reads
  const kept = (id: string, card: string, identifier: string): ChatMessage =>
    msg(id, "tool", { toolName: "mcp__hersir__create_task", tool: { id: `call-${id}`, isError: false, result: holdResult(card, identifier) } });

  it("gives heldCards the holds of the whole chat, with the tool messages held in place of theirs or after them", () => {
    const whole = [msg("u1", "user"), msg("t2", "tool", { toolName: "mcp__hersir__create_task",
      tool: { id: "call-t2", input: { description_md: "long" }, result: holdResult("c1", "GA-1"), isError: false } }),
    ...Array.from({ length: 100 }, (_, i) => msg(`a${i + 3}`)),
    msg("t200", "tool", { toolName: "mcp__hersir__move_task", tool: { id: "call-t200", input: {}, result: holdResult("c2", "GA-2"), isError: false } })];
    const shown = whole.slice(-50);
    const holds = [kept("t2", "c1", "GA-1"), kept("t200", "c2", "GA-2")];
    expect(heldCards(chatHolds(holds, shown))).toEqual(heldCards(whole));
    expect(heldCards(chatHolds(holds, shown)).map((c) => c.identifier)).toEqual(["GA-1", "GA-2"]);
    // a hold written since (an event): it comes after
    const later = msg("t300", "tool", { toolName: "mcp__hersir__update_task", tool: { id: "c", input: {}, result: holdResult("c3", "GA-3"), isError: false } });
    expect(heldCards(chatHolds(holds, [...shown, later])).map((c) => c.identifier)).toEqual(["GA-1", "GA-2", "GA-3"]);
    // without an answer yet: the messages held
    expect(heldCards(chatHolds(null, shown)).map((c) => c.identifier)).toEqual(["GA-2"]);
  });
});

describe("the last chats opened keep their messages", () => {
  beforeEach(() => forgetKept());
  const pages = (id: string): ChatPages => ({ messages: [msg(`${id}-1`)], hasEarlier: true, linkedCards: [], held: [] });

  it("keeps the last 5 per workspace; opening a sixth drops the one opened longest ago", () => {
    expect(KEPT).toBe(5);
    for (const id of ["c1", "c2", "c3", "c4", "c5"]) { openKept("pc#1", id); keepChat("pc#1", id, pages(id)); }
    expect(keptChats("pc#1")).toEqual(["c1", "c2", "c3", "c4", "c5"]);
    // going back to c1 makes it the last one opened
    openKept("pc#1", "c1");
    expect(keptChats("pc#1")).toEqual(["c2", "c3", "c4", "c5", "c1"]);
    openKept("pc#1", "c6");
    keepChat("pc#1", "c6", pages("c6"));
    expect(keptChats("pc#1")).toEqual(["c3", "c4", "c5", "c1", "c6"]);
    expect(keptChat("pc#1", "c2")).toBeUndefined();
    expect(keptChat("pc#1", "c1")).toEqual(pages("c1"));
  });

  it("lets them go when the window shows another workspace or the host is back after being offline", () => {
    openKept("pc#1", "c1");
    keepChat("pc#1", "c1", pages("c1"));
    expect(keptChat("mac#1", "c1")).toBeUndefined();
    openKept("mac#1", "c1");
    expect(keptChats("pc#1")).toEqual([]);
    expect(keptChat("pc#1", "c1")).toBeUndefined();
    keepChat("mac#1", "m1", pages("m1"));
    // the same host, a new epoch (back after being offline)
    openKept("mac#2", "m1");
    expect(keptChat("mac#2", "m1")).toBeUndefined();
    expect(keptChats("mac#1")).toEqual([]);
  });
});
