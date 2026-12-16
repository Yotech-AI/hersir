// HT-65 QA: the pill with the Chief's model and effort replaces Runs on under the chat's text box. docs/features/chief.md
// says so word for word under The chat (HT-97: the pill under the text box, on the right, with the @ hint on the left of
// that row; its popover, a pick saves at once as the Chief's line in Settings → Defaults), and docs/features/cli.md under
// The Chief's CLI (HT-102: was The Chief needs Claude Code) points to it. Neither still says the pill is left of Send, nor sends you to Runs on under the
// text box, and each link reaches its section.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const cli = read("docs/features/cli.md");

// HT-106: a CLI that isn't a choice is greyed with its reason; a text box for a CLI that lists no models
const PILL = "- **Model and effort:** the pill under the text box, on the right, shows what the Chief answers on, like **C Opus 5.5 · High**: the CLI's letter, the model and the effort. A click opens it upward over the chat: the coding CLIs on the left (one that isn't a choice is greyed with its reason, like \"not signed in\", \"reads plain text only\" or a Codex too old for the chat: its tooltip says why, and so does the popover when you pick it), the models in the middle with a search and **Show more** (a text box for a CLI that lists none), and **Reasoning** on the right with the efforts that model takes. The current ones are ticked. A pick saves at once, as the Chief's line in Settings → Defaults ([Defaults](cli.md#defaults)), and the next message runs on it; another Claude Code account gets the conversation handed over. ↑ and ↓ move, Enter picks, Esc closes. An answer that hits a usage limit offers Answer on another account, which moves the Chief's line to that account. The hint for @ stays on the left of that row.";
const NEEDS = "The Chief's chat runs on any account that can run the chat: Claude Code, Codex, OpenCode, Grok Build, Muse Code, Antigravity, or another CLI that speaks ACP. The pill under the chat's text box, on the right, picks the Chief's account, model and effort, and saves them as the Chief's line here: see [The chat](chief.md#the-chat). An account that can't is greyed out there with its reason, like \"not signed in\".";

/** The heading ids of a Markdown file, as GitHub makes them. */
const ids = (md) => [...md.matchAll(/^#+ (.+)$/gm)].map((m) => m[1].toLowerCase().replace(/[^\w\s-]/g, "").trim().replace(/\s+/g, "-"));

describe("the docs on the pill (HT-65)", () => {
  it("chief.md says what the pill does, word for word, in The chat", () => {
    const chat = chief.slice(chief.indexOf("## The chat"));
    expect(chat.slice(0, chat.indexOf("\n## ", 5))).toContain(`\n${PILL}\n`);
  });

  it("cli.md's The Chief's CLI points to the pill, word for word (HT-102: was The Chief needs Claude Code)", () => {
    expect(cli).not.toContain("## The Chief needs Claude Code");
    const needs = cli.slice(cli.indexOf("## The Chief's CLI"));
    expect(needs.slice(0, needs.indexOf("\n## ", 5))).toContain(`\n\n${NEEDS}\n`);
  });

  it("no longer sends you to Runs on under the text box, nor says the pill is left of Send (HT-97)", () => {
    for (const md of [chief, cli]) {
      expect(md).not.toMatch(/left of Send/);
      expect(md).not.toMatch(/only the hint for @/);
      expect(md).not.toMatch(/\*\*Runs on\*\*, under the text box/);
      expect(md).not.toMatch(/Runs on, under the chat's text box/);
      // HT-33's lines, merged in after HT-97: no pill in the box's own row any more
      expect(md).not.toMatch(/the pills and Send/);
      expect(md).not.toMatch(/pill in the chat's text box/);
    }
  });

  it("each link reaches its section", () => {
    expect(ids(cli)).toContain("defaults");
    expect(ids(chief)).toContain("the-chat");
  });
});

// HT-106 QA: cli.md says the signed-in dot with Check again, a line per thing a CLI can't do, and Other's two forms, and that
// the Chief and the Coordinators take any account that can run the chat; the words the screens use, word for word.
describe("the docs on every CLI and what it can do (HT-106)", () => {
  const SIGNED = "- **Signed in or not:** an account's row has a dot with its words, signed in or not signed in, when its CLI can tell. Not signed in says what to type in a terminal, and **Check again** asks the CLI again. Hersir never signs you in.";
  const CANT = "- **What a CLI can't do:** its group says so, a line each, like \"Grok Build doesn't report your plan's limits to Hersir.\"";
  const COORDS = "- **Coordinators:** each project's Coordinator, which plans the project's cards and runs its board. On any account that can run the chat too.";
  it("cli.md: the signed-in dot, Check again and the can't lines, word for word", () => {
    expect(cli).toContain(`\n${SIGNED}\n`);
    expect(cli).toContain(`\n${CANT}\n`);
    expect(cli).toContain(`\n${COORDS} `);
  });
  it("names no Gemini and none of the old words in the lines it changed", () => {
    for (const t of [SIGNED, CANT, COORDS]) expect(t).not.toMatch(/Gemini|Inbox|New task|New chat/);
    expect(cli).not.toContain("Hersir can't read their limits yet");
    expect(cli).not.toContain("run with their output read as text");
  });
});
