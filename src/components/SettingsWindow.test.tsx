// GA-389 QA: the Settings window (SettingsWindow.tsx, lib/settingsWindow.ts), rendered to HTML on the server and called as
// a function for its handlers. It is a modal dialog named by its header's "Settings", with Close (X) at the right; its
// sidebar has a group per page in the card's order, Usage (Subscription, Total, Agents, Projects), Users (no items) and
// Settings (General … Hersir Cloud), word for word: a group's row has the page's icon and opens its first item, its items
// are indented links to their addresses, and the open one is marked. Its content shows the open item's page (lazily, so on
// the server it is still empty; AppPageSwitch.test.tsx sees each page arrive in it). X and a click on the dimmed app close
// it; a press that starts in the window and ends on the dimmed app doesn't. Ctrl+, (Cmd+, on macOS) is the key that opens
// it at Settings → General.
import { describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Route } from "../router";

// the window's refs and effects, as plain values when it is called as a function (its effects need a DOM)
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useRef = ((current: unknown) => ({ current })) as typeof R.useRef;
  const useEffect = (() => {}) as typeof R.useEffect;
  return { ...R, default: { ...R, useRef, useEffect }, useRef, useEffect };
});

const { SettingsWindow } = await import("./SettingsWindow");
const { WINDOW_GROUPS, USAGE_ITEMS, SETTINGS_ITEMS, isSettingsKey, itemLabel, itemRoute, windowItem } = await import("../lib/settingsWindow");
const { href, parseHash } = await import("../router");

const render = (hash: string) => renderToStaticMarkup(<SettingsWindow route={parseHash(hash)} onClose={() => {}} />);
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/\s+/g, " ").trim();
/** The sidebar's rows, in order: whether it is a group's row or an item, its text, its link, whether it is the open one,
 *  and whether it has an icon. */
function rows(html: string) {
  const side = html.slice(html.indexOf('<nav class="sw-side"'), html.indexOf("</nav>"));
  return [...side.matchAll(/<a class="nav-item (sw-group-row|sw-item)([^"]*)"( aria-current="page")? href="([^"]+)">(.*?)<\/a>/g)].map((m) => ({
    kind: m[1] === "sw-group-row" ? "group" : "item", cls: (m[2] ?? "").trim(), on: !!m[3], href: m[4], text: text(m[5] ?? ""), icon: /<svg[^>]*class="lucide[^"]*icon"/.test(m[5] ?? ""),
  }));
}
// HT-20: no MCP servers item
const SIDEBAR = [
  ["group", "Usage", "#/usage/subscription"], ["item", "Subscription", "#/usage/subscription"], ["item", "Total", "#/usage/total"],
  ["item", "Agents", "#/usage/agents"], ["item", "Projects", "#/usage/projects"],
  ["group", "Users", "#/users"],
  ["group", "Settings", "#/settings/general"], ["item", "General", "#/settings/general"], ["item", "Appearance", "#/settings/appearance"],
  // HT-32: Agents and runs is split into Coding CLIs, Defaults and Runs
  ["item", "Notifications", "#/settings/notifications"], ["item", "Coding CLIs", "#/settings/clis"], ["item", "Defaults", "#/settings/defaults"],
  ["item", "Runs", "#/settings/runs"],
  // HT-113: Team, with the team rules, after Runs
  ["item", "Team", "#/settings/team"],
  ["item", "GitHub and Bitbucket", "#/settings/github"], ["item", "Hersir Cloud", "#/settings/cloud"],
];

