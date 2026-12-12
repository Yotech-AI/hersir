// HT-29 QA: what the two blocks under a Chief answer read (src/lib/chatBlocks.ts). create_task calls that follow each other
// in one answer, in one project, fold into one part ("24 cards made in shop-web"; up to three stay one line); a call that
// ended with an error, another tool, the Chief's text or a card of another project ends the run; one call alone stays a
// tool card. The head's quieter line counts the cards running, then the cards per column, furthest along first. A pull
// request row says its checks while it is open and they run or failed, else QA's verdict; a merged one never says its
// checks. The results are as `task_done` in src-tauri/src/tools/write.rs writes them.
import { describe, expect, it } from "vitest";
import {
  afterCards, filesLabel, foldCardsMade, keyOf, MADE_LINE_MAX, MADE_SHOWN, madeCard, madeCounts, madeTitle, PULLS_SHOWN,
  pullStanding, runAtOnce, showAll, type MadeCard,
} from "./chatBlocks";
import type { ChatMessage, Task } from "../types";
import writeRs from "../../src-tauri/src/tools/write.rs?raw";

let n = 0;
const msg = (role: string, more: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id: `m${++n}`, threadId: "c1", role, bodyMd: role === "tool" ? "Called" : "Text", createdAt: n, ...more });
const said = (md: string) => msg("agent", { bodyMd: md });
/** One create_task call as the chat keeps it: its input and `task_done`'s result. */
const made = (identifier: string, more: { title?: string; column?: string; buildsOn?: string[]; project?: string; isError?: boolean;
  result?: string; prefix?: string; name?: string } = {}) => {
  const task: Record<string, unknown> = { id: `id-${identifier}`, identifier, title: more.title ?? `Title of ${identifier}`, column: more.column ?? "Backlog",
    assignee: null, labels: [], hold: null, testing: false };
  if (more.buildsOn) task.builds_on = more.buildsOn;
  return msg("tool", {
    toolName: `${more.prefix ?? "mcp__hersir__"}${more.name ?? "create_task"}`,
    tool: { input: { title: task.title, ...(more.project ? { project: more.project } : {}) },
      result: more.result ?? JSON.stringify({ ok: true, done: "made", task, link: "hersir:task/x" }), isError: more.isError ?? false },
  });
};
const kinds = (items: ChatMessage[]) => foldCardsMade(items).map((p) => (p.kind === "made" ? `made:${p.cards.map((c) => c.identifier).join(",")}` : p.m.role));
const task = (id: string, stateName: string, stateCategory: string, more: Partial<Task> = {}) =>
  ({ id, identifier: id.replace("id-", ""), title: "", stateName, stateCategory, ...more }) as Task;

describe("a card a create_task call made (madeCard)", () => {
  it("reads the card from task_done's result: id, identifier, title, column, what it builds on, and the project asked for", () => {
    expect(madeCard(made("WEB-55", { title: "Checkout page", column: "To do", buildsOn: ["WEB-52", "WEB-54"], project: "shop-web" })))
      .toEqual({ id: "id-WEB-55", identifier: "WEB-55", title: "Checkout page", column: "To do", buildsOn: ["WEB-52", "WEB-54"], project: "shop-web" });
  });

  it("reads Hersir's create_task under its old gizai prefix too", () => {
    expect(madeCard(made("WEB-1", { prefix: "mcp__gizai__" }))?.identifier).toBe("WEB-1");
  });

  it("is null for a call that failed, has no result yet, another tool, a tool from outside Hersir or a result without a card", () => {
    expect(madeCard(made("WEB-1", { isError: true }))).toBeNull();
    const pending = made("WEB-1");
    pending.tool = { input: {} };
    expect(madeCard(pending)).toBeNull();
    expect(madeCard(made("WEB-1", { name: "move_task" }))).toBeNull();
    expect(madeCard(made("WEB-1", { prefix: "mcp__linear__" }))).toBeNull();
    expect(madeCard(made("WEB-1", { result: "not json" }))).toBeNull();
    expect(madeCard(made("WEB-1", { result: JSON.stringify({ ok: true, task: { identifier: "WEB-1" } }) }))).toBeNull();
    expect(madeCard(said("I made WEB-1"))).toBeNull();
  });

  it("reads the fields write.rs's task_done writes, by their names there", () => {
    expect(writeRs).toContain(`json!({"id": t.id, "identifier": t.identifier, "title": t.title, "column": t.state_name,`);
    expect(writeRs).toContain(`task["builds_on"] = json!(on.iter().map(|l| l.identifier.clone()).collect::<Vec<_>>());`);
    expect(writeRs).toContain(`let mut v = json!({"ok": true, "done": what, "task": task,`);
  });
});

