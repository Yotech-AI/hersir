// The search (HT-28, Figma hersir-slim frame 26; components/CommandPalette.tsx): what it finds here on the device
// (projects, clients, Memory notes, a few actions: `searchItems`) and the pure helpers for what the host's search finds
// (src/api.ts search, HT-27): the line with its matches marked, a message's time, and the rows the keys move through.
import { dayLabel, timeOfDay } from "./chat";
import type { SearchGroup, SearchMatch, SearchResults, SearchScope } from "../types";

export type PaletteItem = { kind: "task" | "project" | "client" | "note" | "action"; id: string; label: string; hint?: string };

export const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** Every word of the query must appear in label or hint. Label-prefix matches rank first, then label, then hint. */
export function searchItems(query: string, items: PaletteItem[], limit = 30): PaletteItem[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return items.slice(0, limit);
  const scored: { item: PaletteItem; score: number; i: number }[] = [];
  items.forEach((item, i) => {
    const label = fold(item.label);
    const hay = `${label} ${fold(item.hint ?? "")}`;
    if (!words.every((w) => hay.includes(w))) return;
    const score = label.startsWith(words[0]) ? 0 : words.every((w) => label.includes(w)) ? 1 : 2;
    scored.push({ item, score, i });
  });
  return scored.sort((a, b) => a.score - b.score || a.i - b.i).slice(0, limit).map((s) => s.item);
}

// ---------- opening it ----------

/** The event the search icon sends; App opens the search on it, as on Ctrl+K (Cmd+K on macOS). */
export const SEARCH_EVENT = "hersir:search";
/** Opens the search (the search icon in the chat's top bar). */
export const openSearch = () => { window.dispatchEvent(new Event(SEARCH_EVENT)); };
/** The event a search hit sends as it shows its message (its id the detail): when the address names that message already,
 *  it doesn't change, so the chat shows the message again on this event. */
export const SHOW_MESSAGE_EVENT = "hersir:show-message";
/** Says the chat is to show message `id` again (Enter on the hit the chat opened at before). */
export function showMessageAgain(id: string) {
  if (typeof window.dispatchEvent === "function" && typeof CustomEvent === "function") window.dispatchEvent(new CustomEvent(SHOW_MESSAGE_EVENT, { detail: id }));
}

// ---------- what the host's search found ----------

/** A piece of a snippet: its text, and whether it is a match. */
export type Part = { text: string; mark: boolean };

/** A snippet in pieces, its matches (`ranges`, [start, end] in UTF-16 code units, as String.slice counts) marked. Ranges out
 *  of order, overlapping or past its end are left out or cut, so a bad range never loses text. */
export function markParts(snippet: string, ranges: readonly (readonly [number, number])[] | null | undefined): Part[] {
  const out: Part[] = [];
  let at = 0;
  for (const r of ranges ?? []) {
    const start = Math.max(at, Math.min(r[0], snippet.length)), end = Math.min(r[1], snippet.length);
    if (end <= start) continue;
    if (start > at) out.push({ text: snippet.slice(at, start), mark: false });
    out.push({ text: snippet.slice(start, end), mark: true });
    at = end;
  }
  if (at < snippet.length || out.length === 0) out.push({ text: snippet.slice(at), mark: false });
  return out;
}

/** When a message was written, as a hit shows it: "Today 09:41", "Yesterday 18:02", else its day: "3 Dec", "3 Dec 2025". */
export function whenLabel(ms: number, now = Date.now()): string {
  const day = dayLabel(ms, now);
  return day === "Today" || day === "Yesterday" ? `${day} ${timeOfDay(ms)}` : day;
}

/** The groups' names, as their headings and chips say them. */
export const GROUP_NAME: Record<Exclude<SearchScope, "all">, string> = { messages: "Messages", cards: "Cards", pull_requests: "Pull requests", files: "Files" };
/** The scopes in the order of their chips. */
export const SCOPES: SearchScope[] = ["all", "messages", "cards", "pull_requests", "files"];
/** A scope's chip: its name and, but for Everything, its hits (null before a search). */
export function scopeChip(scope: SearchScope, counts: SearchResults["counts"] | null | undefined): { label: string; count: number | null } {
  if (scope === "all") return { label: "Everything", count: null };
  const key = scope === "pull_requests" ? "pullRequests" : scope;
  return { label: GROUP_NAME[scope], count: counts ? counts[key] ?? 0 : null };
}

