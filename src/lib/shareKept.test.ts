// GA-421 QA: the kept answers of lib/share.ts. A data hook's read in READS keeps its last answer (keyed by command and
// arguments as shared() makes them), at most KEPT_MAX = 50, the least recently used dropped first; peekFetch answers a
// hook's fetch from them alone and never asks the backend. A read the map doesn't know, a call outside a hook's fetch and
// a read that failed keep nothing; a notice about one of a kept read's tables marks it old; forgetKept (lib/hosts.ts, the
// workspace changed) drops everything kept and on its way, an answer to a read asked before it isn't kept, and while the
// window switches nothing is kept.
import { beforeEach, describe, expect, it } from "vitest";
import { KEPT_MAX, forgetKept, forgetReads, keptAnswer, keptCount, peekFetch, runFetch, shared } from "./share";
import { READS } from "./tables";

type Held = { cmd: string; args: unknown; answer: (v: unknown) => void; fail: (e: unknown) => void };
/** A backend that holds each call until the test answers it, and counts them; `invoke` goes through shared() as
 *  src/api.ts's does. */
function backend() {
  const calls: Held[] = [];
  const invoke = (cmd: string, args?: Record<string, unknown>): Promise<unknown> => shared(cmd, args, () => new Promise((answer, fail) => {
    calls.push({ cmd, args, answer, fail });
  }));
  return { calls, invoke };
}
const flush = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };

/** A hook's read, answered: its answer is kept (when the map knows it). */
async function keepRead(b: ReturnType<typeof backend>, cmd: string, args: Record<string, unknown> | undefined, value: unknown) {
  const r = runFetch(() => b.invoke(cmd, args));
  b.calls[b.calls.length - 1].answer(value);
  await r.answer;
  await flush();
}

beforeEach(() => { forgetKept(); });

describe("what is kept", () => {
  it("a hook's read in READS keeps its answer once it is in; peekFetch gives it with no backend call", async () => {
    const b = backend();
    const r = runFetch(() => b.invoke("list_tasks", { filter: {} }));
    // on its way: nothing kept yet
    expect(keptAnswer("list_tasks", { filter: {} })).toBeUndefined();
    expect(peekFetch(() => b.invoke("list_tasks", { filter: {} }))).toBeNull();
    b.calls[0].answer([{ id: "t1" }]);
    await r.answer;
    await flush();
    expect(keptAnswer("list_tasks", { filter: {} })).toEqual({ value: [{ id: "t1" }], old: false });
    expect(peekFetch(() => b.invoke("list_tasks", { filter: {} }))).toEqual({ value: [{ id: "t1" }] });
    // a fetch that chains then and catch on its read answers from it too
    expect(peekFetch(() => b.invoke("list_tasks", { filter: {} }).then((ts) => (ts as unknown[]).length).catch(() => -1))).toEqual({ value: 1 });
    expect(b.calls).toHaveLength(1);
  });

  it("the key is the command and its arguments by value: equal arguments find it, other arguments don't", async () => {
    const b = backend();
    await keepRead(b, "list_tasks", { filter: { projectId: "p1" } }, ["p1's"]);
    expect(peekFetch(() => b.invoke("list_tasks", { filter: { projectId: "p1" } }))).toEqual({ value: ["p1's"] });
    expect(peekFetch(() => b.invoke("list_tasks", { filter: { projectId: "p2" } }))).toBeNull();
    expect(peekFetch(() => b.invoke("list_tasks", { filter: {} }))).toBeNull();
    expect(peekFetch(() => b.invoke("get_task", { filter: { projectId: "p1" } }))).toBeNull();
    // no arguments and null arguments are the same key, as in shared()
    await keepRead(b, "list_projects", undefined, ["p"]);
    expect(keptAnswer("list_projects", null)).toEqual({ value: ["p"], old: false });
    expect(b.calls).toHaveLength(2);
  });

  it("a read that isn't in READS (app_info, a write, the chat's messages) is never kept, nor answered by peekFetch", async () => {
    const b = backend();
    for (const cmd of ["app_info", "move_task", "chat_messages", "hosts"]) {
      expect(READS[cmd], cmd).toBeUndefined();
      await keepRead(b, cmd, { id: "x" }, { what: cmd });
      expect(keptAnswer(cmd, { id: "x" }), cmd).toBeUndefined();
    }
    expect(keptCount()).toBe(0);
    // with something kept, peekFetch still answers nothing for them, and asks the backend nothing
    await keepRead(b, "list_docs", { projectId: "p1" }, []);
    const before = b.calls.length;
    expect(peekFetch(() => b.invoke("app_info"))).toBeNull();
    expect(peekFetch(() => b.invoke("chat_messages", { threadId: "c1" }))).toBeNull();
    // a kept read beside one the map doesn't know: no answer either
    expect(peekFetch(() => b.invoke("list_docs", { projectId: "p1" }).then(() => b.invoke("app_info")))).toBeNull();
    await flush();
    expect(b.calls).toHaveLength(before);
    expect(keptCount()).toBe(1);
  });

  it("a call outside a hook's fetch (a read right after a write) is not kept", async () => {
    const b = backend();
    const p = b.invoke("list_tasks", { filter: {} });
    b.calls[0].answer(["outside"]);
    await p;
    await flush();
    expect(keptAnswer("list_tasks", { filter: {} })).toBeUndefined();
    expect(keptCount()).toBe(0);
  });

  it("a read that failed loses its kept answer: the next open shows nothing kept", async () => {
    const b = backend();
    await keepRead(b, "list_users", undefined, [{ id: "u1" }]);
    expect(keptAnswer("list_users")).toBeDefined();
    const again = runFetch(() => b.invoke("list_users"));
    b.calls[1].fail("database is locked");
    await expect(again.answer).rejects.toBe("database is locked");
    await flush();
    expect(keptAnswer("list_users")).toBeUndefined();
    expect(peekFetch(() => b.invoke("list_users"))).toBeNull();
  });

  it("a newer answer replaces the kept one", async () => {
    const b = backend();
    await keepRead(b, "get_team", { id: null }, { name: "old" });
    await keepRead(b, "get_team", { id: null }, { name: "new" });
    expect(keptAnswer("get_team", { id: null })).toEqual({ value: { name: "new" }, old: false });
    expect(keptCount()).toBe(1);
  });
});

