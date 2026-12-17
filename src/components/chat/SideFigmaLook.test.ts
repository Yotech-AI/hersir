// HT-41 QA: the sidebar and the side panel in Figma's look (hersir-slim: frame 20 41:2 the sidebar, 02 15:411 the Projects
// tab, 21 42:12 the Board tab, 22 42:448 a card's tab). The styles are read from the style sheets, and only through tokens
// that both themes set, so dark and light get the same look. What the components draw: SidebarFold.test.tsx (the working
// tag, the foot's rows), SidebarClose.test.tsx (the panel-left icon), ChatSide.test.tsx (Hide's panel-right icon and the
// gear), ChatProjects.test.tsx (the head row, the chips, the newest step) and ChatPage.test.tsx (the top bar beside the panel).
import { describe, expect, it } from "vitest";

// the styles are read from disk (vitest hands a .css import back empty); node:fs through a computed specifier
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../styles/${path}`, import.meta.url), "utf8");
const sheets = { components: read("components.css"), terminal: read("terminal.css"), app: read("app.css"), tokens: read("tokens.css") };

/** The style rules of a sheet: each selector of a list on its own, with its declarations (islands.test.ts's). */
function rules(text: string): { selector: string; decl: Map<string, string> }[] {
  const out: { selector: string; decl: Map<string, string> }[] = [];
  const flat = text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/@media[^{]*\{([\s\S]*?\})\s*\}/g, "$1");
  for (const m of flat.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const decl = new Map((m[2] ?? "").split(";").map((d) => d.split(":")).filter((d) => d.length > 1)
      .map(([k, ...v]) => [(k ?? "").trim(), v.join(":").trim().replace(/\s+/g, " ")] as [string, string]));
    for (const s of (m[1] ?? "").split(",")) out.push({ selector: s.trim().replace(/\s+/g, " "), decl });
  }
  return out;
}
/** The declarations for exactly `selector` in one sheet, merged in order. */
function decl(sheet: keyof typeof sheets, selector: string): Map<string, string> {
  const found = rules(sheets[sheet]).filter((r) => r.selector === selector);
  if (!found.length) throw new Error(`no ${selector} in ${sheet}.css`);
  return new Map(found.flatMap((r) => [...r.decl]));
}
const pick = (d: Map<string, string>, ...keys: string[]) => Object.fromEntries(keys.map((k) => [k, d.get(k)]));

/** A token's value in the dark theme (the first block) and in the light one (the second). */
function themes(name: string): string[] {
  return [...sheets.tokens.matchAll(new RegExp(`(?:^|\\s)${name}:\\s*([^;]+);`, "g"))].map((m) => m[1]!.trim());
}

describe("the tokens the look uses are set in dark and in light", () => {
  it.each(["--hover", "--text", "--text-2", "--text-3", "--accent", "--accent-soft", "--success", "--success-soft", "--st-testing", "--raised", "--sunk", "--line", "--line-2"])("%s", (t) => {
    expect(themes(t).length, t).toBeGreaterThanOrEqual(2);
  });
  it("sizes: a radius of 6 and 10, a tab and a tool 28, 13.5 and 12.5 type", () => {
    expect([themes("--radius")[0], themes("--radius-l")[0], themes("--size-island-tab")[0], themes("--fs")[0], themes("--fs-sm")[0]]).toEqual(["6px", "10px", "28px", "13.5px", "12.5px"]);
  });
});

describe("the sidebar (frame 20)", () => {
  it("rows are 30 high: a 16 icon in text-2, then the name, 13.5, in text", () => {
    expect(pick(decl("components", ".nav-item"), "height", "color", "font-size")).toEqual({ height: "calc(30px + var(--ui-box, 0px))", color: "var(--text)", "font-size": "var(--fs)" });
    expect(pick(decl("components", ".nav-item > .icon"), "width", "height")).toEqual({ width: "16px", height: "16px" });
    expect(decl("components", ".nav-item .icon").get("color")).toBe("var(--text-2)");
  });
  it("the shown page's row has the hover fill, radius 6", () => {
    for (const sel of [".nav-item.on", '.nav-item[aria-current="page"]']) {
      expect(pick(decl("components", sel), "background", "color"), sel).toEqual({ background: "var(--hover)", color: "var(--text)" });
    }
    expect(decl("components", ".nav-item").get("border-radius")).toBe("var(--radius)");
    // no other sheet gives the shown row another fill back
    for (const sheet of ["terminal", "app"] as const) {
      expect(rules(sheets[sheet]).filter((r) => /^\.nav-item(\.on|\[aria-current)/.test(r.selector) && r.decl.has("background")).map((r) => r.selector), sheet).toEqual([]);
    }
  });
  it("section heads are 11, upper case, spaced 0.07em, in text-3", () => {
    expect(pick(decl("components", ".nav-label"), "font-size", "text-transform", "letter-spacing", "color")).toEqual({ "font-size": "11px", "text-transform": "uppercase", "letter-spacing": ".07em", color: "var(--text-3)" });
  });
  it("'working' beside Chat and Agents and on an agent's row is accent, 12, and not upper case on the heading", () => {
    expect(pick(decl("components", ".side-working"), "color", "font-size", "text-transform", "letter-spacing")).toEqual({ color: "var(--accent)", "font-size": "calc(var(--fs-sm) - .5px)", "text-transform": "none", "letter-spacing": "normal" });
  });
  // HT-52: an agent's row under Agents says "waits for you" while something of it waits for you: in --needs (the status bar's
  // and the Projects tab's "asks"), at the size of "working"
  it("'waits for you' on an agent's row is --needs, at the size and in the case of 'working'", () => {
    const waits = decl("components", ".side-waits"), work = decl("components", ".side-working");
    expect(waits.get("color")).toBe("var(--needs)");
    for (const k of ["font-size", "font-weight", "text-transform", "letter-spacing", "white-space"]) expect([k, waits.get(k)]).toEqual([k, work.get(k)]);
    expect(decl("terminal", ".pj-block.asks .pj-state").get("color")).toBe("var(--needs)");
    expect(themes("--needs").length).toBeGreaterThanOrEqual(2);
    // gold only for what needs you: "working" stays in accent
    expect(work.get("color")).toBe("var(--accent)");
  });
  it("a project's dot is 8 across", () => {
    expect(pick(decl("components", ".nav-item .dot"), "width", "height", "border-radius")).toEqual({ width: "8px", height: "8px", "border-radius": "50%" });
  });
  it("the foot sits under a 1px line", () => {
    expect(decl("components", ".side-foot").get("border-top")).toBe("1px solid var(--line)");
    expect(decl("components", ".side-foot-rows").get("display")).toBe("flex");
  });
  it("the closed sidebar's menu button is 32 square, radius 8, as Close sidebar", () => {
    expect(pick(decl("app", ".side-tools > .tool[data-side-toggle]"), "width", "height", "border-radius")).toEqual({ width: "32px", height: "32px", "border-radius": "8px" });
  });
});

describe("the side panel's head (frames 02, 21 and 22)", () => {
  it("is 52 high", () => {
    expect(decl("terminal", ".chat-side .island-head").get("height")).toBe("calc(52px + var(--ui-box, 0px))");
  });
  it("tabs are buttons 28 high, radius 8, text-2 with no fill; the shown one in hover and text", () => {
    expect(pick(decl("terminal", ".chat-side .island-tabs > .ed-tab"), "height", "border-radius", "background", "color")).toEqual({ height: "var(--size-island-tab)", "border-radius": "8px", background: "none", color: "var(--text-2)" });
    expect(pick(decl("terminal", '.chat-side .island-tabs > .ed-tab[aria-selected="true"]'), "background", "color")).toEqual({ background: "var(--hover)", color: "var(--text)" });
    expect(decl("terminal", ".chat-side .island-tabs > .ed-tab.card-tab > .name").get("font-family")).toBe("var(--font-mono)");
  });
  it("+, Own page, Hide and the gear are 28 square, radius 8", () => {
    expect(pick(decl("terminal", ".chat-side .island-head > .acts .btn.icon-only"), "width", "height", "border-radius")).toEqual({ width: "28px", height: "28px", "border-radius": "8px" });
  });
});

describe("the Projects tab (frame 02)", () => {
  it("a block per project: raised, a 1px line, radius 10, padding 10 and 12, 8 apart", () => {
    expect(pick(decl("terminal", ".pj-block"), "background", "border", "border-radius", "padding")).toEqual({ background: "var(--raised)", border: "1px solid var(--line)", "border-radius": "var(--radius-l)", padding: "10px 12px" });
    expect(decl("terminal", ".chat-projects-body").get("gap")).toBe("8px");
  });
  it("the head row: the name 13.5 semibold, the state and the model in text-3", () => {
    expect(pick(decl("terminal", ".pj-head .pj-name"), "font-size", "font-weight")).toEqual({ "font-size": "var(--fs)", "font-weight": "600" });
    expect(decl("terminal", ".pj-head .pj-state").get("color")).toBe("var(--text-3)");
    expect(decl("terminal", ".pj-head .pj-model").get("color")).toBe("var(--text-3)");
  });
  it("card rows: the id in mono, text-3; the column as a chip in its colour", () => {
    expect(pick(decl("terminal", ".pj-card .id"), "font-family", "color")).toEqual({ "font-family": "var(--font-mono)", color: "var(--text-3)" });
    expect(pick(decl("terminal", ".pj-card .title"), "white-space", "text-overflow")).toEqual({ "white-space": "nowrap", "text-overflow": "ellipsis" });
    expect(pick(decl("terminal", ".pj-col.in_progress"), "color", "background")).toEqual({ color: "var(--accent)", background: "var(--accent-soft)" });
    expect(pick(decl("terminal", ".pj-col.review"), "color", "background")).toEqual({ color: "var(--success)", background: "var(--success-soft)" });
    expect(pick(decl("terminal", ".pj-col.testing"), "color", "background")).toEqual({ color: "var(--st-testing)", background: "color-mix(in srgb, var(--st-testing) 14%, transparent)" });
    // the violet: --st-testing is --c-violet in dark
    expect(themes("--st-testing")[0]).toBe(themes("--c-violet")[0]);
  });
  it("the newest step sits in a strip of sunk, radius 6, in text-3, 12", () => {
    expect(pick(decl("terminal", ".pj-quiet.pj-newest"), "background", "border-radius", "font-size")).toEqual({ background: "var(--sunk)", "border-radius": "var(--radius)", "font-size": "12px" });
    expect(decl("terminal", ".pj-quiet").get("color")).toBe("var(--text-3)");
  });
  it("the foot is 44 high under a 1px line, in text-3, with Usage in accent", () => {
    expect(pick(decl("terminal", ".chat-projects-foot"), "height", "border-top", "color")).toEqual({ height: "44px", "border-top": "1px solid var(--line)", color: "var(--text-3)" });
    expect(decl("terminal", ".chat-projects-foot .link").get("color")).toBe("var(--accent)");
  });
});

describe("the Board tab (frame 21)", () => {
  it("the project select is one box, 28 high, a 1px line-2, radius 8; the counts in text-3; Open the board in accent", () => {
    expect(pick(decl("terminal", ".chat-board-head .board-pick-box"), "height", "border", "border-radius")).toEqual({ height: "28px", border: "1px solid var(--line-2)", "border-radius": "8px" });
    expect(decl("terminal", ".chat-board-head .faint-2").get("color")).toBe("var(--text-3)");
    expect(decl("terminal", ".chat-board-head .open-board").get("color")).toBe("var(--accent)");
  });
});

describe("a card's tab (frame 22)", () => {
  it("the head in text-3, 12, the id in mono; the title 16 semibold", () => {
    expect(pick(decl("terminal", ".chat-card-head"), "color", "font-size")).toEqual({ color: "var(--text-3)", "font-size": "12px" });
    expect(decl("terminal", ".chat-card-head .id").get("font-family")).toBe("var(--font-mono)");
    expect(pick(decl("terminal", ".chat-card-title"), "font-size", "font-weight")).toEqual({ "font-size": "calc(var(--fs-md) + 1px)", "font-weight": "600" });
    expect(themes("--fs-md")[0]).toBe("15px");
  });
  it("the pull request and QA's verdict: raised, a 1px line, radius 10, padding 10 and 12", () => {
    expect(pick(decl("terminal", ".chat-card .run-card"), "background", "border", "border-radius")).toEqual({ background: "var(--raised)", border: "1px solid var(--line)", "border-radius": "10px" });
    expect(decl("terminal", ".chat-card .run-card .run-head").get("padding")).toBe("10px 12px");
  });
  it("properties: labels in text-3, 74 wide; values in text, 13", () => {
    expect(decl("terminal", ".chat-card-props > div").get("grid-template-columns")).toBe("74px minmax(0, 1fr)");
    expect(decl("terminal", ".chat-card-props dt").get("color")).toBe("var(--text-3)");
    expect(pick(decl("terminal", ".chat-card-props dd"), "color", "font-size")).toEqual({ color: "var(--text)", "font-size": "13px" });
  });
  it("section heads as the sidebar's: 11, upper case, 0.07em, text-3", () => {
    const side = decl("components", ".nav-label"), card = decl("terminal", ".chat-card-sec > h3");
    for (const k of ["font-size", "text-transform", "letter-spacing", "color"]) expect([k, card.get(k)]).toEqual([k, side.get(k)]);
  });
  it("the foot is 52 high under a 1px line", () => {
    expect(pick(decl("terminal", ".chat-card-foot"), "min-height", "border-top")).toEqual({ "min-height": "calc(52px + var(--ui-box, 0px))", "border-top": "1px solid var(--line)" });
  });
});
