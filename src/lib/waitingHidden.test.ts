// HT-62 QA: Hide for later's list (lib/waiting.ts). A block hidden for later is kept on this computer in localStorage
// under hersir.waiting.hidden, as its item's id with the `since` it waits from: the same id with another `since` (the same
// card on hold again) is something new, and shows. What localStorage keeps is read with care: nothing, something that isn't
// a list, or entries without an id and a since are none. Of the hidden ones, only those that still wait are kept. While
// some are hidden, the pill's button reads "Show 2 hidden".
import { describe, expect, it } from "vitest";
import { HIDDEN_KEY, hiddenOf, isHidden, showHidden, stillHidden } from "./waiting";

describe("what Hide for later keeps", () => {
  it("is kept under hersir.waiting.hidden, the card's key", () => {
    expect(HIDDEN_KEY).toBe("hersir.waiting.hidden");
  });

  it("reads the hidden blocks as their ids with their since", () => {
    expect(hiddenOf('[{"id":"hold:t1","since":3},{"id":"m7","since":9}]')).toEqual([{ id: "hold:t1", since: 3 }, { id: "m7", since: 9 }]);
  });

  it("is none when nothing is kept, or what is kept can't be read", () => {
    expect(hiddenOf(null)).toEqual([]);
    expect(hiddenOf("")).toEqual([]);
    expect(hiddenOf("not json")).toEqual([]);
    expect(hiddenOf('{"id":"m7","since":9}')).toEqual([]);
    expect(hiddenOf("42")).toEqual([]);
  });

  it("leaves out entries without an id and a since as numbers", () => {
    expect(hiddenOf('[null,"m1",{"id":"m2"},{"since":4},{"id":5,"since":4},{"id":"m3","since":"4"},{"id":"m4","since":4}]'))
      .toEqual([{ id: "m4", since: 4 }]);
  });
});

describe("which blocks are hidden", () => {
  const hidden = [{ id: "hold:t1", since: 3 }, { id: "permission:r1:q1", since: 8 }];

  it("a block with the id and the since kept", () => {
    expect(isHidden({ id: "hold:t1", since: 3 }, hidden)).toBe(true);
    expect(isHidden({ id: "permission:r1:q1", since: 8 }, hidden)).toBe(true);
  });

  it("not the same card on hold again later (a new item shows, also about the same card), nor another item", () => {
    expect(isHidden({ id: "hold:t1", since: 30 }, hidden)).toBe(false);
    expect(isHidden({ id: "hold:t2", since: 3 }, hidden)).toBe(false);
    expect(isHidden({ id: "hold:t1", since: 3 }, [])).toBe(false);
  });

  it("only those that still wait are kept: answered or dealt with, and the same card again, drop out", () => {
    const waits = [{ id: "hold:t1", since: 30 }, { id: "permission:r1:q1", since: 8 }, { id: "m9", since: 9 }];
    expect(stillHidden(hidden, waits)).toEqual([{ id: "permission:r1:q1", since: 8 }]);
    expect(stillHidden(hidden, [])).toEqual([]);
    expect(stillHidden([], waits)).toEqual([]);
  });
});

describe("the pill's button while some are hidden", () => {
  it('reads "Show N hidden"', () => {
    expect(showHidden(1)).toBe("Show 1 hidden");
    expect(showHidden(2)).toBe("Show 2 hidden");
    expect(showHidden(12)).toBe("Show 12 hidden");
  });
});
