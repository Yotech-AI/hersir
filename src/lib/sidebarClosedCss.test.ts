// GA-291 QA: how the closed sidebar is drawn (design/islands/README.md → A sidebar that closes). Closed, the sidebar island
// goes and the main column takes its width, island-gap (6px) from the window's left edge; the toolbar sits at the top left
// on the background, 6px from the window's edges, centred in the 44px top bar row, its buttons 2px apart, and the page's
// top bar starts after it, so its crumbs come 12px after the toolbar (its left padding) and never under it. Tool buttons
// are size-tool (28) squares, radius 6, icon in text-2 with no fill until hovered: canvas-hover on the background, hover
// in the sidebar island, the icon then text; keyboard focus is the 2px focus ring outside. HT-24: the closed toolbar is one
// menu button (HT-13: with no count on it, and no pill for one); the sidebar's head is the mark and "Hersir", as tall as a row, getting the rest of the row,
// then Close sidebar 4px after it (New task has no row any more). Files are read from disk (Vitest hands .css back empty);
// node:fs comes in through a computed specifier, as in islands.test.ts. HT-38 (Figma hersir-slim, the flat window): the
// main column runs from the window's left edge (no island gap), the toolbar sits 12px from the window's left edge in the
// 52px top bar row, and the crumbs still come 12px after it.
import { describe, expect, it } from "vitest";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const css = { app: read("src/styles/app.css"), components: read("src/styles/components.css"), tokens: read("src/styles/tokens.css") };

/** The declarations of every rule for exactly `selector` (each selector of a list on its own), merged in order. */
function decl(text: string, selector: string): Map<string, string> {
  const flat = text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/@media[^{]*\{([\s\S]*?\})\s*\}/g, "$1");
  const out = new Map<string, string>();
  let found = false;
  for (const m of flat.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (!(m[1] ?? "").split(",").map((s) => s.trim().replace(/\s+/g, " ")).includes(selector)) continue;
    found = true;
    for (const d of (m[2] ?? "").split(";")) {
      const at = d.indexOf(":");
      if (at > 0) out.set(d.slice(0, at).trim(), d.slice(at + 1).trim().replace(/\s+/g, " "));
    }
  }
  if (!found) throw new Error(`no ${selector} rule`);
  return out;
}
/** A size token's value in tokens.css's :root. */
const token = (name: string) => new RegExp(`${name}:\\s*([^;]+);`).exec(css.tokens)?.[1]?.trim();

describe("the sizes the closed sidebar is drawn with (GA-291, HT-38)", () => {
  it("are the notes': the top bar's row 52 (HT-38), a tool button 28, radius 6", () => {
    expect(token("--size-topbar")).toBe("52px");
    expect(token("--size-tool")).toBe("28px");
    expect(token("--radius")).toBe("6px");
  });
});

describe("closed, the sidebar goes and the page takes its width (GA-291; edge to edge since HT-38)", () => {
  it("the window keeps one column, the main one, from the window's edges (no padding, no gap)", () => {
    const closed = decl(css.app, ".app.side-closed");
    expect(closed.get("grid-template-columns")).toBe("minmax(0, 1fr)");
    for (const k of ["padding", "gap"]) expect([k, decl(css.app, ".app").get(k), closed.get(k)]).toEqual([k, undefined, undefined]);
  });
  it("the toolbar is placed in the window, not in the page: the window is its containing block", () => {
    expect(decl(css.app, ".app.side-closed").get("position")).toBe("relative");
    expect(decl(css.app, ".app").get("position")).toBeUndefined();
  });
});

