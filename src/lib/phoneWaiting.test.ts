// HT-152 QA (design/pwa-2/README.md, *The chat* 9; Figma Giz-AI W1 to W3): the words of Waiting for you on a phone
// (lib/phoneWaiting), its address (#/waiting/<id>, router) and where it sits among the phone's places (PhoneShell's
// placeOf). Pure: no rendering here (components/phone/PhoneWaiting.test.tsx draws it).
// - Under the title: "3 things on PC", "1 thing on PC", "Nothing waits for you on PC".
// - A row: who and which card ("The Chief asks · HT-129", "Frontend asks · HT-131", "Ready for your review · HT-128"), how
//   long ago ("5 min", "1 h"), and what it is as plain text (no Markdown marks; commands as written).
// - The list keeps the desktop's order: the oldest first, the newest at the bottom, the cards to review together.
// - W3: the line once answered says what was sent.
import { describe, expect, it, vi } from "vitest";
import type { Waiting } from "../types";

vi.mock("../api", () => ({}));
const lib = await import("./phoneWaiting");
const { href, parseHash } = await import("../router");
const { placeOf } = await import("../components/phone/PhoneShell");

const MIN = 60_000;
const NOW = 1_000 * MIN;
const w = (o: Partial<Waiting>): Waiting => ({ id: "x", kind: "question", title: "The Chief asks", since: NOW, links: [], ...o });
const chief = w({ id: "q1", kind: "question", title: "The Chief asks", card: { id: "HT-129", title: "Design the PWA" },
  text: "Deploy **HT-129** now, or wait for [QA](https://example.com/qa)?\n\nThe build is green.", since: NOW - 5 * MIN });
const frontend = w({ id: "permission:run-7:req-1", kind: "permission", title: "Frontend asks to run a command",
  card: { id: "HT-131", title: "The phone's blocks" }, commands: ["npm run build:web"], since: NOW - 60 * MIN });
const review = (id: string, card: string, since: number) =>
  w({ id, kind: "review", title: "billing has a card to review", card: { id: card, title: `The ${card} card` }, since });

describe("Waiting for you on a phone: the line under the title", () => {
  it("the count and the computer's name; one thing; nothing", () => {
    expect(lib.thingsOn(3, "PC")).toBe("3 things on PC");
    expect(lib.thingsOn(1, "PC")).toBe("1 thing on PC");
    expect(lib.thingsOn(0, "PC")).toBe("Nothing waits for you on PC");
    expect(lib.thingsOn(2, "  ")).toBe("2 things on your computer");
    expect(lib.thingsOn(2, null)).toBe("2 things on your computer");
  });
});

describe("Waiting for you on a phone: a row", () => {
  it("who and which card, as W1 draws them", () => {
    expect(lib.rowHead(chief)).toBe("The Chief asks · HT-129");
    expect(lib.rowHead(frontend)).toBe("Frontend asks · HT-131");
    expect(lib.rowHead(review("review:t1", "HT-128", NOW))).toBe("Ready for your review · HT-128");
    expect(lib.rowHead(w({ kind: "permission", title: "Backend asks to use Write" }))).toBe("Backend asks");
    // without a card: who alone
    expect(lib.rowHead(w({ title: "The Chief asks" }))).toBe("The Chief asks");
    // what is neither a question, a permission question nor a review keeps its own head
    expect(lib.rowHead(w({ kind: "hold", title: "shop-api has a card on hold", card: { id: "SHOP-4", title: "x" } }))).toBe("shop-api has a card on hold · SHOP-4");
  });

  it("how long ago, on the right: just now, minutes, hours", () => {
    expect(lib.rowAgo(NOW, NOW)).toBe("just now");
    expect(lib.rowAgo(NOW - 5 * MIN, NOW)).toBe("5 min");
    expect(lib.rowAgo(NOW - 60 * MIN, NOW)).toBe("1 h");
  });

  it("what it is, as plain text: the question without its Markdown marks, on one line", () => {
    expect(lib.rowText(chief)).toBe("Deploy HT-129 now, or wait for QA? The build is green.");
    expect(lib.plainLine("# Title\n- one\n- two\n> quoted `code` and ~~gone~~")).toBe("Title one two quoted code and gone");
    // underscores stay: they are in names
    expect(lib.plainLine("Use run_for_me in my_file")).toBe("Use run_for_me in my_file");
  });

  it("a permission question's command, as written, and where it runs", () => {
    expect(lib.rowText(frontend)).toBe("Run npm run build:web in HT-131's worktree?");
    expect(lib.rowText(w({ kind: "permission", commands: ["git  status"] }))).toBe("Run git status?");
    expect(lib.rowText(w({ kind: "permission", title: "Backend asks to use Write", text: "Write src/**a**.ts" }))).toBe("Write src/a.ts");
  });

  it("a card in Review: its title", () => {
    expect(lib.rowText(review("review:t1", "HT-128", NOW))).toBe("The HT-128 card");
  });
});

describe("Waiting for you on a phone: the list keeps the order the computer gives, as the desktop does", () => {
  it("each thing its own row in that order (the newest at the bottom), the cards to review together where the first of them is", () => {
    const list = [review("r1", "HT-1", 1), chief, review("r2", "HT-2", 2), frontend];
    expect(lib.listOrder(list).map((x) => x.id)).toEqual(["r1", "r2", "q1", "permission:run-7:req-1"]);
    // nothing dropped, nothing added
    expect(lib.listOrder([])).toEqual([]);
  });
});

describe("Waiting for you on a phone: one thing open, and answered (W2, W3)", () => {
  it("the first line of one thing open: its card and when it was asked", () => {
    expect(lib.askedLine("HT-129", NOW - 5 * MIN, NOW)).toBe("HT-129 · asked 5 min ago");
    expect(lib.askedLine(null, NOW, NOW)).toBe("asked just now");
  });

  it("the line once a ready answer went says to whom and what", () => {
    expect(lib.sentNote("The Chief asks", "Wait for QA")).toBe("Sent to the Chief: Wait for QA.");
    expect(lib.sentNote("The Chief asks", "Deploy now?")).toBe("Sent to the Chief: Deploy now?");
  });

  it("the line once a permission question is answered says what happens", () => {
    expect(lib.permissionNote("Frontend asks", "allow")).toBe("Allowed: Frontend runs it once.");
    expect(lib.permissionNote("Frontend asks", "always")).toBe("Always allowed: Frontend runs it and doesn't ask again.");
    expect(lib.permissionNote("Frontend asks", "deny")).toBe("Denied: Frontend goes on without it.");
  });
});

describe("Waiting for you's addresses (#/waiting, #/waiting/<id>)", () => {
  it("one thing open has its own address, and back", () => {
    expect(parseHash("#/waiting")).toEqual({ page: "waiting" });
    expect(parseHash("#/waiting/permission%3Arun-7%3Areq-1")).toEqual({ page: "waiting", item: "permission:run-7:req-1" });
    expect(href({ page: "waiting" })).toBe("#/waiting");
    expect(href({ page: "waiting", item: "permission:run-7:req-1" })).toBe("#/waiting/permission%3Arun-7%3Areq-1");
    expect(parseHash(href({ page: "waiting", item: "q 1/2" }))).toEqual({ page: "waiting", item: "q 1/2" });
  });

  it("the list is a place (Places bar); one thing open is one level down", () => {
    expect(placeOf({ page: "waiting" })).toBe("waiting");
    expect(placeOf({ page: "waiting", item: "q1" })).toBeNull();
  });
});
