/** Waits (at most 5 s) until the element with this id is on the page, e.g. in a drawer or a page that is opening, then
 *  scrolls it into view and puts the focus on `focus` (an id) when it can take it, else on the element, or on its first
 *  control when it isn't one itself (GA-185: the empty Screenshots tab's links open a setting this way). */
export function reveal(id: string, focus?: string, until = Date.now() + 5000) {
  const el = document.getElementById(id);
  if (!el) {
    if (Date.now() < until) requestAnimationFrame(() => reveal(id, focus, until));
    return;
  }
  show(el, focus ? document.getElementById(focus) : null);
}

/** Scrolls `el` into view and puts the focus on `wanted` when it can take it, else on `el` when it is a control, or on its
 *  first control (reveal() above; the Settings window's search, GA-392). */
export function show(el: HTMLElement, wanted?: HTMLElement | null) {
  el.scrollIntoView?.({ block: "center" });
  // a switch that is off and disabled (Take screenshots without the browser) leaves the focus on the first one that isn't
  const want = wanted as HTMLInputElement | null | undefined;
  const control = (want && !want.disabled ? want : null) || (el.matches("input, select, textarea, button, a[href], [tabindex]")
    ? el : el.querySelector<HTMLElement>("input:not([disabled]), select, textarea, button:not([disabled]), a[href], [tabindex]"));
  (control as HTMLElement | null)?.focus({ preventScroll: true });
}

const lit = new WeakMap<HTMLElement, number>();

/** Marks `el` as just found for about 2 seconds (data-revealed; app.css shows it), from the start again when it already
 *  was (GA-392: a setting the Settings window's search opened). */
export function highlight(el: HTMLElement, ms = 2000) {
  window.clearTimeout(lit.get(el));
  el.removeAttribute("data-revealed");
  void el.offsetWidth; // so the highlight starts over
  el.setAttribute("data-revealed", "");
  lit.set(el, window.setTimeout(() => { el.removeAttribute("data-revealed"); lit.delete(el); }, ms));
}
