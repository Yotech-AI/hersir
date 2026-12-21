// T3 Code's turn map, QA: left of the chat, a dash per turn (a message of yours), the turn in view marked; none for a chat
// with fewer than two turns. Each dash is a button named by its turn and your words. Rendered to HTML on the server.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { TurnMap } from "./TurnMap";
import type { Turn } from "../../lib/chat";

const turns: Turn[] = [
  { at: 1, key: "a", you: "What's left on Kade?", answer: "Four cards" },
  { at: 3, key: "b", you: "Split it", answer: "" },
  { at: 5, key: "c", you: "Go on", answer: "Done." },
];
const render = (list: Turn[], current = 0) => renderToStaticMarkup(<TurnMap turns={list} current={current} onGo={() => {}} />);

describe("the turn map", () => {
  it("is a dash per turn, named by its number and your words, the one in view marked", () => {
    const html = render(turns, 1);
    expect(html.startsWith('<nav class="turn-map" aria-label="Turns">')).toBe(true);
    expect(html.match(/<button type="button" class="turn-dash[^"]*"/g)).toEqual([
      '<button type="button" class="turn-dash"', '<button type="button" class="turn-dash on"', '<button type="button" class="turn-dash"']);
    expect(html).toContain('aria-label="Turn 1: What&#x27;s left on Kade?"');
    expect(html).toContain('class="turn-dash on" aria-label="Turn 2: Split it" aria-current="location"');
  });

  it("isn't there with fewer than two turns", () => {
    expect(render(turns.slice(0, 1))).toBe("");
    expect(render([])).toBe("");
  });
});
