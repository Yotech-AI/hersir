// HT-106 QA: the words and rules behind Settings → Coding CLIs, Settings → Defaults and the chat's pills (lib/clis.ts,
// lib/chatClis.ts, lib/statusBar.ts' cliLetter, lib/projectPicks.ts' agentClis), as the card and the plan's 7.5 give them:
// - the kinds' names and letters: Claude Code (C), Codex (X), OpenCode (O), Grok Build (G), Muse Code (M), Antigravity (A),
//   and Other (plain text or ACP), whose letter is its name's first; no Gemini;
// - a CLI with `can.chat` is a choice for the Chief and the Coordinators; one without is greyed with its own reason ("not
//   signed in", "reads plain text only: …", what the backend found);
// - each "can't" of 7.5's table has its line, one line of about 80 characters, read here from each kind's own `can` in
//   crates/gizai-agents/src/kinds/*.rs, so a kind that changes what it can do changes what Settings says.
import { describe, expect, it, vi } from "vitest";
import type { ChatCli, CliCan, CliKind, CliStatus } from "../types";
import claudeRs from "../../crates/gizai-agents/src/kinds/claude_code.rs?raw";
import codexRs from "../../crates/gizai-agents/src/kinds/codex.rs?raw";
import opencodeRs from "../../crates/gizai-agents/src/kinds/opencode.rs?raw";
import grokRs from "../../crates/gizai-agents/src/kinds/grok.rs?raw";
import museRs from "../../crates/gizai-agents/src/kinds/muse.rs?raw";
import antigravityRs from "../../crates/gizai-agents/src/kinds/antigravity.rs?raw";
import acpRs from "../../crates/gizai-agents/src/kinds/acp.rs?raw";
import otherRs from "../../crates/gizai-agents/src/kinds/other.rs?raw";

const api = vi.hoisted(() => ({ chat: [] as unknown, list: null as null | (() => Promise<unknown>) }));
vi.mock("../api", () => ({
  chatClis: () => Promise.resolve(api.chat),
  listClis: () => (api.list ? api.list() : Promise.resolve([])),
}));

const {
  CAN_NOTHING, CHECK_AGAIN, KIND_LABEL, KIND_LETTER, KINDS, LOGIN_WORDS, NOT_SIGNED_IN, NOT_SIGNED_IN_SHORT, OTHER_FORMS, PLAIN_TEXT_ONLY,
  canChat, cantLines, chatReason, noLimits, onlyCantChat,
} = await import("./clis");
const { loadChatClis, withReasons } = await import("./chatClis");
const { cliLetter } = await import("./statusBar");
const { agentClis } = await import("./projectPicks");
const { cantRead } = await import("./limits");

const RS: Record<CliKind, string> = {
  claude_code: claudeRs, codex: codexRs, opencode: opencodeRs, grok: grokRs, muse: museRs, antigravity: antigravityRs, acp: acpRs, other: otherRs,
};
const camel = (s: string) => s.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());
/** A kind's `can`, as its Rust file sets it (`can: Abilities { … }`), with the keys in camelCase as the UI gets them. */
function canOf(kind: CliKind): CliCan {
  const m = /can: Abilities \{([^}]*)\}/.exec(RS[kind]);
  expect(m, kind).not.toBeNull();
  const got = Object.fromEntries([...m![1].matchAll(/(\w+): (true|false)/g)].map((x) => [camel(x[1]), x[2] === "true"]));
  expect(Object.keys(got).sort()).toEqual(Object.keys(CAN_NOTHING).sort());
  return got as CliCan;
}
const FORBIDDEN = /\b(Inbox|New task|New chat|Gemini)\b/i;

describe("the kinds' names and letters", () => {
  it("are Claude Code (C), Codex (X), OpenCode (O), Grok Build (G), Muse Code (M), Antigravity (A), and Other", () => {
    expect(KIND_LABEL).toEqual({
      claude_code: "Claude Code", codex: "Codex", opencode: "OpenCode", grok: "Grok Build", muse: "Muse Code", antigravity: "Antigravity",
      acp: "Other", other: "Other",
    });
    expect(KIND_LETTER).toEqual({ claude_code: "C", codex: "X", opencode: "O", grok: "G", muse: "M", antigravity: "A" });
    expect(KINDS).toEqual(["claude_code", "codex", "opencode", "grok", "muse", "antigravity", "acp", "other"]);
    expect(JSON.stringify([KIND_LABEL, KIND_LETTER, KINDS])).not.toMatch(/gemini/i);
  });

  it("the status bar, the pills and Settings use each kind's letter, whatever the account is called; Other its name's first", () => {
    const letters = (["claude_code", "codex", "opencode", "grok", "muse", "antigravity"] as const).map((k) => cliLetter(k, "zeta"));
    expect(letters).toEqual(["C", "X", "O", "G", "M", "A"]);
    expect(cliLetter("acp", "my-agent")).toBe("M");
    expect(cliLetter("other", "aider")).toBe("A");
    expect(cliLetter("other", "  ")).toBe("?");
    expect(cliLetter(null, null)).toBe("?");
  });

  it("Other has two forms: plain text runs cards only, ACP the chat and cards", () => {
    expect(OTHER_FORMS).toEqual([{ kind: "other", label: "Reads plain text: cards only" }, { kind: "acp", label: "Speaks ACP: chat and cards" }]);
    expect(canOf("other").chat).toBe(false);
    expect(canOf("acp").chat).toBe(true);
  });
});

