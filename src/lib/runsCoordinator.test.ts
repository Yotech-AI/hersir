// HT-56 QA: the words that say who has a card's or a run's question. A project's Coordinator by name ("HT Coordinator")
// while it has it; the Chief, as before, for a project without a Coordinator (no name in the data).
import { describe, expect, it } from "vitest";
import { badgeOf, leadText, questionWith, withBadge, withText, withTitle } from "./runs";
import type { LeadAnswer, Run } from "../types";

const lead = (more: Partial<LeadAnswer>): LeadAnswer => ({ state: "asking", leadId: "lead", runId: "r-look", costUsdMicros: 0, ...more });
const asked = (l: LeadAnswer): Run => ({ id: "r1", agentId: "a1", agentName: "Backend Agent", taskId: "t1", trigger: "manual", status: "succeeded",
  outcome: "needs_decision", createdAt: 1, costUsdMicros: 0, inputTokens: 0, outputTokens: 0, logPath: "/r.jsonl", lead: l } as Run);

describe("who has the question (HT-56)", () => {
  it("names HT Coordinator, and the Chief without a Coordinator", () => {
    expect(questionWith("HT Coordinator")).toBe("HT Coordinator");
    for (const none of [null, undefined, ""]) expect(questionWith(none)).toBe("the Chief");
    expect(withText("HT Coordinator")).toBe("With HT Coordinator");
    expect(withText(null)).toBe("With the Chief");
    expect(withTitle("HT Coordinator")).toBe("HT Coordinator answers it, or asks you in the chat");
    expect(withTitle(null)).toBe("The Chief answers it, or asks you in the chat");
  });
  it("the board's and the list's badge: Coordinator, 'Its question is with HT Coordinator'; else Chief as before", () => {
    expect(withBadge("HT Coordinator")).toEqual({ text: "Coordinator", title: "Its question is with HT Coordinator" });
    expect(withBadge(null)).toEqual({ text: "Chief", title: "Its question is with the Chief" });
    expect(withBadge(undefined)).toEqual({ text: "Chief", title: "Its question is with the Chief" });
  });
});

describe("a run's question in a few words (leadText, badgeOf)", () => {
  const ht = (more: Partial<LeadAnswer>) => lead({ coordinator: "HT Coordinator", ...more });
  it("names HT Coordinator in every state", () => {
    expect(leadText(ht({ state: "asking" }))).toBe("With HT Coordinator");
    expect(leadText(ht({ state: "answering" }))).toBe("HT Coordinator answered; the agent carries on");
    expect(leadText(ht({ state: "answered" }))).toBe("HT Coordinator answered");
    expect(leadText(ht({ state: "escalated", reason: "the client pays per export" }))).toBe("HT Coordinator escalated to you: the client pays per export");
    expect(leadText(ht({ state: "escalated" }))).toBe("HT Coordinator escalated to you");
    expect(leadText(ht({ state: "dropped" }))).toBe("HT Coordinator stopped: the card moved on first");
  });
  it("keeps the Chief's words where the Chief has it", () => {
    expect(leadText(lead({ state: "asking" }))).toBe("With the Chief");
    expect(leadText(lead({ state: "answering" }))).toBe("Chief answered; the agent carries on");
    expect(leadText(lead({ state: "answered" }))).toBe("Chief answered");
    expect(leadText(lead({ state: "escalated", reason: "money" }))).toBe("Chief escalated to you: money");
    expect(leadText(lead({ state: "dropped" }))).toBe("The Chief stopped: the card moved on first");
    expect(leadText(lead({ state: "limit" }))).toBe("Went to you: the Chief's limit for this card");
  });
  it("the run's badge: With HT Coordinator (teal) and HT Coordinator answered; the Chief's as before", () => {
    expect(badgeOf(asked(ht({ state: "asking" })))).toEqual({ cls: "live", text: "With HT Coordinator" });
    expect(badgeOf(asked(ht({ state: "answering" })))).toEqual({ cls: "live", text: "With HT Coordinator" });
    expect(badgeOf(asked(ht({ state: "answered" })))).toEqual({ cls: "ok", text: "HT Coordinator answered" });
    expect(badgeOf(asked(lead({ state: "asking" })))).toEqual({ cls: "live", text: "With the Chief" });
    expect(badgeOf(asked(lead({ state: "answered" })))).toEqual({ cls: "ok", text: "Chief answered" });
  });
});
