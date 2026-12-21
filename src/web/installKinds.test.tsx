// HT-154 QA: the PWA's side of card 10 (design/pwa-2/README.md, *Sign-in and pairing* 7, N1), rendered to markup
// (react-dom/server); e2e/web/notifications.spec.ts taps through them in Chromium and WebKit.
// - A1's last line in Safari on an iPhone outside the Home Screen, with Show me how; none elsewhere.
// - I1, Add Hersir to your Home Screen: a sheet with its title, why, three steps with their icons and Got it.
// - N1's words: Tell me on this phone when, the four switches in their order, on, on, on, off by default, and the footnote.
// - `kindsOf`: a computer's answer as switches, the default for one it didn't give.
// - A push's tap may open one thing under Waiting for you (agentAsks' #/waiting/permission:<run>:<request>).
// - main.ts: no hint between pairing and the chat any more (S5 and its Not now are gone).
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import {
  AddToHomeScreen, GOT_IT, HOME_SCREEN_FIRST, HOME_SCREEN_STEPS, HOME_SCREEN_TEXT, HOME_SCREEN_TITLE, SHOW_ME_HOW, SignIn,
} from "./screens";
import { KINDS_LABEL, KIND_ROWS, NOTIFICATIONS_HREF, NotificationKinds, kindsFoot, kindsRow } from "./WebSettings";
import { PUSH_KINDS, kindsOf } from "./notify";
import { safeUrl } from "./push";
import mainTs from "./main.ts?raw";

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&")
  .replace(/\s+/g, " ").trim();

describe("I1 and A1's last line", () => {
  it("A1 ends with the install line and Show me how in Safari on an iPhone outside the Home Screen; nowhere else", () => {
    expect(HOME_SCREEN_FIRST).toBe("On iPhone, add Hersir to your Home Screen first.");
    expect(SHOW_ME_HOW).toBe("Show me how");
    const html = renderToStaticMarkup(createElement(SignIn, { onSignIn: async () => {}, install: true }));
    expect(text(html)).toMatch(/Use the account your computer signs in with\. On iPhone, add Hersir to your Home Screen first\. Show me how$/);
    // Show me how is a button that opens a dialog; nothing is open yet
    expect(html).toMatch(/<button type="button" class="web-link" aria-haspopup="dialog">Show me how<\/button>/);
    expect(html).not.toContain(HOME_SCREEN_TITLE);
    // Android, a computer's browser and the Home Screen app: no line (the browser's own Install)
    for (const props of [{ onSignIn: async () => {} }, { onSignIn: async () => {}, install: false }]) {
      const other = text(renderToStaticMarkup(createElement(SignIn, props)));
      expect(other).not.toMatch(/Home Screen|Show me how/);
    }
  });

  it("I1 is a sheet with the title, why, three steps with Safari's icons and Got it, word for word", () => {
    expect(HOME_SCREEN_TITLE).toBe("Add Hersir to your Home Screen");
    expect(HOME_SCREEN_TEXT).toBe("On iPhone, notifications only come to Hersir on the Home Screen.");
    expect(HOME_SCREEN_STEPS.map(([, t]) => t)).toEqual(["Tap Share in Safari's bar", "Tap Add to Home Screen", "Open Hersir there and sign in"]);
    expect(HOME_SCREEN_STEPS.map(([icon]) => (icon as { displayName?: string }).displayName)).toEqual(["Share", "SquarePlus", "Smartphone"]);
    expect(GOT_IT).toBe("Got it");
    const html = renderToStaticMarkup(createElement(AddToHomeScreen, { onClose: () => {} }));
    expect(text(html)).toBe("Add Hersir to your Home Screen On iPhone, notifications only come to Hersir on the Home Screen. "
      + "Tap Share in Safari's bar Tap Add to Home Screen Open Hersir there and sign in Got it");
    expect(html).toMatch(/role="dialog" aria-modal="true" aria-labelledby="sheet-title" aria-describedby="web-home-why"/);
    expect(html).toContain('<span class="sheet-grabber" aria-hidden="true"></span>');
    expect([...html.matchAll(/<li>/g)].length).toBe(3);
    expect([...html.matchAll(/<svg/g)].length).toBe(3);
    expect(html).toMatch(/<button type="button" class="btn web-wide web-home-ok">Got it<\/button>/);
    // S5's old words and Not now are gone
    expect(text(html)).not.toMatch(/Not now|three taps|toolbar/);
  });
});

describe("N1, Settings → Notifications", () => {
  it("the label, the four switches in their order, on, on, on, off by default, and the footnote", () => {
    expect(NOTIFICATIONS_HREF).toBe("#/settings/notifications");
    expect(KINDS_LABEL).toBe("Tell me on this phone when");
    expect(KIND_ROWS).toEqual([
      ["chief", "The Chief asks something"],
      ["agentAsks", "An agent asks to run something"],
      ["review", "A card is ready for review"],
      ["runFailed", "A run failed"],
    ]);
    expect(PUSH_KINDS).toEqual({ chief: true, agentAsks: true, review: true, runFailed: false });
    expect(kindsFoot("PC")).toBe("PC sends these. Each computer has its own switches.");
    expect(kindsFoot("PC")).toMatch(/^PC sends these\. Each computer has its own/);
    expect(kindsRow("PC")).toBe("Choose what PC sends this phone");
  });

  it("while the computer answers: the label, Asking PC… and the footnote; no switches yet", () => {
    const html = renderToStaticMarkup(createElement(NotificationKinds, { kinds: () => new Promise<never>(() => {}), host: "PC", hostId: "h1" }));
    expect(text(html)).toBe("Tell me on this phone when Asking PC… PC sends these. Each computer has its own switches.");
    expect(html).not.toContain('role="switch"');
  });

  it("kindsOf reads a computer's answer, with the default for a switch it didn't give or gave wrong", () => {
    expect(kindsOf({ on: true, kinds: { chief: false, agentAsks: true, review: false, runFailed: true } }))
      .toEqual({ chief: false, agentAsks: true, review: false, runFailed: true });
    expect(kindsOf({ on: false, kinds: { runFailed: true } })).toEqual({ ...PUSH_KINDS, runFailed: true });
    for (const odd of [null, undefined, {}, { kinds: null }, { kinds: { chief: "no", runFailed: 1 } }]) expect(kindsOf(odd)).toEqual(PUSH_KINDS);
  });
});

describe("what a push opens, and main.ts", () => {
  it("a tap may open one thing under Waiting for you; nothing else new", () => {
    for (const u of ["#/waiting", "#/waiting/permission:0198aa00-0000-7000-8000-000000000001:fake-ask-1", "#/task/0198aa00-0000-7000-8000-000000000002"])
      expect(safeUrl(u)).toBe(u);
    for (const u of ["#/waiting/a b", "#/waiting/a/b", "#/waiting?x=1", "#/waiting/<script>"]) expect(safeUrl(u)).toBe("#/chat");
  });

  it("main.ts shows no hint between pairing and the chat, and A1 gets the install line only from inIosTab", () => {
    const src = mainTs;
    expect(src).not.toMatch(/AddToHomeScreen|hersir-home-later|HOME_LATER|onNotNow/);
    expect(src).toMatch(/createElement\(SignIn, \{[^}]*install: inIosTab\(\)/);
    // N1 asks the computer with remote_push_kinds
    expect(src).toMatch(/"remote_push_kinds", set \? \{ kinds: set \} : \{\}/);
  });
});
