// Your name at the bottom of the sidebar (GA-391), as in Claude Desktop, and the menu it opens: who you are, then Usage,
// Team, Users and Settings, word for word and with the icons the sidebar's Company section had. Usage, Users and Settings
// open the Settings window at that page (GA-389); Team opens the Team page, which stays a page.
import { ChartColumn, Network, Settings, Users, type LucideIcon } from "lucide-react";
import type { Route } from "../router";
import type { Person } from "../types";
import { isMac } from "./keys";

/** You: the person whose id is `youId`, named as the users list names them, with their email when they have one. Without a
 *  name yet (no person, an empty name, or another computer's workspace before it answers, when `youId` is ""): "You". */
export function youOf(people: readonly Person[] | null | undefined, youId: string): { name: string; email: string | null } {
  const me = youId ? people?.find((p) => p.id === youId) : undefined;
  return { name: me?.name.trim() || "You", email: me?.email?.trim() || null };
}

/** Settings' shortcut as the menu shows it at the right: "Ctrl ," on Linux and Windows, "⌘ ," on macOS. */
export const settingsKeyLabel = () => `${isMac() ? "⌘" : "Ctrl"} ,`;

export type YouItem = { label: string; icon: LucideIcon; to: Route; kbd?: string };

/** The menu's items, in this order: Usage, Team, Users and Settings (with its shortcut). */
export function youItems(): YouItem[] {
  return [
    { label: "Usage", icon: ChartColumn, to: { page: "usage" } },
    { label: "Team", icon: Network, to: { page: "team" } },
    { label: "Users", icon: Users, to: { page: "users" } },
    { label: "Settings", icon: Settings, to: { page: "settings" }, kbd: settingsKeyLabel() },
  ];
}
