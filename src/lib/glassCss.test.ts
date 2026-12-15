// GA-292 QA: the glass behind the islands, in the window's settings and the styles (design/islands/README.md → The glass, and
// How it is built). The main window is transparent and asks for vibrancy (macOS) and Mica (Windows 11) when it is made, with
// macOSPrivateApi and the tauri feature it needs, and the right to change its effects; the UI asks glass_support which blur the
// system gives. With html.glass the page is see-through and the body paints the notes' gradient at 92% in dark and 94% in
// light (86% until HT-37, whose lighter text-2 needed more); without it, the background is GA-290's opaque gradient. The islands and what floats stay opaque, and text on the
// glass keeps AA over a white and a black desktop (the notes' worst cases). HT-38 (Figma hersir-slim, the flat window): with
// the glass on, only the sidebar is see-through (.side has no fill over the body's tint) and the pages, the onboarding and what
// floats stay solid; with it off everything is solid, .app one flat bg. Files are read from disk (Vitest hands .css back
// empty); node:fs comes in through a computed specifier, as in islands.test.ts.
import { describe, expect, it } from "vitest";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const islandsMd = read("design/islands/README.md");
const tokensFile = read("src/styles/tokens.css");
const STYLES = ["app.css", "components.css", "terminal.css", "changes.css", "appearance.css", "screenshots.css", "onboarding.css"];
const css = Object.fromEntries(STYLES.map((f) => [f, read(`src/styles/${f}`)]));

/** The style rules of a stylesheet: each selector of a list on its own, with its declarations. */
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
const all = STYLES.flatMap((f) => rules(css[f] ?? "").map((r) => ({ ...r, file: f })));
/** The declarations of the rules for exactly `selector` in `file`, merged in order. */
function decl(file: string, selector: string): Map<string, string> {
  const found = rules(css[file] ?? "").filter((r) => r.selector === selector);
  if (!found.length) throw new Error(`no ${selector} in ${file}`);
  return new Map(found.flatMap((r) => [...r.decl]));
}

/** `--name: value;` declarations of the first block whose selector is exactly `selector`. */
function block(text: string, selector: string): Map<string, string> {
  const at = text.indexOf(`${selector} {`);
  if (at < 0) throw new Error(`no ${selector} block`);
  const body = text.slice(text.indexOf("{", at) + 1, text.indexOf("}", at)).replace(/\/\*[\s\S]*?\*\//g, "");
  return new Map([...body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)].map((m) => [m[1] ?? "", (m[2] ?? "").trim()]));
}
const themes = { dark: block(tokensFile, ':root, [data-theme="dark"]'), light: block(tokensFile, '[data-theme="light"]') };
type Theme = keyof typeof themes;
/** A colour's value in a theme, aliases followed (light falls back to dark's). */
function colour(theme: Theme, name: string): string {
  const value = (theme === "light" ? themes.light.get(name) : undefined) ?? themes.dark.get(name);
  if (value === undefined) throw new Error(`${name} isn't in tokens.css`);
  const alias = /^var\((--[\w-]+)\)$/.exec(value);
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
// WCAG 2's contrast
const lum = (c: RGBA) => 0.2126 * ch(c[0]) + 0.7152 * ch(c[1]) + 0.0722 * ch(c[2]);
function ch(v: number) { const c = v / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; }
const contrast = (a: RGBA, b: RGBA) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return ((x ?? 0) + 0.05) / ((y ?? 0) + 0.05); };
const WHITE: RGBA = [255, 255, 255, 1];
const BLACK: RGBA = [0, 0, 0, 1];

