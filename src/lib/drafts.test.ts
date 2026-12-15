// HT-85 QA: a chat text box's draft (lib/drafts.ts), the contract HT-71 and HT-78 build on word for word: readDraft, saveDraft
// and clearDraft by a box's key; a draft is { text, files, pasted, at }, with `pasted` the files in `files` that were pasted
// from the clipboard. Drafts are kept in memory and in localStorage under hersir.chat.drafts, one entry per key; saving a
// draft with no text and no files clears it; a broken stored value reads as no draft. A restart is resetDrafts(): the
// module's memory goes, localStorage stays (GA-248 keeps the page's localStorage over a restart).
import { beforeEach, describe, expect, it, vi } from "vitest";
import { clearDraft, DRAFTS_KEY, onDraftCleared, readDraft, resetDrafts, saveDraft, savedThisRun, type Draft } from "./drafts";

const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v); },
  removeItem: (k: string) => { store.delete(k); },
});
/** What localStorage keeps under hersir.chat.drafts, parsed; null when there is no such key. */
const kept = (): Record<string, Draft> | null => (store.has(DRAFTS_KEY) ? JSON.parse(store.get(DRAFTS_KEY)!) : null);

const SHOT = "/home/me/.local/share/hersir/pasted/019a-1/pasted-image-2026-12-15_10-02-03.png";
const SPEC = "/home/me/Downloads/spec.pdf";

beforeEach(() => {
  store.clear();
  resetDrafts();
});

describe("the contract (HT-71 and HT-78 build on it)", () => {
  it("is kept under hersir.chat.drafts", () => {
    expect(DRAFTS_KEY).toBe("hersir.chat.drafts");
  });

  it("save, then read: the text, the files and which were pasted, with when it was saved", () => {
    const before = Date.now();
    saveDraft("c1", { text: "Look at these", files: [SPEC, SHOT], pasted: [SHOT] });
    const d = readDraft("c1")!;
    expect(d).toEqual({ text: "Look at these", files: [SPEC, SHOT], pasted: [SHOT], at: d.at });
    expect(d.at).toBeGreaterThanOrEqual(before);
    expect(d.at).toBeLessThanOrEqual(Date.now());
  });

  it("a key with no draft reads as null", () => {
    expect(readDraft("c1")).toBeNull();
    expect(readDraft("board")).toBeNull();
  });

  it("clear: the draft is gone, from memory and from localStorage", () => {
    saveDraft("c1", { text: "x", files: [], pasted: [] });
    expect(kept()).not.toBeNull();
    clearDraft("c1");
    expect(readDraft("c1")).toBeNull();
    expect(kept()).toBeNull();
    resetDrafts();
    expect(readDraft("c1")).toBeNull();
  });

  it("clearing a key with no draft changes nothing", () => {
    saveDraft("c2", { text: "stays", files: [], pasted: [] });
    clearDraft("c1");
    expect(readDraft("c2")?.text).toBe("stays");
  });

  it("saving a draft with no text and no files clears it", () => {
    saveDraft("c1", { text: "typed", files: [SPEC], pasted: [] });
    saveDraft("c1", { text: "", files: [], pasted: [] });
    expect(readDraft("c1")).toBeNull();
    expect(kept()).toBeNull();
    // and an empty one never makes an entry
    saveDraft("c3", { text: "", files: [], pasted: [SHOT] });
    expect(readDraft("c3")).toBeNull();
    expect(kept()).toBeNull();
  });

  it("only files, or only text, is a draft", () => {
    saveDraft("files", { text: "", files: [SHOT], pasted: [SHOT] });
    saveDraft("text", { text: "only words", files: [], pasted: [] });
    expect(readDraft("files")).toMatchObject({ text: "", files: [SHOT], pasted: [SHOT] });
    expect(readDraft("text")).toMatchObject({ text: "only words", files: [], pasted: [] });
  });

  it("two keys don't mix: each keeps its own, and clearing one leaves the other", () => {
    saveDraft("c1", { text: "for the Chief", files: [SPEC], pasted: [] });
    saveDraft("new:pc", { text: "for PC's Chief", files: [SHOT], pasted: [SHOT] });
    saveDraft("board", { text: "for the board", files: [], pasted: [] });
    expect(readDraft("c1")).toMatchObject({ text: "for the Chief", files: [SPEC], pasted: [] });
    expect(readDraft("new:pc")).toMatchObject({ text: "for PC's Chief", files: [SHOT], pasted: [SHOT] });
    expect(readDraft("board")).toMatchObject({ text: "for the board", files: [], pasted: [] });
    clearDraft("new:pc");
    expect(readDraft("new:pc")).toBeNull();
    expect(readDraft("c1")?.text).toBe("for the Chief");
    expect(readDraft("board")?.text).toBe("for the board");
  });

  it("localStorage keeps one entry per key under hersir.chat.drafts", () => {
    saveDraft("c1", { text: "a", files: [], pasted: [] });
    saveDraft("new:this", { text: "b", files: [SPEC], pasted: [] });
    saveDraft("c1", { text: "a, more", files: [], pasted: [] });
    expect([...store.keys()]).toEqual([DRAFTS_KEY]);
    expect(Object.keys(kept()!).sort()).toEqual(["c1", "new:this"]);
    expect(kept()!.c1).toMatchObject({ text: "a, more", files: [], pasted: [] });
    expect(kept()!["new:this"]).toMatchObject({ text: "b", files: [SPEC], pasted: [] });
  });

  it("pasted lists only files of the draft; a file added twice is kept once", () => {
    saveDraft("c1", { text: "", files: [SHOT, SPEC, SHOT], pasted: [SHOT, "/gone/pasted.png", SHOT] });
    expect(readDraft("c1")).toMatchObject({ files: [SHOT, SPEC], pasted: [SHOT] });
  });

  it("what readDraft answers is a copy: changing it doesn't change the draft", () => {
    saveDraft("c1", { text: "x", files: [SPEC], pasted: [] });
    const d = readDraft("c1")!;
    d.files.push(SHOT);
    d.pasted.push(SHOT);
    expect(readDraft("c1")).toMatchObject({ files: [SPEC], pasted: [] });
  });
});

