// The phone's layout (GA-398; design/hersir-phone.md, GA-321): the web app (the PWA) under 600px wide. The desktop app
// never gets it, also in a narrow window: only src/web marks the web app (lib/webApp).
import { useEffect, useSyncExternalStore } from "react";
import { isWebApp } from "../../lib/webApp";

/** Under 600px the phone layouts apply; at 600 and wider the web app shows the desktop's (decision 1). */
export const PHONE_QUERY = "(max-width: 599px)";

/** The query, in the web app only: the desktop app never asks. */
function query(): MediaQueryList | null {
  if (!isWebApp() || typeof window === "undefined" || typeof window.matchMedia !== "function") return null;
  return window.matchMedia(PHONE_QUERY);
}

function subscribe(change: () => void): () => void {
  const q = query();
  if (!q || typeof q.addEventListener !== "function") return () => {};
  q.addEventListener("change", change);
  return () => q.removeEventListener("change", change);
}

const narrow = () => query()?.matches ?? false;

/** Whether the phone layout shows: the web app, under 600px. Follows the screen as it turns. */
export function usePhoneLayout(): boolean {
  return useSyncExternalStore(subscribe, narrow, () => false);
}

/** How far the keyboard (or the browser's own bars) leaves the page: while `on`, the visual viewport's height and top go
 *  into --phone-h and --phone-top on <html>, which the phone's frame takes (app.css), so the message box stays above the
 *  keyboard on iOS Safari (whose keyboard covers the page instead of making it shorter) as on Android Chrome. html.kb-open
 *  while the keyboard is up: the home indicator's room under the page isn't needed then. */
export function useVisualViewport(on: boolean): void {
  useEffect(() => {
    const vv = typeof window !== "undefined" ? window.visualViewport : null;
    if (!on || !vv) return;
    const root = document.documentElement;
    // the tallest the visible part was at this width (a turn of the phone starts again): iOS may make innerHeight as short
    // as the visible part while the keyboard is up
    let tall = 0;
    let wide = vv.width;
    const set = () => {
      if (vv.width !== wide) { wide = vv.width; tall = 0; }
      tall = Math.max(tall, vv.height);
      root.style.setProperty("--phone-h", `${Math.round(vv.height)}px`);
      root.style.setProperty("--phone-top", `${Math.round(vv.offsetTop)}px`);
      // a keyboard takes far more than the browser's bars do when they show or hide
      root.classList.toggle("kb-open", Math.max(tall, window.innerHeight) - vv.height > 120);
    };
    set();
    vv.addEventListener("resize", set);
    vv.addEventListener("scroll", set);
    return () => {
      vv.removeEventListener("resize", set);
      vv.removeEventListener("scroll", set);
      root.style.removeProperty("--phone-h");
      root.style.removeProperty("--phone-top");
      root.classList.remove("kb-open");
    };
  }, [on]);
}
