// GA-256 QA: Chief, not Team Lead, in the docs. Hersir's lead agent is the Chief wherever people read the docs (the
// README, the docs hersir.dev shows, the other docs the card lists, SECURITY.md and the feature form), with a capital C;
// the headline's common noun stays. The README opens with the Chief, the feature doc is docs/features/chief.md, titled
// "The Chief", and no link points to team-lead.md any more. The code's names stay, and the historical notes keep the name
// they had. GA-258: the Memory folder is `Chief/`; only docs/memory.md still says `Team Lead/`, where it tells how that
// folder became `Chief/`.
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const git = (...args) => spawnSync("git", args, { cwd: ROOT, encoding: "utf8" });

const HEADLINE = "**Your coding agents need a chief, not a babysitter.**";
const OPENING = "Talk to one Chief instead of juggling a dozen agent chats. Tell it what you need, for any client or codebase: it " +
  "turns that into cards on your board, starts the agents, answers their questions and puts only tested work in your review. " +
  "Free and open source, on Claude Code, Codex CLI or Gemini CLI. Made for freelancers and software companies with several " +
  "clients and projects.";
// The card's list: the README, the docs hersir.dev shows, the other docs, SECURITY.md and the feature form.
const FEATURES = readdirSync(join(ROOT, "docs/features")).filter((f) => f.endsWith(".md")).map((f) => `docs/features/${f}`);
const DOCS = ["README.md", "SECURITY.md", ".github/ISSUE_TEMPLATE/feature.yml", "docs/install.md", "docs/settings.md", "docs/memory.md",
  "docs/agent-tools.md", "docs/PLATFORMS.md", "docs/RELEASING.md", "docs/PAID-FEATURES.md", "docs/team-template-format.md",
  "docs/backup-format.md", ...FEATURES];
// The historical notes, left as written (with design/, docs/research/ and docs/superpowers/).
const HISTORICAL = ["docs/HANDOFF-2026-10-07.md", "docs/MORNING-2026-10-07.md", "docs/OPEN-ITEMS.md", "docs/v0.3-notes.md"];
// The one "Team Lead" the docs keep (GA-258): in docs/memory.md, the Memory folder's old path (`Team Lead/`,
// `[[Team Lead/Notes]]`) and the name a moved note gets when its path was taken (`Chief/Notes (Team Lead)`).
const OLD_FOLDER = /Team Lead\/|\(Team Lead( \d+)?\)/g;
// GA-258's own code names, which say chief: the backup made before the move (hersir-… since GA-434, gizai-… before) and
// the setting that marks it done.
const GA258_NAMES = /(hersir|gizai)-before-chief-folder|lead_folder_chief/;
// GA-341: Claude Desktop's tool get_chief_brief is a code name that says chief, by the card's own choice.
const GA341_NAMES = /^`get_chief_brief`$/;
// GA-342: so are Claude Desktop's ask_chief and chief_reply, by that card's own choice.
const GA342_NAMES = /^`(ask_chief|chief_reply)`$/;
// GA-407: the terminal app's command `hersir chief` is a code name that says chief, by Jefsev's own choice, and contract
// C2's sentence names it word for word: "This chat is the Chief in the terminal: answer there (hersir chief)."
const GA407_NAMES = /^`hersir chief`$/;
const GA407_SENTENCE = "answer there (hersir chief).";
// GA-408: the code of the Chief in the terminal (crates/hersir-engine/src/chief_terminal.rs, since GA-407) as docs/agent-tools.md names
// it: its hook's answer, its rule for a call, and the setting that keeps the marked sessions.
const GA408_NAMES = /^`(chief_terminal::(hook|each)|chief_terminal_marks)`$/;
// GA-417: docs/features/terminal-app.md names Windows' command for the Chief's session, `hersir-tui chief`, and the
// settings file's key `[chief] runs_on` (GA-416), as you type them.
const GA417_NAMES = /^`(hersir-tui chief|\[chief\] runs_on)`$/;
// GA-431: a named session of the Chief in the terminal, `hersir chief <name>` and its example `hersir chief DSO`, as the
// card's bullets in docs/features/chief.md have them word for word.
const GA431_NAMES = /^`hersir chief (<name>|DSO)`$/;
// GA-432: hersir-tui's commands for the Chief's sessions as docs/features/terminal-app.md names them, as you type them
// (`>chief`, `>chief new`, `>chief DSO`, `>chief start`, `>chief stop`), the default session's tab `Chief`, and the
// sample of the pane's top line with its tabs (`1 Chief  2 DSO ◆3  3 YO  +`), as the card has them.
const GA432_NAMES = /^`(>chief( new| DSO| start| stop)?|Chief)`$|^ ◆ \d+ need you .* 1 Chief {2}2 DSO/;

