// HT-23 QA: another model for one request, the pure part (lib/projectPicks.ts). For each project named with @ in the text
// box (a link `[website](hersir:project/SITE)`) a pill shows what its agents run on (the project's own line, else the
// agents' line of Settings → Defaults); a pick there goes with that message only, for the projects the text still names.
// The words: "Back to the project's default" first in the popover, "this request" on a changed pill, and under the answer
// "Opus 5.5 · High, this card only".
import { describe, expect, it } from "vitest";
import type { ChatCli, ModelOption, RunsOn } from "../types";
import { CAN_NOTHING } from "./clis";
import {
  agentClis, BACK_TO_DEFAULT, namedProjects, pickNote, picksToSend, projectLine, sameLine, THESE_CARDS_ONLY, THIS_CARD_ONLY, THIS_REQUEST,
} from "./projectPicks";

const E = ["low", "medium", "high", "xhigh", "max"];
const MODELS: ModelOption[] = [
  { value: "default", resolvedModel: "claude-opus-5-5", displayName: "Default (recommended)", description: "Use the default model (currently Opus 5.5)", supportsEffort: true, effortLevels: E },
  { value: "opus", resolvedModel: "claude-opus-5-5", displayName: "Opus", description: "Opus 5.5 · Best for everyday, complex tasks", supportsEffort: true, effortLevels: E },
  { value: "sonnet", resolvedModel: "claude-sonnet-5-5", displayName: "Sonnet", description: "Sonnet 5.5 · Efficient for routine tasks", supportsEffort: true, effortLevels: E },
];
const OPUS_HIGH: RunsOn = { cli: "claude_code", model: "opus", effort: "high" };
const SONNET_LOW: RunsOn = { cli: "claude_code", model: "sonnet", effort: "low" };

describe("the words", () => {
  it("are the card's, word for word", () => {
    expect(BACK_TO_DEFAULT).toBe("Back to the project's default");
    expect(THIS_REQUEST).toBe("this request");
    expect(THIS_CARD_ONLY).toBe("this card only");
    expect(THESE_CARDS_ONLY).toBe("these cards only");
  });

  it("end the line under the answer with the pick: 'Opus 5.5 · High, this card only'", () => {
    expect(pickNote(OPUS_HIGH, MODELS)).toBe("Opus 5.5 · High, this card only");
    expect(pickNote(OPUS_HIGH, MODELS, 1)).toBe("Opus 5.5 · High, this card only");
    expect(pickNote(OPUS_HIGH, MODELS, 3)).toBe("Opus 5.5 · High, these cards only");
    // a model by its full name, before the list is in, and a CLI's own default effort
    expect(pickNote({ cli: "claude_code", model: "claude-opus-5-5", effort: "max" }, null)).toBe("Opus 5.5 · Max, this card only");
    expect(pickNote({ cli: "claude_code", model: "sonnet", effort: null }, MODELS)).toBe("Sonnet 5.5, this card only");
  });
});

describe("the projects the text names with @", () => {
  it("are its project links, by key in upper case, in the order named, each once", () => {
    const md = "Make the pricing page in [website](hersir:project/SITE), the checkout in [shop](hersir:project/web) and again [website](hersir:project/SITE)";
    expect(namedProjects(md)).toEqual(["SITE", "WEB"]);
  });

  it("leave out links to cards, agents and the rest, and text that only looks like a project", () => {
    expect(namedProjects("Look at [SITE-51 Pricing](hersir:task/SITE-51) with [Frontend Agent](hersir:agent/fe) about SITE")).toEqual([]);
    expect(namedProjects("")).toEqual([]);
    // an older link (gizai:) names it too
    expect(namedProjects("In [website](gizai:project/SITE)")).toEqual(["SITE"]);
  });
});

describe("the picks that go with the message", () => {
  const text = "In [website](hersir:project/SITE) and [shop](hersir:project/WEB)";

  it("are those of the projects it still names, in the order named", () => {
    expect(picksToSend(text, { WEB: SONNET_LOW, SITE: OPUS_HIGH })).toEqual([
      { project: "SITE", runsOn: OPUS_HIGH }, { project: "WEB", runsOn: SONNET_LOW },
    ]);
  });

  it("are none for a project without a pick, and none at all without picks", () => {
    expect(picksToSend(text, { SITE: OPUS_HIGH })).toEqual([{ project: "SITE", runsOn: OPUS_HIGH }]);
    expect(picksToSend(text, {})).toEqual([]);
  });

  it("drop a project's pick once its link is gone from the text", () => {
    expect(picksToSend("In [shop](hersir:project/WEB)", { SITE: OPUS_HIGH, WEB: SONNET_LOW })).toEqual([{ project: "WEB", runsOn: SONNET_LOW }]);
    expect(picksToSend("No project named", { SITE: OPUS_HIGH })).toEqual([]);
  });
});

describe("what a project's pill shows before a pick", () => {
  it("is its own line, else the agents' line, else the built-in Claude Code", () => {
    expect(projectLine({ runsOn: SONNET_LOW }, OPUS_HIGH)).toEqual(SONNET_LOW);
    expect(projectLine({ runsOn: null }, OPUS_HIGH)).toEqual(OPUS_HIGH);
    expect(projectLine(undefined, OPUS_HIGH)).toEqual(OPUS_HIGH);
    expect(projectLine({ runsOn: null }, undefined)).toEqual({ cli: "claude_code", model: null, effort: null });
  });

  it("is the same line as a pick with the same CLI (empty is Claude Code), model and effort", () => {
    expect(sameLine(OPUS_HIGH, { ...OPUS_HIGH })).toBe(true);
    expect(sameLine({ cli: "", model: "opus", effort: "high" }, OPUS_HIGH)).toBe(true);
    expect(sameLine({ cli: "claude_code" }, { cli: "claude_code", model: null, effort: null })).toBe(true);
    expect(sameLine(OPUS_HIGH, SONNET_LOW)).toBe(false);
    expect(sameLine(OPUS_HIGH, { ...OPUS_HIGH, effort: "max" })).toBe(false);
    expect(sameLine(OPUS_HIGH, { ...OPUS_HIGH, cli: "cc2" })).toBe(false);
    expect(sameLine(null, OPUS_HIGH)).toBe(false);
    expect(sameLine(null, undefined)).toBe(false);
    expect(sameLine(null, null)).toBe(true);
  });
});

describe("the CLIs a project's pill offers", () => {
  it("are every CLI the chat lists, a Codex one too: only the chat needs Claude Code", () => {
    const NO_CHAT = "the chat runs on Claude Code only";
    const clis: ChatCli[] = [
      { id: "claude_code", name: "Claude Code", kind: "claude_code", can: CAN_NOTHING },
      { id: "codex", name: "Codex", kind: "codex", problem: NO_CHAT, can: CAN_NOTHING },
      { id: "broken", name: "Broken", kind: "claude_code", problem: "not installed", can: CAN_NOTHING },
    ];
    const offered = agentClis(clis);
    expect(offered.map((c) => [c.id, c.problem ?? null])).toEqual([["claude_code", null], ["codex", null], ["broken", "not installed"]]);
    // the list it was given is left as it was
    expect(clis[1]!.problem).toBe(NO_CHAT);
  });
});
