// HT-136: the Teams switch, word for word (every Teams card): every Teams place on screen, on the desktop and on
// app.hersir.dev, shows only when TEAMS_ON. Release builds don't set VITE_HERSIR_TEAMS, so a release shows nothing of
// Teams until it is turned on; tests (vitest.config.ts), `npm run dev` (vite.config.ts) and scripts/ui-test.sh (its
// build, scripts/app-ready.sh) set it to "1".
//
// HT-142 (HT-f): the words of HT-a's design (design/teams/README.md on HT-134's branch, "Final texts"), and the small
// rules the screens share: who may write, a claim in words, the outbox's line.
import type { CardClaim, OutboxItem, Workspace, WorkspaceRole } from "../types";

export const TEAMS_ON: boolean = import.meta.env?.VITE_HERSIR_TEAMS === "1";

// ---- the words (research 5.1; HT-a's design, HT-134, in their final form) ----

/** Settings → Hersir Cloud → Workspaces: its line. */
export const WORKSPACES_TEXT = "Share projects with a team. Members, roles and the plan are on app.hersir.dev.";
/** Under the list. */
export const WORKSPACES_HINT = "Open a workspace here to share this computer's projects with it and to take its cards.";
/** No workspace yet. */
export const NO_WORKSPACES = "No workspaces yet. Make one on app.hersir.dev.";
/** Signed out (TD02). */
export const WORKSPACES_SIGNED_OUT = "Sign in to Hersir Cloud above to see your workspaces.";
/** Looking (TD04). */
export const WORKSPACES_LOOKING = "Looking for your workspaces…";
/** Hersir Cloud can't be reached (TD05). */
export const WORKSPACES_OFFLINE = "Hersir Cloud can't be reached. Hersir tries again in 30 seconds.";
/** The outbox's field. */
export const OUTBOX_HINT = "Changes wait here while Hersir Cloud can't be reached, and go in order.";
/** Where the rest is. */
export const APP_URL = "https://app.hersir.dev";

/** Open a workspace on this computer (TD07). */
export const OPEN_WS_ASK = (name: string) => `Open ${name} on this computer?`;
export const openWsText = (name: string, viewer: boolean) =>
  `Its shared projects show in the sidebar under ${name}; open each one here with your clone of its repository.${viewer
    ? " You're a viewer, so you read them here and change nothing." : ""}`;
/** Close a workspace on this computer (TD08). */
export const CLOSE_WS_ASK = (name: string) => `Close ${name} on this computer?`;
export const closeWsText = (copies: string[], hosted: string[], name: string): string => {
  const parts: string[] = [];
  if (copies.length) parts.push(`The ${copies.length === 1 ? "copy" : "copies"} of ${joinNames(copies)} ${copies.length === 1 ? "goes" : "go"} from this computer; your branches and worktrees stay.`);
  if (hosted.length) parts.push(`${joinNames(hosted)} ${hosted.length === 1 ? "is" : "are"} shared from here: stop sharing ${hosted.length === 1 ? "it" : "them"} first.`);
  if (!parts.length) parts.push(`Hersir stops following ${name}'s changes on this computer.`);
  return parts.join(" ");
};

/** Share with a workspace: what goes up, and what stays here (5.1; the design's two headings). */
export const SHARE_GOES = "The project's name and key, its columns, cards, comments, labels and short summaries of runs.";
export const SHARE_STAYS = "The code, the folder and its setup commands, run logs, chats, Memory, agents and every key.";
export const SHARE_LEAD = "Its members see the board on app.hersir.dev and can open it in Hersir on their own computers. The project stays on this computer, which keeps the board in step.";
export const SHARE_SECRET = "A comment or description that looks like it holds a secret stays here, and Hersir tells you.";
export const SHARE_TITLE = (key: string) => `Share ${key} with a workspace`;
export const SHARE_NO_ROLE = "Your role can't share projects in these workspaces.";
export const STOP_ASK = (key: string, name: string) => `Stop sharing ${key} with ${name}?`;
export const STOP_TEXT = "It stays on this computer as it is. The workspace's members can't see it any more, and their copies go from their computers.";

/** Open on this computer (TD15–TD17). */
export const OPEN_PROJECT_TITLE = (name: string) => `Open ${name} on this computer`;
export const OPEN_PROJECT_LEAD = "To take its cards here, Hersir needs your clone of its repository and which of your agents work its columns.";
export const OPEN_PROJECT_COLUMNS_HINT = "These are this computer's own: the workspace doesn't see them. Your agents start only the cards you take.";
export const cloneOf = (repo: string, branch: string | null) => `A clone of ${repo}${branch ? `, on ${branch}` : ""}.`;
export const notItsClone = (folder: string, theirs: string | null, repo: string) =>
  theirs ? `${folder} is a clone of ${theirs}, not of ${repo}.` : `${folder} isn't a clone of ${repo}.`;
