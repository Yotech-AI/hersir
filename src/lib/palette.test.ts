import { afterEach, describe, expect, it, vi } from "vitest";
import { enterSays, hitSections, itemSections, markParts, openSearch, scopeChip, SCOPES, SEARCH_EVENT, searchedLine, searchItems, UNDER_EVERYTHING,
  whenLabel, type PaletteItem, type Row } from "./palette";
import type { SearchGroup, SearchMatch, SearchResults } from "../types";

const items: PaletteItem[] = [
  { kind: "task", id: "1", label: "Export invoices as CSV", hint: "KADE-41" },
  { kind: "task", id: "2", label: "Café menu translations", hint: "HAV-3" },
  { kind: "project", id: "3", label: "Kade portal", hint: "2026-011" },
  { kind: "client", id: "4", label: "Kade Logistics B.V.", hint: "Amsterdam" },
];

describe("searchItems", () => {
  it("matches label or hint, case- and accent-insensitive, every word", () => {
    expect(searchItems("kade", items).map((i) => i.id)).toEqual(["3", "4", "1"]);
    expect(searchItems("cafe", items).map((i) => i.id)).toEqual(["2"]);
    expect(searchItems("kade 41", items).map((i) => i.id)).toEqual(["1"]);
  });
  it("returns the first items for an empty query, capped", () => {
    expect(searchItems("", items, 2)).toHaveLength(2);
  });
});

// ---- HT-28 QA: the search's pure helpers (lib/palette; components/CommandPalette.tsx draws them) ----

const msgHit = (n: number, o: Partial<Extract<SearchMatch, { kind: "message" }>> = {}): SearchMatch => ({ kind: "message", id: `m${n}`, threadId: "main",
  threadTitle: "Chat with the Chief", earlier: false, role: "user", authorName: "You", createdAt: 0, snippet: `the webhook ${n}`, ranges: [[4, 11]], ...o });
const cardHit = (n: number): SearchMatch => ({ kind: "card", id: `t${n}`, identifier: `KADE-${n}`, title: `Webhook ${n}`, column: "To do", category: "unstarted",
  projectId: "p1", updatedAt: 0, snippet: `Webhook ${n}`, ranges: [[0, 7]] });
const prHit: SearchMatch = { kind: "pull_request", taskId: "t1", identifier: "KADE-1", title: "Webhooks", number: 418, state: "merged", url: "https://x/418",
  branch: "b", projectId: "p1", updatedAt: 0, snippet: "Webhooks", ranges: [[0, 7]] };
const fileOn = (o: Partial<Extract<SearchMatch, { kind: "file" }>>): SearchMatch => ({ kind: "file", id: "f1", name: "webhook.png", mime: "image/png", sizeBytes: 1,
  createdAt: 0, ownerType: "chat_message", messageId: "m1", threadId: "main", earlier: false, taskId: null, identifier: null, snippet: "webhook.png",
  ranges: [[0, 7]], ...o });
const group = (scope: SearchGroup["scope"], hits: SearchMatch[], total = hits.length): SearchGroup => ({ scope, total, hits });
const results = (groups: SearchGroup[]): SearchResults => ({ query: "webhook", scope: "all", projectId: null, groups,
  counts: { messages: 12, cards: 3, pullRequests: 1, files: 4 }, messagesSearched: 2318 });

describe("markParts: a snippet with its matches marked", () => {
  it("marks each range and keeps the text around them", () => {
    expect(markParts("the webhook is down", [[4, 11]])).toEqual([{ text: "the ", mark: false }, { text: "webhook", mark: true }, { text: " is down", mark: false }]);
    expect(markParts("webhook", [[0, 7]])).toEqual([{ text: "webhook", mark: true }]);
    expect(markParts("a b a", [[0, 1], [4, 5]])).toEqual([{ text: "a", mark: true }, { text: " b ", mark: false }, { text: "a", mark: true }]);
  });
  it("never loses text: no ranges, ranges out of order, overlapping, empty or past the end", () => {
    const join = (s: string, r: Parameters<typeof markParts>[1]) => markParts(s, r).map((p) => p.text).join("");
    for (const r of [null, undefined, [], [[5, 2]], [[4, 11], [2, 6]], [[8, 3], [0, 2]], [[3, 3]], [[10, 99]], [[99, 120]], [[-3, 2]]] as Parameters<typeof markParts>[1][]) {
      expect(join("the webhook", r), JSON.stringify(r)).toBe("the webhook");
    }
    expect(markParts("the webhook", [[4, 11], [6, 9]]).filter((p) => p.mark).map((p) => p.text)).toEqual(["webhook"]);
    expect(markParts("the webhook", [[4, 99]]).filter((p) => p.mark).map((p) => p.text)).toEqual(["webhook"]);
    expect(markParts("", [[0, 3]])).toEqual([{ text: "", mark: false }]);
  });
  it("counts as String.slice does, so a word after an emoji is marked right", () => {
    const s = "🙂 webhook";
    expect(markParts(s, [[s.indexOf("w"), s.length]]).find((p) => p.mark)!.text).toBe("webhook");
  });
});

describe("whenLabel: when a message was written", () => {
  const now = new Date(2026, 11, 14, 12, 0).getTime();
  it("says Today and Yesterday with the time, else the day, with the year when it is another year", () => {
    expect(whenLabel(new Date(2026, 11, 14, 9, 41).getTime(), now)).toBe("Today 09:41");
    expect(whenLabel(new Date(2026, 11, 13, 18, 2).getTime(), now)).toBe("Yesterday 18:02");
    expect(whenLabel(new Date(2026, 11, 3, 8, 0).getTime(), now)).toBe("3 Dec");
    expect(whenLabel(new Date(2025, 11, 3, 8, 0).getTime(), now)).toBe("3 Dec 2025");
  });
});

