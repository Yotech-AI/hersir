// GA-394 QA: the Computers rail left of the sidebar (HostRail, app.css's .host-rail) shows no scrollbar, and what sits on a
// tile's mark ends inside it, so nothing is cut off. The rail is a size-topbar wide column of the window's grid (44px at
// the default sizes, 4px less when compact, more with a larger interface: --ui-box, lib/appearance.ts). A tile is 40px,
// centred; its 32px mark (1px border) is centred in the tile, and the Inbox count, the connected dot and the corner icon
// are placed from the mark's padding box with a negative right. Each must end at or inside the rail's right edge, or the
// rail overflows sideways: a scrollbar before GA-394, a cut-off count or icon now that its overflow-x is hidden. Files are
// read from disk (Vitest hands .css back empty); node:fs comes in through a computed specifier, as in islands.test.ts.
import { describe, expect, it } from "vitest";
import { DEFAULTS, UI_SIZES, sizeVars, type Appearance } from "./appearance";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const css = { app: read("src/styles/app.css"), components: read("src/styles/components.css"), tokens: read("src/styles/tokens.css"), appearance: read("src/styles/appearance.css") };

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

/** The custom properties on :root: tokens.css's, then appearance.css's over them (its sizes grow with --ui-box). */
const rootVars = (): Record<string, string> => Object.fromEntries(
  [...decl(css.tokens, ":root"), ...decl(css.appearance, ":root")].filter(([k]) => k.startsWith("--")),
);