describe("create_task calls folded (foldCardsMade)", () => {
  it("folds an answer that makes 24 cards into one part, not 24 tool cards, in their order", () => {
    const ids = Array.from({ length: 24 }, (_, i) => `WEB-${41 + i}`);
    const parts = foldCardsMade([said("I'll make the cards."), ...ids.map((id) => made(id, { project: "shop-web" })), said("Done.")]);
    expect(parts.map((p) => p.kind)).toEqual(["message", "made", "message"]);
    const block = parts[1]!;
    expect(block.kind === "made" && block.cards.map((c) => c.identifier)).toEqual(ids);
    expect(parts.filter((p) => p.kind === "message" && p.m.role === "tool")).toHaveLength(0);
  });

  it("keys the folded part by its first call, so it keeps its place while the answer grows", () => {
    const first = made("API-41");
    const a = foldCardsMade([first, made("API-42")]);
    const b = foldCardsMade([first, made("API-42"), made("API-43")]);
    expect(a[0]!.kind === "made" && a[0]!.key).toBe(first.id);
    expect(b[0]!.kind === "made" && b[0]!.key).toBe(first.id);
  });

  it("leaves one create_task alone as its tool card", () => {
    expect(kinds([said("x"), made("API-41"), said("y")])).toEqual(["agent", "tool", "agent"]);
  });

  it("folds two calls already (the one-line form)", () => {
    expect(kinds([made("API-41"), made("API-42")])).toEqual(["made:API-41,API-42"]);
  });

  it("ends a run at the Chief's text, at another tool and at a call that failed, which stay as they are", () => {
    const failed = made("API-43", { isError: true });
    expect(kinds([made("API-41"), made("API-42"), said("Next"), made("API-43"), made("API-44")]))
      .toEqual(["made:API-41,API-42", "agent", "made:API-43,API-44"]);
    expect(kinds([made("API-41"), made("API-42"), made("API-1", { name: "move_task" }), made("API-43")]))
      .toEqual(["made:API-41,API-42", "tool", "tool"]);
    const parts = foldCardsMade([made("API-41"), failed, made("API-44")]);
    expect(parts.map((p) => p.kind)).toEqual(["message", "message", "message"]);
    expect(parts[1]!.kind === "message" && parts[1]!.m).toBe(failed);
  });

  it("splits calls that follow each other but make cards in two projects", () => {
    expect(kinds([made("API-41"), made("API-42"), made("WEB-7"), made("WEB-8"), made("WEB-9")]))
      .toEqual(["made:API-41,API-42", "made:WEB-7,WEB-8,WEB-9"]);
    expect(kinds([made("API-41"), made("WEB-7"), made("API-42")])).toEqual(["tool", "tool", "tool"]);
  });

  it("keeps every message that isn't folded, in order", () => {
    const items = [said("a"), made("API-41"), msg("tool", { toolName: "Bash" }), said("b")];
    expect(foldCardsMade(items).map((p) => p.kind === "message" && p.m)).toEqual(items);
  });

  it("is empty for an empty answer", () => {
    expect(foldCardsMade([])).toEqual([]);
  });
});

describe("the block's words", () => {
  it("names the count and the project: 24 cards made in shop-web, 1 card made in shop-api", () => {
    expect(madeTitle(24, "shop-web")).toBe("24 cards made in shop-web");
    expect(madeTitle(1, "shop-api")).toBe("1 card made in shop-api");
  });

  it("says Show all 24, 3 run at once, after WEB-52, WEB-54, and 6 files or 1 file", () => {
    expect(showAll(24)).toBe("Show all 24");
    expect(runAtOnce(3)).toBe("3 run at once");
    expect(afterCards(["WEB-52", "WEB-54"])).toBe("after WEB-52, WEB-54");
    expect(filesLabel(6)).toBe("6 files");
    expect(filesLabel(1)).toBe("1 file");
  });

  it("keeps up to three cards on one line, shows six rows before Show all and five pull requests before and N more", () => {
    expect([MADE_LINE_MAX, MADE_SHOWN, PULLS_SHOWN]).toEqual([3, 6, 5]);
  });

  it("reads a project's key from an identifier", () => {
    expect(keyOf("WEB-52")).toBe("WEB");
    expect(keyOf("shop-api-7")).toBe("SHOP-API");
    expect(keyOf("WEB")).toBe("");
  });
});

