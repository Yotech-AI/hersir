// HT-45 QA: a Coordinator's answer in the main chat, as `hand_back` in src-tauri/src/chat.rs saves it (one agent message by
// the Coordinator with meta {kind: "coordinator", project, thread}, then copies of its create_task rows), gets the same
// "cards made" block a Chief's answer gets: three cards made in HT fold into one block, also right after the Chief's own
// answer (its hand_to_coordinator row and its sentence). HT-48 changed that on purpose: there the Coordinator's answer is a
// group of its own, under its head, never part of the Chief's answer before it. The Rust side (src-tauri/tests/it/ht45_hand_to_coordinator_test.rs) checks that the copies are the
// Coordinator's rows word for word and that nothing comes between them.
import { describe, expect, it } from "vitest";
import { foldCardsMade } from "./chatBlocks";
import { groupMessages } from "./chat";
import type { ChatMessage } from "../types";
import chatRs from "../../src-tauri/src/chat.rs?raw";

const MIN = 60_000;
const T0 = new Date(2026, 11, 14, 10, 0).getTime();
const META = { kind: "coordinator", project: "HT", thread: "ht-thread" };
let n = 0;
const msg = (role: string, at: number, more: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id: `m${++n}`, threadId: "main", role, bodyMd: null, createdAt: at, ...more }) as ChatMessage;
/** A create_task row as the Coordinator's turn wrote it, copied into the main chat. */
const made = (identifier: string, title: string, at: number) => msg("tool", at, {
  toolName: "mcp__hersir__create_task", authorName: "HT Coordinator", meta: META,
  tool: { input: { project: "HT", title }, result: JSON.stringify({ ok: true, done: "made",
    task: { id: `id-${identifier}`, identifier, title, column: "Backlog", assignee: null, labels: [], hold: null, testing: false },
    link: { page: "task", id: `id-${identifier}`, label: `${identifier} ${title}` } }), isError: false },
});
const kinds = (items: ChatMessage[]) =>
  foldCardsMade(items).map((p) => (p.kind === "made" ? `made:${p.cards.map((c) => c.identifier).join(",")}` : p.m.role));

describe("a Coordinator's answer in the main chat (HT-45)", () => {
  const answer = (at: number) => [
    msg("agent", at, { bodyMd: "Made HT-1 to HT-3 for the CSV export.", authorName: "HT Coordinator", meta: META }),
    made("HT-1", "Export: the button", at),
    made("HT-2", "Export: the CSV writer", at),
    made("HT-3", "Export: the docs", at),
  ];

  it("folds its three create_task rows into one cards made block under its text", () => {
    const parts = foldCardsMade(answer(T0));
    expect(kinds(answer(T0))).toEqual(["agent", "made:HT-1,HT-2,HT-3"]);
    const block = parts[1];
    expect(block.kind === "made" && block.cards.map((c) => [c.title, c.project])).toEqual([
      ["Export: the button", "HT"], ["Export: the CSV writer", "HT"], ["Export: the docs", "HT"]]);
  });

  it("still makes one block when it comes in right after the Chief's hand-over, in a group of its own (HT-48)", () => {
    const chief = [
      msg("user", T0, { bodyMd: "Make cards in HT for the CSV export" }),
      msg("agent", T0 + 1, { bodyMd: "Sure, on it.", authorName: "Chief" }),
      msg("tool", T0 + 2, { toolName: "mcp__hersir__hand_to_coordinator", authorName: "Chief", tool: { input: { project: "HT", request_md: "…" },
        result: JSON.stringify({ handed: "HT", thread: "ht-thread", queued: false }), isError: false } }),
      msg("agent", T0 + 3, { bodyMd: "I handed the CSV export to HT's Coordinator.", authorName: "Chief" }),
    ];
    const groups = groupMessages([...chief, ...answer(T0 + 2 * MIN)]);
    expect(groups.map((g) => [g.side, g.coordinator ?? null])).toEqual([["user", null], ["agent", null], ["agent", "HT"]]);
    expect(kinds(groups[1]!.items)).toEqual(["agent", "tool", "agent"]);
    expect(kinds(groups[2]!.items)).toEqual(["agent", "made:HT-1,HT-2,HT-3"]);
  });

  it("comes in its own group when it comes later, after a quiet while", () => {
    const groups = groupMessages([msg("agent", T0, { bodyMd: "Handed on.", authorName: "Chief" }), ...answer(T0 + 30 * MIN)]);
    expect(groups.map((g) => [g.side, g.author])).toEqual([["agent", "Chief"], ["agent", "HT Coordinator"]]);
    expect(kinds(groups[1]!.items)).toEqual(["agent", "made:HT-1,HT-2,HT-3"]);
  });

  it("copies only the rows that make a block: create_task, show_progress and (HT-81) ask_you by either name (src-tauri/src/chat.rs, makes_block)", () => {
    const body = chatRs.slice(chatRs.indexOf("fn makes_block"), chatRs.indexOf("fn hand_back"));
    expect(body).toContain('matches!(tool, Some("create_task") | Some(crate::tools::SHOW_PROGRESS) | Some(crate::tools::ASK_YOU) | Some(crate::tools::START_CHAT))');
    expect(body).toContain('!t["isError"].as_bool().unwrap_or(false)');
  });
});
