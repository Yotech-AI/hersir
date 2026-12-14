// HT-25 QA: the status bar on top of the chat renders each row of the states sheet ("Status bar · states") from a fixture of
// statusBar(): everyday work, the side panel open, a project that asks, a card on hold, nothing running, no projects. Rendered
// to HTML on the server, so before it measures what fits: every busy chip shows, the idle ones in "+N idle" (HT-36) (folding,
// and a run that starts or ends: StatusBarLive.test.tsx). The words themselves: lib/statusBar.test.ts.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ProjectStatus } from "../../types";

/** An answer that is there at once, as useData reads it below. */
class AtOnce { constructor(readonly value: unknown) {} }
let bar: ProjectStatus[] | null = null;
const calls: string[] = [];
vi.mock("../../api", async (orig) => ({
  ...(await orig<Record<string, unknown>>()),
  statusBar: () => { calls.push("statusBar"); return bar === null ? new Promise(() => {}) : new AtOnce(bar); },
}));
vi.mock("../../lib/useData", () => ({
  useData: (fetch: () => unknown) => {
    const v = fetch();
    return { data: v instanceof AtOnce ? v.value : null, error: null, reload: () => {}, setData: () => {} };
  },
}));
let web = false;
vi.mock("../../lib/webApp", () => ({ isWebApp: () => web }));

const { StatusBar } = await import("./StatusBar");

const MIN = 60_000;
const now = Date.now();
const chip = (name: string, state: ProjectStatus["state"], more: Partial<ProjectStatus> = {}): ProjectStatus => ({
  project: { id: `p-${name}`, name }, state, activeCards: 0, waiting: 0, ...more,
});
const shopWeb = chip("shop-web", "working", { cliKind: "claude_code", account: "Claude Code", model: "claude-opus-5-5", effort: "high",
  sinceMs: now - 10 * MIN - 5_000, activeCards: 3 });
const hersir = chip("hersir", "working", { cliKind: "claude_code", account: "Claude 2", model: "claude-fable-5-2", effort: "high",
  sinceMs: now - 120 * MIN - 5_000, activeCards: 1 });
const shopApi = chip("shop-api", "review", { waiting: 2 });
const website = chip("website", "idle");

/** The bar as drawn, without the chips it measures out of sight. */
const draw = (list: ProjectStatus[] | null, compact = false) => {
  bar = list;
  const html = renderToStaticMarkup(<StatusBar compact={compact} />);
  const cut = html.indexOf('<div class="sb-measure"');
  return cut < 0 ? html : html.slice(0, cut);
};
/** Each chip's text, as a person reads it. */
const chips = (html: string) => [...html.matchAll(/<span class="sb-chip[^"]*"[^>]*>(.*?)<\/span>(?=<span class="sb-chip|<\/div>)/g)]
  .map((m) => m[1].replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim());
const classes = (html: string) => [...html.matchAll(/class="sb-chip ([^"]*)"/g)].map((m) => m[1]);

beforeEach(() => { bar = null; web = false; calls.length = 0; });

