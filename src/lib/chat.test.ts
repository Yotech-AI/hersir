import { describe, expect, it } from "vitest";
import { applyDraft, chatRunsOn, dayLabel, editedOf, editedText, groupMessages, highlight, hitAuthor, RECENT_MAX, replyQuote, snippet, startsDay, timeOfDay, toolCard,
  toolKind, toolName, turnIn, turnsOf, withSnapshot, type DraftChange, type Group, type LiveDraft } from "./chat";
import type { ChatMessage } from "../types";

const base: ChatMessage = { id: "m", threadId: "t", role: "tool", authorId: "a", authorName: "Team Lead", bodyMd: null, runId: "r", toolName: null, tool: null, createdAt: 1_000_000 };
const tool = (name: string, tool: Record<string, unknown>): ChatMessage => ({ ...base, toolName: name, tool });

describe("toolName", () => {
  it("drops the hersir server prefix (GA-433)", () => {
    expect(toolName("mcp__hersir__create_task")).toBe("create_task");
    expect(toolName("Read")).toBe("Read");
  });
});

describe("toolCard", () => {
  it("links a write to what it made", () => {
    const c = toolCard(tool("mcp__hersir__create_task", { id: "t1", input: { title: "Export" },
      result: JSON.stringify({ ok: true, link: { page: "task", id: "abc", label: "KADE-14 Export" } }), isError: false }));
    expect(c).toMatchObject({ verb: "Created task", label: "KADE-14 Export", href: "#/task/abc", state: "ok" });
  });
  it("is running until the result arrives, and names its target from the input", () => {
    const c = toolCard(tool("mcp__hersir__get_task", { id: "t1", input: { task: "KADE-3" } }));
    expect(c).toMatchObject({ verb: "Opened task", label: "KADE-3", state: "running" });
    expect(c.href).toBeUndefined();
  });
  it("shows a failure with its reason", () => {
    // GA-312: a refused call says it couldn't, in the tool's base form
    const c = toolCard(tool("mcp__hersir__move_task", { id: "t1", input: { task: "KADE-3", column: "Nope" }, result: "No column called \"Nope\".", isError: true }));
    expect(c).toMatchObject({ verb: "Couldn't move task", label: "KADE-3", state: "error", detail: "No column called \"Nope\"." });
  });
  it("counts what a read found", () => {
    // HT-13: read_waiting, and read_inbox (its old name, in an older chat), read what waits for you
    expect(toolCard(tool("mcp__hersir__read_waiting", { input: {}, result: JSON.stringify({ count: 3, items: [] }), isError: false })))
      .toMatchObject({ verb: "Read what waits for you", label: "3 items", state: "ok" });
    expect(toolCard(tool("mcp__hersir__read_inbox", { input: {}, result: JSON.stringify({ count: 3, items: [] }), isError: false })))
      .toMatchObject({ verb: "Read what waits for you", label: "3 items", state: "ok" });
    expect(toolCard(tool("mcp__hersir__list_tasks", { input: {}, result: JSON.stringify({ count: 1, tasks: [] }), isError: false })).label).toBe("1 item");
    expect(toolCard(tool("mcp__hersir__get_overview", { input: {}, result: "{}", isError: false })).verb).toBe("Looked at the overview");
  });
  it("words Claude Code's own tools and passes unknown ones through", () => {
    expect(toolCard(tool("Read", { input: { file_path: "/srv/kade/README.md" }, result: "x", isError: false }))).toMatchObject({ verb: "Read a file", label: "README.md" });
    expect(toolCard(tool("mcp__other__thing", { input: {}, result: "x", isError: false })).verb).toBe("mcp__other__thing");
  });
});

describe("toolKind: the icon a tool's row gets (T3 Code's work log)", () => {
  it("reading, searching, writing, agents, asking, the web and git each have theirs; anything else the wrench", () => {
    const kinds = Object.fromEntries([
      "Read", "mcp__hersir__get_task", "mcp__hersir__list_projects", "mcp__hersir__check_board", "mcp__gizai__read_doc", "mcp__hersir__memory_read",
      "Grep", "Glob", "mcp__hersir__memory_search",
      "mcp__hersir__create_task", "mcp__hersir__update_task", "mcp__hersir__move_task", "mcp__hersir__write_doc", "mcp__hersir__memory_append",
      "mcp__hersir__start_agent_run", "mcp__hersir__hand_to_coordinator",
      "mcp__hersir__ask_you", "WebFetch", "WebSearch", "mcp__hersir__merge_pull_request", "mcp__linear__list_issues", "Bash",
    ].map((n) => [n, toolKind(n)]));
    expect(kinds).toEqual({
      Read: "read", mcp__hersir__get_task: "read", mcp__hersir__list_projects: "read", mcp__hersir__check_board: "read", mcp__gizai__read_doc: "read",
      mcp__hersir__memory_read: "read",
      Grep: "search", Glob: "search", mcp__hersir__memory_search: "search",
      mcp__hersir__create_task: "edit", mcp__hersir__update_task: "edit", mcp__hersir__move_task: "edit", mcp__hersir__write_doc: "edit",
      mcp__hersir__memory_append: "edit",
      mcp__hersir__start_agent_run: "agent", mcp__hersir__hand_to_coordinator: "agent",
      mcp__hersir__ask_you: "ask", WebFetch: "web", WebSearch: "web", mcp__hersir__merge_pull_request: "git", mcp__linear__list_issues: "other", Bash: "terminal",
    });
  });
});

