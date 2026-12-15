// GA-392 QA: the Settings window's search (lib/settingsSearch.ts), its matching and its results without a DOM. Matching
// ignores case and accents, and every word of the query must be the start of a word of the name (or of the name and its
// description together); names come first, then description matches, each in the window's order, at most 30. Without the
// content drawn (before Settings has been opened, or for Usage and Users), the groups and their items are found: Usage ›
// Subscription and so on. Team stays a page (GA-391), so it isn't found. SettingsSearch.test.tsx searches a drawn window.
import { afterEach, describe, expect, it } from "vitest";
import { fold, forgetDrawn, MAX_RESULTS, matches, placeText, searchEntries, settingsEntries, words, type SearchEntry } from "./settingsSearch";
import { WINDOW_GROUPS } from "./settingsWindow";

const entry = (name: string, text?: string, place: string[] = ["Settings", "Runs", "Runs"]): SearchEntry =>
  ({ key: `field|${name}`, kind: "field", page: "settings", item: "runs", name, place, text });
const names = (r: readonly SearchEntry[]) => r.map((e) => e.name);
/** What the search finds before any page is drawn: the groups and their items, each as name and place. */
const bare = (q: string) => searchEntries(q, settingsEntries(null, { page: "settings", item: "general" })).map((e) => [e.name, placeText(e)]);

afterEach(() => forgetDrawn());

describe("matching", () => {
  it("folds case and accents away", () => {
    expect(fold("Mémory")).toBe("memory");
    expect(fold("MÉMORY")).toBe("memory");
    expect(fold("Ça va, Ñandú")).toBe("ca va, nandu");
  });

  it("splits a text into its words, without punctuation", () => {
    expect(words("Spend per run ($)")).toEqual(["spend", "per", "run"]);
    expect(words("Settings › Agents and runs")).toEqual(["settings", "agents", "and", "runs"]);
    expect(words("  ")).toEqual([]);
  });

  it("needs every word of the query to be the start of a word", () => {
    const of = words("Memory for agent runs");
    expect(matches(["mem"], of)).toBe(true);
    expect(matches(["memory", "run"], of)).toBe(true); // run is the start of runs
    expect(matches(["memory", "per"], of)).toBe(false); // every word must match
    expect(matches(["emory"], of)).toBe(false); // the start of a word, not anywhere in it
    expect(matches([], of)).toBe(false);
  });
});

