// HT-13 QA: the labels of the Chief's chats and of what it asks moved from lib/inbox.ts (gone with the Inbox) to
// lib/chatLabels.ts, unchanged: Earlier chats (ChatArchive) and the chat's own blocks (Answering, ChatMessage) use them.
// These are lib/inbox.test.ts' and lib/inboxPending.test.ts' tests of them (GA-102, HT-7). The Inbox's count, its list of
// waiting chats, needsYou and asksToRun went with it: what waits for you is waiting() now (src-tauri/src/waiting.rs, HT-12).
import { describe, expect, it } from "vitest";
import * as labels from "./chatLabels";
import { askLabel, chatLabel, chatLabelTitle, chatWaits, hasPending } from "./chatLabels";

const chat = (o: Partial<{ kind: string | null; waiting: boolean; pendingActions: number }>) => ({ kind: null, waiting: false, ...o });

describe("what the Chief asks in the main chat (HT-7)", () => {
  it("is a Question or an Approval", () => {
    expect([askLabel({ kind: "question" }), askLabel({ kind: "approval" })]).toEqual(["Question", "Approval"]);
  });
});

describe("chatLabel (Earlier chats)", () => {
  it("says Question or Approval while the chat waits for you, Chief after, nothing for your own chats", () => {
    expect(chatLabel(chat({ kind: "question", waiting: true }))).toBe("Question");
    expect(chatLabel(chat({ kind: "approval", waiting: true }))).toBe("Approval");
    expect(chatLabel(chat({ kind: "approval", waiting: false }))).toBe("Chief");
    expect(chatLabel(chat({ kind: "question", waiting: false }))).toBe("Chief");
    expect(chatLabel(chat({}))).toBeNull();
  });
});

describe("chats with calls that wait for your approval (GA-102)", () => {
  it("wait for you, your own chats too, until each call was approved or discarded", () => {
    expect(hasPending(chat({ pendingActions: 1 }))).toBe(true);
    expect(hasPending(chat({ pendingActions: 0 }))).toBe(false);
    expect(hasPending(chat({}))).toBe(false);
    expect(chatWaits(chat({ pendingActions: 2 }))).toBe(true);
    expect(chatWaits(chat({ kind: "approval", waiting: false, pendingActions: 1 }))).toBe(true);
    expect(chatWaits(chat({}))).toBe(false);
    expect(chatWaits(chat({ kind: "question", waiting: true }))).toBe(true);
    expect(chatWaits(chat({ kind: "question", waiting: false }))).toBe(false);
  });

  it("are labelled Approval, and the label says how many calls wait", () => {
    expect(chatLabel(chat({ pendingActions: 1 }))).toBe("Approval");
    expect(chatLabel(chat({ kind: "question", waiting: true, pendingActions: 1 }))).toBe("Approval");
    expect(chatLabelTitle(chat({ pendingActions: 1 }))).toBe("A call of the Chief's waits for your approval here");
    expect(chatLabelTitle(chat({ pendingActions: 3 }))).toBe("3 calls of the Chief's wait for your approval here");
    expect(chatLabelTitle(chat({ kind: "question", waiting: true }))).toBe("The Chief asks you this");
    expect(chatLabelTitle(chat({ kind: "question", waiting: false }))).toBe("The Chief started this chat");
  });
});

describe("the module (HT-13)", () => {
  it("holds only the labels: no Inbox count and no Inbox list", () => {
    expect(Object.keys(labels).sort()).toEqual(["askLabel", "chatLabel", "chatLabelTitle", "chatWaits", "hasPending"]);
  });
});
