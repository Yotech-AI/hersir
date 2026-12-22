// The PWA's own screens (GA-397), word for word as GA-321 has them (design/hersir-phone.md, *Every text, word for word*):
// S1 Sign in, A5 and A6, S8 No connection; HT-146: C10 Switch computer. HT-178: signed in means connected: P1 to P6 and the
// QR link's pairing went; the first look at the account's computers, the one sentence with no computer, Switch computer as
// a switcher only (a signed-out computer says so in its row), and Projects with every computer's projects and its label.
// Rendered to markup (react-dom/server); the texts are compared without their tags.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import {
  COMPUTERS_TITLE, HostChip, LOOKING, Looking, NoComputer, NoConnection, SignIn, SignInAgain, SignedOut, SwitchComputer, againText, andList,
  computerState, hostLine, orList, signedOutText, sinceText,
} from "./screens";
import { AllProjects, PROJECTS_HEAD, hostNote } from "./Projects";
import { NO_COMPUTER, PAIRING_GONE } from "./pair";
import { signOutText } from "./WebSettings";
import type { Host, HostProject } from "../types";

/** The page's text: tags out, entities read, spaces as one. */
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&")
  .replace(/\s+/g, " ").trim();

const host = (h: Partial<Host> & Pick<Host, "id" | "name" | "state">): Host => ({ offlineSince: null, projects: [], inbox: 0, message: null, ...h } as Host);

