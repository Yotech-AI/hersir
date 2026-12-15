// HT-70 QA: docs/features/chief.md says what the row under each block of What waits for you holds, word for word: the
// cards it is about as chips with their open pull request on the left (a click beside the chat, Ctrl+click or Cmd+click
// the card's page, Pull request #316 on GitHub or Bitbucket), filled in by Hersir; the buttons on the right, the main one
// last; the same links under a question or an approval in the chat. Cards that need you no longer name Open card. The
// window's words are the ones the doc names (src/lib/waiting.ts, src/components/chat/WaitingLinks.tsx).
// HT-93: Cards that need you name no card waiting for your deploy: a card waits only while its pull request is open (or it
// has none), and a card in Deploy doesn't wait.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const waiting = read("src/lib/waiting.ts");
const links = read("src/components/chat/WaitingLinks.tsx");
const message = read("src/components/chat/ChatMessage.tsx");

const ROW = `Under its text each block has one row. On the left are the cards it is about, each as a chip with its open pull request: a click on a chip opens the card beside the chat, Ctrl+click (Cmd+click on macOS) its page, and **Pull request #316** opens it on GitHub or Bitbucket. Hersir fills these in from the cards themselves, whoever asks. On the right are its buttons, the main one last. A question or an approval in the chat has the same links under it.`;
const CARDS = `3. **Cards that need you:** a card on hold, with why and Clear hold; a card waiting for your review, with its pull request, Send back and Merge. A card in Review waits for you unless another person reviews it, so a card the Chief or a Coordinator made waits for you too. It waits while its pull request is open, or when it has none: once Hersir's pull request check sees it merged or closed, the card no longer waits, also while it is still in Review. A card in Deploy doesn't wait here: you deploy from the board.`;

describe("the Chief's doc on the links under each block (HT-70)", () => {
  it("says it word for word, once, under What waits for you, after the list of blocks and before the blocks you dealt with", () => {
    expect(chief.split(ROW)).toHaveLength(2);
    const at = chief.indexOf(ROW);
    expect(chief.lastIndexOf("\n## ", at)).toBe(chief.indexOf("\n## What waits for you"));
    expect(chief.indexOf(CARDS)).toBeGreaterThan(-1);
    expect(chief.indexOf(CARDS)).toBeLessThan(at);
    expect(at).toBeLessThan(chief.indexOf("A block you dealt with leaves;"));
  });

  it("Cards that need you name no Open card any more: the chip opens the card", () => {
    expect(chief.split(CARDS)).toHaveLength(2);
    const section = chief.slice(chief.indexOf("\n## What waits for you"), chief.indexOf("### Why a card is on hold"));
    expect(section).not.toContain("Open card");
  });

  it("names the window's own words: Pull request #316, GitHub or Bitbucket; the same links under a question in the chat", () => {
    expect(waiting).toContain("export const pullLink = (n: number): string => `Pull request #${n}`;");
    expect(waiting).toContain('`Open pull request #${n} on ${provider === "bitbucket" ? "Bitbucket" : "GitHub"}`');
    expect(links).toContain('<ItemChip kind="task" itemKey={l.card.id}>');
    expect(message).toContain("{item && <AskLinks ask={item} />}");
  });
});
