// GA-398 QA: the phone's pieces that need no browser (the rest is e2e/web/phone.spec.ts, in Chromium and WebKit).
// - back.ts: the top bar's Back goes a step back when that step is the web app's, and to the chat (#/chat, HT-10) in this
//   step's place otherwise (an earlier chat opened from a link); replaceRoute puts an address in its step's place.
// - PhoneAttach: one + (HT-149) over the three inputs: Take a photo (the camera: image/*, capture), Add photos (image/*,
//   several) and Add files (any, several); the sheet with the three rows is in PhoneChat.test.tsx.
// - the 44px touch target: GA-321's size-touch token, and the phone's rules only under 600px and only for .web-app.phone.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// the styles and tokens are read from disk; node:fs through a computed specifier, as ChatSide.test.tsx does (no Node types)
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));

const css = (path: string): string => fs.readFileSync(new URL(`../../styles/${path}`, import.meta.url), "utf8");
const g = globalThis as unknown as Record<string, unknown>;
const kept = { history: g.history, window: g.window, HashChangeEvent: g.HashChangeEvent };

/** A browser's history and window, enough for back.ts: each step's state and address, and its hashchange listeners. */
function browser(start: string) {
  const listeners: ((e: { type: string }) => void)[] = [];
  const h = {
    state: null as unknown,
    url: start,
    back: vi.fn(),
    replaceState: vi.fn((state: unknown, _title: string, url?: string) => { h.state = state; if (url) h.url = url; }),
  };
  const fired: string[] = [];
  g.history = h;
  g.window = {
    addEventListener: (type: string, f: (e: { type: string }) => void) => { if (type === "hashchange") listeners.push(f); },
    dispatchEvent: (e: { type: string }) => { fired.push(e.type); listeners.forEach((f) => f(e)); return true; },
  };
  g.HashChangeEvent = class { constructor(public type: string) {} };
  return {
    h,
    fired,
    /** A link to `url`: a new step, without a state of its own. */
    link(url: string) { h.state = null; h.url = url; listeners.forEach((f) => f({ type: "hashchange" })); },
  };
}

describe("Back on the phone (back.ts)", () => {
  beforeEach(() => { vi.resetModules(); });
  afterEach(() => { Object.assign(g, kept); });

  it("from a chat opened in the web app, goes a step back, as the browser's back would", async () => {
    const b = browser("#/chat");
    const back = await import("./back");
    back.watchSteps();
    expect(b.h.state).toEqual({ phoneDepth: 0 });
    b.link("#/chat/t1");
    expect(b.h.state).toEqual({ phoneDepth: 1 });
    back.goBack({ page: "chat" });
    expect(b.h.back).toHaveBeenCalledTimes(1);
    expect(b.h.url).toBe("#/chat/t1");
  });

  it("from a chat opened from a link or a notification, goes to the chat in its place, without leaving the web app", async () => {
    const b = browser("#/chat/t1");
    const back = await import("./back");
    const { href } = await import("../../router");
    back.watchSteps();
    back.goBack({ page: "chat" });
    expect(b.h.back).not.toHaveBeenCalled();
    expect(b.h.url).toBe(href({ page: "chat" }));
    expect(b.h.state).toEqual({ phoneDepth: 0 });
    expect(b.fired).toEqual(["hashchange"]);
  });

  it("a new chat's address takes its step's place once it has its id, so Back skips the empty new chat", async () => {
    const b = browser("#/chat");
    const back = await import("./back");
    back.watchSteps();
    b.link("#/chat/new");
    back.replaceRoute({ page: "chat", id: "t9" });
    expect(b.h.url).toBe("#/chat/t9");
    expect(b.h.state).toEqual({ phoneDepth: 1 });
    // the browser's back from there is the list's step (depth 0), not #/chat/new
    back.goBack({ page: "chat" });
    expect(b.h.back).toHaveBeenCalledTimes(1);
  });

  it("a step that has its depth (back, forward or a reload) keeps it", async () => {
    const b = browser("#/chat/t1");
    b.h.state = { phoneDepth: 3, other: "kept" };
    const back = await import("./back");
    back.watchSteps();
    expect(b.h.replaceState).not.toHaveBeenCalled();
    back.goBack({ page: "chat" });
    expect(b.h.back).toHaveBeenCalledTimes(1);
  });
});