describe("groupMessages", () => {
  const m = (id: string, role: string, at: number): ChatMessage => ({ ...base, id, role, createdAt: at, bodyMd: id });
  it("keeps the Team Lead's text and tool calls together and starts a new group per speaker", () => {
    const g = groupMessages([m("u1", "user", 0), m("a1", "agent", 1000), m("t1", "tool", 2000), m("a2", "agent", 3000), m("u2", "user", 4000)]);
    expect(g.map((x) => [x.side, x.items.map((i) => i.id)])).toEqual([["user", ["u1"]], ["agent", ["a1", "t1", "a2"]], ["user", ["u2"]]]);
  });
  it("starts a new group after five quiet minutes", () => {
    const g = groupMessages([m("a1", "agent", 0), m("a2", "agent", 6 * 60_000)]);
    expect(g).toHaveLength(2);
  });
  it("gives system notes their own group", () => {
    const g = groupMessages([m("a1", "agent", 0), m("s1", "system", 10), m("a2", "agent", 20)]);
    expect(g.map((x) => x.side)).toEqual(["agent", "system", "agent"]);
  });
});

// HT-9: a line with the day starts each day in the chat, and each message has its time of day. Times here are this computer's.
describe("the days of a chat", () => {
  const at = (y: number, mo: number, d: number, h = 12, mi = 0, s = 0) => new Date(y, mo - 1, d, h, mi, s).getTime();
  const m = (id: string, role: string, createdAt: number): ChatMessage => ({ ...base, id, role, createdAt, bodyMd: id });

  it("says Today, Yesterday, the day, and the year when it is another", () => {
    const now = at(2026, 12, 11, 9, 41);
    expect(dayLabel(at(2026, 12, 11, 0, 0), now)).toBe("Today");
    expect(dayLabel(at(2026, 12, 11, 23, 59), now)).toBe("Today");
    expect(dayLabel(at(2026, 12, 10, 23, 59), now)).toBe("Yesterday");
    expect(dayLabel(at(2026, 12, 10, 0, 0), now)).toBe("Yesterday");
    expect(dayLabel(at(2026, 12, 9, 23, 59), now)).toBe("9 Dec");
    expect(dayLabel(at(2026, 12, 3), now)).toBe("3 Dec");
    expect(dayLabel(at(2026, 1, 1), now)).toBe("1 Jan");
    expect(dayLabel(at(2025, 12, 3), now)).toBe("3 Dec 2025");
  });

  it("knows yesterday over a month's and a year's end, and over the nights the clock changes", () => {
    expect(dayLabel(at(2026, 11, 30, 18), at(2026, 12, 1, 8))).toBe("Yesterday");
    expect(dayLabel(at(2025, 12, 31, 18), at(2026, 1, 1, 8))).toBe("Yesterday");
    expect(dayLabel(at(2026, 10, 25, 0, 30), at(2026, 10, 26, 0, 10))).toBe("Yesterday");
    expect(dayLabel(at(2026, 3, 28, 23, 30), at(2026, 3, 29, 23, 50))).toBe("Yesterday");
  });

  it("gives a message its time of day, on a 24-hour clock", () => {
    expect(timeOfDay(at(2026, 12, 11, 9, 41))).toBe("09:41");
    expect(timeOfDay(at(2026, 12, 11, 0, 5))).toBe("00:05");
    expect(timeOfDay(at(2026, 12, 11, 23, 59, 59))).toBe("23:59");
  });

  it("starts a day with the first group, and with each group on another day than the one before it", () => {
    const groups = groupMessages([m("u1", "user", at(2026, 12, 9, 22)), m("a1", "agent", at(2026, 12, 9, 22, 1)), m("u2", "user", at(2026, 12, 11, 8)),
      m("s1", "system", at(2026, 12, 11, 8, 1)), m("a2", "agent", at(2026, 12, 12, 0, 0))]);
    expect(groups.map((g, i) => [g.key, startsDay(groups, i)])).toEqual([["u1", true], ["a1", false], ["u2", true], ["s1", false], ["a2", true]]);
  });

  it("splits what one speaker wrote around midnight, so the new day's line stands above what came after", () => {
    const groups = groupMessages([m("a1", "agent", at(2026, 12, 10, 23, 59, 30)), m("a2", "agent", at(2026, 12, 11, 0, 0, 10)), m("a3", "agent", at(2026, 12, 11, 0, 1))]);
    expect(groups.map((g) => g.items.map((x) => x.id))).toEqual([["a1"], ["a2", "a3"]]);
    expect(groups.map((_, i) => startsDay(groups, i))).toEqual([true, true]);
  });
});

