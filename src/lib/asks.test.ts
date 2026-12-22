// HT-82 QA: what an ask's block reads (lib/asks.ts), pure:
// - who asks: "The Chief asks", "HT Coordinator asks", from a Coordinator's key, a message's author or an entry of Waiting for you;
// - the ask a Coordinator's ask_you (or start_chat) call made, from the copy of its call under its answer in the main chat
//   (HT-81: the call's result names the ask, item.id); nothing for a call that failed, is still running or is another tool;
// - the asks under the chat's last answer, which Waiting for you leaves out;
// - the one line a block folds to: "You answered: …", "You dismissed it", "Closed by HT Coordinator: …";
// - the asker's pick: `recommended` counts from 1.
import { describe, expect, it } from "vitest";
import { answerText, askedCall, askState, asksWho, CHIEF_ASKS, foldLine, isPick, lastAnswerAsks, messageAsker, oneClick, pickedIn, questionsOf, TYPE_OWN, waitingAsker } from "./asks";
import { groupMessages } from "./chat";
import type { AskQuestion, ChatAsk, ChatMessage } from "../types";

const T0 = new Date(2026, 11, 15, 10, 0).getTime();
const META = { kind: "coordinator", project: "HT", thread: "ht-thread" };
let n = 0;
const msg = (role: string, at: number, more: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id: `m${++n}`, threadId: "main", role, bodyMd: null, createdAt: at, ...more }) as ChatMessage;
const ASK: ChatAsk = { kind: "question", title: "Which database?", taskIds: [], tasks: [], answers: ["Postgres", "SQLite"], waiting: true, recommended: 1 };
/** The item an ask_you call returns (src-tauri/src/tools/write.rs). */
const item = (id: string, more: Record<string, unknown> = {}) =>
  ({ id, title: "Merge HT-61 now?", kind: "question", tasks: ["HT-61"], answers: ["Merge it", "Wait for CI"], recommended: 2, ...more });
/** A copy of a Coordinator's ask_you call under its answer in the main chat. */
const askCall = (at: number, result: unknown, more: Partial<ChatMessage> = {}) => msg("tool", at, {
  toolName: "mcp__hersir__ask_you", authorName: "HT Coordinator", meta: META,
  tool: { input: { title: "Merge HT-61 now?" }, result, isError: false }, ...more });

describe("who asks", () => {
  it("the Chief, or a project's Coordinator by its key", () => {
    expect(asksWho()).toBe("The Chief asks");
    expect(asksWho(null)).toBe(CHIEF_ASKS);
    expect(asksWho("HT")).toBe("HT Coordinator asks");
  });

  it("a message's author: a Coordinator in its own conversation, else the Chief", () => {
    expect(messageAsker({ authorName: "HT Coordinator" })).toBe("HT Coordinator asks");
    expect(messageAsker({ authorName: " UNIV Coordinator " })).toBe("UNIV Coordinator asks");
    expect(messageAsker({ authorName: "Chief" })).toBe("The Chief asks");
    expect(messageAsker({ authorName: null })).toBe("The Chief asks");
    expect(messageAsker({ authorName: "Coordinator of things" })).toBe("The Chief asks");
  });

  it("an entry of Waiting for you, by its head: a Coordinator's own, or the Chief's about a project's card", () => {
    expect(waitingAsker("HT's Coordinator asks")).toBe("HT Coordinator asks");
    expect(waitingAsker("HT's Coordinator asks for your OK")).toBe("HT Coordinator asks");
    expect(waitingAsker("website asks")).toBe("The Chief asks");
    expect(waitingAsker("shop-api asks for your OK")).toBe("The Chief asks");
    expect(waitingAsker("The Chief asks")).toBe("The Chief asks");
  });
});

