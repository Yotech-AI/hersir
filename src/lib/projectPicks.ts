// HT-23: another model for one request. For each project named with @ in the chat's text box, a pill in the box's bottom
// row shows what its agents run on (the project's own line, else the agents' line of Settings → Defaults); a pick there
// holds for the cards made for that project from this message only, also those its Coordinator makes from the Chief's
// hand-over in that turn. The words and the reading of the text are here, pure, so they are tested.
import type { ChatCli, ModelOption, Project, RunsOn, RunsOnPick } from "../types";
import { CLAUDE_CODE, onlyCantChat } from "./clis";
import { ITEM_LINK_SOURCE, parseItemUrl } from "./itemLinks";
import { pillText } from "./runsOnPill";

/** The pills' picks, by project key. */
export type Picks = Readonly<Record<string, RunsOn>>;

/** The popover's first choice on a project's pill. */
export const BACK_TO_DEFAULT = "Back to the project's default";
/** Its title. */
export const BACK_TO_DEFAULT_TITLE = "Its own line of Settings → Defaults → Per project, else the agents' line";
/** A project's pill's title: what it shows, and that a pick holds only for the cards this request makes in that project. */
export const projectPillTitle = (name: string): string =>
  `What ${name}'s agents run on. A pick holds only for the cards this request makes in ${name}`;
/** What a changed pill ends with. */
export const THIS_REQUEST = "this request";
/** What the line under the answer ends with, after the pick. */
export const THIS_CARD_ONLY = "this card only";
export const THESE_CARDS_ONLY = "these cards only";

/** The keys of the projects the text links with @ (`[website](hersir:project/SITE)`), in the order they are named, each
 *  once. */
export function namedProjects(md: string): string[] {
  const out: string[] = [];
  const re = new RegExp(ITEM_LINK_SOURCE, "g");
  for (let m = re.exec(md); m; m = re.exec(md)) {
    const target = parseItemUrl(`hersir:${m[2]}/${m[3]}`);
    if (target?.kind !== "project") continue;
    const key = target.key.toUpperCase();
    if (!out.includes(key)) out.push(key);
  }
  return out;
}

/** The picks that go with the message `md`: those of the projects it still names, in the order they are named. */
export function picksToSend(md: string, picks: Picks): RunsOnPick[] {
  return namedProjects(md).flatMap((key) => (picks[key] ? [{ project: key, runsOn: picks[key]! }] : []));
}

/** What a project's agents run on, as its pill shows it before a pick: its own line, else the agents' line. */
export function projectLine(p: Pick<Project, "runsOn"> | undefined, agents: RunsOn | undefined): RunsOn {
  return p?.runsOn ?? agents ?? { cli: CLAUDE_CODE, model: null, effort: null };
}

/** A project named with @, as its pill (ProjectPills) or its row in the Chief chat's panel (HT-123) shows it: its line
 *  before a pick (`base`), the pick, and whether that differs from the base (`changed`). */
export type NamedProject = { key: string; project: Project; base: RunsOn; pick: RunsOn | undefined; changed: boolean };

/** The projects `keys` names that are there and not archived, in the order named, each with its line. */
export function namedRows(keys: readonly string[], projects: readonly Project[], picks: Picks, agents: RunsOn | undefined): NamedProject[] {
  return keys.flatMap((key) => {
    const project = projects.find((x) => x.key.toUpperCase() === key && x.status !== "archived");
    if (!project) return [];
    const base = projectLine(project, agents);
    const pick = picks[key];
    return [{ key, project, base, pick, changed: !!pick && !sameLine(pick, base) }];
  });
}

/** Whether two lines are the same: the same CLI (empty is Claude Code), model and effort. */
export function sameLine(a: RunsOn | null | undefined, b: RunsOn | null | undefined): boolean {
  if (!a || !b) return a === b;
  return (a.cli || CLAUDE_CODE) === (b.cli || CLAUDE_CODE) && (a.model ?? null) === (b.model ?? null) && (a.effort ?? null) === (b.effort ?? null);
}

/** The CLIs a project's pill offers: every one of Settings → Coding CLIs, as the chat lists them, except that a card's run
 *  may be on a CLI that can't run the chat (HT-106: an Other that reads plain text). One you aren't signed in to, or that
 *  isn't found, stays greyed with its reason. */
export function agentClis(clis: readonly ChatCli[]): ChatCli[] {
  return clis.map((c) => (onlyCantChat(c) ? { ...c, problem: null } : c));
}

/** The end of the line under the answer for cards made with a pick: "Opus 5.5 · High, this card only" (`n` cards: "these
 *  cards only" for more than one). */
export function pickNote(line: RunsOn, models: ModelOption[] | null, n = 1): string {
  return `${pillText(line, models)}, ${n === 1 ? THIS_CARD_ONLY : THESE_CARDS_ONLY}`;
}