/** The most hits the host gives a group (src/api.ts search, HT-27); 20 when no limit is asked for. */
export const HOST_LIMIT = 20;
export const HOST_LIMIT_MAX = 200;
/** How many hits to ask for in one scope, with `count` hits known there: null (the host's 20) when that is enough, else all
 *  of them, at most HOST_LIMIT_MAX. */
export const scopeLimit = (count: number | null | undefined): number | null =>
  typeof count === "number" && count > HOST_LIMIT ? Math.min(count, HOST_LIMIT_MAX) : null;
/** In one scope with more hits than the host gave (over HOST_LIMIT_MAX): the line under them. */
export function moreThanShown(results: SearchResults | null | undefined, scope: SearchScope): string | null {
  if (scope === "all" || !Array.isArray(results?.groups)) return null;
  const g = results!.groups.find((x) => x && x.scope === scope);
  if (!g || !Array.isArray(g.hits) || g.total <= g.hits.length) return null;
  const n = (x: number) => x.toLocaleString("en-GB");
  return `The first ${n(g.hits.length)} of ${n(g.total)} ${GROUP_NAME[scope].toLowerCase()}. Type more words to find the others.`;
}

/** How many hits of a group Everything shows; the rest are a row that shows the group alone. */
export const UNDER_EVERYTHING = 5;

/** A row the keys move through: a hit, a row that shows all of a group's hits (Everything shows its first few), or one of
 *  the device's own items. */
export type Row =
  | { kind: "hit"; hit: SearchMatch }
  | { kind: "more"; scope: Exclude<SearchScope, "all">; total: number }
  | { kind: "item"; item: PaletteItem };

/** A heading and its rows. */
export type Section = { title: string; rows: Row[] };

/** The sections of what the host's search found, in its order (messages, cards, pull requests, files): under Everything the
 *  first UNDER_EVERYTHING hits of each and a row for the rest, in one scope all of the hits it gave. A partial answer (a
 *  host without search, the browser's mock) is no hits. */
export function hitSections(results: SearchResults | null | undefined, scope: SearchScope): Section[] {
  const groups: SearchGroup[] = Array.isArray(results?.groups) ? results!.groups : [];
  return groups.filter((g) => g && Array.isArray(g.hits) && g.hits.length > 0 && GROUP_NAME[g.scope]).map((g) => {
    const shown = scope === "all" ? g.hits.slice(0, UNDER_EVERYTHING) : g.hits;
    const rows: Row[] = shown.map((hit) => ({ kind: "hit", hit }));
    if (scope === "all" && g.total > shown.length) rows.push({ kind: "more", scope: g.scope, total: g.total });
    return { title: GROUP_NAME[g.scope], rows };
  });
}

/** The device's own items found, in sections: Projects, Clients, Notes, then Go to (the actions). Cards come from the host's
 *  search, so its tasks are left out. */
export function itemSections(found: readonly PaletteItem[]): Section[] {
  const of = (kind: PaletteItem["kind"], title: string): Section => ({ title, rows: found.filter((i) => i.kind === kind).map((item) => ({ kind: "item", item })) });
  return [of("project", "Projects"), of("client", "Clients"), of("note", "Notes"), of("action", "Go to")].filter((s) => s.rows.length > 0);
}

/** What Enter does on a row, for the line at the foot. */
export function enterSays(row: Row | undefined): string {
  if (!row) return "Enter opens it";
  if (row.kind === "more") return `Enter shows all ${GROUP_NAME[row.scope].toLowerCase()}`;
  if (row.kind === "item") return "Enter opens it";
  const h = row.hit;
  if (h.kind === "message" || (h.kind === "file" && h.messageId)) return "Enter shows it in the chat";
  return "Enter opens the card";
}

/** "2,318 messages searched, also the ones not loaded". */
export const searchedLine = (n: number) => `${n.toLocaleString("en-GB")} ${n === 1 ? "message" : "messages"} searched, also the ones not loaded`;