describe("the ask a Coordinator's ask_you call made (HT-81)", () => {
  it("reads the call's result as the tool row keeps it, a JSON text, with the ask's id, title, kind, cards, answers and pick", () => {
    const m = askCall(T0, JSON.stringify({ ok: true, done: "asked in the chat, where it waits for the user", item: item("ask-1") }));
    expect(askedCall(m)).toEqual({ id: "ask-1", title: "Merge HT-61 now?", kind: "question", tasks: ["HT-61"], answers: ["Merge it", "Wait for CI"], recommended: 2 });
  });

  it("and as an object; an approval; start_chat; the tool's older gizai name", () => {
    expect(askedCall(askCall(T0, { item: item("ask-2", { kind: "approval" }) }))?.kind).toBe("approval");
    expect(askedCall(askCall(T0, { item: item("ask-3") }, { toolName: "mcp__hersir__start_chat" }))?.id).toBe("ask-3");
    expect(askedCall(askCall(T0, { item: item("ask-4") }, { toolName: "mcp__gizai__ask_you" }))?.id).toBe("ask-4");
  });

  it("no pick, no title, cards or answers: null and empty lists, never undefined", () => {
    const a = askedCall(askCall(T0, { item: { id: "ask-5" } }));
    expect(a).toEqual({ id: "ask-5", title: "", kind: "question", tasks: [], answers: [], recommended: null });
    expect(askedCall(askCall(T0, { item: item("ask-6", { recommended: "1", answers: ["A", 2, "B"] }) }))).toMatchObject({ recommended: null, answers: ["A", "B"] });
  });

  it("nothing for a call that failed, is still running, has no ask in its result, or isn't Hersir's ask_you", () => {
    expect(askedCall(askCall(T0, { item: item("x") }, { tool: { result: { item: item("x") }, isError: true } }))).toBeNull();
    expect(askedCall(askCall(T0, undefined, { tool: { input: {} } }))).toBeNull();
    expect(askedCall(askCall(T0, JSON.stringify({ ok: true })))).toBeNull();
    expect(askedCall(askCall(T0, JSON.stringify({ item: { id: "" } })))).toBeNull();
    expect(askedCall(askCall(T0, "not json"))).toBeNull();
    expect(askedCall(askCall(T0, { item: item("x") }, { toolName: "mcp__hersir__create_task" }))).toBeNull();
    expect(askedCall(askCall(T0, { item: item("x") }, { toolName: "ask_you" }))).toBeNull();
    expect(askedCall(msg("agent", T0, { bodyMd: "Merge HT-61 now?", toolName: "mcp__hersir__ask_you", tool: { result: { item: item("x") } } }))).toBeNull();
  });
});

describe("the asks under the chat's last answer, which Waiting for you leaves out", () => {
  it("the Chief's messages that ask something in the last answer, each once", () => {
    const groups = groupMessages([
      msg("user", T0, { bodyMd: "Which one?" }),
      msg("agent", T0 + 1, { id: "a1", authorName: "Chief", bodyMd: "First this.", item: ASK }),
      msg("agent", T0 + 2, { authorName: "Chief", bodyMd: "Some text." }),
      msg("agent", T0 + 3, { id: "a2", authorName: "Chief", bodyMd: "And this.", item: { ...ASK, title: "Which host?" } }),
    ]);
    expect(lastAnswerAsks(groups)).toEqual(["a1", "a2"]);
  });

  it("a Coordinator's answer: the asks of its ask_you calls", () => {
    const groups = groupMessages([
      msg("user", T0, { bodyMd: "Merge it?" }),
      msg("agent", T0 + 1, { authorName: "HT Coordinator", meta: META, bodyMd: "Two things." }),
      askCall(T0 + 2, JSON.stringify({ item: item("c1") })),
      askCall(T0 + 3, JSON.stringify({ item: item("c2") })),
      askCall(T0 + 4, JSON.stringify({ item: item("c1") })),
    ]);
    expect(groups.at(-1)?.coordinator).toBe("HT");
    expect(lastAnswerAsks(groups)).toEqual(["c1", "c2"]);
  });

  it("the Chief's own ask_you call rows don't count (only a Coordinator's copied calls do)", () => {
    const groups = groupMessages([
      msg("agent", T0, { authorName: "Chief", bodyMd: "Asked." }),
      msg("tool", T0 + 1, { toolName: "mcp__hersir__ask_you", authorName: "Chief", tool: { result: JSON.stringify({ item: item("own") }), isError: false } }),
    ]);
    expect(lastAnswerAsks(groups)).toEqual([]);
  });

  it("none when the last group is yours, a summary of the boards, or the chat is empty; an earlier answer's asks don't count", () => {
    expect(lastAnswerAsks([])).toEqual([]);
    const asked = msg("agent", T0, { id: "old", authorName: "Chief", bodyMd: "Which?", item: ASK });
    expect(lastAnswerAsks(groupMessages([asked, msg("user", T0 + 1, { bodyMd: "Postgres" })]))).toEqual([]);
    expect(lastAnswerAsks(groupMessages([asked, msg("user", T0 + 1, { bodyMd: "Hm" }), msg("agent", T0 + 2, { authorName: "Chief", bodyMd: "OK." })]))).toEqual([]);
    const summary = msg("agent", T0 + 1, { authorName: "Chief", bodyMd: "What moved", meta: { kind: "board_summary" } as ChatMessage["meta"], item: ASK });
    const groups = groupMessages([asked, summary]);
    expect(groups.at(-1)?.summary).toBe(true);
    expect(lastAnswerAsks(groups)).toEqual([]);
  });
});

