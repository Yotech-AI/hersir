// HT-34 QA: the design notes of the plan "Hersir, trimmed" are in design/chief-cockpit/README.md. The cards of the plan
// find their frame in its table, so each of the 27 frames and the three sheets is here with its node in Figma (read from
// the file's page "chat" on 11 Dec 2026), "The screens in words" has a part per screen that names only frames and cards of
// the table, and design/README.md leads to the file.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const NOTES = "design/chief-cockpit/README.md";
const FIGMA = "https://www.figma.com/design/uStrIKa2bSfsop3c9hX3dG/hersir-slim?node-id=";

// The frames by number, then the sheets by name: [number or name, node, the cards that build it].
const FRAMES = [
  ["01", "15:162", ["HT-24", "HT-25", "HT-29"]], ["02", "15:411", ["HT-26"]], ["03", "15:688", ["HT-26"]],
  ["04", "17:183", []], ["05", "17:478", ["HT-15", "HT-32"]], ["06", "17:745", ["HT-15"]],
  ["07", "17:1059", []], ["08", "17:1324", []], ["09", "18:2", ["HT-23"]],
  ["10", "18:182", ["HT-23"]], ["11", "18:416", []], ["12", "18:605", ["HT-12", "HT-17"]],
  ["13", "18:815", []], ["14", "20:163", ["HT-25"]], ["15", "25:113", ["HT-22"]],
  ["16", "26:6", ["HT-23"]], ["17", "26:390", ["HT-23"]], ["18", "26:202", ["HT-23"]],
  ["19", "26:654", ["HT-23"]], ["20", "41:2", ["HT-24"]], ["21", "42:12", ["HT-26"]],
  ["22", "42:448", ["HT-26"]], ["23", "41:348", ["HT-31"]], ["24", "43:2", ["HT-29"]],
  ["25", "43:296", ["HT-12"]], ["26", "43:847", ["HT-28"]], ["27", "43:572", ["HT-30"]],
];
const SHEETS = [
  ["Status bar · states (sheet)", "18:1122", ["HT-25"]],
  ["Pull request card · states (sheet)", "20:157", ["HT-29"]],
  ["Notes", "18:1135", []],
];
const cardsIn = (text) => text.match(/HT-\d+/g) ?? [];

describe("the Chief cockpit's design notes (HT-34)", () => {
  const md = read(NOTES);
  const [head, words] = md.split("\n## The screens in words\n");
  const rows = head.split("\n").filter((l) => /^\|/.test(l)).slice(2)
    .map((l) => l.split("|").slice(1, -1).map((cell) => cell.trim()));

  it("say where the design is: the Figma file, its page, and how a frame opens", () => {
    expect(head).toContain(`${FIGMA}0-1`);
    expect(head).toContain(`${FIGMA}<node with - for :>`);
    expect(head).toContain('page "chat"');
  });

  it("name all 27 frames and the three sheets, each with its node and its cards", () => {
    expect(rows.map(([number, name, node, cards]) => [number || name, node, cardsIn(cards)])).toEqual(
      [...FRAMES, ...SHEETS].map(([key, node, cards]) => [key, `\`${node}\``, cards]),
    );
    // every row has a name, and no node stands there twice
    expect(rows.filter(([, name]) => !name)).toEqual([]);
    expect(new Set(rows.map(([, , node]) => node)).size).toBe(30);
  });

  it("describe the screens in words, and each part names frames of the table that its cards build", () => {
    const parts = [...words.matchAll(/^### (.+?)(?: \((.+)\))?$/gm)].map(([, title, where]) => ({ title, where }));
    expect(parts.map((p) => p.title)).toEqual([
      "The frame of every chat screen", "Status bar", "Sidebar", "Side panel", "Waiting for you", "Another model for one request",
      "Cards made", "Pull request rows", "Search", "Progress", "Board", "Settings",
    ]);
    const wrong = [];
    for (const { title, where } of parts.slice(1)) {
      const cards = cardsIn(where);
      const [, list] = where.split(/; frames? /);
      // "16 to 19" is each frame from 16 to 19
      const numbers = [...list.matchAll(/(\d\d)(?: to (\d\d))?/g)].flatMap(([, from, to = from]) =>
        Array.from({ length: Number(to) - Number(from) + 1 }, (_, i) => String(Number(from) + i).padStart(2, "0")));
      expect(numbers.length, title).toBeGreaterThan(0);
      for (const number of numbers) {
        const frame = FRAMES.find(([key]) => key === number);
        if (!frame?.[2].some((card) => cards.includes(card))) wrong.push(`${title}: frame ${number}`);
      }
    }
    expect(wrong).toEqual([]);
  });

  it("are named in design/README.md, with the path they're at", () => {
    const named = read("design/README.md").match(/`(design\/chief-cockpit\/[^`]+)`/)?.[1];
    expect(named).toBe(NOTES);
    expect(existsSync(join(ROOT, named))).toBe(true);
  });
});
