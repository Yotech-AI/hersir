// HT-56 QA: docs/features/chief.md and board.md say what HT-47 and HT-64 built: Hersir looks at the boards every minute in
// code and wakes a project's Coordinator for its board check (2 quiet minutes, at most 10 after the first change), which
// posts in the main chat only when it did something or something waits for you; an agent's question goes to its project's
// Coordinator, which answers a fact on the card or asks you ("HT Coordinator escalated to you"). Word for word, and the
// numbers and texts are the code's. They don't say the Chief no longer looks at the boards (HT-72 keeps its heartbeat).
// Merged with HT-49: the section ends with Settings → Runs' board watch, the switch and the Chief's heartbeat, as main has them.
// HT-86: the PR check puts the merge conflict hold too, and the Coordinator sends that card back to QA without asking you.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const board = read("docs/features/board.md");

/** The text of a `## ` section, without its heading, up to the next `## `. */
const section = (md, title) => {
  const at = md.indexOf(`\n## ${title}\n`);
  expect(at, title).toBeGreaterThanOrEqual(0);
  const start = at + `\n## ${title}\n`.length;
  const end = md.indexOf("\n## ", start);
  return md.slice(start, end < 0 ? undefined : end);
};

const CHECK = `
Hersir looks at the boards every minute, in code: no model runs and nothing is spent. It looks for answered questions, held and stuck cards, and cards no agent will start.

When a project has something new, Hersir wakes that project's Coordinator for a board check, in the Coordinator's own conversation. It waits until the project's board has been quiet for 2 minutes, and starts at most 10 minutes after the first change, so a burst of changes goes in one check. A project with nothing new gets no check.

CI that still runs wakes no one. While the checks on a card's pull request in Review run, the pull request check follows them, and the card isn't offered for a merge. Once they have ended, passed, failed or cancelled, the card's activity says so, and the Coordinator gets one check that says how they ended and which check failed. A check's message starts with what changed since the Coordinator's last check, and says the rest of the board is as it was.

What goes on by itself wakes no one: a run that moves a card on, QA sending a card back to its builder, a merge on GitHub, a hold taken off, a card moved to another column. The next check lists these with what changed.

When a project has open findings, or a card QA passed whose CI has run for 2 hours, and its Coordinator has had no check for 2 hours, it gets one quiet safety check. A job that waits for a runner counts as running until GitHub cancels it. Saying nothing is fine there.

The Coordinator gets its agents going again (Continue or Run), and asks you what it can't decide, labelled Question or Approval: one for each card that needs you ([The chat](#the-chat)). A check posts in your chat with the Chief only when it did something or something waits for you. What it asks you waits at the end of the chat too, with its project ([What waits for you](#what-waits-for-you)), until you answer or dismiss it. You can also answer on the card.

A merge that GitHub refuses puts the card on hold, with GitHub's words: a merge conflict, or blocked for another refusal, like a branch rule. The hold comes off when the pull request is merged after all.

The pull request check puts a card in Review on hold for a merge conflict too, when its pull request conflicts with the main branch, and takes that hold off once GitHub says the pull request can merge again. The project's Coordinator sends a card held for a merge conflict back to QA without asking you: QA merges the main branch in, fixes the conflicts, runs the tests of the part they touch and pushes. It asks you only when a conflict needs a product choice. Until then the card waits for your review as before, with no notification that it is on hold.

Settings → Runs has the board watch (HT-49):

- **Coordinators watch their boards**, on by default: Hersir wakes a project's Coordinator when something happens on its board.
- **The Chief's heartbeat**, under it: every N minutes the Chief looks across the boards for anything stuck. The minutes go from 5 to 1440; empty turns it off. It can't be changed while the switch above is off. The Chief's \`update_agent\` with \`board_check_minutes\` sets it too; \`create_agent\` refuses it.
`;

const QUESTIONS = `
An agent that ends its run asking for a decision (\`needs_decision\`) asks its project's Coordinator before you. Settings → Runs → Ask the Chief first switches this; it is on by default. A card whose project has no Coordinator asks the Chief, and a card of an archived project asks you.

- The card stays on hold but doesn't wait for you yet: "With HT Coordinator" on the card, and the badge Coordinator on the board and in the list ("With the Chief" and Chief when the Chief has it).
- A short run of the Coordinator, in its own conversation, reads the question, and looks at the card, the project's docs and its copy of the project's code.
- When that settles a fact, it answers with a comment on the card. The agent's session continues with that answer as its Continue note. The answer stays on the card and isn't kept in memory: a lasting rule in it goes to the repository's AGENTS.md through a card, or to a decision record.
- Or it asks you: a comment "Needs \`<you>\`: why, the options, my advice", and the card waits for you in the chat with "HT Coordinator escalated to you: why" ("Chief escalated to you: why" when the Chief asked).

Money, scope, deadlines, client messages, security, deleting and anything it can't find always come to you. So does any error, timeout or run without an answer. At most one try per question and two per card, and the question right after the Coordinator's answer comes to you.

Run this for me requests and failed pushes skip the Coordinator. When you answer a question it escalated, your answer stays on the card. The Runs tab shows who answered and what its look cost, on its budget: "HT Coordinator's look".

More: [docs/memory.md](../memory.md#agents-ask-the-chief-first-ga-70).
`;

