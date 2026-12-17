// GA-433 QA: the Chief's MCP server is called hersir, so its tools are mcp__hersir__<tool>. What the app shows takes that
// name, and a chat from before (its messages kept mcp__gizai__<tool>) shows as it did: the tool lines, the cards its answers
// made or moved and the cards they put on hold. A server of another name stays another server's. hersir and gizai are both
// Hersir's own server names, and no prompt or doc calls Hersir's tools "the gizai tools" or mcp__gizai__ any more.
// Files are read from disk; node:fs comes in through a computed specifier, as in rebrand.test.ts.
import { describe, expect, it } from "vitest";
import { isHersirTool, toolCard, toolName } from "./chat";
import { madeOrMoved } from "./chatOpen";
import { heldCards } from "./pending";
import type { ChatMessage } from "../types";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const filesIn = (dir: string): string[] =>
  (fs.readdirSync(new URL(`../../${dir}/`, import.meta.url), { recursive: true }) as string[])
    .map((f) => `${dir}/${f.replace(/\\/g, "/")}`).filter((f) => /\.(md|mdx|txt|html|ya?ml|json)$/.test(f));

const base: ChatMessage = { id: "m", threadId: "t", role: "tool", authorId: "a", authorName: "Chief", bodyMd: null, runId: "r", toolName: null, tool: null, createdAt: 1 };
const tool = (id: string, name: string, tool: Record<string, unknown>): ChatMessage => ({ ...base, id, toolName: name, tool });
const held = (id: string, identifier: string) => JSON.stringify({ on_hold: "approval", task: { id, identifier, hold_at: 5 } });

describe("Hersir's tools by their new name, mcp__hersir__, and by the old one in chats from before", () => {
  it("both prefixes name Hersir's own tools; another server's, or one that only starts the same, doesn't", () => {
    for (const own of ["mcp__hersir__create_task", "mcp__gizai__create_task", "mcp__hersir__get_overview", "mcp__gizai__memory_append"])
      expect(isHersirTool(own), own).toBe(true);
    for (const other of ["create_task", "Read", "mcp__otus__create_task", "mcp__hersirx__create_task", "mcp__gizaix__create_task", "mcp__Hersir__create_task",
      "mcp__hersir_create_task", "mcp_hersir__create_task"])
      expect(isHersirTool(other), other).toBe(false);
    expect([toolName("mcp__hersir__move_task"), toolName("mcp__gizai__move_task"), toolName("mcp__otus__move_task")])
      .toEqual(["move_task", "move_task", "mcp__otus__move_task"]);
  });

  it("an old chat's tool line reads as the new one does: the same verb, label, link and state", () => {
    const calls: [string, Record<string, unknown>][] = [
      ["create_task", { id: "t1", input: { title: "Export" }, result: JSON.stringify({ ok: true, link: { page: "task", id: "abc", label: "KADE-14 Export" } }), isError: false }],
      ["move_task", { id: "t2", input: { task: "KADE-3", column: "Nope" }, result: "No column called \"Nope\".", isError: true }],
      ["get_task", { id: "t3", input: { task: "KADE-3" } }],
      ["read_inbox", { input: {}, result: JSON.stringify({ count: 3, items: [] }), isError: false }],
      ["memory_append", { input: {}, result: "{}", isError: false }],
    ];
    for (const [name, t] of calls) {
      const now = toolCard(tool("n", `mcp__hersir__${name}`, t));
      const before = toolCard(tool("o", `mcp__gizai__${name}`, t));
      expect(before, name).toEqual(now);
      expect(now.verb, name).not.toMatch(/mcp__|gizai|hersir/i);
    }
    expect(toolCard(tool("n", "mcp__hersir__create_task", calls[0][1]))).toMatchObject({ verb: "Created task", label: "KADE-14 Export", href: "#/task/abc", state: "ok" });
    // another server's tool keeps its raw name
    expect(toolCard(tool("x", "mcp__hersirx__create_task", calls[0][1])).verb).toBe("mcp__hersirx__create_task");
  });

  it("Open board: an answer that made or moved cards, by either name", () => {
    expect(madeOrMoved([{ toolName: "mcp__hersir__create_task", tool: { result: "{}", isError: false } }])).toBe(true);
    expect(madeOrMoved([{ toolName: "mcp__gizai__move_task", tool: { result: "{}" } }])).toBe(true);
    expect(madeOrMoved([{ toolName: "mcp__gizai__create_task", tool: { result: "no", isError: true } }])).toBe(false);
    expect(madeOrMoved([{ toolName: "mcp__hersirx__create_task", tool: { result: "{}" } }, { toolName: "mcp__otus__move_task", tool: { result: "{}" } }])).toBe(false);
  });

  it("held cards: an old chat's holds and the new ones, in order, one per card", () => {
    const messages = [
      tool("t1", "mcp__gizai__create_task", { id: "c-1", input: {}, result: held("c1", "GA-1"), isError: false }),
      tool("t2", "mcp__hersir__move_task", { id: "c-2", input: {}, result: held("c2", "GA-2"), isError: false }),
      tool("t3", "mcp__gizai__update_task", { id: "c-3", input: {}, result: held("c3", "GA-3"), isError: false }),
      // not a hold: another server's tool of that name, a tool that doesn't hold, a failed call
      tool("t4", "mcp__otus__create_task", { id: "c-4", input: {}, result: held("c4", "GA-4"), isError: false }),
      tool("t5", "mcp__hersir__comment_on_task", { id: "c-5", input: {}, result: held("c5", "GA-5"), isError: false }),
      tool("t6", "mcp__gizai__create_task", { id: "c-6", input: {}, result: held("c6", "GA-6"), isError: true }),
      // the same card again, by the new name: it moves to the end
      tool("t7", "mcp__hersir__update_task", { id: "c-7", input: {}, result: held("c1", "GA-1"), isError: false }),
    ];
    expect(heldCards(messages).map((c) => [c.identifier, c.messageId])).toEqual([["GA-2", "t2"], ["GA-3", "t3"], ["GA-1", "t7"]]);
  });
});