describe("after a restart (memory gone, localStorage kept)", () => {
  it("each draft comes back as it was saved", () => {
    saveDraft("c1", { text: "line one\nline two", files: [SPEC, SHOT], pasted: [SHOT] });
    saveDraft("new:pc", { text: "", files: ["remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/spec.pdf"], pasted: [] });
    const at = readDraft("c1")!.at;
    resetDrafts();
    expect(readDraft("c1")).toEqual({ text: "line one\nline two", files: [SPEC, SHOT], pasted: [SHOT], at });
    expect(readDraft("new:pc")).toMatchObject({ files: ["remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/spec.pdf"] });
  });

  it("savedThisRun tells a draft of this run from one kept from before the restart", () => {
    saveDraft("c1", { text: "x", files: [], pasted: [] });
    expect(savedThisRun("c1")).toBe(true);
    expect(savedThisRun("c2")).toBe(false);
    resetDrafts();
    expect(savedThisRun("c1")).toBe(false);
    clearDraft("c2");
    expect(savedThisRun("c2")).toBe(true);
  });

  it("a broken stored value reads as no draft", () => {
    for (const broken of ["{not json", "null", "[]", "42", '"text"', '{"c1": null}', '{"c1": "typed"}', '{"c1": {"files": []}}',
      '{"c1": {"text": 5, "files": []}}', '{"c1": {"text": "x", "files": "a.pdf"}}', '{"c1": {"text": "x", "files": [1]}}', '{"c1": {"text": "", "files": []}}']) {
      store.set(DRAFTS_KEY, broken);
      resetDrafts();
      expect(readDraft("c1"), broken).toBeNull();
    }
  });

  it("one broken entry doesn't lose the others; a broken pasted list reads as none pasted", () => {
    store.set(DRAFTS_KEY, JSON.stringify({ c1: { text: 7 }, c2: { text: "kept", files: [SPEC], pasted: "x", at: 5 }, c3: { text: "no time", files: [] } }));
    resetDrafts();
    expect(readDraft("c1")).toBeNull();
    expect(readDraft("c2")).toEqual({ text: "kept", files: [SPEC], pasted: [], at: 5 });
    expect(readDraft("c3")).toEqual({ text: "no time", files: [], pasted: [], at: 0 });
  });

  it("a save after a broken value writes a good one", () => {
    store.set(DRAFTS_KEY, "{not json");
    resetDrafts();
    saveDraft("c1", { text: "fresh", files: [], pasted: [] });
    expect(kept()).toMatchObject({ c1: { text: "fresh", files: [], pasted: [] } });
  });
});

