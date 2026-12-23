// HT-137: the web app's own addresses for the account and a workspace, beside the app's (src/router.ts, which takes them for
// the chat):
//
// - #/account, #/account/devices, #/account/plan: Settings' Account, Devices, and Plan and billing (AC1, DV1, PB1 to PB9);
//   `?back=checkout` after Stripe Checkout (PB8);
// - #/ws/<id>, #/ws/<id>/members, #/ws/<id>/audit, #/ws/<id>/plan: a workspace's Overview, Members, Audit log, and Plan and
//   seats (HT-134's TW03 to TW30), only with TEAMS_ON;
// - #/invite: an invite's page; its token came in /invite#t=<token> and left the address at once (main.ts).
// - HT-138: #/ws/<id>/board (its first shared project's) and #/ws/<id>/board/<project id>: a shared project's board,
//   read-only; #/ws/<id>/card/<KEY-n>: one of its cards. Only with TEAMS_ON.
// - HT-186: Stripe sends the tab back to /account and /w/<id>/plan, with `?checkout=success&session_id=…` or
//   `?checkout=cancelled` after Checkout and without after the portal (PROTOCOL.md, *Billing*, Return URLs): `stripeReturn`
//   turns them into the pages above.
import { useEffect, useState } from "react";

export type AccountTab = "account" | "devices" | "plan";
export type WsPlace = "overview" | "members" | "audit" | "plan" | "board" | "card";
export type WebPlace =
  | { kind: "account"; tab: AccountTab; back: string | null }
  /** `item`: on the board, its project's id (none: the first); on a card, the card's identifier. */
  | { kind: "ws"; id: string; place: WsPlace; back: string | null; item?: string }
  | { kind: "invite" };

const decoded = (s: string) => { try { return decodeURIComponent(s); } catch { return s; } };

export function webPlace(hash: string): WebPlace | null {
  const [path, query = ""] = hash.replace(/^#\/?/, "").split("?");
  const back = new URLSearchParams(query).get("back");
  const parts = path.split("/").filter(Boolean);
  if (parts[0] === "account") {
    const tab = parts[1] === "devices" || parts[1] === "plan" ? parts[1] : "account";
    return { kind: "account", tab, back };
  }
  if (parts[0] === "ws" && parts[1]) {
    const p = parts[2];
    if ((p === "board" || p === "card") && (p === "board" || parts[3])) {
      return { kind: "ws", id: decoded(parts[1]), place: p, back, ...(parts[3] ? { item: decoded(parts[3]) } : {}) };
    }
    const place: WsPlace = p === "members" || p === "audit" || p === "plan" ? p : "overview";
    return { kind: "ws", id: decoded(parts[1]), place, back };
  }
  if (parts[0] === "invite") return { kind: "invite" };
  return null;
}

/** Where the tab goes when it comes back from Stripe, or null when `path` isn't one of its return addresses: Plan and
 *  billing, or a workspace's Plan and seats (the chat, without Teams). `?back=checkout` only when Checkout was paid. */
export function stripeReturn(path: string, search: string, teams: boolean): string | null {
  const ws = /^\/w\/([^/]+)\/plan$/.exec(path)?.[1];
  if (path !== "/account" && !ws) return null;
  if (ws && !teams) return "#/chat";
  const paid = new URLSearchParams(search).get("checkout") === "success";
  return `${ws ? wsHref(decoded(ws), "plan") : accountHref("plan")}${paid ? "?back=checkout" : ""}`;
}

export const accountHref = (tab: AccountTab = "account") => (tab === "account" ? "#/account" : `#/account/${tab}`);
export const wsHref = (id: string, place: WsPlace = "overview") =>
  `#/ws/${encodeURIComponent(id)}${place === "overview" ? "" : `/${place}`}`;
/** HT-138: a shared project's board (none: the first one's). */
export const boardHref = (ws: string, projectId?: string | null) => `${wsHref(ws, "board")}${projectId ? `/${encodeURIComponent(projectId)}` : ""}`;
/** HT-138: a shared card's page, by its identifier (HT-12). */
export const cardHref = (ws: string, identifier: string) => `${wsHref(ws, "card")}/${encodeURIComponent(identifier)}`;

/** The web place the address is now, if it is one. */
export function useWebPlace(): WebPlace | null {
  const [place, setPlace] = useState(() => webPlace(location.hash));
  useEffect(() => {
    const on = () => setPlace(webPlace(location.hash));
    window.addEventListener("hashchange", on);
    return () => window.removeEventListener("hashchange", on);
  }, []);
  return place;
}
