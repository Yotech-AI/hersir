// HT-137: the web app's own addresses for the account and a workspace, beside the app's (src/router.ts, which takes them for
// the chat):
//
// - #/account, #/account/devices, #/account/plan: Settings' Account, Devices, and Plan and billing (AC1, DV1, PB1 to PB9);
//   `?back=checkout` after Stripe Checkout (PB8);
// - #/ws/<id>, #/ws/<id>/members, #/ws/<id>/audit, #/ws/<id>/plan: a workspace's Overview, Members, Audit log, and Plan and
//   seats (HT-134's TW03 to TW30), only with TEAMS_ON;
// - #/invite: an invite's page; its token came in /invite#t=<token> and left the address at once (main.ts).
import { useEffect, useState } from "react";

export type AccountTab = "account" | "devices" | "plan";
export type WsPlace = "overview" | "members" | "audit" | "plan";
export type WebPlace =
  | { kind: "account"; tab: AccountTab; back: string | null }
  | { kind: "ws"; id: string; place: WsPlace; back: string | null }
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
    const place: WsPlace = p === "members" || p === "audit" || p === "plan" ? p : "overview";
    return { kind: "ws", id: decoded(parts[1]), place, back };
  }
  if (parts[0] === "invite") return { kind: "invite" };
  return null;
}

export const accountHref = (tab: AccountTab = "account") => (tab === "account" ? "#/account" : `#/account/${tab}`);
export const wsHref = (id: string, place: WsPlace = "overview") =>
  `#/ws/${encodeURIComponent(id)}${place === "overview" ? "" : `/${place}`}`;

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