describe("the toolbar at the top left (GA-291)", () => {
  const tools = decl(css.app, ".side-tools");
  it("sits at the window's top, 12px from its left edge (HT-38's notes), over the page's column", () => {
    expect(tools.get("position")).toBe("absolute");
    expect(tools.get("top")).toBe("0");
    expect(tools.get("left")).toBe("12px");
    expect(read("design/islands/README.md")).toContain("Closed, the\n  sidebar's toolbar sits in the top bar's row, 12px from the window's left edge.");
    expect(Number(tools.get("z-index"))).toBeGreaterThan(0);
  });
  it("is the top bar's row: as tall (size-topbar), its buttons centred in it, 2px apart", () => {
    expect(tools.get("height")).toBe("var(--size-topbar)");
    expect(tools.get("display")).toBe("flex");
    expect(tools.get("align-items")).toBe("center");
    expect(tools.get("gap")).toBe("2px");
  });
  it("the main column's top bar is in the same row: at its top, as tall, at the window's top", () => {
    expect(decl(css.app, ".page-island .topbar").get("top")).toBe("0");
    expect(decl(css.app, ".main").get("padding-top")).toBe("var(--size-topbar)");
    expect(decl(css.components, ".topbar").get("height")).toBe("var(--size-topbar)");
  });
  it("the page's top bar starts after it while it shows (its 12px + its width, --side-tools; HT-38), and at the column's edge when open", () => {
    expect(decl(css.app, ".app.side-closed .page-island .topbar").get("left")).toBe("calc(12px + var(--side-tools, 0px))");
    expect(decl(css.app, ".page-island .topbar").get("left")).toBe("0");
  });
  it("so the crumbs come 12px after the toolbar: the top bar's own left padding", () => {
    expect(decl(css.components, ".topbar").get("padding")).toBe("0 4px 0 12px");
  });
  // HT-38 moved the toolbar 12px in from the window's edge while the main column now starts at the edge itself (GA-291 had
  // both 6px in, so the toolbar's width alone put the top bar at its right edge). The top bar has to start at the toolbar's
  // right edge, or it runs 12px under the toolbar and its crumbs touch the menu button.
  it("the top bar starts at the toolbar's right edge (its left + its width), so it never runs under it (HT-38)", () => {
    // what App.tsx gives as --side-tools: SidebarToolbar's measure (its width, or its right edge)
    const toolbar = read("src/components/SidebarToolbar.tsx");
    const width = 28; // one menu button, no count
    const toolsLeft = parseFloat(tools.get("left") ?? "NaN");
    const sideTools = /getBoundingClientRect\(\)\.right/.test(toolbar) ? toolsLeft + width : width;
    // the main column's left edge in the window: .app's left padding (none since HT-38)
    const mainLeft = parseFloat((decl(css.app, ".app").get("padding") ?? "0").replace("var(--island-gap)", token("--island-gap") ?? "0"));
    const left = (decl(css.app, ".app.side-closed .page-island .topbar").get("left") ?? "")
      .replace(/var\(--side-tools(, 0px)?\)/g, `${sideTools}px`).replace(/^calc\((.*)\)$/, "$1");
    const px = left.split("+").map((t) => parseFloat(t.trim())).reduce((a, b) => a + b, 0);
    // in the window: the top bar's left edge = the toolbar's right edge (12 + 28 = 40), the crumbs 12px after it
    expect(mainLeft + px).toBe(toolsLeft + width);
  });
  it("no page moves its top bar elsewhere (left, position or a left padding of its own), so none runs under the toolbar", () => {
    const flat = (css.app + css.components).replace(/\/\*[\s\S]*?\*\//g, "");
    const others = [...flat.matchAll(/([^{}]*\.topbar[^{},]*)\{([^{}]*)\}/g)]
      .filter((m) => /(^|;)\s*(left|position|padding-left|padding|margin-left)\s*:/.test(m[2] ?? ""))
      .map((m) => (m[1] ?? "").trim().replace(/\s+/g, " "))
      .filter((s) => ![".topbar", ".page-island .topbar", ".app.side-closed .page-island .topbar", ".topbar .actions",
        // HT-177: the "Runs on linux pc" label after a project's name, a margin inside the top bar, which stays where it is
        ".topbar .computer-label.project-top"].includes(s));
    expect(others).toEqual([]);
  });
});

describe("a tool button (GA-291; Figma Islands/Tool button)", () => {
  const tool = decl(css.components, ".tool");
  it("is a size-tool square, radius 6, no border and no fill, its icon in text-2", () => {
    expect(tool.get("min-width")).toBe("var(--size-tool)");
    expect(tool.get("height")).toBe("var(--size-tool)");
    expect(tool.get("border-radius")).toBe("var(--radius)");
    expect(tool.get("border")).toBe("0");
    expect(tool.get("background")).toBe("none");
    expect(tool.get("color")).toBe("var(--text-2)");
    expect(tool.get("justify-content")).toBe("center");
    expect(tool.get("align-items")).toBe("center");
  });
  it("hovered or pressed on the background: canvas-hover, the icon in text", () => {
    for (const s of [".tool:hover", ".tool:active"]) {
      expect(decl(css.components, s).get("background"), s).toBe("var(--canvas-hover)");
      expect(decl(css.components, s).get("color"), s).toBe("var(--text)");
    }
  });
  it("in the sidebar island (Close sidebar) its hover fill is hover, as the sidebar's rows", () => {
    expect(decl(css.components, ".side .tool:hover").get("background")).toBe("var(--hover)");
    expect(decl(css.components, ".side .tool:active").get("background")).toBe("var(--hover)");
    expect(decl(css.components, ".nav-item:hover").get("background")).toBe("var(--hover)");
  });
  it("keyboard focus is the 2px focus ring outside it (every button's)", () => {
    expect(decl(css.components, ":focus-visible").get("outline")).toBe("2px solid var(--focus)");
    expect(decl(css.components, ":focus-visible").get("outline-offset")).toBe("1px");
    expect(tool.get("outline")).toBeUndefined();
  });
  it("keeps its 4px gap and no fixed width", () => {
    expect(tool.get("gap")).toBe("4px");
    expect(tool.get("width")).toBeUndefined();
  });
});

// HT-13: the Inbox and its count are gone, on the menu button and in the sidebar: what waits for you is in the chat
describe("no Inbox count (HT-13)", () => {
  it("has no rule for a count on a tool button, nor for the sidebar's gold Inbox count", () => {
    expect(() => decl(css.components, ".tool .count")).toThrow(/no \.tool \.count rule/);
    expect(() => decl(css.components, ".nav-item .count.alert")).toThrow(/no \.nav-item \.count\.alert rule/);
  });
});

describe("the sidebar's head, with Close sidebar (GA-291, HT-24)", () => {
  it("the mark and Hersir take the rest of the row, 4px before Close sidebar", () => {
    const row = decl(css.components, ".side-top");
    expect(row.get("display")).toBe("flex");
    expect(row.get("gap")).toBe("4px");
    expect(row.get("align-items")).toBe("center");
    const name = decl(css.components, ".side-name");
    expect(name.get("flex")).toBe("1");
    expect(name.get("min-width")).toBe("0");
    expect(name.get("display")).toBe("flex");
    expect(name.get("align-items")).toBe("center");
  });
  // HT-41 (Figma frame 20): the head is 52 high; "Hersir" 14 semibold in a 32px box (as Close sidebar), a row's padding;
  // Close sidebar 32 square, radius 8
  it("is 52 high, the name 14 semibold in text with a row's padding, Close sidebar 32 square with radius 8", () => {
    const head = decl(css.components, ".side-top"), name = decl(css.components, ".side-name"), row = decl(css.components, ".nav-item");
    expect(head.get("height")).toBe("calc(52px + var(--ui-box, 0px))");
    expect(name.get("height")).toBe("32px");
    expect(name.get("padding")).toBe(row.get("padding"));
    expect(name.get("color")).toBe("var(--text)");
    expect([name.get("font-size"), name.get("font-weight")]).toEqual(["calc(var(--fs) + .5px)", "600"]);
    expect(css.tokens).toMatch(/--fs: 13\.5px;/);
    const close = decl(css.components, ".side-top > .tool[data-side-toggle]");
    expect([close.get("width"), close.get("height"), close.get("border-radius"), close.get("padding")]).toEqual(["32px", "32px", "8px", "0"]);
  });
  it("draws the mark 16px in text-2, never gold (gold is only 'needs you')", () => {
    expect(decl(css.components, ".side-mark").get("color")).toBe("var(--text-2)");
    const svg = decl(css.components, ".side-mark svg");
    expect([svg.get("width"), svg.get("height")]).toEqual(["16px", "16px"]);
  });
  it("New task's row has no rule left", () => {
    expect(() => decl(css.components, ".side-top > .nav-item")).toThrow("no .side-top > .nav-item rule");
  });
});
