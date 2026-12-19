// HT-62 QA: docs/features/chief.md says what Hide for later does, word for word, under What waits for you: the block leaves
// the end of the chat and still counts, Show 2 hidden brings them back, up and down go through the blocks that show, hidden
// stays hidden after a restart, a card to review until it leaves Review or its pull request is merged or closed (HT-93:
// no card waits in Deploy), something new always shows,
// and which notifications show a hidden item again. The window's words are the ones the doc names
// (src/components/chat/WaitingForYou.tsx, src/lib/waiting.ts), and the notifications open what the doc says
// (src-tauri/src/notifications.rs).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const blocks = read("src/components/chat/WaitingForYou.tsx");
const waiting = read("src/lib/waiting.ts");
const notifications = read("src-tauri/src/notifications.rs");

const HIDE = `**Hide for later** in a block's head takes it away from the end of the chat. It still waits, and the pill still counts it. While one or more are hidden, the pill has **Show 2 hidden**, which shows them again in their place and goes to the first of them; up and down go through the blocks that show. A hidden block stays hidden after a restart, until you show it again or it no longer waits; a card to review stays hidden until it leaves Review or its pull request is merged or closed. Something new that waits always shows, also about the same card. The notification of a question from the Chief, or from an agent before a tool runs, opens the chat at it and shows it again; a card's notification opens the card.`;

describe("the Chief's doc on Hide for later (HT-62)", () => {
  it("says it word for word, once, under What waits for you, after the blocks you dealt with and before Why a card is on hold", () => {
    expect(chief.split(HIDE)).toHaveLength(2);
    const at = chief.indexOf(HIDE);
    expect(chief.lastIndexOf("\n## ", at)).toBe(chief.indexOf("\n## What waits for you"));
    expect(chief.indexOf("A block you dealt with leaves;")).toBeLessThan(at);
    expect(at).toBeLessThan(chief.indexOf("### Why a card is on hold"));
  });

  it("names the window's own words: Hide for later in a block's head, Show N hidden in the pill", () => {
    expect(blocks).toContain('title="Hide for later" aria-label="Hide for later"');
    expect(waiting).toContain("export const showHidden = (n: number): string => `Show ${n} hidden`;");
  });

  it("matches what the notifications open: the Chief's questions and an agent run's question the chat at the item, a card its page", () => {
    expect(notifications).toContain('title: format!("The Chief asks: {}", i.ask.title), body, route: format!("#/chat?item={}", i.id)');
    // HT-154: the key's start is a constant, which the phone's agentAsks push opens under Waiting for you
    expect(notifications).toContain('const RUN_ASKS: &str = "permission:";');
    expect(notifications).toContain('let key = format!("{RUN_ASKS}{}:{}", a.run_id, a.ask.request_id);');
    expect(notifications).toContain('route: format!("#/chat?item={key}"),');
    expect(notifications).toContain('let route = format!("#/task/{}", t.id);');
  });
});
