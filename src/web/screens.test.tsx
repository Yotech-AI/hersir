// The PWA's own screens (GA-397), word for word as GA-321 has them (design/hersir-phone.md, *Every text, word for word*):
// S1 Sign in, HT-148's P1 to P6 (pairing by picking a computer) and the QR link's pairing, S8 No connection; HT-146: C10 Switch computer in place
// of P3's YOUR COMPUTERS. Rendered to markup (react-dom/server); the texts are compared without their tags.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import {
  ADD_COMPUTER, Asking, COMPUTERS_TITLE, CheckNumbers, HostChip, NoConnection, NotPairedScreen, OPEN_CHAT, PICK_TEXT, PICK_TITLE, PairWait, Paired,
  PickComputer, SignIn, SignInAgain, SignedOut, SwitchComputer, addOnText, addOnTitle, addedTitle, againText, andList, computerState, hostLine, leftText,
  orList, signedOutText, type ComputerRow,
} from "./screens";
import type { NotPairedWhy } from "./pair";
import { signOutText } from "./WebSettings";
import type { Host } from "../types";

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

  it("A5 Sign in again (HT-147): the sign-in ran out, the computers that stay paired by name, and the two ways in", () => {
    const html = renderToStaticMarkup(createElement(SignInAgain, { onSignIn: async () => {}, hosts: ["PC", "MacBook"], account: "you@example.com" }));
    expect(text(html)).toBe("Hersir Sign in again Your sign-in on this phone ran out. PC and MacBook stay paired: sign in and they're back. "
      + "PC Paired with this phone MacBook Paired with this phone Continue with Google Continue with email You signed in as you@example.com.");
    expect(html).toContain("<h1 class=\"t-drawer-title\">Sign in again</h1>");
    expect(againText(["PC", "MacBook"])).toBe("Your sign-in on this phone ran out. PC and MacBook stay paired: sign in and they're back.");
    expect(againText(["PC"])).toBe("Your sign-in on this phone ran out. PC stays paired: sign in and it's back.");
    expect(againText([])).toBe("Your sign-in on this phone ran out.");
    // the account not known: the same line as A1's
    const unknown = text(renderToStaticMarkup(createElement(SignInAgain, { onSignIn: async () => {}, hosts: ["PC"], account: null })));
    expect(unknown).toContain("Continue with Google Continue with email Use the account your computer signs in with.");
  });

  it("A6 Signed out (HT-147): what this phone forgot, and the two ways in", () => {
    const html = renderToStaticMarkup(createElement(SignedOut, { onSignIn: async () => {}, hosts: ["PC", "MacBook"] }));
    expect(text(html)).toBe("Hersir You signed out This phone forgot PC and MacBook. Sign in, then pair a computer to use it here again. "
      + "Continue with Google Continue with email Use the account your computer signs in with.");
    expect(signedOutText([])).toBe("Sign in, then pair a computer to use it here again.");
  });

  it("S2 Sign out's words (HT-147): the README's, with the computers' own names", () => {
    expect(signOutText(["PC", "MacBook"])).toBe("This phone forgets PC and MacBook. To use them here again, sign in and pair each one.");
    expect(signOutText(["PC"])).toBe("This phone forgets PC. To use it here again, sign in and pair it.");
    expect(signOutText([])).toBe("To use Hersir here again, sign in.");
    expect(andList(["PC", "MacBook", "Mini"])).toBe("PC, MacBook and Mini");
  });

  it("HT-148 P1 Pick a computer: the card's words, a row per computer with its state, the line under them; no code to type", () => {
    const now = new Date(2026, 11, 18, 12, 0).getTime();
    vi.setSystemTime(now);
    const computers: ComputerRow[] = [
      { id: "pc", name: "PC", online: true, remoteOn: true, lastSeenAt: null },
      { id: "mac", name: "MacBook", online: true, remoteOn: false, lastSeenAt: null },
      { id: "mini", name: "Mini", online: false, remoteOn: true, lastSeenAt: new Date(2026, 11, 18, 8, 12).getTime() },
    ];
    const html = renderToStaticMarkup(createElement(PickComputer, { computers, account: "you@example.com", onPick: () => {} }));
    expect(text(html)).toBe("Hersir Pick a computer These computers are signed in to your account. The one you pick asks to add this phone. "
      + "PC On MacBook Use from other devices is off Mini Asleep since 08:12 Not listed? Open Hersir on it and sign in with you@example.com.");
    expect(PICK_TITLE).toBe("Pick a computer");
    expect(PICK_TEXT).toBe("These computers are signed in to your account. The one you pick asks to add this phone.");
    // each computer is a button that asks it, with a dot for its state (green only when it can be asked now)
    expect(html.match(/<button type="button" class="web-computer"/g)).toHaveLength(3);
    expect(html.match(/data-status="success"/g)).toHaveLength(1);
    // the typed code and the phone's name are gone
    expect(html).not.toMatch(/<input|<form|HP-_|Code|This phone's name/);
    // loading, none signed in, all paired already, and a note (removed from a computer) with Back
    expect(text(renderToStaticMarkup(createElement(PickComputer, { computers: null, account: null, onPick: () => {} }))))
      .toContain("Looking for your computers…");
    expect(text(renderToStaticMarkup(createElement(PickComputer, { computers: [], account: null, onPick: () => {} }))))
      .toContain("No computer is signed in to your account yet. Not listed? Open Hersir on it and sign in with the account this phone signed in with.");
    expect(text(renderToStaticMarkup(createElement(PickComputer, { computers: [], account: null, allPaired: true, onPick: () => {} }))))
      .toContain("This phone is paired with every computer signed in to your account.");
    const removed = renderToStaticMarkup(createElement(PickComputer, { computers, account: null, onPick: () => {}, onBack: () => {}, note: "This device was removed from PC." }));
    expect(removed).toContain('aria-label="Back"');
    expect(text(removed)).toContain("Pick a computer This device was removed from PC.");
    vi.useRealTimers();
  });

  it("HT-148 P2 Add this phone on PC: the card's words, the two numbers, the time left and Cancel", () => {
    const now = Date.now();
    vi.setSystemTime(now);
    const html = renderToStaticMarkup(createElement(CheckNumbers, { host: "PC", numbers: ["047", "912"], until: now + 112_000, onCancel: () => {} }));
    expect(text(html)).toBe("Hersir Add this phone on PC PC asks now. Check that it shows these two numbers, then click Add there. 047 912 "
      + "Waiting for PC · 1:52 left Cancel");
    expect(addOnTitle("PC")).toBe("Add this phone on PC");
    expect(addOnText("PC")).toBe("PC asks now. Check that it shows these two numbers, then click Add there.");
    expect(html.match(/class="web-number"/g)).toHaveLength(2);
    expect(leftText(now + 120_000, now)).toBe("2:00 left");
    expect(leftText(now + 5_000, now)).toBe("0:05 left");
    expect(leftText(now - 5_000, now)).toBe("0:00 left");
    // before Hersir Cloud has the request: Asking PC…, with Cancel
    expect(text(renderToStaticMarkup(createElement(Asking, { host: "PC", onCancel: () => {} })))).toBe("Hersir Add this phone on PC Asking PC… Cancel");
    vi.useRealTimers();
  });

  it("HT-148 P3 PC added this phone, and Open the chat", () => {
    const html = renderToStaticMarkup(createElement(Paired, { host: "PC", onOpen: () => {} }));
    expect(text(html)).toBe("Hersir PC added this phone Chat with the Chief on PC and answer what waits for you, from here. Open the chat");
    expect(addedTitle("PC")).toBe("PC added this phone");
    expect(OPEN_CHAT).toBe("Open the chat");
    expect(text(html)).not.toMatch(/Add to Home Screen|Cancel/);
  });

  it("HT-148 P4 to P6: what happened, Ask PC again, and Pick another computer only when there is another", () => {
    const one = (why: NotPairedWhy, onOther?: () => void) =>
      text(renderToStaticMarkup(createElement(NotPairedScreen, { host: "PC", why, onAgain: () => {}, onOther })));
    expect(one("refused", () => {})).toBe("Hersir PC didn't add this phone Someone clicked Not this phone on PC. Nothing was paired. Ask PC again Pick another computer");
    expect(one("expired")).toBe("Hersir PC didn't answer Nobody clicked Add on PC within 2 minutes. Nothing was paired. Ask PC again");
    expect(one("asleep")).toBe("Hersir PC isn't answering PC is asleep, or Hersir is closed there. Wake it and open Hersir, then ask again. Ask PC again");
    expect(one("remote_off")).toBe("Hersir PC isn't answering Use from other devices is off on PC. Turn it on in Hersir's Settings there, then ask again. Ask PC again");
    const asleep = text(renderToStaticMarkup(createElement(NotPairedScreen, {
      host: "PC", why: "asleep", lastSeenAt: new Date().setHours(8, 12, 0, 0), onAgain: () => {},
    })));
    expect(asleep).toContain("Last seen at 08:12");
    const html = renderToStaticMarkup(createElement(NotPairedScreen, { host: "PC", why: "refused", onAgain: () => {} }));
    expect(html).toContain('role="alert"');
  });

  it("the QR link's pairing (a phone that wasn't signed in): waiting, paired and refused, without the phone's name", () => {
    const now = Date.now();
    vi.setSystemTime(now);
    const props = { host: "PC", onCancel: () => {}, onOpen: () => {} };
    const waiting = renderToStaticMarkup(createElement(PairWait, { ...props, view: { kind: "waiting", until: now + 4 * 60_000 } }));
    expect(text(waiting)).toBe("Hersir Add this phone on PC PC asks now: click Add there. Waiting for PC · 4:00 left Cancel");
    expect(waiting).not.toMatch(/<input|This phone's name/);
    const paired = text(renderToStaticMarkup(createElement(PairWait, { ...props, view: { kind: "paired" } })));
    expect(paired).toBe("Hersir PC added this phone Chat with the Chief on PC and answer what waits for you, from here. Open the chat");
    for (const message of ["That code has expired: show a new one on PC.", "PC didn't add this phone."]) {
      const refused = renderToStaticMarkup(createElement(PairWait, { ...props, view: { kind: "refused", message } }));
      expect(refused).toContain('role="alert"');
      expect(text(refused)).toContain(message);
      expect(text(refused)).not.toContain("Waiting for PC");
    }
    vi.useRealTimers();
  });

  it("S8 No connection", () => {
    expect(text(renderToStaticMarkup(createElement(NoConnection, { hosts: ["PC", "MacBook"], onRetry: () => {} }))))
      .toBe("No connection This phone is offline, so Hersir can't reach PC or MacBook. It tries again as soon as the phone is back online. Try again");
    expect(orList(["PC"])).toBe("PC");
    expect(orList(["PC", "MacBook", "Mini"])).toBe("PC, MacBook or Mini");
  });

  it("C10 Switch computer (HT-146): Computers, a row per computer with its state as a dot, a check on the current one, Add a computer", () => {
    const since = new Date(2026, 11, 4, 9, 12).getTime();
    const hosts = [
      host({ id: "h1", name: "PC", state: "connected" }), host({ id: "h2", name: "MacBook", state: "offline", offlineSince: since }),
      host({ id: "h3", name: "Mini", state: "connecting" }), host({ id: "h4", name: "Studio", state: "connected" }),
    ];
    const html = renderToStaticMarkup(createElement(SwitchComputer, { hosts, selected: "h1", onPick: () => {}, onPair: () => {}, onClose: () => {} }));
    expect(text(html)).toBe("Computers PC On MacBook Asleep since 09:12 Mini Connecting… Studio On Add a computer");
    expect(COMPUTERS_TITLE).toBe("Computers");
    expect(ADD_COMPUTER).toBe("Add a computer");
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
    // state as a dot: success when on, the hollow ring (off) asleep, a spinner while it connects
    const rows = html.split('<li>').slice(1);
    expect(rows[0]).toContain('data-status="success"');
    expect(rows[1]).toContain('data-status="off"');
    expect(rows[2]).not.toContain("data-status");
    expect(rows[2]).toContain("spin");
    expect(rows[3]).toContain('data-status="success"');
  });

  it("C10's state lines and dots for every state a computer can be in", () => {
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
    expect(hostLine(host({ id: "h2", name: "MacBook", state: "offline", offlineSince: since }), false)).toBe("Offline since 09:12");
    expect(hostLine(host({ id: "h5", name: "PC", state: "removed" }), true)).toBe("This device was removed from PC");
  });

  it("the chip (600 px and wider) says it opens Switch computer", () => {
    const html = renderToStaticMarkup(createElement(HostChip, { host: host({ id: "h1", name: "PC", state: "connected" }), onOpen: () => {} }));
    expect(html).toContain('aria-label="PC: Connected · you work on PC now. Switch computer"');
    expect(html).not.toMatch(/your computers/i);
  });
});
