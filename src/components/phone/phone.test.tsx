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

describe("the chats list's last line (P9): The Chief: … or You: …, the message's Markdown as plain text on one line", () => {
  it("links and pictures as their text, Markdown's marks, lists, headings, quotes and line breaks left out", async () => {
    const { oneLine } = await import("./PhoneChat");
    expect(oneLine("Here is the overview.")).toBe("Here is the overview.");
    expect(oneLine("**Two cards** wait: [KADE-1 Invoices](#/task/abc) and `KADE-2`.")).toBe("Two cards wait: KADE-1 Invoices and KADE-2.");
    expect(oneLine("![a photo](remote:files/1.png) from the phone")).toBe("a photo from the phone");
    expect(oneLine("# Plan\n\n- one\n- two\n1. three\n2) four\n- [x] done\n> quoted")).toBe("Plan one two three four done quoted");
    expect(oneLine("```ts\nconst a = 1;\n```\nafter")).toBe("const a = 1; after");
    expect(oneLine("__under__ and ~~gone~~")).toBe("under and gone");
    // an escaped mark is the mark itself; a link's text with an escaped bracket stays whole
    expect(oneLine("2 \\* 3 \\_ \\[x\\]")).toBe("2 * 3 _ [x]");
    expect(oneLine("[a \\] b](https://example.com)")).toBe("a ] b");
    // a colon, a URL on its own and a snake_case name are left as they are
    expect(oneLine("Note: see https://hersir.dev and run_tests")).toBe("Note: see https://hersir.dev and run_tests");
    expect(oneLine("  \n\t ")).toBe("");
  });

  it("italics with one star lose their stars too, as the Chief writes them (*KADE-101* needs your decision)", async () => {
    const { oneLine } = await import("./PhoneChat");
    expect(oneLine("Two cards wait, and *KADE-101* needs your decision.")).toBe("Two cards wait, and KADE-101 needs your decision.");
    expect(oneLine("It is *done*, **really**.")).toBe("It is done, really.");
  });

  it("one-star and one-underscore italics: each pair on a line, a one-letter one and bold italics; stars and underscores that aren't italics stay", async () => {
    const { oneLine } = await import("./PhoneChat");
    // two in a line, a one-letter one, underscores, bold italics
    expect(oneLine("Done: *KADE-1* and *KADE-2*.")).toBe("Done: KADE-1 and KADE-2.");
    expect(oneLine("_done_ and *a*")).toBe("done and a");
    expect(oneLine("see _this_.")).toBe("see this.");
    expect(oneLine("***both***")).toBe("both");
    // a star between spaces, between digits, one without its pair, snake_case and a URL's underscores
    expect(oneLine("a * b * c")).toBe("a * b * c");
    expect(oneLine("2*3*4")).toBe("2*3*4");
    expect(oneLine("5 * 3 = 15 and *wow")).toBe("5 * 3 = 15 and *wow");
    expect(oneLine("run_tests_now and my_var")).toBe("run_tests_now and my_var");
    expect(oneLine("https://example.com/my_file_name")).toBe("https://example.com/my_file_name");
    // escaped stars and underscores are the marks themselves, not italics
    expect(oneLine("\\*not italic\\* and \\_nor this\\_")).toBe("*not italic* and _nor this_");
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

  it("every text field is 44 high (App/Input), the Archive's Search all chats too", () => {
    expect(rules).toMatch(/\.web-app\.phone input\.input, \.web-app\.phone \.select \{ height: var\(--size-touch\); \}/);
  });

  it("a held card's link in the waiting box is at least 44 high", () => {
    expect(rules).toMatch(/\.web-app\.phone \.pending-actions \.pa-held \.item-chip \{[^}]*min-height: var\(--size-touch\);/);
  });

  it("a row's last line is t-small in text-2, on one line with an ellipsis", () => {
    const rule = rules.match(/\.web-app\.phone \.phone-th-last \{([^}]*)\}/)?.[1] ?? "";
    expect(rule).toContain("white-space: nowrap;");
    expect(rule).toContain("text-overflow: ellipsis;");
    expect(rule).toContain("overflow: hidden;");
    expect(rule).toContain("color: var(--text-2);");
    expect(rule).toContain("font-size: 12.5px;");
  });
});
