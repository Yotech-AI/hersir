// GA-398 QA: the phone's pieces that need no browser (the rest is e2e/web/phone.spec.ts, in Chromium and WebKit).
// - back.ts: the top bar's Back goes a step back when that step is the web app's, and to the chats' list in this step's
//   place otherwise (a chat opened from a link); a new chat's address takes its step's place.
// - PhoneAttach: Take a photo (the camera: image/*, capture), Add photos (image/*, several) and Add files (any, several).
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

  it("from a chat opened from a link or a notification, goes to the chats' list in its place, without leaving the web app", async () => {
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
  it("are three 44px buttons, each over its own file input: the camera's takes one image, the library's several, files any", async () => {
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
    // GA-321's names, word for word
    expect([...html.matchAll(/<button [^>]*aria-label="([^"]+)"/g)].map((m) => m[1])).toEqual(["Take a photo", "Add photos", "Add files"]);
  });

  it("are off with the message box", async () => {
    const { PhoneAttach } = await import("./PhoneAttach");
    const html = renderToStaticMarkup(createElement(PhoneAttach, { disabled: true, onAdd: () => {}, onAdding: () => {} }));
    expect(html.match(/<button [^>]*disabled=""/g)).toHaveLength(3);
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

  it("buttons, icon buttons, menu rows, tool rows, the chats' rows and the Archive's rows are at least size-touch", () => {
    expect(rules).toMatch(/\.web-app\.phone \.btn \{ min-height: var\(--size-touch\); \}/);
    expect(rules).toMatch(/\.web-app\.phone \.btn\.icon-only \{ width: var\(--size-touch\); min-width: var\(--size-touch\);/);
    expect(rules).toMatch(/\.web-app\.phone \.pop \.opt \{ min-height: var\(--size-touch\); \}/);
    expect(rules).toMatch(/\.web-app\.phone \.tool-card \.tc-row \{ min-height: var\(--size-touch\); \}/);
    expect(rules).toMatch(/\.web-app\.phone \.phone-th \{[^}]*min-height: var\(--size-touch\);/);
    expect(rules).toMatch(/\.web-app\.phone \.archive-row \{[^}]*min-height: var\(--size-touch\);/);
    // the top bar is size-touch high under the phone's own status bar
    expect(rules).toMatch(/\.web-app\.phone \.phone-top \{[^}]*height: calc\(var\(--size-touch\) \+ env\(safe-area-inset-top\)\);/);
  });

  it("a text box is 16px on the phone, so iOS doesn't zoom into the page when it gets the focus", () => {
    expect(rules).toMatch(/\.web-app\.phone input\.input, \.web-app\.phone textarea\.input, \.web-app\.phone \.composer-editor \.cm-editor \{ font-size: 16px; \}/);
  });
});
