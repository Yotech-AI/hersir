// HT-68 QA: a darker dark mode. Dark went darker through design/tokens.json only (tokens.css is made from it): the deepest
// surface lies between #0b0c0e and #111214, and the sidebar, the islands, the text box, cards and popovers go a step or
// two lighter, so the layers still read. Text, muted text and the accent colours keep WCAG AA (4.5:1) on each of the new
// surfaces, hover and selected too, and parts of the UI (the focus ring, the status glyphs) 3:1. Light is unchanged. Every
// pair is computed from tokens.css. Files are read from disk (Vitest hands .css back empty); node:fs comes in through a
// computed specifier, as in islands.test.ts.
import { describe, expect, it } from "vitest";
import { tokensCss, type Tokens } from "./tokensCss";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const tokensJson = JSON.parse(read("design/tokens.json")) as Tokens;
const tokensFile = read("src/styles/tokens.css");

type Theme = "dark" | "light";
type RGBA = [number, number, number, number];
/** A theme's block of tokens.css as name → raw value. */
function block(selector: string): Map<string, string> {
  const start = tokensFile.indexOf(selector);
  const body = tokensFile.slice(start, tokensFile.indexOf("}", start));
  return new Map([...body.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1] ?? "", (m[2] ?? "").trim()]));
}
const themes = { dark: block(':root, [data-theme="dark"]'), light: block('[data-theme="light"]') };
/** A token's value in a theme, aliases followed (light falls back to dark's, as the cascade does). */
function colour(theme: Theme, name: string): string {
  const v = themes[theme].get(`--${name}`) ?? themes.dark.get(`--${name}`);
  if (v === undefined) throw new Error(`--${name} isn't in tokens.css`);
  const alias = /^var\(--([\w-]+)\)$/.exec(v)?.[1];
  return alias ? colour(theme, alias) : v;
}
function rgba(v: string): RGBA {
  if (v.startsWith("#")) return [1, 3, 5].map((i) => parseInt(v.slice(i, i + 2), 16)).concat(1) as RGBA;
  const p = (v.match(/[\d.]+/g) ?? []).map(Number);
  return [p[0] ?? 0, p[1] ?? 0, p[2] ?? 0, p[3] ?? 1];
}
/** `top` painted over the opaque `under`. */
const over = (top: RGBA, under: RGBA): RGBA => [0, 1, 2].map((i) => (top[i] ?? 0) * top[3] + (under[i] ?? 0) * (1 - top[3])).concat(1) as RGBA;
// WCAG 2's relative luminance and contrast
const lum = (c: RGBA): number => {
  const [r, g, b] = c.slice(0, 3).map((x) => { const v = x / 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
  return 0.2126 * (r ?? 0) + 0.7152 * (g ?? 0) + 0.0722 * (b ?? 0);
};
const ratio = (a: RGBA, b: RGBA): number => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return ((x ?? 0) + 0.05) / ((y ?? 0) + 0.05); };

const dark = (name: string): RGBA => rgba(colour("dark", name));
/** Dark's surfaces as painted: hover is see-through, so it is measured on the island (rows), on float (a menu's rows) and on
 *  raised (a card's rows). */
const SURFACES: Record<string, RGBA> = {
  "canvas-from": dark("canvas-from"), side: dark("side"), island: dark("island"), sunk: dark("sunk"), float: dark("float"),
  raised: dark("raised"), bubble: dark("bubble"), selected: dark("selected"),
  "hover on the island": over(dark("hover"), dark("island")), "hover on float": over(dark("hover"), dark("float")),
  "hover on raised": over(dark("hover"), dark("raised")),
};
/** Every pair under `least`, as "fg on surface: ratio", so a failure names them all. */
function under(least: number, fgs: string[], surfaces: string[]): string[] {
  const out: string[] = [];
  for (const fg of fgs) for (const s of surfaces) {
    const bg = SURFACES[s];
    if (!bg) throw new Error(`no surface ${s}`);
    const r = ratio(dark(fg), bg);
    if (r < least) out.push(`${fg} on ${s}: ${r.toFixed(2)}`);
  }
  return out;
}
const ALL = Object.keys(SURFACES);
const ACCENTS = ["accent", "accent-hover", "live", "needs", "success", "warning", "danger"];

describe("a darker dark mode (HT-68)", () => {
  it("tokens.css is made from design/tokens.json", () => {
    expect(tokensFile).toBe(tokensCss(tokensJson));
  });

  it("the deepest surface is between #0b0c0e and #111214: the background, and the sidebar the window paints without the glass", () => {
    const [low, high] = [lum(rgba("#0b0c0e")), lum(rgba("#111214"))];
    for (const name of ["canvas-from", "canvas-to", "side"]) {
      const l = lum(dark(name));
      expect([name, l >= low && l <= high]).toEqual([name, true]);
    }
    expect(colour("dark", "canvas-from")).toBe("#0b0c0e");
    // nothing else in dark is darker than the background's top
    for (const s of ["side", "island", "sunk", "float", "raised", "bubble", "selected"]) expect([s, lum(dark(s)) > lum(dark("canvas-from"))]).toEqual([s, true]);
  });

  it("the sidebar, the islands, the text box, cards and popovers go a step or two lighter, in order, so the layers still read", () => {
    const order = ["canvas-from", "side", "island", "sunk", "float", "raised", "bubble", "selected"];
    const steps = order.slice(1).map((s, i) => [`${order[i]} < ${s}`, lum(dark(s)) > lum(dark(order[i] ?? ""))]);
    expect(steps).toEqual(steps.map(([name]) => [name, true]));
    // the page (island) is a step above the sidebar; cards and the text box (raised) and popovers (float) a clear step above
    // the page, as before (README: float 1.11 and raised 1.14 from the island)
    expect(ratio(dark("island"), dark("side"))).toBeGreaterThanOrEqual(1.03);
    expect(ratio(dark("float"), dark("island"))).toBeGreaterThanOrEqual(1.08);
    expect(ratio(dark("raised"), dark("island"))).toBeGreaterThanOrEqual(1.12);
    // and each is darker than it was on main before HT-68 (sidebar #141518, page #1a1b1e, cards #24262b, popovers #22242a)
    const before: Record<string, string> = { side: "#141518", island: "#1a1b1e", raised: "#24262b", float: "#22242a", sunk: "#202226", bubble: "#2a2c32", selected: "#2e3138" };
    for (const [s, was] of Object.entries(before)) expect([s, lum(dark(s)) < lum(rgba(was))]).toEqual([s, true]);
  });

  it("text and muted text (text-2) keep AA (4.5) on every dark surface, hover and selected too", () => {
    expect(under(4.5, ["text", "text-2"], ALL)).toEqual([]);
  });

  it("faint text (text-3: IDs, dates, hints) keeps AA (4.5) where its rule puts it, a hovered row on the island too", () => {
    expect(under(4.5, ["text-3"], ["canvas-from", "side", "island", "sunk", "float", "raised", "bubble", "hover on the island"])).toEqual([]);
    // its rule still keeps it off selected
    const usage = (tokensJson as unknown as { color: { tokens: { name: string; usage: string }[] } }).color.tokens.find((t) => t.name === "text-3")?.usage ?? "";
    expect(usage).toContain("not on selected");
  });

  it("the accent colours keep AA (4.5) as text on every dark surface, hover and selected too", () => {
    expect(under(4.5, ACCENTS, ALL)).toEqual([]);
  });

  it("the accent colours keep AA (4.5) on their own soft fill (a badge) on the island, raised and float", () => {
    const failing: string[] = [];
    for (const a of ["accent", "live", "needs", "success", "warning", "danger"]) for (const s of ["island", "raised", "float"]) {
      const r = ratio(dark(a), over(dark(`${a}-soft`), dark(s)));
      if (r < 4.5) failing.push(`${a} on ${a}-soft on ${s}: ${r.toFixed(2)}`);
    }
    expect(failing).toEqual([]);
    // the accent button's own text
    expect(ratio(dark("on-accent"), dark("accent"))).toBeGreaterThanOrEqual(4.5);
  });

  it("parts of the UI keep 3:1: the focus ring on every surface, the status glyphs on a row, a card and a rail, hovered or selected", () => {
    expect(under(3, ["focus"], ALL)).toEqual([]);
    const glyphs = ["st-backlog", "st-todo", "st-progress", "st-testing", "st-review", "st-done", "st-blocked", "st-cancelled"];
    expect(under(3, glyphs, ["side", "island", "sunk", "float", "raised", "bubble", "selected", "hover on the island"])).toEqual([]);
    // the cancelled glyph moved a hair lighter for this (hand-over: 3.03 on a selected row)
    expect(colour("dark", "st-cancelled")).toBe("#71757f");
    expect(ratio(dark("st-cancelled"), dark("selected"))).toBeCloseTo(3.03, 2);
  });

  // HT-145 moved the web app to hersir.dev's look: its bars take the PWA's own dark page (src/web/web-tokens.css), no
  // longer the desktop's canvas; src/web/theme.test.ts pins that. The desktop's canvas keeps its darker dark.
  it("the web app's bars take the PWA's dark page, not the desktop's canvas (HT-145)", () => {
    const page = /--page:\s*(#[0-9a-f]{6});/.exec(read("src/web/web-tokens.css"))?.[1];
    expect(page).toBe("#0f1114");
    expect(read("web.html")).toContain(`<meta name="theme-color" content="${page}" />`);
    const manifest = JSON.parse(read("public/manifest.webmanifest")) as { theme_color: string; background_color: string };
    expect([manifest.theme_color, manifest.background_color]).toEqual([page, page]);
    expect(read("src/web/main.ts")).toContain("followTheme();");
    expect(colour("dark", "canvas-from")).toBe("#0b0c0e");
  });

  it("light mode is unchanged: its surfaces, text and accents keep their values", () => {
    const LIGHT: Record<string, string> = {
      side: "#f3f4f7", island: "#fcfcfd", bg: "#fcfcfd", raised: "#ffffff", sunk: "#f3f4f6", bubble: "#eef0f4", float: "#ffffff",
      overlay: "#ffffff", hover: "#f0f2f5", selected: "#e6e9f0", line: "#e5e7eb", "line-2": "#d2d6dd", text: "#1c1e23",
      "text-2": "#5b616d", "text-3": "#636772", accent: "#3457a6", live: "#0b7d73", needs: "#995900", success: "#2c7a56",
      warning: "#756a18", danger: "#b5372c", "canvas-from": "#ebedf1", "canvas-to": "#e2ecf1", "canvas-glow": "#dce9f4",
      "glass-from": "rgba(235, 237, 241, 0.94)", "glass-to": "rgba(226, 236, 241, 0.94)", "glass-glow": "rgba(220, 233, 244, 0.94)",
      "scroll-thumb": "#caced3", "st-cancelled": "#8a8e98", "diff-fold": "#f1f3f8",
    };
    const got = Object.fromEntries(Object.keys(LIGHT).map((n) => [n, colour("light", n)]));
    expect(got).toEqual(LIGHT);
  });
});