describe("at most 50, the least recently used dropped first", () => {
  it("KEPT_MAX is 50", () => {
    expect(KEPT_MAX).toBe(50);
  });

  it("the 51st answer drops the least recently used; a peek and a new answer each count as a use", async () => {
    const b = backend();
    for (let i = 0; i < 50; i++) await keepRead(b, "get_task", { id: `t${i}` }, { id: `t${i}` });
    expect(keptCount()).toBe(50);
    // t0 shown again (a page opened, peekFetch): now the most recently used
    expect(peekFetch(() => b.invoke("get_task", { id: "t0" }))).toEqual({ value: { id: "t0" } });
    // t1 asked again and answered: used too
    await keepRead(b, "get_task", { id: "t1" }, { id: "t1", again: true });
    // keptAnswer only looks: t2 stays the least recently used
    expect(keptAnswer("get_task", { id: "t2" })).toBeDefined();

    await keepRead(b, "get_task", { id: "t50" }, { id: "t50" });
    expect(keptCount()).toBe(50);
    expect(keptAnswer("get_task", { id: "t2" })).toBeUndefined();
    for (const id of ["t0", "t1", "t3", "t49", "t50"]) expect(keptAnswer("get_task", { id }), id).toBeDefined();

    await keepRead(b, "list_projects", undefined, []);
    expect(keptCount()).toBe(50);
    expect(keptAnswer("get_task", { id: "t3" })).toBeUndefined();
    expect(keptAnswer("get_task", { id: "t0" })).toBeDefined();
    expect(keptAnswer("get_task", { id: "t1" })).toEqual({ value: { id: "t1", again: true }, old: false });
  });

  it("many more reads than 50: still 50 kept, the newest ones", async () => {
    const b = backend();
    for (let i = 0; i < 120; i++) await keepRead(b, "get_doc", { id: `d${i}` }, i);
    expect(keptCount()).toBe(50);
    expect(keptAnswer("get_doc", { id: "d69" })).toBeUndefined();
    expect(keptAnswer("get_doc", { id: "d70" })).toEqual({ value: 70, old: false });
    expect(keptAnswer("get_doc", { id: "d119" })).toEqual({ value: 119, old: false });
  });
});

describe("a write's notice marks a kept answer old", () => {
  it("forgetReads(table): the kept reads of that table are old, others aren't; an old one still answers at once", async () => {
    const b = backend();
    await keepRead(b, "list_tasks", { filter: {} }, ["cards"]);
    await keepRead(b, "list_docs", { projectId: "p1" }, ["docs"]);
    await keepRead(b, "list_projects", undefined, ["projects"]);
    forgetReads("tasks");
    expect(keptAnswer("list_tasks", { filter: {} })).toEqual({ value: ["cards"], old: true });
    // list_projects shows the projects' open cards: "tasks" is one of its tables
    expect(keptAnswer("list_projects")?.old).toBe(true);
    expect(keptAnswer("list_docs", { projectId: "p1" })).toEqual({ value: ["docs"], old: false });
    expect(peekFetch(() => b.invoke("list_tasks", { filter: {} }))).toEqual({ value: ["cards"] });
    // the answer asked after the notice is fresh again
    await keepRead(b, "list_tasks", { filter: {} }, ["cards, moved"]);
    expect(keptAnswer("list_tasks", { filter: {} })).toEqual({ value: ["cards, moved"], old: false });
  });

  it("a read asked before a notice and answered after it is kept as old (it may have read before the write)", async () => {
    const b = backend();
    const r = runFetch(() => b.invoke("list_tasks", { filter: {} }));
    forgetReads("tasks");
    b.calls[0].answer(["before the write"]);
    await r.answer;
    await flush();
    expect(keptAnswer("list_tasks", { filter: {} })).toEqual({ value: ["before the write"], old: true });
    // a notice about a table it doesn't read leaves an answer fresh
    const s = runFetch(() => b.invoke("list_docs", { projectId: "p1" }));
    forgetReads("contacts");
    b.calls[1].answer([]);
    await s.answer;
    await flush();
    expect(keptAnswer("list_docs", { projectId: "p1" })?.old).toBe(false);
  });
});