describe("GA-321's screens, word for word", () => {
  it("A1 Sign in (HT-147): the README's words, Continue with Google first and Continue with email second, no promise of boards and cards", () => {
    const html = renderToStaticMarkup(createElement(SignIn, { onSignIn: async () => {} }));
    expect(text(html)).toBe("Hersir Hersir on your phone Chat with the Chief on your computer and answer what waits for you, from anywhere. "
      + "Continue with Google Continue with email Use the account your computer signs in with.");
    expect(html).toContain("<h1 class=\"t-drawer-title\">Hersir on your phone</h1>");
    // Google's button comes first, with Google's G; then email's
    const buttons = [...html.matchAll(/<button[^>]*>(.*?)<\/button>/g)].map((m) => text(m[1]));
    expect(buttons).toEqual(["Continue with Google", "Continue with email"]);
    expect(html.indexOf("web-google")).toBeLessThan(html.indexOf("Continue with Google"));
    // the old promise and the No account yet line are gone
    expect(text(html)).not.toMatch(/boards|cards|No account yet|Sign in to Hersir Cloud/);
    // why it shows again
    const again = renderToStaticMarkup(createElement(SignIn, { problem: "This device was removed from Hersir Cloud on the account page. Sign in to use it again.",
      onSignIn: async () => {} }));
    expect(again).toContain('role="alert"');
    expect(text(again)).toContain("This device was removed from Hersir Cloud on the account page. Sign in to use it again.");
  });

  it("A5 Sign in again (HT-147, HT-178): the sign-in ran out, the account's computers it brings back by name, and the two ways in", () => {
    const html = renderToStaticMarkup(createElement(SignInAgain, { onSignIn: async () => {}, hosts: ["PC", "MacBook"], account: "you@example.com" }));
    expect(text(html)).toBe("Hersir Sign in again Your sign-in on this phone ran out. Sign in and PC and MacBook are back. "
      + "Continue with Google Continue with email You signed in as you@example.com.");
    expect(html).toContain("<h1 class=\"t-drawer-title\">Sign in again</h1>");
    expect(againText(["PC", "MacBook"])).toBe("Your sign-in on this phone ran out. Sign in and PC and MacBook are back.");
    expect(againText(["PC"])).toBe("Your sign-in on this phone ran out. Sign in and PC is back.");
    expect(againText([])).toBe("Your sign-in on this phone ran out.");
    // nothing is paired, so nothing says so
    expect(text(html)).not.toMatch(/paired|pair/i);
    // the account not known: the same line as A1's
    const unknown = text(renderToStaticMarkup(createElement(SignInAgain, { onSignIn: async () => {}, hosts: ["PC"], account: null })));
    expect(unknown).toContain("Continue with Google Continue with email Use the account your computer signs in with.");
  });

  it("A6 Signed out (HT-147, HT-178): signing in brings the account's computers back, and the two ways in", () => {
    const html = renderToStaticMarkup(createElement(SignedOut, { onSignIn: async () => {}, hosts: ["PC", "MacBook"] }));
    expect(text(html)).toBe("Hersir You signed out Sign in and PC and MacBook are back. "
      + "Continue with Google Continue with email Use the account your computer signs in with.");
    expect(signedOutText(["PC"])).toBe("Sign in and PC is back.");
    expect(signedOutText([])).toBe("Sign in to use your computers here.");
    expect(text(html)).not.toMatch(/pair/i);
  });

  it("S2 Sign out's words (HT-147, HT-178): what it takes to use the computers here again, by name; nothing to pair", () => {
    expect(signOutText(["PC", "MacBook"])).toBe("To use PC and MacBook here again, sign in.");
    expect(signOutText(["PC"])).toBe("To use PC here again, sign in.");
    expect(signOutText([])).toBe("To use Hersir here again, sign in.");
    expect(andList(["PC", "MacBook", "Mini"])).toBe("PC, MacBook and Mini");
  });

  it("S8 No connection", () => {
    expect(text(renderToStaticMarkup(createElement(NoConnection, { hosts: ["PC", "MacBook"], onRetry: () => {} }))))
      .toBe("No connection This phone is offline, so Hersir can't reach PC or MacBook. It tries again as soon as the phone is back online. Try again");
    expect(orList(["PC"])).toBe("PC");
    expect(orList(["PC", "MacBook", "Mini"])).toBe("PC, MacBook or Mini");
  });

  it("C10 Switch computer (HT-146, HT-178): Computers, a row per computer with its state as a dot, a check on the current one; only a switcher", () => {
    const now = new Date(2026, 11, 4, 12, 0).getTime();
    vi.useFakeTimers({ now, toFake: ["Date"] });
    const since = new Date(2026, 11, 4, 9, 12).getTime();
    const hosts = [
      host({ id: "h1", name: "PC", state: "connected" }), host({ id: "h2", name: "MacBook", state: "offline", offlineSince: since }),
      host({ id: "h3", name: "Mini", state: "connecting" }), host({ id: "h4", name: "Studio", state: "connected" }),
      host({ id: "h5", name: "Old PC", state: "signed_out" }),
    ];
    const html = renderToStaticMarkup(createElement(SwitchComputer, { hosts, selected: "h1", onPick: () => {}, onClose: () => {} }));
    expect(text(html)).toBe("Computers PC On MacBook Asleep since 09:12 Mini Connecting… Studio On Old PC Signed out. Sign in on that computer.");
    expect(COMPUTERS_TITLE).toBe("Computers");
    // HT-178: a switcher only: nothing to add, ask, request or compare
    expect(text(html)).not.toMatch(/Add a computer|asks to add|add this phone|Pick a computer|request|numbers/i);
    expect(html).not.toContain("computer-add");
    // a sheet from the bottom, named by its heading; no more YOUR COMPUTERS, no Chat and Settings rows (they are the side menu's)
    expect(html).toMatch(/<div class="sheet" role="dialog" aria-modal="true" aria-labelledby="sheet-title"/);
    expect(html).toContain('<h2 id="sheet-title" class="sheet-title">Computers</h2>');
    expect(html).toContain('class="sheet-grabber"');
    expect(html).not.toMatch(/your computers/i);
    expect(html).not.toContain('href="#/chat"');
    expect(html).not.toContain('href="#/settings"');
    // the one the chat works on: marked and checked, and only that one
    expect(html.match(/aria-current="true"/g)).toHaveLength(1);
    expect(html.match(/computer-check/g)).toHaveLength(1);
    expect(html).toMatch(/<button type="button" class="computer-row on" data-state="connected" aria-current="true">/);
    // state as a dot: success when on, the hollow ring (off) asleep and signed out, a spinner while it connects
    const rows = html.split('<li>').slice(1);
    expect(rows[0]).toContain('data-status="success"');
    expect(rows[1]).toContain('data-status="off"');
    expect(rows[2]).not.toContain("data-status");
    expect(rows[2]).toContain("spin");
    expect(rows[3]).toContain('data-status="success"');
    expect(rows[4]).toContain('data-state="signed_out"');
    expect(rows[4]).toContain('data-status="off"');
    vi.useRealTimers();
  });

  it("C10's state lines and dots for every state a computer can be in", () => {
    const now = new Date(2026, 11, 4, 12, 0).getTime();
    vi.useFakeTimers({ now, toFake: ["Date"] });
    const since = new Date(2026, 11, 4, 9, 12).getTime();
    const st = (h: Partial<Host> & Pick<Host, "state">) => computerState(host({ id: "h", name: "PC", ...h }));
    expect(st({ state: "connected" })).toEqual({ status: "success", text: "On" });
    expect(st({ state: "this" })).toEqual({ status: "success", text: "On" });
    expect(st({ state: "connecting" })).toEqual({ status: null, text: "Connecting…" });
    expect(st({ state: "offline", offlineSince: since })).toEqual({ status: "off", text: "Asleep since 09:12" });
    expect(st({ state: "offline" })).toEqual({ status: "off", text: "Asleep" });
    expect(st({ state: "remote_off" })).toEqual({ status: "off", text: "Remote use is off on PC" });
    expect(st({ state: "old_version" })).toEqual({ status: "off", text: "Update Hersir on PC" });
    expect(st({ state: "removed" })).toEqual({ status: "danger", text: "This device was removed from PC" });
    // HT-178: a clear state in the list, not an error after picking it
    expect(st({ state: "signed_out" })).toEqual({ status: "off", text: "Signed out. Sign in on that computer." });
    expect(hostLine(host({ id: "h2", name: "MacBook", state: "offline", offlineSince: since }), false)).toBe("Offline since 09:12");
    expect(hostLine(host({ id: "h5", name: "PC", state: "removed" }), true)).toBe("This device was removed from PC");
    expect(hostLine(host({ id: "h6", name: "PC", state: "signed_out" }), true)).toBe("Signed out. Sign in on that computer.");
    // asleep since another day: that day, not a time that reads as today's
    const earlier = new Date(2026, 11, 1, 9, 12).getTime();
    expect(st({ state: "offline", offlineSince: earlier }).text)
      .toBe(`Asleep since ${new Date(earlier).toLocaleDateString([], { day: "numeric", month: "short" })}`);
    expect(sinceText(earlier, now)).not.toContain("09:12");
    vi.useRealTimers();
  });

  it("the chip (600 px and wider) says it opens Switch computer", () => {
    const html = renderToStaticMarkup(createElement(HostChip, { host: host({ id: "h1", name: "PC", state: "connected" }), onOpen: () => {} }));
    expect(html).toContain('aria-label="PC: Connected · you work on PC now. Switch computer"');
    expect(html).not.toMatch(/your computers/i);
  });
});

