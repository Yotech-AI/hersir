// GA-296 QA (was GA-278's ChatTerminal.test.tsx, the terminal panel and its rail): the Chat page in islands with the side
// island and the tool strip, rendered to HTML on the server as ChatPage.test.tsx does (the data hooks answer at once):
// HT-39: the top bar has search, the status bar with the side-panel button and the gear; nothing open: no island and no
// strip; with terminals opened in the chat (openChatTerminal, terminalOpen faked) the side island right of the conversation with its tabs (the running program,
// ended), + with its menu, Own page and Hide with the notes' tooltips, the folder in mono, the left edge as a vertical
// separator at 45%, the terminal in the chat's place, and the strip after it: Terminal with its count, selected, its
// tooltip; hidden, the strip alone, nothing selected; another chat and Earlier chats show their own (none). The
// layout's CSS (the islands, the columns with the strip, the limits) is read from the style sheets. The
// interaction itself (clicks, menus, drag, keys, focus, a real shell) is the headless UI test's.
// useChatSideLayout tells chatSide which chat shows in a layout effect, which a server render doesn't run: page() does it.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatThread, Member, TerminalSession } from "../../types";

const answers: Record<string, (...a: unknown[]) => unknown> = {};
const f = vi.hoisted(() => ({
  list: [] as TerminalSession[],
  subs: new Set<() => void>(),
  next: [] as TerminalSession[],
}));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : (...a: unknown[]) => (answers[k] ? answers[k](...a) : new Promise(() => {}));
  return {
    ...out,
    terminalOpen: () => { const s = f.next.shift(); return s ? Promise.resolve(s) : Promise.reject(new Error("none ready")); },
  };
});
vi.mock("../../lib/useData", () => ({
  useData: (fetch: () => unknown) => {
    let data: unknown = null;
    try { const v = fetch(); if (!(v instanceof Promise)) data = v; } catch { /* no data */ }
    return { data, error: null, reload: () => {}, setData: () => {} };
  },
}));
vi.mock("./useChat", () => ({ useChatLive: () => [] }));
vi.mock("./ChatThread", () => ({
  ChatThread: ({ threadId }: { threadId: string | null }) => <section className="chat-main" data-conversation={threadId ?? "new"}><div className="chat-col" /></section>,
}));
// TF0's store, faked: the list of terminals and where each shows
vi.mock("../../lib/terminals", async (orig) => ({
  ...(await orig<typeof import("../../lib/terminals")>()),
  terminalsNow: () => f.list,
  watchTerminals: (g: () => void) => { f.subs.add(g); return () => { f.subs.delete(g); }; },
  noteOpened: (s: TerminalSession) => { if (!f.list.some((x) => x.id === s.id)) { f.list = [...f.list, s]; f.subs.forEach((g) => g()); } },
  useTerminals: () => f.list,
  useShownIn: () => ({ kind: "chat" }),
  useViewMade: () => false,
}));