// GA-50 (was GA-23): the text being written must not drop words when a snapshot (chat_live) and live changes cross.
describe("the live text", () => {
  const delta = (text: string, seq: number): DraftChange => ({ kind: "delta", text, seq });
  const block = (seq: number): DraftChange => ({ kind: "block", seq });

  it("adds each change once, in order", () => {
    const d = [delta("Hello ", 1), delta("wor", 2), delta("ld", 3)].reduce(applyDraft, { text: "", seq: 0 } as LiveDraft);
    expect(d).toEqual({ text: "Hello world", seq: 3 });
    expect(applyDraft(d, delta("ld", 3))).toBe(d);
    expect(applyDraft(d, block(4))).toEqual({ text: "", seq: 4 });
  });

  it("keeps the words heard while a snapshot was asked for", () => {
    // The snapshot was taken after change 2; changes 3 and 4 arrived before it came back.
    const heard = [block(1), delta("Hello ", 2), delta("wor", 3), delta("ld", 4)];
    expect(withSnapshot({ text: "Hello ", seq: 2 }, heard)).toEqual({ text: "Hello world", seq: 4 });
  });

  it("doesn't add words twice when the snapshot holds them already", () => {
    const heard = [delta("Hello ", 2), delta("wor", 3)];
    expect(withSnapshot({ text: "Hello wor", seq: 3 }, heard)).toEqual({ text: "Hello wor", seq: 3 });
    // out of order events are put in order first
    expect(withSnapshot({ text: "", seq: 0 }, [delta("b", 2), delta("a", 1)]).text).toBe("ab");
  });

  it("starts again at a new block that came after the snapshot", () => {
    expect(withSnapshot({ text: "Old block", seq: 5 }, [block(6), delta("New", 7)])).toEqual({ text: "New", seq: 7 });
  });
});

describe("chatRunsOn", () => {
  const clis = [{ id: "claude_code" }, { id: "cc2" }];
  it("is the chat's own pick while it is still in Settings, else the Team Lead's", () => {
    expect(chatRunsOn("cc2", "claude_code", clis)).toBe("cc2");
    expect(chatRunsOn(null, "cc2", clis)).toBe("cc2");
    expect(chatRunsOn("gone", "claude_code", clis)).toBe("claude_code");
    expect(chatRunsOn(undefined, null, clis)).toBe("claude_code");
    expect(chatRunsOn("cc2", "claude_code", null)).toBe("cc2");
  });
});

// GA-46: Chat → Recent shows 30 chats; the Archive's rows show a piece of the matching message with the match marked.
describe("the phone's list of chats", () => {
  it("shows 30 chats", () => {
    expect(RECENT_MAX).toBe(30);
  });
});

