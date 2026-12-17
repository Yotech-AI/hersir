// HT-7 QA: which chat #/chat?item=<id> opens (useItemChat): the chat the Chief asked in while it waits, else the chat with the
// Chief; a chat the address names goes before it. Until that is known the page keeps what it showed, with what you typed there.
// And what waits (useWaitingItems): nothing from a computer whose Hersir has no such items, and not asked for when off.
// React's refs keep their values between the calls here, so a hook is called again as a redraw would.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatItem } from "../types";

const h = vi.hoisted(() => ({ refs: [] as { current: unknown }[], at: 0, data: null as unknown, error: null as string | null, fetch: null as null | (() => Promise<unknown>),
  items: (() => Promise.resolve([])) as () => Promise<unknown>, main: (() => Promise.resolve({ id: "main" })) as () => Promise<unknown>, asked: [] as string[] }));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useRef = ((init: unknown) => (h.refs[h.at++] ??= { current: init })) as typeof R.useRef;
  // HT-62: useWaitingRead keeps its answer with useMemo; outside React it is worked out again on each call
  const useMemo = ((f: () => unknown) => f()) as typeof R.useMemo;
  return { ...R, useRef, useMemo, default: { ...R, useRef, useMemo } };
});
vi.mock("./useData", () => ({ useData: (fetch: () => Promise<unknown>) => { h.fetch = fetch; return { data: h.data, error: h.error, reload: () => {}, setData: () => {} }; } }));
vi.mock("../api", () => ({ waitingItems: () => { h.asked.push("waiting_items"); return h.items(); }, mainChat: () => { h.asked.push("main_chat"); return h.main(); },
  // HT-12: everything that waits for you
  waiting: () => { h.asked.push("waiting"); return h.items(); } }));

const { useItemChat, useWaiting, useWaitingItems, useWaitingRead } = await import("./waiting");
const item = (id: string, threadId: string) => ({ id, threadId } as ChatItem);
/** The hook as a redraw of the same page calls it. */
const redraw = (id?: string, asked?: string) => { h.at = 0; return useItemChat(id, asked); };
/** What its read finds, then the redraw with it. */
const found = async (id?: string, asked?: string) => { redraw(id, asked); h.data = await h.fetch!(); return redraw(id, asked); };

beforeEach(() => {
  Object.assign(h, { refs: [], at: 0, data: null, error: null, fetch: null, asked: [], items: () => Promise.resolve([item("m1", "c1"), item("m2", "c2")]), main: () => Promise.resolve({ id: "main" }) });
});

describe("the chat an address opens", () => {
  it("is the one it names, with nothing asked of the computer", async () => {
    expect(redraw("c9")).toEqual({ id: "c9", finding: false });
    expect(await h.fetch!()).toBeNull();
    expect(redraw(undefined)).toEqual({ id: undefined, finding: false });
    expect(redraw("c9", "m1")).toEqual({ id: "c9", finding: false });
    expect(h.asked).toEqual([]);
  });

  it("is the chat the Chief asked in, once that is known", async () => {
    expect(redraw(undefined, "m2")).toEqual({ id: undefined, finding: true });
    expect(await found(undefined, "m2")).toEqual({ id: "c2", finding: false });
    expect(h.asked).not.toContain("main_chat");
  });

  it("is the chat with the Chief for what no longer waits, and on a computer that has no such items", async () => {
    expect(await found(undefined, "answered")).toEqual({ id: "main", finding: false });
    h.items = () => Promise.reject("unknown command");
    h.refs = [];
    expect(await found(undefined, "m1")).toEqual({ id: "main", finding: false });
  });

  it("keeps the chat shown before until the new one is known", async () => {
    redraw("c1");
    expect(redraw(undefined, "m2")).toEqual({ id: "c1", finding: false });
    expect(await found(undefined, "m2")).toEqual({ id: "c2", finding: false });
    // the next notification: the answer for the one before isn't its chat
    expect(redraw(undefined, "m1")).toEqual({ id: "c2", finding: false });
    expect(await found(undefined, "m1")).toEqual({ id: "c1", finding: false });
  });

  it("doesn't look forever when the computer answers neither", () => {
    h.error = "offline";
    expect(redraw(undefined, "m1")).toEqual({ id: undefined, finding: false });
  });
});

describe("what waits for you", () => {
  it("is null until it is known, and then the list", async () => {
    expect(useWaitingItems()).toBeNull();
    expect(await h.fetch!()).toEqual([item("m1", "c1"), item("m2", "c2")]);
  });
  it("is nothing on a computer with an older Hersir, and isn't asked for when off", async () => {
    h.items = () => Promise.reject("unknown command");
    useWaitingItems();
    expect(await h.fetch!()).toEqual([]);
    h.asked = [];
    useWaitingItems(false);
    expect(await h.fetch!()).toEqual([]);
    expect(h.asked).toEqual([]);
  });
});

// HT-12 QA: everything that waits for you, at the end of the main chat (useWaiting)
describe("everything that waits for you", () => {
  it("is null until it is known, and then waiting()'s list as it came", async () => {
    expect(useWaiting()).toBeNull();
    expect(await h.fetch!()).toEqual([item("m1", "c1"), item("m2", "c2")]);
    expect(h.asked).toEqual(["waiting"]);
  });
  it("is nothing on a computer whose Hersir is older than HT-12, and isn't asked for when off (an earlier chat)", async () => {
    // HT-62: the read itself fails (no longer counted as nothing inside it), and the hook shows that as nothing waiting
    h.items = () => Promise.reject("unknown command waiting");
    useWaiting();
    await expect(h.fetch!()).rejects.toBe("unknown command waiting");
    h.error = "unknown command waiting";
    expect(useWaiting()).toEqual([]);
    h.error = null;
    h.asked = [];
    useWaiting(false);
    expect(await h.fetch!()).toEqual([]);
    expect(h.asked).toEqual([]);
  });
  // HT-62 QA: useWaitingRead keeps a failed read apart from an empty list, so hidden blocks aren't dropped after one
  it("as last read: null until known, the list after a read that worked, null after a failed one while useWaiting shows nothing", async () => {
    expect(useWaitingRead()).toEqual({ list: null, read: null });
    h.data = await h.fetch!();
    expect(useWaitingRead()).toEqual({ list: [item("m1", "c1"), item("m2", "c2")], read: [item("m1", "c1"), item("m2", "c2")] });
    h.data = [];
    expect(useWaitingRead()).toEqual({ list: [], read: [] });
    h.error = "refused";
    expect(useWaitingRead()).toEqual({ list: [], read: null });
    expect(useWaiting()).toEqual([]);
  });
});
