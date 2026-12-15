// Settings → Runs → the board watch (HT-49): Coordinators watch their boards (HT-64's `watchBoards`) and the Chief's
// heartbeat (HT-72: the Chief's `board_check_minutes`), which left the Chief's agent form.
import type { AgentInput, Member } from "../types";
import { draftFrom, inputFrom } from "./agents";

export const WATCH_SWITCH = "Coordinators watch their boards";
export const WATCH_HINT = "Hersir wakes a project's Coordinator when something happens on its board.";
export const HEARTBEAT_LABEL = "The Chief's heartbeat";
export const HEARTBEAT_HINT = "Every N minutes the Chief looks across the boards for anything stuck.";
export const HEARTBEAT_OFF_HINT = "Turn on the switch above to change the heartbeat.";
export const NO_CHIEF_HINT = "There is no Chief yet: add one on the Team page.";

/** The minutes field as the Chief has them now: "" when its heartbeat is off. */
export function heartbeatText(minutes: number | null | undefined): string {
  return minutes && minutes > 0 ? String(minutes) : "";
}

/** Why `text` can't be saved as the heartbeat, or null: a whole number from 5 to 1440, or empty for off. */
export function heartbeatError(text: string): string | null {
  const t = text.trim();
  if (t === "") return null;
  const n = Number(t);
  return Number.isInteger(n) && n >= 5 && n <= 1440 ? null : "Pick a number from 5 to 1440, or leave it empty for off";
}

/** What update_agent saves for the Chief `chief` with heartbeat `text`: the rest as saved, `boardCheckMinutes` the number,
 *  0 (off) when empty. */
export function heartbeatInput(chief: Member, text: string): AgentInput {
  const t = text.trim();
  return { ...inputFrom(draftFrom(chief)), boardCheckMinutes: t === "" ? 0 : Number(t) };
}
