// The Settings window's search (GA-392): what its sidebar's Search field finds, and how.
//
// It is built from what the window draws, not from a list kept by hand, so a setting added later is found without a change
// here: the sidebar's groups and items (WINDOW_GROUPS), and in the open page's content every section (FormSection's title,
// and its one line of text as its description), every field (Field's label, and its hint as its description) and every
// switch in a field (a checkbox's own words, `label.check`). A field whose only switch says its label and more (Memory:
// "Use memory", Pause all agents) is found once, by the switch's words.
//
// Settings keeps every tab mounted, so all of its items are drawn while it is open; what a page drew last is remembered
// for while another page is open (Usage, Users), and for a page not drawn yet its items are enough.
//
// Matching ignores case and accents, and every word of the query must be the start of a word: names (labels, titles,
// switches, items) first, then those found by their description too, in the window's order, at most 30.
import { WINDOW_GROUPS, type WindowPage } from "./settingsWindow";

export const MAX_RESULTS = 30;

export type SearchKind = "group" | "item" | "section" | "field";

export type SearchEntry = {
  /** Where it is, the same each time the window draws it: to find it again once its item is open. */
  key: string;
  kind: SearchKind;
  /** The item it opens (a group: its first item; Users has none). */
  page: WindowPage;
  item?: string;
  name: string;
  /** Its place, outermost first: the group, item and section it is in (and a switch's field), without a name twice in a row. */
  place: string[];
  /** Its one-line description: a field's hint, a section's text. */
  text?: string;
  /** While it is drawn: what is scrolled into view and highlighted, and the control that takes the focus. */
  el?: HTMLElement;
  focus?: HTMLElement | null;
};

/** Lower case without accents: "Mémory" and "memory" are the same. */
export const fold = (s: string) => s.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();

/** The words of a text, folded. */
export const words = (s: string) => fold(s).split(/[^\p{L}\p{N}]+/u).filter(Boolean);

/** True when every word of the query is the start of one of the words. */
export const matches = (query: readonly string[], of: readonly string[]) => query.length > 0 && query.every((q) => of.some((w) => w.startsWith(q)));

/** The entries the query finds: by their name first, then by their name and description together; at most `max`. */
export function searchEntries(query: string, entries: readonly SearchEntry[], max = MAX_RESULTS): SearchEntry[] {
  const q = words(query);
  if (!q.length) return [];
  const byName: SearchEntry[] = [], byText: SearchEntry[] = [];
  for (const e of entries) {
    const name = words(e.name);
    if (matches(q, name)) byName.push(e);
    else if (e.text && matches(q, [...name, ...words(e.text)])) byText.push(e);
  }
  return [...byName, ...byText].slice(0, max);
}

/** How a result shows its place: "Settings › Agents and runs › Runs". */
export const placeText = (e: Pick<SearchEntry, "place">) => e.place.join(" › ");

// ---- what the window draws

/** What floats over the content (a drawer, an ask, a menu): not searched. */
const OVER = '.drawer, .ask-scrim, .pal, .pop, .chip-card, .shot-view, [role="dialog"], [aria-modal="true"]';
const CONTROL = 'input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), button:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])';

const textOf = (el: Element | null | undefined) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
const at = (page: WindowPage, item?: string) => `${page}/${item ?? ""}`;
/** The parts of a place, without a part that repeats the one before it (Notifications › Notifications) or is empty. */
function placeOf(parts: readonly string[]): string[] {
  const out: string[] = [];
  for (const p of parts) if (p && fold(p) !== fold(out[out.length - 1] ?? "")) out.push(p);
  return out;
}

/** The window's open page and item, as its content draws them. */
export type Drawn = { page: WindowPage; item?: string };

/** What the open page's content draws, in its order, each with the item it is on: Settings' tabs are panels named by their
 *  item (role tabpanel, aria-label), anything else is the open item's. Every item drawn has a list, if only an empty one. */
