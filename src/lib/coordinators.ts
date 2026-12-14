// HT-48: the projects' Coordinators on screen. What each does now (coordinators, read again on the chat's notices and when
// a chat turn starts or ends), the words the chat and the side panel's Projects tab use for it, and which messages of the
// main chat are a Coordinator's (HT-45: meta {"kind": "coordinator", "project": "<KEY>", "thread": "<id>"}).
import { useEffect } from "react";
import { coordinators, onChatChanged } from "../api";
import type { CoordinatorState } from "../types";
import { useData } from "./useData";
import { whenShown } from "./windowFocus";

/** What each project's Coordinator does now, kept live: read again when a write names its tables (lib/tables.ts) and when a
 *  chat turn starts or ends anywhere (a Coordinator's turn is one). Null until the first answer, and on a host that can't
 *  answer it. */
export function useCoordinators(on = true): CoordinatorState[] | null {
  const { data, reload } = useData(() => (on ? coordinators() : Promise.resolve([] as CoordinatorState[])), [on]);
  useEffect(() => {
    if (!on) return;
    let alive = true;
    let un: (() => void) | undefined;
    // while the window is hidden, once when it shows again (GA-190)
    const later = whenShown(reload);
    onChatChanged(later.run).then((f) => (alive ? (un = f) : f())).catch(() => {});
    return () => { alive = false; un?.(); later.stop(); };
  }, [on, reload]);
  return data;
}

/** "HT Coordinator": the head over its answers in the main chat, and its tab beside the chat. */
export const coordinatorName = (key: string) => `${key} Coordinator`;

/** The line for a Coordinator in its project's block of the Projects tab: "Coordinator idle", "Coordinator working on: <the
 *  request's first line>" (without one, "Coordinator working"), or "Coordinator waits for you". */
export function coordinatorLine(c: Pick<CoordinatorState, "state" | "request">): string {
  if (c.state === "waits") return "Coordinator waits for you";
  if (c.state === "working") return c.request ? `Coordinator working on: ${c.request}` : "Coordinator working";
  return "Coordinator idle";
}

/** The line under the Chief's answer while a Coordinator works on a request the Chief handed on: "HT Coordinator is working…". */
export const workingLine = (key: string) => `${coordinatorName(key)} is working…`;

/** The Coordinators working now on a request the Chief handed on from the main chat (their answer comes there). */
export const handedWork = (list: CoordinatorState[] | null): CoordinatorState[] => (list ?? []).filter((c) => c.working && c.handed);

export { coordinatorKey } from "./chat";
