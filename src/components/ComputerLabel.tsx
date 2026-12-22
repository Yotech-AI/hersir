// HT-177: the one small label that says which computer a thing is on, with the computer's name as Hersir Cloud lists it
// ("linux pc"): in the rail on another computer's projects, on their cards on the board, at the top of a project that runs
// on another computer, and over a chat message written on another computer or the phone. It has the look of Teams' claim
// label on a card ("Taken by Ana on PC", .who-tag): Meta xs in text-3, no box, no colour. Only things from another computer
// have one; this computer's own have none. HT-179: on app.hersir.dev the same label is on every project in the side menu
// (web/Projects.tsx), and over a chat message that wasn't sent from that browser.
import type { Host } from "../types";
import { projectTop } from "../lib/remote";

/** `name`: the computer's name, or the sentence the label holds at a project's top; `title`: its tooltip (the name). */
export function ComputerLabel({ name, title, className }: { name: string; title?: string; className?: string }) {
  return <span className={`computer-label${className ? ` ${className}` : ""}`} title={title ?? name}>{name}</span>;
}

/** At the top of a project that runs on another computer (`host`), after its name: "Runs on linux pc"; while that computer is
 *  offline, "linux pc is offline · last seen 09:12". None on this computer's own projects. */
export function ProjectHostTop({ host }: { host: Pick<Host, "name" | "state" | "offlineSince"> | null }) {
  if (!host || host.state === "this") return null;
  const text = projectTop(host, Date.now());
  return <span role="note"><ComputerLabel name={text} className={`project-top${host.state === "offline" ? " offline" : ""}`} /></span>;
}
