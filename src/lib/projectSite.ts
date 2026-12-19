// HT-156: a project's website on screen (HT-155 reads it, in Rust). The form checks the address as you type, the way the
// backend checks it when it is saved (gizai_core::site::check_url); the project page shows what was read; the sidebar and
// the Coordinator's tab and head show the icon kept with the project. The icon is only ever the stored data URL: nothing
// here makes the webview ask the site for anything.
import type { Project, ProjectSite } from "../types";

/** A website address that isn't http(s) with a host, word for word as the backend refuses it (site::NOT_HTTP). */
export const WEBSITE_REFUSED = "Use a website address that starts with http:// or https://.";

/** The longest address the backend keeps (site::URL_CHARS). */
const URL_CHARS = 2048;

/** Why the address `typed` can't be saved, or null: empty (no website), or http:// or https:// with a host. */
export function websiteProblem(typed: string | null | undefined): string | null {
  const s = (typed ?? "").trim();
  if (!s) return null;
  const lower = s.slice(0, 8).toLowerCase();
  if (!lower.startsWith("http://") && !lower.startsWith("https://")) return WEBSITE_REFUSED;
  if ([...s].length > URL_CHARS || /[\s\p{Cc}]/u.test(s)) return WEBSITE_REFUSED;
  try {
    const u = new URL(s);
    return (u.protocol === "http:" || u.protocol === "https:") && u.hostname !== "" ? null : WEBSITE_REFUSED;
  } catch {
    return WEBSITE_REFUSED;
  }
}

/** The line under the Website field while you type: `websiteProblem`, except while what you typed is still the start of
 *  "http://" or "https://" (h, http, https:/, https://), so it doesn't show at the first letter. */
export function websiteTyping(typed: string | null | undefined): string | null {
  const s = (typed ?? "").trim().toLowerCase();
  if ("http://".startsWith(s) || "https://".startsWith(s)) return null;
  return websiteProblem(typed);
}

/** The icon to show: the kept data URL of a PNG, else null (show the colour dot). Anything else is never put in an
 *  `<img>`, so the webview never loads from the site. */
export function siteIconSrc(icon: string | null | undefined): string | null {
  return typeof icon === "string" && /^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/.test(icon) ? icon : null;
}

/** The address without its scheme and a lone "/" at its end: "example.com", "example.com/shop". */
export function shortAddress(url: string): string {
  return url.trim().replace(/^https?:\/\//i, "").replace(/\/$/, "");
}

/** The site's name as the project page shows it: its own name, else its page's title, else the address. */
export function siteLabel(site: ProjectSite | null | undefined, url: string): string {
  const own = (site?.siteName ?? "").trim() || (site?.title ?? "").trim();
  return own || shortAddress(url);
}

/** The project has a website whose read after the save hasn't ended yet (nothing read since its address was set). */
export function readingSite(p: Pick<Project, "websiteUrl" | "site">): boolean {
  return !!p.websiteUrl?.trim() && !p.site;
}