describe("forgetKept: another workspace", () => {
  it("drops every kept answer and every read on its way; an answer asked before it isn't kept", async () => {
    const b = backend();
    await keepRead(b, "list_tasks", { filter: {} }, ["host's cards"]);
    await keepRead(b, "get_team", { id: null }, { name: "host's team" });
    const before = runFetch(() => b.invoke("list_projects"));
    expect(b.calls).toHaveLength(3);
    forgetKept();
    expect(keptCount()).toBe(0);
    expect(peekFetch(() => b.invoke("list_tasks", { filter: {} }))).toBeNull();
    // a hook of the new workspace doesn't join the read on its way from the old one
    const after = runFetch(() => b.invoke("list_projects"));
    expect(b.calls).toHaveLength(4);
    b.calls[2].answer(["host's projects"]);
    await before.answer;
    await flush();
    expect(keptAnswer("list_projects")).toBeUndefined();
    b.calls[3].answer(["this computer's projects"]);
    expect(await after.answer).toEqual(["this computer's projects"]);
    await flush();
    expect(keptAnswer("list_projects")).toEqual({ value: ["this computer's projects"], old: false });
  });

  it("while switching (forgetKept(true)) nothing is kept; once switched (forgetKept()) answers are kept again", async () => {
    const b = backend();
    forgetKept(true);
    await keepRead(b, "list_tasks", { filter: {} }, ["during the switch"]);
    expect(keptCount()).toBe(0);
    // a read asked while switching and answered after the switch: not kept either
    const r = runFetch(() => b.invoke("list_teams"));
    forgetKept();
    b.calls[1].answer(["teams"]);
    await r.answer;
    await flush();
    expect(keptCount()).toBe(0);
    await keepRead(b, "list_tasks", { filter: {} }, ["after"]);
    expect(keptAnswer("list_tasks", { filter: {} })).toEqual({ value: ["after"], old: false });
  });

  it("a failure of a read asked before forgetKept doesn't drop the new workspace's kept answer", async () => {
    const b = backend();
    const old = runFetch(() => b.invoke("list_users"));
    forgetKept();
    await keepRead(b, "list_users", undefined, ["new workspace's people"]);
    b.calls[0].fail("PC is offline.");
    await expect(old.answer).rejects.toBe("PC is offline.");
    await flush();
    expect(keptAnswer("list_users")).toEqual({ value: ["new workspace's people"], old: false });
  });
});

describe("peekFetch never asks the backend", () => {
  it("Promise.all, an await on a kept read, Promise.resolve: null, and nothing asked afterwards", async () => {
    const b = backend();
    await keepRead(b, "list_tasks", { filter: {} }, ["cards"]);
    await keepRead(b, "get_team", { id: null }, { name: "team" });
    const before = b.calls.length;
    expect(peekFetch(() => Promise.all([b.invoke("list_tasks", { filter: {} }), b.invoke("get_team", { id: null })]))).toBeNull();
    expect(peekFetch(async () => {
      const t = await b.invoke("get_team", { id: null });
      // never reached: the kept read doesn't answer outside peekFetch
      return [t, await b.invoke("list_docs", { projectId: "p1" })];
    })).toBeNull();
    expect(peekFetch(() => Promise.resolve("plain"))).toBeNull();
    expect(peekFetch(() => b.invoke("list_tasks", { filter: {} }).then(() => b.invoke("list_labels")))).toBeNull();
    await flush();
    expect(b.calls).toHaveLength(before);
  });

  it("a fetch that throws or is refused at once (a host that can't be reached): null, with no unhandled rejection", async () => {
    const b = backend();
    await keepRead(b, "list_tasks", { filter: {} }, ["cards"]);
    expect(peekFetch(() => { throw new Error("boom"); })).toBeNull();
    expect(peekFetch(() => Promise.reject("PC is offline."))).toBeNull();
    await flush();
  });

  it("nothing kept: null, without calling the fetch", () => {
    let called = 0;
    expect(peekFetch(() => { called++; return Promise.resolve(1); })).toBeNull();
    expect(called).toBe(0);
  });
});