describe("where an ask stands, and the line it folds to", () => {
  it("waits", () => {
    expect(askState({ waiting: true })).toBe("waits");
    expect(foldLine({ waiting: true })).toBe("");
  });

  it("answered: with your answer, or without one known", () => {
    expect(askState({ waiting: false, answeredAt: 5, answer: "Postgres" })).toBe("answered");
    expect(foldLine({ waiting: false, answeredAt: 5, answer: "Postgres" })).toBe("You answered: Postgres");
    expect(foldLine({ waiting: false, answeredAt: 5 })).toBe("You answered it");
    expect(foldLine({ waiting: false, answer: "SQLite" })).toBe("You answered: SQLite");
  });

  it("dismissed, also when it no longer waits without saying why", () => {
    expect(foldLine({ waiting: false, dismissedAt: 7 })).toBe("You dismissed it");
    expect(foldLine({ waiting: false })).toBe("You dismissed it");
  });

  it("closed by the one who asked, which wins over its dismissedAt and an answer", () => {
    const closed = { by: "HT Coordinator", reason: "It merged" };
    expect(askState({ waiting: false, dismissedAt: 7, closed })).toBe("closed");
    expect(foldLine({ waiting: false, dismissedAt: 7, closed })).toBe("Closed by HT Coordinator: It merged");
    expect(foldLine({ waiting: false, answeredAt: 5, answer: "Postgres", closed })).toBe("Closed by HT Coordinator: It merged");
    expect(foldLine({ waiting: false, closed: null, dismissedAt: 7 })).toBe("You dismissed it");
  });
});

describe("the asker's pick and the last row", () => {
  it("recommended counts from 1: the first answer is 1", () => {
    expect(isPick(1, 0)).toBe(true);
    expect(isPick(1, 1)).toBe(false);
    expect(isPick(3, 2)).toBe(true);
    expect(isPick(null, 0)).toBe(false);
    expect(isPick(undefined, 0)).toBe(false);
    expect(isPick(0, 0)).toBe(false);
  });

  it("the last row says Type your own answer", () => {
    expect(TYPE_OWN).toBe("Type your own answer");
  });
});

// Chief questions (tickets/chief-questions.md): an ask with a line under its answers, previews, several picks or several
// questions has `questions`; a plain one is one question of its answers. What your picks send is what the Chief hears.
describe("an ask's questions, and what your picks send", () => {
  const q = (question: string, labels: string[], o: Partial<AskQuestion> = {}): AskQuestion =>
    ({ question, answers: labels.map((label) => ({ label })), recommended: null, multiple: false, ...o });

  it("a plain ask is one question of its answers and its pick; one with questions is them", () => {
    expect(questionsOf({ answers: ["Yes", "No"], recommended: 2 })).toEqual([{ question: "", answers: [{ label: "Yes" }, { label: "No" }], recommended: 2, multiple: false }]);
    expect(questionsOf({ answers: [] })).toEqual([{ question: "", answers: [], recommended: null, multiple: false }]);
    const qs = [q("Which?", ["A", "B"]), q("Where?", ["C", "D"])];
    expect(questionsOf({ answers: ["A", "B"], questions: qs })).toBe(qs);
    expect(questionsOf({ answers: ["A"], questions: [] })).toEqual([q("", ["A"])]);
  });

  it("one question: the labels picked, joined by commas, in the answers' order", () => {
    expect(answerText([q("", ["Postgres", "SQLite", "MySQL"], { multiple: true })], [[2, 0]])).toBe("Postgres, MySQL");
    expect(answerText([q("", ["Postgres"])], [[0]])).toBe("Postgres");
  });

  it("several questions: a line each, the question and then its answer", () => {
    const qs = [q("Which database?", ["Postgres", "SQLite"]), q("Jobs that run first", ["Import", "Export", "Mail"], { multiple: true })];
    expect(answerText(qs, [[0], [1, 2]])).toBe("Which database? Postgres\nJobs that run first: Export, Mail");
  });

  it("which answers your answer picked, when it is read again", () => {
    const one = q("", ["Postgres", "SQLite"]), many = q("", ["Postgres", "SQLite", "MySQL"], { multiple: true });
    expect(pickedIn("Postgres", one, 0)).toBe(true);
    expect(pickedIn("Postgres", one, 1)).toBe(false);
    expect(pickedIn("Postgres, MySQL", many, 2)).toBe(true);
    expect(pickedIn("Postgres, MySQL", many, 1)).toBe(false);
    expect(pickedIn(null, one, 0)).toBe(false);
  });
});

describe("Chief questions: whether one click on a ready answer answers the ask", () => {
  const q = (multiple: boolean) => ({ question: "", answers: [{ label: "A" }, { label: "B" }], multiple });
  it("a plain ask, or one question with lines under its answers: yes; several picks or several questions: no", () => {
    expect(oneClick({})).toBe(true);
    expect(oneClick({ questions: [q(false)] })).toBe(true);
    expect(oneClick({ questions: [q(true)] })).toBe(false);
    expect(oneClick({ questions: [q(false), q(false)] })).toBe(false);
  });
});
