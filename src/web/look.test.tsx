// HT-145 QA: the PWA's look, against design/pwa-2/README.md's *The look*, word for word. The colour table's 19 roles with
// their dark and light values are in src/web/web-tokens.css; the type table's seven styles; the radius, spacing, button and
// dot sizes; the status dot's five meanings; one icon component (Icon.tsx) that draws 16, 18, 20 or 22 px with a 1.5 px
// stroke, never filled and in the colour of its text; no text under 13 px and 16 px fields in the web build's own CSS; the
// tokens load only in the web build, so the desktop's look doesn't change. Files are read from disk (Vitest hands .css
// back empty); node:fs comes in through a computed specifier, as in rebrand.test.ts.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { ArrowLeft, ChevronRight, CircleCheck, Send } from "lucide-react";
import { describe, expect, it } from "vitest";
import { Icon, STROKE, strokeAt, type IconSize } from "./Icon";
import { StatusDot, type Status } from "./StatusDot";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const readme = read("design/pwa-2/README.md");
const tokens = read("src/web/web-tokens.css");
const webCss = read("src/web/web.css");

/** A block of web-tokens.css as name → value: the first rule whose selector starts with `selector`. */
function block(selector: string): Map<string, string> {
  const at = tokens.indexOf(`${selector}`);
  expect(at, `${selector} in web-tokens.css`).toBeGreaterThanOrEqual(0);
  const body = tokens.slice(tokens.indexOf("{", at) + 1, tokens.indexOf("}", at));
  return new Map([...body.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1] ?? "", (m[2] ?? "").trim()]));
}
const dark = block(':root:not([data-theme]), html[data-theme="dark"]');
const light = block('html[data-theme="light"]');

/** A section of the README's *The look*, from its heading to the next. */
function section(heading: string): string {
  const at = readme.indexOf(heading);
  expect(at, heading).toBeGreaterThanOrEqual(0);
  const next = readme.indexOf("\n### ", at + heading.length);
  return readme.slice(at, next < 0 ? undefined : next);
}

/** The README's colour table: role → dark and light. */
const COLOURS = [...section("### Colours").matchAll(/^\| `([\w-]+)` \| [^|]+ \| `(#[0-9a-f]+)` \| `(#[0-9a-f]+)` \|/gm)]
  .map((m) => ({ role: m[1] ?? "", dark: m[2] ?? "", light: m[3] ?? "" }));

