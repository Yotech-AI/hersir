import type { CliKind, CliTools, CliToolsSave } from "../types";

// HT-20: the agent form has no Tools section any more. An agent's CLI tools stay as they were saved, and its CLI change
// still fits them to the new CLI; the form changes only the Chief's Auto for tools from outside Hersir (GA-418).

export const NO_CLI_TOOLS: CliTools = { webSearch: false, webFetch: false, fetchDomains: [], insecureCerts: false, builtin: [], slashCommands: false,
  screenshots: false };

export const cliToolsFrom = (t?: CliTools | null): CliTools => ({
  webSearch: !!t?.webSearch, webFetch: !!t?.webFetch, fetchDomains: [...(t?.fetchDomains ?? [])], insecureCerts: !!t?.insecureCerts, builtin: [...(t?.builtin ?? [])],
  slashCommands: !!t?.slashCommands, screenshots: !!t?.screenshots,
  // GA-271: Web on Allow for the Chief, as saved before HT-20; left out is Ask for my OK, as in data saved before.
  ...(t?.webTrusted ? { webTrusted: true } : {}),
  // GA-418: the Chief's tools from outside Hersir on Auto; left out is Ask for my OK, as in data saved before.
  ...(t?.outsideAuto ? { outsideAuto: true } : {}),
});

/** What a CLI of `kind` keeps of the switches when an agent moves to it (and what is saved for it). Take screenshots is
 *  kept, and so is the Chief's Auto for tools from outside Hersir (GA-418), which is no tool of the CLI's. */
export function fitCliTools(t: CliTools, kind: CliKind): CliTools {
  switch (kind) {
    case "claude_code": return t;
    case "codex": return { ...t, webFetch: false, fetchDomains: [], builtin: [], slashCommands: false };
    case "gemini": return { ...t, webSearch: false, fetchDomains: [], builtin: [], slashCommands: false };
    default: return { ...NO_CLI_TOOLS, screenshots: t.screenshots, ...(t.outsideAuto ? { outsideAuto: true } : {}) };
  }
}

/** What saving `t` sends: the fetch domains only with fetching on, and Take screenshots only when it changed from `was`,
 *  so an agent that never set it keeps its role's default (left out, the saved switch stays). */
export function cliToolsToSave(t: CliTools, was: CliTools): CliToolsSave {
  const { screenshots, ...rest } = t;
  return { ...rest, fetchDomains: t.webFetch ? t.fetchDomains : [], ...(screenshots !== was.screenshots ? { screenshots } : {}) };
}

export function sameCliTools(a: CliTools, b: CliTools): boolean {
  const norm = (t: CliTools) => JSON.stringify({ ...t, fetchDomains: t.webFetch ? t.fetchDomains : [], builtin: [...t.builtin].sort(), webTrusted: !!t.webTrusted,
    outsideAuto: !!t.outsideAuto });
  return norm(a) === norm(b);
}
