// HT-154 QA: the PWA's side of card 10 (design/pwa-2/README.md, *Sign-in and pairing* 7, N1), rendered to markup
// (react-dom/server); e2e/web/notifications.spec.ts taps through them in Chromium and WebKit.
// - HT-172: A1's first step in Safari on an iPhone outside the Home Screen, Add Hersir to your Home Screen first with Show
//   me how, then Sign in here anyway over the two ways in; none of it elsewhere. (HT-154 had it as A1's last line.)
// - HT-172: SignInFailed, Hersir Cloud's refusal: one sentence and one button, the way it started.
// - I1, Add Hersir to your Home Screen: a sheet with its title, why, three steps with their icons and Got it.
// - N1's words: Tell me on this phone when, the four switches in their order, on, on, on, off by default, and the footnote.
// - `kindsOf`: a computer's answer as switches, the default for one it didn't give.
// - A push's tap may open one thing under Waiting for you (agentAsks' #/waiting/permission:<run>:<request>).
// - main.ts: no hint between pairing and the chat any more (S5 and its Not now are gone).
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import {
  AddToHomeScreen, GOT_IT, HOME_SCREEN_FIRST, HOME_SCREEN_STEPS, HOME_SCREEN_TEXT, HOME_SCREEN_TITLE, SHOW_ME_HOW, SIGN_IN_ANYWAY, SignIn,
  SignInFailed,
} from "./screens";
import { DENIED, NOT_NOW, NOT_SIGNED_IN } from "./signin";
import { KINDS_LABEL, KIND_ROWS, NOTIFICATIONS_HREF, NotificationKinds, kindsFoot, kindsRow } from "./WebSettings";
import { PUSH_KINDS, kindsOf } from "./notify";
import { safeUrl } from "./push";
import mainTs from "./main.ts?raw";

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&")
  .replace(/\s+/g, " ").trim();

describe("I1 and A1's first step", () => {
  it("HT-172: in Safari on an iPhone outside the Home Screen, A1 shows adding to the Home Screen first, with Show me how; signing in here comes second; nowhere else", () => {
    expect(HOME_SCREEN_FIRST).toBe("Add Hersir to your Home Screen first. Signing in here doesn't carry over to it.");
    expect(SHOW_ME_HOW).toBe("Show me how");
    expect(SIGN_IN_ANYWAY).toBe("Sign in here anyway");
    const html = renderToStaticMarkup(createElement(SignIn, { onSignIn: async () => {}, install: true }));
    // the order: title, text, the first step and Show me how, then Sign in here anyway over the two ways in and the foot
    expect(text(html)).toBe("Hersir Hersir on your phone Chat with the Chief on your computer and answer what waits for you, from anywhere. "
      + "Add Hersir to your Home Screen first. Signing in here doesn't carry over to it. Show me how "
      + "Sign in here anyway Continue with Google Continue with email Use the account your computer signs in with.");
    const buttons = [...html.matchAll(/<button([^>]*)>(.*?)<\/button>/g)].map((m) => [m[1], text(m[2])]);
    expect(buttons.map(([, t]) => t)).toEqual(["Show me how", "Continue with Google", "Continue with email"]);
    // Show me how is the primary pill and opens a dialog; nothing is open yet
    expect(html).toMatch(/<button type="button" class="btn primary web-wide" aria-haspopup="dialog">Show me how<\/button>/);
    expect(html).not.toContain('role="dialog"');
    expect(html).not.toContain(HOME_SCREEN_TEXT);
    // the two ways in are not primary there: Show me how is the one
    expect(buttons.filter(([a]) => /\bprimary\b/.test(a))).toHaveLength(1);
    // HT-154's last line and its link style are gone
    expect(html).not.toMatch(/On iPhone, add Hersir|web-link|web-install/);
    // Android, a computer's browser and the Home Screen app: no first step, no Sign in here anyway (the browser's own Install)
    for (const props of [{ onSignIn: async () => {} }, { onSignIn: async () => {}, install: false }]) {
      const other = text(renderToStaticMarkup(createElement(SignIn, props)));
      expect(other).not.toMatch(/Home Screen|Show me how|Sign in here anyway/);
      expect(other).toMatch(/Continue with Google Continue with email Use the account your computer signs in with\.$/);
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

describe("HT-172: SignInFailed, Hersir Cloud refused the sign-in", () => {
  it("one sentence as its title, in an alert, and one button: the way it started", () => {
    for (const problem of [DENIED, NOT_NOW, NOT_SIGNED_IN]) {
      for (const [via, button] of [["google", "Continue with Google"], ["email", "Continue with email"]] as const) {
        const html = renderToStaticMarkup(createElement(SignInFailed, { problem, via, onSignIn: async () => {} }));
        // OwnScreen's mark, Hersir, then the sentence and the one button
        expect(text(html)).toBe(`Hersir ${problem} ${button}`);
        expect(html).toContain(`<h1 class="t-drawer-title">${problem.replace(/'/g, "&#x27;")}</h1>`);
        expect(html).toMatch(/class="web-outcome" role="alert"/);
        const buttons = [...html.matchAll(/<button[^>]*>(.*?)<\/button>/g)].map((m) => text(m[1]));
        expect(buttons, `${problem} ${via}`).toEqual([button]);
        // never A1's words, and nothing more to read
        expect(text(html)).not.toMatch(/Hersir on your phone|Chat with the Chief|Use the account|Home Screen/);
      }
    }
  });

  it("main.ts: the button starts the same sign-in again, the way it started; a refusal never shows A1", () => {
    // main.ts gives SignInFailed the same signIn as A1, with the screen's way
    expect(mainTs).toMatch(/createElement\(SignInFailed, \{ problem: screen\.problem, via: screen\.via, onSignIn: signIn \}\)/);
    expect(mainTs).toMatch(/const signIn = \(via: SignInVia\) => startSignIn\(CLOUD\.server, undefined, via\)/);
    // a refusal (a SignInError with its way) is that screen, not A1's problem line; a phone signed in ignores it
    expect(mainTs).toMatch(/e instanceof SignInError && e\.via\) signInFailed = \{ problem: e\.message, via: e\.via \}/);
    expect(mainTs).toMatch(/if \(signInFailed && \(!device \|\| lapsed\(device\)\)\) return \{ kind: "failed", \.\.\.signInFailed \}/);
    // and away from /callback, the sign-ins that waited too long go
    expect(mainTs).toMatch(/dropStaleSignIns\(\)/);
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
