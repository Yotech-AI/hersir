// The Settings window's sidebar (GA-389): a group per page, its icon the one the sidebar's Company section had, with the
// page's tabs as its items, word for word and in this order. A group's row opens its first item; Users has no items, so its
// row opens it. Team comes between Usage and Users (GA-390).
import { Bell, Bot, ChartColumn, Cloud, FolderKanban, Gauge, GitPullRequest, Palette, Play, Settings, SlidersHorizontal, SquareTerminal, Users, type LucideIcon } from "lucide-react";
import { SETTINGS_TABS, USAGE_TABS, type Route, type SettingsTab, type UsageTab } from "../router";
import type { TabDef } from "../components/Tabs";

/** Settings' tabs (GA-42), in the address as #/settings/<tab>; General opens first. HT-32: Agents and runs is split into
 *  Coding CLIs (the accounts, HT-15), Defaults (HT-22) and Runs (the limits, Pause all agents, Ask the Chief first, screenshots). */
export const SETTINGS_ITEMS: readonly TabDef<SettingsTab>[] = [
  ["general", SlidersHorizontal, "General"], ["appearance", Palette, "Appearance"], ["notifications", Bell, "Notifications"],
  ["clis", SquareTerminal, "Coding CLIs"], ["defaults", Bot, "Defaults"], ["runs", Play, "Runs"],
  ["github", GitPullRequest, "GitHub and Bitbucket"], ["cloud", Cloud, "Hersir Cloud"],
];

/** Addresses of tabs that are gone, and the tab each opens now: Agents and runs' (#/settings/agents) opens Runs, where Pause
 *  all agents and the screenshot settings are (HT-32). */
const OLD_TABS: ReadonlyMap<string, SettingsTab> = new Map([["agents", "runs"]]);

/** Usage's tabs (GA-33, GA-62), in the address as #/usage/<tab>; Subscription opens first. */
export const USAGE_ITEMS: readonly TabDef<UsageTab>[] = [
  ["subscription", Gauge, "Subscription"], ["total", ChartColumn, "Total"], ["agents", Users, "Agents"], ["projects", FolderKanban, "Projects"],
];

export type WindowPage = "usage" | "users" | "settings";
export type WindowGroup = { page: WindowPage; icon: LucideIcon; label: string; items: readonly TabDef<string>[] };

export const WINDOW_GROUPS: readonly WindowGroup[] = [
  { page: "usage", icon: ChartColumn, label: "Usage", items: USAGE_ITEMS },
  { page: "users", icon: Users, label: "Users", items: [] },
  { page: "settings", icon: Settings, label: "Settings", items: SETTINGS_ITEMS },
];

export const settingsTab = (tab?: string): SettingsTab => SETTINGS_TABS.find((t) => t === tab) ?? OLD_TABS.get(tab ?? "") ?? "general";
export const usageTab = (tab?: string): UsageTab => USAGE_TABS.find((t) => t === tab) ?? "subscription";

/** The window's open item for an address of it: its page, and its tab (none on Users). */
export function windowItem(r: Route): { page: WindowPage; item?: string } {
  if (r.page === "usage") return { page: "usage", item: usageTab(r.id) };
  if (r.page === "users") return { page: "users" };
  return { page: "settings", item: settingsTab(r.id) };
}

/** The address an item puts in the address bar: #/usage/<tab>, #/users or #/settings/<tab>. */
export const itemRoute = (page: WindowPage, item?: string): Route => (item ? { page, id: item } : { page });

/** An item's name, as its row and the content's header show it. */
export function itemLabel(page: WindowPage, item?: string): string {
  const g = WINDOW_GROUPS.find((x) => x.page === page)!;
  return g.items.find(([k]) => k === item)?.[2] ?? g.label;
}

/** Ctrl+, (Cmd+, on macOS) opens the window at Settings → General, from any page. */
export function isSettingsKey(e: { key: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }): boolean {
  return e.key === "," && (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey;
}

/** Ctrl+F (Cmd+F on macOS) in the window focuses its Search field (GA-392). */
export function isSearchKey(e: { key: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }): boolean {
  return e.key.toLowerCase() === "f" && (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey;
}
