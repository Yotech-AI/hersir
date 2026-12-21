// HT-145 QA: the PWA's appearance (src/web/theme.ts). It follows the phone (prefers-color-scheme), also when the phone
// changes over, unless Dark or Light is kept in gizai-theme; the theme goes on <html> as data-theme and the browser's bars
// (theme-color) take that theme's page colour, the one web-tokens.css has. The tests run in node: <html>, the meta tag,
// matchMedia and localStorage are small stand-ins.
import { afterEach, describe, expect, it, vi } from "vitest";
import { KEYS } from "../lib/appearance";
import { LIGHT_QUERY, PAGE_COLOUR, followTheme, pickTheme, showTheme, themeFor, themePick } from "./theme";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

/** <html> with its dataset and a theme-color meta tag. */
function fakeRoot() {
  const meta = { content: "", setAttribute(name: string, value: string) { if (name === "content") this.content = value; } };
  const root = { dataset: {} as Record<string, string>, ownerDocument: { querySelector: (q: string) => (q === 'meta[name="theme-color"]' ? meta : null) } };
  return { root: root as unknown as HTMLElement, meta, theme: () => root.dataset.theme };
}

/** matchMedia whose light query answers `light`, and lets the test change it as a phone does at night. */
function fakePhone(light: boolean) {
  const listeners = new Set<(e: MediaQueryListEvent) => void>();
  const query = {
    get matches() { return light; },
    addEventListener: (_: string, f: (e: MediaQueryListEvent) => void) => listeners.add(f),
    removeEventListener: (_: string, f: (e: MediaQueryListEvent) => void) => listeners.delete(f),
  };
  const asked: string[] = [];
  vi.stubGlobal("matchMedia", (q: string) => { asked.push(q); return query; });
  return {
    asked,
    listeners,
    turn(to: boolean) { light = to; for (const f of listeners) f({ matches: to } as MediaQueryListEvent); },
  };
}

function fakeStorage(kept: Record<string, string> = {}) {
  const store = new Map(Object.entries(kept));
  const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, String(v)); }, removeItem: (k: string) => { store.delete(k); } };
  vi.stubGlobal("window", { localStorage: storage });
  return store;
}

afterEach(() => { vi.unstubAllGlobals(); });

describe("the PWA's appearance (HT-145)", () => {
  it("the pick is kept in gizai-theme: Dark or Light, anything else is Like the phone", () => {
    expect(KEYS.theme).toBe("gizai-theme");
    expect(themePick(() => "dark")).toBe("dark");
    expect(themePick(() => "light")).toBe("light");
    for (const kept of [null, "", "system", "phone", "DARK"]) expect(themePick(() => kept)).toBe("phone");
  });

  it("Like the phone follows prefers-color-scheme; Dark and Light win over the phone", () => {
    expect(LIGHT_QUERY).toBe("(prefers-color-scheme: light)");
    expect(themeFor("phone", true)).toBe("light");
    expect(themeFor("phone", false)).toBe("dark");
    expect(themeFor("dark", true)).toBe("dark");
    expect(themeFor("light", false)).toBe("light");
  });

  it("the bars take each theme's page colour, as web-tokens.css has it", () => {
    const css = read("src/web/web-tokens.css");
    const page = (selector: string) => {
      const at = css.indexOf(selector);
      return /--page:\s*(#[0-9a-f]{6});/.exec(css.slice(at, css.indexOf("}", at)))?.[1];
    };
    expect(PAGE_COLOUR).toEqual({ dark: page('html[data-theme="dark"]'), light: page('html[data-theme="light"]') });
    expect(PAGE_COLOUR).toEqual({ dark: "#0f1114", light: "#ffffff" });
    const { root, meta, theme } = fakeRoot();
    showTheme("light", root);
    expect([theme(), meta.content]).toEqual(["light", "#ffffff"]);
    showTheme("dark", root);
    expect([theme(), meta.content]).toEqual(["dark", "#0f1114"]);
  });

  it("with nothing picked it shows the phone's theme and follows the phone when it changes over", () => {
    fakeStorage();
    const phone = fakePhone(true);
    const { root, meta, theme } = fakeRoot();
    const stop = followTheme(root);
    expect(phone.asked).toContain(LIGHT_QUERY);
    expect([theme(), meta.content]).toEqual(["light", "#ffffff"]);
    phone.turn(false);
    expect([theme(), meta.content]).toEqual(["dark", "#0f1114"]);
    phone.turn(true);
    expect(theme()).toBe("light");
    stop();
    expect(phone.listeners.size).toBe(0);
    phone.turn(false);
    expect(theme()).toBe("light");
  });

  it("a kept Dark or Light stays when the phone changes over", () => {
    const store = fakeStorage({ [KEYS.theme]: "dark" });
    const phone = fakePhone(true);
    const { root, theme } = fakeRoot();
    followTheme(root);
    expect(theme()).toBe("dark");
    phone.turn(false);
    phone.turn(true);
    expect(theme()).toBe("dark");
    store.set(KEYS.theme, "light");
    const other = fakeRoot();
    followTheme(other.root);
    phone.turn(false);
    expect(other.theme()).toBe("light");
  });

  it("pickTheme keeps Dark or Light, Like the phone keeps nothing, and each shows at once", () => {
    const store = fakeStorage();
    const phone = fakePhone(false);
    const { root, meta, theme } = fakeRoot();
    followTheme(root);
    expect(theme()).toBe("dark");
    pickTheme("light", root);
    expect([store.get(KEYS.theme), theme(), meta.content]).toEqual(["light", "light", "#ffffff"]);
    phone.turn(false);
    expect(theme()).toBe("light");
    pickTheme("phone", root);
    expect(store.has(KEYS.theme)).toBe(false);
    expect(theme()).toBe("dark");
    phone.turn(true);
    expect(theme()).toBe("light");
    pickTheme("dark", root);
    expect([store.get(KEYS.theme), theme()]).toEqual(["dark", "dark"]);
  });

  it("without matchMedia or storage (an old browser, private mode) it shows dark and doesn't throw", () => {
    vi.stubGlobal("window", { get localStorage(): Storage { throw new Error("denied"); } });
    vi.stubGlobal("matchMedia", undefined);
    const { root, theme } = fakeRoot();
    expect(() => followTheme(root)()).not.toThrow();
    expect(theme()).toBe("dark");
    expect(() => pickTheme("light", root)).not.toThrow();
    expect(theme()).toBe("light");
  });

  it("main.ts follows the phone at start instead of the desktop's canvas colour", () => {
    const main = read("src/web/main.ts");
    expect(main).toContain('import { followTheme } from "./theme";');
    expect(main).toContain("followTheme();");
    expect(main).not.toContain("--canvas-from");
  });
});