describe("the Settings window", () => {
  it("is a modal dialog named Settings, with Close (X) at the top right, over a dimmed app", () => {
    const html = render("#/settings");
    expect(html.startsWith('<div class="sw-scrim"><div class="sw" role="dialog" aria-modal="true" aria-labelledby="sw-name" tabindex="-1">')).toBe(true);
    expect(html).toMatch(/^[^]*?<header class="sw-top"><h2 id="sw-name">Settings<\/h2><button type="button" class="btn ghost icon-only" aria-label="Close" title="Close \(Esc\)"><svg[^>]*lucide-x[^>]*>/);
    // the header, then the sidebar at the left and the open item's content at the right
    expect(html.indexOf('<header class="sw-top">')).toBeLessThan(html.indexOf('<div class="sw-split"><nav class="sw-side" aria-label="Settings">'));
    expect(html.indexOf("</nav>")).toBeLessThan(html.indexOf('<section class="sw-main" aria-labelledby="sw-item">'));
  });

  it("has Usage (Subscription, Total, Agents, Projects), Users and Settings (General … Hersir Cloud) in its sidebar, word for word and in this order", () => {
    expect(rows(render("#/settings")).map((r) => [r.kind, r.text, r.href])).toEqual(SIDEBAR);
    expect(WINDOW_GROUPS.map((g) => [g.page, g.label, g.items.map(([, , l]) => l)])).toEqual([
      ["usage", "Usage", ["Subscription", "Total", "Agents", "Projects"]],
      ["users", "Users", []],
      ["settings", "Settings", ["General", "Appearance", "Notifications", "Coding CLIs", "Defaults", "Runs", "Team", "GitHub and Bitbucket", "Hersir Cloud"]],
    ]);
  });

  it("gives each group's row the page's icon (the sidebar's Company icons), and its items none, indented under it", () => {
    const r = rows(render("#/settings"));
    expect(r.filter((x) => x.kind === "group").map((x) => x.icon)).toEqual([true, true, true]);
    expect(r.filter((x) => x.kind === "item").some((x) => x.icon)).toBe(false);
    const html = render("#/settings");
    expect([...html.matchAll(/<a class="nav-item sw-group-row[^>]*><svg[^>]*class="(lucide[^"]*)"/g)].map((m) => m[1]?.split(" ")[1])).toEqual(["lucide-chart-column", "lucide-users", "lucide-settings"]);
  });

  it.each([
    ["#/settings", "General"], ["#/settings/nope", "General"], ["#/settings/appearance", "Appearance"], ["#/settings/github", "GitHub and Bitbucket"],
    ["#/settings/cloud", "Hersir Cloud"], ["#/usage", "Subscription"], ["#/usage/total", "Total"], ["#/usage/agents", "Agents"],
    ["#/usage/projects", "Projects"], ["#/users", "Users"],
  ])("at %s marks %s as the open item, and only it", (hash, label) => {
    const r = rows(render(hash));
    expect(r.filter((x) => x.on).map((x) => x.text)).toEqual([label]);
    const on = r.find((x) => x.on)!;
    expect(on.cls).toBe("on");
    // the open item's group row is in text colour (open), unless it is the open one itself (Users)
    const group = WINDOW_GROUPS.find((g) => g.page === windowItem(parseHash(hash)).page)!;
    const row = r.find((x) => x.kind === "group" && x.text === group.label)!;
    expect(row.cls).toBe(group.items.length ? "open" : "on");
    expect(r.filter((x) => x.kind === "group" && x.text !== group.label).every((x) => x.cls === "")).toBe(true);
  });

  it("puts each item in the address: its link is #/settings/<tab>, #/usage/<tab> or #/users, and parses back to it", () => {
    for (const g of WINDOW_GROUPS) {
      for (const [k] of g.items) {
        const link = href(itemRoute(g.page, k));
        expect(parseHash(link)).toEqual({ page: g.page, id: k });
        expect(windowItem(parseHash(link))).toEqual({ page: g.page, item: k });
      }
    }
    expect(href(itemRoute("users"))).toBe("#/users");
    expect(windowItem(parseHash("#/users"))).toEqual({ page: "users" });
    expect(windowItem(parseHash("#/usage"))).toEqual({ page: "usage", item: "subscription" });
    expect(windowItem(parseHash("#/settings"))).toEqual({ page: "settings", item: "general" });
  });

  it("names each item as its row does, for the content's header", () => {
    for (const [k, , l] of USAGE_ITEMS) expect(itemLabel("usage", k)).toBe(l);
    for (const [k, , l] of SETTINGS_ITEMS) expect(itemLabel("settings", k)).toBe(l);
    expect(itemLabel("users")).toBe("Users");
  });
});

// The window called as a function, so its handlers can be pressed without a DOM.
type El = ReactElement<Record<string, unknown> & { children?: ReactNode }>;
function find(n: ReactNode, pred: (el: El) => boolean): El[] {
  if (!n || typeof n !== "object") return [];
  if (Array.isArray(n)) return n.flatMap((c) => find(c, pred));
  const el = n as El;
  return [...(pred(el) ? [el] : []), ...find(el.props?.children, pred)];
}
function call(route: Route) {
  const onClose = vi.fn();
  const tree = (SettingsWindow as (p: { route: Route; onClose: () => void }) => El)({ route, onClose });
  return { tree, onClose };
}

describe("closing the Settings window", () => {
  it("X closes it", () => {
    const { tree, onClose } = call({ page: "settings", id: "github" });
    const [x] = find(tree, (el) => el.props?.["aria-label"] === "Close");
    (x!.props.onClick as () => void)();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("a click on the dimmed app closes it; a click in the window, or a press that started in it, doesn't", () => {
    const { tree, onClose } = call({ page: "users" });
    expect(tree.props.className).toBe("sw-scrim");
    const down = tree.props.onMouseDown as (e: unknown) => void;
    const click = tree.props.onClick as (e: unknown) => void;
    const scrim = {}, inside = {};
    // a press and a release on the dimmed app
    down({ target: scrim, currentTarget: scrim });
    click({ target: scrim, currentTarget: scrim });
    expect(onClose).toHaveBeenCalledTimes(1);
    // a click in the window
    down({ target: inside, currentTarget: scrim });
    click({ target: inside, currentTarget: scrim });
    expect(onClose).toHaveBeenCalledTimes(1);
    // a press in the window (selecting text in a field) that ends on the dimmed app
    down({ target: inside, currentTarget: scrim });
    click({ target: scrim, currentTarget: scrim });
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("Ctrl+, (Cmd+, on macOS)", () => {
  const k = (key: string, o: Partial<{ ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }> = {}) =>
    isSettingsKey({ key, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...o });
  it("is Ctrl+, or Cmd+,", () => {
    expect(k(",", { ctrlKey: true })).toBe(true);
    expect(k(",", { metaKey: true })).toBe(true);
  });
  it("is not a plain comma, nor with Shift or Alt, nor Ctrl with another key", () => {
    expect(k(",")).toBe(false);
    expect(k(",", { ctrlKey: true, shiftKey: true })).toBe(false);
    expect(k(",", { ctrlKey: true, altKey: true })).toBe(false);
    expect(k(".", { ctrlKey: true })).toBe(false);
    expect(k("k", { ctrlKey: true })).toBe(false);
  });
});
