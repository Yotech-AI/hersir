// HT-39 QA: the chat's messages in Figma's look (hersir-slim, frame 01 15:162). Your message is a bubble on --bubble with no
// line or label (radius 16, padding 10 16, at most 532 wide, 16 on 25), a project you name in --accent-hover. As in T3
// Code, under each message its time and Copy show only while the pointer is on it (always on a touch screen). The
// Chief's answer has no avatar, no name and no indent: its text runs the column's 760, --text, 16 on 26; under the last
// message of a written answer one quiet row, 28 high: Copy (28 × 28), which puts the answer's text on the clipboard, then the
// time in --text-3, 12. While the Chief answers: Hersir's mark (the sidebar's, 14, --accent) and "The Chief is answering" in
// --text-3, 13, no pulse. Rendered to HTML on the server; Copy's click is called from its props as the page drew them. The
// styles are read from the style sheets. What ChatThread draws while it streams: StreamParses.test.tsx.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage } from "../../types";

vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
// Copy's props as drawn: a server render has no clicks, so its onClick is called from here
const h = vi.hoisted(() => ({ copies: [] as { onClick?: () => void; title?: string }[] }));
const keep = (props: unknown) => {
  const p = props as { className?: unknown } | null;
  if (p?.className === "answer-copy") h.copies.push(p as { onClick?: () => void });
};
vi.mock("react/jsx-dev-runtime", async (orig) => {
  const R = await orig<typeof import("react/jsx-dev-runtime")>();
  return { ...R, jsxDEV: (type: never, props: unknown, ...rest: never[]) => { keep(props); return (R.jsxDEV as (...a: unknown[]) => unknown)(type, props, ...rest); } };
});
vi.mock("react/jsx-runtime", async (orig) => {
  const R = await orig<typeof import("react/jsx-runtime")>();
  const wrap = (f: (...a: unknown[]) => unknown) => (type: unknown, props: unknown, ...rest: unknown[]) => { keep(props); return f(type, props, ...rest); };
  return { ...R, jsx: wrap(R.jsx as never), jsxs: wrap(R.jsxs as never) };
});

const { MessageGroup } = await import("./ChatMessage");
const { timeOfDay } = await import("../../lib/chat");
const threadSrc = (await import("./ChatThread.tsx?raw")).default;
const sidebarSrc = (await import("../Sidebar.tsx?raw")).default;

