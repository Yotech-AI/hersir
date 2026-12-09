import { parseItemUrl } from "./itemLinks";

/** Only http(s) and mailto links survive; anything else (javascript:, data:, file:, relative) becomes "". */
export function safeUrl(url: string): string {
  const u = url.trim();
  return /^(https?:\/\/|mailto:)/i.test(u) ? u : "";
}

/** What shown Markdown keeps of a link: `safeUrl`'s, and links to Hersir items (hersir:task/GA-12, or gizai: before GA-434),
 *  which open inside Hersir. */
export function viewUrl(url: string): string {
  return parseItemUrl(url) ? url.trim() : safeUrl(url);
}