// the styles are read from disk (vitest hands a .css import back empty); node:fs through a computed specifier, as band.test.ts does
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../styles/${path}`, import.meta.url), "utf8");
const appCss = read("app.css");
const componentsCss = read("components.css");
const terminalCss = read("terminal.css");

const { ChatPage } = await import("../../pages/ChatPage");
const C = await import("../../lib/chatTerminal");
const S = await import("../../lib/chatSide");

const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: false, allowedTools: [],
  chatEnabled: true } as Member;
const atOnce = <T,>(v: T) => ({ then: (g: (x: T) => unknown) => g(v) });
const chat = (n: number): ChatThread => ({ id: `c${n}`, agentId: "lead", title: `Chat ${n}`, createdAt: n, updatedAt: n, costUsdMicros: 0, inputTokens: 0, outputTokens: 0 });
const HERD = "/home/you/Herd";
const session = (id: string, name: string, more: Partial<TerminalSession> = {}): TerminalSession => ({
  id, name, folder: `${HERD}/doq-studio`, folderPath: "~/Herd/doq-studio", taskId: null, shell: "sh", busy: null, ended: null,
  cols: 80, rows: 24, openedAt: 1, ...more,
});
/** The Chat page of chat `id` (c1, the chat you write in, without; Earlier chats with `archive`), as the page tells chatSide
 *  it shows. */
const page = (id?: string, archive = false) => {
  S.showChat(S.chatSideKey(id ?? (archive ? undefined : "c1"), archive));
  return renderToStaticMarkup(<ChatPage id={id} archive={archive} youId="you" />);
};
const chatDiv = (html: string) => /<div class="(chat[^"]*)"/.exec(html)?.[1];
const between = (html: string, from: string, to: string) => html.slice(html.indexOf(from), html.indexOf(to, html.indexOf(from)));
/** The strip's markup. */
const strip = (html: string) => (html.includes('class="chat-strip"') ? html.slice(html.indexOf('<div class="chat-strip"')) : "");
const open = (s: TerminalSession) => { f.next.push(s); return C.openChatTerminal(s.folder, false); };

beforeEach(() => {
  answers.chatAgent = () => atOnce(lead);
  answers.listChatThreads = () => [chat(1), chat(2)];
  // what mainChat().then(…).catch(…) hands useData at once
  answers.mainChat = () => ({ then: (g: (c: ChatThread) => unknown) => ({ catch: () => g(chat(1)) }) });
});

// The chats' tabs are kept in the module while Hersir runs, so these tests follow each other: none, then two in chat 1, hidden, …
// HT-39 changed this on purpose (Figma frame 01): no Open, no Chief's chip and no Chief's settings in the top bar. Search, the
// status bar with the side-panel button at its end, and the gear (Settings), in that order, and nothing else.
describe("the Chat page's top bar", () => {
  const bar = (html: string) => html.slice(html.indexOf('class="topbar'), html.indexOf('<div class="chat'));
  it("holds search, the status bar with the side-panel button at its end, and the gear: no Open, no crumb, no Chief's chip", () => {
    const html = page();
    const b = bar(html);
    expect(b).not.toContain("chat-open");
    expect(b).not.toMatch(/>Open</);
    expect(b).not.toContain("lead-chip");
    expect(b).not.toContain('class="crumbs"');
    expect(b).not.toContain("Chief settings");
    // the buttons in the bar, in order: their labels
    expect([...b.matchAll(/<button [^>]*aria-label="([^"]+)"/g)].map((m) => m[1])).toEqual(["Search", "Side panel", "Settings"]);
    // the side-panel button is the status bar's last child: the panel-right icon, titled Side panel
    const sb = /<div class="status-bar" aria-label="Projects">([^]*)<\/div><\/div><button [^>]*chat-gear/.exec(b);
    expect(sb, "the status bar, then the gear").not.toBeNull();
    expect(sb![1]).toMatch(/<button type="button" class="sb-panel" aria-label="Side panel" title="Side panel" aria-pressed="false"><svg[^>]*lucide-panel-right[^>]*>[^]*<\/svg><\/button>$/);
    // the gear: last in the bar, a settings icon
    expect(b).toMatch(/<button type="button" class="btn ghost sm icon-only chat-gear" aria-label="Settings" title="Settings"><svg[^>]*lucide-settings[^>]*>[^]*<\/svg><\/button><\/div><\/div>$/);
    expect(b, "the Chief is active: no 'Chief paused'").not.toContain("Chief paused");
  });

  it("says 'Chief paused' before the gear while the Chief is paused", () => {
    answers.chatAgent = () => atOnce({ ...lead, status: "paused" });
    const b = bar(page());
    expect(b).toMatch(/<span class="chat-paused">Chief paused<\/span><button [^>]*chat-gear/);
  });

  it("has no side-panel button while the Chief isn't set up, but search, the status bar and the gear", () => {
    answers.chatAgent = () => atOnce(null);
    const b = bar(page());
    expect(b).not.toContain("sb-panel");
    expect(b).not.toContain("chat-open");
    expect([...b.matchAll(/<button [^>]*aria-label="([^"]+)"/g)].map((m) => m[1])).toEqual(["Search", "Settings"]);
  });
});

describe("nothing open beside the chat", () => {
  it("draws the chat as two islands: no side island, no strip", () => {
    const html = page("c1");
    expect(chatDiv(html)).toBe("chat");
    expect(html).not.toContain("chat-side");
    expect(html).not.toContain("chat-strip");
  });
});

describe("the side island, with terminals opened in the chat", () => {
  it("is a column right of the conversation, with the strip after it", async () => {
    S.showChat("c1");
    expect(await open(session("t1", "doq-studio"))).toBeNull();
    expect(await open(session("t2", "doq-studio 2"))).toBeNull();
    const html = page("c1");
    expect(chatDiv(html)).toBe("chat has-side has-strip");
    const main = html.indexOf('data-conversation="c1"');
    const island = html.indexOf('<div class="chat-side">');
    const bar = html.indexOf('<div class="chat-strip"');
    expect(main).toBeGreaterThan(0);
    expect(island, "after the conversation").toBeGreaterThan(main);
    expect(bar, "the strip after the island").toBeGreaterThan(island);
    // HT-38: the one line between the conversation and the panel is the panel's own first child, its drag handle (upright,
    // 1px); the panel's body comes right after it, with no line of its own
    expect(html).toMatch(/<div class="chat-side">\s*<div class="term-handle" role="separator" aria-orientation="vertical"[^>]*><\/div>\s*<div class="chat-side-in">/);
  });

  it("has the chat's terminals as tabs in the order they opened, with what runs in each or ended, the shown one selected", () => {
    f.list = f.list.map((s) => (s.id === "t1" ? { ...s, busy: "sleep" } : s));
    let html = page("c1");
    const tabs = between(html, 'role="tablist" aria-label="Beside the chat"', '<span class="acts">');
    expect(tabs, "the tab list").not.toBe("");
    expect([...tabs.matchAll(/data-term="(t\d)"/g)].map((m) => m[1])).toEqual(["t1", "t2"]);
    expect(tabs).toMatch(/data-term="t1"[^>]*aria-selected="false"/);
    expect(tabs).toMatch(/data-term="t2"[^>]*aria-selected="true"/);
    expect(tabs, "the Terminal kind's icon").toContain("lucide-terminal");
    expect(tabs).toContain('<span class="name">doq-studio</span><span class="prog">sleep</span>');
    expect(tabs).toContain('aria-label="Close doq-studio"');
    f.list = f.list.map((s) => (s.id === "t1" ? { ...s, busy: null, ended: { code: 0, at: 2, why: null } } : s));
    html = page("c1");
    expect(html).toContain('<span class="name">doq-studio</span><span class="state">ended</span>');
    f.list = f.list.map((s) => (s.id === "t1" ? { ...s, ended: null } : s));
  });

  // HT-41 (Figma frames 02, 21, 22): Hide has the panel-right icon (same title and key), and the gear (Settings) follows it
  it("has +, Own page, Hide and the gear with the notes' tooltips", () => {
    const acts = between(page("c1"), '<span class="acts">', "</span></div>");
    expect(acts).toMatch(/aria-label="Open beside the chat" title="Open beside the chat" aria-haspopup="menu" aria-expanded="false"><svg[^>]*lucide-plus/);
    expect(acts).toContain('aria-label="Own page" title="Open doq-studio 2 on its own page"');
    expect(acts).toMatch(/aria-label="Own page"[^>]*><svg[^>]*lucide-maximize-2/);
    expect(acts).toContain('aria-label="Hide" title="Hide (Ctrl+`): terminals keep running"');
    expect(acts).toMatch(/aria-label="Hide"[^>]*><svg[^>]*lucide-panel-right /);
    expect(acts).toMatch(/<button type="button" class="btn ghost sm icon-only chat-gear" aria-label="Settings" title="Settings"><svg[^>]*lucide-settings/);
    expect(acts).not.toContain("disabled");
    // the order: +, Own page, Hide, the gear
    expect(acts.indexOf("Open beside the chat")).toBeLessThan(acts.indexOf("Own page"));
    expect(acts.indexOf("Own page")).toBeLessThan(acts.indexOf('aria-label="Hide"'));
    expect(acts.indexOf('aria-label="Hide"')).toBeLessThan(acts.indexOf('aria-label="Settings"'));
  });

  it("shows the shown terminal's folder in mono, and the terminal in the chat's place", () => {
    const html = page("c1");
    expect(html).toContain('<div class="chat-term-where" title="~/Herd/doq-studio"><bdi>~/Herd/doq-studio</bdi></div>');
    expect(between(html, 'class="chat-side"', '<div class="chat-strip"')).toContain('class="term-place');
    expect(terminalCss).toMatch(/\.chat-term-where \{[^}]*font-family: var\(--font-mono\)/);
  });

  it("has its left edge as a vertical separator, at 45% the first time", () => {
    const html = page("c1");
    expect(html).toMatch(/class="term-handle" role="separator" aria-orientation="vertical" aria-label="Side panel&#x27;s width" aria-valuenow="45"/);
    // the handle comes first: the island's left edge
    expect(between(html, 'class="chat-side"', 'class="chat-side-in"')).toContain("term-handle");
  });

  it("says panel, never island, in what people read (GA-305): the handle, the tabs, the buttons and the strip; the classes keep their names", () => {
    const html = page("c1");
    const attrs = [...html.matchAll(/(?:aria-label|title|placeholder|alt)="([^"]*)"/g)].map((m) => m[1].replace(/&#x27;/g, "'"));
    const words = html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/\s+/g, " ");
    expect([words, ...attrs].filter((s) => /island/i.test(s))).toEqual([]);
    expect(attrs).toContain("Side panel's width");
    // GA-305 changes words only: the side panel's header keeps its class names, so it looks as before
    expect(html).toContain('<div class="island-head"><div class="island-tabs" role="tablist" aria-label="Beside the chat">');
  });
});

