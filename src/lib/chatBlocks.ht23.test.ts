// HT-23 QA: cards made with a pick (a request on another model) under the answer (lib/chatBlocks.ts). create_task's result
// names the card's own pick (`task.runs_on`, src-tauri/src/tools/write.rs `task_done`; the Rust side,
// src-tauri/tests/it/ht23_picks_flow_test.rs, checks that only the picked project's card has it). A card made with a pick
// is a line of its own even alone, so the line can end with the pick ("SITE-51 made in website · Pricing page with three
// plans · Opus 5.5 · High, this card only"); cards made with different picks, or with and without one, never share a line
// or a block; a single card without a pick stays a tool card, as before.
import { describe, expect, it } from "vitest";
import { foldCardsMade, madeCard, madeOne, madeTitle } from "./chatBlocks";
import type { ChatMessage, RunsOn } from "../types";
import writeRs from "../../src-tauri/src/tools/write.rs?raw";

let n = 0;
const msg = (role: string, more: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id: `m${++n}`, threadId: "main", role, bodyMd: null, createdAt: n, ...more }) as ChatMessage;
const OPUS_HIGH: RunsOn = { cli: "claude_code", model: "opus", effort: "high" };
const SONNET_LOW: RunsOn = { cli: "claude_code", model: "sonnet", effort: "low" };
/** A create_task row as `task_done` answers it, with the card's pick when it has one. */
const made = (identifier: string, title: string, runsOn?: unknown, project = "SITE") => msg("tool", {
  toolName: "mcp__hersir__create_task", authorName: "SITE Coordinator",
  tool: { input: { project, title }, result: JSON.stringify({ ok: true, done: "created",
    task: { id: `id-${identifier}`, identifier, title, column: "Backlog", ...(runsOn === undefined ? {} : { runs_on: runsOn }) } }), isError: false },
});
const said = (md: string) => msg("agent", { bodyMd: md });
const kinds = (items: ChatMessage[]) =>
  foldCardsMade(items).map((p) => (p.kind === "made" ? `made:${p.cards.map((c) => c.identifier).join(",")}` : p.m.role));

describe("a card made with a pick", () => {
  it("carries the pick from create_task's result", () => {
    expect(madeCard(made("SITE-51", "Pricing page with three plans", OPUS_HIGH))).toEqual({
      id: "id-SITE-51", identifier: "SITE-51", title: "Pricing page with three plans", column: "Backlog", buildsOn: [], project: "SITE", runsOn: OPUS_HIGH,
    });
    // a CLI's own default model or effort is null
    expect(madeCard(made("SITE-52", "FAQ", { cli: "codex", model: null }))?.runsOn).toEqual({ cli: "codex", model: null, effort: null });
  });

  it("has none without one, or with one that can't be read", () => {
    expect(madeCard(made("SITE-53", "About"))).not.toHaveProperty("runsOn");
    expect(madeCard(made("SITE-54", "About", null))).not.toHaveProperty("runsOn");
    expect(madeCard(made("SITE-55", "About", { model: "opus" }))).not.toHaveProperty("runsOn");
    expect(madeCard(made("SITE-56", "About", "opus"))).not.toHaveProperty("runsOn");
  });

  it("is a line of its own even alone, which a card without a pick isn't", () => {
    const parts = foldCardsMade([said("Made it."), made("SITE-51", "Pricing page with three plans", OPUS_HIGH)]);
    expect(parts.map((p) => p.kind)).toEqual(["message", "made"]);
    expect(parts[1]!.kind === "made" && parts[1]!.cards[0]!.runsOn).toEqual(OPUS_HIGH);
    expect(kinds([said("Made it."), made("SITE-57", "About")])).toEqual(["agent", "tool"]);
  });

  it("folds with the next cards of its project made with the same pick", () => {
    expect(kinds([made("SITE-1", "A", OPUS_HIGH), made("SITE-2", "B", { ...OPUS_HIGH }), made("SITE-3", "C", OPUS_HIGH)])).toEqual(["made:SITE-1,SITE-2,SITE-3"]);
  });

  it("never shares a line with a card made without a pick or with another one", () => {
    expect(kinds([made("SITE-1", "A", OPUS_HIGH), made("SITE-2", "B")])).toEqual(["made:SITE-1", "tool"]);
    expect(kinds([made("SITE-1", "A"), made("SITE-2", "B", OPUS_HIGH)])).toEqual(["tool", "made:SITE-2"]);
    expect(kinds([made("SITE-1", "A", OPUS_HIGH), made("SITE-2", "B", SONNET_LOW)])).toEqual(["made:SITE-1", "made:SITE-2"]);
    // two without a pick still fold, as before
    expect(kinds([made("SITE-1", "A"), made("SITE-2", "B")])).toEqual(["made:SITE-1,SITE-2"]);
  });

  it("is not folded with another project's card in the same answer, which has none", () => {
    const answer = [made("SITE-51", "Pricing page", OPUS_HIGH), made("WEB-7", "Checkout", undefined, "WEB")];
    expect(kinds(answer)).toEqual(["made:SITE-51", "tool"]);
  });
});

describe("its words", () => {
  it("start the line with the card's id and its project: 'SITE-51 made in website'", () => {
    expect(madeOne("SITE-51", "website")).toBe("SITE-51 made in website");
    expect(madeTitle(2, "website")).toBe("2 cards made in website");
  });
});

describe("create_task's result (tools/write.rs)", () => {
  it("names the card's own pick as runs_on", () => {
    expect(writeRs).toMatch(/runs_on::card\(cx\.db\(\), &t\.id\)/);
    expect(writeRs).toContain('task["runs_on"] = json!(line);');
  });
});
