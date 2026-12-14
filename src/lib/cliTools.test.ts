// The agent's CLI tools as the agent form keeps them (HT-20: the form has no Tools section any more). Its switches stay as
// they were saved, a move to another CLI still fits them to it, and only the Chief's Auto for tools from outside Hersir
// (GA-418) changes in the form. These helpers came from AgentCliTools.test.tsx, whose component went with the section.
import { describe, expect, it } from "vitest";
import { cliToolsFrom, cliToolsToSave, fitCliTools, NO_CLI_TOOLS, sameCliTools } from "./cliTools";
import type { CliTools } from "../types";

describe("the CLI tools' helpers", () => {
  it("keep only what each CLI takes", () => {
    const all: CliTools = { webSearch: true, webFetch: true, fetchDomains: ["docs.rs"], insecureCerts: true, builtin: ["FancyNewTool"], slashCommands: true,
      screenshots: true };
    expect(fitCliTools(all, "claude_code")).toEqual(all);
    expect(fitCliTools(all, "codex")).toEqual({ ...all, webFetch: false, fetchDomains: [], builtin: [], slashCommands: false });
    expect(fitCliTools(all, "gemini")).toEqual({ ...all, webSearch: false, fetchDomains: [], builtin: [], slashCommands: false });
    // Take screenshots (GA-182) is kept
    expect(fitCliTools(all, "other")).toEqual({ ...NO_CLI_TOOLS, screenshots: true });
    expect(NO_CLI_TOOLS).toEqual({ webSearch: false, webFetch: false, fetchDomains: [], insecureCerts: false, builtin: [], slashCommands: false,
      screenshots: false });
  });

  it("compare the switches: domains only with fetching on, built-in tools in any order", () => {
    expect(sameCliTools({ ...NO_CLI_TOOLS, fetchDomains: ["x.com"] }, NO_CLI_TOOLS)).toBe(true);
    expect(sameCliTools({ ...NO_CLI_TOOLS, builtin: ["B", "A"] }, { ...NO_CLI_TOOLS, builtin: ["A", "B"] })).toBe(true);
    expect(sameCliTools({ ...NO_CLI_TOOLS, webSearch: true }, NO_CLI_TOOLS)).toBe(false);
  });

  it("read Slash commands and skills off for an agent saved without it, and a change to it counts as a change to save", () => {
    expect(cliToolsFrom({ webSearch: true, webFetch: false, fetchDomains: [], insecureCerts: false, builtin: [] } as unknown as CliTools).slashCommands).toBe(false);
    expect(cliToolsFrom(null).slashCommands).toBe(false);
    expect(cliToolsFrom({ ...NO_CLI_TOOLS, slashCommands: true }).slashCommands).toBe(true);
    expect(sameCliTools({ ...NO_CLI_TOOLS, slashCommands: true }, NO_CLI_TOOLS)).toBe(false);
    expect(sameCliTools(cliToolsFrom({ ...NO_CLI_TOOLS, slashCommands: true }), { ...NO_CLI_TOOLS, slashCommands: true })).toBe(true);
  });
});

describe("Web on Allow for the Chief, as saved before HT-20 (GA-271)", () => {
  const web = { ...NO_CLI_TOOLS, webSearch: true, webFetch: true };

  it("reads saved tools without webTrusted as Ask, keeps Allow, and counts Allow and Ask as a change to save", () => {
    expect(cliToolsFrom({ ...web }).webTrusted).toBeUndefined();
    expect(cliToolsFrom(null).webTrusted).toBeUndefined();
    expect(cliToolsFrom({ ...web, webTrusted: true }).webTrusted).toBe(true);
    expect(sameCliTools(web, { ...web, webTrusted: false })).toBe(true);
    expect(sameCliTools(web, { ...web, webTrusted: true })).toBe(false);
    expect(cliToolsToSave({ ...web, webTrusted: true }, web)).toMatchObject({ webTrusted: true });
    expect(fitCliTools({ ...web, webTrusted: true }, "codex").webTrusted).toBe(true);
  });
});

describe("the Chief's Auto for tools from outside Hersir (GA-418)", () => {
  const web = { ...NO_CLI_TOOLS, webSearch: true, webFetch: true };

  it("reads saved tools without outsideAuto as Ask, keeps Auto, and counts Auto and Ask as a change to save", () => {
    expect(cliToolsFrom({ ...web }).outsideAuto).toBeUndefined();
    expect(cliToolsFrom(null).outsideAuto).toBeUndefined();
    expect(cliToolsFrom({ ...web, outsideAuto: false }).outsideAuto).toBeUndefined();
    expect(cliToolsFrom({ ...web, outsideAuto: true }).outsideAuto).toBe(true);
    expect(cliToolsFrom({ ...web, webTrusted: true, outsideAuto: true })).toMatchObject({ webTrusted: true, outsideAuto: true });
    expect(sameCliTools(web, { ...web, outsideAuto: true })).toBe(false);
    expect(sameCliTools({ ...web, outsideAuto: true }, { ...web, outsideAuto: true })).toBe(true);
    expect(cliToolsToSave({ ...web, outsideAuto: true }, web)).toMatchObject({ outsideAuto: true });
    // a move to another CLI keeps it: it is no tool of the CLI's
    for (const kind of ["claude_code", "codex", "gemini", "other"] as const) {
      expect(fitCliTools({ ...web, outsideAuto: true }, kind).outsideAuto, kind).toBe(true);
      expect(fitCliTools(web, kind).outsideAuto, kind).toBeFalsy();
    }
  });

  it("is the only change a save sends: the other switches go back as they were saved (HT-20)", () => {
    const saved: CliTools = { webSearch: true, webFetch: true, fetchDomains: ["docs.rs"], insecureCerts: true, builtin: ["NotebookEdit"], slashCommands: true,
      screenshots: true, webTrusted: true };
    const was = cliToolsFrom(saved);
    const sent = cliToolsToSave({ ...was, outsideAuto: true }, was);
    const { outsideAuto, ...rest } = sent;
    expect(outsideAuto).toBe(true);
    // Take screenshots didn't change, so it is left out and stays as saved
    expect(rest).toEqual({ webSearch: true, webFetch: true, fetchDomains: ["docs.rs"], insecureCerts: true, builtin: ["NotebookEdit"], slashCommands: true,
      webTrusted: true });
  });
});