// HT-20: Hersir keeps no list of MCP servers, so no server is added in Hersir and no name is refused there any more. hersir,
// and gizai from before, stay the names Hersir reads its own server by in a CLI's init line.
describe("hersir and gizai are Hersir's own server names", () => {
  it("the agents crate reads its own server by both names, and the Settings list that refused them is gone", () => {
    const run = read("crates/gizai-agents/src/mcp_run.rs");
    expect(run).toContain('pub const HERSIR: &str = "hersir";');
    expect(run).toContain('pub const HERSIR_BEFORE: &str = "gizai";');
    expect(run).toContain("name == HERSIR || name == HERSIR_BEFORE");
    expect(fs.existsSync(new URL("../../crates/gizai-core/src/mcp_servers.rs", import.meta.url))).toBe(false);
    expect(fs.existsSync(new URL("./mcp.ts", import.meta.url))).toBe(false);
  });
});

describe("the docs in docs/ and design/ say mcp__hersir__ and Hersir's tools", () => {
  const docs = [...filesIn("docs"), ...filesIn("design")];

  it("no doc says mcp__gizai or the gizai tools", () => {
    expect(docs.length).toBeGreaterThan(50);
    const left: string[] = [];
    for (const doc of docs) {
      read(doc).split("\n").forEach((line, i) => {
        if (/mcp__gizai|\bgizai`? tools\b/i.test(line)) left.push(`${doc}:${i + 1}: ${line.trim().slice(0, 120)}`);
      });
    }
    expect(left).toEqual([]);
  });

  it("the docs the card changed name Hersir's tools mcp__hersir__", () => {
    for (const doc of ["docs/superpowers/specs/2026-10-06-gizai-chat-design.md", "docs/superpowers/plans/2026-10-06-gizai-chat.md"])
      expect(read(doc), doc).toContain("mcp__hersir__");
    // HT-20: agent-tools.md names Hersir's own server and its tools
    expect(read("docs/agent-tools.md")).toContain("the `hersir` server, Hersir's MCP shim with that answer's socket and key, and nothing else. Its tools are called `mcp__hersir__<tool>`");
  });
});

describe("no prompt Hersir writes for the Chief calls its tools the gizai tools or mcp__gizai__", () => {
  // The Chief's prompts: a chat turn's, a board check's and a question's (src-tauri/src/chat.rs), the shim's instructions
  // (crates/gizai-mcp) and what names Hersir's tools (crates/gizai-agents/src/mcp_run.rs). gizai: links stay (GA-434). HT-4:
  // the terminal's prompt went with the Chief in a terminal.
  const PROMPTS = ["src-tauri/src/chat.rs", "crates/gizai-mcp/src/lib.rs", "crates/gizai-agents/src/mcp_run.rs"];

  it("their texts say Hersir's tools (mcp__hersir__…)", () => {
    const chat = read("src-tauri/src/chat.rs");
    expect(chat).toContain("Act for them through Hersir's tools (mcp__hersir__…):");
    expect(chat).toContain("Act through Hersir's tools (mcp__hersir__…): look a card up (get_task) before you change it");
    expect(read("crates/gizai-agents/src/mcp_run.rs")).toContain('pub const HERSIR_TOOL: &str = "mcp__hersir__";');
  });

  it("outside comments, none of them says the gizai tools or mcp__gizai__", () => {
    const left: string[] = [];
    for (const file of PROMPTS) {
      read(file).split("\n").forEach((line, i) => {
        const code = line.replace(/^\s*\/\/.*$/, "");
        if (/mcp__gizai__|\bgizai`? tools\b/i.test(code)) left.push(`${file}:${i + 1}: ${line.trim().slice(0, 120)}`);
      });
    }
    expect(left).toEqual([]);
  });
});