// The code in a Markdown file: each line of its code blocks, and its `code` spans. A ```markdown block is a sample
// for people (RELEASING.md's release notes), so it is prose, not code.
function codeParts(md) {
  const parts = [];
  let block = null;
  for (const text of md.split("\n")) {
    const fence = text.match(/^ *```(\w*)/);
    if (fence) block = block === null ? fence[1] : null;
    else if (block !== null) { if (block !== "markdown") parts.push(text); }
    else for (const [span] of text.matchAll(/`[^`]*`/g)) parts.push(span);
  }
  return parts;
}
const lines = (doc, test) => read(doc).split("\n").flatMap((line, i) => (test(line) ? [`${doc}:${i + 1}: ${line.trim().slice(0, 140)}`] : []));

describe("the README leads with the Chief", () => {
  const readme = read("README.md");
  const section = (title) => readme.split(`\n## ${title}\n`)[1].split("\n## ")[0];

  it("under the headline, the card's paragraph word for word, as one paragraph", () => {
    const after = readme.split(`\n${HEADLINE}\n\n`);
    expect(after).toHaveLength(2);
    const paragraph = after[1].split("\n\n")[0];
    expect(paragraph.split("\n").join(" ")).toBe(OPENING);
    // and the links come right after it
    expect(after[1].split("\n\n")[1]).toMatch(/^\[Website\]\(https:\/\/hersir\.dev\) · /);
  });

  it("the headline keeps its common noun, a chief", () => {
    expect(readme.split("\n").filter((l) => l.includes("babysitter"))).toEqual([HEADLINE]);
  });

  it("The team starts with the Chief", () => {
    const bullets = section("The team").split("\n").filter((l) => l.startsWith("- "));
    expect(bullets[0]).toMatch(/^- \*\*Chief:\*\* you chat with it \(its chat runs on Claude Code\)\./);
  });

  it("Features' second line is A Chief you talk to, with its Read more to docs/features/chief.md", () => {
    const features = section("Features").split("\n").filter((l) => l.startsWith("- **"));
    expect(features[1]).toMatch(/^- \*\*A Chief you talk to\.\*\* Ask the Chief in chat to plan work, .*\[Read more\]\(docs\/features\/chief\.md\)$/);
  });

  it("Documentation lists the Chief's doc second among the features", () => {
    const features = section("Documentation").split("\n").find((l) => l.startsWith("- Features: "));
    expect(features.match(/\[[^\]]+\]\([^)]+\)/g).slice(0, 2)).toEqual(["[Board](docs/features/board.md)", "[Chief](docs/features/chief.md)"]);
  });
});