describe("the tool strip", () => {
  it("is a vertical toolbar Beside the chat with Terminal, its count and tooltip, selected while the island shows a terminal", () => {
    const bar = strip(page("c1"));
    expect(bar).toMatch(/^<div class="chat-strip" role="toolbar" aria-label="Beside the chat" aria-orientation="vertical">/);
    const btns = [...bar.matchAll(/<button [^>]*class="strip-btn"[^>]*>[^]*?<\/button>/g)].map((m) => m[0]);
    expect(btns).toHaveLength(1);
    // GA-300: the tooltip is drawn as the notes' Islands/Tooltip (.strip-tip, on hover or keyboard focus), so the button has
    // no title for the browser to draw its own
    expect(btns[0]).toMatch(/data-kind="terminal" aria-pressed="true" aria-label="Terminal, 2 open">/);
    expect(btns[0]).not.toContain("title=");
    expect(btns[0]).toContain("lucide-terminal");
    expect(btns[0], "the count under the icon").toMatch(/<\/svg><span class="n">2<\/span><\/button>$/);
  });

  it("has an icon per kind open, in the order Terminal, Editor, Board, Card, each with its count; the shown kind selected", () => {
    // Card, Board and Editor tabs come with cards 8 and 9; the store takes them already, and the strip draws them
    S.showChat("c9");
    S.openSideTab({ kind: "card", id: "GA-1" });
    S.openSideTab({ kind: "board", id: "hersir" });
    S.openSideTab({ kind: "card", id: "GA-2" });
    S.openSideTab({ kind: "editor", id: "src/a.ts" });
    S.openSideTab({ kind: "card", id: "GA-3" });
    const bar = strip(page("c9"));
    const btns = [...bar.matchAll(/data-kind="(\w+)" aria-pressed="(\w+)" aria-label="([^"]+)">/g)].map((m) => [m[1], m[2], m[3]]);
    expect(btns).toEqual([
      ["editor", "false", "Editor, 1 open"],
      ["board", "false", "Board, 1 open"],
      ["card", "true", "Card, 3 open"],
    ]);
    expect(bar, "no browser tooltips: the strip draws its own (GA-300)").not.toContain("title=");
    expect(bar.indexOf("lucide-file-code")).toBeLessThan(bar.indexOf("lucide-columns-3"));
    expect(bar.indexOf("lucide-columns-3")).toBeLessThan(bar.indexOf("lucide-square-kanban"));
    S.closeSideTabs(["card:GA-1", "card:GA-2", "card:GA-3", "board:hersir", "editor:src/a.ts"], "c9");
    expect(chatDiv(page("c9")), "with all closed, nothing").toBe("chat");
  });

  it("stays while the island is hidden, with nothing selected; the conversation then has the room", () => {
    S.showChat("c1");
    S.hideSide();
    const html = page("c1");
    expect(chatDiv(html)).toBe("chat has-strip");
    expect(html).not.toContain('<div class="chat-side">');
    const bar = strip(html);
    expect(bar).toMatch(/data-kind="terminal" aria-pressed="false" aria-label="Terminal, 2 open">/);
    expect(bar).toContain('<span class="n">2</span>');
    expect(f.list.map((s) => s.id), "the terminals keep running").toEqual(["t1", "t2"]);
    S.showSide();
    expect(chatDiv(page("c1")), "shown again").toBe("chat has-side has-strip");
  });
});