describe("who can run the chat (the Chief's and the Coordinators' pills, Settings → Defaults)", () => {
  const cli = (kind: CliKind, over: Partial<ChatCli> = {}): ChatCli => ({ id: kind, name: KIND_LABEL[kind], kind, can: canOf(kind), ...over });

  it("every kind whose `can.chat` is true is a choice; an Other that reads plain text is not", () => {
    const kinds = Object.keys(RS) as CliKind[];
    expect(kinds.filter((k) => canChat(cli(k)))).toEqual(["claude_code", "codex", "opencode", "grok", "muse", "antigravity", "acp"]);
    // Claude Code's stand-in, while Settings can't be read, knows nothing of what it can do and is still a choice
    expect(canChat({ kind: "claude_code", can: CAN_NOTHING })).toBe(true);
  });

  it("gives each one that isn't a choice its own reason, and none to one that is", () => {
    expect(chatReason(cli("opencode"), "yes")).toBeNull();
    expect(chatReason(cli("opencode"), "unknown")).toBeNull();
    expect(chatReason(cli("opencode"))).toBeNull();
    expect(chatReason(cli("opencode"), "no")).toBe("not signed in");
    expect(NOT_SIGNED_IN_SHORT).toBe("not signed in");
    // the plan's words for an Other that reads plain text, word for word; the backend's old "Claude Code only" isn't shown
    expect(PLAIN_TEXT_ONLY).toBe("reads plain text only: the chat needs a CLI that streams its answer and takes Hersir's tools");
    expect(chatReason(cli("other", { problem: "the chat runs on Claude Code only" }), "unknown")).toBe(PLAIN_TEXT_ONLY);
    // what the backend found comes first: a program not found, an Antigravity too old for ACP
    expect(chatReason(cli("antigravity", { problem: "`agy` 1.4 has no ACP mode: update it." }), "no")).toBe("`agy` 1.4 has no ACP mode: update it.");
    expect(chatReason(cli("muse", { problem: "`muse` isn't found" }), "yes")).toBe("`muse` isn't found");
    // a kind that runs the chat with the backend's old words gets no reason from them
    expect(chatReason(cli("codex", { problem: "the chat runs on Claude Code only" }), "yes")).toBeNull();
  });

  it("withReasons puts each CLI's reason in `problem` from list_clis' sign-in; without list_clis, signed in or not doesn't count", () => {
    const clis = [cli("claude_code"), cli("opencode", { id: "oc" }), cli("other", { id: "aider", name: "Aider", problem: "the chat runs on Claude Code only" })];
    const status = [{ id: "oc", login: "no" }, { id: "claude_code", login: "unknown" }] as CliStatus[];
    expect(withReasons(clis, status).map((c) => c.problem)).toEqual([null, "not signed in", PLAIN_TEXT_ONLY]);
    expect(withReasons(clis, null).map((c) => c.problem)).toEqual([null, null, PLAIN_TEXT_ONLY]);
  });

  it("loadChatClis asks chat_clis, then list_clis for the sign-in; a list_clis that fails leaves the rest as they are", async () => {
    api.chat = [cli("opencode", { id: "oc" }), cli("grok")];
    api.list = () => Promise.resolve([{ id: "oc", login: "no" }, { id: "grok", login: "yes" }]);
    expect((await loadChatClis()).map((c) => [c.id, c.problem])).toEqual([["oc", "not signed in"], ["grok", null]]);
    api.list = () => Promise.reject("list_clis isn't allowed here");
    expect((await loadChatClis()).map((c) => [c.id, c.problem])).toEqual([["oc", null], ["grok", null]]);
    api.chat = null;
    expect(await loadChatClis()).toEqual([]);
  });

  it("a project's pill frees only the CLIs that can't run the chat (a card's run may be on them); not signed in stays greyed", () => {
    const got = agentClis(withReasons([cli("other", { id: "aider", name: "Aider" }), cli("opencode", { id: "oc" }), cli("codex", { problem: "the chat runs on Claude Code only" })],
      [{ id: "oc", login: "no" }] as CliStatus[]));
    expect(got.map((c) => [c.id, c.problem])).toEqual([["aider", null], ["oc", "not signed in"], ["codex", null]]);
    expect(onlyCantChat({ ...cli("muse"), problem: "`muse` isn't found" })).toBe(false);
  });
});

