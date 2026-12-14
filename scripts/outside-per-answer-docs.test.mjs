// HT-18 QA: a tool from outside Hersir counts per answer, not per chat. docs/features/chief.md says so word for word under
// Approve with one click, Sources you trust and Auto: an answer that used such a tool keeps the rest of its calls that act
// for your Approve, the next answer starts clean (also in the one chat), the Coordinators follow the same rule, what waits
// shows under Waiting for you, the chat gets no note and no line above the text box, Allow per source is gone and the Auto
// switch stays, in the agent form → Permissions since HT-20 took the Tools section away. The words a chat-wide mark used are
// gone, and each link reaches its section.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");

/** Approve with one click, with Sources you trust and Auto under it, up to Cards that wait for your OK. */
const APPROVE = `## Approve with one click

When an answer of the Chief's used a tool from outside Hersir (an MCP server, the web, the browser), what that tool returned could steer the rest of that answer. So for the rest of that answer, what the Chief does waits for your Approve. It counts per answer, not per chat: the next answer starts clean, also in your one chat ([The chat](#the-chat)), which a mark per chat would keep waiting for your Approve for ever. Say an answer searches the web and then adds a card to To do with \`create_task\`: the card waits for your OK. Your next message gets an answer that uses only Hersir's tools: nothing waits. The chat adds no note when an answer uses such a tool, and no line above the text box: what waits shows under [Waiting for you](#what-waits-for-you) and under the answer, which says why, like "This answer used \`<tool>\`, a tool from outside Hersir, so Hersir didn't run this.", with the tool in words, like search on the otus server or fetching a web page.

A tool the Chief doesn't have marks nothing. A chat answer has the tools your own Claude Code setup gives it ([Your own Claude Code setup](#your-own-claude-code-setup)), as Claude Code lists them when it starts. When the Chief calls any other tool, Claude Code refuses the call without running it ("No such tool available"), so nothing came in from outside: the answer isn't marked. Read, Glob, Grep and TodoWrite never mark an answer. A tool that asks you first marks it when the Chief calls it, also when you then deny it.

The Chief's calls that wait start or continue runs, change agents or columns, attach a file, update a linked folder, save to memory, merge a pull request, archive cards, comment on a card, change a card's title, description, acceptance criteria, assignee or the cards it builds on (in a column that isn't Auto; in an Auto column the card waits on hold instead, [below](#cards-that-wait-for-your-ok)), give a card's hold a new reason, change a project's repository, folder, main branch or goal, or add a project with any of those. A change to a project's name, colour, status, client or Test runs at once applies at once, and so do a new project without them and restoring archived cards, which only undoes an archive. When the Chief asks you something after such a tool, the question runs and marks nothing: your reply starts a new answer. When it hands work to a project's Coordinator after such a tool (\`hand_to_coordinator\`), the request carries the tool: the Coordinator's answer to it starts marked, as the request could carry what the tool returned. Each call that waits shows under [Waiting for you](#what-waits-for-you), and under the answer that tried it:

- with a line about what it does and a preview: a note's new text and what changes, the card and agent, the settings that change, the file and where it goes, the comment's text, each field of a card or project that changes, old and new, and the cards an archive takes, like "Archive 683 cards in Done" (one card: "Archive GA-12"), with the ones it would skip and why;
- with **Approve** and **Discard**, and **Approve all** when there are several.

The Chief's tool line says what happened to each call: one that worked reads as before, like "Changed task DU-37"; one that waits for you reads "Waiting for your OK: add to note Chief/Notes"; one that was refused reads "Couldn't change task DU-37", with the reason under it.

Approve runs exactly that call once, with every other rule in force; it isn't kept again, and a card it changes doesn't go on hold. Discard runs nothing. The chat notes what happened and the Chief hears it in its next answer. Approving doesn't start a new answer: once nothing waits and the Chief isn't answering, a last note says its answer is done, so send a message to go on. Until you decide, the chat waits for you under [Waiting for you](#what-waits-for-you), also after a restart.

The same holds in each project's Coordinator's conversation: a call of the Coordinator's waits for your Approve only when the same answer of that Coordinator used a tool from outside Hersir before it, or answers such a request from the Chief. Its next answer starts clean. The call shows under Waiting for you with its project's key, like "HT's Coordinator waits for your OK", with Approve and Discard; once nothing of its waits any more, the Coordinator goes on, and its answer comes into your chat.

Tools that only read never wait, and an answer that used no tool from outside Hersir works as before. With the Chief's tools from outside Hersir on Auto, nothing waits for such a tool in any answer ([Auto](#auto)).

Some changes to an agent wait for your Approve in any answer, also one that never used a tool from outside Hersir, as the Chief reads text other people and agents wrote: a command the agent doesn't have yet, beyond the few safe ones in Hersir's default list; a move to Codex or Gemini, which don't keep an agent to its allowed commands (Codex has no list at all); and another permission mode that isn't stricter than the one it runs with, like acceptEdits to dontAsk or auto (a new agent is weighed against its CLI's usual one). The preview names each, from and to, under **Needs your OK**, like "Runs on: Claude Code → Codex, which doesn't keep the agent to its allowed commands" or "Permission mode: acceptEdits → auto". A move to Claude Code and a stricter mode, like plan, save at once, and the agent form saves any of these, as before ([the details](../agent-tools.md#safety-rules)).

### Sources you trust

There is no choice per source any more: one switch decides for all of them ([Auto](#auto)). An MCP server, the browser or Web that you set to **Allow** before counts like any other source now: after the Chief uses it, the rest of that answer waits for your Approve, unless Auto is on. The Chief's agent form has no Tools section any more, so nothing shows **After the Chief uses it:** for them: the Chief's MCP servers and web tools are your CLI's own now. Hersir keeps the old choices as they were saved, and nothing reads them.

#### Auto

The Chief's agent form → Permissions has one switch for its tools from outside Hersir (GA-418): **After the Chief uses a tool from outside Hersir:** with **Ask for my OK** or **Auto**. Ask for my OK is the default, also for a Chief saved before this switch existed: everything works as above, and the form says under it "What the Chief does after such a tool waits for your OK, until its answer ends." The Coordinators follow the same switch. Only the agent form changes it: the Chief can't, from chat (\`update_agent\` or \`create_agent\` with \`outside_auto\` or \`outsideAuto\` is refused, and nothing changes). Other agents' forms don't show it.

Under **Auto** the form warns: "Nothing waits for your OK: what the Chief does runs at once in every chat, also after it used the web, the browser or an MCP server. What they return could steer the Chief." Choose it only when you trust every source the Chief has, like MCP servers you picked yourself. With Auto:

- No answer waits for your OK because of a tool from outside Hersir, the Chief's nor a Coordinator's. The calls that would wait (above) run at once, with every other rule in force, and no card goes on the hold "Waiting for your OK" ([below](#cards-that-wait-for-your-ok)).
- The prompts of the Chief and the Coordinators leave out their line on tools from outside Hersir, and the tools' answers no longer say a new card waits on hold for your OK.
- No "The Chief waits for your OK" comes for these, on the desktop or on your phone: nothing waits.

What stays the same with Auto:

- Calls that already wait for your Approve, and cards already on the hold that waits for your OK, wait until you decide: **Approve** and **Discard** work as before, nothing that waits runs by itself, and only you take those holds off.
- An agent change that needs your OK waits for it in any answer, as before: a command the agent doesn't have yet, a move to Codex or Gemini, or a permission mode that isn't stricter ([above](#approve-with-one-click)).
- Claude Desktop works as before (its own Allow prompt is the check), and so do board checks, which use no tool from outside Hersir.
- Every other rule.

**Back to Ask for my OK**, an answer under way that used such a tool waits again from its next call.

`;