describe("chief.md: the Coordinators check the boards and take the agents' questions (HT-56)", () => {
  it("the intro says each project's Coordinator looks after its board and answers its agents' questions", () => {
    expect(chief).toContain("# The Chief\n\nThe Chief is the agent you chat with. Each project's Coordinator looks after that project's board for you, and answers what it can of its agents' questions before they reach you.\n");
  });

  it("The board check, word for word", () => {
    expect(section(chief, "The board check")).toBe(CHECK);
    expect(chief).not.toContain("Check the board every 15 min");
  });

  it("its numbers are HT-64's: 2 quiet minutes, at most 10 after the first change", () => {
    const code = read("crates/gizai-core/src/board.rs");
    expect(code).toContain("pub const QUIET_MS: i64 = 2 * 60_000;");
    expect(code).toContain("pub const LATEST_MS: i64 = 10 * 60_000;");
  });

  it("HT-110: its numbers and words are the code's: CI running wakes no one, a safety check after 2 hours", () => {
    const code = read("crates/gizai-core/src/board.rs");
    expect(code).toContain("pub const SAFETY_CHECK_MS: i64 = 2 * 60 * 60_000;");
    expect(code).toContain("if ci.is_some_and(|ci| ci.running) {");
    const board = read("src-tauri/src/board.rs");
    expect(board).toContain("Everything else on the board is as it was at your last check: you don't need to read the whole board again.");
    expect(board).toContain("When nothing needs doing, say so in one short sentence");
    expect(read("src-tauri/src/tools/merge.rs")).not.toContain("board::unsee");
    // the same 2 hours for a card QA passed whose CI still runs, and the changes that wake no one in the next check's lines
    expect(code).toContain(".filter(|since| cx.now - since + BEAT_SLACK_MS >= SAFETY_CHECK_MS);");
    expect(code).toContain("pub fn card_changes(");
    expect(board).toContain("let changes = core_board::card_changes(&st.db, project_id, since, lead.as_deref()).unwrap_or_default();");
  });

  it("Agents ask the Chief first, word for word, with the texts the screen and the hold use", () => {
    expect(section(chief, "Agents ask the Chief first")).toBe(QUESTIONS);
    const runs = read("src/lib/runs.ts");
    expect(runs).toContain('return `With ${questionWith(coordinator)}`;');
    expect(runs).toContain('return { text: coordinator ? "Coordinator" : "Chief", title: `Its question is with ${questionWith(coordinator)}` };');
    expect(read("crates/gizai-core/src/questions.rs")).toContain('&format!("{} escalated to you: {reason}", escalated_by_in(w.conn(), s.lead.as_deref())?)');
  });

  it("Needs a decision says the card's project's Coordinator looks at the question first", () => {
    expect(chief).toContain("- **Needs a decision:** an agent asked a question, or QA sent the card back three times. When it can, the card's project's Coordinator looks at an agent's question before you and brings you only what it can't answer; otherwise the question comes straight to you ([Agents ask the Chief first](#agents-ask-the-chief-first)).");
  });

  it("HT-86: the merge conflict paragraph says what the code does", () => {
    // the PR check's hold and its reason, and its release once GitHub says MERGEABLE
    const pulls = read("src-tauri/src/pulls.rs");
    expect(pulls).toContain('let reason = format!("Pull request #{} conflicts with {}: its Coordinator sends it back to QA.", pr.number, card.default_branch);');
    expect(pulls).toContain("tasks::release_conflict(&st.db, &card.task_id)");
    // the Coordinator's rule: back to QA without asking you, you only for a product choice
    const rules = read("src-tauri/src/chat.rs");
    expect(rules).toContain("A card in Review held merge_conflict: its pull request conflicts with the main branch. Send it back to QA at once, without asking {you}:");
    expect(rules).toContain("Ask {you} (ask_you, with your recommendation) only when QA says a conflict needs a product choice.");
    // waits for your review, without an on-hold notification
    expect(read("src-tauri/src/waiting.rs")).toContain("if t.hold.is_some() && !t.held_for_conflict() {");
    expect(read("src-tauri/src/notifications.rs")).toContain("!t.with_lead && !t.held_for_conflict()");
  });

  it("doesn't say the Chief no longer looks at the boards", () => {
    for (const gone of ["Chief no longer", "Chief doesn't check", "Chief does not check", "no longer checks the board"]) {
      expect(chief, gone).not.toContain(gone);
      expect(board, gone).not.toContain(gone);
    }
  });
});

describe("board.md: the board check and Continue's note are the Coordinator's (HT-56)", () => {
  it("a card it waits for on hold is reported by its project's Coordinator's board check", () => {
    expect(board).toContain("- When a card it waits for is on hold or cancelled, the board check by its project's Coordinator reports it (`builds_on_blocked`, [The board check](chief.md#the-board-check)). Waiting for a card that is still in work isn't reported.");
    expect(board).not.toContain("the Chief's board check reports it");
  });
  it("a Coordinator's continue_agent_run takes a note, which answers a question", () => {
    expect(board).toContain("A Coordinator's `continue_agent_run` takes a `note` the same way. On a run that asked for a decision, the Coordinator's note counts as an answer: an agent's question goes to its project's Coordinator first, which answers a fact on the card or asks you ([Agents ask the Chief first](chief.md#agents-ask-the-chief-first)).");
    expect(board).not.toContain("The Chief's `continue_agent_run`");
  });
  it("its links reach chief.md's sections", () => {
    for (const heading of ["The board check", "Agents ask the Chief first"]) expect(chief).toContain(`\n## ${heading}\n`);
  });
});