describe("scopeChip: the chips and their counts", () => {
  it("are Everything, Messages, Cards, Pull requests and Files, in that order; Everything without a count", () => {
    const counts = results([]).counts;
    expect(SCOPES.map((s) => scopeChip(s, counts))).toEqual([{ label: "Everything", count: null }, { label: "Messages", count: 12 },
      { label: "Cards", count: 3 }, { label: "Pull requests", count: 1 }, { label: "Files", count: 4 }]);
  });
  it("have no count before a search, and 0 for a count the host left out", () => {
    expect(SCOPES.map((s) => scopeChip(s, null).count)).toEqual([null, null, null, null, null]);
    expect(scopeChip("files", { messages: 1 } as SearchResults["counts"]).count).toBe(0);
  });
});

describe("hitSections: the groups of hits, as the search shows them", () => {
  const many = Array.from({ length: 12 }, (_, i) => msgHit(i));
  it("under Everything: each group under its heading, the first five, then a row that shows them all", () => {
    const s = hitSections(results([group("messages", many, 12), group("cards", [cardHit(1), cardHit(2)]), group("pull_requests", [prHit]),
      group("files", [fileOn({})])]), "all");
    expect(s.map((x) => x.title)).toEqual(["Messages", "Cards", "Pull requests", "Files"]);
    expect(UNDER_EVERYTHING).toBe(5);
    expect(s[0]!.rows).toHaveLength(6);
    expect(s[0]!.rows.slice(0, 5).map((r) => r.kind === "hit" && "id" in r.hit && r.hit.id)).toEqual(["m0", "m1", "m2", "m3", "m4"]);
    expect(s[0]!.rows[5]).toEqual({ kind: "more", scope: "messages", total: 12 });
    expect(s[1]!.rows.map((r) => r.kind)).toEqual(["hit", "hit"]);
  });
  it("in one scope: every hit the host gave, and no Show all row", () => {
    const s = hitSections({ ...results([group("messages", many, 40)]), scope: "messages" }, "messages");
    expect(s).toHaveLength(1);
    expect(s[0]!.rows).toHaveLength(12);
    expect(s[0]!.rows.every((r) => r.kind === "hit")).toBe(true);
  });
  it("leaves out empty groups, and is nothing for no answer or a partial one", () => {
    expect(hitSections(results([group("messages", []), group("cards", [cardHit(1)])]), "all").map((x) => x.title)).toEqual(["Cards"]);
    for (const r of [null, undefined, {} as SearchResults, { groups: null } as unknown as SearchResults, { groups: [{ scope: "cards" }] } as unknown as SearchResults]) {
      expect(hitSections(r, "all")).toEqual([]);
    }
  });
});

describe("itemSections: the projects, clients, Memory notes and actions found on the device", () => {
  it("are in sections in that order, without empty ones and without cards", () => {
    const s = itemSections([{ kind: "note", id: "n", label: "Webhook notes" }, { kind: "project", id: "p", label: "Kade" }, { kind: "task", id: "t", label: "Webhook" },
      { kind: "action", id: "chat", label: "Chat with the Chief" }]);
    expect(s.map((x) => [x.title, x.rows.length])).toEqual([["Projects", 1], ["Notes", 1], ["Go to", 1]]);
  });
});

describe("enterSays: what Enter does, at the foot", () => {
  it("shows a message in the chat, opens a card, and shows all of a group", () => {
    const hit = (h: SearchMatch): Row => ({ kind: "hit", hit: h });
    expect(enterSays(hit(msgHit(1)))).toBe("Enter shows it in the chat");
    expect(enterSays(hit(fileOn({})))).toBe("Enter shows it in the chat");
    expect(enterSays(hit(cardHit(1)))).toBe("Enter opens the card");
    expect(enterSays(hit(prHit))).toBe("Enter opens the card");
    expect(enterSays(hit(fileOn({ ownerType: "task", messageId: null, threadId: null, taskId: "t1", identifier: "KADE-1" })))).toBe("Enter opens the card");
    expect(enterSays({ kind: "more", scope: "pull_requests", total: 9 })).toBe("Enter shows all pull requests");
    expect(enterSays({ kind: "item", item: { kind: "project", id: "p", label: "Kade" } })).toBe("Enter opens it");
    expect(enterSays(undefined)).toBe("Enter opens it");
  });
});

describe("searchedLine and openSearch", () => {
  afterEach(() => { vi.unstubAllGlobals(); });
  it("says how many messages were searched, with thousands as the design has them", () => {
    expect(searchedLine(2318)).toBe("2,318 messages searched, also the ones not loaded");
    expect(searchedLine(1)).toBe("1 message searched, also the ones not loaded");
    expect(searchedLine(0)).toBe("0 messages searched, also the ones not loaded");
  });
  it("openSearch sends the event App opens the search on", () => {
    const sent: string[] = [];
    vi.stubGlobal("window", { dispatchEvent: (e: Event) => { sent.push(e.type); return true; } });
    openSearch();
    expect(sent).toEqual([SEARCH_EVENT]);
    expect(SEARCH_EVENT).toBe("hersir:search");
  });
});
