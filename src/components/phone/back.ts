// Back on the phone (GA-398): the top bar's Back goes where the phone's own back gesture goes when there is a step of the
// web app behind this one, and to the chats' list otherwise (a chat opened from a link or a notification), without leaving
// a step behind that Back would come back to. Each step of the web app's history carries how deep it is (`phoneDepth`).
import { href, type Route } from "../../router";

type State = { phoneDepth?: number } | null;
let depth = 0;
let watching = false;

/** This step's depth: from its state when it has one (back, forward, a reload), else one deeper than the last (a link). */
function stamp() {
  const s = history.state as State;
  if (s && typeof s.phoneDepth === "number") { depth = s.phoneDepth; return; }
  depth = watching ? depth + 1 : 0;
  history.replaceState({ ...(s ?? {}), phoneDepth: depth }, "");
}

/** Starts counting the steps; once is enough. */
export function watchSteps(): void {
  if (watching || typeof window === "undefined") return;
  stamp();
  watching = true;
  window.addEventListener("hashchange", stamp);
}

/** The address becomes `r` in this same step (a new chat once it has its id): Back then skips what it was. */
export function replaceRoute(r: Route | string): void {
  // HT-138: an address of the web app's own (a workspace's board, src/web/teams/route.ts) as it is
  history.replaceState({ phoneDepth: depth }, "", typeof r === "string" ? r : href(r));
  window.dispatchEvent(new HashChangeEvent("hashchange"));
}

/** Back: the step before, when it is the web app's; else `to`, in place of this step. */
export function goBack(to: Route | string): void {
  if (watching && depth > 0) history.back();
  else replaceRoute(to);
}