describe("without localStorage (private mode, a full store)", () => {
  it("drafts still work in memory, and nothing throws", () => {
    vi.stubGlobal("localStorage", {
      getItem: () => { throw new Error("denied"); },
      setItem: () => { throw new Error("full"); },
      removeItem: () => { throw new Error("denied"); },
    });
    try {
      resetDrafts();
      expect(readDraft("c1")).toBeNull();
      saveDraft("c1", { text: "in memory", files: [], pasted: [] });
      expect(readDraft("c1")?.text).toBe("in memory");
      clearDraft("c1");
      expect(readDraft("c1")).toBeNull();
    } finally {
      vi.stubGlobal("localStorage", {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => { store.set(k, v); },
        removeItem: (k: string) => { store.delete(k); },
      });
    }
  });
});

// HT-85 QA (fix round): a send that worked clears its box's draft by key, also after the box went; a box drawn for that key
// (drawn again before the send was done) is told, and empties.
describe("onDraftCleared: the box of a key is told when its draft is cleared", () => {
  it("clearDraft tells every box of that key, and no box of another key", () => {
    const told: string[] = [];
    const stops = [
      onDraftCleared("c1", () => told.push("c1 a")),
      onDraftCleared("c1", () => told.push("c1 b")),
      onDraftCleared("c2", () => told.push("c2")),
    ];
    saveDraft("c1", { text: "sent", files: [SPEC], pasted: [] });
    clearDraft("c1");
    expect(told).toEqual(["c1 a", "c1 b"]);
    expect(readDraft("c1")).toBeNull();
    for (const stop of stops) stop();
  });

  it("is told also when there was no draft to clear (the box holds what wasn't saved yet)", () => {
    const told: string[] = [];
    const stop = onDraftCleared("c1", () => told.push("c1"));
    clearDraft("c1");
    expect(told).toEqual(["c1"]);
    stop();
  });

  it("saving an empty draft clears it without telling the box (the box emptied itself)", () => {
    const told: string[] = [];
    const stop = onDraftCleared("c1", () => told.push("c1"));
    saveDraft("c1", { text: "typed", files: [], pasted: [] });
    saveDraft("c1", { text: "", files: [], pasted: [] });
    expect(readDraft("c1")).toBeNull();
    expect(told).toEqual([]);
    stop();
  });

  it("what it gives stops it: a box that went is not told, the others still are", () => {
    const told: string[] = [];
    const stopA = onDraftCleared("c1", () => told.push("a"));
    const stopB = onDraftCleared("c1", () => told.push("b"));
    stopA();
    clearDraft("c1");
    expect(told).toEqual(["b"]);
    stopB();
    stopB();
    clearDraft("c1");
    expect(told).toEqual(["b"]);
  });

  it("a box that stops while it is told doesn't keep another box of the key from being told", () => {
    const told: string[] = [];
    let stopB: () => void = () => {};
    const stopA = onDraftCleared("c1", () => { told.push("a"); stopB(); });
    stopB = onDraftCleared("c1", () => told.push("b"));
    clearDraft("c1");
    expect(told).toEqual(["a", "b"]);
    stopA();
  });
});
