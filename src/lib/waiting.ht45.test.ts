// HT-45 QA: what the main chat's next message answers (answeringItem). Answer under Waiting for you opens the main chat at
// #/chat?item=<id>: for what the Chief asked in this chat, that item as before (HT-7); for what a project's Coordinator asked
// in its own thread (waitingItems leaves it out, waiting() lists it with its project), an item marked `coordinator`, so the
// next message goes as its answer and the Coordinator's thread gets it. A held call, a card's entry, an item that no longer
// waits and one the Chief asked in another chat are answered by no message. fromCoordinator tells a ready answer on a block
// for a Coordinator's question from one for the Chief's.
import { describe, expect, it } from "vitest";
import { answeringItem, fromCoordinator } from "./waiting";
import type { ChatItem, Waiting } from "../types";

const chief = (o: Partial<ChatItem> = {}): ChatItem => ({ id: "m1", threadId: "c1", bodyMd: "Which format?", createdAt: 5, kind: "question", title: "CSV or JSON?",
  taskIds: ["t1"], tasks: ["KADE-1"], answers: ["CSV"], waiting: true, answer: null, closed: null, recommended: null, ...o });
const asks = (o: Partial<Waiting> = {}): Waiting => ({ id: "q1", kind: "question", project: { id: "p-ht", name: "Hersir trimmed" },
  card: { id: "HT-1", title: "Export" }, title: "HT's Coordinator asks", text: "Which columns should the export have?", since: 42,
  links: [{ card: { id: "HT-1", title: "Export" }, pullRequest: null }], ...o });

describe("what the main chat's next message answers", () => {
  it("a Coordinator's question that Waiting for you lists: answered in the chat you write in, marked as the Coordinator's", () => {
    expect(answeringItem("q1", "c1", [], [asks()])).toEqual({ id: "q1", threadId: "c1", kind: "question", title: "HT's Coordinator asks",
      taskIds: [], tasks: ["HT-1"], answers: [], waiting: true, bodyMd: "Which columns should the export have?", createdAt: 42,
      // HT-81: it waits, so no answer and not closed; no ready answer recommended
      answer: null, closed: null, recommended: null, coordinator: true });
    // HT-81: the ready answer its entry marks as recommended
    expect(answeringItem("q1", "c1", [], [asks({ answers: ["CSV", "JSON"], recommended: 2 })])?.recommended).toBe(2);
    // its ready answers, when it has them, are the bar's
    expect(answeringItem("q1", "c1", [], [asks({ answers: ["CSV", "JSON"] })])?.answers).toEqual(["CSV", "JSON"]);
    // one about no card, and one without text
    expect(answeringItem("q1", "c1", [], [asks({ card: undefined, text: undefined })])).toMatchObject({ tasks: [], bodyMd: "", coordinator: true });
    // an approval it asks for stays an approval
    expect(answeringItem("q1", "c1", [], [asks({ kind: "approval", title: "HT's Coordinator asks your OK" })])?.kind).toBe("approval");
  });

  it("what the Chief asked in this chat is itself, not a Coordinator's; asked in another chat, this one doesn't answer it", () => {
    const own = chief();
    expect(answeringItem("m1", "c1", [own], [asks({ id: "m1", title: "The Chief asks" })])).toBe(own);
    expect(answeringItem("m1", "c1", [own], [])?.coordinator).toBeUndefined();
    expect(answeringItem("m1", "c2", [own], [asks({ id: "m1" })])).toBeNull();
  });

  it("nothing for a held call, a card's entry, an item that no longer waits, no item, or while what the Chief asked isn't known", () => {
    expect(answeringItem("call:p1", "c1", [], [asks({ id: "call:p1", kind: "approval", title: "HT's Coordinator waits for your OK" })])).toBeNull();
    expect(answeringItem("hold:t1", "c1", [], [asks({ id: "hold:t1", kind: "hold" })])).toBeNull();
    expect(answeringItem("q1", "c1", [], [])).toBeNull();
    expect(answeringItem("q1", "c1", [], null)).toBeNull();
    expect(answeringItem(undefined, "c1", [], [asks()])).toBeNull();
    expect(answeringItem("q1", null, [], [asks()])).toBeNull();
    expect(answeringItem("q1", "c1", null, [asks()])).toBeNull();
  });
});

describe("whose question a ready answer under Waiting for you answers", () => {
  it("a Coordinator's: one the Chief didn't ask; not known yet counts as the Chief's", () => {
    expect(fromCoordinator("q1", [chief()])).toBe(true);
    expect(fromCoordinator("q1", [])).toBe(true);
    expect(fromCoordinator("m1", [chief()])).toBe(false);
    expect(fromCoordinator("q1", null)).toBe(false);
  });
});
