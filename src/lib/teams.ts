// HT-136: the Teams switch, word for word (every Teams card): every Teams place on screen, on the desktop and on
// app.hersir.dev, shows only when TEAMS_ON. Release builds don't set VITE_HERSIR_TEAMS, so a release shows nothing of
// Teams until it is turned on; tests (vitest.config.ts), `npm run dev` (vite.config.ts) and scripts/ui-test.sh (its
// build, scripts/app-ready.sh) set it to "1".
import type { OutboxItem, Workspace, WorkspaceRole } from "../types";

export const TEAMS_ON: boolean = import.meta.env?.VITE_HERSIR_TEAMS === "1";

// ---- the words (research 5.1; HT-a's design brings them to their final form) ----

/** Settings → Hersir Cloud → Workspaces: its line. */
export const WORKSPACES_TEXT = "Share projects with a team. Members, roles and the plan are on app.hersir.dev.";
/** Under the list. */
export const WORKSPACES_HINT = "Open a workspace here to share this computer's projects with it.";
/** No workspace yet. */
export const NO_WORKSPACES = "No workspaces yet. Make one on app.hersir.dev.";
/** The outbox's field. */
export const OUTBOX_HINT = "Changes wait here while Hersir Cloud can't be reached, and go in order.";
/** Where the rest is. */
export const APP_URL = "https://app.hersir.dev";

/** Share with a workspace: what goes up, and what stays here (5.1). */
export const SHARE_GOES = "Goes up: the project's name and key, its columns, cards, comments, labels and short summaries of runs.";
export const SHARE_STAYS = "Stays here: the code, the folder and its setup commands, run logs, chats, Memory, agents and every key.";
export const SHARE_TITLE = (key: string) => `Share ${key} with a workspace`;
export const STOP_ASK = (key: string, name: string) => `Stop sharing ${key} with ${name}?`;
export const STOP_TEXT = "It stays on this computer as it is. The workspace's members can't see it any more.";

const ROLES: Record<WorkspaceRole, string> = { owner: "Owner", admin: "Admin", member: "Member", viewer: "Viewer" };
/** A role as a chip shows it. */
export const roleLabel = (role: WorkspaceRole | string): string => ROLES[role as WorkspaceRole] ?? role;
/** Whether a role may share a project (a viewer never writes). */
export const mayShare = (w: Workspace): boolean => w.role !== "viewer";

/** "Offline: 3 changes wait to be sent" (5.1, the sidebar's foot); null when nothing waits. */
export const waitingLine = (items: OutboxItem[]): string | null => {
  const n = items.filter((i) => i.refused === null).length;
  if (n === 0) return null;
  return n === 1 ? "1 change waits to be sent" : `${n} changes wait to be sent`;
};
