// HT-31 QA: a message sent from the Tasks page opens the main chat's Board tab on the project you were on there
// (src/lib/chatSide.ts: openBoardOn, boardPinNow, useBoardPin). The tab opens in the chat that got the message (also while
// another chat, or none, is on show), shown, the island open, without taking the focus from the chat's text box; it stays
// on that project (null: all projects, the team's board) until it closes, and then the Board tab follows the chat's cards
// again. Each chat has its own pin. The terminals' list is a fake, as in chatSide.test.ts.
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("react", async (orig) => ({ ...(await orig<typeof import("react")>()), useSyncExternalStore: (_sub: unknown, get: () => unknown) => get() }));
vi.mock("../api", () => ({}));
vi.mock("./terminals", async (orig) => ({
  ...(await orig<typeof import("./terminals")>()),
  terminalsNow: () => [],
  watchTerminals: () => () => {},
}));

let S: typeof import("./chatSide");
beforeEach(async () => {
  vi.resetModules();
  S = await import("./chatSide");
});
const BOARD = "board:board";
const keysOf = (chat: string) => S.sideNow(chat).tabs.map(S.tabKey);

describe("openBoardOn", () => {
  it("opens the Board tab in the chat that got the message, shown and the island open, while the Tasks page has no chat on show", () => {
    expect(S.chatNow()).toBe(S.NO_CHAT);
    S.openBoardOn("main", "p-kade");
    expect(keysOf("main")).toEqual([BOARD]);
    expect(S.sideNow("main")).toMatchObject({ current: BOARD, open: true });
    expect(S.boardPinNow("main")).toBe("p-kade");
    // nothing in the chat that was on show
    expect(keysOf(S.NO_CHAT)).toEqual([]);
    expect(S.boardPinNow(S.NO_CHAT)).toBeUndefined();
  });

  it("doesn't take the focus, so the chat's text box keeps it", () => {
    S.showChat("main");
    const before = S.useChatSide().focus;
    S.openBoardOn("main", "p-kade");
    expect(S.useChatSide().focus).toBe(before);
    expect(S.useChatSide().side.current).toBe(BOARD);
  });

  it("with all projects pins null (the team's board), which is not the same as no pin", () => {
    S.openBoardOn("main", null);
    expect(S.boardPinNow("main")).toBeNull();
    expect(S.boardPinNow("other")).toBeUndefined();
  });

  it("a second message from another project keeps one Board tab, shows it, and moves the pin", () => {
    S.showChat("main");
    S.openSideTab({ kind: "card", id: "KADE-1" }, "main");
    S.openBoardOn("main", "p-kade");
    S.showSideTab("card:KADE-1");
    expect(S.sideNow("main").current).toBe("card:KADE-1");
    S.openBoardOn("main", "p-gfw");
    expect(keysOf("main")).toEqual(["card:KADE-1", BOARD]);
    expect(S.sideNow("main").current).toBe(BOARD);
    expect(S.boardPinNow("main")).toBe("p-gfw");
  });

  it("puts the Board tab at the end, after the tabs the chat had, and shows it", () => {
    S.openSideTab({ kind: "card", id: "KADE-1" }, "main");
    S.openBoardOn("main", "p-kade");
    expect(keysOf("main")).toEqual(["card:KADE-1", BOARD]);
    expect(S.sideNow("main").current).toBe(BOARD);
  });
});

describe("the pin", () => {
  it("stays while other tabs close, and goes when the Board tab closes", () => {
    S.showChat("main");
    S.openSideTab({ kind: "card", id: "KADE-1" });
    S.openBoardOn("main", "p-kade");
    S.closeSideTabs(["card:KADE-1"]);
    expect(S.boardPinNow()).toBe("p-kade");
    S.closeSideTabs([BOARD]);
    expect(S.boardPinNow()).toBeUndefined();
  });

  it("a Board tab opened again by hand (Open board, Alt+3) follows the chat's cards", () => {
    S.showChat("main");
    S.openBoardOn("main", "p-kade");
    S.closeSideTabs([BOARD]);
    S.openBoardTab();
    expect(keysOf("main")).toEqual([BOARD]);
    expect(S.boardPinNow()).toBeUndefined();
  });

  it("hiding the island keeps it: the tab is still open", () => {
    S.showChat("main");
    S.openBoardOn("main", null);
    S.hideSide();
    expect(S.sideNow().open).toBe(false);
    expect(S.boardPinNow()).toBeNull();
  });

  it("belongs to its chat: another chat's Board tab follows its cards, and useBoardPin reads the chat on show", () => {
    S.openBoardOn("main", "p-kade");
    S.openSideTab({ kind: "board", id: S.BOARD_TAB }, "earlier");
    S.showChat("main");
    expect(S.useBoardPin()).toBe("p-kade");
    S.showChat("earlier");
    expect(S.useBoardPin()).toBeUndefined();
    S.showChat(S.NO_CHAT);
    expect(S.useBoardPin()).toBeUndefined();
  });
});