describe("the head's quieter line (madeCounts)", () => {
  const cards: MadeCard[] = Array.from({ length: 24 }, (_, i) => ({ id: `id-WEB-${i}`, identifier: `WEB-${i}`, title: "", column: "Backlog", buildsOn: [] }));

  it("says 3 running · 3 in To do · 18 in Backlog, as the frame does", () => {
    const now = new Map(cards.map((c, i) => [c.id, i < 6 ? task(c.id, "To do", "ready") : task(c.id, "Backlog", "backlog")]));
    const running = new Set(cards.slice(0, 3).map((c) => c.id));
    expect(madeCounts(cards, now, running)).toBe("3 running · 3 in To do · 18 in Backlog");
  });

  it("follows the cards as they are now, not the column create_task said", () => {
    const now = new Map(cards.map((c, i) => [c.id, i === 0 ? task(c.id, "Done", "done") : task(c.id, "Backlog", "backlog")]));
    expect(madeCounts(cards, now, new Set())).toBe("1 in Done · 23 in Backlog");
  });

  it("puts the columns furthest along first, then by name, and a card not known yet by its column at the end", () => {
    const few = cards.slice(0, 5);
    const now = new Map([[few[0]!.id, task(few[0]!.id, "Backlog", "backlog")], [few[1]!.id, task(few[1]!.id, "Review", "review")],
      [few[2]!.id, task(few[2]!.id, "In progress", "in_progress")], [few[3]!.id, task(few[3]!.id, "Testing", "testing")]]);
    expect(madeCounts(few.slice(0, 4), now, new Set())).toBe("1 in Review · 1 in Testing · 1 in In progress · 1 in Backlog");
    // the fifth isn't known yet: it counts in the column create_task gave it (Backlog), with the known one there
    expect(madeCounts(few, now, new Set())).toBe("1 in Review · 1 in Testing · 1 in In progress · 2 in Backlog");
    const unknown = [{ ...few[4]!, column: "Icebox" }];
    expect(madeCounts([...few.slice(0, 2), ...unknown], now, new Set())).toBe("1 in Review · 1 in Backlog · 1 in Icebox");
  });

  it("counts a running card as running only, and is empty with nothing to count", () => {
    const one = cards.slice(0, 1);
    expect(madeCounts(one, new Map([[one[0]!.id, task(one[0]!.id, "In progress", "in_progress")]]), new Set([one[0]!.id]))).toBe("1 running");
    expect(madeCounts([{ ...one[0]!, column: "" }], new Map(), new Set())).toBe("");
  });
});

describe("what a pull request row says after its branches (pullStanding)", () => {
  it("says Checks running or Checks failed while it is open or a draft", () => {
    expect(pullStanding({ state: "open", checks: "running", qa: "passed" })).toEqual({ text: "Checks running", kind: "running" });
    expect(pullStanding({ state: "draft", checks: "failed", qa: "passed" })).toEqual({ text: "Checks failed", kind: "failed" });
  });

  it("says QA's verdict once its checks passed, and on a merged or closed one whatever its checks did", () => {
    expect(pullStanding({ state: "open", checks: "passed", qa: "passed" })).toEqual({ text: "QA passed", kind: "passed" });
    expect(pullStanding({ state: "merged", checks: "running", qa: "passed" })).toEqual({ text: "QA passed", kind: "passed" });
    expect(pullStanding({ state: "closed", checks: "failed", qa: "failed" })).toEqual({ text: "QA failed", kind: "failed" });
  });

  it("says nothing without checks to tell and before QA's first verdict", () => {
    expect(pullStanding({ state: "open", checks: null, qa: null })).toBeNull();
    expect(pullStanding({ state: "merged", checks: "failed", qa: undefined })).toBeNull();
  });
});