describe("the signed-in mark and Check again (Settings → Coding CLIs)", () => {
  it("is a dot with its words, signed in or not signed in, and nothing while it is unknown", () => {
    expect(LOGIN_WORDS).toEqual({ yes: "signed in", no: "not signed in", unknown: null });
  });
  it("says what to type, then Check again; Hersir never signs in for you", () => {
    expect(`${NOT_SIGNED_IN[0]} opencode auth login ${NOT_SIGNED_IN[1]}`).toBe("Not signed in. Type opencode auth login in a terminal, then Check again.");
    expect(CHECK_AGAIN).toBe("Check again");
  });
});

describe("what a CLI can't do (7.5's table), from each kind's own `can`", () => {
  const lines = (kind: CliKind, name = KIND_LABEL[kind]) => cantLines(name, { kind, can: canOf(kind) });

  it("Claude Code, the measure, and an Other that reads plain text (its form says it) have none", () => {
    expect(lines("claude_code")).toEqual([]);
    expect(lines("other", "aider")).toEqual([]);
  });

  it("Codex: no cost", () => {
    expect(lines("codex")).toEqual(["Codex doesn't report what a run costs: Usage shows a dash."]);
  });

  it("OpenCode: the queue, the limits, the model typed, no effort level", () => {
    expect(lines("opencode")).toEqual([
      "A message you send while OpenCode answers waits in the queue.",
      "OpenCode doesn't report your plan's limits to Hersir.",
      "OpenCode lists no models and no effort levels: you type the model.",
    ]);
  });

  it("Grok Build and Muse Code: the queue, the limits, the cost, the model typed", () => {
    for (const k of ["grok", "muse"] as const) {
      const n = KIND_LABEL[k];
      expect(lines(k)).toEqual([
        `A message you send while ${n} answers waits in the queue.`,
        `${n} doesn't report your plan's limits to Hersir.`,
        `${n} doesn't report what a run costs: Usage shows a dash.`,
        `${n} lists no models and no effort levels: you type the model.`,
      ]);
    }
  });

  it("Antigravity: no Always allow too, first, as in the table", () => {
    expect(lines("antigravity")[0]).toBe("Antigravity asks with Allow and Deny only: it has no Always allow.");
    expect(lines("antigravity")).toHaveLength(5);
  });

  it("covers each row of the table a kind can lack, in the table's order", () => {
    const all = cantLines("X-CLI", { kind: "acp", can: { ...CAN_NOTHING, chat: true, asks: true, models: true } });
    expect(all).toEqual([
      "X-CLI asks with Allow and Deny only: it has no Always allow.",
      "X-CLI's answer shows a message at a time, not as it is written.",
      "A message you send while X-CLI answers waits in the queue.",
      "X-CLI doesn't say how full its context is: the status bar leaves it out.",
      "X-CLI doesn't report your plan's limits to Hersir.",
      "X-CLI doesn't report what a run costs: Usage shows a dash.",
      "X-CLI takes no effort level.",
    ]);
  });

  it("each is one line of about 80 characters at most, with every kind's name and a usual account name, and no old words", () => {
    const names = [...Object.values(KIND_LABEL), "Claude Work", "my-agent", "Antigravity 2"];
    const everyWay = (Object.keys(RS) as CliKind[]).flatMap((k) => names.flatMap((n) => [
      ...cantLines(n, { kind: k, can: { ...CAN_NOTHING, chat: true } }),
      ...cantLines(n, { kind: k, can: canOf(k) }),
    ]));
    expect(everyWay.length).toBeGreaterThan(50);
    expect(everyWay.filter((t) => t.length > 80 || t.includes("\n"))).toEqual([]);
    expect(everyWay.filter((t) => FORBIDDEN.test(t))).toEqual([]);
  });

  it("Usage → Subscription and Settings say the same for a CLI that doesn't report its limits", () => {
    expect(noLimits("Grok Build")).toBe("Grok Build doesn't report your plan's limits to Hersir.");
    expect(cantRead({ name: "OpenCode" } as Parameters<typeof cantRead>[0])).toBe("OpenCode doesn't report your plan's limits to Hersir.");
  });

  it("the new words say no Inbox, New task, New chat or Gemini", () => {
    const words = [PLAIN_TEXT_ONLY, NOT_SIGNED_IN.join(" "), CHECK_AGAIN, ...OTHER_FORMS.map((f) => f.label), ...Object.values(LOGIN_WORDS).filter(Boolean)];
    expect(words.filter((t) => FORBIDDEN.test(t!))).toEqual([]);
  });
});
