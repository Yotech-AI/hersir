// HT-42 QA (Figma hersir-slim, frame 23 Board): what a board card and a column head show, in words (lib/boardCard.ts), and
// a waiting card's quiet line (lib/buildsOn.ts waitsLine).
import { describe, expect, it } from "vitest";
import type { Member } from "../types";
import { agentBadge, dotKind, isMustHave, pullRef, runWords, workDot } from "./boardCard";
import { waitsLine } from "./buildsOn";

const member = (actorId: string, name: string, roleKey: string, kind = "agent"): Member => ({ actorId, name, kind, roleKey, handle: actorId,
  status: "active", isLead: false, allowedTools: [], chatEnabled: false }) as Member;
const members = [member("fe", "Frontend Agent", "frontend"), member("be", "Backend Agent", "backend"), member("qa", "QA Agent", "qa"),
  member("own", "Research Agent", "researcher"), member("you", "Jeffrey Sevinga", "member", "person")];

describe("a column head's dot by the column's kind (HT-42)", () => {
  it("is a ring for Backlog and To do, accent for In progress, violet Testing, success Review, a needs ring Deploy, filled Done", () => {
    expect(["backlog", "ready", "in_progress", "testing", "review", "deploy", "done", "cancelled"].map(dotKind))
      .toEqual(["ring", "ring", "work", "testing", "review", "deploy", "done", "done"]);
  });

  it("is a ring for a kind it doesn't know", () => {
    expect(dotKind("something_new")).toBe("ring");
  });
});

describe("the agent's two letters on a card's top line (HT-42)", () => {
  it("are the role of the agent working on it now, before its assignee's: FE, BE, QA", () => {
    expect(agentBadge({ assigneeId: "be", assigneeName: "Backend Agent" }, members, "qa")).toBe("QA");
    expect(agentBadge({ assigneeId: "fe", assigneeName: "Frontend Agent" }, members)).toBe("FE");
    expect(agentBadge({ assigneeId: "be", assigneeName: "Backend Agent" }, members)).toBe("BE");
  });

  it("are a person's initials, and an agent's own initials when its role has no two letters", () => {
    expect(agentBadge({ assigneeId: "you", assigneeName: "Jeffrey Sevinga" }, members)).toBe("JS");
    expect(agentBadge({ assigneeId: "own", assigneeName: "Research Agent" }, members)).toBe("RA");
  });

  it("fall back on the assignee's name when the team doesn't know it, and are none with nobody on the card", () => {
    expect(agentBadge({ assigneeId: "gone", assigneeName: "Kees" }, members)).toBe("KE");
    expect(agentBadge({ assigneeId: null, assigneeName: null }, members)).toBeNull();
    expect(agentBadge({ assigneeId: null, assigneeName: null }, undefined)).toBeNull();
  });

  it("are none for a run by an agent the team doesn't know, not the assignee's", () => {
    expect(agentBadge({ assigneeId: null, assigneeName: "Kees" }, members, "gone")).toBeNull();
  });
});

describe("a running card's run in words (HT-42)", () => {
  const now = 1_000_000_000;

  it("has the CLI's letter, the model and its minutes", () => {
    expect(runWords({ cliKind: "claude_code", model: "claude-opus-5-5", sinceMs: now - 10 * 60_000 }, now)).toEqual({ cli: "C", text: "Opus 5.5 · 10 min" });
    expect(runWords({ cliKind: "codex", model: "gpt-5.5", sinceMs: now - 2 * 3_600_000 }, now)).toEqual({ cli: "X", text: "gpt-5.5 · 2 h" });
  });

  it("leaves out what it doesn't know", () => {
    expect(runWords({ cliKind: null, cliName: null, model: null, sinceMs: now - 60_000 }, now)).toEqual({ cli: null, text: "1 min" });
    expect(runWords({ cliKind: "gemini", model: null, sinceMs: null }, now)).toEqual({ cli: "G", text: "" });
    expect(runWords({ cliName: "work account", model: "sonnet", sinceMs: null }, now)).toEqual({ cli: "W", text: "Sonnet" });
  });
});