// the styles are read from disk (vitest hands a .css import back empty); node:fs through a computed specifier
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../styles/${path}`, import.meta.url), "utf8");
const components = read("components.css");
const appearance = read("appearance.css");
/** The style rules of a sheet: each selector of a list on its own, with its declarations (islands.test.ts's). */
function rules(text: string): { selector: string; decl: Map<string, string> }[] {
  const out: { selector: string; decl: Map<string, string> }[] = [];
  const flat = text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/@media[^{]*\{([\s\S]*?\})\s*\}/g, "$1");
  for (const m of flat.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const decl = new Map((m[2] ?? "").split(";").map((d) => d.split(":")).filter((d) => d.length > 1)
      .map(([k, ...v]) => [(k ?? "").trim(), v.join(":").trim().replace(/\s+/g, " ")] as [string, string]));
    for (const s of (m[1] ?? "").split(",")) out.push({ selector: s.trim().replace(/\s+/g, " "), decl });
  }
  return out;
}
const all = rules(components);
/** The declarations for exactly `selector` in components.css, merged in order. */
function decl(selector: string): Map<string, string> {
  const found = all.filter((r) => r.selector === selector);
  if (!found.length) throw new Error(`no ${selector} in components.css`);
  return new Map(found.flatMap((r) => [...r.decl]));
}

const T = new Date(2026, 11, 14, 9, 41).getTime();
const msg = (id: string, role: string, bodyMd: string | null, createdAt = T, more: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id, threadId: "c1", role, authorId: role === "user" ? "you" : "lead", authorName: role === "user" ? "You" : "Chief", bodyMd, runId: role === "user" ? null : "r1",
    toolName: null, tool: null, createdAt, ...more });
const yours = (items: ChatMessage[]) => renderToStaticMarkup(<MessageGroup g={{ side: "user", key: items[0]!.id, at: items[0]!.createdAt, items }} />);
const answer = (items: ChatMessage[], live?: React.ReactNode) =>
  renderToStaticMarkup(<MessageGroup g={{ side: "agent", key: items[0]?.id ?? "live", at: items[0]?.createdAt ?? T, author: "Chief", items }} agentRole="lead" live={live} />);

beforeEach(() => { h.copies = []; });
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });

/** The row under a message: Copy, then its time (T3 Code's). */
const foot = (at: number) => `<div class="answer-foot"><button type="button" class="answer-copy" aria-label="Copy" title="Copy"><svg [^>]*lucide-copy[^>]*>.*?</svg></button>`
  + `<span class="answer-time">${timeOfDay(at)}</span></div>`;

describe("your message", () => {
  it("is its bubble, no label and no avatar, then Copy and its time (T3 Code's row, shown on hover)", () => {
    const html = yours([msg("u1", "user", "Plan the week")]);
    expect(html).toMatch(new RegExp(`^<div class="chat-group user"><div class="chat-msg user"><div class="bubble">Plan the week</div>${foot(T)}</div></div>$`));
  });

  it("has a row of its own under each of your messages, with that message's time", () => {
    const later = T + 120_000;
    const html = yours([msg("u1", "user", "Plan the week"), msg("u2", "user", "And next week", later)]);
    expect(html.match(/class="answer-foot"/g)).toHaveLength(2);
    expect(html.indexOf(timeOfDay(T))).toBeLessThan(html.indexOf("And next week"));
    expect(html.indexOf(timeOfDay(later))).toBeGreaterThan(html.indexOf("And next week"));
  });

  it("Copy puts that message's text on the clipboard", async () => {
    const written: string[] = [];
    vi.stubGlobal("navigator", { clipboard: { writeText: (t: string) => { written.push(t); return Promise.resolve(); } } });
    yours([msg("u1", "user", "Plan the week")]);
    h.copies[0]!.onClick!();
    await Promise.resolve();
    expect(written).toEqual(["Plan the week"]);
  });

  it("keeps 'From Claude Desktop' above one that came from there", () => {
    const html = yours([msg("u1", "user", "Which cards are stuck?", T, { meta: { from: "claude-desktop" } })]);
    expect(html).toMatch(new RegExp(`^<div class="chat-group user"><div class="chat-msg user"><div class="msg-from">From Claude Desktop</div><div class="bubble">Which cards are stuck\\?</div>${foot(T)}</div></div>$`));
  });

  it("shows a project you name (@shop-api) as a project link in the bubble", () => {
    const html = yours([msg("u1", "user", "How is [shop-api](hersir:project/SHOP) doing?")]);
    expect(html).toMatch(/<div class="bubble">How is <a [^>]*class="item-chip kind-project" href="hersir:project\/SHOP"[^>]*>shop-api<\/a> doing\?<\/div>/);
  });

  it("is styled as Figma's bubble: --bubble, no line, radius 16, padding 10 16, at most 532 wide, --text, 16 on 25", () => {
    const b = decl(".chat-msg.user .bubble");
    expect(b.get("background")).toBe("var(--bubble)");
    expect(b.get("border")).toBe("0");
    expect(b.get("border-radius")).toBe("16px");
    expect(b.get("padding")).toBe("10px 16px");
    expect(b.get("max-width")).toBe("min(calc(532px * var(--chat-scale, 1)), 100%)");
    expect(b.get("color")).toBe("var(--text)");
    expect(b.get("font-size")).toBe("var(--fs-chat, var(--fs))");
    expect(Number(b.get("line-height")) * 16).toBe(25);
    // a project you named: text in --accent-hover, no chip
    const p = decl(".chat-msg.user .bubble .item-chip.kind-project");
    expect([p.get("color"), p.get("background"), p.get("padding")]).toEqual(["var(--accent-hover)", "none", "0"]);
    // no time under it any more: its rule went with it
    expect(all.filter((r) => /\.chat-meta\b/.test(r.selector))).toEqual([]);
  });
});

describe("the Chief's answer", () => {
  it("has no avatar, no name and no head: its text, then Copy and the time", () => {
    const html = answer([msg("a1", "agent", "Here is the plan.")]);
    expect(html).not.toContain("chat-head");
    expect(html).not.toContain("avatar");
    expect(html).not.toMatch(/>Chief</);
    expect(html).toMatch(new RegExp(`^<div class="chat-group agent"><div class="chat-body"><div class="chat-msg agent"><div class="prose"><p>Here is the plan.</p></div></div>`
      + `<div class="answer-foot"><button type="button" class="answer-copy" aria-label="Copy" title="Copy"><svg [^>]*lucide-copy[^>]*>.*?</svg></button>`
      + `<span class="answer-time">${timeOfDay(T)}</span></div></div></div>$`));
    expect(timeOfDay(T)).toBe("09:41");
  });

  it("has one row under its last message, with that message's time", () => {
    const html = answer([msg("a1", "agent", "First part.", T), msg("a2", "agent", "Second part.", T + 2 * 60_000)]);
    expect(html.match(/class="answer-foot"/g)).toHaveLength(1);
    expect(html.indexOf("answer-foot")).toBeGreaterThan(html.indexOf("Second part."));
    expect(html).toContain('<span class="answer-time">09:43</span>');
  });

  it("has no Copy and no time while it is being written", () => {
    const html = answer([msg("a1", "agent", "Looking")], <div className="chat-working" role="status">The Chief is answering</div>);
    expect(html).not.toContain("answer-foot");
    expect(html).not.toContain("answer-copy");
  });

  it("Copy puts the answer's text on the clipboard: its messages, not its tool calls, an empty line between them", async () => {
    const written: string[] = [];
    vi.stubGlobal("navigator", { clipboard: { writeText: (t: string) => { written.push(t); return Promise.resolve(); } } });
    answer([msg("a1", "agent", "  First **part**.\n"), msg("t1", "tool", null, T, { toolName: "WebFetch" }), msg("a2", "agent", "Second part, with `code`.")]);
    expect(h.copies).toHaveLength(1);
    h.copies[0]!.onClick!();
    await Promise.resolve();
    expect(written).toEqual(["First **part**.\n\nSecond part, with `code`."]);
  });

  it("is styled across the column: no indent, --text, 16 on 26; the row 28 high, Copy 28 × 28, the time 12 in --text-3", () => {
    expect(decl(".chat-body").has("padding-left")).toBe(false);
    expect(decl(".chat-body").has("padding")).toBe(false);
    const prose = decl(".chat-msg.agent .prose");
    expect([prose.get("max-width"), prose.get("color")]).toEqual(["none", "var(--text)"]);
    expect(Number(prose.get("line-height")) * 16).toBe(26);
    // the column: 760 wide (at the default size) inside its 24px padding
    expect(decl(".chat-col").get("max-width")).toBe("calc(760px * var(--chat-scale, 1) + 48px)");
    expect(decl(".chat-col").get("padding")).toBe("24px");
    // the Chief's text is the chat's size, 16 at the default (Appearance's size grows it)
    expect(appearance).toMatch(/\.chat-main:not\(\.chat-archive\), \.chat-sample \{\s*--fs-prose: calc\(16px \+ var\(--chat-grow, 0px\)\);/);
    expect(decl(".answer-foot").get("height")).toBe("28px");
    const copy = decl(".answer-copy");
    expect([copy.get("width"), copy.get("height"), copy.get("color")]).toEqual(["28px", "28px", "var(--text-3)"]);
    const time = decl(".answer-time");
    expect([time.get("font-size"), time.get("color")]).toEqual(["12px", "var(--text-3)"]);
    expect(all.filter((r) => /\.chat-head\b/.test(r.selector))).toEqual([]);
  });
});

// T3 Code's message row: hidden (its room kept, so nothing moves) until the pointer is on the message, or Tab is in the row;
// always shown on a touch screen. Under your message Copy is on the right, by the bubble's edge, the time left of it.
describe("the row under a message (T3 Code's, on hover)", () => {
  const flat = components.replace(/\/\*[\s\S]*?\*\//g, "");
  it("is hidden with its room kept, and fades in", () => {
    // its first rule, outside the @media blocks (decl merges those in)
    const row = all.find((r) => r.selector === ".answer-foot")!.decl;
    expect(row.get("opacity")).toBe("0");
    expect(row.get("transition")).toBe("opacity .2s");
    expect(row.get("height")).toBe("28px");
  });
  it("shows while the pointer is on your message or the answer, or while Tab is in it", () => {
    for (const sel of [".chat-msg.user:hover > .answer-foot", ".chat-group.agent:hover .answer-foot", ".answer-foot:focus-within"]) {
      expect(decl(sel).get("opacity"), sel).toBe("1");
    }
  });
  it("always shows on a touch screen, and doesn't fade when motion is reduced", () => {
    expect(flat).toMatch(/@media \(hover: none\) \{\s*\.answer-foot \{ opacity: 1; \}/);
    expect(flat).toMatch(/@media \(prefers-reduced-motion: reduce\) \{\s*\.answer-foot \{ transition: none; \}/);
  });
  it("puts Copy on the right under your message, the time left of it, in 24 + 6 under the bubble (was 18 with no row)", () => {
    const yoursRow = decl(".chat-msg.user > .answer-foot");
    expect(yoursRow.get("flex-direction")).toBe("row-reverse");
    expect(yoursRow.get("height")).toBe("24px");
    expect(decl(".chat-group.user").get("margin-bottom")).toBe("6px");
  });
});

describe("while the Chief answers", () => {
  // HT-61 changed the words on purpose: what the Chief does and for how long ("Thinking · 12 s", StepWords.test.tsx); the
  // look stays
  it("shows Hersir's mark (the sidebar's) and what the Chief does (StepWords), with no pulse", () => {
    expect(threadSrc).toContain('import mark from "../../assets/hersir-mark.svg?raw";');
    expect(sidebarSrc).toContain('import mark from "../assets/hersir-mark.svg?raw";');
    const line = /<div className="chat-working"[^\n]*<\/div>/.exec(threadSrc)?.[0] ?? "";
    expect(line).toContain('<span className="chat-working-mark" aria-hidden="true" dangerouslySetInnerHTML={{ __html: mark }} /><StepWords live={step} /></div>');
    expect(line).not.toContain("pulse");
    expect(line).not.toContain("Using");
  });

  it("is quiet: the mark 14 in --accent, the words --text-3 at 13, no live colour and no animation", () => {
    const w = decl(".chat-working");
    expect([w.get("color"), w.get("font-size")]).toEqual(["var(--text-3)", "13px"]);
    expect(w.has("animation")).toBe(false);
    expect(decl(".chat-working-mark").get("color")).toBe("var(--accent)");
    const svg = decl(".chat-working-mark svg");
    expect([svg.get("width"), svg.get("height")]).toEqual(["14px", "14px"]);
    expect(all.filter((r) => r.selector.includes("chat-working")).flatMap((r) => [...r.decl.values()]).join(" ")).not.toContain("--live");
  });
});

describe("the main chat's top bar (styles)", () => {
  it("has the gear and search at 32 × 32, radius 8; the side-panel button after a hair line; 'Chief paused' quiet", () => {
    const gear = decl(".chat-actions > .chat-gear");
    expect([gear.get("width"), gear.get("height"), gear.get("border-radius")]).toEqual(["32px", "32px", "8px"]);
    const panel = decl(".sb-panel");
    expect([panel.get("border-left"), panel.get("width")]).toEqual(["1px solid var(--line)", "36px"]);
    expect(decl(".chat-paused").get("color")).toBe("var(--text-3)");
    expect(all.filter((r) => /\.lead-chip\b|\.chat-open\b/.test(r.selector))).toEqual([]);
  });
});

describe("an answer's steps (T3 Code's work log)", () => {
  // the calls of a written answer fold into one line, "N steps", where the first was; a click opens them. A refused call
  // and one kept for your OK stay as rows of their own. While the answer is written the fold is open.
  const call = (id: string, tool: string, result: unknown, isError = false) =>
    msg(id, "tool", null, T, { toolName: `mcp__hersir__${tool}`, tool: { id, input: {}, result, isError } });
  const kept = "memory_append wasn't run: this chat used mcp__chrome-devtools__new_page, a tool from outside Hersir. Hersir keeps the call for the user to approve with one click. Tell them in a sentence what it does.";
  const head = (n: string, open: boolean) => `<button type="button" class="steps-head" aria-expanded="${open}">${n}<svg`;

  it("folds a written answer's calls into one closed line where the first was, no rows", () => {
    const html = answer([msg("a1", "assistant", "I'll check the board first."), call("t1", "list_tasks", { count: 4 }), call("t2", "check_board", {}), msg("a2", "assistant", "Four cards are open.")]);
    expect(html).toContain(head("2 steps", false));
    expect(html).not.toContain("tool-card");
    const at = html.indexOf("steps-fold");
    expect(html.indexOf("I&#x27;ll check the board first.")).toBeLessThan(at);
    expect(html.indexOf("Four cards are open.")).toBeGreaterThan(at);
  });

  it("says 1 step for one call", () => {
    expect(answer([call("t1", "list_tasks", { count: 4 }), msg("a2", "assistant", "Done.")])).toContain(head("1 step", false));
  });

  it("keeps a refused call and one kept for your OK as rows of their own, outside the fold", () => {
    const refused = call("t3", "update_task", "Only the user takes this hold off, on the card.", true);
    const html = answer([call("t1", "list_tasks", { count: 4 }), refused, call("t4", "memory_append", kept, true), msg("a2", "assistant", "Done.")]);
    expect(html).toContain(head("1 step", false));
    expect(html).toContain('class="tool-card error"');
    expect(html).toContain('class="tool-card waiting"');
    expect(html.match(/class="tool-card /g)).toHaveLength(2);
    expect(answer([refused, msg("a2", "assistant", "Done.")])).not.toContain("steps-fold");
  });

  it("is open while the answer is written", () => {
    const html = answer([call("t1", "list_tasks", { count: 4 }), call("t2", "check_board", undefined)], <div className="chat-working" />);
    expect(html).toContain(head("2 steps", true));
    expect(html.match(/class="tool-card /g)).toHaveLength(2);
  });

  it("is a quiet line: --text-3, 26 high, its arrow turns when open", () => {
    const h = decl(".steps-head");
    expect([h.get("color"), h.get("min-height"), h.get("background")]).toEqual(["var(--text-3)", "26px", "transparent"]);
    expect(decl(".steps-head:hover").get("color")).toBe("var(--text-2)");
    expect(decl('.steps-head[aria-expanded="true"] .icon').get("transform")).toBe("rotate(90deg)");
  });
});
