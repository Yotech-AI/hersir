// HT-151 (design/pwa-2/README.md, *The chat* 8; C4, C5): what the chat's blocks say on a phone (components/phone/PhoneBlocks.tsx).
// Pure, so it is tested. Every state shown by colour has a dot before its word (web/StatusDot.tsx): live while an agent
// works on the card, needs for what needs you, success for done or passed, danger for failed, and the hollow ring for the
// rest, which has no colour of its own.
import type { PullRow, Task } from "../types";
import { pullStanding } from "./chatBlocks";
import type { Status } from "../web/StatusDot";

/** A state as its dot and its words. */
export type BlockState = { status: Status; text: string };

/** Two answers sit side by side; one, or three and more, one under the other. */
export const answersSideBySide = (n: number): boolean => n === 2;

/** Where a permission question's command runs: "In HT-131's worktree on PC" for an agent's run on a card, "On PC" for the
 *  Chief's or a Coordinator's own. `host`: the computer's name; without it, "your computer". */
export function permissionWhere(card: string | null | undefined, host: string | null | undefined): string {
  const on = host?.trim() || "your computer";
  return card ? `In ${card}'s worktree on ${on}` : `On ${on}`;
}

/** The command a permission question shows: its commands, a line each, else what the tool is for. */
export const permissionWhat = (w: { commands?: string[] | null; text?: string | null }): string =>
  w.commands?.length ? w.commands.join("\n") : (w.text ?? "").trim();

/** An agent at work on a card: "Frontend Agent is working"; its name not known yet, "An agent is working". */
export const agentWorking = (name: string | null | undefined): string => (name ? `${name} is working` : "An agent is working");

/** Where the pull request is: "GitHub" or "Bitbucket". */
export const pullHost = (provider: PullRow["provider"]): string => (provider === "bitbucket" ? "Bitbucket" : "GitHub");

/** A pull request's state, as its block's last line: merged, closed, then for an open one its conflicts, its checks and
 *  QA's verdict, else Draft or Open. */
export function pullState(r: Pick<PullRow, "state" | "checks" | "qa" | "conflicts">): BlockState {
  if (r.state === "merged") return { status: "success", text: "Merged" };
  if (r.state === "closed") return { status: "off", text: "Closed" };
  if (r.conflicts === true) return { status: "danger", text: "Conflicts" };
  if (r.checks === "failed") return { status: "danger", text: "Checks failed" };
  if (r.checks === "running") return { status: "off", text: "Checks running" };
  if (r.qa === "failed") return { status: "danger", text: "QA failed" };
  if (r.checks === "passed") return { status: "success", text: "Checks passed" };
  if (r.qa === "passed") return { status: "success", text: "QA passed" };
  return r.state === "draft" ? { status: "off", text: "Draft" } : { status: "off", text: "Open" };
}

/** A card's state, as its block's last line. `working`: the agent at work on it now (its name, "" while it isn't known),
 *  null when none is. `pull`: its pull request. An agent at work first, then a hold for you, then what its open pull
 *  request's checks or QA say, then Done (Merged) or Cancelled, else Not running. */
export function cardState(t: Pick<Task, "hold" | "withLead" | "stateCategory">, working: string | null, pull?: Pick<PullRow, "state" | "checks" | "qa"> | null): BlockState {
  if (working !== null) return { status: "live", text: agentWorking(working) };
  if (t.hold && !t.withLead) return { status: "needs", text: "On hold" };
  const standing = pull ? pullStanding(pull) : null;
  if (standing) return { status: standing.kind === "passed" ? "success" : standing.kind === "failed" ? "danger" : "off", text: standing.text };
  if (t.stateCategory === "done") return { status: "success", text: pull?.state === "merged" ? "Merged" : "Done" };
  if (t.stateCategory === "cancelled") return { status: "off", text: "Cancelled" };
  return { status: "off", text: "Not running" };
}

/** Under a permission question's command, cut at three lines: open it to read all, and fold it again. */
export const SHOW_ALL = "Show all";
export const SHOW_LESS = "Show less";