export const keyTakenTitle = (key: string) => `You have a project ${key} on this computer already`;
export const keyTakenText = (ws: string, key: string) => `Rename it to open ${ws}'s ${key} here. The key is in the project's Edit.`;

/** The outbox's list (TD19). */
export const OUTBOX_TITLE = "Waiting to be sent";
export const WAITS = "Waits to be sent";

/** A shared card (TD21–TD29, TC04). */
export const NOBODY_YET = "Nobody yet";
export const TAKE_ALONE = "Nobody runs it before you take it.";
export const TAKE_NOBODY = "Nobody has taken it";
export const TAKE_NOBODY_LINE = "Take it, and your agents start it on this computer.";
export const TAKE_OFFLINE = "Take works once Hersir Cloud can be reached";
export const TAKE_OFFLINE_LINE = "A shared card needs its claim from Hersir Cloud first, so no two computers run it.";
export const ASSIGN_HINT = "A card you give someone waits for their Take.";
export const NO_COMPUTER = "No computer yet: can't take cards";
export const membersOf = (ws: string) => `${ws}'s members`;
/** "Yotech's", "Kade Logistics'". */
export const possessive = (name: string) => (name.endsWith("s") ? `${name}'` : `${name}'s`);
export const viewerLine = (ws: string) => `You can only view ${possessive(ws)} projects.`;
export const tookFirst = (name: string, card: string, device: string) => `${name} took ${card} on ${device} a moment ago`;
export const tookFirstLine = (first: string) => `Your agents leave it. Ask ${first} in a comment if you want it back.`;
export const yoursElsewhere = (device: string) => `Taken by you on ${device}`;
export const yoursElsewhereLine = (here: string | null, device: string) =>
  `Your agents${here ? ` on ${here}` : " here"} leave it. Release it on ${device} to take it here.`;

/** The description conflict (TC01). */
export const CONFLICT_LINE = "Yours is kept below. Pick one; the other is in the card's Activity.";

// ---- the rules ----

const ROLES: Record<WorkspaceRole, string> = { owner: "Owner", admin: "Admin", member: "Member", viewer: "Viewer" };
/** A role as a chip shows it. */
export const roleLabel = (role: WorkspaceRole | string): string => ROLES[role as WorkspaceRole] ?? role;
/** Whether a role may share a project (a viewer never writes). */
export const mayShare = (w: Workspace): boolean => w.role !== "viewer";
/** Whether a role writes on a workspace's boards: members and up; a viewer never writes (HC-d). */
export const mayWrite = (role: WorkspaceRole | string | null | undefined): boolean => role === "owner" || role === "admin" || role === "member";

/** "Ana", "Ana and Ben", "Ana, Ben and Lotte". */
export function joinNames(xs: string[]): string {
  return xs.length <= 1 ? xs.join("") : `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}`;
}
/** A person's first name ("Ben Smit" → "Ben"). */
export const firstName = (name: string) => name.trim().split(/\s+/)[0] || name;

/** "Taken by Ben Smit on MacBook" as the property shows it: "Ben Smit on MacBook", or "you on PC". */
export const takenValue = (c: CardClaim) => `${c.isYours ? "you" : c.memberName} on ${c.deviceName}`;
/** "Taken by Ana on PC" on a board card. */
export const takenTag = (c: CardClaim) => `Taken by ${c.isYours ? "you" : firstName(c.memberName)} on ${c.deviceName}`;

/** The outbox's line in the sidebar's foot (TD18–TD20): "2 changes wait to be sent", "Offline: 3 changes wait to be
 *  sent", or "1 change not sent" while one was refused; null when nothing waits. */
export function waitingLine(items: OutboxItem[], offline = false): string | null {
  const refused = items.filter((i) => i.refused !== null).length;
  if (refused > 0) return refused === 1 ? "1 change not sent" : `${refused} changes not sent`;
  const n = items.length;
  if (n === 0) return null;
  const line = n === 1 ? "1 change waits to be sent" : `${n} changes wait to be sent`;
  return offline ? `Offline: ${line}` : line;
}

/** The card an outbox line names ("GFW-12: moved to Review" → "GFW-12"), else null. */
export const cardOf = (what: string): string | null => /\b([A-Z][A-Z0-9]*-\d+)\b/.exec(what)?.[1] ?? null;

/** "Written by Lotte de Vries on 9 Dec · changed by Ana Ruiz 1 h ago" (TD21): who made the card and who changed it last,
 *  from its activity; null when neither is known. */
export function wroteLine(made: { name: string; at: number } | null, changed: { name: string; ago: string } | null): string | null {
  const day = (ms: number) => new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "short" });
  const a = made ? `Written by ${made.name} on ${day(made.at)}` : null;
  const b = changed ? `changed by ${changed.name} ${changed.ago}` : null;
  if (a && b) return `${a} · ${b}`;
  if (a) return a;
  return b ? b[0]!.toUpperCase() + b.slice(1) : null;
}
