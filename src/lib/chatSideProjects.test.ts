// HT-26 QA: the Projects tab of the side panel beside the chat, in its store (src/lib/chatSide.ts: openProjectsTab,
// openProjectIn, projectOpenNow, useProjectOpened, withTab, kindKey, stripTitle, sideKindKey). The Projects tab is always the
// first tab, one per chat; a click on a project's chip in the status bar opens it with that project opened, the fold chip
// with none; one project is open at a time, per chat. It has no Alt key: Alt+1 to Alt+4 stay Terminal, Editor, Board and
// Card. The terminals' list is a fake, as in chatSide.test.ts.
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
const PROJECTS = "projects:projects";
const keysOf = (chat?: string) => S.sideNow(chat).tabs.map(S.tabKey);

describe("the Projects tab is always the first tab", () => {
  it("withTab puts it first, before the tabs the chat had, and shows it; opened again it stays first", () => {
    let side = S.withTab(S.NO_SIDE, { kind: "terminal", id: "t1" });
    side = S.withTab(side, { kind: "card", id: "WEB-41" });
    side = S.withTab(side, { kind: "projects", id: S.PROJECTS_TAB });
    expect(side.tabs.map(S.tabKey)).toEqual([PROJECTS, "terminal:t1", "card:WEB-41"]);
    expect([side.current, side.open]).toEqual([PROJECTS, true]);
    side = S.withTab(side, { kind: "board", id: S.BOARD_TAB });
    side = S.withTab(side, { kind: "projects", id: S.PROJECTS_TAB });
    expect(side.tabs.map(S.tabKey), "one Projects tab, still first").toEqual([PROJECTS, "terminal:t1", "card:WEB-41", "board:board"]);
    expect(side.current).toBe(PROJECTS);
  });

  it("openProjectsTab opens it in the chat on show, first, shown, the island open", () => {
    S.showChat("main");
    S.openSideTab({ kind: "card", id: "WEB-41" });
    S.openSideTab({ kind: "board", id: S.BOARD_TAB });
    S.openProjectsTab();
    expect(keysOf()).toEqual([PROJECTS, "card:WEB-41", "board:board"]);
    expect(S.sideNow()).toMatchObject({ current: PROJECTS, open: true });
    expect(S.sideNow("other").tabs, "only in the chat on show").toEqual([]);
  });

  it("closes as other tabs do: the one to its right shows", () => {
    S.showChat("main");
    S.openSideTab({ kind: "card", id: "WEB-41" });
    S.openProjectsTab();
    S.closeSideTabs([PROJECTS]);
    expect(keysOf()).toEqual(["card:WEB-41"]);
    expect(S.sideNow().current).toBe("card:WEB-41");
  });
});

describe("the project opened in it", () => {
  it("a chip's click opens the tab with that project opened; the fold chip (null) with none; without a project it stays", () => {
    S.showChat("main");
    expect(S.projectOpenNow()).toBeNull();
    S.openProjectsTab("p-web");
    expect([S.projectOpenNow(), S.useProjectOpened()]).toEqual(["p-web", "p-web"]);
    // + or Open: the tab alone, the project as it was
    S.openProjectsTab();
    expect(S.projectOpenNow()).toBe("p-web");
    // the fold chip or the all-idle chip: none opened
    S.openProjectsTab(null);
    expect(S.projectOpenNow()).toBeNull();
    expect(keysOf()).toEqual([PROJECTS]);
  });

  it("one at a time: opening another closes the first, and the same one again (null) closes it", () => {
    S.showChat("main");
    S.openProjectsTab();
    S.openProjectIn("p-web");
    S.openProjectIn("p-api");
    expect(S.projectOpenNow()).toBe("p-api");
    S.openProjectIn(null);
    expect(S.projectOpenNow()).toBeNull();
  });

  it("belongs to its chat: another chat's tab has its own, and useProjectOpened reads the chat on show", () => {
    S.showChat("main");
    S.openProjectsTab("p-web");
    S.showChat("earlier");
    expect(S.useProjectOpened()).toBeNull();
    S.openProjectsTab("p-api");
    expect(S.projectOpenNow("main")).toBe("p-web");
    expect(S.projectOpenNow("earlier")).toBe("p-api");
    S.showChat("main");
    expect(S.useProjectOpened()).toBe("p-web");
  });
});

describe("no Alt key for Projects", () => {
  it("kindKey is empty, the strip's title has no brackets; the others keep theirs", () => {
    expect(S.kindKey("projects", false)).toBe("");
    expect(S.kindKey("projects", true)).toBe("");
    expect(S.stripTitle("projects", 1, false)).toBe("Projects, 1 open");
    expect(S.stripLabel("projects", 1)).toBe("Projects, 1 open");
    expect(S.stripMenuHead("projects", 1)).toBe("Projects · 1 open");
    expect([S.kindKey("terminal", false), S.kindKey("editor", false), S.kindKey("board", false), S.kindKey("card", false)])
      .toEqual(["Ctrl+`", "Alt+2", "Alt+3", "Alt+4"]);
  });

  it("Alt+1 to Alt+4 stay Terminal, Editor, Board and Card", () => {
    const key = (code: string) => S.sideKindKey({ code, ctrlKey: false, shiftKey: false, altKey: true, metaKey: false });
    expect(["Digit1", "Digit2", "Digit3", "Digit4", "Digit5"].map(key)).toEqual(["terminal", "editor", "board", "card", null]);
  });

  it("the strip lists Projects first among the kinds open", () => {
    const side = S.withTab(S.withTab(S.NO_SIDE, { kind: "card", id: "WEB-41" }), { kind: "projects", id: S.PROJECTS_TAB });
    expect(S.kindsOpen(side)).toEqual([{ kind: "projects", count: 1 }, { kind: "card", count: 1 }]);
  });
});
