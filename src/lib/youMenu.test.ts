// GA-391 QA: who "you" are at the bottom of the sidebar, and the menu your name opens (lib/youMenu.ts). You are the person
// whose id is youId, named as the users list names them (their name), with their email when they have one; without a name
// yet, or on another computer's workspace before it answers (youId ""), the button says You. The menu lists Usage, Team,
// Users and Settings, word for word, with the sidebar's old Company icons; Usage, Users and Settings go to the Settings
// window's addresses, Team to the Team page; Settings shows its shortcut, Ctrl , or ⌘ , on macOS.
import { afterEach, describe, expect, it, vi } from "vitest";
import { ChartColumn, Network, Settings, Users } from "lucide-react";
import { settingsKeyLabel, youItems, youOf } from "./youMenu";
import { href, parseHash } from "../router";
import { isSettingsKey } from "./settingsWindow";
import type { Person } from "../types";

const person = (id: string, name: string, email?: string | null): Person => ({ id, name, handle: name.toLowerCase(), email, openTasks: 0 });
const PEOPLE = [person("u1", "Jeffrey Sevinga", "jeffrey@example.com"), person("u2", "Anna", null), person("u3", "   ", "blank@example.com")];

const MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
afterEach(() => { vi.unstubAllGlobals(); });

describe("you (youOf)", () => {
  it("is the person whose id is youId, by their name, with their email", () => {
    expect(youOf(PEOPLE, "u1")).toEqual({ name: "Jeffrey Sevinga", email: "jeffrey@example.com" });
  });
  it("has no email when the person has none", () => {
    expect(youOf(PEOPLE, "u2")).toEqual({ name: "Anna", email: null });
    expect(youOf([person("u4", "Bo", "  ")], "u4")).toEqual({ name: "Bo", email: null });
  });
  it("is You without a name yet: no people yet, no such person, an empty name, or another computer's workspace before it answers", () => {
    expect(youOf(null, "u1")).toEqual({ name: "You", email: null });
    expect(youOf(undefined, "u1")).toEqual({ name: "You", email: null });
    expect(youOf([], "u1")).toEqual({ name: "You", email: null });
    expect(youOf(PEOPLE, "nobody")).toEqual({ name: "You", email: null });
    expect(youOf(PEOPLE, "u3").name).toBe("You");
    // youId "" (App's `you` while the shown computer hasn't answered): never someone else, even a person with an empty id
    expect(youOf([person("", "Someone else"), ...PEOPLE], "")).toEqual({ name: "You", email: null });
  });
  it("trims the name and the email", () => {
    expect(youOf([person("u5", "  Jeffrey  ", " j@example.com ")], "u5")).toEqual({ name: "Jeffrey", email: "j@example.com" });
  });
});

describe("the menu's items (youItems)", () => {
  it("are Usage, Team, Users and Settings, word for word and in this order", () => {
    expect(youItems().map((i) => i.label)).toEqual(["Usage", "Team", "Users", "Settings"]);
  });
  it("have the sidebar's old Company icons: ChartColumn, Network, Users and Settings", () => {
    expect(youItems().map((i) => i.icon)).toEqual([ChartColumn, Network, Users, Settings]);
  });
  it("go to #/usage, #/team, #/users and #/settings, the Settings window's addresses and the Team page", () => {
    const items = youItems();
    expect(items.map((i) => href(i.to))).toEqual(["#/usage", "#/team", "#/users", "#/settings"]);
    for (const i of items) expect(parseHash(href(i.to))).toEqual(i.to);
  });
  it("give only Settings a shortcut", () => {
    expect(youItems().map((i) => i.kbd ?? null)).toEqual([null, null, null, settingsKeyLabel()]);
  });
});

describe("Settings' shortcut in the menu (settingsKeyLabel)", () => {
  it.each([["Linux", LINUX, "Ctrl ,"], ["Windows", WINDOWS, "Ctrl ,"], ["macOS", MAC, "⌘ ,"]])("is shown on %s as %s", (_, userAgent, label) => {
    vi.stubGlobal("navigator", { userAgent });
    expect(settingsKeyLabel()).toBe(label);
    expect(youItems().find((i) => i.label === "Settings")?.kbd).toBe(label);
  });
  it("is Ctrl , without a navigator (outside a browser)", () => {
    vi.stubGlobal("navigator", undefined);
    expect(settingsKeyLabel()).toBe("Ctrl ,");
  });
  it("is the key that opens the Settings window: Ctrl+, on Linux, Cmd+, on macOS", () => {
    vi.stubGlobal("navigator", { userAgent: LINUX });
    expect(isSettingsKey({ key: ",", ctrlKey: true, metaKey: false, altKey: false, shiftKey: false } as KeyboardEvent)).toBe(true);
    vi.stubGlobal("navigator", { userAgent: MAC });
    expect(isSettingsKey({ key: ",", ctrlKey: false, metaKey: true, altKey: false, shiftKey: false } as KeyboardEvent)).toBe(true);
  });
});