describe("the window (src-tauri)", () => {
  const conf = JSON.parse(read("src-tauri/tauri.conf.json")) as { app: { windows: Record<string, unknown>[]; macOSPrivateApi?: boolean } };
  const main = conf.app.windows.find((w) => w.label === "main") ?? {};
  it("is transparent, with macOSPrivateApi and tauri's macos-private-api feature it needs", () => {
    expect(conf.app.windows).toHaveLength(1);
    expect(main.transparent).toBe(true);
    expect(conf.app.macOSPrivateApi).toBe(true);
    expect(read("src-tauri/Cargo.toml")).toMatch(/^tauri = \{ version = "~2\.12", features = \[[^\]]*"macos-private-api"[^\]]*\] \}$/m);
    // the rest of the window as GA-290 left it
    expect(main).toMatchObject({ title: "Hersir", width: 1440, height: 900, minWidth: 900, minHeight: 600 });
  });
  it("asks for vibrancy under the window's background (macOS) and Mica (Windows 11) when it is made, active with the window", () => {
    expect(main.windowEffects).toEqual({ effects: ["underWindowBackground", "mica"], state: "followsWindowActiveState" });
  });
  it("may change its effects (setEffects, clearEffects), and the UI asks glass_support which blur the system gives", () => {
    expect(JSON.parse(read("src-tauri/capabilities/default.json")).permissions).toContain("core:window:allow-set-effects");
    expect(read("src-tauri/src/lib.rs")).toMatch(/generate_handler!\[[^\]]*\bglass::glass_support\b/);
    const api = read("src/api.ts");
    expect(api).toContain('invoke<"vibrancy" | "mica" | "compositor" | "none">("glass_support")');
    expect(api).toContain("getCurrentWindow().setEffects(effects) : getCurrentWindow().clearEffects()");
  });
  it("glass.rs answers vibrancy on macOS, Mica from Windows 11's build 22000, Hyprland's compositor by HYPRLAND_INSTANCE_SIGNATURE", () => {
    const rs = read("src-tauri/src/glass.rs");
    expect(rs).toMatch(/#\[cfg\(target_os = "macos"\)\]\s*return "vibrancy";/);
    expect(rs).toMatch(/#\[cfg\(windows\)\]\s*return if windows_version::OsVersion::current\(\)\.build >= 22000 \{ "mica" \} else \{ "none" \};/);
    expect(rs).toContain('std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")');
  });
  it("starts the glass right after the appearance, before anything is drawn (main.tsx)", () => {
    const main = read("src/main.tsx");
    expect(main.indexOf("startGlass();")).toBeGreaterThan(main.indexOf("applyAppearance(document.documentElement, getAppearance());"));
    expect(main.indexOf("startGlass();")).toBeLessThan(main.indexOf("onboardingPending()"));
  });
});