describe("the docs say Chief", () => {
  it("the card's list is all there", () => {
    for (const doc of DOCS) expect(existsSync(join(ROOT, doc)), doc).toBe(true);
    expect(FEATURES).toEqual(expect.arrayContaining(["docs/features/board.md", "docs/features/chief.md", "docs/features/inbox.md", "docs/features/testing.md"]));
  });

  it("no doc in the list says Team Lead, but for docs/memory.md on the Memory folder's old path", () => {
    const left = DOCS.flatMap((doc) => lines(doc, (l) => /team.?lead/i.test(doc === "docs/memory.md" ? l.replace(OLD_FOLDER, "") : l)));
    expect(left).toEqual([]);
  });

  it("Chief has a capital C wherever it names the agent: only the headline and link targets have chief in lower case", () => {
    const left = DOCS.flatMap((doc) => lines(doc, (l) => l !== HEADLINE && /\bchief\b/.test(l.replace(/\]\([^)]*\)/g, "](link)")
      .replaceAll(GA407_SENTENCE, "").replace(/`[^`]*`/g, (c) => (GA258_NAMES.test(c) || GA407_NAMES.test(c) || GA417_NAMES.test(c) || GA431_NAMES.test(c) || GA432_NAMES.test(c) ? "`code`" : c)))));
    expect(left).toEqual([]);
  });

  it("the card's phrases are there: the Chief's chat, Chief may merge, Ask the Chief first, and the renamed headings", () => {
    const has = (doc, text) => expect(read(doc), `${text} in ${doc}`).toContain(text);
    has("README.md", "The Chief's chat needs Claude Code.");
    has("docs/install.md", "The Chief's chat needs Claude Code.");
    has("docs/settings.md", "Ask the Chief first");
    has("docs/agent-tools.md", "**Chief may merge**");
    has("docs/features/testing.md", "\n## The Chief may merge\n");
    has("docs/agent-tools.md", "\n## The Chief merges pull requests\n");
    has("docs/memory.md", "\n## Agents ask the Chief first (GA-70)\n");
    has("docs/features/chief.md", "\n## Agents ask the Chief first\n");
  });

  it("the feature form's part is Chief, after Board", () => {
    const form = read(".github/ISSUE_TEMPLATE/feature.yml");
    expect(form).toMatch(/\n( +)- Board\n\1- Chief\n\1- CLIs\n/);
    expect(form).not.toMatch(/Team Lead/);
  });
});

describe("what stays", () => {
  it("the Memory folder is Chief/ (GA-258), and only docs/memory.md names Team Lead/, where it says how it became Chief/", () => {
    const memory = read("docs/memory.md");
    for (const path of ["`Chief/`", "`Chief/Notes`", "`Chief/Imported/`", '`path:"Chief"`', "`Chief/Imported/<project folder>/<file name>`",
      "**`Team Lead/` became `Chief/` (GA-258).**", "`backups/hersir-before-chief-folder-<time>.db`", "`Chief/Notes (Team Lead)`"]) {
      expect(memory, path).toContain(path);
    }
    expect(read("docs/team-template-format.md")).toContain("(it keeps its notes in Chief/)");
    expect(DOCS.filter((doc) => doc !== "docs/memory.md").flatMap((doc) => lines(doc, (l) => /Team Lead\//.test(l)))).toEqual([]);
  });

  it("no code name in the docs became Chief: their code spans and code blocks don't say it", () => {
    // but the Memory folder's paths (`Chief/Notes`, `[[Chief/Notes]]`, `path:"Chief"`) and GA-258's own names
    const memoryPath = (c) => /^`(\[\[)?Chief\/|^`path:"Chief"`$/.test(c) || GA258_NAMES.test(c) || GA341_NAMES.test(c) || GA342_NAMES.test(c)
      || GA407_NAMES.test(c) || GA408_NAMES.test(c) || GA417_NAMES.test(c) || GA431_NAMES.test(c) || GA432_NAMES.test(c);
    const left = DOCS.filter((doc) => doc.endsWith(".md")).flatMap((doc) => codeParts(read(doc)).filter((c) => /chief/i.test(c) && !memoryPath(c)).map((c) => `${doc}: ${c}`));
    expect(left).toEqual([]);
  });

  it("the headline and the old name's line are as they were", () => {
    const readme = read("README.md");
    expect(readme).toContain(`\n${HEADLINE}\n`);
    expect(readme).toContain("\nHersir was called GizAi until version 0.14.\n");
  });

  it("the historical notes still say Team Lead, as they did", () => {
    for (const doc of HISTORICAL) expect(read(doc), doc).toMatch(/Team Lead/);
  });
});

describe("the feature doc is docs/features/chief.md", () => {
  it('it exists, is in git and is titled "The Chief"', () => {
    expect(read("docs/features/chief.md").split("\n")[0]).toBe("# The Chief");
    expect(git("ls-files", "--error-unmatch", "docs/features/chief.md").status).toBe(0);
  });

  it("docs/features/team-lead.md is gone", () => {
    expect(existsSync(join(ROOT, "docs/features/team-lead.md"))).toBe(false);
    expect(git("ls-files", "docs/features/team-lead.md").stdout).toBe("");
  });

  it("no file links to it or to its anchors any more, but for design/ (the website's card) and the historical notes", () => {
    const found = git("grep", "-n", "-e", "team-lead" + "\\.md", "-e", "\\.md#[a-z0-9-]*team-lead", "--", ".", ":!design", ":!docs/research", ":!docs/superpowers",
      ":!docs/HANDOFF-*", ":!docs/MORNING-*", ":!docs/v0.*", ":!docs/OPEN-ITEMS.md", ":!scripts/chief-docs.test.mjs");
    expect(found.stdout).toBe("");
  });

  it("the links that pointed to it reach chief.md: the README, SECURITY.md and the feature docs", () => {
    expect(read("README.md")).toContain("[Read more](docs/features/chief.md)");
    expect(read("SECURITY.md")).toContain("(docs/features/chief.md#approve-with-one-click)");
    for (const [doc, link] of [["docs/features/board.md", "(chief.md#teams)"], ["docs/features/cli.md", "(chief.md#the-chat)"],
      ["docs/features/inbox.md", "(chief.md#agents-ask-the-chief-first)"], ["docs/features/memory.md", "(chief.md#agents-ask-the-chief-first)"],
      ["docs/features/tools.md", "(chief.md#approve-with-one-click)"], ["docs/features/inbox.md", "(../memory.md#agents-ask-the-chief-first-ga-70)"],
      ["docs/features/testing.md", "(../agent-tools.md#the-chief-merges-pull-requests)"], ["docs/features/chief.md", "(testing.md#the-chief-may-merge)"]]) {
      expect(read(doc), `${link} in ${doc}`).toContain(link);
    }
  });
});

// GA-300 QA: GA-256's check went line by line, so a "Team Lead" split over two lines stayed in docs/memory.md three times
// (its lines 56-57, 83-84 and 262-263). The docs now say Chief there too; the only Team Lead left is the Memory folder's old
// path, and the historical notes (GA-256's list, docs/research/ and docs/superpowers/) keep the name they had.
describe("no Team Lead over two lines either (GA-300)", () => {
  const flat = (doc) => read(doc).replace(/\s+/g, " ");
  it("no doc in the list says Team Lead with a line break inside it, but for docs/memory.md on the folder's old path", () => {
    const left = DOCS.flatMap((doc) => {
      const text = doc === "docs/memory.md" ? flat(doc).replace(OLD_FOLDER, "") : flat(doc);
      return [...text.matchAll(/team\s*lead/gi)].map((m) => `${doc}: …${text.slice(Math.max(0, m.index - 40), m.index + 30)}…`);
    });
    expect(left).toEqual([]);
  });

  it("docs/memory.md says the Chief where the three split ones were", () => {
    const text = flat("docs/memory.md");
    expect(text).toContain("writes only its own. The Chief moves useful notes from an agent's folder into a shared one (`memory_move`).");
    expect(text).toContain("**The owner removed** (or made the Chief): its notes stay");
    expect(text).toContain("The card's Hold row says With the Chief.");
  });

  it("keeps the paragraph on how the Team Lead/ folder became Chief/ as it was", () => {
    const text = flat("docs/memory.md");
    expect(text).toContain("**`Team Lead/` became `Chief/` (GA-258).** The Chief's folder used to be `Team Lead/`.");
    expect(text).toContain("`[[Team Lead/Notes]]` becomes `[[Chief/Notes]]`");
  });

  it("no other doc under docs/ says it, but the historical notes", () => {
    const old = (f) => HISTORICAL.includes(f) || f.startsWith("docs/research/") || f.startsWith("docs/superpowers/");
    const all = git("ls-files", "docs").stdout.split("\n").filter((f) => f.endsWith(".md") && !old(f) && f !== "docs/memory.md");
    expect(all.length).toBeGreaterThan(10);
    const left = all.filter((f) => /team\s*lead/i.test(flat(f)));
    expect(left).toEqual([]);
  });
});
