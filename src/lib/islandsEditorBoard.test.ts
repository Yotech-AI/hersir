// GA-293 QA: the islands build 4 of 9, the Tasks board and the Editor in islands, against design/islands/README.md (An
// island, An island's header, The gap as a resize handle, The window in islands: Tasks as a board and Editor). The rules
// are read from the stylesheets on disk (Vitest hands .css back empty), as islands.test.ts (GA-290) does; the cage's
// self-test (scripts/ui-test.sh: the board's drag probe and the terminal panel probe) measures the same on screen. HT-38
// (Figma hersir-slim) made the Editor one surface: its files, code and terminal panel sit on bg edge to edge, split by
// 1px lines, and the line above the panel is its drag handle (design/islands/README.md: Now: one flat window).
import { describe, expect, it } from "vitest";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const STYLES = ["app.css", "components.css", "terminal.css"];
const css = Object.fromEntries(STYLES.map((f) => [f, read(`src/styles/${f}`)]));
const tokens = read("src/styles/tokens.css");
const islandsMd = read("design/islands/README.md");

/** The style rules of a stylesheet: each selector of a list on its own, with its declarations. */
function rules(text: string): { selector: string; decl: Map<string, string> }[] {
  const out: { selector: string; decl: Map<string, string> }[] = [];
  const flat = text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/@media[^{]*\{([\s\S]*?\})\s*\}/g, "$1");
  for (const m of flat.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const decl = new Map((m[2] ?? "").split(";").map((d) => d.split(":")).filter((d) => d.length > 1)
      .map(([k, ...v]) => [(k ?? "").trim(), v.join(":").trim().replace(/\s+/g, " ")] as [string, string]));
    for (const s of splitSelectors(m[1] ?? "")) out.push({ selector: s.trim().replace(/\s+/g, " "), decl });
  }
  return out;
}
/** A selector list split at its top-level commas (not those inside :has(), :not() or :is()). */
function splitSelectors(list: string): string[] {
  const out: string[] = [];
  let depth = 0, at = 0;
  for (let i = 0; i < list.length; i++) {
    const c = list[i];
    if (c === "(") depth++;
    else if (c === ")") depth--;
    else if (c === "," && depth === 0) { out.push(list.slice(at, i)); at = i + 1; }
  }
  out.push(list.slice(at));
  return out;
}
const all = STYLES.flatMap((f) => rules(css[f] ?? "").map((r) => ({ ...r, file: f })));
/** The declarations of every rule for exactly `selector` in `file`, merged in order. */
function decl(file: string, selector: string): Map<string, string> {
  const found = rules(css[file] ?? "").filter((r) => r.selector === selector);
  if (!found.length) throw new Error(`no ${selector} in ${file}`);
  return new Map(found.flatMap((r) => [...r.decl]));
}
const borders = (d: Map<string, string>) => [...d.keys()].filter((k) => /^border(-(top|right|bottom|left))?(-width|-style|-color)?$/.test(k));
const token = (name: string) => new RegExp(`--${name}:\\s*([^;]+);`).exec(tokens)?.[1]?.trim();

describe("the tokens the card uses (design/islands: The tokens)", () => {
  it("island-gap 6, island-radius 10, size-island-head 40, size-island-tab 28, and the handle as wide as the gap", () => {
    expect([token("island-gap"), token("island-radius"), token("size-island-head"), token("size-island-tab"), token("size-handle")]).toEqual(["6px", "10px", "40px", "28px", "6px"]);
  });
});

describe("the Tasks board: its view toolbar is the island's header (frame 273:1172)", () => {
  it("is 44px high (growing with the interface), padding 0 8, with no line under it and no fill of its own", () => {
    const bar = decl("app.css", ".toolbar.island-toolbar");
    expect(bar.get("height")).toBe("calc(44px + var(--ui-box, 0px))");
    expect(bar.get("padding")).toBe("0 8px");
    expect(bar.get("flex")).toBe("none");
    // neither the toolbar's own rule nor the header's draws a line or a fill
    for (const r of all.filter((x) => x.selector === ".toolbar" || x.selector === ".toolbar.island-toolbar")) {
      expect([r.selector, borders(r.decl), r.decl.get("background"), r.decl.get("box-shadow")]).toEqual([r.selector, [], undefined, undefined]);
    }
    expect(islandsMd).toContain("The board's header holds today's toolbar (New task, Search ID or title, Board or List, Filters, Sort,\n  Archived cards) at 44px");
  });

  it("puts the columns 12px in and 4px under the header, and leaves other pages' toolbars as they are", () => {
    expect(decl("app.css", ".island-toolbar ~ .board-wrap > .board").get("padding")).toBe("4px 12px 12px");
    // the plain .toolbar (other pages, cards 5 and 6) keeps its padding
    expect(decl("components.css", ".toolbar").get("padding")).toBe("12px 20px");
    expect(decl("components.css", ".board").get("padding")).toBe("4px 20px 20px");
  });
});