describe("the background", () => {
  const gradient = (glow: string, from: string, to: string) =>
    `radial-gradient(ellipse 60% 75% at 0 0, var(--${glow}) 45%, transparent), linear-gradient(180deg, var(--${from}), var(--${to}))`;
  it("without the glass: everything solid, .app one flat bg (HT-38), the sidebar side, html and body bg", () => {
    expect(decl("app.css", ".app").get("background")).toBe("var(--bg)");
    expect(decl("components.css", ".side").get("background")).toBe("var(--side)");
    expect(decl("app.css", ".main").get("background")).toBe("var(--bg)");
    expect(decl("components.css", "html").get("background")).toBe("var(--bg)");
    expect(decl("components.css", "body").get("background")).toBe("var(--bg)");
    for (const t of ["dark", "light"] as const) {
      for (const name of ["--bg", "--side", "--island"]) expect([t, name, rgba(colour(t, name))[3]]).toEqual([t, name, 1]);
    }
  });
  it("with the glass (html.glass): the window is see-through, the body paints the notes' tint, and only the sidebar lets it through (HT-38)", () => {
    expect(decl("app.css", "html.glass").get("background")).toBe("transparent");
    expect(decl("app.css", "html.glass body").get("background")).toBe(gradient("glass-glow", "glass-from", "glass-to"));
    expect(decl("app.css", "html.glass .app").get("background")).toBe("none");
    expect(decl("app.css", "html.glass .side").get("background")).toBe("transparent");
    // the flat window's notes (Now: one flat window): the body's tint, with the glass tokens, and the sidebar see-through
    const flat = islandsMd.slice(islandsMd.indexOf("## Now: one flat window"), islandsMd.indexOf("## Round 3"));
    const notes = /html\.glass body \{\s*background:\s*([^;]+);/.exec(flat)?.[1]?.replace(/\s+/g, " ").trim();
    expect(notes).toBe(gradient("glass-glow", "glass-from", "glass-to"));
    expect(flat).toContain("With it on, **the sidebar is the see-through part**");
    expect(flat).toMatch(/html\.glass, html\.glass \.app, html\.glass \.side \{ background: transparent; \}/);
    // no blur in CSS: backdrop-filter can't reach the desktop behind a window
    for (const r of all.filter((x) => x.selector.startsWith("html.glass"))) expect([r.selector, r.decl.has("backdrop-filter")]).toEqual([r.selector, false]);
  });
  it("the glass is the gradient at 92% in dark and 94% in light (HT-37): canvas-from, canvas-to and canvas-glow as glass", () => {
    for (const [t, alpha] of [["dark", 0.92], ["light", 0.94]] as const) {
      for (const n of ["from", "to", "glow"]) {
        const glass = rgba(colour(t, `--glass-${n}`));
        expect([t, n, glass[3]]).toEqual([t, n, alpha]);
        expect([t, n, glass.slice(0, 3)]).toEqual([t, n, rgba(colour(t, `--canvas-${n}`)).slice(0, 3)]);
      }
    }
  });
  it("html.glass touches only html, body, .app and .side: the pages, the onboarding, menus, popovers, the palette and drawers keep their solid fills", () => {
    const glassRules = all.filter((r) => r.selector.startsWith("html.glass"));
    expect(glassRules.map((r) => r.selector).sort()).toEqual(["html.glass", "html.glass .app", "html.glass .side", "html.glass body"]);
    // the main column and the page paint solid bg over the tint (HT-38: 'the pages keep their solid fill')
    expect(decl("app.css", ".main").get("background")).toBe("var(--bg)");
    expect(decl("app.css", ".page-island").get("background")).toBe("var(--bg)");
    for (const sel of [".pop", ".pal", ".drawer", ".toast", ".ask"]) {
      const fills = all.filter((r) => r.selector === sel).map((r) => r.decl.get("background")).filter(Boolean);
      expect([sel, fills]).toEqual([sel, ["var(--float)"]]);
    }
    for (const t of ["dark", "light"] as const) {
      for (const name of ["--island", "--float", "--raised", "--bg", "--side"]) expect([t, name, rgba(colour(t, name))[3]]).toEqual([t, name, 1]);
    }
  });
  it("the first start's onboarding is solid with the glass on and off (HT-38: flat bg, as every page)", () => {
    expect(decl("onboarding.css", ".onb").get("background")).toBe("var(--bg)");
    expect(decl("onboarding.css", ".onb-island").get("background")).toBe("var(--bg)");
    // no html.glass rule reaches the onboarding, so the body's tint never shows through it
    expect(all.filter((r) => r.selector.startsWith("html.glass") && r.selector.includes(".onb")).map((r) => [r.file, r.selector])).toEqual([]);
    for (const t of ["dark", "light"] as const) expect([t, rgba(colour(t, "--bg"))[3]]).toEqual([t, 1]);
  });
});

describe("text on the glass stays readable over a light and a dark desktop (the notes' worst cases)", () => {
  /** text-2 and text at the top, the bottom and in the glow of the glass over a desktop of `desktop`. */
  function on(t: Theme, desktop: RGBA) {
    const top = over(rgba(colour(t, "--glass-from")), desktop);
    const bottom = over(rgba(colour(t, "--glass-to")), desktop);
    const glow = over(rgba(colour(t, "--glass-glow")), top);
    const text2 = rgba(colour(t, "--text-2"));
    const text = rgba(colour(t, "--text"));
    return { text2: [contrast(text2, top), contrast(text2, bottom), contrast(text2, glow)], text: [contrast(text, top), contrast(text, bottom)] };
  }
  it("keeps text and text-2 at AA (4.5) in both themes over white and black", () => {
    for (const t of ["dark", "light"] as const) {
      for (const [name, desktop] of [["white", WHITE], ["black", BLACK]] as const) {
        const c = on(t, desktop);
        for (const v of [...c.text2, ...c.text]) expect([t, name, v >= 4.5]).toEqual([t, name, true]);
      }
    }
  });
  // HT-38: with the glass on, the sidebar is see-through, so its text sits on the glass as the top bar's did. The notes keep
  // faint text and icons there at text-2 (design/islands/README.md → Contrast: 'text-3 3.51 (3.43 at the bottom), so on the
  // background faint text and icons are text-2', and light's 4.23 / 4.13 'so text-2 there too'). The sidebar's faint text
  // (a section's label, a row's standing, the fold tag) is text-3: on the glass it has to keep AA like the rest, and its
  // icons 3:1.
  it("text in the see-through sidebar keeps AA (4.5) over a white and a black desktop, its icons 3:1 (HT-38)", () => {
    const sideVars = all.filter((r) => r.selector === "html.glass .side").flatMap((r) => [...r.decl]).filter(([k]) => k.startsWith("--"));
    /** A colour value in theme t, with what html.glass .side sets for its custom properties. */
    const value = (t: Theme, v: string): RGBA => {
      const name = /^var\((--[\w-]+)\)$/.exec(v)?.[1];
      if (!name) return rgba(v);
      const own = sideVars.find(([k]) => k === name)?.[1];
      return own ? value(t, own) : rgba(colour(t, name));
    };
    const faint = all.filter((r) => r.file !== "onboarding.css" && /^(\.side\b|\.nav-(item|label)\b)/.test(r.selector) && r.decl.get("color") === "var(--text-3)");
    expect(faint.length).toBeGreaterThan(0);
    const failing: string[] = [];
    for (const r of faint) {
      // the colour it has with the glass on: an html.glass rule for it, or its own
      const glass = all.filter((x) => x.selector.startsWith("html.glass ") && x.selector.endsWith(r.selector)).map((x) => x.decl.get("color")).find(Boolean);
      const icon = /(\.icon|svg|button)$/.test(r.selector);
      for (const t of ["dark", "light"] as const) {
        for (const [dn, desktop] of [["white", WHITE], ["black", BLACK]] as const) {
          const top = over(rgba(colour(t, "--glass-from")), desktop), bottom = over(rgba(colour(t, "--glass-to")), desktop), glow = over(rgba(colour(t, "--glass-glow")), top);
          const ink = value(t, glass ?? "var(--text-3)");
          const least = Math.min(...[top, bottom, glow].map((under) => contrast(ink, under)));
          if (least < (icon ? 3 : 4.5)) failing.push(`${r.file} ${r.selector}: ${least.toFixed(2)} in ${t} over ${dn}`);
        }
      }
    }
    expect(failing).toEqual([]);
  });

  // HT-68 took the dark glass darker on purpose: over white, text-2 went from HT-37's 4.94, 4.82 and 5.06 (text 9.48) to the
  // figures below; the notes keep HT-37's and say they are from before HT-68. Light is unchanged.
  it("measures what the notes measure: dark glass over white (darker since HT-68), light glass over black (HT-37's figures)", () => {
    const dark = on("dark", WHITE);
    expect(dark.text2[0]).toBeCloseTo(7.04, 1);
    expect(dark.text2[1]).toBeCloseTo(6.93, 1);
    expect(dark.text2[2]).toBeCloseTo(7.62, 1);
    expect(dark.text[0]).toBeCloseTo(13.52, 1);
    const light = on("light", BLACK);
    expect(light.text2[0]).toBeCloseTo(4.65, 1);
    expect(light.text2[1]).toBeCloseTo(4.55, 1);
    expect(light.text2[2]).toBeCloseTo(5.01, 1);
    expect(light.text[0]).toBeCloseTo(12.47, 1);
    // the notes give the same figures, and say why the light glass went from 86% to 94%
    const contrastMd = islandsMd.slice(islandsMd.indexOf("**The glass, the worst case.**"), islandsMd.indexOf("**The islands keep their edge"));
    for (const s of ["text-2 4.94 at the top, 4.82 at", "5.06 in the glow; text 9.48", "Light glass over black: text-2 4.65, 4.55, 5.01 in the glow; text 12.47",
      "raised the light glass to 94%"]) expect(contrastMd.replace(/\s+/g, " ")).toContain(s);
    expect(islandsMd.replace(/\s+/g, " ")).toContain("Light is unchanged. The figures below are from before HT-68.");
  });
  it("at round 3's 86% the card's light text-2 would fall under AA over black, and 93% would still miss it at the bottom", () => {
    const text2 = rgba(colour("light", "--text-2"));
    const at = (alpha: number) => over([...rgba(colour("light", "--glass-to")).slice(0, 3), alpha] as RGBA, BLACK);
    expect(contrast(text2, at(0.86))).toBeLessThan(4.5);
    expect(contrast(text2, at(0.93))).toBeLessThan(4.5);
    expect(contrast(text2, at(0.94))).toBeGreaterThanOrEqual(4.5);
  });
});

describe("docs/settings.md", () => {
  it("describes Background → Glass: the desktop through the sidebar (HT-38), on by default on macOS and Windows 11, off on Linux, and when it stays solid", () => {
    const md = read("docs/settings.md");
    expect(md).toContain("| Appearance | The font, text sizes, theme and density, and the glass behind the panels |");
    const glass = md.slice(md.indexOf("- **Background → Glass:**"), md.indexOf("\n", md.indexOf("- **Background → Glass:**")));
    for (const s of ["Show the desktop through the sidebar", "The window is one flat surface; with this on, the sidebar is see-through",
      "The pages, the side panel, menus and drawers stay solid", "On by default on macOS (vibrancy) and Windows 11 (Mica)", "Off by default on Linux",
      "Hyprland", "reduced transparency, the sidebar stays solid"]) expect(glass).toContain(s);
    expect(glass).not.toContain("through the background");
  });
});