export function drawnEntries(root: Element, open: Drawn): Map<string, SearchEntry[]> {
  const g = WINDOW_GROUPS.find((x) => x.page === open.page);
  const out = new Map<string, SearchEntry[]>();
  if (!g) return out;
  out.set(at(open.page, open.item), []);
  const panelItem = (p: Element | null) => (p && root.contains(p) ? g.items.find(([, , l]) => l === p.getAttribute("aria-label"))?.[0] : undefined);
  for (const p of root.querySelectorAll('[role="tabpanel"][aria-label]')) {
    const k = panelItem(p);
    if (k) out.set(at(open.page, k), []);
  }
  const count = new Map<string, number>();
  const add = (item: string | undefined, e: Omit<SearchEntry, "key" | "page" | "item">) => {
    const path = `${e.kind}|${at(open.page, item)}|${e.place.join("›")}|${e.name}`;
    const n = count.get(path) ?? 0;
    count.set(path, n + 1);
    out.get(at(open.page, item))?.push({ ...e, key: `${path}#${n}`, page: open.page, item });
  };
  for (const n of root.querySelectorAll<HTMLElement>(".form-section, .field")) {
    const over = n.closest(OVER);
    if (over && root.contains(over)) continue;
    const item = panelItem(n.closest('[role="tabpanel"][aria-label]')) ?? open.item;
    const itemName = g.items.find(([k]) => k === item)?.[2];
    const base = placeOf([g.label, itemName ?? ""]);
    if (n.matches(".form-section")) {
      const head = n.querySelector<HTMLElement>(":scope > header");
      const title = textOf(head?.querySelector("h3"));
      if (title) add(item, { kind: "section", name: title, place: base, text: textOf(head?.querySelector("p")) || undefined, el: head ?? n, focus: n.querySelector<HTMLElement>(CONTROL) });
      continue;
    }
    // a field: its label (the first label that isn't a switch's), its hint, and its switches
    const section = n.closest(".form-section");
    const title = section && root.contains(section) ? textOf(section.querySelector(":scope > header h3")) : "";
    const place = placeOf([...base, title]);
    const labelEl = [...n.children].find((c): c is HTMLLabelElement => c.tagName === "LABEL" && !c.classList.contains("check"));
    const label = textOf(labelEl);
    const hint = textOf(n.querySelector(":scope > .hint")) || undefined;
    const own = labelEl?.htmlFor ? n.ownerDocument.getElementById(labelEl.htmlFor) : null;
    const focus = own && n.contains(own) ? own : n.querySelector<HTMLElement>(CONTROL);
    const switches = [...n.querySelectorAll<HTMLLabelElement>("label.check")]
      .filter((c) => c.closest(".field") === n && c.querySelector('input[type="checkbox"]'));
    // the same as its section (Use from other devices): the section's result is enough
    const same = (name: string) => fold(name) === fold(place[place.length - 1] ?? "");
    const only = switches.length === 1 ? switches[0]! : null;
    if (only && label && words(label).every((w) => words(textOf(only)).includes(w))) {
      const name = textOf(only);
      if (!same(name)) add(item, { kind: "field", name, place, text: hint, el: n, focus: only.querySelector("input") });
      continue;
    }
    if (label && !same(label)) add(item, { kind: "field", name: label, place, text: hint, el: n, focus });
    for (const c of switches) {
      const name = textOf(c);
      if (!name || fold(name) === fold(label)) continue;
      add(item, { kind: "field", name, place: placeOf([...place, label]), el: c, focus: c.querySelector("input") });
    }
  }
  return out;
}

/** What each item drew last, kept while another page is open. */
const remembered = new Map<string, SearchEntry[]>();

/** Forgets what the pages drew (for a test). */
export function forgetDrawn() { remembered.clear(); }

/** Everything the search can find, in the window's order: each group, then each of its items followed by what it draws
 *  (now, or when it was drawn last). `root`: the window's content (.sw-main), drawing `open`. */
export function settingsEntries(root: Element | null, open: Drawn): SearchEntry[] {
  const drawn = root ? drawnEntries(root, open) : new Map<string, SearchEntry[]>();
  for (const [k, list] of drawn) remembered.set(k, list.map(({ el: _el, focus: _focus, ...rest }) => rest));
  const of = (page: WindowPage, item?: string) => drawn.get(at(page, item)) ?? remembered.get(at(page, item)) ?? [];
  const out: SearchEntry[] = [];
  for (const g of WINDOW_GROUPS) {
    out.push({ key: `group|${g.page}`, kind: "group", page: g.page, item: g.items[0]?.[0], name: g.label, place: [] });
    if (!g.items.length) out.push(...of(g.page));
    for (const [k, , label] of g.items) {
      out.push({ key: `item|${at(g.page, k)}`, kind: "item", page: g.page, item: k, name: label, place: [g.label] });
      out.push(...of(g.page, k));
    }
  }
  return out;
}