describe("the quiet line's words (HT-42)", () => {
  it("names a pull request by its number, and nothing without one", () => {
    expect(pullRef("https://github.com/acme/web/pull/212")).toBe("#212");
    expect(pullRef("https://bitbucket.org/acme/web/pull-requests/7")).toBe("#7");
    expect(pullRef("https://github.com/acme/web")).toBe("");
    expect(pullRef(null)).toBe("");
    expect(pullRef(undefined)).toBe("");
  });

  it("knows Must have, whatever its case and spaces", () => {
    expect(isMustHave("Must have")).toBe(true);
    expect(isMustHave(" must HAVE ")).toBe(true);
    expect(isMustHave("Could have")).toBe(false);
  });

  it("says 'after …' with every card a waiting card builds on, and nothing once it's settled", () => {
    expect(waitsLine({ waitsFor: ["WEB-52", "WEB-54"], stateCategory: "ready" })).toBe("after WEB-52, WEB-54");
    expect(waitsLine({ waitsFor: ["WEB-52"], stateCategory: "in_progress" })).toBe("after WEB-52");
    expect(waitsLine({ waitsFor: [], stateCategory: "ready" })).toBeNull();
    expect(waitsLine({ waitsFor: undefined, stateCategory: "ready" })).toBeNull();
    expect(waitsLine({ waitsFor: ["WEB-52"], stateCategory: "done" })).toBeNull();
    expect(waitsLine({ waitsFor: ["WEB-52"], stateCategory: "cancelled" })).toBeNull();
  });
});

// HT-74 QA: the dot after a card's id on the board and in the List view: green while an agent works on the card, orange
// while it is on hold, green when both, none when neither. Its label is its tooltip and the screen reader's words.
describe("the dot after a card's id (HT-74)", () => {
  it("is green while an agent works on the card: '<agent> is working'", () => {
    expect(workDot({ hold: null, holdReason: null }, "Frontend Agent")).toEqual({ kind: "live", label: "Frontend Agent is working" });
    expect(workDot({}, "An agent")).toEqual({ kind: "live", label: "An agent is working" });
  });

  it("is orange while the card is on hold, with its reason", () => {
    expect(workDot({ hold: "needs_decision", holdReason: "CSV or JSON?" }, undefined)).toEqual({ kind: "hold", label: "On hold: CSV or JSON?" });
    expect(workDot({ hold: "blocked", holdReason: "  The API key is missing  " }, null)).toEqual({ kind: "hold", label: "On hold: The API key is missing" });
  });

  it("says the hold's kind in words without a reason, as StatusIcon writes it", () => {
    expect(workDot({ hold: "needs_decision", holdReason: null }, undefined)).toEqual({ kind: "hold", label: "On hold: needs decision" });
    expect(workDot({ hold: "blocked" }, undefined)).toEqual({ kind: "hold", label: "On hold: blocked" });
    expect(workDot({ hold: "needs_decision", holdReason: "   " }, undefined)).toEqual({ kind: "hold", label: "On hold: needs decision" });
  });

  it("is green when an agent works on a held card", () => {
    expect(workDot({ hold: "needs_decision", holdReason: "CSV or JSON?" }, "QA Agent")).toEqual({ kind: "live", label: "QA Agent is working" });
  });

  it("is none on a held card whose question is with the Chief, and green while an agent works on it (GA-70)", () => {
    expect(workDot({ hold: "needs_decision", holdReason: "Which database?", withLead: true }, undefined)).toBeNull();
    expect(workDot({ hold: "question", holdReason: null, withLead: true }, null)).toBeNull();
    expect(workDot({ hold: "needs_decision", holdReason: "Which database?", withLead: true }, "Frontend Agent"))
      .toEqual({ kind: "live", label: "Frontend Agent is working" });
    // withLead false (or not set) is an ordinary hold: orange
    expect(workDot({ hold: "needs_decision", holdReason: "Which database?", withLead: false }, undefined))
      .toEqual({ kind: "hold", label: "On hold: Which database?" });
  });

  it("is none when nobody works on the card and it isn't held", () => {
    expect(workDot({ hold: null, holdReason: null }, undefined)).toBeNull();
    expect(workDot({}, null)).toBeNull();
    expect(workDot({ hold: null, holdReason: "an old reason" }, "")).toBeNull();
  });
});
