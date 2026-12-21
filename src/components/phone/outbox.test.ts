// HT-150 QA: what the phone keeps of the chat (components/phone/outbox.ts), for C6 (the phone offline) and C7 (the
// computer asleep): per computer, the chat you write in, its Chief without its instructions, and the messages written
// meanwhile, in localStorage hersir.chat.outbox so a reload keeps them. Cancel (dropWaiting) takes one out; Sign out
// forgets all, a computer that removed the phone its own. A send that failed because the phone or PC went is told apart
// from one PC refused. localStorage is a stand-in here (the tests run in Node); resetOutbox stands for a reload.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Member } from "../../types";

const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v); },
  removeItem: (k: string) => { store.delete(k); },
});

const { OUTBOX_KEY, addWaiting, dropWaiting, forgetOutbox, keptChat, liteAgent, lostConnection, outboxOf, rememberChat, resetOutbox } = await import("./outbox");

const chief = {
  actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "chief", status: "active", isLead: true, chatEnabled: true,
  adapter: "claude", model: "opus", instructions: "SECRET INSTRUCTIONS", allowedTools: ["Bash"],
} as unknown as Member;

/** What localStorage holds, parsed. */
const stored = () => (store.has(OUTBOX_KEY) ? JSON.parse(store.get(OUTBOX_KEY)!) : null);
/** A reload: the module's memory goes, localStorage stays. */
const reload = () => resetOutbox();

beforeEach(() => { store.clear(); reload(); });

describe("what the phone keeps of the chat (HT-150)", () => {
  it("the key is hersir.chat.outbox", () => {
    expect(OUTBOX_KEY).toBe("hersir.chat.outbox");
  });

  it("the chat and its Chief are kept per computer, the Chief without its instructions, and a reload keeps them", () => {
    rememberChat("pc", "t1", chief);
    rememberChat("mac", "t9", { ...chief, name: "Boss" } as Member);
    expect(JSON.stringify(stored())).not.toContain("SECRET");
    expect(JSON.stringify(stored())).not.toContain("allowedTools");
    reload();
    expect(keptChat("pc")).toMatchObject({ thread: "t1", agent: { actorId: "lead", name: "Chief", model: "opus" }, waiting: [] });
    expect(keptChat("mac")?.thread).toBe("t9");
    expect(keptChat("mac")?.agent?.name).toBe("Boss");
    expect(liteAgent(chief)).not.toHaveProperty("instructions");
    expect(keptChat("other")).toBeNull();
    expect(keptChat(null)).toBeNull();
  });

  it("messages written meanwhile wait in the order written, with their files and what they answer, and survive a reload", () => {
    rememberChat("pc", "t1", chief);
    const a = addWaiting("pc", { thread: "t1", text: "First", files: [] });
    const b = addWaiting("pc", { thread: "t1", text: "Second", files: ["/p/IMG_1.png"], answers: "ask-7" });
    const c = addWaiting("pc", { thread: "t1", text: "Third", files: [] });
    expect(new Set([a.key, b.key, c.key]).size).toBe(3);
    reload();
    const w = keptChat("pc")!.waiting;
    expect(w.map((x) => x.text)).toEqual(["First", "Second", "Third"]);
    expect(w[1]).toMatchObject({ thread: "t1", files: ["/p/IMG_1.png"], answers: "ask-7" });
    expect(w[0]).not.toHaveProperty("answers");
  });

  it("Cancel takes one out and leaves the others in their order; a key it doesn't hold changes nothing", () => {
    const a = addWaiting("pc", { thread: "t1", text: "First", files: [] });
    const b = addWaiting("pc", { thread: "t1", text: "Second", files: [] });
    addWaiting("pc", { thread: "t1", text: "Third", files: [] });
    dropWaiting("pc", b.key);
    reload();
    expect(keptChat("pc")!.waiting.map((x) => x.text)).toEqual(["First", "Third"]);
    const before = store.get(OUTBOX_KEY);
    dropWaiting("pc", "no-such-key");
    expect(store.get(OUTBOX_KEY)).toBe(before);
    dropWaiting("pc", a.key);
    expect(keptChat("pc")!.waiting.map((x) => x.text)).toEqual(["Third"]);
  });

  it("a computer with nothing left kept is let go, and an empty store leaves no key behind", () => {
    const a = addWaiting("pc", { thread: "t1", text: "Only", files: [] });
    dropWaiting("pc", a.key);
    expect(keptChat("pc")).toBeNull();
    expect(store.has(OUTBOX_KEY)).toBe(false);
  });

  it("Sign out forgets every computer; a computer that removed the phone forgets only its own", () => {
    rememberChat("pc", "t1", chief);
    addWaiting("pc", { thread: "t1", text: "Waits", files: [] });
    rememberChat("mac", "t9", chief);
    forgetOutbox("pc");
    reload();
    expect(keptChat("pc")).toBeNull();
    expect(keptChat("mac")?.thread).toBe("t9");
    forgetOutbox();
    reload();
    expect(keptChat("mac")).toBeNull();
    expect(store.has(OUTBOX_KEY)).toBe(false);
  });

  it("something unreadable in storage is none, and entries that aren't messages are left out", () => {
    expect(outboxOf("not json")).toEqual({});
    expect(outboxOf("[1,2]")).toEqual({});
    expect(outboxOf(null)).toEqual({});
    const got = outboxOf(JSON.stringify({ pc: { thread: "t1", agent: { name: "no id" }, waiting: [{ key: "k", thread: "t1", text: "ok", files: [] }, { text: 3 }] }, bad: 5 }));
    expect(Object.keys(got)).toEqual(["pc"]);
    expect(got.pc!.agent).toBeNull();
    expect(got.pc!.waiting.map((w) => w.text)).toEqual(["ok"]);
  });

  it("a send that failed because PC went waits again; one PC refused doesn't", () => {
    expect(lostConnection(new Error("PC is offline."), "PC")).toBe(true);
    expect(lostConnection(new Error("PC went offline before it answered. Try again."), "PC")).toBe(true);
    expect(lostConnection(new Error("The Chief can't take files that big."), "PC")).toBe(false);
    expect(lostConnection(new Error("MacBook is offline."), "PC")).toBe(false);
    // the phone itself without network: always waits
    vi.stubGlobal("navigator", { onLine: false });
    try {
      expect(lostConnection(new Error("anything"), "PC")).toBe(true);
    } finally {
      vi.unstubAllGlobals();
      vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); }, removeItem: (k: string) => { store.delete(k); } });
    }
  });
});