describe("the colours (HT-145)", () => {
  it("the README's table has the card's roles", () => {
    // on-accent has no row of its own: the accent row says yt/on-colour #ffffff
    expect(COLOURS.map((c) => c.role)).toEqual(["page", "raised", "raised-2", "float", "line", "text", "text-2", "text-3", "accent",
      "accent-text", "needs", "needs-soft", "live", "live-soft", "success", "danger", "danger-fill"]);
    expect(section("### Colours")).toContain("`on-accent` yt/on-colour `#ffffff`");
  });

  it("every role has the README's dark and light value, word for word", () => {
    for (const c of COLOURS) {
      expect([c.role, dark.get(`--${c.role}`)]).toEqual([c.role, c.dark]);
      expect([c.role, light.get(`--${c.role}`)]).toEqual([c.role, c.light]);
    }
    expect([dark.get("--on-accent"), light.get("--on-accent")]).toEqual(["#ffffff", "#ffffff"]);
    expect([dark.get("color-scheme"), light.get("color-scheme")]).toEqual([undefined, undefined]);
    expect(tokens).toMatch(/html\[data-theme="dark"\] \{\s*color-scheme: dark;/);
    expect(tokens).toMatch(/html\[data-theme="light"\] \{\s*color-scheme: light;/);
  });

  it("teal is only live and gold only needs: no other role takes their colour", () => {
    for (const [theme, values] of [["dark", dark], ["light", light]] as const) {
      const live = values.get("--live"), needs = values.get("--needs");
      for (const [name, v] of values) {
        if (!/^--(live|needs)(-soft)?$/.test(name)) {
          expect([theme, name, v.startsWith(live ?? "?")]).toEqual([theme, name, false]);
          expect([theme, name, v.startsWith(needs ?? "?")]).toEqual([theme, name, false]);
        }
      }
    }
  });
});

describe("the type, radius, spacing and sizes (HT-145)", () => {
  /** The README's type table: style → size, line, letter spacing (%), weight. */
  const TYPE = [...section("### Type").matchAll(/^\| (\w+) \| [^|]+ \| (\d+) \/ ([\d.]+), ([−+-][\d.]+)% \| (?:Geist )?(\d+) \|/gm)]
    .map((m) => ({ style: (m[1] ?? "").toLowerCase(), size: m[2], line: m[3], spacing: Number((m[4] ?? "").replace("−", "-")), weight: m[5] }));

  it("the seven styles have the README's size, line height, letter spacing and weight", () => {
    const font = block(":root:not([data-theme]), html[data-theme] {\n  /* Inter");
    expect(TYPE.map((t) => t.style)).toEqual(["hero", "title", "body", "label", "meta", "mono", "logo"]);
    for (const t of TYPE) {
      const family = t.style === "mono" ? "var(--font-mono)" : t.style === "logo" ? "var(--font-logo)" : "var(--font-sans)";
      expect([t.style, font.get(`--type-${t.style}`)]).toEqual([t.style, `${t.weight} ${t.size}px/${t.line} ${family}`]);
      expect([t.style, Number.parseFloat(font.get(`--type-${t.style}-spacing`) ?? "NaN") * 100]).toEqual([t.style, expect.closeTo(t.spacing, 6)]);
      expect(tokens).toContain(`.type-${t.style} { font: var(--type-${t.style}); letter-spacing: var(--type-${t.style}-spacing); }`);
    }
    expect(font.get("--font-sans")).toMatch(/^"Inter",/);
    expect(font.get("--font-mono")).toMatch(/^"Geist Mono",/);
    expect(font.get("--font-logo")).toMatch(/^"Geist",/);
  });

  it("radius, spacing, button and dot sizes as the README and the card say", () => {
    const v = block(":root:not([data-theme]), html[data-theme] {\n  /* Inter");
    expect(["full", "text-box", "block", "field"].map((r) => v.get(`--radius-${r}`))).toEqual(["999px", "24px", "16px", "12px"]);
    expect([1, 2, 3, 4, 5, 6, 7].map((n) => v.get(`--pwa-space-${n}`))).toEqual(["4px", "8px", "12px", "16px", "24px", "32px", "48px"]);
    expect([v.get("--pwa-side"), v.get("--button-l"), v.get("--button-s"), v.get("--tap"), v.get("--dot")])
      .toEqual(["16px", "52px", "42px", "44px", "8px"]);
  });

  it("no text under 13 px in the web build's own CSS, and the desktop's smallest sizes are 13 there", () => {
    const v = block(":root:not([data-theme]), html[data-theme] {\n  /* Inter");
    expect([v.get("--fs-xs"), v.get("--fs-sm")]).toEqual(["13px", "13px"]);
    const sizes = [...`${tokens}\n${webCss}`.matchAll(/font(?:-size)?:\s*(?:\d{3}\s+)?(\d+(?:\.\d+)?)px/g)].map((m) => Number(m[1]));
    expect(sizes.length).toBeGreaterThan(5);
    expect(sizes.filter((s) => s < 13)).toEqual([]);
  });

  it("fields are 16 px, so Safari doesn't zoom into one", () => {
    expect(webCss).toContain(".web-field { height: var(--tap); padding: 0 var(--pwa-space-3); font: var(--type-body);");
    expect(webCss).toContain(".web-field.mono { font-family: var(--font-mono); font-size: 16px;");
    expect(webCss).toContain(".web-app.phone input.input, .web-app.phone textarea.input, .web-app.phone .select { font-size: 16px; }");
  });
});

describe("the fonts are served by the PWA itself (HT-145)", () => {
  it("Inter, Geist and Geist Mono are files of the build, with their SIL OFL licences beside them, and the CSP stays font-src 'self'", () => {
    const faces = read("src/styles/fonts.css");
    for (const [family, file] of [["Inter", "Inter-var-latin"], ["Geist", "Geist-var-latin"], ["Geist Mono", "GeistMono-var-latin"]]) {
      expect(faces).toContain(`@font-face { font-family: '${family}'; font-style: normal; font-weight: 100 900; font-display: swap; src: url('../assets/fonts/${file}.woff2')`);
      expect(fs.existsSync(new URL(`../../src/assets/fonts/${file}.woff2`, import.meta.url))).toBe(true);
      expect(fs.existsSync(new URL(`../../src/assets/fonts/${file}-ext.woff2`, import.meta.url))).toBe(true);
    }
    for (const name of ["Inter", "Geist", "GeistMono"]) expect(read(`src/assets/fonts/LICENSE-${name}.txt`)).toContain("SIL OPEN FONT LICENSE Version 1.1");
    expect(faces).not.toMatch(/url\(['"]?https?:/);
    expect(read("src/web/main.ts")).toContain('import "../styles/fonts.css";');
    expect(read("vite.config.ts")).toContain(`"font-src 'self' data:",`);
  });
});

describe("one icon component (HT-145)", () => {
  const SIZES: IconSize[] = [16, 18, 20, 22];

  it("draws lucide's shape at 16, 18, 20 or 22 px with a 1.5 px stroke at every size", () => {
    expect(STROKE).toBe(1.5);
    for (const size of SIZES) {
      // a 24-unit box drawn at `size` px: 36 ÷ size units is 1.5 px
      expect(strokeAt(size) * size / 24).toBeCloseTo(1.5, 10);
      const svg = renderToStaticMarkup(createElement(Icon, { icon: ChevronRight, size }));
      expect(svg).toContain('viewBox="0 0 24 24"');
      expect(svg).toContain(`width="${size}" height="${size}"`);
      expect(svg).toContain(`stroke-width="${strokeAt(size)}"`);
      expect(svg).toContain(`style="width:${size}px;height:${size}px;stroke-width:${strokeAt(size)};fill:none"`);
      expect(svg).toContain('class="lucide lucide-chevron-right icon pwa-icon"');
    }
    // 20 when no size is given
    expect(renderToStaticMarkup(createElement(Icon, { icon: Send }))).toContain('width="20" height="20"');
  });

  it("is never filled and has no colour of its own: it takes the colour of its text", () => {
    for (const shape of [ArrowLeft, CircleCheck, Send]) {
      const svg = renderToStaticMarkup(createElement(Icon, { icon: shape, size: 22 }));
      expect(svg).toContain('fill="none"');
      expect(svg).toContain('stroke="currentColor"');
      expect(svg).not.toMatch(/(fill|stroke|color)="#|(fill|stroke|color):\s*#|fill="currentColor"/);
    }
  });

  it("is hidden from screen readers unless it says something, then it is an image with its label", () => {
    expect(renderToStaticMarkup(createElement(Icon, { icon: Send }))).toContain('aria-hidden="true"');
    const named = renderToStaticMarkup(createElement(Icon, { icon: ChevronRight, size: 16, label: "then", className: "web-arrow" }));
    expect(named).toContain('aria-label="then"');
    expect(named).toContain('role="img"');
    expect(named).not.toContain("aria-hidden");
    expect(named).toContain('class="lucide lucide-chevron-right icon pwa-icon web-arrow"');
  });

  it("the PWA's own screens draw every icon through it, at one of its sizes", () => {
    for (const file of ["src/web/screens.tsx", "src/web/WebSettings.tsx", "src/web/WebApp.tsx", "src/components/phone/PhoneChat.tsx", "src/components/phone/PhoneOnComputer.tsx"]) {
      const src = read(file);
      expect([file, src.match(/<[A-Z]\w*\s+className="icon[^"]*"/g)]).toEqual([file, null]);
      for (const m of src.matchAll(/<Icon [^>]*size=\{(\d+)\}/g)) expect([file, [16, 18, 20, 22]]).toEqual([file, expect.arrayContaining([Number(m[1])])]);
    }
  });

  it("the shared chat parts' lucide icons get the same 1.5 px line in the web build", () => {
    expect(webCss).toContain(".web-app svg.lucide:not(.pwa-icon), .web-own svg.lucide:not(.pwa-icon) { stroke-width: 1.5px; fill: none; }");
    expect(webCss).toContain(".web-app svg.lucide:not(.pwa-icon) *, .web-own svg.lucide:not(.pwa-icon) * { vector-effect: non-scaling-stroke; }");
  });

  it("lucide's ISC licence is noted in NOTICE and third_party/lucide", () => {
    expect(read("NOTICE")).toContain("Lucide icons (https://lucide.dev), ISC License");
    expect(read("third_party/lucide/LICENSE")).toContain("ISC License");
  });
});

describe("the status dot (HT-145)", () => {
  it("is an 8 px dot before its word, hidden from screen readers, with the five meanings", () => {
    const statuses: Status[] = ["live", "needs", "success", "danger", "off"];
    for (const status of statuses) {
      expect(renderToStaticMarkup(createElement(StatusDot, { status })))
        .toBe(`<span class="status-dot" data-status="${status}" aria-hidden="true"></span>`);
    }
    expect(renderToStaticMarkup(createElement(StatusDot, { status: "success", className: "web-dot" }))).toContain('class="status-dot web-dot"');
    expect(tokens).toContain(".status-dot { display: inline-block; flex: none; box-sizing: border-box; width: var(--dot); height: var(--dot); border-radius: 50%; background: currentColor; }");
  });

  it("live is teal, needs is gold, success and danger their colours, off a hollow text-3 ring", () => {
    expect(tokens).toContain('.status-dot[data-status="live"] { color: var(--live); }');
    expect(tokens).toContain('.status-dot[data-status="needs"] { color: var(--needs); }');
    expect(tokens).toContain('.status-dot[data-status="success"] { color: var(--success); }');
    expect(tokens).toContain('.status-dot[data-status="danger"] { color: var(--danger); }');
    expect(tokens).toContain('.status-dot[data-status="off"] { border: 1.5px solid var(--text-3); background: transparent; }');
    // the only other rules that name live or needs are the tokens themselves
    const named = [...`${tokens}\n${webCss}`.matchAll(/^.*var\(--(live|needs)(-soft)?\).*$/gm)].map((m) => m[0].trim());
    expect(named.every((l) => l.startsWith(".status-dot[data-status=") || /--(live|needs)/.test(l.split("{")[0] ?? ""))).toBe(true);
  });

  it("a computer that is on and Notifications are on use the success dot, never teal", () => {
    expect(read("src/web/screens.tsx")).toContain('{up(host) && <StatusDot status="success" className="web-dot" />}');
    expect(read("src/web/WebSettings.tsx")).toContain('<StatusDot status="success" />Notifications are on for this phone.');
  });
});

describe("the desktop's look doesn't change (HT-145)", () => {
  it("only the web build loads the PWA's tokens", () => {
    expect(webCss).toContain('@import "./web-tokens.css";');
    expect(read("src/web/main.ts")).toContain('import "./web.css";');
    for (const file of ["src/main.tsx", "src/styles/app.css", "src/styles/tokens.css"]) {
      const src = read(file);
      expect([file, src.includes("web-tokens") || src.includes("web/web.css")]).toEqual([file, false]);
    }
    // the desktop keeps Atkinson Hyperlegible and its own dark canvas
    const desktop = read("src/styles/tokens.css");
    expect(desktop).toContain("--canvas-from: #0b0c0e;");
    expect(desktop).not.toContain("--page:");
  });
});