describe("Take a photo, Add photos and Add files (PhoneAttach)", () => {
  it("are one + (HT-149), with a file input for each: the camera's takes one image, the library's several, files any", async () => {
    const { PhoneAttach } = await import("./PhoneAttach");
    const html = renderToStaticMarkup(createElement(PhoneAttach, { disabled: false, onAdd: () => {}, onAdding: () => {} }));
    const inputs = [...html.matchAll(/<input [^>]*>/g)].map((m) => m[0]);
    expect(inputs).toHaveLength(3);
    const input = (pick: string) => inputs.find((i) => i.includes(`data-pick="${pick}"`))!;
    expect(input("camera")).toMatch(/type="file"/);
    expect(input("camera")).toMatch(/accept="image\/\*"/);
    expect(input("camera")).toMatch(/capture="environment"/);
    expect(input("camera")).not.toMatch(/multiple/);
    expect(input("photos")).toMatch(/accept="image\/\*"/);
    expect(input("photos")).toMatch(/multiple/);
    expect(input("photos")).not.toMatch(/capture/);
    expect(input("files")).not.toMatch(/accept=/);
    expect(input("files")).toMatch(/multiple/);
    for (const i of inputs) {
      expect(i).toMatch(/class="phone-file"/);
      expect(i).toMatch(/tabindex="-1"/);
      expect(i).toMatch(/aria-hidden="true"/);
    }
    // HT-149: the row of three buttons under the box went; one + opens them as a sheet
    expect([...html.matchAll(/<button [^>]*aria-label="([^"]+)"/g)].map((m) => m[1])).toEqual(["Add photos or files"]);
  });

  it("are off with the message box", async () => {
    const { PhoneAttach } = await import("./PhoneAttach");
    const html = renderToStaticMarkup(createElement(PhoneAttach, { disabled: true, onAdd: () => {}, onAdding: () => {} }));
    expect(html.match(/<button [^>]*disabled=""/g)).toHaveLength(1);
    expect(html.match(/<input [^>]*disabled=""/g)).toHaveLength(3);
  });
});

describe("44px touch targets, only in the web app under 600px", () => {
  const app = css("app.css");
  const phone = app.slice(app.indexOf("/* ---------- the phone (GA-398"));
  const rules = phone.replace(/\/\*[\s\S]*?\*\//g, "");

  it("size-touch is 44px in tokens.json and tokens.css", () => {
    const tokens = JSON.parse(fs.readFileSync(new URL("../../../design/tokens.json", import.meta.url), "utf8")) as unknown;
    expect(JSON.stringify(tokens)).toContain('"name":"size-touch","value":"44px"');
    expect(css("tokens.css")).toMatch(/--size-touch: 44px;/);
  });

  it("the phone's rules are under max-width 599px, the query usePhoneLayout asks, and every one is for .web-app.phone", async () => {
    const { PHONE_QUERY } = await import("./usePhone");
    expect(PHONE_QUERY).toBe("(max-width: 599px)");
    expect(phone).toContain("@media (max-width: 599px) {");
    const inMedia = rules.slice(rules.indexOf("@media (max-width: 599px) {"));
    for (const m of inMedia.matchAll(/([^{}]+)\{[^{}]*\}/g)) {
      const selectors = m[1].trim();
      if (selectors.startsWith("@media")) continue;
      for (const s of selectors.split(",").map((x) => x.trim())) expect(s, s).toMatch(/\.web-app\.phone|^html:has\(\.web-app\.phone\)|^html\.kb-open \.web-app\.phone/);
    }
  });

  it("buttons, icon buttons, menu rows, tool rows and Earlier chats' rows are at least size-touch", () => {
    expect(rules).toMatch(/\.web-app\.phone \.btn \{ min-height: var\(--size-touch\); \}/);
    expect(rules).toMatch(/\.web-app\.phone \.btn\.icon-only \{ width: var\(--size-touch\); min-width: var\(--size-touch\);/);
    expect(rules).toMatch(/\.web-app\.phone \.pop \.opt \{ min-height: var\(--size-touch\); \}/);
    expect(rules).toMatch(/\.web-app\.phone \.tool-card \.tc-row \{ min-height: var\(--size-touch\); \}/);
    expect(rules).toMatch(/\.web-app\.phone \.steps-head \{ min-height: var\(--size-touch\); \}/);
    expect(rules).toMatch(/\.web-app\.phone \.archive-row \{[^}]*min-height: var\(--size-touch\);/);
    // the top bar is size-touch high under the phone's own status bar
    expect(rules).toMatch(/\.web-app\.phone \.phone-top \{[^}]*height: calc\(var\(--size-touch\) \+ env\(safe-area-inset-top\)\);/);
  });

  it("a text box is 16px on the phone, so iOS doesn't zoom into the page when it gets the focus", () => {
    expect(rules).toMatch(/\.web-app\.phone input\.input, \.web-app\.phone textarea\.input, \.web-app\.phone \.composer-editor \.cm-editor \{ font-size: 16px; \}/);
  });
});

describe("a card link on the phone (PhoneOnComputer): Open this on a computer., and the card by its identifier", () => {
  const render = async (route: Record<string, unknown>, host: string | null) => {
    const { PhoneOnComputer } = await import("./PhoneOnComputer");
    return renderToStaticMarkup(createElement(PhoneOnComputer, { route: route as never, host }));
  };

  it("a link with the card's identifier names it at once", async () => {
    const html = await render({ page: "task", id: "KADE-12" }, "PC");
    expect(html).toContain("Open this on a computer.");
    expect(html).toContain("KADE-12 opens in Hersir on PC.");
    expect(await render({ page: "task", id: "KADE-12" }, null)).toContain("KADE-12 opens in Hersir on your computer.");
  });

  it("a link with the card's internal id waits for PC's answer: the line is empty, not This and not the id", async () => {
    const id = "01a2422d-7c3e-4b5a-9f00-123456789abc";
    const html = await render({ page: "task", id }, "PC");
    expect(html).toContain("Open this on a computer.");
    expect(html).not.toContain(id);
    expect(html).not.toContain("opens in Hersir");
    expect(html).toContain("Back to the chat");
  });

  it("any other place says This", async () => {
    expect(await render({ page: "board" }, "PC")).toContain("This opens in Hersir on PC.");
    expect(await render({ page: "board" }, null)).toContain("This opens in Hersir on your computer.");
  });
});

describe("the fix round's phone rules (GA-398 QA 2 to 4)", () => {
  const app = css("app.css");
  const rules = app.slice(app.indexOf("/* ---------- the phone (GA-398")).replace(/\/\*[\s\S]*?\*\//g, "");

  it("every text field is 44 high (App/Input), Earlier chats' search too", () => {
    expect(rules).toMatch(/\.web-app\.phone input\.input, \.web-app\.phone \.select \{ height: var\(--size-touch\); \}/);
  });

  it("a held card's link in the waiting box is at least 44 high", () => {
    expect(rules).toMatch(/\.web-app\.phone \.pending-actions \.pa-held \.item-chip \{[^}]*min-height: var\(--size-touch\);/);
  });
});

describe("the phone's frame and the Coordinator's block in the chat (HT-157)", () => {
  const app = css("app.css");
  const rules = app.slice(app.indexOf("/* ---------- the phone (GA-398")).replace(/\/\*[\s\S]*?\*\//g, "");

  it("a Coordinator's name over its answer and a card chip under a waiting block are 44 high to tap", () => {
    expect(rules).toMatch(/\.web-app\.phone \.coord-head \{[^}]*min-height: var\(--size-touch\);/);
    expect(rules).toMatch(/\.web-app\.phone \.wf-links \.item-chip \{[^}]*min-height: var\(--size-touch\);/);
  });

  it("a folded question (Show what was asked) is 44 high on the phone, and the desktop row stays 32px", () => {
    expect(rules).toMatch(/\.web-app\.phone \.ask-fold \{[^}]*min-height: var\(--size-touch\);/);
    expect(css("components.css")).toMatch(/\.ask-fold \{[^}]*min-height: 32px;/);
  });

  it("the frame is --phone-h high, and 100dvh caps it, so a page that gets shorter without a visualViewport resize shrinks it", () => {
    expect(rules).toMatch(/height: var\(--phone-h, 100dvh\); max-height: 100dvh;/);
  });
});

describe("the one chat on the phone (HT-10)", () => {
  const app = css("app.css");
  const rules = app.slice(app.indexOf("/* ---------- the phone (GA-398")).replace(/\/\*[\s\S]*?\*\//g, "");

  it("the chats' list is gone from the phone's rules: no .phone-threads, no .phone-th rows", () => {
    expect(rules).not.toMatch(/\.phone-threads\b/);
    expect(rules).not.toMatch(/\.phone-th(-[a-z]+)?\b/);
  });

  it("Earlier chats above the first message and Back to the chat over an earlier one are 44 high to tap", () => {
    expect(rules).toMatch(/\.web-app\.phone \.chat-older a, \.web-app\.phone \.chat-read-only a \{[^}]*min-height: var\(--size-touch\);/);
  });
});