describe("tabs belong to each chat", () => {
  it("an earlier chat and Earlier chats show neither chat 1's island nor its strip; #/chat is chat 1, with both", () => {
    for (const [id, archive] of [["c2", false], [undefined, true]] as const) {
      const html = page(id, archive);
      expect([id, archive, chatDiv(html)]).toEqual([id, archive, "chat"]);
      expect(html).not.toContain("data-term=");
      expect(html).not.toContain("chat-strip");
    }
    expect(f.list.map((s) => s.id), "chat 1's terminals still run").toEqual(["t1", "t2"]);
    expect(chatDiv(page())).toBe("chat has-side has-strip");
  });

  it("chat 2 gets its own terminal, and chat 1 still has its own two, the one it showed still shown", async () => {
    S.showChat("c2");
    await open(session("t3", "doq-studio 3"));
    const two = page("c2");
    expect([...two.matchAll(/data-term="(t\d)"/g)].map((m) => m[1])).toEqual(["t3"]);
    expect(strip(two)).toContain('aria-label="Terminal, 1 open"');
    const one = page("c1");
    expect(chatDiv(one)).toBe("chat has-side has-strip");
    expect([...one.matchAll(/data-term="(t\d)"/g)].map((m) => m[1])).toEqual(["t1", "t2"]);
    expect(one).toMatch(/data-term="t2"[^>]*aria-selected="true"/);
    expect(strip(one)).toContain('aria-label="Terminal, 2 open"');
  });

  it("the strip goes when a chat's last terminal closes; the other chat keeps its own", () => {
    f.list = f.list.filter((s) => s.id !== "t3");
    f.subs.forEach((g) => g());
    expect(chatDiv(page("c2"))).toBe("chat");
    expect(chatDiv(page("c1"))).toBe("chat has-side has-strip");
    f.list = [];
    f.subs.forEach((g) => g());
    const html = page("c1");
    expect(chatDiv(html)).toBe("chat");
    expect(html).not.toContain("chat-side");
    expect(html).not.toContain("chat-strip");
  });
});