describe("the snippet in Earlier chats", () => {
  // 80 short words, ~520 characters: "w0 w1 w2 …"; `at` puts the match in place of word `at`.
  const words = (at: number, match = "needle") => Array.from({ length: 80 }, (_, i) => (i === at ? match : `word${i}`)).join(" ");
  const isWordAt = (text: string, piece: string) => {
    const i = text.indexOf(piece);
    return i >= 0 && (i === 0 || text[i - 1] === " ") && (i + piece.length === text.length || text[i + piece.length] === " ");
  };

  it("is a short message whole, on one line", () => {
    expect(snippet("Hello\n\n  there ", "there")).toBe("Hello there");
    expect(snippet("Hello there", "")).toBe("Hello there");
  });

  it("drops Markdown's marks: links and images keep their text", () => {
    expect(snippet("**Bold** and `code` and [the docs](https://x.y/z) ![pic](a.png)", "code")).toBe("Bold and code and the docs pic");
    expect(snippet("## Plan\n- one\n* two\n> quoted\n1. first\n2) second", "one")).toBe("Plan one two quoted first second");
  });

  it("keeps the marks when the match is in them, like a link's address", () => {
    expect(snippet("See [the docs](https://example.com/guide)", "EXAMPLE.com")).toBe("See [the docs](https://example.com/guide)");
  });

  it("cuts a long message around the match, on words, with … where text was left out", () => {
    for (const at of [0, 1, 5, 20, 40, 60, 75, 79]) {
      const text = words(at);
      const s = snippet(text, "NEEDLE");
      expect(s, `at ${at}`).toContain("needle");
      expect(s.length, `at ${at}`).toBeLessThanOrEqual(142);
      expect(s.length, `at ${at}`).toBeGreaterThan(100);
      expect(s.startsWith("…"), `at ${at}: ${s}`).toBe(!text.startsWith(s.replace(/…$/, "")));
      expect(s.endsWith("…"), `at ${at}: ${s}`).toBe(!text.endsWith(s.replace(/^…/, "")));
      expect(isWordAt(text, s.replace(/^…|…$/g, "")), `at ${at}: ${s}`).toBe(true);
      expect(highlight(s, "needle").filter((p) => p.hit).map((p) => p.text), `at ${at}`).toEqual(["needle"]);
    }
  });

  it("leaves some text before a match in the middle, to read it in context", () => {
    const s = snippet(words(40), "needle");
    expect(s.indexOf("needle")).toBeGreaterThan(20);
  });

  it("cuts inside a very long word (a link) instead of dropping the text around the match", () => {
    const link = `https://example.com/${"a".repeat(200)}/needle/${"b".repeat(200)}`;
    const s = snippet(`Read ${link} please`, "needle");
    expect(s).toContain("/needle/");
    expect(s.length).toBeLessThanOrEqual(142);
    expect(s.startsWith("…") && s.endsWith("…")).toBe(true);
    expect(s).toContain("aaaa");
    expect(s).toContain("bbbb");
  });

  it("is the message's start when there is nothing to search for", () => {
    const s = snippet(words(-1), "");
    expect(s.startsWith("word0 word1")).toBe(true);
    expect(s.endsWith("…")).toBe(true);
    expect(s.length).toBeLessThanOrEqual(141);
  });

  it("reads the search as typed: spaces as one, regex characters literal", () => {
    expect(snippet(words(70, "a.b*(c)"), "a.b*(c)")).toContain("a.b*(c)");
    expect(snippet(`${words(-1)} the  warehouse`, "the   warehouse")).toContain("the warehouse");
  });
});

describe("the highlight in Earlier chats", () => {
  const marked = (text: string, q: string) => highlight(text, q).filter((p) => p.hit).map((p) => p.text);

  it("marks every match, case ignored, and keeps the text as it was", () => {
    const parts = highlight("Warehouse and the WAREHOUSE.", "warehouse");
    expect(parts).toEqual([
      { text: "Warehouse", hit: true }, { text: " and the ", hit: false }, { text: "WAREHOUSE", hit: true }, { text: ".", hit: false },
    ]);
    expect(parts.map((p) => p.text).join("")).toBe("Warehouse and the WAREHOUSE.");
  });

  it("marks nothing for an empty search or no match", () => {
    expect(highlight("Plain title", "")).toEqual([{ text: "Plain title", hit: false }]);
    expect(highlight("Plain title", "   ")).toEqual([{ text: "Plain title", hit: false }]);
    expect(highlight("Plain title", "zebra")).toEqual([{ text: "Plain title", hit: false }]);
    expect(highlight("", "zebra")).toEqual([{ text: "", hit: false }]);
  });

  it("takes %, _ and regex characters literally", () => {
    expect(marked("50% done, 500 done", "50%")).toEqual(["50%"]);
    expect(marked("user_id and userXid", "user_id")).toEqual(["user_id"]);
    expect(marked("a.b and axb", "a.b")).toEqual(["a.b"]);
    expect(marked("(see) [x] C:\\temp $1 ^a", "C:\\t")).toEqual(["C:\\t"]);
    expect(marked("(see) [x] $1 ^a", "(see) [x] $1 ^a")).toEqual(["(see) [x] $1 ^a"]);
  });

  it("marks a match at the start and at the end", () => {
    expect(highlight("kade portal kade", "KADE")).toEqual([{ text: "kade", hit: true }, { text: " portal ", hit: false }, { text: "kade", hit: true }]);
  });
});

