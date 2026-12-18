// The PWA's appearance (HT-145; design/pwa-2/README.md, *What we borrow*: Appearance is Like the phone, Dark or Light).
// It follows the phone (prefers-color-scheme), also when the phone changes over at night, unless the person picked Dark or
// Light: that pick is kept in gizai-theme, the key the desktop keeps its theme in (lib/appearance.ts; the PWA has its own
// origin, so its own copy). No pick kept is Like the phone. The theme goes on <html> as data-theme, which web-tokens.css
// reads, and the browser's bars take its page colour (theme-color).
import { KEYS, type Theme } from "../lib/appearance";

/** What the person picked: Like the phone, Dark or Light. */
export type ThemePick = "phone" | Theme;

/** The phone asks for light. */
export const LIGHT_QUERY = "(prefers-color-scheme: light)";

/** The page colour of each theme (web-tokens.css's `page`), for the browser's bars. */
export const PAGE_COLOUR: Record<Theme, string> = { dark: "#0f1114", light: "#ffffff" };

function prefs(): Storage | null {
  try { return window.localStorage; } catch { return null; }
}

/** The kept pick: Dark or Light, else Like the phone. */
export function themePick(get: (key: string) => string | null = (k) => { try { return prefs()?.getItem(k) ?? null; } catch { return null; } }): ThemePick {
  const kept = get(KEYS.theme);
  return kept === "dark" || kept === "light" ? kept : "phone";
}

/** The theme to show for `pick`, when the phone asks for light or not. */
export function themeFor(pick: ThemePick, phoneLight: boolean): Theme {
  if (pick !== "phone") return pick;
  return phoneLight ? "light" : "dark";
}

function phoneLight(): boolean {
  return typeof matchMedia === "function" && matchMedia(LIGHT_QUERY).matches;
}

/** Puts `theme` on <html> and in the browser's bars. */
export function showTheme(theme: Theme, root: HTMLElement = document.documentElement) {
  root.dataset.theme = theme;
  root.ownerDocument.querySelector('meta[name="theme-color"]')?.setAttribute("content", PAGE_COLOUR[theme]);
}

/** Shows the theme now and follows the phone's changes while nothing is picked; returns the way to stop. */
export function followTheme(root: HTMLElement = document.documentElement): () => void {
  showTheme(themeFor(themePick(), phoneLight()), root);
  if (typeof matchMedia !== "function") return () => {};
  const query = matchMedia(LIGHT_QUERY);
  const changed = (e: MediaQueryListEvent) => { if (themePick() === "phone") showTheme(e.matches ? "light" : "dark", root); };
  query.addEventListener("change", changed);
  return () => query.removeEventListener("change", changed);
}

/** Keeps the person's pick (Like the phone keeps none) and shows it at once. */
export function pickTheme(pick: ThemePick, root: HTMLElement = document.documentElement) {
  try {
    if (pick === "phone") prefs()?.removeItem(KEYS.theme);
    else prefs()?.setItem(KEYS.theme, pick);
  } catch { /* private mode: it lasts until the page closes */ }
  showTheme(themeFor(pick, phoneLight()), root);
}