/** The headings of a Markdown doc as GitHub makes their anchors. */
const anchors = (md) => [...md.matchAll(/^#{1,6} (.+)$/gm)].map(([, h]) => h.toLowerCase().replace(/[^a-z0-9 -]/g, "").replace(/ /g, "-"));

describe("chief.md: Approve with one click, per answer (HT-18)", () => {
  it("the section, word for word, with Sources you trust and Auto, right before Cards that wait for your OK", () => {
    expect(chief).toContain(`\n\n${APPROVE}### Cards that wait for your OK\n`);
  });

  it("says it counts per answer: the rest of that answer waits, and the next answer starts clean, also in the one chat", () => {
    expect(APPROVE).toContain("So for the rest of that answer, what the Chief does waits for your Approve. It counts per answer, not per chat: the next answer starts clean, also in your one chat ([The chat](#the-chat)), which a mark per chat would keep waiting for your Approve for ever.");
    expect(APPROVE).toContain("Say an answer searches the web and then adds a card to To do with `create_task`: the card waits for your OK. Your next message gets an answer that uses only Hersir's tools: nothing waits.");
  });

  it("says what waits shows under Waiting for you and under the answer, with no note in the chat and no line above the text box", () => {
    expect(APPROVE).toContain("The chat adds no note when an answer uses such a tool, and no line above the text box: what waits shows under [Waiting for you](#what-waits-for-you) and under the answer, which says why, like \"This answer used `<tool>`, a tool from outside Hersir, so Hersir didn't run this.\"");
    expect(APPROVE).toContain("Each call that waits shows under [Waiting for you](#what-waits-for-you), and under the answer that tried it:");
  });

  it("says the same holds in a Coordinator's conversation, with its project's key, and a hand-over from a marked answer starts marked", () => {
    expect(APPROVE).toContain("The same holds in each project's Coordinator's conversation: a call of the Coordinator's waits for your Approve only when the same answer of that Coordinator used a tool from outside Hersir before it, or answers such a request from the Chief. Its next answer starts clean. The call shows under Waiting for you with its project's key, like \"HT's Coordinator waits for your OK\"");
    expect(APPROVE).toContain("When it hands work to a project's Coordinator after such a tool (`hand_to_coordinator`), the request carries the tool: the Coordinator's answer to it starts marked");
    expect(APPROVE).toContain("When the Chief asks you something after such a tool, the question runs and marks nothing: your reply starts a new answer.");
  });

  it("Sources you trust: no choice per source any more, a saved Allow counts like any other source, and one switch decides", () => {
    expect(APPROVE).toContain("### Sources you trust\n\nThere is no choice per source any more: one switch decides for all of them ([Auto](#auto)).");
    expect(APPROVE).toContain("The Chief's agent form has no Tools section any more, so nothing shows **After the Chief uses it:** for them: the Chief's MCP servers and web tools are your CLI's own now. Hersir keeps the old choices as they were saved, and nothing reads them.");
  });

  it("Auto stays as the one setting, in the form → Permissions (HT-20), with its Ask text as the form says it, for the Chief and the Coordinators", () => {
    expect(APPROVE).toContain("The Chief's agent form → Permissions has one switch for its tools from outside Hersir (GA-418)");
    expect(APPROVE).toContain("\"What the Chief does after such a tool waits for your OK, until its answer ends.\" The Coordinators follow the same switch.");
    expect(APPROVE).toContain("- No answer waits for your OK because of a tool from outside Hersir, the Chief's nor a Coordinator's.");
    expect(APPROVE).toContain("**Back to Ask for my OK**, an answer under way that used such a tool waits again from its next call.");
  });

  it("the words of a mark per chat are gone from chief.md", () => {
    for (const old of ["This chat used", "for the rest of the chat", "so it stays marked", "The Chief wrote here from a chat that used",
      "**Allow**: its tools don't mark the chat", "**Auto is on**", "Hersir gives every chat `outsideTool` null", "never mark a chat",
      "the chats marked before or during Auto", "In a marked chat"]) {
      expect(chief, old).not.toContain(old);
    }
  });

  it("each link in the section reaches its section", () => {
    const links = [...APPROVE.matchAll(/\]\(#([a-z0-9-]+)\)/g)].map(([, a]) => a);
    expect(links).toEqual(expect.arrayContaining(["the-chat", "what-waits-for-you", "auto", "cards-that-wait-for-your-ok", "your-own-claude-code-setup", "approve-with-one-click"]));
    for (const a of new Set(links)) expect(anchors(chief), a).toContain(a);
  });
});