describe("who wrote a message that Earlier chats found", () => {
  it("is You for your message, the Chief by its name otherwise", () => {
    expect(hitAuthor({ role: "user", authorName: "Jeffrey" })).toBe("You");
    expect(hitAuthor({ role: "agent", authorName: "Kees" })).toBe("Kees");
    expect(hitAuthor({ role: "agent", authorName: null })).toBe("Chief");
  });
});

// T3 Code's turn map (TurnMap.tsx): a turn per group of your messages, with your words and the start of the answer after it
describe("the chat's turns", () => {
  let n = 0;
  const m = (role: string, bodyMd: string, more: Partial<ChatMessage> = {}): ChatMessage => ({ id: `t${++n}`, threadId: "c1", role, bodyMd, createdAt: n, ...more });
  const g = (side: Group["side"], ...items: ChatMessage[]): Group => ({ side, key: items[0]!.id, at: items[0]!.createdAt, items });
  const groups: Group[] = [
    g("system", m("system", "Hersir moved this chat.")),
    g("user", m("user", "What's **left** on [Kade](hersir:project/KADE)?"), m("user", "Before Friday.")),
    g("agent", m("agent", "I'll look."), m("tool", "Called list_tasks", { toolName: "mcp__hersir__list_tasks" }), m("agent", "## Four cards\n\n- `KADE-1` export")),
    g("user", m("user", "Split it")),
    g("system", m("system", "Stopped.")),
    g("user", m("user", "Go on")),
    g("agent", m("agent", "Done.")),
  ];

  it("is one per group of yours, with its place, its words and the start of the answer after it, as plain lines", () => {
    expect(turnsOf(groups)).toEqual([
      { at: 1, key: groups[1]!.key, you: "What's left on Kade? Before Friday.", answer: "I'll look. Four cards KADE-1 export" },
      { at: 3, key: groups[3]!.key, you: "Split it", answer: "" },
      { at: 5, key: groups[5]!.key, you: "Go on", answer: "Done." },
    ]);
  });

  it("cuts long words to a line", () => {
    const [t] = turnsOf([g("user", m("user", "word ".repeat(60))), g("agent", m("agent", "answer ".repeat(60)))]);
    expect(t!.you.length).toBeLessThanOrEqual(81);
    expect(t!.you.endsWith("…")).toBe(true);
    expect(t!.answer.length).toBeLessThanOrEqual(161);
  });

  it("the turn in view: the last that starts at or above the group in view, else the first", () => {
    const turns = turnsOf(groups);
    expect([0, 1, 2, 3, 4, 5, 6].map((first) => turnIn(turns, first))).toEqual([0, 0, 0, 1, 1, 2, 2]);
  });
});

// Jeffrey's Reply and Edit (T3 Code's hover buttons): Reply quotes the start of an answer in the box; an edited message goes
// again at the end of the chat, its first line saying what it replaces, for the Chief, and the chat shows that as "Edited"
describe("Reply and Edit", () => {
  it("Reply: the answer's start as a plain one-line quote, then a blank line", () => {
    expect(replyQuote("## Four cards\n\n- **KADE-1** export")).toBe("> Four cards KADE-1 export\n\n");
    expect(replyQuote("word ".repeat(80)).length).toBeLessThanOrEqual(206);
  });

  it("Edit: the new text after a line that names the message it replaces, which reads back as that message and the text", () => {
    const sent = editedText("Split off a smaller first step", "Split off a smaller first step, and move it to next week");
    expect(sent).toBe('[Edited: replaces my earlier message "Split off a smaller first step"]\n\nSplit off a smaller first step, and move it to next week');
    expect(editedOf(sent)).toEqual({ was: "Split off a smaller first step", text: "Split off a smaller first step, and move it to next week" });
  });

  it("Edit of an edited message names its text, not its line; quotes and brackets in it don't break the line", () => {
    const once = editedText("Keep 60", "Keep 90");
    expect(editedOf(editedText(once, "Keep 120"))!.was).toBe("Keep 90");
    expect(editedOf(editedText('Say "hi" [now]', "x"))!.was).toBe("Say 'hi' [now'");
  });

  it("a message that only looks like one isn't edited, and the turn map shows an edited message's own text", () => {
    expect(editedOf("[Edited: replaces my earlier message \"x\"] no blank line")).toBeNull();
    expect(editedOf("Edited: replaces my earlier message")).toBeNull();
    const you: ChatMessage = { id: "e1", threadId: "c1", role: "user", bodyMd: editedText("Keep 60", "Keep 90"), createdAt: 1 };
    expect(turnsOf([{ side: "user", key: "e1", at: 1, items: [you] }])[0]!.you).toBe("Keep 90");
  });
});