describe("the Editor: three panes on one surface, split by 1px lines (GA-293's islands, flat since HT-38)", () => {
  it("with a folder open the page keeps its fill: the files, the code and the terminal panel edge to edge, no gap", () => {
    expect(all.filter((r) => r.selector.startsWith(".page-island:has(")).map((r) => r.selector)).toEqual([]);
    const ed = decl("components.css", ".ed");
    expect([ed.get("display"), ed.get("gap")]).toEqual(["flex", undefined]);
    // the code column holds the code and the terminal panel, with nothing between them but the handle's line
    const main = decl("components.css", ".ed-main");
    expect([main.has("background"), main.has("gap")]).toEqual([false, false]);
    expect(decl("terminal.css", ".term-panel").has("background")).toBe(false);
  });

  it("the files panel, the code and the terminal panel fill their room on bg: square, overflow hidden, no shadow", () => {
    for (const [file, sel] of [["components.css", ".ed-side"], ["components.css", ".ed-code-island"], ["terminal.css", ".term-panel-in"]] as const) {
      const d = decl(file, sel);
      expect([sel, d.get("background"), d.get("border-radius"), d.get("overflow")]).toEqual([sel, "var(--bg)", undefined, "hidden"]);
      for (const r of all.filter((x) => x.selector === sel)) expect([sel, r.decl.get("box-shadow"), r.decl.get("border-radius")]).toEqual([sel, undefined, undefined]);
    }
    // one 1px line between the files and the code: on the files panel's right, none on the code's left
    expect(decl("components.css", ".ed-side").get("border-right")).toBe("1px solid var(--line)");
    expect(borders(decl("components.css", ".ed-side"))).toEqual(["border-right"]);
    expect(borders(decl("components.css", ".ed-code-island"))).toEqual([]);
    expect(borders(decl("terminal.css", ".term-panel-in"))).toEqual([]);
    // the files panel keeps its width (size-tree, 260)
    expect(decl("components.css", ".ed-side").get("width")).toBe("var(--size-tree)");
    expect(decl("components.css", ".ed-side").get("flex")).toBe("none");
  });

  it("each island's header is size-island-head high with padding 0 6: the files panel's, the code island's tabs and the terminal panel's", () => {
    const head = decl("components.css", ".island-head");
    expect([head.get("height"), head.get("padding"), head.get("gap"), head.get("align-items")]).toEqual(["var(--size-island-head)", "0 6px", "2px", "center"]);
    expect(borders(head)).toEqual([]);
    const side = decl("components.css", ".ed-side-top");
    expect([side.get("height"), side.get("padding")]).toEqual(["var(--size-island-head)", "0 6px"]);
    const tabs = decl("components.css", ".ed-code-island > .ed-tabs");
    expect([tabs.get("height"), tabs.get("padding"), tabs.get("background"), tabs.get("box-shadow")]).toEqual(["var(--size-island-head)", "0 6px", "none", "none"]);
    // the header's actions are 26 × 26 icon buttons
    const act = decl("components.css", ".island-head > .acts .btn.icon-only");
    expect([act.get("width"), act.get("height")]).toEqual(["26px", "26px"]);
  });

  it("the tabs are Island tabs: 28 high, radius 6, padding 0 6 0 10, 6 apart inside; hover in hover; the open one a pill in selected, no accent line", () => {
    const t = decl("components.css", ".island-tabs > .ed-tab");
    expect([t.get("height"), t.get("border-radius"), t.get("padding"), t.get("gap"), t.get("border"), t.get("background"), t.get("box-shadow"), t.get("color")])
      .toEqual(["var(--size-island-tab)", "var(--radius)", "0 6px 0 10px", "6px", "0", "none", "none", "var(--text-2)"]);
    expect(token("radius")).toBe("6px");
    expect(decl("components.css", ".island-tabs").get("gap")).toBe("2px");
    const hover = decl("components.css", ".island-tabs > .ed-tab:hover");
    expect([hover.get("background"), hover.get("color")]).toEqual(["var(--hover)", "var(--text)"]);
    const on = decl("components.css", '.island-tabs > .ed-tab[aria-selected="true"]');
    expect([on.get("background"), on.get("color"), on.get("box-shadow")]).toEqual(["var(--selected)", "var(--text)", "none"]);
    // close: 12px in an 18px box, radius 4; shown on the open, the hovered and an unsaved tab, the others keep no room for it
    const x = decl("components.css", ".island-tabs > .ed-tab .x");
    expect([x.get("display"), x.get("width"), x.get("height"), x.get("border-radius")]).toEqual(["none", "18px", "18px", "var(--radius-s)"]);
    expect(token("radius-s")).toBe("4px");
    for (const s of [".island-tabs > .ed-tab:hover .x", '.island-tabs > .ed-tab[aria-selected="true"] .x', ".island-tabs > .ed-tab.unsaved .x"]) expect([s, decl("components.css", s).get("display")]).toEqual([s, "grid"]);
    expect(decl("components.css", ".island-tabs > .ed-tab .x .icon").get("width")).toBe("12px");
  });

  it("the status bar sits in the code island, on its fill, with its line above it (the notes keep the status bar's line)", () => {
    const s = decl("components.css", ".ed-status");
    expect([s.get("background"), s.get("border-top"), s.get("height")]).toEqual(["none", "1px solid var(--line)", "var(--size-statusbar)"]);
  });

  it("with the terminal panel, the code island keeps room for its header, the code's least height and the status bar", () => {
    expect(decl("terminal.css", ".ed-main.has-term > .ed-code-island").get("min-height")).toBe("calc(var(--size-island-head) + var(--size-term-code-min) + var(--size-statusbar))");
    expect(decl("terminal.css", ".term-panel").get("min-height")).toBe("var(--size-term-panel-min)");
    expect(decl("terminal.css", ".term-panel").get("flex")).toBe("0 1 var(--term-share, var(--size-term-panel))");
  });
});

