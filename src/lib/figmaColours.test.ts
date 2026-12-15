// HT-37 QA: Figma's colours (hersir-slim, file key uStrIKa2bSfsop3c9hX3dG) in dark and light. tokens.css is made from
// design/tokens.json and has every value the card lists, in both themes; sunk and bubble are new in both; text-3 keeps its
// own value (Figma's is under 4.5:1); the tokens the card keeps (float, selected, live, warning, the canvas and the glass, the
// statuses and labels) keep round 3's; the font stays Atkinson Hyperlegible Next with Inter a choice in Settings →
// Appearance; and the new colours keep the contrast the tokens' own rules ask for. Files are read from disk (Vitest hands
// .css back empty); node:fs comes in through a computed specifier, as in islands.test.ts.
import { describe, expect, it } from "vitest";
import { tokensCss, type Tokens } from "./tokensCss";
import { FONTS } from "./appearance";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const tokensJson = JSON.parse(read("design/tokens.json")) as Tokens & { type: { families: Record<string, string> } };
const tokensFile = read("src/styles/tokens.css");

/** `--name: value;` declarations of the first block whose selector is exactly `selector`. */
function block(selector: string): Map<string, string> {
  const at = tokensFile.indexOf(`${selector} {`);
  if (at < 0) throw new Error(`no ${selector} block`);
  const body = tokensFile.slice(tokensFile.indexOf("{", at) + 1, tokensFile.indexOf("}", at)).replace(/\/\*[\s\S]*?\*\//g, "");
  return new Map([...body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)].map((m) => [m[1] ?? "", (m[2] ?? "").trim()]));
}
const themes = { dark: block(':root, [data-theme="dark"]'), light: block('[data-theme="light"]') };
type Theme = keyof typeof themes;
/** A colour's value in a theme, aliases followed (light falls back to dark's, as the CSS cascade does). */
function colour(theme: Theme, name: string): string {
  const value = (theme === "light" ? themes.light.get(`--${name}`) : undefined) ?? themes.dark.get(`--${name}`);
  if (value === undefined) throw new Error(`--${name} isn't in tokens.css`);
  const alias = /^var\(--([\w-]+)\)$/.exec(value);
  return alias ? colour(theme, alias[1] ?? "") : value;
}
type RGBA = [number, number, number, number];
function rgba(value: string): RGBA {
  const hex = /^#([0-9a-f]{6})$/i.exec(value);
  if (hex) return [0, 2, 4].map((i) => parseInt((hex[1] ?? "").slice(i, i + 2), 16)).concat(1) as RGBA;
  const fn = /^rgba\((\d+),\s*(\d+),\s*(\d+),\s*([\d.]+)\)$/.exec(value);
  if (!fn) throw new Error(`not a colour: ${value}`);
  return [Number(fn[1]), Number(fn[2]), Number(fn[3]), Number(fn[4])];
}
/** `top` painted over the opaque `under`. */
const over = (top: RGBA, under: RGBA): RGBA => [0, 1, 2].map((i) => (top[i] ?? 0) * top[3] + (under[i] ?? 0) * (1 - top[3])).concat(1) as RGBA;
const lum = (c: RGBA): number => {
  const [r, g, b] = c.slice(0, 3).map((x) => { const v = x / 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
  return 0.2126 * (r ?? 0) + 0.7152 * (g ?? 0) + 0.0722 * (b ?? 0);
};
const ratio = (a: RGBA, b: RGBA): number => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return ((x ?? 0) + 0.05) / ((y ?? 0) + 0.05); };
/** A surface as painted on the island (hover is see-through in dark). */
const surface = (theme: Theme, name: string): RGBA => over(rgba(colour(theme, name)), rgba(colour(theme, "island")));
const contrast = (theme: Theme, fg: string, bg: string): number => ratio(rgba(colour(theme, fg)), surface(theme, bg));

// The card's Build, steps 1 and 2, word for word; HT-68 (a darker dark mode) took dark's surfaces and lines darker on purpose
const DARK: Record<string, string> = {
  island: "#141518", bg: "#141518", side: "#0f1012", raised: "#1f2125", sunk: "#191a1e", bubble: "#24262b",
  hover: "rgba(232, 233, 236, 0.075)", line: "#282a2f", "line-2": "#3c3f46", text: "#e8e9ec", "text-2": "#a5aab4",
  accent: "#8faaf0", "accent-hover": "#a9bff7", focus: "#a9bff7", "accent-soft": "rgba(143, 170, 240, 0.14)", "on-accent": "#10141f",
  success: "#7cc8a4", "success-soft": "rgba(124, 200, 164, 0.16)", danger: "#f08b80", "danger-soft": "rgba(240, 139, 128, 0.13)",
  needs: "#e0a352", "needs-soft": "rgba(224, 163, 82, 0.16)", "st-testing": "#b6a3f5", "c-violet": "#b6a3f5",
};
const LIGHT: Record<string, string> = {
  island: "#fcfcfd", bg: "#fcfcfd", raised: "#ffffff", sunk: "#f3f4f6", bubble: "#eef0f4", line: "#e5e7eb", "line-2": "#d2d6dd",
  text: "#1c1e23", "text-2": "#5b616d", accent: "#3457a6", "accent-hover": "#2d4d96", focus: "#2d4d96", "on-accent": "#ffffff",
  success: "#2c7a56", "success-soft": "rgba(44, 122, 86, 0.12)", danger: "#b5372c",
};
// Step 4: what the card keeps at round 3's values (the developer moved light needs and needs-soft a hair, see below, and the
// light glass's opacity to keep a check passing)
const KEPT: Record<string, [string, string]> = {
  // HT-68 took dark float, selected, the canvas and the glass darker on purpose; light keeps them
  float: ["#1c1e22", "#ffffff"], overlay: ["#1c1e22", "#ffffff"], selected: ["#292c32", "#e6e9f0"],
  live: ["#2fd3c6", "#0b7d73"], "live-soft": ["rgba(47, 211, 198, 0.13)", "rgba(11, 125, 115, 0.10)"],
  warning: ["#dcd839", "#756a18"], "warning-soft": ["rgba(220, 216, 57, 0.13)", "rgba(117, 106, 24, 0.10)"],
  "canvas-from": ["#0b0c0e", "#ebedf1"], "canvas-to": ["#0a0e11", "#e2ecf1"], "canvas-glow": ["#111820", "#dce9f4"],
  "canvas-hover": ["rgba(255, 255, 255, 0.07)", "rgba(20, 22, 27, 0.07)"],
  // the glass keeps its colours and dark keeps 92%; light went from 86% to 94% (fix round 1) so text-2 keeps AA over black
  "glass-from": ["rgba(11, 12, 14, 0.92)", "rgba(235, 237, 241, 0.94)"], "glass-to": ["rgba(10, 14, 17, 0.92)", "rgba(226, 236, 241, 0.94)"],
  "glass-glow": ["rgba(17, 24, 32, 0.92)", "rgba(220, 233, 244, 0.94)"],
  "st-backlog": ["#8a8e98", "#7f838d"], "st-todo": ["#60a5fa", "#2563eb"], "st-progress": ["#dcd839", "#756a18"],
  "c-blue": ["#6f97ff", "#6f97ff"], "c-teal": ["#3fb8a0", "#3fb8a0"], "c-yellow": ["#e3bd3c", "#e3bd3c"], "c-orange": ["#f29a4a", "#f29a4a"],
  "c-pink": ["#e77ab3", "#e77ab3"], "c-red": ["#f2706b", "#f2706b"],
  // light keeps what the card doesn't list for it
  "light:side": ["", "#f3f4f7"], "light:hover": ["", "#f0f2f5"], "light:accent-soft": ["", "rgba(47, 91, 219, 0.10)"],
  "light:danger-soft": ["", "rgba(201, 53, 48, 0.10)"], "light:st-testing": ["", "#7c4ddb"],
};

describe("Figma's colours (HT-37)", () => {
  it("tokens.css is made from design/tokens.json", () => {
    expect(tokensFile).toBe(tokensCss(tokensJson));
  });

  it("has every dark value of the card", () => {
    for (const [name, value] of Object.entries(DARK)) expect([name, colour("dark", name)]).toEqual([name, value]);
    // bg stays an alias of the island, as round 3 set
    expect(themes.dark.get("--bg")).toBe("var(--island)");
  });

  it("has every light value of the card", () => {
    for (const [name, value] of Object.entries(LIGHT)) expect([name, colour("light", name)]).toEqual([name, value]);
  });

  it("has sunk and bubble in both themes, each with its own light value", () => {
    for (const name of ["--sunk", "--bubble"]) {
      expect([name, themes.dark.has(name), themes.light.has(name)]).toEqual([name, true, true]);
      expect(themes.light.get(name)).not.toBe(themes.dark.get(name));
    }
    // a step below raised in dark, bubble a step above it
    expect(lum(rgba(colour("dark", "sunk")))).toBeLessThan(lum(rgba(colour("dark", "raised"))));
    expect(lum(rgba(colour("dark", "bubble")))).toBeGreaterThan(lum(rgba(colour("dark", "raised"))));
  });

  it("keeps text-3 at #8a8e98 in dark and #636772 in light, at 4.5:1 on the island, side, raised, float and sunk", () => {
    expect([colour("dark", "text-3"), colour("light", "text-3")]).toEqual(["#8a8e98", "#636772"]);
    for (const t of ["dark", "light"] as const) {
      for (const s of ["island", "side", "raised", "float", "sunk"]) expect([t, s, contrast(t, "text-3", s) >= 4.5]).toEqual([t, s, true]);
    }
  });

  it("keeps every other token the card names at its value", () => {
    for (const [key, [dark, light]] of Object.entries(KEPT)) {
      const name = key.replace(/^light:/, "");
      if (!key.startsWith("light:")) expect([name, "dark", colour("dark", name)]).toEqual([name, "dark", dark]);
      expect([name, "light", colour("light", name)]).toEqual([name, "light", light]);
    }
    // the one move beyond the card (hand-over): light needs a hair yellower so danger keeps 35° of hue from it
    expect([colour("light", "needs"), colour("light", "needs-soft")]).toEqual(["#995900", "rgba(153, 89, 0, 0.08)"]);
  });

  it("keeps the font: Atkinson Hyperlegible Next by default, Inter still a choice in Settings → Appearance", () => {
    expect(tokensJson.type.families.sans).toBe('"Atkinson Hyperlegible Next", system-ui, sans-serif');
    expect(tokensFile).toContain('--font-sans: "Atkinson Hyperlegible Next", system-ui, sans-serif;');
    expect(FONTS.map((f) => f.name)).toContain("Inter");
    expect(read("src/styles/appearance.css")).toContain('[data-font="inter"] { --font-sans: "Inter", system-ui, sans-serif;');
  });

  it("reads as the tokens' rules ask: text and text-2 at 4.5 on every surface, the states and accent as text on bg and raised", () => {
    for (const t of ["dark", "light"] as const) {
      for (const s of ["island", "side", "raised", "float", "sunk", "bubble", "hover", "selected"]) {
        for (const fg of ["text", "text-2"]) expect([t, fg, s, contrast(t, fg, s) >= 4.5]).toEqual([t, fg, s, true]);
      }
      for (const fg of ["accent", "needs", "success", "danger"]) {
        for (const s of ["bg", "raised"]) expect([t, fg, s, contrast(t, fg, s) >= 4.5]).toEqual([t, fg, s, true]);
      }
      // text on a primary button, and its hover
      for (const s of ["accent", "accent-hover"]) expect([t, s, contrast(t, "on-accent", s) >= 4.5]).toEqual([t, s, true]);
    }
  });

  it("keeps the focus ring at 3:1 or more on every surface", () => {
    for (const t of ["dark", "light"] as const) {
      for (const s of ["island", "side", "raised", "float", "sunk", "bubble", "hover", "selected", "canvas-from", "canvas-to", "canvas-glow"]) {
        expect([t, s, contrast(t, "focus", s) >= 3]).toEqual([t, s, true]);
      }
    }
  });
});