/** A CSS length in px: var() resolved from `vars` (or its fallback), then calc(), min(), max() and clamp() worked out. */
function px(expr: string, vars: Record<string, string>): number {
  let e = expr;
  for (let i = 0; i < 20 && e.includes("var("); i++) {
    e = e.replace(/var\((--[\w-]+)(?:\s*,\s*([^()]*))?\)/g, (_m, name: string, fallback: string | undefined) => {
      const v = vars[name] ?? fallback;
      if (v === undefined) throw new Error(`no value for ${name} in ${expr}`);
      return `(${v})`;
    });
  }
  const js = e.replace(/(\d*\.?\d+)px/g, "$1").replace(/\bcalc\(/g, "(").replace(/\b(max|min)\(/g, "Math.$1(");
  if (!/^[\d\s.+\-*/(),]*$/.test(js.replace(/Math\.(max|min)|clamp/g, ""))) throw new Error(`not a px length: ${expr}`);
  return new Function("clamp", `return (${js});`)((lo: number, v: number, hi: number) => Math.min(Math.max(lo, v), hi)) as number;
}

/** A shorthand's values at the top level (not inside calc() or var()). */
function words(value: string): string[] {
  const out: string[] = [];
  let depth = 0, cur = "";
  for (const ch of value) {
    if (ch === "(") depth++;
    if (ch === ")") depth--;
    if (ch === " " && depth === 0) { if (cur) out.push(cur); cur = ""; } else cur += ch;
  }
  if (cur) out.push(cur);
  return out;
}

describe("the Computers rail shows no scrollbar (GA-394)", () => {
  const rail = decl(css.app, ".host-rail");
  it("nothing makes it scroll sideways: overflow-x hidden", () => {
    expect(rail.get("overflow-x")).toBe("hidden");
  });
  it("with more computers than fit it still scrolls up and down, with the wheel or trackpad", () => {
    expect(rail.get("overflow-y")).toBe("auto");
    expect(rail.get("min-height")).toBe("0");
    expect(rail.get("overflow")).toBeUndefined();
  });
  it("without a bar: scrollbar-width none and the WebKit bar not shown, as the island tabs", () => {
    expect(rail.get("scrollbar-width")).toBe("none");
    expect(decl(css.app, ".host-rail::-webkit-scrollbar").get("display")).toBe("none");
    expect(decl(css.components, ".tabs.island-tabs").get("scrollbar-width")).toBe("none");
  });
});

describe("the Inbox count, the dot and the corner icons end inside the rail, whole (GA-394)", () => {
  const rail = decl(css.app, ".host-rail");
  const tile = decl(css.app, ".host-tile");
  const mark = decl(css.app, ".host-mark");
  const parts = {
    // the count grows to the left: 28px is three characters at its 10px (999, 99+) with its 4px padding either side
    "the Inbox count": { rule: decl(css.app, ".host-badge"), width: (v: Record<string, string>, r: Map<string, string>) => Math.max(px(r.get("min-width")!, v), 28) },
    "the connected dot": { rule: decl(css.app, ".host-dot"), width: (v: Record<string, string>, r: Map<string, string>) => px(r.get("width")!, v) },
    "the corner icon": { rule: decl(css.app, ".host-corner"), width: (v: Record<string, string>, r: Map<string, string>) => px(r.get("width")!, v) },
  };

  it("the rail is the window's first column, open or closed, with no padding at its sides; tiles and marks are centred", () => {
    const open = words(decl(css.app, ".app.has-rail").get("grid-template-columns")!)[0];
    expect(open).toBe("var(--size-topbar)");
    expect(words(decl(css.app, ".app.has-rail.side-closed").get("grid-template-columns")!)[0]).toBe(open);
    for (const p of ["padding", "padding-left", "padding-right", "padding-inline"]) expect(rail.get(p), p).toBeUndefined();
    expect(rail.get("align-items")).toBe("center");
    expect(tile.get("align-items")).toBe("center");
    expect(mark.get("position")).toBe("relative");
    for (const [name, { rule }] of Object.entries(parts)) {
      expect(rule.get("position"), name).toBe("absolute");
      expect(rule.get("right"), name).toBeDefined();
      expect(rule.get("left"), `${name} is placed from the right, so it grows to the left`).toBeUndefined();
    }
  });

  const cases = (["comfortable", "compact"] as const).flatMap((density) => UI_SIZES.map((ui) => ({ density, ui })));
  it.each(cases)("$density, the interface at $ui px", ({ density, ui }) => {
    const appearance: Appearance = { ...DEFAULTS, density, ui, glass: false };
    const vars = { ...rootVars(), ...sizeVars(appearance) } as Record<string, string>;
    const railW = px(words(decl(css.app, ".app.has-rail").get("grid-template-columns")!)[0]!, vars);
    const tileW = px(tile.get("width")!, vars);
    const tilePad = words(tile.get("padding")!);
    const tilePadX = px(tilePad[1] ?? tilePad[0]!, vars);
    const markW = px(mark.get("width")!, vars);
    const border = px(words(mark.get("border")!)[0]!, vars);
    // the mark's padding box (the absolute parts' containing block), from the rail's left edge
    const tileLeft = (railW - tileW) / 2;
    const markLeft = tileLeft + tilePadX + (tileW - 2 * tilePadX - markW) / 2;
    const boxRight = markLeft + markW - border;
    // the first tile's: the rail's and the tile's top padding, then the mark's border
    const boxTop = px(rail.get("padding-top")!, vars) + px(words(tile.get("padding")!)[0]!, vars) + border;
    // each part's own box (the dot's 2px ring is the background's colour, canvas-from, so it may meet the edge)
    for (const [name, { rule, width }] of Object.entries(parts)) {
      const right = boxRight - px(rule.get("right")!, vars);
      const left = right - width(vars, rule);
      expect.soft(right, `${name} ends at ${right}px in a ${railW}px rail (--ui-box ${vars["--ui-box"] ?? "0px"})`).toBeLessThanOrEqual(railW);
      expect.soft(left, `${name} starts at ${left}px`).toBeGreaterThanOrEqual(0);
      if (rule.has("top")) expect.soft(boxTop + px(rule.get("top")!, vars), `${name} on the first tile, from the rail's top`).toBeGreaterThanOrEqual(0);
    }
  });

  it("at the default sizes: the count ends where the corner icon does, 1px inside the 44px rail (the card's right -6px)", () => {
    const vars = { ...rootVars(), ...sizeVars({ ...DEFAULTS, glass: false }) } as Record<string, string>;
    expect(px(words(decl(css.app, ".app.has-rail").get("grid-template-columns")!)[0]!, vars)).toBe(44);
    // the mark's padding box ends at 2 (the tile's margin) + 4 (the mark in the tile) + 32 - 1 (its border) = 37
    expect(37 - px(parts["the Inbox count"].rule.get("right")!, vars)).toBe(43);
    expect(37 - px(parts["the corner icon"].rule.get("right")!, vars)).toBe(43);
    expect(37 - px(parts["the connected dot"].rule.get("right")!, vars)).toBe(40);
  });

  // GA-394's second round: compact's narrower rail pulls the count and the corner icon in; comfortable keeps them where the
  // first round put them, right -6px at every interface size, and compact moves them no further in than its edge
  it.each(UI_SIZES)("comfortable at %s px: the count and the corner icon stay at right -6px; compact ends them at the rail's edge", (ui) => {
    for (const name of ["the Inbox count", "the corner icon"] as const) {
      const rule = parts[name].rule;
      const comfortable = { ...rootVars(), ...sizeVars({ ...DEFAULTS, ui, glass: false }) } as Record<string, string>;
      expect(px(rule.get("right")!, comfortable), name).toBe(-6);
      const compact = { ...rootVars(), ...sizeVars({ ...DEFAULTS, ui, density: "compact", glass: false }) } as Record<string, string>;
      const railW = px(words(decl(css.app, ".app.has-rail").get("grid-template-columns")!)[0]!, compact);
      // the mark's padding box ends at half the rail plus half the mark less its 1px border: 16 - 1 = 15px right of centre
      const end = railW / 2 + 15 - px(rule.get("right")!, compact);
      expect(end, `${name} in the ${railW}px compact rail`).toBeLessThanOrEqual(railW);
      expect(end, `${name} in the ${railW}px compact rail, no further in than it must`).toBeGreaterThanOrEqual(Math.min(railW, railW / 2 + 21) - 1);
    }
  });
});