describe("searchEntries", () => {
  const all = [
    entry("Memory for agent runs", "How much memory all runs together may use"),
    entry("Runs at once", "All agents together, 1 to 20"),
    entry("Memory per run", "A run that needs more is stopped"),
    entry("Use memory", "Runs and the Chief's chat get their notes."),
    entry("Tool calls per run", "Every file read, edit and command is one."),
  ];

  it("finds by name, case- and accent-insensitive", () => {
    const want = ["Memory for agent runs", "Memory per run", "Use memory"];
    expect(names(searchEntries("memory", all))).toEqual(want);
    expect(names(searchEntries("MEMORY", all))).toEqual(want);
    expect(names(searchEntries("Mémory", all))).toEqual(want);
    expect(names(searchEntries("  mémOry  ", all))).toEqual(want);
  });

  it("needs every word of the query, in any order", () => {
    // Use memory comes after them: its description has Runs
    expect(names(searchEntries("memory run", all))).toEqual(["Memory for agent runs", "Memory per run", "Use memory"]);
    expect(names(searchEntries("run memory", all))).toEqual(["Memory for agent runs", "Memory per run", "Use memory"]);
    expect(names(searchEntries("memory per", all))).toEqual(["Memory per run"]);
    expect(names(searchEntries("memory zzz", all))).toEqual([]);
  });

  it("lists the names it matches first, then the ones it matches by their description, each in the window's order", () => {
    // "notes" is only in Use memory's description; "run" in four names and in Use memory's description (Runs)
    expect(names(searchEntries("notes", all))).toEqual(["Use memory"]);
    expect(names(searchEntries("run", all))).toEqual(["Memory for agent runs", "Runs at once", "Memory per run", "Tool calls per run", "Use memory"]);
    // "runs" isn't the start of "run"
    expect(names(searchEntries("runs", all))).toEqual(["Memory for agent runs", "Runs at once", "Use memory"]);
    // a description match needs every word too, from the name and the description together
    expect(names(searchEntries("tool command", all))).toEqual(["Tool calls per run"]);
    expect(names(searchEntries("chat memory", all))).toEqual(["Use memory"]);
  });

  it("finds nothing for an empty query or punctuation only", () => {
    expect(searchEntries("", all)).toEqual([]);
    expect(searchEntries("   ", all)).toEqual([]);
    expect(searchEntries("($)", all)).toEqual([]);
  });

  it(`shows at most ${MAX_RESULTS} results, names first`, () => {
    expect(MAX_RESULTS).toBe(30);
    const many = [
      ...Array.from({ length: 20 }, (_, i) => entry(`Other ${i}`, "a limit")),
      ...Array.from({ length: 20 }, (_, i) => entry(`Limit ${i}`)),
    ];
    const r = names(searchEntries("limit", many));
    expect(r).toHaveLength(30);
    expect(r.slice(0, 20)).toEqual(Array.from({ length: 20 }, (_, i) => `Limit ${i}`));
    expect(r.slice(20)).toEqual(Array.from({ length: 10 }, (_, i) => `Other ${i}`));
  });

  it("shows a place as its parts with › between them", () => {
    expect(placeText({ place: ["Settings", "Runs", "Screenshots"] })).toBe("Settings › Runs › Screenshots");
    expect(placeText({ place: ["Usage"] })).toBe("Usage");
    expect(placeText({ place: [] })).toBe("");
  });
});

describe("before a page is drawn: the groups and their items", () => {
  it("finds Usage › Subscription", () => {
    expect(bare("subscription")).toEqual([["Subscription", "Usage"]]);
    expect(bare("SUBSCRIPTION")).toEqual([["Subscription", "Usage"]]);
  });

  it("finds every group and item of the sidebar by its name, with its group as its place", () => {
    for (const g of WINDOW_GROUPS) {
      expect(bare(g.label)).toContainEqual([g.label, ""]);
      for (const [, , label] of g.items) expect(bare(label)).toContainEqual([label, g.label]);
    }
    // HT-32: Agents and runs is gone; its three tabs are found by their own names
    expect(bare("agents")).toEqual([["Agents", "Usage"]]);
    expect(bare("coding")).toEqual([["Coding CLIs", "Settings"]]);
    expect(bare("defaults")).toEqual([["Defaults", "Settings"]]);
    expect(bare("runs")).toEqual([["Runs", "Settings"]]);
    expect(bare("users")).toEqual([["Users", ""]]);
  });

  it("opens a group's first item (Users: the page), and an item itself", () => {
    const all = settingsEntries(null, { page: "settings", item: "general" });
    const find = (name: string) => all.find((e) => e.name === name)!;
    expect([find("Usage").page, find("Usage").item]).toEqual(["usage", "subscription"]);
    expect([find("Users").page, find("Users").item]).toEqual(["users", undefined]);
    expect([find("Settings").page, find("Settings").item]).toEqual(["settings", "general"]);
    expect([find("Hersir Cloud").page, find("Hersir Cloud").item]).toEqual(["settings", "cloud"]);
    // every entry is found again by its key
    expect(new Set(all.map((e) => e.key)).size).toBe(all.length);
  });

  // HT-113: the Team page stays a page; "team" finds Settings › Team, the team rules' tab, and nothing else
  it("finds Settings › Team (the team rules), not the Team page", () => {
    expect(bare("team")).toEqual([["Team", "Settings"]]);
  });
});