describe("the 1px line above the terminal panel is its resize handle (HT-38; design/islands: The gap as a resize handle)", () => {
  it("the islands' 6px gap rules are gone: the panel's handle is the plain .term-handle", () => {
    expect(all.filter((r) => /^\.term-panel > \.term-handle/.test(r.selector)).map((r) => r.selector)).toEqual([]);
    expect(islandsMd).toContain("Since HT-38 there is no gap: the handle is the 1px `line` between the two panes, with a `size-handle` grab area");
  });

  it("at rest: a 1px line in line, its size-handle (6px) grab area centred on it, with the row-resize pointer", () => {
    const h = decl("terminal.css", ".term-handle");
    expect([h.get("height"), h.get("background"), h.get("cursor"), h.get("flex")]).toEqual(["1px", "var(--line)", "row-resize", "none"]);
    expect(h.has("border-radius")).toBe(false);
    const grab = decl("terminal.css", ".term-handle::before");
    expect([grab.get("top"), grab.get("height"), grab.get("left"), grab.get("right")]).toEqual(["calc((var(--size-handle) - 1px) / -2)", "var(--size-handle)", "0", "0"]);
  });

  it("hover and dragging: 2px of accent (the line and 1px of shadow above it), and the pointer kept everywhere while dragging", () => {
    for (const sel of [".term-handle:hover", ".term-handle.is-drag"]) {
      const d = decl("terminal.css", sel);
      expect([sel, d.get("background"), d.get("box-shadow")]).toEqual([sel, "var(--accent)", "0 -1px 0 var(--accent)"]);
    }
    expect(decl("terminal.css", ".ed-main.is-dragging").get("cursor")).toBe("row-resize");
  });

  it("keyboard focus: 2px of focus, no outline", () => {
    const f = decl("terminal.css", ".term-handle:focus-visible");
    expect([f.get("background"), f.get("box-shadow"), f.get("outline")]).toEqual(["var(--focus)", "0 -1px 0 var(--focus)", "none"]);
  });

  it("the Chat's handle (GA-278, on its panel's left edge) keeps its upright line", () => {
    expect(decl("terminal.css", '.term-handle[aria-orientation="vertical"]').get("cursor")).toBe("col-resize");
  });
});
