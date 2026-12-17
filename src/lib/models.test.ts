import { describe, expect, it } from "vitest";
import { EFFORTS, effortChoices, effortsFor, findModel, listsModels, modelHint } from "./models";
import { EFFORTS_BY_KIND } from "./clis";
import type { ModelOption } from "../types";

const all = ["low", "medium", "high", "xhigh", "max"];
const M: ModelOption[] = [
  { value: "default", resolvedModel: "claude-opus-5-5", displayName: "Default (recommended)", description: "Use the default model (currently Opus 5.5) · $4/$20 per Mtok", supportsEffort: true, effortLevels: all },
  { value: "opus", resolvedModel: "claude-opus-5-5", displayName: "Opus", description: "Opus 5.5 · Best for everyday, complex tasks · $4/$20 per Mtok", supportsEffort: true, effortLevels: all },
  { value: "sonnet", resolvedModel: "claude-sonnet-5-5", displayName: "Sonnet", description: "Sonnet 5.5 · Efficient for routine tasks · $2/$10 per Mtok", supportsEffort: true, effortLevels: all },
  { value: "haiku", resolvedModel: "claude-haiku-4-5-20251001", displayName: "Haiku", description: "Haiku 4.5 · Fastest for quick answers · $1/$5 per Mtok", supportsEffort: false, effortLevels: [] },
];

describe("findModel", () => {
  it("matches an alias or a full id, ignoring case; empty is Claude Code's default", () => {
    expect(findModel("opus", M)?.displayName).toBe("Opus");
    expect(findModel("Claude-Sonnet-5-5", M)?.value).toBe("sonnet");
    expect(findModel("", M)?.value).toBe("default");
    expect(findModel(null, M)?.value).toBe("default");
  });
  it("finds nothing for a name Claude Code doesn't offer", () => {
    expect(findModel("opus 5.5", M)).toBeUndefined();
    expect(findModel("sonnet 5.5", M)).toBeUndefined();
  });
});

describe("effortChoices", () => {
  it("are the model's own levels", () => {
    expect(effortChoices("opus", M)).toEqual(all);
    expect(effortChoices("haiku", M)).toEqual([]);
  });
  it("are all levels when the model or the list is unknown", () => {
    expect(effortChoices("something-new", M)).toEqual(EFFORTS);
    expect(effortChoices("opus", null)).toEqual(EFFORTS);
  });
});

describe("modelHint", () => {
  it("describes the chosen model, or says a saved name won't work", () => {
    expect(modelHint("sonnet", M)).toBe("Sonnet 5.5 · Efficient for routine tasks · $2/$10 per Mtok");
    expect(modelHint("opus 5.5", M)).toContain("Claude Code doesn't offer");
  });
});

// HT-102 QA: Codex's models and efforts come from its app server (model/list), each model with its own levels
describe("effortsFor and listsModels (HT-102)", () => {
  const CX: ModelOption[] = [
    { value: "gpt-5.5", resolvedModel: "gpt-5.5", displayName: "GPT-5.5", description: "Default", supportsEffort: true, effortLevels: ["low", "medium", "high", "xhigh", "max", "ultra"] },
    { value: "gpt-5.5-mini", resolvedModel: "gpt-5.5-mini", displayName: "GPT-5.5 mini", description: "Small", supportsEffort: true, effortLevels: ["low", "medium", "high"] },
  ];

  it("lists the models of Claude Code and Codex only", () => {
    expect(listsModels("claude_code")).toBe(true);
    expect(listsModels("codex")).toBe(true);
    for (const k of ["other", "acp", "opencode", "grok"] as const) expect(listsModels(k), k).toBe(false);
  });

  it("on Codex offers the picked model's own levels, its default model's for none or an unknown name", () => {
    expect(effortsFor("codex", "gpt-5.5-mini", CX)).toEqual(["low", "medium", "high"]);
    expect(effortsFor("codex", "gpt-5.5", CX)).toEqual(["low", "medium", "high", "xhigh", "max", "ultra"]);
    expect(effortsFor("codex", null, CX)).toEqual(CX[0].effortLevels);
    expect(effortsFor("codex", "no-such-model", CX)).toEqual(CX[0].effortLevels);
  });

  it("on Codex offers the levels its models take until the list is in, or when it couldn't be asked; never minimal", () => {
    expect(effortsFor("codex", "gpt-5.5", null)).toEqual(["low", "medium", "high", "xhigh", "max", "ultra"]);
    expect(effortsFor("codex", "gpt-5.5", [])).toEqual(EFFORTS_BY_KIND.codex);
    expect(EFFORTS_BY_KIND.codex).not.toContain("minimal");
  });

  it("on Claude Code is effortChoices, and on another kind its fixed list", () => {
    expect(effortsFor("claude_code", "haiku", M)).toEqual([]);
    expect(effortsFor("claude_code", "opus", null)).toEqual(EFFORTS);
    expect(effortsFor("other", "x", CX)).toEqual([]);
  });
});