describe("HT-178: signed in means connected", () => {
  it("the first look at the account's computers: Looking for your computers…, or why it couldn't with Try again", () => {
    expect(LOOKING).toBe("Looking for your computers…");
    const looking = renderToStaticMarkup(createElement(Looking, { problem: null, onRetry: () => {} }));
    expect(text(looking)).toBe("Hersir Looking for your computers…");
    expect(looking).toContain('role="status"');
    const failed = renderToStaticMarkup(createElement(Looking, { problem: "Hersir Cloud can't be reached. Check this phone's connection.", onRetry: () => {} }));
    expect(text(failed)).toBe("Hersir Hersir Cloud can't be reached. Check this phone's connection. Try again");
    expect(failed).toContain('role="alert"');
  });

  it("no computer on the account: the one sentence, word for word, and no button", () => {
    const html = renderToStaticMarkup(createElement(NoComputer, {}));
    expect(text(html)).toBe(`Hersir ${NO_COMPUTER}`);
    expect(text(html)).toBe("Hersir Sign in to Hersir on your computer with the same account. It shows up here by itself.");
    expect(html).not.toContain("<button");
    expect(html).not.toContain("<a ");
    // an old pairing link that opened it: its line over the sentence, still no button
    const old = renderToStaticMarkup(createElement(NoComputer, { note: PAIRING_GONE }));
    expect(text(old)).toBe(`Hersir ${PAIRING_GONE} ${NO_COMPUTER}`);
    expect(old).not.toContain("<button");
  });

  const projects = (...names: string[]): HostProject[] => names.map((n) => ({ id: `p-${n}`, key: n.slice(0, 4).toUpperCase(), name: n, color: null, repoUrl: null }));

  it("Projects: every computer's projects together, each with a small label naming its computer", () => {
    const hosts = [
      host({ id: "pc", name: "linux pc", state: "connected", projects: projects("Kade portal", "Notes") }),
      host({ id: "mac", name: "MacBook", state: "connected", projects: projects("Site") }),
    ];
    const html = renderToStaticMarkup(createElement(AllProjects, { hosts, onPick: () => {} }));
    expect(PROJECTS_HEAD).toBe("Projects");
    expect(text(html)).toBe("Projects KADE Kade portal linux pc NOTE Notes linux pc SITE Site MacBook");
    // HT-179: the label is the desktop's own (ComputerLabel), its tooltip the whole name; the bordered pill is gone
    expect(html.match(/<span class="computer-label" title="linux pc">linux pc<\/span>/g)).toHaveLength(2);
    expect(html.match(/<span class="computer-label" title="MacBook">MacBook<\/span>/g)).toHaveLength(1);
    expect(html).not.toContain("host-tag");
    expect(html).toContain('aria-label="linux pc&#x27;s projects"');
    expect(html).toContain('aria-label="MacBook&#x27;s projects"');
    // a project is a button that opens it on its computer
    expect(html.match(/<button type="button" class="menu-row menu-project" data-project="p-/g)).toHaveLength(3);
  });

  it("an offline computer's projects say it is offline and when it was last seen; signed out says so; none known and all on: nothing", () => {
    const now = new Date(2026, 11, 21, 15, 0).getTime();
    vi.useFakeTimers({ now, toFake: ["Date"] });
    const seen = new Date(2026, 11, 21, 14, 5).getTime();
    const mac = host({ id: "mac", name: "MacBook", state: "offline", offlineSince: seen, projects: projects("Site") });
    expect(hostNote(mac)).toBe("MacBook is offline · last seen 14:05");
    expect(hostNote({ ...mac, offlineSince: null })).toBe("MacBook is offline");
    expect(hostNote(host({ id: "o", name: "Old PC", state: "signed_out" }))).toBe("Old PC: Signed out. Sign in on that computer.");
    expect(hostNote(host({ id: "pc", name: "PC", state: "connected" }))).toBeNull();
    expect(hostNote(host({ id: "pc", name: "PC", state: "connecting" }))).toBeNull();
    const html = renderToStaticMarkup(createElement(AllProjects, {
      hosts: [host({ id: "pc", name: "Linux PC", state: "connected", projects: projects("Kade portal") }), mac], onPick: () => {},
    }));
    expect(text(html)).toBe("Projects KADE Kade portal Linux PC MacBook is offline · last seen 14:05 SITE Site MacBook");
    // its projects show grayed, and still open (its page says it is offline)
    expect(html).toContain('class="menu-row menu-project off" data-project="p-Site"');
    // nobody told any projects yet: no heading at all
    expect(renderToStaticMarkup(createElement(AllProjects, { hosts: [host({ id: "pc", name: "PC", state: "connected" }), { ...mac, projects: [] }], onPick: () => {} })))
      .toBe("");
    vi.useRealTimers();
  });
});