describe("the status bar's states", () => {
  it("everyday work: a running chip reads 'shop-web · C · Opus 5.5 · High · 10 min · 3 cards'", () => {
    const html = draw([hersir, shopWeb, shopApi, website]);
    expect(calls).toContain("statusBar");
    expect(html).toContain('<div class="status-bar" aria-label="Projects">');
    expect(chips(html)).toEqual(["hersir C Fable 5.2 · High 2 h · 1 card", "shop-web C Opus 5.5 · High 10 min · 3 cards", "shop-api 2 to review",
      "+1 idle"]);
    expect(classes(html), "HT-36: no idle chip beside busy ones").toEqual(["working", "working", "review", "sb-fold"]);
    expect(html).toContain('<span class="sb-chip working" title="shop-web: working, Claude Code, Opus 5.5 · High, 10 min · 3 cards" data-project="p-shop-web">'
      + '<span class="sb-dot" aria-hidden="true"></span><span class="sb-name">shop-web</span><span class="sb-cli" title="Claude Code">C</span>'
      + '<span class="sb-model">Opus 5.5 · High</span><span class="sb-quiet">10 min · 3 cards</span></span>');
    expect(html, "the CLI's badge names its account").toContain('<span class="sb-cli" title="Claude 2">C</span>');
    expect(html, "only a running chip has a badge and a model").not.toMatch(/data-project="p-shop-api">.*?sb-(cli|model)/);
  });

  it("testing: only the QA Agent runs, its own dot", () => {
    const html = draw([chip("docs", "testing", { cliKind: "codex", account: "Codex", model: "gpt-5-codex", effort: "medium", sinceMs: now - 5 * MIN - 5_000,
      activeCards: 1 })]);
    expect(classes(html)).toEqual(["testing"]);
    expect(chips(html)).toEqual(["docs X gpt-5-codex · Medium 5 min · 1 card"]);
  });

  it("side panel open: each chip is its dot, its name and a number", () => {
    const html = draw([hersir, shopWeb, shopApi, website], true);
    expect(chips(html)).toEqual(["hersir 1", "shop-web 3", "shop-api 2", "+1 idle"]);
    expect(classes(html), "the idle one in '+1 idle'").toEqual(["working", "working", "review", "sb-fold"]);
    expect(html).not.toContain("sb-cli");
    expect(html).not.toContain("sb-model");
    expect(html).toContain('<span class="sb-dot" aria-hidden="true"></span><span class="sb-name">shop-web</span><span class="sb-quiet">3</span></span>');
  });

  it("a project asks: it comes first, in amber", () => {
    const html = draw([chip("website", "asks", { waiting: 1 }), shopWeb, shopApi]);
    expect(classes(html)[0]).toBe("asks");
    expect(chips(html)[0]).toBe("website asks");
    expect(html.indexOf("website")).toBeLessThan(html.indexOf("shop-web"));
  });

  it("a card is on hold: a red dot and '1 card on hold'", () => {
    const html = draw([chip("shop-api", "hold", { waiting: 1 }), shopWeb]);
    expect(classes(html)[0]).toBe("hold");
    expect(chips(html)[0]).toBe("shop-api 1 card on hold");
  });

  // HT-36: idle ones never get a chip beside one that runs or waits, also before the bar has measured itself
  it("one working, one in review and three idle: the two chips and '+3 idle', which names the idle ones in its title", () => {
    const html = draw([shopWeb, shopApi, ...["blog", "docs", "mail"].map((n) => chip(n, "idle"))]);
    expect(chips(html)).toEqual(["shop-web C Opus 5.5 · High 10 min · 3 cards", "shop-api 2 to review", "+3 idle"]);
    expect(classes(html)).toEqual(["working", "review", "sb-fold"]);
    expect(html).not.toContain('class="sb-chip idle"');
    expect(html).toContain('<span class="sb-chip sb-fold" title="blog: idle\ndocs: idle\nmail: idle">+3 idle</span></div>');
  });

  it("one idle beside one busy: the bar ends with '+1 idle'", () => {
    const html = draw([chip("website", "asks", { waiting: 1 }), chip("blog", "idle")]);
    expect(chips(html)).toEqual(["website asks", "+1 idle"]);
    expect(chips(html).at(-1)).toBe("+1 idle");
  });

  it("with a click to open (HT-26) the fold chip is a button that names the idle ones", () => {
    bar = [shopWeb, ...["blog", "docs"].map((n) => chip(n, "idle"))];
    const html = renderToStaticMarkup(<StatusBar onOpen={() => {}} />);
    expect(html).toContain('<button type="button" class="sb-chip sb-fold" title="blog: idle\ndocs: idle">+2 idle</button></div>');
    expect(html.slice(0, html.indexOf('<div class="sb-measure"'))).not.toContain('class="sb-chip idle"');
  });

  it("nothing is running: '4 projects · all idle'", () => {
    const html = draw(["shop-web", "shop-api", "hersir", "website"].map((n) => chip(n, "idle")));
    expect(chips(html)).toEqual(["4 projects · all idle"]);
    expect(html).toContain('title="shop-web, shop-api, hersir, website"');
    expect(html).not.toContain("sb-name");
  });

  it("no projects yet: one chip, 'Add a project', which opens the new project's form (the phone: no form)", () => {
    const html = draw([]);
    expect(html).toContain('<div class="status-bar" aria-label="Projects"><button type="button" class="sb-chip sb-add">Add a project</button></div>');
    web = true;
    expect(draw([])).toContain('<div class="status-bar" aria-label="Projects"><span class="sb-chip">Add a project</span></div>');
  });

  it("shows nothing until the first answer comes", () => {
    expect(draw(null)).toBe('<div class="sb-room"></div>');
  });

  it("has every chip in both forms out of sight, to measure what fits", () => {
    bar = [shopWeb, website];
    const html = renderToStaticMarkup(<StatusBar />);
    const measure = html.slice(html.indexOf('<div class="sb-measure" aria-hidden="true">'));
    expect(measure).toContain('<div class="sb-full">');
    expect(measure).toContain('<div class="sb-small">');
    expect(measure).toContain('<div class="sb-fold-w"><span class="sb-chip sb-fold">+2 more</span></div>');
    expect(measure.split('data-project="p-shop-web"')).toHaveLength(3);
  });
});