/** The declarations of the rule with exactly this selector list. */
function rule(css: string, selector: string): string {
  const flat = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const at = flat.indexOf(`${selector} {`);
  return at < 0 ? "" : flat.slice(at + selector.length + 2, flat.indexOf("}", at));
}

describe("the layout's CSS", () => {
  // HT-38 (Figma hersir-slim): one surface, no gap; the one 1px line between them is the side panel's drag handle
  it("draws the conversation and the side panel on one surface on bg, edge to edge, one 1px line (the handle) between them", () => {
    expect(rule(appCss, ".page-island:has(> .chat)"), "the page no longer gives way").toBe("");
    expect(rule(appCss, ".chat")).not.toMatch(/gap/);
    for (const [css, sel] of [[appCss, ".chat-main"], [terminalCss, ".chat-side-in"]] as const) {
      const r = rule(css, sel);
      expect(r, sel).not.toContain("border-radius");
      expect(r, sel).toContain("background: var(--bg);");
      expect(r, `${sel}: no border`).not.toMatch(/border(-left|-right|-top|-bottom)?:/);
    }
    // the line: the handle (1px, in line) is the side panel's first child, upright on its left edge; the islands' 6px
    // gap rules for it are gone
    expect(rule(terminalCss, ".term-handle")).toMatch(/height: 1px;\s*background: var\(--line\);/);
    expect(rule(terminalCss, '.term-handle[aria-orientation="vertical"]')).toContain("width: 1px;");
    expect(terminalCss.replace(/\/\*[\s\S]*?\*\//g, "")).not.toMatch(/\.chat-side > \.term-handle/);
    // hover and dragging: 2px of accent (the line and 1px of shadow beside it); the keyboard: 2px of focus
    expect(rule(terminalCss, ".term-handle:hover, .term-handle.is-drag")).toContain("background: var(--accent);");
    expect(rule(terminalCss, '.term-handle[aria-orientation="vertical"]:hover, .term-handle[aria-orientation="vertical"].is-drag')).toContain("box-shadow: -1px 0 0 var(--accent);");
    expect(rule(terminalCss, '.term-handle[aria-orientation="vertical"]:focus-visible')).toContain("box-shadow: -1px 0 0 var(--focus);");
    expect(rule(appCss, ".chat-composer"), "no line above the composer").not.toContain("border");
    expect(rule(terminalCss, ".island-head"), "no line under the island's header").not.toContain("border");
  });

  // GA-302: GA-296 started the conversation, the text box and Earlier chats at the left of their column while the island
  // showed (.chat.has-side .chat-col { margin-left: 0; }); they stay centred in it now, with the island as without it.
  // HT-9: the conversation is 760 wide, and its column has the padding beside that
  it("centres the conversation, 760 wide, the text box and Earlier chats in their column, with the side panel as without it", () => {
    expect(rule(componentsCss, ".chat-col")).toMatch(/max-width: calc\(760px \* var\(--chat-scale, 1\) \+ 48px\);\s*margin: 0 auto;\s*padding: 24px;/);
    expect(rule(appCss, ".chat.has-side .chat-col"), "GA-296's rule is gone").toBe("");
    // no other rule of any style sheet moves a .chat-col sideways (the island, the strip, the narrow window, the text box,
    // the Archive's head): besides .chat-col's own, the rules for it set only its padding
    const sheets = (fs.readdirSync(new URL("../../styles/", import.meta.url)) as string[]).filter((n) => n.endsWith(".css"));
    expect(sheets).toEqual(expect.arrayContaining(["app.css", "components.css", "terminal.css", "appearance.css"]));
    const others: string[] = [];
    for (const name of sheets) {
      const flat = read(name).replace(/\/\*[\s\S]*?\*\//g, "");
      for (const m of flat.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
        const selectors = m[1].trim(), body = m[2];
        if (!selectors.split(",").some((s) => /\.chat-col\s*$/.test(s.trim())) || selectors === ".chat-col") continue;
        others.push(`${name}: ${selectors}`);
        expect(body, `${name}: ${selectors}`).not.toMatch(/(^|;|\s)(margin(-left|-right|-inline(-start|-end)?)?|left|right|inset|translate|transform|justify-self|align-self|float)\s*:/);
      }
    }
    // GA-398: the phone's (the web app under 600px, which has no side island) set its padding and let it fill the island;
    // HT-10: the line over an earlier chat on the phone, without padding above and under its 44px Back to the chat
    expect(others.sort()).toEqual(["app.css: .archive-head .chat-col", "app.css: .chat-composer .chat-col",
      "app.css: .web-app.phone .chat-col", "app.css: .web-app.phone .chat-composer .chat-col",
      "app.css: .web-app.phone .chat-read-only .chat-col", "components.css: .chat-read-only .chat-col"]);
    // the comment above the side island's rules says so too
    expect(appCss).toContain("The conversation, the\n   text box and Earlier chats stay centred in their column, with the side panel as without it (GA-302).");
    expect(appCss).not.toContain("start at the left of their column");
  });

  it("is one column with nothing open: no room kept for a list of chats (HT-9)", () => {
    expect(rule(appCss, ".chat")).toContain("grid-template-columns: minmax(0, 1fr);");
    expect(appCss).not.toMatch(/--chat-list|chat-threads|no-list/);
  });

  it("puts the strip in a last column, size-tool wide with 6px either side and its 1px line, while the chat has anything open", () => {
    const has = rule(appCss, ".chat.has-strip");
    expect(has).toContain("--chat-strip: calc(var(--size-tool) + 13px);");
    expect(rule(terminalCss, ".chat-strip")).toMatch(/padding: 6px 6px 0;\s*border-left: 1px solid var\(--line\);/);
    expect(has).toContain("grid-template-columns: minmax(0, 1fr) var(--chat-strip);");
  });

  it("gives the side panel its share of the room of the conversation and itself, at least 360px, leaving the conversation 400px", () => {
    const has = rule(appCss, ".chat.has-side");
    expect(has).toContain("--chat-room: calc(100% - var(--chat-strip));");
    expect(has).toContain("--chat-side-w: clamp(360px, calc(var(--chat-room) * var(--chat-side-share, .45)), calc(var(--chat-room) - 400px));");
    expect(has).toContain("grid-template-columns: minmax(0, 1fr) var(--chat-side-w) var(--chat-strip);");
  });

  it("draws a strip button 28 × 42, radius 6, no fill and text-2; hover in hover, the selected one a pill in selected (HT-38); focus outside", () => {
    const btn = rule(terminalCss, ".strip-btn");
    expect(btn).toContain("width: var(--size-tool);");
    expect(btn).toContain("height: 42px;");
    expect(btn).toContain("border-radius: var(--radius);");
    expect(btn).toContain("background: none;");
    expect(btn).toContain("color: var(--text-2);");
    expect(rule(terminalCss, ".strip-btn:hover")).toMatch(/background: var\(--hover\);\s*color: var\(--text\);/);
    expect(rule(terminalCss, '.strip-btn[aria-pressed="true"]')).toMatch(/background: var\(--selected\);\s*color: var\(--text\);/);
    expect(rule(terminalCss, ".strip-btn:focus-visible")).toMatch(/outline: 2px solid var\(--focus\);\s*outline-offset: 2px;/);
    expect(rule(terminalCss, ".chat-strip"), "on the page's bg: no fill of its own").not.toContain("background");
    expect(rule(terminalCss, ".chat-strip")).toContain("gap: 4px;");
  });

  it("the strip's menu: its head in text-3, Close all in danger", () => {
    expect(rule(terminalCss, ".pop .pop-head")).toContain("color: var(--text-3);");
    expect(rule(terminalCss, ".pop .opt.danger")).toContain("color: var(--danger);");
  });
});
